#set document(
  title: "Where DAF saves time",
  author: "Darshankumar Joshi",
  description: "Wave planning, bounded concurrency and evidence from fixed agent workflows. Research manuscript v1.3.",
  keywords: ("DAF", "graph scheduling", "latency", "coordination", "reproducibility"),
  date: datetime(year: 2026, month: 12, day: 12),
)
#let ink = rgb("#142f49")
#let body = rgb("#1e3445")
#let muted = rgb("#475e70")
#let teal = rgb("#006e63")
#let pale = rgb("#eff6f6")
#let hair = rgb("#c9d9de")
#let amber = rgb("#a93e19")
#let sans = "Arial"
#let small(content) = text(font: sans, size: 8.8pt, fill: muted, content)
#let label(content) = text(font: sans, size: 8.35pt, weight: "bold", fill: teal, tracking: 0.85pt, upper(content))
#set page(
  paper: "a4",
  margin: (left: 56pt, right: 56pt, top: 65pt, bottom: 62pt),
  header: [
    #label[DAF / systems research] #h(1fr) #small[Darshankumar Joshi  /  December 2026]
    #v(-4pt)
    #line(length: 100%, stroke: 0.6pt + hair)
  ],
  footer: [
    #line(length: 100%, stroke: 0.6pt + hair)
    #v(-4pt)
    #small[Working paper  ·  v1.3  ·  12 December 2026] #h(1fr) #small[#context counter(page).display("1 / 1", both: true)]
  ],
)
#set text(font: "Libertinus Serif", size: 11.6pt, fill: body, lang: "en")
#set par(leading: 0.57em, spacing: 0.82em, justify: false)
#show raw: set text(font: "DejaVu Sans Mono", size: 0.81em, fill: ink)
#show link: set text(fill: teal)
#show heading: set text(font: sans, fill: ink)
#show heading.where(level: 1): set text(size: 22.5pt, tracking: -0.35pt)
#show heading.where(level: 2): set text(size: 13.25pt)
#show heading.where(level: 2): set block(above: 16pt, below: 7pt)
#let section(id, area, title) = {
  label(id + "   /   " + area)
  v(2pt)
  heading(level: 1, title)
}
#let note(title, content) = block(
  width: 100%, inset: (x: 14pt, y: 11pt), fill: pale, stroke: (left: 2.6pt + teal),
  above: 14pt, below: 12pt, breakable: false,
)[
  #set par(leading: 0.48em, spacing: 6pt)
  #text(font: sans, size: 10.1pt, weight: "bold", fill: teal, title)\
  #text(size: 11pt, content)
]
#let cap(num, content) = block(above: 6pt, below: 11pt)[
  #set par(leading: 4pt)
  #small[#text(fill: ink, weight: "bold", num) #h(3pt) #content]
]
#let tab(cols, ..cells) = block(above: 10pt, below: 6pt)[
  #set text(font: sans, size: 9.45pt, fill: ink)
  #set par(leading: 4pt)
  #show table.cell.where(y: 0): set text(weight: "bold", fill: white)
  #table(
    columns: cols, align: (x, y) => if x == 0 {left + horizon} else {right + horizon},
    inset: (x: 7pt, y: 6pt), stroke: none,
    fill: (x, y) => if y == 0 {ink} else if calc.odd(y) {pale} else {rgb("#f9fbfc")},
    ..cells,
  )
]
#let flow(items) = block(above: 10pt, below: 7pt)[
  #set text(font: sans, size: 9.5pt, weight: "bold", fill: white)
  #set par(leading: 3pt)
  #grid(
    columns: (1fr, 20pt, 1fr, 20pt, 1fr, 20pt, 1fr), align: center + horizon,
    ..items.enumerate().map(((i, it)) =>
      block(width: 100%, inset: (x: 3pt, y: 9pt), radius: 2pt, fill: if calc.even(i) {ink} else {teal}, it)
    ).intersperse(text(fill: teal, size: 15pt)[→]),
  )
]
#let v12 = "https://doi.org/10.5281/zenodo.23862739"
#let v11 = "https://doi.org/10.5281/zenodo.23772808"
#let repo = "https://github.com/darshjme/daf"
#let data = json("results.json")
#let dec(x, digits: 3) = {
  let parts = str(calc.round(x, digits: digits)).split(".")
  let frac = parts.at(1, default: "")
  parts.first() + "." + frac + "0" * (digits - frac.len())
}

