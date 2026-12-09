# Architecture overview

Developaa is split into a presentation layer, a local analysis engine, and
stateless IDE connectors. The engine is the only component that persists project
data; the desktop is the only component that renders it. The desktop also owns
the scoped, read-only source viewer, which is separate from the core's metadata
pipeline.

## Components

### Desktop (`apps/desktop`)

- React 19 + TypeScript, built with Vite.
- Tailwind CSS v4 with shadcn/ui-style components checked into the repository
  and Radix primitives.
- `lucide-react` icons and bundled `@fontsource` Inter/JetBrains Mono fonts.
- Monaco Editor for a read-only local source viewer, lazy-loaded with bundled
  workers.
- Tauri 2 shell in `src-tauri`.
- Embeds `developaa-core` and the IPC server in-process.
- Exposes the desktop command surface to the webview:
  - registry and intelligence: `get_dashboard`, `get_project`,
    `get_runtime_status`, `register_project`, `read_project_source`;
  - environment and services: `inspect_environment`, `start_project_script`,
    `stop_project_script`, `list_managed_services`;
  - network and data tools: `send_http_request`, `inspect_postgres`;
  - local inspection: `scan_project_security`.
- Bridges engine events to the webview on `developaa://event` and service
  lifecycle/output events on `developaa://service`.
- Requires the embedded desktop runtime for workspace data. Browser mode is a
  UI shell and never fabricates project, diagnostic, Git, or runtime data.

`read_project_source` accepts only paths inside a project root registered with
the engine, canonicalizes the path, rejects traversal and symlink/reparse-point
escapes, applies a sensitive and dependency/build deny list, enforces
size/UTF-8/binary limits, and returns the text for display only. It does not
write the file, persist the contents, or send them through the JSON-RPC
connector protocol.

The remaining adapters are explicit developer actions: environment probing runs
version commands; service launch executes a declared npm script; the API
inspector opens an HTTP connection; the database inspector opens a read-only
PostgreSQL connection; the security scan reads bounded text files under a
registered root. None of them runs from an IDE event, and none uploads data.
See [security/privacy.md](../security/privacy.md).

The desktop presentation layer has no CDN dependency: fonts, icons, and Monaco
are bundled by Vite. The React UI presents results; it does not reimplement
analysis or health scoring.

### Core (`crates/developaa-core`)

The core is a library, not an HTTP service. It owns:

- the project registry (`developaa-projects`)
- normalized diagnostics (`developaa-diagnostics`)
- git status snapshots (`developaa-git`)
- editor activity
- analysis summaries and the dashboard (`developaa-analysis`)
- Sled persistence (`developaa-storage`)
- a `broadcast` event stream for subscribers

State is held behind `RwLock` inside `Arc<Core>`, so command handlers and event
forwarders can share it cheaply.

The core does not crawl source trees, read source files, or invoke the desktop
source viewer. Its input is metadata pushed by connectors; its output is
normalized state, analysis, and events.

### IPC (`crates/developaa-ipc`)

- Binds a Windows named pipe (`\\.\pipe\developaa`) or a Unix domain socket.
- Speaks newline-delimited JSON-RPC 2.0.
- Requires an `initialize` handshake with the runtime token within 15 seconds.
- Limits connections to 32 and frames to 8 MiB.
- Forwards core events to connected clients as JSON-RPC notifications.
- Does not expose file reads, command execution, or arbitrary methods. The
  desktop source command is not part of this protocol.

See [docs/protocol/ipc.md](../protocol/ipc.md).

### Connectors (`extensions/vscode`)

Connectors are deliberately thin. The VS Code extension:

- discovers `runtime.json` in the platform-specific runtime directory;
- connects with `net.connect` (works for named pipes and Unix sockets);
- registers the primary workspace folder;
- debounces and publishes diagnostics (700 ms), git state (1.5 s), and active
  editor activity (350 ms);
- reconnects with backoff and pings the core;
- exposes enable/disable and per-signal capture settings.

