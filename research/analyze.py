"""Validate every recorded pair, then rebuild the paper's descriptive statistics."""
import argparse
from collections import defaultdict
from hashlib import sha256
from itertools import product
import json
from math import isclose, isfinite
from pathlib import Path
from statistics import median, quantiles

from collect import BLOCKS, PAIRS, TAGS

HERE = Path(__file__).resolve().parent
HISTORY = HERE / "evidence/historical"
RECORDS_HASH = "f65790cf26858ac0b25251eff4d6803337ae8fcbb8cd9b179331806fb724985f"
CELLS = list(product((0, 10), ("chain", "fork_join")))
ARMS = ("serial", "bounded")


def check(ok, message):
    if not ok:
        raise ValueError(message)


def same(a, b):
    return isclose(a, b, abs_tol=1e-12, rel_tol=0)


def describe(numbers):
    q1, _, q3 = quantiles(numbers, method="inclusive")
    return dict(n=len(numbers), low=min(numbers), q1=q1, median=median(numbers),
                q3=q3, high=max(numbers))


def blocks(report, kind):
    check(report["schema"] == f"daf.{kind}_blocks.v1", "unknown block format")
    check(len(report["blocks"]) == BLOCKS, "incomplete block count")
    check(len({report["executable_sha256"][tag] for tag in TAGS}) == 2, "same binary")
    for index, block in enumerate(report["blocks"]):
        expected = TAGS[::-1] if index % 2 else TAGS
        check(block["block"] == index + 1 and
              tuple(run["version"] for run in block["runs"]) == expected, "block or version order")
        for run in block["runs"]:
            data = run["data"]
            check(data["runtime"] == "tokio_current_thread", "unexpected runtime")
            check(len(data["samples"]) == PAIRS * 4, "incomplete cell count")
            yield index, run["version"], data


def scaling_results(report):
    lengths = (10, 50, 100, 200)
    times = defaultdict(list)
    for i, tag, data in blocks(report, "chain"):
        check(data["schema"] == "daf.chain_scaling.v1" and data["cap"] == 4 and
              data["rounds"] == PAIRS and data["warmups"] == 2, "invalid scaling settings")
        for j, row in enumerate(data["samples"]):
            step, position = divmod(j, len(lengths))
            n = lengths[(position + step + 2) % len(lengths)]
            ns = row["elapsed_ns"]
            check(row["round"] == step + 1 and row["nodes"] == n, "invalid chain order")
            check(type(ns) is int and ns > 0, "invalid duration")
            times[n, tag, i].append(ns)
    results = []
    for n in lengths:
        changes = [median(times[n, "parent", i]) / median(times[n, "revised", i])
                   for i in range(BLOCKS)]
        cell = dict(nodes=n, simulated_before=n + n * (n + 1) // 2, simulated_after=n,
                    change=dict(ratios=changes, **describe(changes)))
        for tag in TAGS:
            cell[tag] = describe([v for i in range(BLOCKS) for v in times[n, tag, i]])
        results.append(cell)
    return results