#v(5pt)
#label[Research article    /    Execution systems]
#v(5pt)
#text(font: sans, weight: "bold", size: 35pt, tracking: -0.8pt, fill: ink)[Where DAF saves time]
#v(1pt)
#text(size: 18pt, fill: teal)[Wave planning, bounded concurrency and the limits of a fixed agent workflow comparison]
#v(9pt)
#text(font: sans, size: 11pt, weight: "bold", fill: ink)[Darshankumar Joshi] #h(8pt) #small[Independent researcher]
#v(-4pt)
#small[#link("mailto:darshjme@gmail.com")[darshjme\@gmail.com]   ·   #link(repo)[Repository]   ·   #link("https://doi.org/10.5281/zenodo.25109379")[10.5281/zenodo.25109379]]
#v(5pt)
#line(length: 100%, stroke: 1pt + teal)

== Abstract

A workflow can finish sooner when independent operations wait together. It can also finish sooner when the scheduler spends less time preparing each operation. Darshj’s Agent Framework (DAF) offers a way to measure these effects separately. I replaced a benchmark of a substitute graph with runs of the Rust executor and changed how it chooses work after each wave.

In a study of 768 ten-task executions across two versions, raising the concurrency cap from one to four gave a median paired time ratio of *2.514×* for a fork with 10 ms waits and *0.999×* for a chain on the revised executor. At a fixed cap of four, both versions took similar time on those waiting workloads. An exploratory follow-up of 384 executions found a larger implementation difference on long chains of immediate handlers. At 200 tasks, the median parent-to-revised ratio across six blocks was *5.926×* on one machine.

I also reconstructed ten historical Codex workflow pairs. Their latency ratios exceed the upper bound for overlapping two unchanged leaves with equal serial work. The archived comparisons therefore leave the source of the remaining difference unresolved. In a separate test with a local stub, narrower review context cut proxy token counts by 0–53% across three synthetic layouts. No new inference was run.

== Three questions, three comparisons

#tab((1fr, auto, auto),
  [Question], [Held fixed], [Time ratio],
  [Can independent waits overlap?], [Executor version], [Cap 1 / cap 4],
  [Does less planning help?], [Graph and cap], [Parent / revised],
  [How did the archived runs differ?], [Task and repeat], [Native / DAF],
)
#cap("Table 1.", [Each ratio divides elapsed times. A value above one favors the denominator. The three estimates answer different questions and cannot be multiplied.])

#note([Scope of the evidence], [The local runs exercise scheduling and asynchronous timers. The historical runs include model calls. None of these comparisons measures a change in model inference speed, billed cost or general agent quality.])

#pagebreak()
#section("01", "Implementation", "Plan once, then use the live graph")

DAF represents dependencies as a directed acyclic graph. A task is ready when its dependency conditions permit it to run. The executor dispatches a bounded set of ready tasks, called a *wave*, and waits for the wave to finish before selecting the next one. A task that finishes early can therefore leave capacity idle until its slowest peer returns.

== Where the redundant work occurred

The parent implementation simulated a successful run to estimate progress. Before every dispatch it cloned the remaining graph, simulated the rest of the schedule again and used only its first wave. Even the final check for an empty schedule called the planner.

#flow(([Forecast once\ for progress], [Select ready\ tasks up to cap], [Dispatch and\ await the wave], [Record results\ and skips]))
#cap("Figure 1.", [Revised execution. After recording outcomes, the executor returns to selection. The one-time forecast can be discarded as soon as its estimated wave count is known.])

The public planner and the live executor now share `next_wave`. It orders ready tasks by descending priority and then by ascending name, applies the cap and estimates the duration of the selected wave. Each live selection follows propagation of impossible branches. A failed dependency can activate a recovery task that a success forecast would omit.

