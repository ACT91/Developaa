# Developaa

**One Environment. Every Developer Workflow.**

Developaa is a local-first developer intelligence app. Today it connects Visual
Studio Code diagnostics, git state, editor activity, and workspace metadata to a
Rust engine embedded in a Tauri 2 desktop app. The larger goal is to make that
same local engine the shared context for the rest of a developer's environment:
runtimes, APIs, databases, logs, dependencies, security findings, AI assistance,
and a permissioned extension ecosystem.

Only a narrow vertical slice exists today. The sections below separate what is
implemented from what is planned or proposed. Nothing in the planned set is a
shipped feature, and no cloud service is required.

## The problem: tool fragmentation

A modern development workflow is spread across tools that do not share context.
The IDE knows diagnostics. The terminal knows running services. Docker Desktop
knows containers. A version manager knows runtimes. Postman knows API requests.
A database client knows schemas. Logs live in another window, dependency and
security findings in another, and AI assistance usually starts with manually
copying context from everywhere else.

Consider a full-stack task: a React storefront calls a Node.js API, which uses
PostgreSQL and Redis and runs through Docker Compose. Tracing one failing
checkout request means switching between the editor, a terminal, a compose
dashboard, an API client, a database client, log output, and a browser-based AI
chat. Each tool has its own configuration, credentials, history, and notion of
"the project." None of them can answer a simple cross-cutting question such as
"what is broken in this workspace right now?"

Developaa's bet is that a local engine with a shared project model can connect
those workflows without moving source code or project data to a cloud service.
The current release proves the first part of that bet: metadata from the IDE can
be normalized, analyzed, persisted, and rendered locally in real time.

## Three experiences

| Experience | Status | Role |
| --- | --- | --- |
| **Desktop** | Available (0.1.0 slice) | The local command center: dashboard, projects, diagnostics, git state, settings, and a read-only source viewer. |
| **CLI** | Planned | Headless and scriptable access to the same local engine for terminals, automation, and CI-adjacent workflows. No CLI binary exists today. |
| **IDE integrations** | VS Code available; JetBrains and Neovim planned | Thin connectors that publish project metadata to the local engine. They do not embed the engine or read source contents. |

The desktop embeds the core and the IPC server. A headless daemon,
`developaa-daemon`, is available for editor-only setups. The daemon is a
long-running core process, not the planned task-oriented CLI.

Extensions are the planned fourth surface. Integrations, development extensions,
and custom plugins would all share one manifest, permission model, and
marketplace. The desktop includes a concept view for this model, but the plugin
host, SDK, sandbox, and marketplace do not exist yet.

## Available today

The `0.1.0` vertical slice is real and intentionally limited:

- A Rust workspace with a library core, a headless daemon, a local IPC server,
  and Sled-backed persistence.
- Authenticated JSON-RPC 2.0 over a Windows named pipe or Unix domain socket.
  There is no TCP listener and no network transport.
- A project registry with manifest-based language and framework detection.
- Normalized, deduplicated diagnostics; `git status --porcelain=v2` collection;
  active-file activity; a dashboard with an explainable health score and a
  cross-project priority queue.
- A Tauri 2 desktop app that embeds the core and the IPC server in-process, with
  a React and TypeScript UI covering dashboard, projects, project detail,
  diagnostics, git, and settings views.
- Live updates from the core to the desktop over the `developaa://event` bridge.
- A first-party VS Code extension that discovers the core through `runtime.json`,
  registers the primary workspace, and publishes diagnostics, git state, and
  active-editor activity.
- A headless `developaa-daemon` for editor-only setups.
- An Extensions view with an illustrative catalog, marketplace sections, and a
  Developer Center concept. It is a design preview only: there is no install,
  download, permission prompt, sandbox, or execution path.

## Desktop UI

The desktop UI uses:

- React 19, TypeScript, and Vite.
- Tailwind CSS v4 with shadcn/ui-style components checked into the repository
  and Radix primitives.
