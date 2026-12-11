# DAF graph benchmarks

## How much do independent waits overlap?

Run the same ten tasks through `daf_graph::GraphExecutor` with concurrency caps of one and four. From the repository root, run

```sh
cargo run --locked --release -q -p daf-benchmarks --example paired_graph -- 30 > paired.json
```

The argument sets the measured pairs per condition (1–1,000, default 30). For a quick check, use 2. Each condition discards two warmup pairs. Odd pairs run cap one first, even pairs run cap four first. The four conditions rotate every two rounds.

| Shape | Dependencies | Requested wait per task | Waves at cap 1 | Waves at cap 4 |
| --- | --- | --- | ---: | ---: |
| `chain` | Each task follows its predecessor | 0 or 10 ms | 10 | 10 |
| `fork_join` | Root → eight independent tasks → join | 0 or 10 ms | 10 | 4 |

The chain controls for work that cannot overlap. With 10 ms waits, the fork has two waves of four tasks between the root and join. That gives a nominal wait budget of 40 ms versus 100 ms serially. Actual times include timer granularity, scheduler load and executor costs. With zero delay, handlers skip the sleep and expose the cost of running the instrumented graph.

`Instant` measures only `executor.execute().await`, including planning, dispatch, waits and two synchronized trace writes per task. Each run gets a fresh graph clone and executor before timing. After timing, the example checks that all tasks started and finished once, dependencies finished before their consumers started, concurrency stayed within the cap and no task failed or was skipped. Any failed check aborts before emitting JSON.

The `daf.paired_graph.v1` report records the runtime, platform, caps, task count and sample counts. Each sample contains the shape, delay, pair, first cap, wall times in nanoseconds, peak overlapping handlers and completed waves for both caps. To calculate the median of within-pair speed ratios separately for each condition, run

```sh
python3 - <<'PY'
import json
from collections import defaultdict
from statistics import median

with open("paired.json") as source:
    report = json.load(source)
cells = defaultdict(list)
for row in report["samples"]:
    cells[row["shape"], row["delay_ms"]].append(row["serial_ns"] / row["bounded_ns"])
for (shape, delay), ratios in sorted(cells.items()):
    print(f"{shape} {delay} ms, {len(ratios)} pairs, median ratio {median(ratios):.3f}x")
PY
```

A ratio above one favors cap four. A single Tokio thread overlaps asynchronous waits, so a peak of four counts in-flight handlers. Both arms use DAF. These measurements cannot establish a speedup over other frameworks, model inference, or real agent sessions. For comparisons, save the raw JSON alongside the commit, `rustc -Vv`, CPU model and operating conditions.

## Graph operations

Smoke-test the Criterion cases, then collect operation timings locally with

```sh
cargo test --locked -p daf-benchmarks --bench graph_execution
cargo bench --locked -p daf-benchmarks --bench graph_execution
```

The `daf_graph/{chain,fork_join}` groups exercise graph construction, topological sort, wave planning at cap four, critical path and full breadth-first traversal at 10, 100 and 1,000 nodes. Each operation uses the public graph implementation. The earlier `BenchDag` measured a local substitute, so start a fresh baseline.

## What changes as the chain grows?

The follow-up runs chains of 10, 50, 100 and 200 immediate handlers at cap four. Each handler records its ID once. The example checks the complete sequence against the topological order after timing. It rotates the lengths between rounds and keeps eight times per length after two warmups.

```sh
cargo run --locked --release -q -p daf-benchmarks --example chain_scaling > scaling.json
```

Keep these observations separate from the paired experiment, which traces both entry and exit. The [research guide](../research/README.md) describes how to compare two implementations at a fixed cap.