== Counting work that disappears

For a successful chain of $n$ tasks, the first forecast simulates $n$ completions. The parent then simulates $n, n - 1, dots, 1$ more completions. The revised executor retains only the initial forecast. If $C$ counts simulated completions, then

$ C_"parent" = n + sum_(k=1)^n k = n + (n(n+1))/2, quad C_"revised" = n. $

#tab((1fr, auto, auto, auto),
  [Successful graph], [Wave sizes], [Parent], [Revised],
  [Chain, 10 tasks], [10 waves of 1], [65], [10],
  [Fork, 10 tasks at cap 4], [1, 4, 4, 1], [35], [10],
  [Chain, 200 tasks], [200 waves of 1], [20,300], [200],
)
#cap("Table 2.", [Derived counts, excluding live task completions. The fork contributes 10 initial simulations and then 10, 9, 5 and 1 for its remaining waves.])

Readiness checks, graph scans, state transitions, locking and task dispatch remain. A count of simulated completions cannot establish the runtime complexity of the whole executor or predict an elapsed-time ratio.

#note([Why a fixed replay would be wrong], [A regression test forces a failure and checks that the executor takes an extra recovery wave. The progress estimate grows when execution outlasts the forecast. The final count reflects the waves actually run.])

#pagebreak()
#section("02", "Experimental design", "Give the scheduler a control")

Both graph shapes contain ten tasks. In the chain, every task after the first depends on its predecessor. In the fork, a root R releases eight independent tasks. A join J depends on all eight. Handlers either return immediately or request a 10 ms asynchronous sleep. A zero-delay handler skips the sleep entirely.

#image("figures/schedule.svg", width: 100%, alt: "The chain and serial fork take ten nominal wait intervals. At cap four the fork takes one root interval, two groups of four intervals and one join interval.")
#cap("Figure 2.", [Idealized schedules for a 10 ms request per task. Each colored rectangle is one task. Horizontal position shows requested time in milliseconds. These are budgets before timer and runtime overhead.])

== What the clock includes

Each observation starts with a fresh graph clone and executor. Rust’s `Instant` brackets `executor.execute().await`, including the initial forecast, dispatch, waits, progress handling and two synchronized trace writes per task. Fixture construction, the initial clone, executor setup, validation and JSON serialization are outside the clock.

After timing, the harness checks that all ten handlers entered and exited exactly once, that every predecessor finished before its consumer started, and that the active count respected the cap. It also requires ten successful completions with no skips or failures. A failed assertion aborts the run.

== How the comparisons were balanced

Each of six blocks launches one process per version. The parent runs first in odd blocks and second in even blocks. Each process discards two warmup pairs per condition, then retains eight pairs. Cap one runs first in odd pairs and cap four in even pairs. The four shape and delay combinations rotate every two rounds.

Each condition therefore contributes 48 pairs per version. Counting both caps gives $6 times 2 times 4 times 8 times 2 = 768$ timed executions. The 192 warmup executions are excluded. One current-thread Tokio runtime drives each process. Several sleeps can be pending on that thread at once.

#note([What the schedule predicts], [For equal waits and negligible other costs, the chain needs ten intervals at either cap. The fork needs ten at cap one and four at cap four. The nominal ratios are 1 and 2.5. Neither budget describes immediate handlers.])
#pagebreak()
#section("03", "Results", "When four slots actually help")

#let shape(r) = if r.shape == "chain" {"Chain"} else {"Fork"}
#let fmt(t, d: 3) = dec(t, digits: d)
#let interval(s) = [#fmt(s.low)–#fmt(s.high)]
#let qrange(s) = [#fmt(s.q1)–#fmt(s.q3)]
#let ms(s) = dec(s.median / 1000000)
#let ratio(s) = [#dec(s.median)×]
#let waitrows = data.graph.map(r => {
  let a = r.revised
  ([#shape(r) · #r.delay_ms ms], [#ms(a.serial_ns)], [#ms(a.bounded_ns)],
   [*#ratio(a.cap_ratio)*], qrange(a.cap_ratio), [#a.peaks.first()])
}).flatten()

With an asynchronous wait at each task, the revised executor took a median of about 130 ms to run the fork serially and 51 ms at cap four. All 48 bounded runs reached four active handlers. On the chain only one handler could run at a time, and the paired time ratio was close to one.

#tab((1fr, auto, auto, auto, auto, auto),
  [Shape · wait], [Cap 1 (ms)], [Cap 4 (ms)], [Ratio], [Middle 50%], [Peak],
  ..waitrows,
)
#cap("Table 3.", [Revised executor. The two times are medians of 48 runs per cap. Ratio and quartiles summarize the 48 within-pair divisions. Peak counts overlapping handlers at cap four.])