- `lucide-react` icons.
- Bundled `@fontsource` Inter and JetBrains Mono fonts.
- Monaco Editor as a read-only local source viewer, loaded only when a source
  reference is opened.

The viewer is deliberately narrow:

- The desktop reads **one file on demand** through the scoped
  `read_project_source` Tauri command. There is no background source scan.
- The file must be inside a project root registered with the local core.
- Path traversal and symlink/reparse-point escapes are rejected.
- Sensitive files such as `.env*`, key and credential files, `.git`,
  `node_modules`, and dependency/build output directories are refused.
- Files must pass size, UTF-8, and binary-content checks.
- The contents are returned to the webview for display only. They are not
  written to Sled, not persisted by Developaa, and not uploaded anywhere.
- Monaco is configured read-only; the viewer is not an editor and has no save
  path.

The VS Code extension is not part of this path and still never reads or sends
source contents. See [docs/security/privacy.md](docs/security/privacy.md) for the
full boundary.

## Planned and proposed capability areas

These are the eight proposed product areas. Only the first and part of the fifth
have shipped subsets today. The rest are planned and are not present in the
current codebase.

| Area | Status | Intended scope |
| --- | --- | --- |
| **Project Intelligence** | Partially available | Today: diagnostics, git status, activity, health, and cross-project triage. Planned: history, trends, and a richer project context model. |
| **Environment & Runtime Manager** | Planned | Discover and switch toolchains and runtimes, manage local environment configuration, and understand service state. No process manager exists today. |
| **API Inspector** | Planned | Compose local API requests, keep collections and environments, and inspect responses. No HTTP client is part of 0.1.0. |
| **Database Inspector** | Planned | Browse schemas and run local database queries from the same workspace context. No database drivers are included today. |
| **Git Workspace** | Partially available | Today: branch, upstream, ahead/behind, change counts, and changed paths. Planned: a fuller local git workflow. |
| **Logs & Service Monitoring** | Planned | Tail local logs and surface service health without leaving the workspace. No log display or service control exists today. |
| **Security & Dependency Intelligence** | Planned | Dependency inventory, advisory context, and workspace risk triage. No security engine or scanner is included today. |
| **AI Development Assistant Integration** | Planned | Connect a provider-agnostic assistant to explicitly selected local context. No AI feature or integration exists today. |

Also planned or proposed, but not implemented:

- A task-oriented CLI (separate from the existing daemon).
- An extension platform: Plugin Host, manifest specification, `@developaa/sdk`,
  a `developaa plugin` CLI, signing, sandboxing, and a marketplace.
- JetBrains and Neovim connectors.
- SQLite as a future storage evolution. Sled remains the only current store.
- Packaged release automation and broader distribution.

No API inspector, database inspector, process manager, CLI binary, plugin
runtime, plugin sandbox, marketplace, security engine, JetBrains/Neovim
connector, or cloud feature ships in `0.1.0`.

## Extension platform (planned)

Developaa intends to separate two kinds of extensibility:

- **Integrations** connect external tools such as Docker, GitHub, Supabase,
  PostgreSQL, Redis, and Kubernetes to the workspace context.
- **Plugins** add functionality the core does not ship. Development extensions
  for Laravel, Flutter, React, Django, Rust, and .NET are plugins with a
  language or framework focus.

Custom functionality plugins could add API testing, complexity analysis,
deployment, database migrations, log visualization, or AI workflows. All three
categories would use the same manifest, permissions, signing, and lifecycle
model.

The planned marketplace has Discover, Installed, Updates, My Extensions,
Categories, and Developer Center sections. Listings would show version,
compatibility, permissions, source, license, verification, and reviews. The
developer surface would include `@developaa/sdk` with `definePlugin`, a manifest
specification, and proposed commands:

```text
developaa plugin init|create|dev|validate|build|publish
```

