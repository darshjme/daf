"""Build a reproducible DAF evidence ZIP from committed local Git objects only."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
from zipfile import ZipFile, ZipInfo

ROOT = Path(__file__).resolve().parents[1]
PREFIX = "DAF-v1.3/"
GRAPH = "7135d84d795207b5aa06a1e24f7e9cdb180341b1"
PARENT = "7530bf2aed9207bd25b69460ddfec0ded06bb883"
BUILD = ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "LICENSE",
         "crates", "benchmarks", "examples", "proto", "tests")
CURRENT = BUILD + ("README.md", "CHANGELOG.md", "ARCHITECTURE.md",
                   "assets", "docs", "research")
IMPLEMENTATION = ("crates/daf-graph/src/scheduler.rs", "crates/daf-graph/src/executor.rs")
EXCLUDE = {"__pycache__", "node_modules", "target", "tmp", "temp", "cache",
           "dist", "build", "id_rsa", "id_ed25519", "credentials", "secrets"}
SUFFIXES = (".key", ".pem", ".crt", ".cer", ".cert", ".der", ".p12", ".pfx",
            ".jks", ".pub", ".p8", ".csr", ".pyc", ".pyo", ".tmp", ".swp",
            ".bak", ".orig", ".zip", ".log", "~")


def git(*args, data=None):
    return subprocess.check_output(
        ["git", "--no-replace-objects", *args], cwd=ROOT, input=data,
        env={**os.environ, "GIT_ALLOW_PROTOCOL": "", "GIT_NO_LAZY_FETCH": "1"},
    )


def include(name):
    parts = PurePosixPath(name.lower()).parts
    if name.startswith("/") or "\\" in name or not name.isprintable() or ".." in parts:
        raise ValueError(f"unsafe archive path {name!r}")
    return (not name.startswith("crates/daf-transport/tests/")
            and not any(p.startswith(".") or p in EXCLUDE for p in parts)
            and not name.lower().endswith(SUFFIXES))


def snapshot(commit, roots, prefix=""):
    entries = []
    for line in git("ls-tree", "-rz", commit, "--", *roots).split(b"\0"):
        if not line:
            continue
        meta, raw = line.split(b"\t", 1)
        mode, kind, oid = meta.split()
        name = raw.decode()
        if kind == b"blob" and mode in (b"100644", b"100755") and include(name):
            entries.append((prefix + name, int(mode, 8), oid))
    # One binary-safe batch. This bypasses worktree edits and checkout filters.
    batch = BytesIO(git("cat-file", "--batch", data=b"".join(e[2] + b"\n" for e in entries)))
    files = {}
    for name, mode, oid in entries:
        header = batch.readline().split()
        if len(header) != 3 or header[:2] != [oid, b"blob"]:
            raise ValueError(f"missing Git blob for {name}")
        body = batch.read(int(header[2]))
        if batch.read(1) != b"\n":
            raise ValueError(f"incomplete Git blob for {name}")
        if re.search(br"-----BEGIN (?:[A-Z0-9 ]*PRIVATE KEY|CERTIFICATE)-----", body):
            raise ValueError(f"unexpected key or certificate in {name}")
        files[name] = (mode, body)
    return files


def verify(files, digests):
    def hashes(prefix, paths):
        return {path: digests[prefix + path] for path in paths}

    # The CLI changed Cargo.lock after the timing runs. Both reports refer to
    # the separately pinned workspace, with only the two graph files swapped.
    implementation = {"parent": hashes("parent/", IMPLEMENTATION),
                      "revised": hashes("graph-source/", IMPLEMENTATION)}
    for kind, example in (("graph", "paired_graph"), ("chain", "chain_scaling")):
        path = f"research/evidence/{kind}-blocks.json"
        report = json.loads(files[path][1])
        sources = ("Cargo.toml", "Cargo.lock", "benchmarks/src/lib.rs",
                   f"benchmarks/examples/{example}.rs")
        expected = {"schema": f"daf.{kind}_blocks.v1",
                    "source_sha256": hashes("graph-source/", sources),
                    "implementation_sha256": implementation}
        for key, value in expected.items():
            if not isinstance(report, dict) or report.get(key) != value:
                raise ValueError(f"{path} disagrees with packaged sources in {key}")


def archive():
    head = git("rev-parse", "--verify", "HEAD^{commit}").decode().strip()
    files = snapshot(head, CURRENT)
    files.update(snapshot(GRAPH, BUILD, "graph-source/"))
    files.update(snapshot(PARENT, IMPLEMENTATION, "parent/"))
    version = f"""DAF v1.3 research and evidence
HEAD {head}
graph-source/ {GRAPH}
parent/ {PARENT}

The top-level snapshot contains selected committed sources and research.
The graph reports use graph-source/ and its original Cargo.lock. To recreate
the comparison tree, copy graph-source/ and overlay parent/ on the copy.
TLS test fixtures, hidden files, symlinks and build outputs are excluded.
Verify extracted files from DAF-v1.3/ with shasum -a 256 -c SHA256SUMS.
"""
    files["VERSION.txt"] = (0o100644, version.encode())
    digests = {p: sha256(files[p][1]).hexdigest() for p in sorted(files)}
    verify(files, digests)
    sums = "".join(f"{digest}  {name}\n" for name, digest in digests.items())
    files["SHA256SUMS"] = (0o100644, sums.encode())

    # Stored entries avoid zlib-version variance. ZipInfo defaults to 1980-01-01.
    result = BytesIO()
    with ZipFile(result, "w") as zf:
        for name, (mode, body) in sorted(files.items()):
            info = ZipInfo(PREFIX + name)
            info.create_system = 3
            info.external_attr = mode << 16
            zf.writestr(info, body)
    return result.getvalue()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="path to a new ZIP file")
    args = parser.parse_args()
    try:
        if args.output.exists():
            parser.error(f"refusing to overwrite {args.output}")
        data = archive()
        with args.output.open("xb") as out:
            out.write(data)
    except KeyError as exc:
        parser.error(f"missing committed input {exc}")
    except (OSError, ValueError, subprocess.CalledProcessError) as exc:
        parser.error(str(exc))
    print(sha256(data).hexdigest())


if __name__ == "__main__":
    main()