== Why the zero-wait fork is informative

The zero-wait fork took fewer waves at cap four, yet the peak count was one. An immediate handler finished before the next entered on the single runtime thread. Batching still reduces the number of wave boundaries and associated bookkeeping. The clock combines these costs, so it cannot say which operation dominates.

The short runs were noisy. The zero-wait fork’s paired ratios ranged from 0.914 to 32.390, including a serial execution of 4.744 ms. Every observation remains in the analysis. Timer resolution, runtime overhead and host load can also make a 10 ms sleep take longer than requested.

== Hold the cap fixed to test the code change

#tab((1fr, auto, auto, auto, auto),
  [Shape · wait], [Cap 1 ratio], [Block range], [Cap 4 ratio], [Block range],
  ..data.graph.map(r => (
    [#shape(r) · #r.delay_ms ms], ratio(r.serial_change), interval(r.serial_change),
    [*#ratio(r.bounded_change)*], interval(r.bounded_change)
  )).flatten(),
)
#cap("Table 4.", [Parent / revised. Within each block, divide the two version medians at the same cap. Report the median of these six ratios and their full range. Each version median uses eight runs.])

The parent executor already achieved a #ratio(data.graph.last().parent.cap_ratio) median cap ratio on the waiting fork. At cap four, the six parent-to-revised ratios for this fork straddled one. The data support useful overlap in both implementations. They leave any small effect of the revision on waiting tasks uncertain.

#note([Why the two tables use different statistics], [Caps alternate within one process, so each pair supplies a direct comparison. Versions run in separate processes. Matching their block medians avoids treating observations from different processes as simultaneous pairs.])

#pagebreak()
#section("04", "Exploratory follow-up", "Longer chains expose planning costs")

The ten-task results left a practical question. If a graph has many waves and almost no work per task, how much elapsed time can repeated planning consume? I chose four chain lengths after seeing the first experiment. Every task depends on its predecessor, so extra slots cannot help.

#image("figures/blocks.svg", width: 100%, alt: "Six block ratios per length increase from around 1.17 at ten tasks to around 5.93 at two hundred tasks. All lie above one.")
#cap("Figure 3.", [Every dot compares two version medians within one block at cap four. Within each row, dots run from block one at the top to block six at the bottom. The vertical orange line marks the median ratio. The 1× gridline indicates equal elapsed time.])

#tab((1fr, auto, auto, auto, auto),
  [Chain length], [Parent (ms)], [Revised (ms)], [Block ratio], [Block range],
  ..data.scaling.map(r => (
    [#r.nodes tasks], ms(r.parent), ms(r.revised), [*#ratio(r.change)*], interval(r.change)
  )).flatten(),
)
#cap("Table 5.", [Times pool 48 observations per version and length. The ratio uses the six block comparisons in Figure 3. Dividing the displayed time medians gives a different statistic.])

== What changed in the follow-up

Each immediate handler appends its identifier to a preallocated trace once. After execution, the harness requires the exact topological sequence, one wave per task and complete success. Each process rotates lengths by one position per round. Two warmups precede eight timed rounds at each length. The same six-block order gives 384 recorded runs and 96 warmups.

The shorter trace and different run order make the ten-task row a separate measurement. It is excluded from Table 3. At 200 tasks, all six blocks favored the revision, including blocks in both execution orders. The pooled time medians differ by about 18.75 ms.

#note([Practical implication], [A long dependency chain can benefit from less planning even when it offers no parallelism. An application spending seconds per model call may barely register a saving of milliseconds. Measure its actual task mix before predicting an end-to-end gain.])

#pagebreak()
#section("05", "Earlier evidence", "Two ways to coordinate three workers")

The archived Codex study compared complete workflows #link(v11)[(Joshi, v1.1)]. Both configurations assigned two independent tasks A and B, followed by C after both results were available. The recorded model target was GPT-6 Astra at medium effort. Contexts differed. Both workflows had a 900 s budget. Only DAF imposed per-child guards of 240 s for ledger and 300 s for coding.

*Native.* A model coordinator launched two native subagents, waited for their results and delegated synthesis or review to a third. It was instructed to pass through the answers without solving or correcting them.

*DAF.* An experimental Rust adapter scheduled the dependencies directly. It exchanged framed DDAL messages over loopback TCP, reopened Sled stores to retrieve results and invoked a fresh Codex CLI session per worker. A fixed graph made it possible to encode the dispatch decisions in advance.

#image("figures/pairs.svg", width: 100%, alt: "All eight ledger pairs and both corrected coding pairs have lower recorded DAF times than native times. Ratios vary from 2.374 to 4.101.")
#cap("Figure 4.", [Twenty retained runs. Each row joins one task-matched pair. Ledger labels give seed and repeat. The shaded rows show two runs of the same corrected coding workload. The endpoints use different timing boundaries across cohorts.])

#tab((1fr, auto, auto, auto, auto),
  [Cohort], [Native (s)], [DAF (s)], [Paired ratio], [Paired gap (s)],
  ..("ledger", "corrected_coding").map(k => {
    let r = data.history.at(k)
    let title = if k == "ledger" {"Ledger (8 pairs)"} else {"Coding (2 pairs)"}
    (title, dec(r.native.median), dec(r.daf.median), [*#ratio(r.ratio)*], dec(r.gap.median))
  }).flatten(),
)
#cap("Table 6.", [Arm medians, median of native time divided by DAF time within each pair, and median of the within-pair differences. All ten pairs meet the archived inclusion checks.])

The ledger clock covered process launch through final return. Coding also included decoding, ownership validation and file materialization. Behavioral tests were outside the coding clock. These cohorts remain separate. Reconstructing these figures from sanitized records checks the arithmetic. It cannot rerun the original grader or recover encrypted instructions.

#pagebreak()
#section("06", "Interpretation", "Can overlap explain the entire gap?")

Let $a$ and $b$ be unchanged durations for two independent leaves. Let $c$ include the same nonnegative serial work in both arms, including the dependent task. Give the parallel arm perfect overlap and the sequential arm none. For positive total elapsed time, the largest possible ratio under those assumptions is

$ S = (a + b + c) / (max(a, b) + c) <= (2 max(a, b) + c) / (max(a, b) + c) <= 2. $

All ten historical ratios exceed two. The simple model therefore misses at least one difference between the configurations. A model coordinator can spend time interpreting results or issuing calls. Worker context, service load, startup, transport and persistence can also change elapsed time. The records do not isolate their contributions. The eight independent middle tasks in Figure 2 fall outside this two-leaf bound.

== What the archive can establish

*Ledger.* Both arms passed all eight exact structured-answer checks on four generated fixtures. Workers filtered versioned ledger entries and combined grouped totals, identifiers and nonces. The archived summary reports overlapping leaves in zero of eight native runs and eight of eight DAF runs. The retained ledger rows do not reconstruct the underlying intervals.

*Coding.* Two workers implemented `slugify` and `parse_duration`, followed by a reviewer. Each of the four runs recorded 187 passes on the same suite. Checks on the review cover its presence, structure and origin, leaving its substantive quality ungraded. Both arms recorded overlap in both pairs. Native model task timestamps and DAF handler intervals measure different boundaries. An earlier batch with unequal output schemas stays excluded.

== Sensitivity to fixture choice

#let fixtures = data.history.ledger.fixtures
#tab((1fr, auto, auto, auto, auto),
  [Ledger seed], ..fixtures.map(r => str(r.seed)),
  [Median of its two ratios], ..fixtures.map(r => dec(r.median)),
  [Median of six ratios after omission], ..fixtures.map(r => dec(r.omit)),
)
#cap("Table 7.", [Each omission removes both repeats of one seed. The median of the four fixture medians is #dec(data.history.ledger.median_of_fixture_medians)×. These checks describe fixture sensitivity and provide no estimate of sampling uncertainty.])

The declared sequence ran seeds 201 through 204 twice and alternated the first arm by pair. With four seeds, each seed returned in the same order on its second appearance. Fixture and order effects are inseparable. The two coding pairs reversed arm order but still represent one workload.

#note([A stronger next experiment], [Reverse order within each fixture, use a common clock and capture comparable worker intervals. Hold worker inputs fixed while changing just one coordination decision. Measure correctness independently, including the review, before interpreting speed.])
#pagebreak()
#section("07", "System boundaries", "Which part of DAF did we measure?")

An application chooses its tools and policy. A graph decides which tasks may run. A handler performs the work. The Rust graph executor accepts a handler, so timing that executor with a sleep does not require a model, network transport or a durable worker.

#flow(([Application\ policy and inputs], [Graph executor\ ready tasks], [Handler\ work or wait], [Graph state\ task outcomes]))
#cap("Figure 5.", [Local experiment. Timing starts at executor entry and ends on return. The application supplies a prepared graph and a handler. The handler writes a trace for validation.])

== From a task to a real command

The separately versioned Python and Rust tools described in #link(v12)[v1.2] share a portable command format. A host such as DJCODE checks the approved task, arguments and prerequisites. The standalone Rust `daf-adapter` validates one UTF-8 JSON request, preserves argument boundaries and runs the executable once. For example, an approved request to inspect a working tree can be expressed as

#block(width: 100%, inset: 12pt, fill: pale)[
```json
{
  "schema_version": 1, "id": "inspect",
  "argv": ["git", "status", "--short"], "cwd": ".",
  "timeout_ms": 30000, "max_output_bytes": 65536
}
```
]
#cap("Listing 1.", [The process adapter inserts no shell. The ID connects a response to its request. Reusing this ID alone cannot prevent a second invocation.])

