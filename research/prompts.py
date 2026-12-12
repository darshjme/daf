"""Measure exact DAF prompt bytes at a local fixture provider. No model requests."""
import argparse
from collections import Counter
from hashlib import sha256
import importlib.metadata
import json
import os
from pathlib import Path
import subprocess
import tempfile

import tiktoken

GOLD = Path(__file__).parent / "evidence/prompts.json"
CASES = {"spaced": (9, 28, 47), "adjacent": (27, 28, 29), "dense": tuple(range(60))}
ARMS = {
    "default": [],
    "narrow": ["--context-lines", "1"],
    "with_cards": ["--context-lines", "1", "--builtin-knowledge", "--knowledge-bytes", "1024"],
}
TEMPLATES = {
    "reports.py": 'def report_{i:02d}(db): return db.fetch("report_{i:02d}", limit={limit})',
    "reports.ts": 'export const page{i:02d} = (id: string) => fetch("/reports/{i:02d}/" + id + "?limit={limit}");',
    "db/postgres/reports.sql": "SELECT id, total FROM report_{i:02d} ORDER BY id LIMIT {limit};",
}
STUB = r'''#!/usr/bin/env python3
import json, pathlib, sys, tempfile
with tempfile.NamedTemporaryFile(dir=pathlib.Path(__file__).parent, suffix=".prompt", delete=False) as f:
    f.write(sys.stdin.buffer.read())
print(json.dumps({"type":"item.completed","item":{"type":"agent_message","text":'{"findings":[]}'}}))
print(json.dumps({"type":"turn.completed"}))
'''


def require(ok, message):
    if not ok:
        raise ValueError(message)


def fixture(repo, changes):
    edits = []
    for path, template in TEMPLATES.items():
        lines = []
        for i in range(60):
            before = template.format(i=i, limit=50)
            after = template.format(i=i, limit=25 if i in changes else 50)
            lines.append(after)
            if before != after:
                edits.extend(["-" + before, "+" + after])
        target = repo / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return Counter(edits)


def measure(binary):
    encoder = tiktoken.get_encoding("o200k_base")
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, LC_ALL="C")
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp).resolve()
        repo = root / "repo"
        repo.mkdir()

        def execute(*cmd):
            return subprocess.check_output(cmd, env=env, cwd=repo, text=True)

        execute("git", "init", "--quiet", "--object-format=sha1")
        fixture(repo, ())
        execute("git", "add", ".")
        execute("git", "-c", "user.name=Darshankumar Joshi", "-c", "user.email=darsh@darshj.ai",
                "commit", "-qm", "Local synthetic fixture")
        rows = []
        for case, changes in CASES.items():
            edits = fixture(repo, changes)
            for label, args in ARMS.items():
                arm = root / (case + "-" + label)
                arm.mkdir()
                provider = arm / "provider"
                provider.write_text(STUB, encoding="utf-8")
                provider.chmod(0o700)
                base = [binary, "review", "--provider-executable", provider, *args]
                plan = json.loads(execute(*base, "--preview"))
                require(not list(arm.glob("*.prompt")), "preview called provider")
                command = [*base, "--state-dir", arm / "state"]
                report = json.loads(execute(*command))
                require(report["prompt_plan"] == plan, "preview does not match live plan")
                saved = set(arm.glob("*.prompt"))
                require(len(saved) == 2 and len(report["attempts"]) == 2, "unexpected attempt count")
                repeated = json.loads(execute(*command))
                require(set(arm.glob("*.prompt")) == saved and repeated == report, "resume differed")
                roles = {}
                for file in saved:
                    raw = file.read_bytes()
                    prompt = raw.decode("utf-8")
                    role, = [r for r in ("correctness", "security") if "for " + r + " issues." in prompt]
                    meta = plan["roles"][role]
                    require(len(raw) == meta["prompt_bytes"], "size mismatch")
                    diff = prompt.split("\nDIFF BEGIN\n", 1)[1].split("\nDIFF END", 1)[0]
                    observed = Counter(line for line in diff.splitlines()
                                       if line.startswith(("+", "-"))
                                       and not line.startswith(("+++ ", "--- ")))
                    require(observed == edits, "changed lines differ")
                    require(bool(meta["selected"]) == (label == "with_cards"), "card selection")
                    roles[role] = {
                        "sha256": sha256(raw).hexdigest(), "bytes": len(raw),
                        "tokens": len(encoder.encode_ordinary(prompt)), "cards": meta["selected"],
                        "card_bytes": meta["knowledge_bytes"], "omitted": meta["omitted"],
                    }
                require(len(roles) == 2, "missing role")
                rows.append(dict(case=case, arm=label, replaced_lines=sum(edits.values()) // 2,
                                 diff_bytes=plan["diff_bytes"], calls=len(saved), resume_calls=0,
                                 prompt_bytes=sum(r["bytes"] for r in roles.values()),
                                 tokens=sum(r["tokens"] for r in roles.values()), roles=roles))
    return {"schema": "daf.prompt_fixture.v1", "encoding": encoder.name,
            "tiktoken": importlib.metadata.version("tiktoken"), "rows": rows}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="local daf executable")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    result = measure(args.binary.resolve(strict=True))
    if args.check:
        require(result == json.loads(GOLD.read_text()), "prompt evidence differs from reference")
        print("All 9 prompt cases verified, including hashes, changed lines and zero-call resume.")
    else:
        print(json.dumps(result, indent=2, sort_keys=True))
