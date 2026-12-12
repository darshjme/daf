"""Check the published analysis using frozen inputs and in-memory mutations."""

import json
import subprocess
import sys
import unittest

import analyze


def report(kind):
    return json.loads((analyze.HERE / "evidence" / f"{kind}-blocks.json").read_text())


def first_run(data):
    return data["blocks"][0]["runs"][0]["data"]


class AnalysisTests(unittest.TestCase):
    def test_frozen_results(self):
        result = subprocess.run(
            [sys.executable, str(analyze.HERE / "analyze.py"), "--check"],
            capture_output=True, text=True,
        )
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_missing_block(self):
        for kind, summarize in (("graph", analyze.graph_results), ("chain", analyze.scaling_results)):
            with self.subTest(kind=kind):
                data = report(kind)
                data["blocks"].pop()
                with self.assertRaisesRegex(ValueError, "incomplete block count"):
                    summarize(data)

    def test_versions_must_alternate(self):
        data = report("graph")
        data["blocks"][1]["runs"].reverse()
        with self.assertRaisesRegex(ValueError, "block or version order"):
            analyze.graph_results(data)

    def test_duplicate_pair_keeps_row_count(self):
        data = report("graph")
        samples = first_run(data)["samples"]
        samples[4] = samples[0].copy()
        with self.assertRaisesRegex(ValueError, "invalid pair or order"):
            analyze.graph_results(data)

    def test_invalid_first_cap(self):
        data = report("graph")
        first_run(data)["samples"][4]["first_cap"] = 1
        with self.assertRaisesRegex(ValueError, "invalid pair or order"):
            analyze.graph_results(data)

    def test_positive_integer_nanoseconds_required(self):
        for field in ("serial_ns", "bounded_ns", "elapsed_ns"):
            scaling = field == "elapsed_ns"
            summarize = analyze.scaling_results if scaling else analyze.graph_results
            message = "invalid duration" if scaling else "invalid elapsed"
            for value in (0, -1, 1.5, True):
                with self.subTest(field=field, value=value):
                    data = report("chain" if scaling else "graph")
                    first_run(data)["samples"][0][field] = value
                    with self.assertRaisesRegex(ValueError, message):
                        summarize(data)

    def test_changed_concurrency_limit(self):
        data = report("graph")
        first_run(data)["bounded_cap"] = 8
        with self.assertRaisesRegex(ValueError, "invalid run settings"):
            analyze.graph_results(data)

    def test_impossible_peak_or_wave_count(self):
        # First measured round starts with the zero-delay fork, delayed chain and delayed fork.
        for index, field, value in (
            (0, "bounded_peak", 2), (1, "bounded_peak", 2),
            (2, "bounded_peak", 0), (2, "bounded_peak", 5), (2, "serial_peak", 2),
            (1, "bounded_waves", 4), (2, "bounded_waves", 10), (2, "serial_waves", 4),
        ):
            with self.subTest(index=index, field=field, value=value):
                data = report("graph")
                first_run(data)["samples"][index][field] = value
                with self.assertRaisesRegex(ValueError, "invalid peak|unexpected wave count"):
                    analyze.graph_results(data)

    def test_scaling_rotation(self):
        data = report("chain")
        samples = first_run(data)["samples"]
        samples[4], samples[5] = samples[5], samples[4]
        with self.assertRaisesRegex(ValueError, "invalid chain order"):
            analyze.scaling_results(data)

    def test_paired_and_cross_version_ratios(self):
        graph, chain = report("graph"), report("chain")
        for block in graph["blocks"]:
            revised = 2 ** (block["block"] - 1)
            for run in block["runs"]:
                for row in run["data"]["samples"]:
                    if row["shape"] == "chain" and row["delay_ms"] == 0:
                        if run["version"] == "parent":
                            row["serial_ns"] = 1 if row["pair"] <= 4 else 9
                            row["bounded_ns"] = 2 if row["pair"] <= 7 else 200
                        else:
                            row["serial_ns"], row["bounded_ns"] = revised, 1
        for block in chain["blocks"]:
            for run in block["runs"]:
                duration = 5 if run["version"] == "parent" else 2 ** (block["block"] - 1)
                for row in run["data"]["samples"]:
                    if row["nodes"] == 10:
                        row["elapsed_ns"] = duration

        cell = analyze.graph_results(graph)[0]
        scaling = analyze.scaling_results(chain)[0]
        # Parent cap ratios are four 1/2, three 9/2 and one 9/200 per block.
        self.assertEqual(cell["parent"]["cap_ratio"]["median"], 0.5)
        self.assertEqual(cell["bounded_change"]["ratios"], [2] * 6)
        # Parent block medians are 5. Revised medians double in each block.
        for change in (cell["serial_change"], scaling["change"]):
            self.assertEqual(change["ratios"], [5, 2.5, 1.25, 0.625, 0.3125, 0.15625])
            self.assertEqual(change["median"], 0.9375)


if __name__ == "__main__":
    unittest.main()