Duplicate or unknown fields are rejected. The adapter drains both output streams concurrently, retaining at most the configured number of raw bytes per stream before text decoding. A shared deadline covers child execution, input and draining. On ordinary timeout it terminates and reaps the direct child. A supervisor is needed for containment of detached descendants.

== Separate paths have separate guarantees

The Rust `SpecialistPlan` path dispatches registered assignments sequentially. The CLI mission runner and the graph executor offer bounded concurrency through their own paths. The portable command interface does not confer the graph executor’s scheduling behavior on every tool that accepts it.

In the console, `/shadow` uses a petgraph dependency graph to plan two independent requests. Tokio polls both together at concurrency two. DAF displays both answers and can export local OpenTelemetry spans. The graph benchmark did not time this console path.

The single-node remote worker can replay a durable receipt when the principal, task identity, inputs and ordered dependencies match. A transaction commits declared ledger effects with the result. Preparation can repeat after a crash. External actions such as sending email still require their own idempotency mechanism.

#note([Transfer to applications], [Measure the actual handler path, including dispatch, subprocesses, model requests and durable writes as applicable. The local graph timings omit those services. The historical adapter and today’s process adapter also serve different roles.])

#pagebreak()
#section("08", "Review context", "What fits in a shorter prompt?")
#let prompts = json("evidence/prompts.json").rows
#let count(i) = str(prompts.at(i).tokens)