It never reads file contents, terminals, or environment files. JetBrains and
Neovim connectors are planned; none exists today.

### Desktop tool adapters (available)

The desktop shell also hosts bounded local workflows that are not IDE
collection:

- environment probing for six common toolchains;
- npm script launch with stdout/stderr capture and process-tree stop;
- HTTP requests through the local engine;
- read-only PostgreSQL schema and query access;
- local pattern-based security scanning;
- scoped source viewing.

These adapters are invoked only by explicit user action. They do not extend the
IPC protocol and do not give IDE connectors additional capabilities.

### Extension platform (planned)

The desktop Extensions view reports IDE connector state, built-in capabilities,
and the honest status of the plugin platform. It contains no invented catalog,
install control, or simulated marketplace.

The platform is planned. It distinguishes **integrations**, which connect
external tools such as Docker or PostgreSQL, from **plugins**, which add new
functionality. All extension types are intended to share one manifest,
permission model, signing pipeline, and lifecycle.

The proposed architecture puts a **Plugin Host** between extension code and the
engine. WASM/Wasmtime is the default sandbox; trusted native plugins would run in
a separate process. The host would verify signatures and compatibility, enforce
resource limits, mediate versioned capabilities, require explicit permission
approval, and keep a local audit log. A public marketplace, SDK, and CLI are
later stages. None of this exists yet. See
[plugins.md](plugins.md) for the full direction and status.

## Data flow

1. The core starts and binds the endpoint.
2. It writes `runtime.json` containing the endpoint, a random per-run token,
   PID, protocol version, and server version.
3. The extension reads the handshake, opens the socket, and sends
   `initialize` with the token.
4. The extension sends `workspace/register` plus `diagnostics/publish`,
   `git/publish`, and `activity/publish`.
5. The core normalizes diagnostics, updates in-memory state, persists the
   affected workspace, and emits `CoreEvent::ProjectUpdated`.
6. The Tauri bridge serializes the event to the webview; React refetches the
   dashboard and the project view.
7. On exit, the core removes the handshake file if it still belongs to this
   process.

## Source viewer flow

This flow is separate from connector collection and is desktop-only:

1. The user opens a source reference from a project or diagnostic.
2. The React view invokes `read_project_source`.
3. The Tauri command verifies the path against a registered project root,
   canonicalizes it, and applies the deny list and file checks.
4. The command returns the file text to the webview.
5. Monaco displays it in read-only mode.

There is no write path, no database write, no connector notification, and no
upload. The source text is not added to analysis snapshots or the project
registry. The boundary above is the contract enforced by the current desktop
build.

## Local tools flow

These workflows bypass the connector protocol and are owned by the desktop:

1. React invokes a specific Tauri command from an explicit user action.
2. The shell resolves the registered project root or validates the submitted
   connection details.
3. The adapter performs one bounded operation: probe a toolchain, spawn a
   declared script, send one HTTP request, run one read-only query, scan bounded
   files, or read one source file.
4. The result returns to the webview for display. Service output continues over
   `developaa://service` until the process exits or is stopped.
5. Nothing is uploaded. Only engine records are persisted, and these tool
   results are not among them.

## Analysis

The health score is intentionally simple and explainable:

```
score = clamp(100 - errors*6 - warnings*1.5 - information*0.25 - hints*0.05, 0, 100)
```

It is a triage aid, not a quality verdict. The dashboard surfaces the highest
severity diagnostics across projects (errors first, then warnings) and caps the
priority queue at 25 items.

Language and framework detection is manifest-based. For example, `Cargo.toml`
maps to Rust/Cargo, `package.json` to TypeScript or JavaScript with a detected
framework (`React`, `Next.js`, `Vue`, …), and `pyproject.toml` or
`requirements.txt` to Python. The extension passes optional overrides when it
knows better.

## Persistence

Sled stores one record per workspace and data kind (`project`, `diagnostics`,
`git`, `activity`) under the platform data directory:

