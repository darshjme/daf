# AI-assisted mathematics and DAF review context

Selected evidence reviewed on 12 December 2026.

DAF has a small optimization problem with a checkable answer. After matching
reference cards to a review, which whole cards should fit in the prompt?
The [selector](../crates/daf-review/src/context.rs) uses classical
[0/1 knapsack](https://ocw.mit.edu/courses/6-006-introduction-to-algorithms-fall-2011/95e744ee64464cb6bc8f8264faeea080_MIT6_006F11_rec21.pdf).
The useful lesson from recent AI results is how to separate a proposed
solution, a check of that solution and a claim about its practical value.

## A counterexample you can check by hand

The [selector](../crates/daf-review/src/context.rs) reserves the frame,
counts each escaped JSON line and its newline in UTF-8 bytes, and filters
out duplicates and cards that cannot fit on their own. Among the remaining
`n` ranked cards, keep the first and assign scores `n, n−1, …, 1`.

Consider five cards after framing, with a budget of eight equal units of space.

| Card | A | B | C | D | E |
|---|---:|---:|---:|---:|---:|
| Cost | 2 | 6 | 2 | 2 | 2 |
| Score | 5 | 4 | 3 | 2 | 1 |

Taking the first card that fits at each step gives A+B, scoring **9**.
A+C+D+E scores **11** at the same cost. This is optimal under the rule
that A stays. B would use all remaining space. Without B, all three
smaller cards fit and each adds positive value.

For each remaining card of cost `c` and value `v`, compare skipping it
with taking it. Given an available budget `b ≥ c`, the new best score is
`max(previous[b], v + previous[b−c])`. For `b < c` keep the old score.
These cases exhaust all feasible subsets. Reading from the previous row
prevents double counting. [DAF](../crates/daf-review/src/context.rs)
does this in place by visiting budgets in descending order.
The [standard dynamic program](https://ocw.mit.edu/courses/6-006-introduction-to-algorithms-fall-2011/95e744ee64464cb6bc8f8264faeea080_MIT6_006F11_rec21.pdf)
takes `O(nB)` time for integer capacity `B`, so increasing the byte budget
can increase selection time.

## What changed on the built-in cards

The [offline fixture](../research/packing.py) runs `daf knowledge` with
explicit topics and no paths. It sorts the topics in each of the five
packs and splits software into groups of 16 and one. Six groups, two
roles and 15 budgets from 512 to 4,096 bytes in steps of 256 produce
[180 recorded cases](../research/evidence/packing.json). Reproduce them
from the repository root with a local CLI build.

```sh
python3 research/packing.py target/debug/daf --check
```

All 180 selections matched an exhaustive search for the best score.
Thirty had no candidates and 85 could fit every eligible card. Of the
65 constrained cases, 64 gave the same selection as ranked first-fit.
Only science correctness at 1,024 bytes changed.

| Strategy | Topics selected in that case | Rank points | Framed bytes |
|---|---|---:|---:|
| Ranked first-fit | Astrophysics, bionics | 21 | 749 |
| DAF | Astrophysics, chemistry, cryogenics | 28 | 1,023 |

The additional card cost 274 bytes. Rank points measure a preference
among a fixed set of candidates. Two nearly identical cards can both
score well. To test practical value, replay the same diffs with greedy
and exact selection, hold the model and instructions fixed, and record
provider token counts, elapsed time, seeded defects found and false alarms
on clean controls.

## Evidence from research mathematics

The [Erdős contributions wiki](https://github.com/teorth/erdosproblems/wiki/AI-contributions-to-Erd%C5%91s-problems)
stopped updating on 30 June 2026. It records an incorrect attempt on #11
and a Lean solution of #397 with a 2012 competition precedent. Correctness
and novelty need separate checks. [Epoch’s FrontierMath Erdős tracker](https://epoch.ai/benchmarks/frontiermath-erdos)
covers a selected set of 68 problems. Its manually maintained solutions
section dates to 29 October. Neither source gives a general success rate.

**Distinct subset sums, Erdős #1.** Suppose every subset of `n` positive
integers up to `N` has a different sum. Must `N` exceed some fixed
positive fraction of `2ⁿ`? [The Lean disproof](https://github.com/tadamcz/erdos1)
allows arbitrarily small fractions for sufficiently large examples. The
proof gives no threshold for how large. Tom Adamczewski and Thomas Bloom’s
[benchmark](https://epoch.ai/benchmarks/frontiermath-erdos) credits GPT-6
Astra with the proof. The repository separates the intended statement
from the proof and checks agreement with Comparator. A similar safeguard
for DAF is to write the exhaustive scorer independently of the optimizer.

**Unit distances, Erdős #90.** How many pairs among `n` points in the plane
can lie exactly one unit apart? [OpenAI’s model](https://openai.com/index/model-disproves-discrete-geometry-conjecture/)
found a construction beating `n^(1+δ)` for a fixed positive `δ` and
arbitrarily large `n`. [Will Sawin](https://arxiv.org/abs/2605.20579)
credits Lijie Chen with the model run and Mark Sellke and Mehtaab Sawhney
with checking it. Sawin strengthened the bound to more than `n^1.014`.
This rules out `n^(1+o(1))` as an upper bound while leaving room to
improve the construction.

**Distance products, 1 December preprint.** [Dave Goel](https://arxiv.org/abs/2612.02528)
reports that in dimensions three and higher, the region where the product
of distances to fixed marks is at most one has greatest volume exactly
when the marks coincide. Then the region is the unit ball because
`rⁿ ≤ 1` means `r ≤ 1`. Goel describes steering Gemini, Claude and ChatGPT
and reports Lean verification. The paper challenges an older published
claim about two marks in three dimensions. This survey did not replay
the Lean proofs or independently adjudicate that dispute.

## Search for programs and check their outputs

**Combinatorics.** [DeepMind’s FunSearch team](https://deepmind.google/blog/funsearch-making-new-discoveries-in-mathematical-sciences-using-large-language-models/)
searched for programs constructing large sets with no three collinear
points. We checked their [512 published points](https://raw.githubusercontent.com/google-deepmind/funsearch/cc53f274237d7ab05c19df939edbc1f9616a7c19/cap_set/n8_size512.txt)
in eight dimensions over the field of three elements. For distinct `x,y`
the third point on their line is `x + 2(y−x) = −x−y` modulo three.
All 130,816 pairs passed. This establishes a lower bound of 512. To
reproduce it, save the linked data as `n8_size512.txt` and run Python 3.

```python
from itertools import combinations
from json import loads
from pathlib import Path

rows = Path("n8_size512.txt").read_text().splitlines()
points = {tuple(loads(row)) for row in rows}
assert len(rows) == len(points) == 512
assert all(len(x) == 8 and set(x) <= {0, 1, 2} for x in points)
for x, y in combinations(points, 2):
    assert tuple((-a-b) % 3 for a, b in zip(x, y)) not in points
```

**Online bin packing.** [FunSearch](https://deepmind.google/blog/funsearch-making-new-discoveries-in-mathematical-sciences-using-large-language-models/)
found heuristics that used fewer bins on tested inputs. Its [released
evaluation suite](https://github.com/google-deepmind/funsearch) lets readers
test the rules. Each arriving item needs a bin. DAF sees a complete list
and can omit cards. A future streaming scheduler could compare placement
rules on held-out traces, including rare oversized jobs.

**Program optimization.** [AlphaDev](https://deepmind.google/blog/alphadev-discovers-faster-sorting-algorithms/)
searched instruction sequences for short sorts. The team checked outputs,
measured performance and translated selected algorithms into C++ for LLVM
libc++. For DAF, benchmark the packing routine separately from complete
reviews. A faster local loop can leave end-to-end latency unchanged.
