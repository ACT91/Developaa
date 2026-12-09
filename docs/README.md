# Documentation

This directory contains the product, architecture, protocol, security, and
development documentation for Developaa. Documents distinguish implemented
behavior from planned work. When the application and a document disagree, the
application and its tests are authoritative.

## Start here

| Guide | Description |
| --- | --- |
| [Root README](../README.md) | Product overview, available capabilities, limitations, architecture, and setup |
| [Architecture overview](architecture/overview.md) | Components, command surface, data flow, process model, persistence, and status |
| [Local IPC protocol](protocol/ipc.md) | Transport, handshake, methods, events, errors, and limits |
| [Security and privacy](security/privacy.md) | Metadata collection, source viewing, network actions, process output, database credentials, and local data |
| [Getting started](development/getting-started.md) | Prerequisites, build, run, test, and troubleshooting |
| [Product direction](product/vision.md) | Long-form positioning and future capability direction |
| [Extension platform](architecture/plugins.md) | Planned plugin model, manifest, SDK, host, sandbox, permissions, and marketplace |

## Current scope

Available in the desktop application:

- project registry, dashboard, diagnostics, git state, activity, and health;
- environment inspection for local toolchains, manifests, and npm scripts;
- managed npm scripts with stdout/stderr capture;
- HTTP API inspector;
- read-only PostgreSQL schema and query inspection;
- local pattern-based security scan;
- scoped, read-only source preview;
- VS Code metadata connector and headless engine.

Not implemented:

- task-oriented CLI;
- JetBrains or Neovim connectors;
- plugin host, SDK, third-party execution, or marketplace;
- dependency advisory engine or SBOM;
- AI assistant integration;
- cloud accounts, telemetry, or upload paths.

The Extensions view reports connector and capability status from the live
installation. It does not display invented listings or simulate installation.

## Quick map

- Desktop UI: `apps/desktop/src`
- Tauri shell and embedded engine: `apps/desktop/src-tauri`
- Rust engine: `crates/developaa-core`
- IPC: `crates/developaa-ipc`
- Protocol types: `crates/developaa-protocol`
- Storage: `crates/developaa-storage` (Sled; SQLite is a future option)
- VS Code connector: `extensions/vscode`
- End-to-end smoke test: `tests/ipc-smoke.mjs`

## Status vocabulary

- **Available** — implemented in the current codebase.
- **In progress** — actively being integrated and not complete across every
  surface.
- **Planned** — intended direction; not implemented.
- **Proposed** — a design option under discussion; not committed.

Future behavior must use one of these labels rather than being presented as
shipped.
