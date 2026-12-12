# Resumable changed-file review

`daf review` applies correctness and security specialists to a bounded snapshot of tracked changes. It runs real registered DAF workers through `SpecialistPlan`, validates their structured findings, and combines exact duplicates. The current specialist executor is sequential; the reviewers receive independent prompts.

```sh
cargo build --locked -p daf
./target/debug/daf review --repo /path/to/repo --base HEAD \
  --state-dir /path/to/review-runs/change-001 --model YOUR_MODEL
```

By default DAF uses the installed, authenticated Codex CLI. Use `--use-provider` to switch to the [configured provider](AI-PROVIDERS.md). `--provider-executable` selects its executable. No shell command string is evaluated. JSON on stdout is the report; the run directory retains the durable journal. Use a state directory outside the reviewed repository. Run the same command with the same inputs to resume. Choose a new run directory after changing the reviewed content or provider configuration; a fingerprint mismatch rejects stale reuse.

## Check cost before running

From a working tree with tracked edits, preview both roles locally. This reads the diff without calling a provider or opening the journal.

```sh
daf review --repo . --preview --context-lines 1 --builtin-knowledge \
  --topic postgres --knowledge-bytes 1024 --max-prompt-bytes 32000
```

`--context-lines` keeps one to five unchanged lines around each hunk, default five. A shorter window can hide an important check. Each role gets its own card budget including framing. The [reference library](../examples/review/README.md) is opt-in. Repeat `--topic` to prioritize more cards or `--knowledge FILE` for local packs. The full prompt limit applies separately to each reviewer. If either prompt is too large, neither call starts.

To run the review, keep the same context settings and choose fresh paths outside the repository. For example, run these commands in a shell with a configured provider.

```sh
run=$(mktemp -d)
daf review --repo . --state-dir "$run/state" --context-lines 1 \
  --builtin-knowledge --topic postgres --knowledge-bytes 1024 \
  --max-prompt-bytes 32000 --heartbeat-secs 10 --stop-after-tokens 10000 \
  --fail-on high --trace-file "$run/review.jsonl"
```

The heartbeat writes progress to stderr without more model calls. [Local trace files](CONSOLE.md#inspect-execution) require a fresh filename on each run. Reuse the same state directory and repeat the token threshold on each resume. It counts reported input plus output across attempts, including saved usage. Missing or zero combined usage and unresolved interrupted calls block further calls under this limit. A call already underway can exceed the threshold. Treat this as a stop between calls, never a billing cap.

`--fail-on high` returns a nonzero exit status for high or critical findings. An empty or incomplete review cannot pass this check. A passing review can still miss defects.

## Execution and recovery

```mermaid
flowchart LR
    Snapshot[Git snapshot and identity] --> Plan[DAF specialist plan]
    Plan --> Correctness[Correctness review]
    Plan --> Security[Security review]
    Correctness --> Validate[Validate schema and locations]
    Security --> Validate
    Validate --> Report[Deduplicate and report]
    Journal[Durable attempts and completed results] <--> Plan
```

The journal records an attempt before invoking the provider. A successful validated result becomes reusable only after persistence. Resuming skips completed specialists. Retries remain bounded across restarts. An unfinished attempt is marked interrupted, with unknown usage; `--allow-unknown-retry` explicitly permits another potentially billed attempt. This workflow does not guarantee exactly-once model inference. A provider can finish or bill a request before the local receipt is durable.

A run directory is locked against simultaneous writers. Checkpoints use atomic replacement and synchronization. Model output must match the strict finding schema, identify a changed reviewable file and use an in-bounds line. Validation establishes structure and location, not that a reported defect is correct. Repository tests and human assessment remain separate evidence.

## Usage evidence

Each attempt retains provider-reported input, cached-input and output tokens when available. CLI JSON includes `usage_summary` with known subtotals and a count of attempts with incomplete usage; the Rust API exposes `ReviewReport::usage_summary()`. Missing fields remain null. Unsupported multiple-completion streams fail the attempt and mark all counters unknown rather than undercounting earlier receipts. Invalid findings and failed attempts retain observed usage; cached completed reviews do not create new provider calls. Cached-input tokens are reported separately and must not be added to input tokens as if they were new input. Token counts are not a price estimate. Select an explicit `--model` for repeatable configuration. Provider-side model aliases and default-model changes cannot be detected from local configuration alone. Interrupted calls can leave billing unknown.

## Scope and design knowledge

This workflow adds an application contract above existing DAF plans, workers and retry semantics. It does not replace DDAL, create a new scheduler or assert feature parity with another agent product. The remote durable ledger guarantees replay of committed receipts and declared storage effects; that guarantee cannot be extended to external model billing. Consequently review attempts have their own explicit durable lifecycle.

The design follows the reusable-workflow lesson from [Claude Code workflows](https://code.claude.com/docs/en/workflows): named contracts, validated results and explicit recovery matter more than adding another set of agent-spawn commands. Existing DAF plans already provide dependencies, capability admission and retries. This implementation supplies the application lifecycle and provider evidence that were missing.

The first version targets tracked textual changes against a commit. Untracked files must be added to Git before review. Check the run report and errors for unsupported inputs; do not interpret an omitted file as reviewed. The default Codex provider runs from an isolated temporary directory with project-document discovery disabled and a read-only sandbox, but repository contents are still untrusted model input. Findings are advisory output and never execute commands.

## Verification

Run `cargo test --locked -p daf-review` for provider parsing, local validation and subprocess recovery fixtures. Run `cargo test --locked -p daf` for CLI checks. Deterministic fixture tests verify orchestration and persistence; a separately recorded live-provider smoke establishes actual inference and usage reporting. See [the dated verification report](REVIEW-VALIDATION-2026-10-15.md) for commands actually run and their results.

See [the daily-use report](DAILY-REVIEW-2026-10-15.md) for real DAF findings, their reproductions and fixes, measured usage and no-call resume evidence. The strengthened snapshot identity and adapter v2 require a new state directory for runs made with the original adapter.

The [post-merge main verification](MAIN-REVIEW-2026-10-15.md) records 33 scoped tests, 17 CLI checks and a live review with unchanged usage on resume. Provider lookup resolves caller-relative PATH entries before isolation. Windows omitted `.exe` resolution remains an open compatibility finding; this run validates macOS operation, not Windows support.
