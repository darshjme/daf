"""Check local DAF OTLP/JSON exports against OpenTelemetry's generated protobufs.

Run on Unix with Git, /bin/cat and a built CLI. No collector or model is needed.
uv run --isolated --with opentelemetry-proto --with protobuf python research/verify_traces.py PATH_TO_DAF
"""
import argparse
from base64 import b64encode
from importlib.metadata import version
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory

from google.protobuf.json_format import ParseDict
from opentelemetry.proto.collector.trace.v1.trace_service_pb2 import ExportTraceServiceRequest
from opentelemetry.proto.trace.v1.trace_pb2 import Span, Status

MARKER = "DAF_PRIVATE_MARKER"


def require(ok, message):
    if not ok:
        raise ValueError(message)


def parse_export(line):
    """OTLP encodes IDs as hex. Standard protobuf JSON expects bytes in base64."""
    data = json.loads(line)
    resource, = data["resourceSpans"]
    scope, = resource["scopeSpans"]
    for span in scope["spans"]:
        require(type(span["kind"]) is int and type(span["status"]["code"]) is int,
                "OTLP requires numeric enums")
        for key, width in (("traceId", 32), ("spanId", 16), ("parentSpanId", 16)):
            if key == "parentSpanId" and key not in span:
                continue
            value = span[key]
            require(len(value) == width and re.fullmatch("[0-9a-fA-F]+", value)
                    and int(value, 16) != 0, f"invalid OTLP {key}")
            span[key] = b64encode(bytes.fromhex(value)).decode("ascii")
    request = ParseDict(data, ExportTraceServiceRequest())
    resource, = request.resource_spans
    service, = resource.resource.attributes
    scope, = resource.scope_spans
    require(service.key == "service.name" and service.value.string_value == "daf"
            and scope.scope.name == "daf.cli", "unexpected service or scope")
    return scope.spans


def check_trace(path, parent_name, sizes, batches=1):
    text = path.read_text(encoding="utf-8")
    require(not path.stat().st_mode & 0o077, "trace readable by other accounts")
    for secret in (MARKER, "/bin/cat", "sample.rs", str(path.parent)):
        require(secret not in text, "fixture content or path exposed")
    lines = text.splitlines()
    require(len(lines) == batches, f"{path.name} export count")
    children, traces = {}, set()
    for line in lines:
        spans = parse_export(line)
        parent, = (s for s in spans if not s.parent_span_id)
        require(parent.name == parent_name and parent.kind == Span.SPAN_KIND_INTERNAL,
                "unexpected root span")
        require(parent.trace_id not in traces and len(spans) == 1 + len(sizes) // batches,
                "unexpected batch structure")
        traces.add(parent.trace_id)
        require(len({s.span_id for s in spans}) == len(spans), "duplicate span ID")
        for s in spans:
            require(s.status.code == Status.STATUS_CODE_OK, "unexpected span status")
            if not s.parent_span_id:
                continue
            require(s.parent_span_id == parent.span_id and s.trace_id == parent.trace_id
                    and s.kind == Span.SPAN_KIND_CLIENT, "invalid child linkage")
            require(0 < parent.start_time_unix_nano <= s.start_time_unix_nano
                    <= s.end_time_unix_nano <= parent.end_time_unix_nano, "invalid interval")
            require(s.name in sizes and s.name not in children, "unexpected or repeated role")
            attr, = s.attributes  # Unmetered exec calls have no token counts.
            require(attr.key == "daf.prompt.bytes" and attr.value.int_value == sizes[s.name] > 0,
                    f"{s.name} prompt byte mismatch")
            children[s.name] = s
    require(children.keys() == sizes.keys(), "missing role")
    return children