- Windows: `%LOCALAPPDATA%\Developaa`
- Unix: `$XDG_DATA_HOME/developaa` or `~/.local/share/developaa`

Projects survive desktop restarts. Removing a workspace through
`workspace/unregister` deletes its records.

Sled is the only current persistence engine. SQLite is a planned evolution for
future capability needs; it is not a dependency, not a second store, and not a
migration that exists today. Source-viewer contents are never written to Sled.

## Current vs planned modules

| Module or area | Status | Notes |
| --- | --- | --- |
| `apps/desktop` shell | Current | Tauri 2, embedded core and IPC server |
| Desktop UI stack | Current | React 19, TypeScript, Vite, Tailwind CSS v4, shadcn/ui-style components, Radix, `lucide-react`, bundled fonts |
| Extensions and integrations view | Current | Live IDE connector state, built-in capabilities, and plugin-platform status; no catalog or install path |
| Read-only source viewer | Current | Monaco, lazy-loaded; scoped `read_project_source`; no persistence or upload |
| Rust core, IPC, diagnostics, git, projects, analysis | Current | Local intelligence foundation |
| Sled persistence | Current | One record per workspace and data kind |
| VS Code connector | Current | Metadata only; no source contents |
| Environment inspector | Current | Six toolchain probes, manifests, and npm scripts per workspace |
| Service manager | Current | Declared npm scripts, process metadata, stdout/stderr, process-tree stop |
| API inspector | Current | HTTP/HTTPS requests, headers, bodies, response inspection, timing |
| PostgreSQL inspector | Current | Schema metadata and read-only SELECT, WITH, EXPLAIN |
| Security inspection | Current | Local pattern scan; no dependency advisories or SBOM |
| Headless daemon | Current | Same core and IPC server as the desktop |
| Task-oriented CLI | Planned | No CLI binary exists; the daemon is not a CLI |
| Plugin Host, SDK, and public extension API | Planned | No manifest parser, loader, sandbox, SDK, or capability router |
| Extension marketplace | Planned | No registry, publisher verification, reviews, downloads, or update service |
| Runtime switching and environment profiles | Planned | Inspection only; no install or switch workflow |
| Additional database drivers | Planned | PostgreSQL is the only driver |
| Dependency advisory intelligence | Planned | No advisory feed or SBOM generator |
| AI development assistant integration | Planned | No AI provider or context assembly |
| JetBrains and Neovim connectors | Planned | No connector code |
| SQLite storage | Planned | Not used anywhere in the current tree |
| Release automation and signed installers | Planned | Tauri bundle configuration exists; no release pipeline is claimed |

## Process model

- **Desktop mode:** the Tauri process is the core. The window closes, the core
  stops.
- **Headless mode:** `developaa-daemon` runs the same core and IPC server
  without a UI.
- Both open the same Sled database, so they are mutually exclusive. A second
  process fails to acquire the database lock rather than corrupting state.

## Design constraints

- Analysis logic stays in Rust; React presents results and collects explicit
  form input for local tools.
- Workspace metadata collection is push-based from connectors. The engine does
  not crawl source trees or read project files on its own.
- Source-file reads for display use only the scoped `read_project_source`
  command. Contents are never persisted.
- Environment inspection reads manifests and executes version probes.
- The security scan reads bounded text files only when the developer starts a
  scan, and never returns matched values.
- API and database adapters open connections only for a submitted request or
  query. They are not background network activity.
- Service output and database credentials are session-scoped and are not written
  to Sled.
- Cross-platform paths and transports are isolated behind
  `developaa-common::paths` and `developaa-ipc::transport`.
- New connectors implement the same JSON-RPC surface; no core changes should be
  required for another editor.
- New capability adapters must define their data contract, storage policy, and
  privacy boundary before they are added.
- Planned plugins go through the Plugin Host and versioned capabilities. They do
  not receive raw desktop commands, arbitrary file access, credentials, or the
  local IPC token.
- Marketplace, signing, sandbox, and review behavior must be validated before a
  public extension registry is opened.