def graph_results(report):
    by_cell = defaultdict(list)
    for index, tag, data in blocks(report, "graph"):
        header = dict(schema="daf.paired_graph.v1", nodes=10, serial_cap=1, bounded_cap=4,
                      pairs_per_cell=PAIRS, warmup_pairs_per_cell=2)
        check(all(data[key] == value for key, value in header.items()), "invalid run settings")
        for j, row in enumerate(data["samples"]):
            step, position = divmod(j, len(CELLS))
            # Two warmups precede the first measured round. Rotate after every two rounds.
            delay, shape = CELLS[(position + 1 + step // 2) % len(CELLS)]
            check((row["delay_ms"], row["shape"], row["pair"], row["first_cap"]) ==
                  (delay, shape, step + 1, 4 if step % 2 else 1), "invalid pair or order")
            fork = shape == "fork_join"
            check(row["serial_waves"] == 10 and row["bounded_waves"] == (4 if fork else 10),
                  "unexpected wave count")
            check(row["serial_peak"] == 1 and type(row["bounded_peak"]) is int and
                  1 <= row["bounded_peak"] <= (4 if fork and delay else 1), "invalid peak")
            for arm in ARMS:
                ns = row[arm + "_ns"]
                check(type(ns) is int and ns > 0, "invalid elapsed time")
            by_cell[delay, shape, tag, index].append(row)
    results = []
    for delay, shape in CELLS:
        cell = dict(delay_ms=delay, shape=shape)
        for tag in TAGS:
            groups = [by_cell[delay, shape, tag, i] for i in range(BLOCKS)]
            check(all(len(g) == PAIRS for g in groups), "incomplete cell")
            rows = [r for g in groups for r in g]
            times = {arm + "_ns": describe([r[arm + "_ns"] for r in rows]) for arm in ARMS}
            cell[tag] = dict(**times,
                             peaks=sorted({r["bounded_peak"] for r in rows}),
                             cap_ratio=describe([r["serial_ns"] / r["bounded_ns"] for r in rows]))
        for arm in ARMS:
            block_ratios = []
            for i in range(BLOCKS):
                a, b = [median(r[arm + "_ns"] for r in by_cell[delay, shape, t, i]) for t in TAGS]
                block_ratios.append(a / b)
            cell[arm + "_change"] = dict(ratios=block_ratios, **describe(block_ratios))
        results.append(cell)
    return results


def historical_results():
    raw = (HISTORY / "run-records.json").read_bytes()
    check(sha256(raw).hexdigest() == RECORDS_HASH, "archive record digest mismatch")
    reference = json.loads((HISTORY / "benchmark-summary.json").read_text())
    records = json.loads(raw)
    check(len(records) == len({r["run_id"] for r in records}) == 20, "missing or repeated run")
    groups = {"ledger": list(product(range(201, 205), (1, 2))), "corrected_coding": [(1,), (2,)]}
    values = {}
    for r in records:
        cohort, arm = r["cohort"], r["arm"]
        check(cohort in groups and arm in ("native", "daf"), "unknown record")
        check(r["execution_exit_code"] == 0 and r["configuration_valid"] is True, "invalid run")
        if cohort == "ledger":
            key = (r["seed"], r["repeat"])
            check(r["correct"] and r["answer_correct"] and r["execution_completed"] and
                  r["node_correct"] == dict(A=True, B=True, C=True) and all(r["checks"].values()),
                  "ledger checks")
        else:
            key = (r["pair"],)
            check(r["passed"] and r["execution_ok"] and r["behavior_pass"] and
                  r["snapshot_unchanged"] and r["historical_behavior_cases_passed"] == 187 and
                  r["leaf_overlap"], "coding checks")
        seconds = r["execution_seconds"]
        idx = cohort, key, arm
        check(idx not in values and key in groups[cohort], "invalid pair key")
        check(isfinite(seconds) and seconds > 0, "invalid duration")
        values[idx] = seconds
    results = {}
    for cohort, keys in groups.items():
        archive = reference[cohort]
        check(len(archive["pairs"]) == len(keys), "archive pair count")
        pairs = []
        for key, old in zip(keys, archive["pairs"]):
            native, daf = (values[cohort, key, arm] for arm in ("native", "daf"))
            ratio = native / daf
            check(key == ((old["pair"],) if len(key) == 1 else (old["seed"], old["repeat"])),
                  "identity mismatch")
            check(same(native, old["native_seconds"]) and same(daf, old["daf_seconds"]) and
                  same(ratio, old.get("ratio", old.get("paired_latency_ratio"))), "pair mismatch")
            pairs.append(dict(key=list(key), native=native, daf=daf, ratio=ratio, gap=native - daf))
        results[cohort] = dict(pairs=pairs, **{k: describe([p[k] for p in pairs])
                                               for k in ("native", "daf", "ratio", "gap")})
        check(same(results[cohort]["ratio"]["median"], archive.get("median_paired_latency_ratio",
                   archive.get("median_paired_native_over_daf"))), "median mismatch")
    ledger = results["ledger"]
    ledger["fixtures"] = [
        dict(seed=s,
             median=median(p["ratio"] for p in ledger["pairs"] if p["key"][0] == s),
             omit=median(p["ratio"] for p in ledger["pairs"] if p["key"][0] != s))
        for s in range(201, 205)]
    ledger["median_of_fixture_medians"] = median(f["median"] for f in ledger["fixtures"])
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("data", nargs="?", type=Path, default=HERE / "evidence/graph-blocks.json")
    parser.add_argument("--scaling", type=Path, default=HERE / "evidence/chain-blocks.json")
    parser.add_argument("--check", action="store_true", help="compare against frozen results")
    args = parser.parse_args()
    raw = args.data.read_bytes()
    extra = args.scaling.read_bytes()
    graph, scaling = json.loads(raw), json.loads(extra)
    check(graph["implementation_sha256"] == scaling["implementation_sha256"], "different sources")
    check(graph["system"] == scaling["system"], "different systems")
    result = dict(graph_sha256=sha256(raw).hexdigest(), graph=graph_results(graph),
                  chain_sha256=sha256(extra).hexdigest(), scaling=scaling_results(scaling),
                  history=historical_results())
    rendered = json.dumps(result, indent=2, sort_keys=True, allow_nan=False) + "\n"
    if args.check:
        check(rendered == (HERE / "results.json").read_text(), "results do not match")
        print("Verified 768 paired-experiment executions, 384 chain runs and 20 historical records.")
    else:
        print(rendered, end="")


if __name__ == "__main__":
    main()
