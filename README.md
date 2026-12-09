# Developaa

**One workspace for the state of your development environment.**

Developaa is a local-first desktop workspace for inspecting, running, and
understanding the tools around a software project. It does not replace an IDE.
It connects to one, correlates the metadata the IDE already knows, and adds the
local workflows that usually live in separate applications: environment
inspection, service control, API requests, database queries, and security
checks.

The desktop application embeds a Rust engine. Project data stays on the
developer's machine, IDE connectors publish metadata over authenticated local
IPC, and there is no cloud dependency, account, or telemetry endpoint.

There is no demo mode, sample workspace, or fabricated project data in this
repository. Every workspace, diagnostic, process, query result, and finding
shown by the application comes from the local machine.

## What the application does

### Project intelligence

Developaa registers project directories through an IDE connector and builds a
shared view of their state:

- languages, frameworks, package managers, and manifest files;
- normalized IDE diagnostics, grouped by project, file, severity, and rule;
- git branch, upstream, ahead/behind, and working-tree change counts;
- active editor file and recent activity;
- an explainable health score and a cross-project priority queue;
- a read-only source viewer scoped to registered project roots.

### Development environment

For a selected workspace, Developaa probes the local toolchain and reports what
is actually installed: Git, Node.js, npm, Python, Rust, and Docker. It lists the
manifest files found at the project root and the scripts declared in
`package.json`, so the runtime a project expects is visible before a service
fails.

The current inspector reports versions and availability. It does not install,
switch, or manage language runtimes.

### Services and process output

Declared npm scripts can be started from the desktop application. Developaa
associates each managed process with its project and script, exposes its PID and
start time, captures stdout and stderr, and can stop the full process tree.

Service management is deliberately bounded:

- only scripts declared in the project's `package.json` can be launched;
- process metadata and output are held in memory for the current session;
- output is not written to the project or persisted to the engine store;
- containers, arbitrary shell commands, and remote processes are not managed.

### API inspector

Send GET, POST, PUT, PATCH, DELETE, and HEAD requests with custom headers and a
request body. Inspect the response status, headers, body, and elapsed time.

Requests are made directly by the local engine. They are not proxied through a
service and are not sent anywhere unless the developer submits a request. Saved
collections and environment profiles are not implemented.

### Database inspector

Connect to PostgreSQL, inspect schema metadata with a read-only query, and run
`SELECT`, `WITH`, and `EXPLAIN` statements. Results are bounded, statements time
out, and the connection is explicitly opened in read-only mode.

The connection URL is held in the view for the current session. It is not
persisted by Developaa. MySQL, SQLite, and other drivers are not implemented.

### Security inspection

A local, pattern-based scan looks for:

- private key blocks;
- possible cloud credential markers;
- hard-coded credential assignments;
- disabled TLS verification in configuration.

Findings identify the rule, file, and line. Matched values are never displayed.
The scanner is a bounded triage aid, not a complete security audit. It does not
query dependency advisories or produce an SBOM.

### IDE context

The first-party VS Code extension is a thin metadata connector. It discovers the
local engine through its runtime handshake file, authenticates with the per-run
token, registers the primary workspace, and publishes diagnostics, git state,
and active-editor identity.

It does not read source buffers, terminals, environment files, secrets, or
credentials. JetBrains and Neovim connectors are not implemented.

### Extensions and integrations

The desktop presents the connectors and built-in capabilities that are actually
available in the installation. It also states the status of the planned plugin
platform plainly.

There is no plugin host, SDK, marketplace, third-party execution path, or
installable plugin in this release. The Extensions view is not a concept
catalog and does not simulate installs.

## The problem it addresses

A modern workflow is distributed across tools that do not share context. The IDE
knows diagnostics. The terminal knows running services. Docker Desktop knows
containers. An API client knows requests. A database client knows schemas. Logs,
dependency findings, and runtime state each live somewhere else. Each tool has
its own configuration, history, and notion of the active project.

Developaa's approach is to give those workflows one local project model and one
privacy boundary. A stopped backend can be seen beside the project that started
it, the script that launched it, its output, the diagnostics reported by the
IDE, and the current git state. The current release implements the local
foundation for that correlation. It does not yet perform automated
cross-tool root-cause analysis.

## What is available today

| Area | Status | Scope |
| --- | --- | --- |
| Desktop application | Available | Tauri 2 shell, embedded Rust engine, React 19 UI |
| Project registry | Available | Persistent workspace registration through the IDE connector |
| IDE integration | VS Code available | Metadata-only diagnostics, git state, and activity |
| Diagnostics | Available | Normalization, deduplication, severity filters, health score, triage |
| Git state | Available | Branch, upstream, ahead/behind, and working-tree status |
| Source preview | Available | One file on demand, read-only, inside a registered project root |
| Environment inspection | Available | Tool versions, manifests, and npm scripts per workspace |
| Service manager | Available | npm scripts only; stdout/stderr capture and process stop |
| API inspector | Available | HTTP/HTTPS requests; no collections or saved environments |
| PostgreSQL inspector | Available | Read-only SELECT, WITH, and EXPLAIN queries |
| Security scan | Available | Local pattern scan; no dependency advisory engine |
| Headless engine | Available | `developaa-daemon` |
| CLI | Planned | No task-oriented CLI binary exists |
| Plugin host and SDK | Planned | No third-party code executes inside Developaa |
| Extension marketplace | Planned | No registry, downloads, reviews, or publisher accounts |
| JetBrains and Neovim connectors | Planned | VS Code is the only connector |
| AI assistant integration | Planned | No provider or context-assembly surface |
| Cloud services | None | No account, telemetry endpoint, or upload path |

