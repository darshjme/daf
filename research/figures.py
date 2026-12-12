"""Build the paper's SVG plots from verified observations, without plotting libraries."""

import argparse
import json
from html import escape
from pathlib import Path

ROOT = Path(__file__).resolve().parent
INK = "#152e48"
TEAL = "#00786c"
RUST = "#b54a20"
SLATE = "#445c70"
GRID = "#d3e0e5"
PALE = "#f1f6f8"


class Chart:
    def __init__(self, height, title):
        self.parts = [
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 700 {height}">',
            f'<title>{escape(title)}</title>',
            '<g font-family="Arial, Liberation Sans, sans-serif" font-size="15">',
        ]

    def text(self, x, y, value, color=INK, anchor="start", bold=False, size=15):
        weight = "bold" if bold else "normal"
        self.parts.append(
            f'<text x="{x}" y="{y}" text-anchor="{anchor}" fill="{color}" '
            f'font-weight="{weight}" font-size="{size}">{escape(str(value))}</text>'
        )

    def line(self, x1, y1, x2, y2, color=GRID, width=1):
        self.parts.append(
            f'<path d="M{x1},{y1} L{x2},{y2}" stroke="{color}" stroke-width="{width}"/>'
        )

    def dot(self, x, y, color, radius=4):
        self.parts.append(f'<circle cx="{x}" cy="{y}" r="{radius}" fill="{color}"/>')

    def rect(self, x, y, w, h, color, r=2):
        self.parts.append(
            f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{color}"/>'
        )

    def render(self):
        return "\n".join(self.parts + ["</g>", "</svg>", ""])


def blocks(rows):
    chart = Chart(264, "Parent time divided by revised time for each matched block")
    chart.text(0, 18, "Tasks", bold=True)
    chart.dot(112, 13, TEAL)
    chart.text(124, 18, "One block", SLATE)
    chart.line(236, 5, 236, 21, RUST, 3)
    chart.text(248, 18, "Median of six", SLATE)
    chart.text(698, 18, "Parent / revised", anchor="end", bold=True)

    def loc(ratio):
        return round(77 + (ratio - 1) * 84, 2)

    for i in range(1, 8):
        chart.line(loc(i), 35, loc(i), 231, SLATE if i == 1 else GRID)
        chart.text(loc(i), 255, f"{i}×", SLATE, "middle")
    for j, row in enumerate(rows):
        y = 59 + 49 * j
        chart.text(43, y + 5, row["nodes"], INK, "end", True)
        chart.line(77, y, 581, y)
        change = row["change"]
        for i, ratio in enumerate(change["ratios"]):
            chart.dot(loc(ratio), y - 15 + 6 * i, TEAL, 3)
        x = loc(change["median"])
        chart.line(x, y - 19, x, y + 19, RUST, 2)
        chart.text(698, y + 5, f'{change["median"]:.3f}×', INK, "end", True, 17)
    return chart.render()


def schedule():
    chart = Chart(232, "Nominal wait budget for ten equal waits, each lasting 10 ms")
    chart.text(0, 18, "One wave per column", bold=True)
    chart.text(696, 18, "Requested time", anchor="end", bold=True)
    for i in range(11):
        x = 142 + i * 45
        chart.line(x, 32, x, 199)
        chart.text(x, 220, str(i * 10), SLATE, "middle", size=14)
    for y, label, cap in [(51, "Chain", "either cap"), (96, "Fork", "cap 1"), (153, "Fork", "cap 4")]:
        chart.text(0, y - 1, label, bold=True)
        chart.text(0, y + 15, cap, SLATE, size=14)
        grouped = cap == "cap 4"
        tasks = ["R", *range(1, 9), "J"]
        for i, task in enumerate(tasks):
            col, lane = (i, 0)
            if grouped and 0 < i < 9:
                col, lane = 1 + (i - 1) // 4, ((i - 1) % 4 - 1.5) * 21
            elif grouped and i == 9:
                col = 3
            x = 144 + col * 45
            fill = TEAL if type(task) is int else INK
            chart.rect(x, y + lane - 9.5, 41, 19, fill)
            chart.text(x + 20.5, y + lane + 5, task, "white", "middle", True, 14)
        chart.text(696, y + 6, "40 ms" if grouped else "100 ms", INK, "end", True, 17)
    return chart.render()


def pairs(history):
    chart = Chart(337, "Historical elapsed seconds for each matched workflow pair")
    chart.text(0, 16, "Fixture / run", bold=True)
    for x, color, label in [(168, TEAL, "DAF"), (248, RUST, "Native")]:
        chart.dot(x, 11, color, 5)
        chart.text(x + 12, 16, label, color, bold=True)
    chart.text(696, 16, "Native / DAF", anchor="end", bold=True)
    chart.rect(0, 234, 700, 53, PALE)
    for i in range(0, 111, 20):
        x = 126 + 4.22 * i
        chart.line(x, 34, x, 289)
        chart.text(x, 309, i, SLATE, "middle")
    chart.text(342, 333, "Workflow time (seconds)", SLATE, "middle")
    rows = history["ledger"]["pairs"] + history["corrected_coding"]["pairs"]
    for j, row in enumerate(rows):
        y = 46 + j * 24 + (10 if j >= 8 else 0)
        label = " / ".join(map(str, row["key"])) if j < 8 else f'Coding {row["key"][0]}'
        chart.text(8, y + 5, label)
        a, b = [round(126 + 4.22 * row[k], 2) for k in ("daf", "native")]
        chart.line(a, y, b, y, "#b1c6cd", 2)
        chart.dot(a, y, TEAL, 5)
        chart.dot(b, y, RUST, 5)
        chart.text(692, y + 5, f'{row["ratio"]:.3f}×', INK, "end", True)
    return chart.render()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    data = json.loads((ROOT / "results.json").read_text())
    plots = {
        "blocks": blocks(data["scaling"]),
        "schedule": schedule(),
        "pairs": pairs(data["history"]),
    }
    for name, body in plots.items():
        dest = ROOT / "figures" / (name + ".svg")
        if args.check:
            if dest.read_text() != body:
                raise SystemExit(f"Stale figure {name}")
        else:
            dest.write_text(body)


if __name__ == "__main__":
    main()