The scheduler experiments hold task content fixed. A separate command, `daf review`, lets a user control what a provider sees. Removing unchanged lines can shrink a request. Those same lines may contain a guard, a unit or a caller’s assumptions. I measured the size of that trade without asking a model to review the code.

#flow(([Capture Git\ changes], [Choose lines\ and cards], [Check both\ prompt sizes], [Reuse or call\ each reviewer]))
#cap("Figure 6.", [Review path. Preview stops after the size check. Each reviewer receives its own prompt. An unchanged completed review can reuse the saved result.])

== Three edits with different geometry

Each fixture has three 60-line files in Python, TypeScript and SQL. In each file the limit changes from 50 to 25 on lines 10, 29 and 48, on adjacent lines 28–30, or on every line. The first two layouts replace nine lines each. The last replaces 180. I compared five lines of Git context per side, one per side and one with up to 1,024 bytes of matched guidance per reviewer.

#tab((1fr, auto, auto, auto),
  [Edit layout], [5 lines], [1 line], [1 line + cards],
  [Spaced], count(0), count(1), count(2),
  [Adjacent], count(3), count(4), count(5),
  [Dense], count(6), count(7), count(8),
)
#cap("Table 8.", [Sum of ordinary `o200k_base` token counts over the correctness and security prompts, using `tiktoken` 0.14.0. The counts exclude service framing, hidden instructions and responses.])