Security is the gate, not an afterthought. A Plugin Host would mediate every
capability. WASM/Wasmtime is the default sandbox; trusted native plugins would run
in a separate process. The design requires signing and integrity checks,
permission approval, version compatibility, resource limits, local audit logs,
disable/uninstall controls, and marketplace review. Plugins would depend on
stable, versioned capabilities, never internal Rust or React details.

The staged sequence is:

1. Internal plugin architecture and two internal plugins.
2. Official SDK, manifest specification, and CLI.
3. Local installation with signing and permission approval.
4. Public marketplace with reviews and publisher verification.
5. Community ecosystem. Paid plugins are optional later and not committed.

Only a UI concept preview exists today. Nothing in this section is installable or
executable. See
[docs/architecture/plugins.md](docs/architecture/plugins.md) for the full
architecture and open questions.

## Architecture

The implemented data path is metadata-in, local analysis, local presentation.
The read-only source viewer is a separate desktop-only path:

```
┌──────────────────────────┐        authenticated local IPC          ┌──────────────────────────┐
│ VS Code extension        │  ───────────────────────────────────▶  │ Rust core                │
│ metadata only            │   named pipe / Unix domain socket      │ project registry         │
│ diagnostics · git        │   JSON-RPC 2.0                         │ diagnostics · git        │
│ activity · workspace     │                                        │ analysis · Sled storage  │
└──────────────────────────┘                                        └────────────┬─────────────┘
                                                                                 │ events
                                                                                 ▼
                                                                      ┌──────────────────────────┐
                                                                      │ Tauri 2 desktop          │
                                                                      │ embedded core + IPC      │
                                                                      │ React 19 UI              │
                                                                      └────────────┬─────────────┘
                                                                                   │ read_project_source
                                                                                   ▼ scoped, read-only
                                                                      one file inside a registered
                                                                      project root, never persisted
                                                                      source text displayed read-only
```

The architecture has five layers:

1. **Experience layer** — desktop (available), CLI (planned), and IDE
   integrations (VS Code available; JetBrains and Neovim planned).
2. **Local interface layer** — authenticated JSON-RPC 2.0 over a named pipe or
   Unix domain socket, plus a small Tauri command surface for the webview.
3. **Intelligence layer** — the Rust core: project registry, normalized
   diagnostics, git state, activity, analysis, and health scoring.
4. **Capability and extension layer** — planned adapters for environments, APIs,
   databases, logs and services, security and dependencies, and AI assistance,
   plus a planned Plugin Host for integrations and plugins. None of these
   adapters, the host, the sandbox, or the marketplace exists yet.
5. **Platform layer** — Tokio runtime, Sled persistence today, platform data and
   runtime directories, the runtime handshake, and Tauri packaging.

The core is a library, not an HTTP service. The desktop embeds it; the daemon
runs it headlessly. Both own the same data directory, so they are mutually
exclusive because Sled holds an exclusive lock.

## Local-first and security principles

- No account, no telemetry endpoint, and no upload path in the current slice.
  The implemented workflows are intended to work without a network connection.
- The IPC server binds only a local named pipe or Unix domain socket. It requires
  a per-run token during the `initialize` handshake.
- IDE connectors collect metadata only. They do not read source files,
  terminals, environment files, or credentials.
- The desktop source viewer is the only component designed to read source
  contents. It does so locally, on demand, for a single file inside a registered
  project root. It is not a general file browser and has no write path.
- Sled data is not encrypted at rest. Use OS full-disk encryption for physical
  threat models. Developaa is not a sandbox.
- Diagnostic messages can contain code fragments chosen by a compiler or linter,
  but the extension does not send full source buffers.

The full policy, including the source-viewer deny list and transport limits, is
in [docs/security/privacy.md](docs/security/privacy.md).

## IDE strategy

VS Code is the first connector. JetBrains and Neovim support is planned.

Connectors are intentionally thin, stateless adapters:

- They discover the local core through the runtime handshake file.
- They connect to the local endpoint and authenticate with the run token.
- They push workspace, diagnostics, git, and activity metadata.
- They reconnect with backoff and can disable individual signals.
- They never read or send source contents.

