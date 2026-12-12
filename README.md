![DAF — graphs, communication and memory for agents](assets/header.svg)

# Darshj’s Agent Framework

**An evidence-driven Rust foundation for agent execution, communication and memory.**
Created by **Darshankumar Joshi** · Apache 2.0 · early development, v0.1.0

DAF runs dependent tasks, keeps a bounded conversation history and lets you inspect the context a reviewer will receive. Start offline with the terminal or local dashboard. Configure a provider when you want model answers.

```sh
cargo build --locked -p daf
target/debug/daf tui
# Or start the local dashboard and open the address it prints
target/debug/daf web
```

Try `/topics`, `/kb botany` and `/plan` offline. To see both shadow prompts without running a model, use `DAF_PROVIDER=exec DAF_EXEC=/bin/cat target/debug/daf ask "/shadow Check the release plan"`.

[Console guide](docs/CONSOLE.md) · [Model connections](docs/AI-PROVIDERS.md) · [Review and budgets](docs/CHANGED-FILE-REVIEW.md) · [Mathematical methods](docs/AI-MATH.md) · [Preprint v1.3](research/DAF-v1.3.pdf) · [Zenodo evidence](https://doi.org/10.5281/zenodo.25109379) · [Reproduce the measurements](research/README.md)

[Engineering standard](docs/STANDARD.md) · [Audit and remaining gaps](docs/AUDIT-2026-10-06.md) · [Swarm verification](docs/SWARM-VALIDATION-2026-10-06.md) · [Architecture](ARCHITECTURE.md) · [Runnable examples](examples/README.md) · [DDAL](docs/DDAL.md) · [Memory](docs/MEMORY.md)

## Choose an entry point

| You want to… | Start here |
| :--- | :--- |
| Run local commands with dependencies and limits | [First mission](#run-your-first-mission) |
| Coordinate registered specialist handlers | [Specialist team](#build-a-specialist-team) and [team guide](docs/SWARM.md) |
| Call a coding CLI from Rust or Python | [Portable process adapter](docs/PORTABLE-ADAPTER.md) |
| Review a Git diff with recoverable execution | [Changed-file review](docs/CHANGED-FILE-REVIEW.md) |
| Work on the Rust libraries | [Component map](#compose-the-libraries) and [local verification](#verify-locally) |

## Run your first mission

Rust 2024 edition; declared minimum Rust 1.85. The full workspace also requires a C/C++ toolchain, CMake and libclang for native storage dependencies.

```sh
git clone https://github.com/darshjme/daf.git
cd daf
cargo build --locked -p daf
mkdir demo && cd demo
../target/debug/daf init --name demo --yes
../target/debug/daf run mission.yml --dry-run
../target/debug/daf run mission.yml --yes
```

`init` creates a runnable local mission and refuses to overwrite existing project files. Commands use explicit argv; no shell is inserted.

```yaml
mission:
  name: inspect-and-verify
  tasks:
    - name: inspect
      agent: local
      params:
        command: ["git", "status", "--short"]
    - name: verify
      agent: local
      depends_on: [inspect]
      params:
        command: ["cargo", "test", "--locked", "-p", "daf-graph"]
```

Save this mission in the repository and preview it with `target/debug/daf run mission.yml --dry-run`. Preview shows dependency waves, argv, directories and limits without starting commands; `--format json` makes the plan machine readable. Execute with `--yes --parallelism 4 --timeout 300`. Working directories resolve from the mission file. The complete graph and directories are validated before execution; failed dependencies are skipped. `--format json` produces ordered task outcomes on stdout, with command output on stderr. Timeouts terminate and reap the direct child; detached descendants remain the command’s responsibility.

## Build a specialist team

`SpecialistPlan` connects a reviewed JSON plan to registered `WorkerHandler` implementations. It checks every dependency and required capability before dispatch, excludes agents without an executable handler, and bounds assignment count, bytes, deadlines and retries. The default admits up to 32 assignments. This orchestrator path executes sequentially; the CLI and graph executors provide separate bounded concurrency paths.

```sh
cargo run --locked -p daf-orchestrator --example specialist_plan
```

The example registers three handlers and runs prepare → review → verify. Applications supply meaningful handlers and model calls. Use [the team guide](docs/SWARM.md) to connect DAF, DDAL and [DJcode](https://github.com/darshjme/djcode), which provides interactive coding, tool approvals and project flows.

![Reviewed plans, bounded execution and evidence](assets/swarm.svg)

## Portable coding CLI adapter

Use `cargo build --locked -p daf-adapter` for a lightweight process adapter, or `daf adapter` in the full CLI. Versioned JSON requests preserve explicit argv, cap captured output and apply a shared deadline. See the [portable adapter contract](docs/PORTABLE-ADAPTER.md) for the Python and DJCODE integration boundary and limitations.

![Portable execution architecture](docs/portable-architecture.svg)

## Review changed files

`daf review --repo . --base HEAD --state-dir /tmp/daf-review-change` runs correctness and security specialists through the existing executor, validates findings and records provider usage per attempt. Repeat the command to resume completed reviews. See [recovery, usage and scope](docs/CHANGED-FILE-REVIEW.md).

## Compose the libraries

```mermaid
flowchart LR
    Application[Application and policies] --> Graph[Graph executor]
    Graph --> Orchestrator[Worker handlers]
    Orchestrator --> SDK[SDK middleware and handlers]
    SDK --> Transport[DDAL and TCP / TLS]
    SDK --> Memory[Persistent memory]
    Application --> Vault[Encrypted vault]
```

This is an application composition. The runtime does not automatically connect every component into a distributed control plane.

| Component | Demonstrated behavior | Boundary |
| :--- | :--- | :--- |
| Graph / orchestrator / SDK | Real handler execution, conditional recovery, admission limits, cancellation, middleware and deadlines | Output-dependent routing fails explicitly until implemented |
| DDAL / transport | Bounded frame codec, checksums, explicit channel pumping, TCP and opt-in mutual TLS | Checksums do not authenticate peers; remote worker supplies scoped credential authorization |
| Memory / logger | In-memory, Sled and RocksDB stores; filtered recall; heuristic consolidation; rotation | No embeddings, learned cognition or cross-store transactions |
| Vault | AES-256-GCM encrypted Sled secrets, password rejection, persistent rotation | Low-level access policies require application enforcement |
| CLI | Local missions, vault operations, initialization and static previews | Cluster control and apply operations report unsupported errors |
| Runtime / registry | Lifecycle, shutdown, discovery and truthful unknown subsystem health | Authenticated durable remote worker available; no fleet scheduler or consensus |

Run the [authenticated durable remote example](docs/REMOTE.md) to persist results, retry stable task IDs after restart, and feed recovered outputs into dependent tasks.

The [standard](docs/STANDARD.md) defines 22 measurable requirements across execution, security, memory, distribution, observation, models and developer experience. It is a project acceptance contract, with per-path evidence levels. Passing component tests does not establish AGI or ASI.

## Verify locally

For a focused first check without the native storage dependencies:

```sh
cargo test --locked -p daf-graph
cargo test --locked -p daf-adapter
```

For a full workspace check, install the native prerequisites listed above:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --all-targets
cargo test --locked --workspace --doc
cargo doc --locked --workspace --no-deps
cargo build --locked -p daf
python3 scripts/check_local_cli.py
```

Integration tests exercise exported graph → orchestrator → SDK execution and loopback TCP → DDAL → SDK → persistent Sled reopen, including rejection paths. A separate worker-process acceptance test uses SIGKILL after durable commit, then checks authenticated replay and dependent execution after restart. See the dated audit for actual results and limitations. GitHub Actions is disabled; verification runs locally.

`daf vault init`, `set`, `get`, `list` and `rotate` operate on `.daf/vault`. Password entry is hidden; automation can use `DAF_VAULT_PASSWORD` and `DAF_VAULT_DIR`. Secret values remain hidden unless `get --raw` is requested.

Contributions must include reproducible evidence and honest capability boundaries. See [CONTRIBUTING.md](CONTRIBUTING.md) and [CHANGELOG.md](CHANGELOG.md).

## Related projects

- [daf-python](https://github.com/darshjme/daf-python): Python process adapters for the portable DAF contract.
- [DJcode](https://github.com/darshjme/djcode): an interactive coding CLI with tool approvals and recoverable sessions.
- [DarshJDB](https://github.com/darshjme/darshjdb): a separate PostgreSQL-backed application and agent-memory server; it is not required to run DAF.