def check_asks(run, root):
    question = f"{MARKER} λ"
    path = root / "direct.jsonl"
    echo = run("ask", "--format", "json", "--trace-file", path, question)["reply"]
    require(question in echo, "direct prompt missing")
    check_trace(path, "daf.ask", {"daf.direct": len(echo.encode())})

    # A guard between waves distinguishes schedules even when cat finishes instantly.
    for cap, guarded in ((1, False), (2, False), (1, True), (2, True)):
        path = root / f"shadow-{cap}-{guarded}.jsonl"
        limit = ["--stop-after-tokens", "100"] if guarded else []
        reply = run("ask", "--trace-file", path, "--format", "json", "--shadow-concurrency",
                    str(cap), *limit, f"/shadow {question}")["reply"]
        proposal, critique = reply.removeprefix("Proposal\n").split("\n\nIndependent checks\n")
        require(question in proposal, "proposal prompt missing")
        sizes = {"daf.proposal": len(proposal.encode())}
        if guarded and cap == 1:
            require(critique.startswith("Unavailable"), "guard allowed second wave")
        else:
            require(question in critique, "critique prompt missing")
            sizes["daf.critique"] = len(critique.encode())
        spans = check_trace(path, "daf.shadow", sizes)
        if cap == 1 and not guarded:
            require(spans["daf.proposal"].end_time_unix_nano <=
                    spans["daf.critique"].start_time_unix_nano, "serial calls overlap")


def check_review(run, root, env):
    repo = root / "repo"
    repo.mkdir()

    def git(*args):
        subprocess.run(["git", "-c", "user.name=Darshankumar Joshi",
                        "-c", "user.email=darsh@darshj.ai", *args],
                       cwd=repo, env=env, check=True, timeout=15)

    git("init", "--quiet", "--template=")
    git("commit", "--no-gpg-sign", "--allow-empty", "-qm", "Fixture")
    (repo / "sample.rs").write_text(f"fn main() {{ /* {MARKER} */ }}\n", encoding="utf-8")
    git("add", "sample.rs")
    bridge = root / "bridge"
    bridge.write_text('''#!/usr/bin/env python3
from pathlib import Path
import sys
data = sys.stdin.buffer.read()
role, = (r for r in ("correctness", "security") if f"for {r} issues.".encode() in data)
if b"DAF_PRIVATE_MARKER" not in data:
    sys.exit(1)
with Path(__file__).with_name(role).open("a") as f:
    print(len(data), file=f)
print('{"findings":[]}')
''', encoding="utf-8")
    bridge.chmod(0o700)
    roles = ["correctness", "security"]
    for name in ("initial", "resumed"):
        path = root / f"{name}.jsonl"
        report = run("review", "--repo", repo, "--state-dir", root / "state", "--use-provider",
                     "--max-retries", "0", "--trace-file", path, provider=bridge)
        require(sorted(report["completed_roles"]) == roles and report["findings"] == []
                and report["files"] == ["sample.rs"], "unexpected review result")
        sizes = {}
        for role in roles:
            count, = (root / role).read_text().splitlines()  # Exactly one call across both runs.
            sizes[f"daf.{role}"] = int(count)
        if name == "initial":
            check_trace(path, "daf.review.attempt", sizes, batches=2)
        else:
            require(path.read_bytes() == b"", "resume emitted duplicate spans")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    binary = parser.parse_args().binary.resolve(strict=True)
    with TemporaryDirectory(prefix="daf-traces-") as tmp:
        root = Path(tmp).resolve()
        env = {"HOME": str(root), "GIT_CONFIG_NOSYSTEM": "1", "RUST_LOG": "warn",
               "PATH": str(Path(sys.executable).parent) + os.pathsep + os.environ.get("PATH", os.defpath)}

        def run(*args, provider="/bin/cat"):
            settings = dict(env, DAF_PROVIDER="exec", DAF_EXEC=str(provider))
            return json.loads(subprocess.check_output([binary, *args], env=settings,
                                                      cwd=root, timeout=30))

        check_asks(run, root)
        check_review(run, root, env)
    print(f"Passed direct, shadow, review and resume checks with Python {sys.version.split()[0]}, "
          f"opentelemetry-proto {version('opentelemetry-proto')} and protobuf {version('protobuf')}")


if __name__ == "__main__":
    main()