The desktop's read-only source viewer is separate from the connector protocol.
It is not an IPC method, and the extension never receives the file contents. New
IDE connectors should implement the same JSON-RPC surface without requiring core
changes. A connector is not a replacement for the IDE's native language tooling;
it is a local metadata adapter.

## Repository layout

| Path | What lives there |
| --- | --- |
| `apps/desktop` | React 19 + TypeScript UI and the Tauri 2 shell in `src-tauri` |
| `crates/developaa-core` | Shared state, snapshots, dashboard, events, persistence orchestration |
| `crates/developaa-analysis` | Health scoring and diagnostic summaries |
| `crates/developaa-diagnostics` | Normalization, deduplication, size limits |
| `crates/developaa-git` | `git status --porcelain=v2` collector and parser |
| `crates/developaa-projects` | Workspace registry and manifest-based language detection |
| `crates/developaa-ipc` | Named pipe / Unix socket transport and JSON-RPC server |
| `crates/developaa-storage` | Sled-backed local persistence |
| `crates/developaa-daemon` | Headless engine binary |
| `crates/developaa-protocol` | Shared domain types, RPC envelope, method names |
| `crates/developaa-common` | Shared paths and version helpers |
| `extensions/vscode` | First-party VS Code metadata collector |
| `docs` | Product vision, architecture, protocol, security, and development guides |
| `schemas` | JSON schemas for the runtime handshake and core events |
| `tests` | End-to-end local IPC smoke test |

There is no CLI, SDK, plugin host, or plugin directory yet. Proposed future
locations such as `apps/cli`, `packages/sdk`, `crates/developaa-plugins`, and
`plugins/` are described in the [product vision](docs/product/vision.md), but
they do not exist in this repository.

## Quick start

