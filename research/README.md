# Reproduce the DAF v1.3 paper

Read [Where DAF saves time](DAF-v1.3.pdf), download the [v1.3 evidence package from Zenodo](https://doi.org/10.5281/zenodo.25109379) or start with the offline checks below. Run commands in one Unix Bash session at the repository root or inside the extracted `DAF-v1.3/` directory. Stop if a command fails. The examples save new work in a temporary directory.

## Verify the frozen evidence

For an extracted ZIP, check the files against the included manifest first. On Linux, `sha256sum -c SHA256SUMS` also works. `VERSION.txt` identifies the three source revisions.

```bash
shasum -a 256 -c SHA256SUMS
```

For either distribution, Python 3.9 or later can verify the recorded results without downloads, model calls or Rust builds.

```bash
python3 -B research/analyze.py --check
python3 -B research/figures.py --check
python3 -B -m unittest discover -s research
```

The analysis validates 768 graph executions, 384 chain runs and 20 historical records. It checks ordering, counts, durations, wave and concurrency constraints, then compares the rebuilt statistics with [results.json](results.json). The figure check regenerates all three SVGs in memory. The tests include deliberately malformed observations.

### Historical workflows

The [historical evidence](evidence/historical/) comes from Darshankumar Joshi’s [v1.2 archive](https://doi.org/10.5281/zenodo.23862739), which retains the v1.1 records. The analysis checks the digest of `run-records.json`, reconstructs eight [ledger](evidence/historical/ledger-method.md) and two [corrected coding](evidence/historical/coding-method.md) pairs, and compares their timings and ratios to the archived summary. Each ratio divides native time by DAF time within a pair. The cohorts have different timing boundaries.

[Provenance](evidence/historical/provenance.json) describes the fields retained and the hashes of the original files. The curated records support arithmetic checks. They lack the raw events needed for independent regrading or replay. These runs predate the current CLI. See the [historical license](evidence/historical/LICENSE.txt) and [software license](../LICENSE).

## Prepare a fresh workspace

The remaining steps use Git, Cargo, Rust and `uv` as indicated. Dependency installs and the first tokenizer vocabulary load may require network access. No API key is needed. The recorded graph runs used Rust and Cargo 1.100.0 on an Apple M1 Max with arm64 macOS 26.6.2. The toolchain file follows stable, so check local versions when comparing measurements.

```bash
set -o pipefail
work="$(mktemp -d)"
echo "$work"
```

## Check the current CLI

Build from the **top-level** workspace. These fixtures use a temporary Git repository, a local mock executable and the embedded knowledge catalog.

```bash
cargo build --locked -p daf --bin daf --target-dir "$work/cli"
daf="$work/cli/debug/daf"
uv run --isolated --with tiktoken==0.14.0 python research/prompts.py "$daf" --check
python3 research/packing.py "$daf" --check
uv run --isolated --with opentelemetry-proto --with protobuf python research/verify_traces.py "$daf"
```

- The [prompt fixture](evidence/prompts.json) covers nine combinations of edit density and context settings. The fixture checks changed lines, prompt hashes, preview parity and zero extra calls on resume. `o200k_base` counts the two role prompts before provider processing. Billing and answer quality remain unmeasured.
- The [packing fixture](evidence/packing.json) covers 180 role, topic and byte-budget combinations. The checker compares DAF with ranked first-fit and exhaustive enumeration under the same mandatory first fitting card. A higher score means more rank weight fits the budget. It gives no estimate of defect detection.
- [Trace verification](verify_traces.py) uses `/bin/cat` and a local review fixture. It checks direct, shadow and review exports against OpenTelemetry protobuf definitions, then verifies that a resumed review emits no duplicate spans.

## Collect new graph measurements

Both variants must share the same harness and original lockfile. The top-level CLI changed dependencies after the graph experiments. Choose **one** source setup below before building. Use a fresh `work` directory for each repeat.

### From the evidence ZIP

```bash
cp -R graph-source "$work/revised"
cp -R "$work/revised" "$work/parent"
cp -R parent/. "$work/parent/"
```

### From a Git checkout

Use a checkout containing both pinned commits. Export the revised workspace once, then replace only the two implementation files in the comparison copy.

```bash
mkdir "$work/revised"
git archive 7135d84d795207b5aa06a1e24f7e9cdb180341b1 \
  Cargo.toml Cargo.lock rust-toolchain.toml LICENSE crates benchmarks examples proto tests \
  ':(exclude)crates/daf-transport/tests' | tar -xf - -C "$work/revised"
cp -R "$work/revised" "$work/parent"
git archive 7530bf2aed9207bd25b69460ddfec0ded06bb883 \
  crates/daf-graph/src/scheduler.rs crates/daf-graph/src/executor.rs \
  | tar -xf - -C "$work/parent"
```

### Build, collect and analyze

Keep the target directories separate. The collector checks both source trees, requires distinct executables and verifies their hashes again after the runs. Each output must be a new file. Keep the same machine and toolchain for both experiments.

```bash
for tree in "$work/parent" "$work/revised"
do
  cargo build --locked --release -p daf-benchmarks \
    --manifest-path "$tree/Cargo.toml" --target-dir "$tree/target" \
    --example paired_graph --example chain_scaling
done

python3 research/collect.py "$work/parent" "$work/revised" "$work/graph-blocks.json"
python3 research/collect.py "$work/parent" "$work/revised" "$work/chain-blocks.json" --scaling
python3 research/analyze.py "$work/graph-blocks.json" \
  --scaling "$work/chain-blocks.json" > "$work/results.json"
```

Both experiments alternate version order across six blocks. The [paired experiment](evidence/graph-blocks.json) compares concurrency caps 1 and 4 on ten-node chains and fork/join graphs with 0 or 10 ms handler delays. The [scaling experiment](evidence/chain-blocks.json) holds the cap at 4 and varies chain length from 10 to 200 nodes. Both use two warmups and eight measured rounds per condition per version in each block.

Within a graph pair, `cap_ratio` divides serial time by bounded time. Version comparisons divide the parent median by the revised median within each block. Compare the distributions in the new output. Elapsed times and binary hashes can vary between builds. Reserve `--check` for the frozen results.

## Rebuild the paper

This command uses the Typst 0.15.2 Python binding with a fixed Unix timestamp. The source requests Arial, Libertinus Serif and DejaVu Sans Mono. Font availability and versions can affect layout and byte identity. This rebuild uses the published statistics and figures.

```bash
uv run --isolated --with typst==0.15.2 python - "$work/DAF-v1.3.pdf" <<'PY'
import sys
import typst

typst.compile("research/paper.typ", output=sys.argv[1], timestamp=1797033600)
PY
cmp research/DAF-v1.3.pdf "$work/DAF-v1.3.pdf"
```

## Recreate the ZIP from Git

With the release commit checked out and both historical commits available locally, run the [packager](package.py). It reads committed Git objects, verifies both reports’ source and implementation hashes, refuses an existing output path and prints the ZIP SHA-256. The evidence ZIP omits Git metadata, TLS test fixtures, build outputs and dependency caches.

```bash
python3 research/package.py "$work/DAF-v1.3.zip"
```
