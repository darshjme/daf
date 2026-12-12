"""Run a fixed, order-balanced graph experiment with two prebuilt release trees."""
import argparse
import datetime
from hashlib import sha256
import json
from pathlib import Path
import platform
import subprocess
import sys

BLOCKS = 6
PAIRS = 8
TAGS = ("parent", "revised")
CHANGED = {"crates/daf-graph/src/executor.rs", "crates/daf-graph/src/scheduler.rs"}


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def sources(root):
    paths = [root / "Cargo.lock", root / "Cargo.toml", root / "rust-toolchain.toml"]
    for dirname in ("crates", "benchmarks"):
        for pattern in ("*.rs", "Cargo.toml"):
            paths.extend((root / dirname).rglob(pattern))
    return {p.relative_to(root).as_posix(): digest(p) for p in sorted(paths)}


def output(*command):
    return subprocess.check_output(command, text=True).strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("parent", type=Path)
    parser.add_argument("revised", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--scaling", action="store_true", help="run the chain length follow-up")
    args = parser.parse_args()
    if args.out.exists():
        parser.error("use a fresh output file")
    trees = dict(zip(TAGS, (args.parent, args.revised)))
    before, after = map(sources, trees.values())
    if {k for k in before.keys() | after.keys() if before.get(k) != after.get(k)} != CHANGED:
        parser.error("expected identical Rust sources and manifests except executor and scheduler")
    example = "chain_scaling" if args.scaling else "paired_graph"
    binaries = {k: p / "target/release/examples" / example for k, p in trees.items()}
    hashes = {k: digest(p) for k, p in binaries.items()}
    if hashes["parent"] == hashes["revised"]:
        parser.error("both executables are identical")
    mac = sys.platform == "darwin"
    report = {
        "schema": "daf.chain_blocks.v1" if args.scaling else "daf.graph_blocks.v1",
        "started": datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
        "system": {
            "os": platform.system(), "version": platform.mac_ver()[0] if mac else platform.release(),
            "machine": platform.machine(),
            "processor": output("sysctl", "-n", "machdep.cpu.brand_string") if mac else platform.processor(),
            "rustc": output("rustc", "--version"), "cargo": output("cargo", "--version"),
        },
        "executable_sha256": hashes,
        "source_sha256": {k: after[k] for k in ("Cargo.lock", "Cargo.toml",
                                               "benchmarks/src/lib.rs", f"benchmarks/examples/{example}.rs")},
        "implementation_sha256": {tag: {k: files[k] for k in sorted(CHANGED)}
                                  for tag, files in zip(TAGS, (before, after))},
        "blocks": [],
    }
    for block in range(BLOCKS):
        order = TAGS if block % 2 == 0 else TAGS[::-1]
        runs = []
        for tag in order:
            params = [] if args.scaling else [str(PAIRS)]
            data = json.loads(output(str(binaries[tag].resolve()), *params))
            if data["schema"] != f"daf.{example}.v1" or len(data["samples"]) != 4 * PAIRS:
                raise ValueError("unexpected experiment output")
            runs.append({"version": tag, "data": data})
        report["blocks"].append({"block": block + 1, "runs": runs})
        print(f"completed block {block+1}/{BLOCKS}", file=sys.stderr, flush=True)
    if hashes != {k: digest(p) for k, p in binaries.items()}:
        raise RuntimeError("binary changed during the study")
    report["finished"] = datetime.datetime.now().astimezone().isoformat(timespec="seconds")
    with args.out.open("x", encoding="utf-8") as dest:
        json.dump(report, dest, indent=2)
        dest.write("\n")


if __name__ == "__main__":
    main()
