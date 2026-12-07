# Documentation

| Guide | Description |
| --- | --- |
| [Architecture overview](architecture/overview.md) | Components, data flow, persistence, process model |
| [Local IPC protocol](protocol/ipc.md) | Transport, handshake, methods, events, errors |
| [Security and privacy](security/privacy.md) | What is collected, threat model, data at rest |
| [Getting started](development/getting-started.md) | Build, run, test, and troubleshoot |

JSON schemas for the runtime handshake and core events live in
[`schemas/`](../schemas).

## Quick map

- Desktop UI: `apps/desktop/src`
- Tauri shell and embedded core: `apps/desktop/src-tauri`
- Rust engine: `crates/developaa-core`
- IPC: `crates/developaa-ipc`
- Protocol types: `crates/developaa-protocol`
- VS Code connector: `extensions/vscode`
- End-to-end smoke test: `tests/ipc-smoke.mjs`
