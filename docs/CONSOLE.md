# DAF console

## Explore the library offline

From the repository root, [build the CLI](../README.md) and start the terminal workspace. You can explore the built-in reference cards without a model, account or project setup.

```sh
cargo build --locked -p daf
export PATH="$PWD/target/debug:$PATH"
DAF_PROVIDER=offline daf tui
```

Enter these commands one at a time.

```text
/topics sql
/kb postgres
/status
```

Look for `postgres.null-unique`. The card asks whether two inserts could succeed when a unique key allows nulls. The status line shows the pin and zero model turns. Try `/kb src/main.rs security` to replace it with a Rust security check. DAF uses the path as a selector and never opens that file.

## Choose an interface

| Command | When to use it |
| --- | --- |
| `daf` or `daf tui` | Edit multiline questions and scroll through answers in a terminal. |
| `daf repl` | Use a screen reader, a simple line prompt or a pipeline. |
| `daf web` | Search the library visually, inspect references and copy answers. |
| `daf ask '/topics sql'` | Run one command or question in a fresh session. |

Offline is the default. For answers, [configure a provider](AI-PROVIDERS.md) in the launching shell and restart DAF. Set `DAF_PROVIDER` to `openai`, `responses`, `anthropic` or `gemini` with a supported `DAF_MODEL`. Supply `DAF_API_KEY` through a secret manager. For other authentication methods, use a trusted executable bridge.

Once connected, type a question in the workspace or ask directly.

```sh
daf ask --topic postgres 'How would you test a unique order key that now allows nulls?'
```

### Terminal controls

| Key | Action |
| --- | --- |
| `/`, then ↑ or ↓ and Tab | Filter commands, select a match and complete it. |
| Enter | Send a finished prompt or complete a partial command. |
| Ctrl+J | Insert a newline. Shift+Enter also works if your terminal distinguishes it. |
| ↑ or ↓ | Recall prompts when there are no menu choices to navigate. |
| Page Up or Page Down | Scroll the conversation. |
| Esc | Clear the draft when idle or stop waiting for an answer. |
| Ctrl+D or `/exit` | Leave the session. |

You can draft the next question while waiting. DAF never sends it automatically. Stopping a request leaves usage uncertain and the provider may still charge. Set `NO_COLOR=1` to disable colors. With redirected input, redirected output or `TERM=dumb`, `daf tui` switches to line mode.

### Browser dashboard

Open the private link printed by `daf web`. It binds to `127.0.0.1` on an available port. Keep the entire link private, including the part after `#`. Reopen the original link after a refresh. All tabs on this server share one session and can submit one request at a time.

Press Ctrl+K or ⌘K to search, Enter to submit and Shift+Enter to add a line. Offline, plain text searches the library. **Session details** shows context and usage. Closing the tab leaves requests running. Press Ctrl+C in the terminal to stop the server.

### Scripts

A piped REPL reads one command per line and stops at the first error or end of input. `daf ask` reads all of standard input as one question. This Unix example uses `/bin/cat` to show the assembled prompt without contacting a model. The JSON contains `reply` and a `usage` summary.

```sh
printf '%s\n' '/kb postgres' '/status' | daf repl
printf '%s\n' 'How could a retry duplicate an order?' |
  DAF_PROVIDER=exec DAF_EXEC=/bin/cat daf ask --topic postgres --format json
```

## Manage context and cost

- `/help` lists commands. `/soul` shows the instructions. Replace them at startup with `--soul instructions.txt` using up to 4 KiB of UTF-8 text.
- `/clear` removes the pin. `/reset` also clears retained turns and terminal recall. Usage totals and limits survive a reset.
- Each input can use 16 KiB. The session keeps up to 16 KiB of recent complete question and answer pairs in memory, plus up to 2 KiB of pinned references. An oversized pair leaves history empty. Screen scrollback can show older text.
- A question sends instructions, pinned text, retained turns and your request to the configured provider. Keep secrets out of all four. The console returns text. Check proposed changes and run tests yourself.
- `/shadow QUESTION` requests a proposal and independent checks from the same provider. Both calls can incur charges. Neither answer proves the other is correct.
- `daf tui --stop-after-tokens 5000` blocks further calls once reported input plus output reaches 5,000 tokens or usage becomes unknown. A request can overshoot. Local commands still work.

## Add a topic

Save this example as `billing.json` and run `daf tui --knowledge billing.json`. Pin it with `/kb billing` or `/kb billing.retry`. Repeat `--knowledge` for additional trusted packs. Each card needs a unique ID and at least one path or extension. DAF treats the source as a label and never fetches it.

```json
{
  "version": 1,
  "cards": [{
    "id": "billing.retry",
    "roles": ["correctness"],
    "paths": ["billing/"],
    "source": "Example billing policy",
    "text": "If payment succeeds but the reply times out, what stops a retry from charging twice?"
  }]
}
```

## Inspect execution

Run `daf ask "/plan" --shadow-concurrency 1` to preview the serial schedule offline. Try this example in a fresh directory to print both prompts with a local echo process.

```sh
DAF_PROVIDER=exec DAF_EXEC=/bin/cat daf ask --trace-file NEW.jsonl \
  --shadow-concurrency 2 "/shadow Compare two release strategies"
```

DAF builds the two independent tasks with its [petgraph](https://docs.rs/petgraph/latest/petgraph/algo/fn.toposort.html) graph. With the default concurrency of two, [Tokio join](https://docs.rs/tokio/latest/tokio/macro.join.html) polls the proposal and critique together. Both see the question independently. The local join displays both answers with no third model request. Set concurrency to one to run the proposal first and recheck the token limit before the critique. With a limit and unknown usage the next wave stops. With concurrency two both calls can start before either reports usage. During changed-file review, [Tokio select](https://docs.rs/tokio/latest/tokio/macro.select.html) allows a heartbeat while the provider is busy.

`--trace-file` opts in to local [OpenTelemetry file export](https://opentelemetry.io/docs/specs/otel/protocol/file-exporter/) for `ask`, `repl`, `tui`, `web` and `review`. Supply a new path for each process. DAF creates the file with mode 0600 on Unix and never sends spans over the network. Each line contains one [OTLP JSON](https://opentelemetry.io/docs/specs/otlp/#json-protobuf-encoding) ExportTraceServiceRequest. Local commands and reused results make no provider calls and produce no spans.

- Service `daf` and scope `daf.cli` group one turn or review attempt under `daf.ask`, `daf.shadow` or `daf.review.attempt`.
- Children identify the direct call, proposal, critique, correctness or security attempt. Their status describes provider execution. It says nothing about the quality of the answer.
- Spans include timing, IDs, `daf.prompt.bytes` and, when reported, `gen_ai.usage.input_tokens` and `gen_ai.usage.output_tokens`. They omit prompts, replies, error text, model names, credentials and endpoint URLs. Timing and counts can still reveal work patterns.

[Verify example traces](../research/verify_traces.py) with the [reproduction guide](../research/README.md).

## Design references

The keyboard controls draw on [OpenCode’s multiline editor](https://opencode.ai/docs/cli/tui/) and [Pi’s command menu and cancellation](https://docs.pi.dev/latest/usage). The browser connects to a local process that owns the session, a design inspired by [OpenClaw’s gateway architecture](https://docs.openclaw.ai/concepts/architecture).