The controls act at different times. Before either role starts, DAF can reject a prompt that exceeds a byte limit. Between calls it can stop when reported usage reaches a token threshold or is unknown. An active call can exceed that threshold. Neither control estimates a provider bill.

Spaced edits had separate windows of unchanged code. Narrowing them removed 2,784 proxy tokens (52.8%). Adjacent edits already shared a window, saving 928 (35.7%). The dense case had no unchanged code to remove. In all three cases the selected guidance added 399 tokens across two prompts. Even the direction of the net change depends on layout.

== Check what was sent

A local stub captured 18 requests and returned empty findings. Across all nine configurations, preview byte counts matched the captured prompts, the multiset of added and removed lines stayed intact, and immediate resume made zero additional calls. The evidence includes per-role hashes, card IDs and counts in `research/evidence/prompts.json`.

#note([Quality remains an open question], [These checks establish input size and reuse. Empty findings from a stub cannot measure missed defects. A follow-up should compare blinded reviews of seeded bugs, including cases where a decisive check lies outside the shorter window.])

#pagebreak()
#section("09", "Card selection", "What does an exact solution buy?")
#let selections = json("evidence/packing.json").rows
#let example = selections.find(r => r.workload == "science" and r.role == "correctness" and r.budget == 1024)

#link("https://deepmind.google/blog/funsearch-making-new-discoveries-in-mathematical-sciences-using-large-language-models/")[FunSearch] studied online bin packing, where items arrive one by one. Its use of an evaluator suggests a useful test for DAF. Can a proposed rule beat a simple baseline on a stated objective? DAF sees all candidates at once and has one prompt budget. This permits an exact, classical #link("https://ocw.mit.edu/courses/6-006-introduction-to-algorithms-fall-2011/95e744ee64464cb6bc8f8264faeea080_MIT6_006F11_rec21.pdf")[0/1 knapsack] solution.

== Make the objective explicit

Reserve space for the frame. Measure each escaped JSON line in UTF-8 bytes, including its newline. Remove duplicates and cards that cannot fit individually. Rank the remaining $n$ cards, assign scores $n, n-1, dots, 1$ and keep the top card. Choose a subset of the rest that maximizes the sum of scores within the remaining budget.

For a card of cost $c$ and score $v$, each feasible subset either skips it or takes it once. At capacity $b >= c$ the best score after considering card $i$ is

$ F_i(b) = max(F_(i-1)(b), v + F_(i-1)(b-c)). $

Start with zero for every capacity. Below $c$ keep the previous score. Visiting capacities in descending order prevents using a card twice. Runtime grows as $O(n B)$ for a byte allowance $B$. A first-fit scan is cheaper.

== Compare against exhaustive enumeration

I grouped built-in topics into six workloads, split the largest pack, selected two review roles and varied the byte limit from 512 to 4,096 in steps of 256. All 180 scores matched an independent enumeration under the same top-card constraint. In 30 cases there was no selection, in 85 all candidates fit, and in 65 the limit constrained selection. Only one score improved over taking each ranked card that still fit.