Prerequisites: Rust 1.92+ (the desktop shell's Tauri 2 requirement), Node.js 20+,
npm 10+, and VS Code 1.85+ if you want live IDE data. Tauri uses WebView2 on
Windows and WebKitGTK on Linux.

```bash
# 1. Install desktop dependencies
cd apps/desktop
npm install

# 2. Run the desktop app with the embedded core
npm run tauri:dev
```

The browser preview (`npm run dev`) is a UI shell only. It does not fabricate
workspace data; it reports that the desktop runtime is required. Use Tauri for
the working product, where the UI connects to the embedded Rust core and the
title bar reads **Local Engine**.

```bash
# 3. Build the VS Code extension
cd extensions/vscode
npm install
npm run compile
```

Then either press `F5` in VS Code with the extension folder open, or package and
install it:

```bash
npx @vscode/vsce package --allow-missing-repository
code --install-extension developaa-vscode-0.1.0.vsix
```

Open a project in VS Code. The extension discovers the core through
`runtime.json`, registers the workspace, and publishes diagnostics, git state,
and activity. The dashboard updates over live events.

### Headless core

Use the daemon when you want analysis and persistence without the desktop
window:

```bash
cargo run -p developaa-daemon
```

Only one core can own the data directory at a time. Stop the daemon before
starting the desktop app (and vice versa); Sled keeps an exclusive lock.

## Development commands

```bash
# Rust
cargo test --workspace
cargo build --workspace

# End-to-end local IPC check (starts a temporary daemon)
node tests/ipc-smoke.mjs

# Desktop UI
cd apps/desktop
npm run dev        # UI shell; the desktop runtime is required for data
npm run build      # type-check (tsc --noEmit) and production build
npm run tauri:dev  # desktop with the live core
npm run tauri:build

# VS Code extension
cd extensions/vscode
npm run compile
npm run watch
```

The desktop has no separate `typecheck` script. `npm run build` runs
`tsc --noEmit` before Vite builds the app.

See [docs/development/getting-started.md](docs/development/getting-started.md)
for setup, dependency notes, and troubleshooting.

## Current vs planned technology

| Area | Current | Planned or proposed |
| --- | --- | --- |
| Desktop shell | Tauri 2, embedding the Rust core and IPC server | Release automation and signed installers |
| Desktop UI | React 19, TypeScript, Vite, Tailwind CSS v4, shadcn/ui-style components, Radix primitives, `lucide-react`, Monaco (read-only), bundled `@fontsource` fonts | Component polish and accessibility work; no CDN at runtime |
| Core | Rust 2021 workspace, Tokio, serde, JSON-RPC 2.0 | Capability adapters and a Plugin Host |
| Storage | Sled, one record per workspace and data kind | SQLite is a planned evolution, not a current dependency |
| IDE | VS Code extension | JetBrains and Neovim connectors |
| Experiences | Desktop, headless daemon | Task-oriented CLI |
| Extensions | Concept catalog UI only; local illustrative data | Plugin Host, manifest, SDK, CLI, signing, sandbox, marketplace, reviews |
| Capabilities | Project intelligence (diagnostics, git status, activity, health) | Environment/runtime, API, database, logs/services, security/dependencies, AI assistance |
| Network | No cloud component or upload path | Any future network-backed feature, including a marketplace, would require an explicit, documented opt-in |

SQLite is not used anywhere in the current codebase. Sled is the only
persistence engine.

## Roadmap

The sequence below is proposed. It has no dates and implies no delivery
commitment.

1. **v0.1 — local vertical slice (current).** IDE metadata → authenticated local
   IPC → Rust analysis → persisted dashboard → live desktop updates.
2. **Next — finish the foundation.** Harden the read-only source viewer, improve
   packaging and tests, and keep the docs aligned with what ships.
3. **Then — environment and access.** Add the CLI, the environment/runtime
   manager, more IDE connectors, and Plugin Host groundwork.
4. **Then — data and services.** Add the API inspector, database inspector, and
   logs/service monitoring as local capability adapters.
5. **Later — intelligence and ecosystem.** Add security/dependency intelligence,
   AI assistant integration, a public extension marketplace, and the community
   ecosystem.

The extension platform has its own gated sequence: internal architecture and two
internal plugins, official SDK and CLI, local installation with signing, public
marketplace, then the community ecosystem. Paid plugins are optional later. Only
the desktop's concept preview exists today; no extension stage has started.

Only step 1 is implemented. Step 2 is in progress. Everything after that is
planned or proposed.

## Privacy boundary

Developaa has no cloud component and no telemetry endpoint. There is no plugin
system today, so no third-party extension runs inside the desktop. The planned
extension platform requires a Plugin Host, explicit permissions, signing, and
isolation; none of that is implemented.

The VS Code extension collects metadata only:

- diagnostics: severity, message, rule code, source, file path, line/column
- git: branch, upstream, ahead/behind, change counts, changed file paths
- workspace: root path, detected language/framework, IDE name/version
- activity: active file path and language identifier

The extension never reads or sends source contents, diffs, terminal history,
environment files, secrets, or credentials.

The desktop's read-only source viewer is a separate, local-only path. It may read
one source file on demand when the user opens it, only inside a registered
project root, and only after path-containment, deny-list, and size/UTF-8/binary
checks. It never persists or uploads the contents. The extension is not involved
and never receives them.

Diagnostic messages can contain short code fragments chosen by the compiler or
linter. Developaa does not claim that these messages are free of code-like text.
There is no encryption at rest today; see the full policy in
[docs/security/privacy.md](docs/security/privacy.md).

## Status

Early vertical slice (`0.1.0`): VS Code → authenticated local IPC → Rust
analysis → Sled persistence → React desktop dashboard, with live updates, a
headless daemon, and a read-only local source viewer. The broader capability
areas, CLI, Plugin Host, SDK, marketplace, additional IDE connectors, SQLite
storage, and cloud features are not implemented. The Extensions view is a
non-functional design preview.

## License

MIT