## Architecture

```text
┌──────────────────────────────┐
│ VS Code connector            │
│ workspace · diagnostics      │
│ git state · editor activity  │
└──────────────┬───────────────┘
               │ authenticated local IPC
               │ JSON-RPC 2.0 · named pipe / Unix socket
               ▼
┌──────────────────────────────┐
│ Rust engine                  │
│ project registry             │
│ diagnostics · git · analysis │
│ Sled persistence             │
└──────────────┬───────────────┘
               │ events
               ▼
┌──────────────────────────────┐
│ Tauri 2 desktop              │
│ embedded engine + IPC        │
│ React 19 workspace UI        │
│                              │
│ environment · services       │
│ API · PostgreSQL · security  │
│ scoped source preview        │
└──────────────────────────────┘
```

The engine is a library, not an HTTP service. The desktop embeds it; the daemon
runs it headlessly. Both own the same data directory and are mutually exclusive
because Sled takes an exclusive lock.

The desktop talks to the engine through a small Tauri command surface. IDE
connectors use JSON-RPC over a Windows named pipe or Unix domain socket and must
complete an authenticated `initialize` handshake within 15 seconds.

## Local-first boundaries

- No account, telemetry endpoint, or background upload path exists.
- IDE connectors publish metadata only. They do not read project source.
- The read-only source viewer can open one file on demand, only inside a
  registered project root, after path-containment, deny-list, encoding, binary,
  and size checks. The contents are displayed and never persisted.
- API requests and database connections are explicit developer actions. They
  are made directly by the local engine and are not proxied.
- Service output and database credentials are held in memory for the current
  session and are not written to the engine store.
- Sled data is not encrypted at rest. Use OS full-disk encryption for physical
  threat models. Developaa is not a sandbox.
- Diagnostic messages can contain short code fragments chosen by a compiler or
  linter. The connector does not send full source buffers.

The full policy is in [docs/security/privacy.md](docs/security/privacy.md).

## Repository layout

| Path | Contents |
| --- | --- |
| `apps/desktop` | React 19 + TypeScript UI and the Tauri 2 shell |
| `apps/desktop/src-tauri` | Desktop commands, embedded engine, service and tool adapters |
| `crates/developaa-core` | Shared state, snapshots, dashboard, events, persistence orchestration |
| `crates/developaa-analysis` | Health scoring and diagnostic summaries |
| `crates/developaa-diagnostics` | Normalization, deduplication, and limits |
| `crates/developaa-git` | Git status collection and parsing |
| `crates/developaa-projects` | Workspace registry and manifest-based detection |
| `crates/developaa-ipc` | Local transport and JSON-RPC server |
| `crates/developaa-storage` | Sled-backed persistence |
| `crates/developaa-daemon` | Headless engine binary |
| `crates/developaa-protocol` | Shared domain types and RPC envelopes |
| `extensions/vscode` | First-party VS Code metadata connector |
| `docs` | Product, architecture, protocol, security, and development documentation |
| `schemas` | JSON schemas for the runtime handshake and core events |
| `tests` | End-to-end local IPC smoke test |

## Run it

Prerequisites: Rust 1.92+, Node.js 20+, npm 10+, and VS Code 1.85+ for live IDE
data. Tauri uses WebView2 on Windows and WebKitGTK on Linux.

```bash
cd apps/desktop
npm install
npm run tauri:dev
```

Build and install the VS Code connector:

```bash
cd extensions/vscode
npm install
npm run compile
npx @vscode/vsce package --allow-missing-repository
code --install-extension developaa-vscode-0.1.0.vsix
```

Open a project folder in VS Code. The connector registers the workspace and
publishes live metadata. The desktop updates over local events.

The browser preview (`npm run dev`) is a layout shell only. It does not invent
workspace data. If the engine is unavailable, the desktop reports an actionable
connection error.

### Headless engine

```bash
cargo run -p developaa-daemon
```

Only one engine process can own the data directory at a time. Stop the daemon
before starting the desktop application, and the reverse.

## Development commands

```bash
# Rust workspace
cargo test --workspace
cargo clippy --workspace --all-targets
cargo build --workspace

# End-to-end local IPC check
node tests/ipc-smoke.mjs

# Desktop
cd apps/desktop
npm run dev        # UI shell; workspace data requires the desktop runtime
npm run build      # type-check and production build
npm run tauri:dev  # desktop with the embedded engine
npm run tauri:build

# VS Code connector
cd extensions/vscode
npm run compile
npm run watch
```

## Roadmap

No dates or delivery commitments are implied.

1. **Current foundation.** Desktop, embedded engine, VS Code metadata connector,
   diagnostics, git state, environment inspection, service management, API and
   PostgreSQL inspectors, local security scan, and source preview.
2. **Hardening.** More tests around process lifecycle, network adapters, database
   limits, packaging, and the source viewer. Documentation kept aligned with
   shipped behavior.
3. **Reach.** Task-oriented CLI, additional IDE connectors, and environment
   profiles.
4. **Extension platform.** Plugin host, capability contracts, SDK, signed local
   installation, and then a reviewed marketplace.
5. **Deeper intelligence.** Dependency advisory context, trend history, and
   explicit AI assistant integration.

## Status

Early, working desktop product. The local engine, VS Code connector, project
intelligence workspace, environment and service tooling, API inspector,
PostgreSQL inspector, security scan, and scoped source viewer are implemented.
The CLI, plugin runtime, SDK, marketplace, additional IDE connectors, and AI
integration are not.

## License

MIT