#tab((1fr, auto, auto, auto),
  [Science, correctness], [Cards], [Bytes], [Score],
  [First fit], [2], str(example.greedy.bytes), str(example.greedy.score),
  [Exact], [3], str(example.daf.bytes), str(example.daf.score),
)
#cap("Table 9.", [The one changed case at 1,024 bytes. Both kept astrophysics. The exact selector exchanged bionics for chemistry and cryogenics. Eleven candidates competed for the budget.])

The ranking gives astrophysics 11 points, bionics 10, chemistry 9 and cryogenics 8. First fit scores $11+10=21$. Taking both smaller cards scores $11+9+8=28$ and leaves one byte unused. The extra card fits only because the selector can reconsider its second choice.

#note([Read the score narrowly], [The extra seven points cost 274 more bytes. Rank expresses a preference. Usefulness still needs testing. These fixtures test the selection algorithm. They give no estimate of answer quality, savings or the mix of real requests.])

#pagebreak()
#section("10", "Reproduction", "How to check the evidence")

== Environment and sources

The new runs used an Apple M1 Max, arm64 macOS 26.6.2 and Rust and Cargo 1.100.0. Both versions used the same locked dependencies and release settings, including optimization level 3, fat link-time optimization and one code generation unit. The two source trees shared the experiment harness. Only the graph executor and scheduler implementation files differed in the Rust source comparison.

Parent #link(repo + "/tree/7530bf2aed9207bd25b69460ddfec0ded06bb883")[`7530bf2`] supplies the original implementation. The local revision `4edcd4b` contains the new scheduler and primary harness. The follow-up harness is in `7135d84`. The accompanying bundle includes the revised source and both original graph files. Reports retain source and executable hashes. A fresh build may produce different binary hashes.

== Reproduce the analysis without network access

#block(width: 100%, inset: 11pt, fill: pale)[
```sh
python3 research/analyze.py --check
python3 research/figures.py --check
python3 -m unittest discover -s research
```
]

The first command validates sample order, counts, waves, peak bounds, durations and historical pairs and compares the rebuilt result with `results.json`. The second compares all three SVG plots with regenerated versions. The third exercises the analysis with valid and intentionally malformed inputs. The accompanying guide gives separate instructions for new measurements.

== Limits and next steps

The six blocks capture process-to-process variation on one host. There were no independent rebuilds within a condition, isolated CPU assignments or controls for background activity. Pooled rounds share a process. Quartiles use inclusive linear interpolation. Full block ranges describe observed spread and are not confidence intervals.

Separating graph construction from scheduling follows the distinction in Dask’s *Stages of Computation*. Kalibera and Jones distinguish variation at multiple levels of a performance experiment. Repeating this comparison across independent builds, machines, graph widths and durations could test whether these effects replicate.

== Sources and attribution

#block[
  #set text(size: 10.6pt)
  #set par(leading: 4pt, spacing: 6pt)
  *1.* Darshankumar Joshi (2026). #link(v12)[DAF across Python and Rust, v1.2]. Zenodo, 10.5281/zenodo.23862739. The #link(v11)[v1.1 archive] supplies the historical workflow evidence retained in v1.2.

  *2.* Tomas Kalibera and Richard E. Jones (2013). #link("https://doi.org/10.1145/2464157.2464160")[Rigorous Benchmarking in Reasonable Time]. ISMM. #link("https://kar.kent.ac.uk/33611/")[Author manuscript].

  *3.* Dask contributors. #link("https://docs.dask.org/en/stable/phases-of-computation.html")[Stages of Computation]. Dask documentation.

  *4.* Darshankumar Joshi. #link(repo)[DAF source]. See `crates/daf-graph/src`, `benchmarks/examples` and the repository guides `docs/PORTABLE-ADAPTER.md` and `docs/REMOTE.md`.
]
#v(5pt)
#small[© 2026 Darshankumar Joshi. Paper, figures and curated data under #link("https://creativecommons.org/licenses/by/4.0/")[CC BY 4.0]. Code under Apache 2.0. Historical timings are unchanged. This preprint has not undergone peer review. #link("https://doi.org/10.5281/zenodo.25109379")[10.5281/zenodo.25109379].]
