# Changelog

All notable changes to DAF will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased — agent console and review

- Run interactive sessions in the terminal or local dashboard. Inspect the shadow plan, set concurrency and export local OpenTelemetry traces.
- Preview review prompts, select reference cards within a byte limit, stop on reported token usage and reject findings by severity.
- Compute each ready wave from live graph state. Add paired measurements, reproduction scripts and the [research draft](research/DAF-v1.3.pdf).

## Unreleased — portfolio and graph export

### Fixed
- Escape graph names and task labels when exporting DOT and Mermaid so quotes, backslashes, newlines and markup do not corrupt diagrams.

### Changed
- Add README entry points, focused checks and links to the related Python, coding CLI and database projects.

## Unreleased — changed-file review

### Added
- `daf review` and `daf-review`: tracked-change snapshots, independent correctness/security prompts through registered DAF workers, strict finding validation and exact deduplication.
- Locked atomic run journals, fingerprint-bound resume, cumulative retry limits and explicit retry authorization for interrupted provider outcomes.
- Native Codex CLI adapter with bounded subprocess execution and provider-reported per-attempt usage, including null for unknown counters.
- Local subprocess recovery tests and workflow design documentation.

## Unreleased — 2026-10-06 audit

### Fixed
- Conditional failure recovery, graph cancellation and admission limits; SDK middleware and task deadlines now govern actual handler execution.
- TLS peer verification, bounded outbound channels, protocol validation, truthful runtime health and reliable listener shutdown.
- Atomic state locks, variable precedence, secret debug redaction, durable vault rotation, record consolidation and rapid log rotation.
- Non-destructive project initialization, strict local mission validation and ordered JSON task outcomes.

### Added
- Authenticated TCP/TLS remote worker and client with bounded DDAL sessions, explicit task scope and cancellation.
- Durable SDK preparation ledger with atomic declared effects/results, request identity binding, dependent outputs and process-crash replay acceptance.
- Runnable remote worker/client example with persisted task manifests.
- Explicit asynchronous Sled persistence fence before durability-sensitive acknowledgements.
- Evidence-based engineering standard, source-grounded architecture/protocol/memory documentation and real execution/TCP/persistence acceptance tests.

### Changed
- DDAL `perform_handshake_server` returns the parsed request directly. Callers authorize it, then call `complete_handshake_server`; see the protocol migration guide.
- Unsupported output-conditional graph routing fails explicitly. Unknown mission fields are rejected.

## [0.1.0] - 2026-04-07

### Added
- Core agent framework with types, traits, and primitives (`daf-core`)
- DDAL binary protocol for inter-agent communication (`daf-ddal`)
- Transport layer: TCP, Unix sockets, TLS, in-process channels (`daf-transport`)
- DAG-based execution engine with wave scheduling (`daf-graph`)
- Structured conversation logging and KB extraction (`daf-logger`)
- Episode-based memory system with 3-tier architecture (`daf-memory`)
- Agent orchestration with missions, sprints, and specialist routing (`daf-orchestrator`)
- Terraform-style agent topology provisioning (`daf-provision`)
- Ansible-style agent configuration management (`daf-configure`)
- Secrets management with envelope encryption (`daf-vault`)
- Agent/plugin registry with capability matching (`daf-registry`)
- Agent development SDK with builder, middleware, templates (`daf-sdk`)
- Runtime bootstrap, signal handling, health monitoring (`daf-runtime`)
- CLI with init, run, agent, provision, configure, log, vault, status commands (`daf-cli`)
- FlatBuffers protocol schema (`proto/ddal.fbs`)
- Benchmarks for DDAL throughput and graph execution
- Integration test suite
- Examples: basic agent, multi-agent pipeline, infrastructure, configuration

## Portable process adapter (2026-11-01)

Added `daf-adapter` and `daf adapter` with the versioned `daf.process.v1` JSON contract, concurrent bounded capture, whole-operation deadlines and explicit DJCODE integration boundaries. Local conformance coverage includes malformed requests, failures, pipe pressure and timeout cleanup.
