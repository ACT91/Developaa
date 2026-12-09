# Documentation

This directory holds the product, architecture, protocol, security, and
development documentation for Developaa. The current codebase is an early
`0.1.0` vertical slice; documents distinguish implemented behavior from planned
or proposed direction.

## Start here

| Guide | Description |
| --- | --- |
| [Product and technical vision](product/vision.md) | Positioning, the fragmentation problem, the eight proposed capability areas, five architecture layers, IDE strategy, desktop UX, CLI direction, plugins, roadmap, and v0.1 acceptance criteria |
| [Architecture overview](architecture/overview.md) | Components, data flow, persistence, the desktop command surface, current vs planned modules, and process model |
| [Extension platform](architecture/plugins.md) | Planned integrations/plugins model, manifest, SDK, CLI, Plugin Host, sandbox and permission design, marketplace, and staged roadmap |
| [Local IPC protocol](protocol/ipc.md) | Transport, handshake, methods, events, errors, and limits |
| [Security and privacy](security/privacy.md) | What is collected, the desktop read-only source-viewer boundary, threat model, transport security, and data at rest |
| [Getting started](development/getting-started.md) | Prerequisites, build, run, test, UI dependency notes, and troubleshooting |

## By topic

### Product and status

- [Product and technical vision](product/vision.md) — the long-form product
  direction, including explicit labels for available, in-progress, planned, and
  proposed work.
- [Root README](../README.md) — the short version, with an "Available today"
  list and the planned capability areas.

### Architecture and protocol

- [Architecture overview](architecture/overview.md) — the desktop shell, Rust
  core, IPC server, connectors, data flow, Sled persistence, and the current vs
  planned module table.
- [Extension platform](architecture/plugins.md) — the planned distinction between
  integrations and plugins, the three extension categories, marketplace
  surfaces, manifest and SDK direction, Plugin Host, WASM-first isolation,
  signing, permissions, audit, and the staged roadmap. Nothing except the
  desktop concept UI exists today.
- [Local IPC protocol](protocol/ipc.md) — newline-delimited JSON-RPC 2.0 over a
  named pipe or Unix domain socket, the runtime handshake, method table, and
  event notifications.
- [`schemas/`](../schemas) — JSON schemas for the runtime handshake and core
  events.

### Security and privacy

- [Security and privacy](security/privacy.md) — metadata collection, source
  viewer limits, transport authentication, local data at rest, and the threat
  model's boundaries. Developaa does not claim encryption at rest or sandboxing.

### Development

- [Getting started](development/getting-started.md) — prerequisites, Rust
  builds and tests, desktop development and production builds, the VS Code
  connector, headless mode, data locations, and troubleshooting.

## Quick map

- Desktop UI: `apps/desktop/src`
- Tauri shell and embedded core: `apps/desktop/src-tauri`
- Rust engine: `crates/developaa-core`
- IPC: `crates/developaa-ipc`
- Protocol types: `crates/developaa-protocol`
- Storage: `crates/developaa-storage` (Sled today; SQLite is only a planned
  evolution)
- VS Code connector: `extensions/vscode`
- End-to-end smoke test: `tests/ipc-smoke.mjs`

There is no CLI implementation, Plugin Host, SDK, marketplace, API inspector,
database inspector, process manager, security engine, or JetBrains/Neovim
connector in the repository today. Those are documented as planned or proposed
and do not have source directories in this tree. The desktop Extensions view is
a concept preview with an illustrative local catalog; it cannot install or
execute anything.

## Status vocabulary

- **Available** — implemented in the current codebase.
- **In progress** — actively being integrated and not yet complete across every
  surface.
- **Planned** — intended direction; not implemented.
- **Proposed** — a design option under discussion; not committed and not
  implemented.

When a document describes future behavior, it should use one of these labels
rather than presenting the behavior as shipped.
