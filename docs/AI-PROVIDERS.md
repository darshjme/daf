# Connecting a model

The commands `daf ask`, `daf repl`, `daf tui` and `daf web` start offline by default. Choose a provider in the environment of the process launching DAF. The browser and terminal submit text to that process. They cannot set the server's endpoint, authentication header or executable. Restart DAF when you change the configuration.

## First run

To test the bridge on Unix without a network call, use an echo executable.

```sh
DAF_PROVIDER=exec DAF_EXEC=/bin/cat daf repl
```

A local server accepting Chat Completions can use a keyless loopback URL. Replace the port and model with values from that server.

```sh
DAF_PROVIDER=openai DAF_MODEL=local-model DAF_AUTH=none \
  DAF_ENDPOINT=http://127.0.0.1:8080/v1/chat/completions daf repl
```

For a hosted API, supply `DAF_API_KEY` through your secret manager or existing process environment. Keep it out of shell history, repository files, URLs, prompts and knowledge cards. Run with that provider's model ID.

```sh
DAF_PROVIDER=responses DAF_MODEL=your-model-id daf repl
```

## HTTP formats

Each request carries one user prompt. DAF expects a complete JSON response with visible text. Native adapters support the following formats.

| `DAF_PROVIDER` | Default endpoint | Default authentication | Reported input and output |
| --- | --- | --- | --- |
| [`openai`](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create/) | `https://api.openai.com/v1/chat/completions` | Bearer | `prompt_tokens` and `completion_tokens` |
| [`responses`](https://developers.openai.com/api/reference/resources/responses/methods/create/) | `https://api.openai.com/v1/responses` | Bearer | `input_tokens` and `output_tokens` |
| [`anthropic`](https://platform.claude.com/docs/en/api/messages/create) | `https://api.anthropic.com/v1/messages` | `x-api-key` | `input_tokens` and `output_tokens` |
| [`gemini`](https://ai.google.dev/api/generate-content) | `https://generativelanguage.googleapis.com/v1beta/models/{DAF_MODEL}:generateContent` | `x-goog-api-key` | `promptTokenCount` and `candidatesTokenCount` |

Use a bare model ID for Gemini. A custom Gemini URL must already contain its model segment. The Responses adapter requests `store=false`. The Messages adapter requests a maximum of 4,096 output tokens with API version `2023-06-01`. Providers determine their own retention, accounting and pricing. Usage fields may omit separately counted cache or reasoning tokens. DAF leaves unavailable counts unknown.

- `DAF_ENDPOINT` replaces the **entire** URL. Set it only for a service you trust with the prompt and the configured key. DAF accepts HTTPS, or HTTP on `127.0.0.1` and `[::1]`. Embedded user information and fragments are rejected. The client disables redirects, automatic retries and system proxies.
- `DAF_AUTH=bearer` sends `DAF_API_KEY` as a bearer token. `DAF_AUTH=header` sends the raw value under `DAF_AUTH_HEADER`, for example `api-key`. The native Anthropic and Gemini headers work by default. `DAF_AUTH=none` sends no credential header.
- `DAF_TIMEOUT_SECS` sets the transport deadline from 1 to 1,800 seconds, default 120. For `review --use-provider` the shorter of this timeout and `--timeout-secs` applies. The transport caps the prompt and raw response at 1 MiB each. A timeout can leave remote work and billing unresolved. Check with the provider before retrying.
- The HTTP adapters handle single-turn text. Streaming, tool execution, media, interactive sign-in and token renewal require separate integration.

## Other APIs and sign-in methods

Set `DAF_PROVIDER=exec` and `DAF_EXEC` to an **absolute file path**. The bridge can use an SDK, a local model, a signed-in CLI or an organization gateway. It owns authentication, token refresh and any API translation. DAF does not collect browser cookies or sign you in.

1. Read one UTF-8 prompt from standard input until EOF. DAF adds no arguments or extra newline.
2. Write only the UTF-8 answer to standard output. Keep diagnostics separate. DAF discards standard error and expects exit status zero.
3. For other outcomes, exit nonzero. Never emit credentials or private diagnostics as an answer.

DAF starts the executable directly. Only use a trusted program. It runs with your OS permissions and inherits your environment except `DAF_API_KEY`. Give it the minimum access it needs. If it needs its own secret, use its supported credential store or a dedicated environment variable. On timeout DAF requests termination of the direct child. The bridge must manage any descendants and remote cancellation itself. Plain-text bridges provide no token counts.

## Reusing a review

`daf review` normally uses its own Codex runner. Use `--use-provider` to route reviews through this transport. First inspect the local plan, then enable dispatch only if the provider can receive the tracked changes. The chosen model or bridge must return a valid review JSON object. The example disables additional attempts. A review can still make multiple calls for its different roles.

```sh
daf review --preview
DAF_PROVIDER=responses DAF_MODEL=your-model-id \
  daf review --use-provider --state-dir /path/to/private/run --max-retries 0
```

The cache identity includes the protocol, model, endpoint and authentication scheme with the header name, or the bridge path, executable digest and optional `DAF_MODEL`. It excludes key values. **Choose a fresh state directory after changing accounts**, deployments behind a stable URL or bridge settings outside these fields.

## Local verification

```sh
cargo test --locked -p daf --lib provider::tests
```

Loopback tests exercise all four request and response formats, missing usage, custom and keyless authentication, error handling, redirects and response limits. An additional Unix fixture checks the bridge and deadline. The tests use local fixtures and make no claim about account access or provider availability.
