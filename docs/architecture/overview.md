# Architecture overview

Developaa is split into a presentation layer, a local analysis engine, a
read-only task-oriented CLI, and stateless IDE connectors. The engine is the only
component that persists project data; the desktop is the only component that
renders it. The CLI connects to the running desktop or headless engine over
authenticated local IPC. The desktop also owns the scoped, read-only source
viewer, which is separate from the core's metadata pipeline.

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
    `get_runtime_status`, `register_project`, `remove_project`,
    `refresh_project`, `read_project_source`, `read_project_diff`,
    `open_project_location`;
  - metadata search: `build_workspace_index`;
  - environment and inventory: `inspect_environment`, `inspect_dependencies`,
    `check_dependency_installed_state`, `export_dependency_sbom`,
    `check_dependency_advisories`, `check_dependency_updates`;
  - services, ports, and containers: `start_project_script`,
    `restart_project_script`, `stop_project_script`,
    `dismiss_orphaned_service`, `list_managed_services`,
    `get_service_log_settings`, `set_service_log_persistence`,
    `list_persisted_service_logs`, `clear_persisted_service_logs`,
    `list_listening_ports`, `open_service_url`, `probe_service_http`,
    `list_containers`, `control_container`;
  - network and data tools: `get_api_workspace`, `save_api_workspace`,
    `send_api_request`, `set_api_secret`, `clear_api_secret`,
    `get_api_secret_status`, `clear_api_history`, `import_api_workspace`,
    `export_api_workspace`;
  - database tools: `get_database_workspace`, `save_database_workspace`,
    `set_database_secret`, `clear_database_secret`,
    `get_database_secret_status`, `clear_database_history`,
    `inspect_database_schema`, `run_database_query`, `cancel_database_query`,
    `export_database_result`;
  - local inspection: `scan_project_security`;
  - local diagnostics: `preview_logs`, `export_logs`,
    `discard_log_export_preview`.
- Bridges engine events to the webview on `developaa://event` and service
  lifecycle/output events (`started`, bounded `output`, and `exited` with exit
  status) on `developaa://service`.
- Requires the embedded desktop runtime for workspace data. Browser mode is a
  UI shell and never fabricates project, diagnostic, Git, or runtime data.

`read_project_source` accepts only paths inside a project root registered with
the engine, canonicalizes the path, rejects traversal and symlink/reparse-point
escapes, applies a sensitive and dependency/build deny list, enforces
size/UTF-8/binary limits, and returns the text for display only. It does not
write the file, persist the contents, or send them through the JSON-RPC
connector protocol. `read_project_diff` applies the same root containment and
sensitive-path rules, then runs bounded local git commands on demand for one
path and returns staged, unstaged, and untracked unified diff sections (256 KiB
per section, 15-second timeout, binary/truncation flags) without staging,
committing, or otherwise writing Git state. `open_project_location` resolves a
validated relative path inside the registered root (deleted files are allowed
through their nearest existing ancestor) and launches a detected VS Code-family
CLI with fixed arguments (`--reuse-window --goto <abs>:line:column` when a line
is given, otherwise `--reuse-window <abs>`), falling back to the OS file manager
with `opener_launch_spec`; it never accepts an arbitrary absolute path from the
webview.

The remaining adapters are explicit developer actions: environment probing runs
version commands; dependency inventory reads supported manifests and lockfiles;
project-task discovery reads package.json (with package-manager detection from
`packageManager`/lockfiles), Cargo.toml, go.mod, Makefile, and composer.json;
service launch revalidates the requested task id against a freshly discovered
catalog and runs a fixed-argument command with no shell (package scripts through
the detected npm, pnpm, Yarn, or Bun manager, or native Cargo/Go/Make/Composer
adapters), with one managed process per project task; output is emitted to the
desktop session and, only when local
persistence is explicitly enabled, sanitized and appended to bounded
per-workspace JSONL files under the application data directory; restart stops
the tracked process tree and relaunches the same validated task; port
inspection reads the operating system's listener table and attributes ports to
managed processes or their descendants; explicit HTTP health
probes send one GET from the URL entered in the service view (HTTP/HTTPS only,
no embedded credentials, disabled redirects, bounded time and discarded body)
and return only status/timing metadata for the session; container inspection
runs a fixed read-only `docker ps` query through the installed Docker CLI
against its configured daemon/context, with bounded time and output and exact
Compose working-directory project attribution, and keeps results session-only;
confirmed container start, stop, and restart actions validate the action and hex
ID, run fixed Docker CLI arguments without a shell with bounded time and output,
and keep results session-only; the API inspector opens an HTTP connection using workspace-scoped collections,
environment metadata, and secrets resolved from the operating system credential
store; the database inspector uses saved workspace-scoped PostgreSQL, MySQL, or
SQLite profiles. PostgreSQL and MySQL use a credential-store password (never
embedded in the saved URL) to open a read-only connection for schema inspection
or a query; SQLite opens the validated absolute file path read-only with no
password. An explicit cancel
action targets only the one active query for its workspace and profile, sending
PostgreSQL's cancel request or MySQL `KILL QUERY` over a separate same-profile
connection, or interrupting SQLite with a local progress handler, and recording
a `cancelled` history entry; the query operation itself is not serialized
behind the mutation lock. The security scan, dependency inventory, and local npm
installed-state metadata check read bounded files under a registered root;
dependency SBOM, API metadata, and database result exports write new local files
chosen by the developer; the
npm/crates.io/PyPI/Packagist latest-release check sends only direct
registry-identified package names to fixed registry endpoints after UI confirmation; the OSV.dev advisory
check sends only registry-identified package names, versions, and ecosystems to
fixed endpoints after UI confirmation; and project removal stops managed
processes before unregistering metadata. None of them runs from an IDE event.
Apart from explicit network actions the developer initiates (API requests,
health probes, database connections and queries, Docker daemon listing or
confirmed lifecycle actions, the confirmed latest-release check, and the
confirmed advisory check), nothing uploads data. See
[security/privacy.md](../security/privacy.md).

The desktop presentation layer has no CDN dependency: fonts, icons, and Monaco
are bundled by Vite. The React UI presents results; it does not reimplement
analysis or health scoring.

### Core (`crates/developaa-core`)

The core is a library, not an HTTP service. It owns:

- the project registry and stable path-derived workspace identity
  (`developaa-projects`);
- normalized diagnostics (`developaa-diagnostics`);
- git status snapshots (`developaa-git`), collected by the engine with the
  installed git executable, including file-level state codes and a bounded
  recent-commit sample, and optionally refreshed by connector publications;
  on-demand per-file unified diffs (`collect_file_diff`) are collected by the
  desktop shell through the same local git executable with bounded sections and
  timeouts;
- direct dependency inventory parsing, local npm installed-state metadata
  inspection, CycloneDX SBOM generation, npm/crates.io/PyPI/Packagist latest-version query
  preparation, and OSV.dev query preparation and response parsing
  (`developaa-projects`; no network access in the core);
- API collections, environment metadata, redacted request history, template and
  authentication-helper resolution, and import/export validation (`developaa-api`
  pure crate and core workspace data; no credential-store or network access in
  the pure crate);
- database profile validation, password-aware URL resolution and redaction,
  read-only query gating, bounded history, and result export validation
  (`developaa-database` pure crate and core workspace data; no network,
  credential-store, or file access in the pure crate);
- security categories/rules, bounded scan file collection, strict and lossy file
  readers, finding/rule validation, built-in scanning, and unified report
  assembly (`developaa-security` pure crate used by the desktop shell, CLI, and
  plugin platform rather than the core itself; no persistence, network, or
  desktop access);
- editor activity;
- analysis summaries and the dashboard (`developaa-analysis`);
- Sled persistence (`developaa-storage`);
- a `broadcast` event stream for subscribers.

State is held behind `RwLock` inside `Arc<Core>`, so command handlers and event
forwarders can share it cheaply.

The core does not crawl source trees or read arbitrary source files. It reads
the supported manifests and lockfiles at a registered project root when
environment/task discovery, dependency inventory, a dependency SBOM export, or a
latest-release, advisory, or installed-state check runs, and reads only
`node_modules/<package>/package.json` metadata for the local npm installed-state
check. It runs
`git status` in that root when git state is refreshed or a project is
registered. Per-file diff collection, source display, security scan file
collection, and editor/file-manager launch are desktop-shell/CLI commands over
validated registered-root paths, not core or connector behavior. Its other input
is metadata pushed by connectors; its output is normalized state, analysis, and
events.

Git support is inspection-only (decision D5). The engine runs `git status
--porcelain=v2` and a bounded `git log` sample; the desktop additionally runs
bounded local `git diff --cached`, `git diff`, and untracked `git diff
--no-index` commands on demand for one validated path. It never stages,
commits, checks out branches, or rewrites history. Staging, committing, and
branch changes remain IDE or terminal responsibilities, and the Git tab states
that it is inspection-only. When a connector publishes counts without file
detail or commit history, the engine keeps its own previously collected
read-only fields until the next explicit refresh.

### IPC (`crates/developaa-ipc`)

- Binds a Windows named pipe (`\\.\pipe\developaa`) or a Unix domain socket.
- Speaks newline-delimited JSON-RPC 2.0.
- Requires an `initialize` handshake with the runtime token within 15 seconds,
  negotiates a mutually supported version from `protocolVersion` and optional
  `supportedProtocolVersions`, and returns capability discovery
  (`supportedMethods` and advertised `rateLimit`) as additive protocol 1.0
  fields.
- Limits connections to 32 and frames to 8 MiB.
- Applies a per-connection token bucket after initialization (default burst 80,
  40 requests/s); over-budget requests receive `-32006` with `kind:
  "rate_limited"`, `retryable: true`, and `retryAfterMs`, and 20 consecutive
  rate-limited frames close the connection.
- Uses a bounded 256-frame outbound write queue with a 5-second enqueue timeout
  and 10-second per-frame write timeout; a full queue, write timeout, or writer
  failure closes the connection.
- Returns structured JSON-RPC errors whose `data` object carries stable `kind`
  and `retryable` fields plus error-specific details.
- Forwards core events to connected clients as JSON-RPC notifications.
- Exposes read-only metadata methods for the task-oriented CLI: dependency
  inventory, the local npm installed-state metadata check, environment
  inspection and default fixed tool probes (including discovered task
  metadata), local listening ports, saved API
  collections/environment metadata/redacted history, saved database profiles
  and query history, and the desktop host's in-memory managed-service snapshot.
  Environment, port, API, and database read models live in shared crates used by
  the desktop and IPC.
- Includes a reusable authenticated client (`crates/developaa-ipc/src/client.rs`)
  that sends `supportedProtocolVersions`, validates the negotiated version,
  skips live-update notifications while awaiting a matching response ID,
  preserves structured error data, and bounds handshake/request waits.
- Does not expose arbitrary file reads, source-file reads, diff collection,
  editor launching, command execution, or arbitrary methods. The desktop
  source, diff, and open-location commands are not part of this protocol.

`ports/list` returns the raw listener snapshot without the desktop's
managed-service `workspaceId`/`script` annotations; those annotations remain in
the desktop host and are applied to tracked managed PIDs and their descendants
through the process-parent map (falling back to exact-PID matching when parent
data is unavailable).
`api/get` and `database/get` never return API secret values or database
passwords; `services/list` reports only the desktop host's recorded managed
processes (empty from the headless daemon) and does not reap or emit events.

See [docs/protocol/ipc.md](../protocol/ipc.md).

### Task-oriented CLI (`crates/developaa-daemon/src/bin/developaa.rs`)

The `developaa` binary provides two command groups:

- **Engine commands:** `status`, `projects`, `project`, `diagnostics`,
  `dependencies` (with `--installed` for the local npm metadata check),
  `ports`, `environment`, `api`, `database`, `services`, `open`, and `doctor`.
  They locate the running desktop or headless engine through the runtime
  handshake file (default, `--runtime-file`, or `DEVELOPAA_RUNTIME_FILE`),
  complete the authenticated `initialize` handshake with `kind: "cli"`, and
  call only documented read-only IPC methods. `--json` prints machine-readable
  JSON; exit codes are stable: 0 success, 1 command/doctor failure, 2 usage or
  unsupported option combination, 3 workspace selector not found or ambiguous,
  4 engine unavailable or handshake failure. Workspace selectors resolve
  read-only by exact ID, canonicalized path, or unique case-insensitive name.
  The CLI never prints the runtime token, writes no engine data, and makes no
  network requests. `api` and `database` clear API secret values and re-redact
  history URLs/errors before output; `services` lists tracked desktop-managed
  task processes by task id (`script` field) with no output/exit history (empty
  on a headless engine). `open` is a local OS action
  after read-only IPC workspace resolution: it launches the platform file
  manager for the validated registered folder without a shell and fails with
  exit 3 for a missing workspace or exit 1 when the folder is unavailable.
- **Local plugin and security commands:** the existing `developaa plugin`
  lifecycle commands operate on the local plugin store and reject `--json`.
  `developaa security scan <workspace>` is a local scan command with text and
  `--json` output: it resolves the workspace through a reachable engine first
  and falls back to opening local Core storage, then uses the shared bounded
  collection/scanner/extension orchestration and the local plugin/trust stores.
  It does not use an engine IPC method for the scan itself.

The CLI does not implement the Tauri command surface, source viewing, diff
collection, editor launching, network
latest-release or advisory checks, API/database mutations or requests/queries,
service start/stop/restart controls, or direct desktop GUI launch over IPC. It
requires a running engine for engine commands; there is no second engine
implementation. The `security scan` fallback to local Core storage is the narrow
exception for resolving a workspace when no engine is reachable.

### Connectors (`extensions/vscode`, `extensions/jetbrains`, `extensions/neovim`)

Connectors are deliberately thin metadata-only clients. They all:

- discover `runtime.json` in the platform-specific runtime directory;
- connects over the local named pipe or Unix domain socket from `runtime.json`;
- sends `protocolVersion` and `supportedProtocolVersions`, validates the
  negotiated version and required capabilities, and checks `supportedMethods`
  before sending requests or notifications;
- surfaces structured JSON-RPC errors (`code`, `kind`, `retryable`,
  `retryAfterMs`) and retries a `rate_limited` request at most twice after the
  advertised bounded delay;
- registers the primary workspace folder and uses the returned project ID;
- debounces and publishes diagnostics (700 ms), git state (1.5 s), and active
  editor activity (350 ms);
- bounds outgoing buffered data at the 8 MiB protocol limit, closes and
  reconnects when a frame or buffer limit is exceeded, and pings every 30 s
  with a 5 s timeout;
- reconnects with exponential backoff (2 s to 10 s) after a socket close,
  handshake rejection or timeout, heartbeat failure, or limit violation, then
  re-registers and republishes the workspace state;
- exposes enable/disable and per-signal capture settings.

They never read source contents, terminals, or environment files. The VS Code
extension is TypeScript over `net.connect`; the Neovim connector is pure Lua
(`vim.uv` pipes, `vim.diagnostic`, fixed read-only `git status`, pure-Lua
SHA-1); and the JetBrains connector is a Java 21 core plus an IntelliJ Platform
2024.3+ plugin, using `SocketChannel` with `UnixDomainSocketAddress` on Unix
and an `AsynchronousFileChannel` over the Windows named pipe. All three allow at
most one fixed read-only
`git --no-optional-locks -C <root> status --porcelain=v2 --branch
--untracked-files=normal` invocation without a shell for git metadata; no
connector launches shells or arbitrary processes or modifies project files. See
the [connector guide](../protocol/connectors.md) for the contract, conformance
checklist, and local conformance kit.

### Desktop tool adapters (available)

The desktop shell also hosts bounded local workflows that are not IDE
collection:

- environment probing for common toolchains, with declared-requirement
  comparison and requirement-driven package-manager probes;
- dependency inventory from direct manifest declarations and supported
  root-level lockfiles, an explicit local npm-only installed-state check of
  direct registry-identified entries against `node_modules` metadata,
  CycloneDX 1.5 SBOM export to a new local file, an explicit
  npm/crates.io/PyPI/Packagist latest-release lookup for direct
  registry-identified resolved versions, and an explicit OSV.dev advisory
  lookup of registry-identified resolved versions, the last two after UI
  confirmation;
- project task discovery (package scripts with detected package manager,
  Cargo, Go, Make, and Composer) and fixed-argument start/restart/stop with
  bounded per-line stdout/stderr capture, session exit status, and
  process-tree termination;
- local TCP listener inspection with managed-service correlation for the
  tracked PID and its descendants (exact-PID fallback when parent data is
  unavailable), plus a validated loopback open-in-browser action;
- on-demand bounded staged/unstaged/untracked Git diffs and open-in-editor at a
  validated project `file:line:column` (or file), with OS file-manager fallback
  and frontend clipboard copy when both launches fail;
- metadata search over existing local metadata (no source indexing);
- HTTP requests through the local engine;
- read-only PostgreSQL, MySQL, and SQLite profile management, schema
  inspection, queries, explicit cancellation of the active query, bounded
  history, and CSV/JSON result export;
- local unified security scanning: built-in credential/TLS pattern rules plus
  installed active security extensions with bounded scan-listed file reads,
  validated/attributed findings, per-source coverage statuses (ran, disabled,
  not-granted, failed, skipped), a 500-finding cap, and truncation reporting;
- scoped source viewing; and
- project removal, which stops managed processes for that project before
  unregistering its metadata.

These adapters are invoked only by explicit user action. A read-only subset — the
environment, dependency inventory, local npm installed-state, raw ports, saved
API/database metadata with redacted history, and the desktop managed-service
snapshot — is exposed through the documented local IPC methods to the
task-oriented CLI and other authenticated local clients. The desktop command
surface, source viewing, network checks, service lifecycle controls, HTTP
requests, database queries, and desktop-only managed-service port annotations
are not available to IDE connectors.

### Local plugin platform

The desktop can install local `.dap` packages, display requested capabilities,
persist user grants, run plugins through a re-executed worker process hosting
Wasmtime, and enable, disable, and uninstall installed versions. The `developaa
plugin` CLI provides the same local developer lifecycle plus deterministic
package building, key generation, signing, and explicit local signer pinning.
Three internal WASM plugins exercise project/diagnostic reads, Git
status/notification/UI contributions (`workspace-overview`, `git-hygiene`), and
bounded security scanning with five XSS rules (`security-xss`). A manifest
`security.rules` contribution requires all four high-risk `security.*`
capabilities and marks the active installed version as a scan source. Scan mode
is a distinct worker invocation restricted to those security capabilities and
its own limits (100 million fuel, 30-second guest timeout, 60-second worker
deadline, call count based on file count capped at 20,000, at most 1,000 finding
events); normal `run` exposes only an inactive `security.scan.context` response.

The WASI context has no filesystem preopens, inherited streams, environment,
arguments, TCP, or UDP access. Runtime fuel, memory, instance/table, payload,
guest wall-clock, and 64-call per-invocation host-call quota limits are enforced;
capability requests and successful handler responses are validated against the
v1 schemas (invalid responses fail and are audited, and Git status responses
exclude file-status details and commit history), and capability handlers run on
worker threads with a two-second per-call deadline that returns audited failures
for timeouts or panics. Calls beyond the host-call quota fail before handler
dispatch and only the first excess call is audited. Each CLI/desktop invocation
re-executes the host executable in hidden worker mode over a bounded JSON/NDJSON
stdin/stdout protocol; the worker independently revalidates the installed
package, grants, and enabled state, and the parent validates events, forwards
notifications, and enforces a 30-second hard deadline by killing and waiting
for the worker on timeout, protocol violation, callback failure, or abnormal
exit. A timed-out handler cannot be cancelled inside the live worker and may
run detached until the worker emits its final event and exits, or the parent
kills the worker at the hard deadline. This is same-user process containment,
not an OS sandbox, and pending handler threads inside the public in-process
`WasmPluginHost` API remain detached. Local packages may be side-loaded
unsigned for a first version or signed with local Ed25519 keys; signed installs
pin the developer key for the plugin ID and require explicit `plugin trust-signer`
replacement for a different key. Signatures and pins prove package integrity and
local signer continuity, not publisher identity or revocation. A separate local
publisher trust store can explicitly trust optional manifest `publisherId`
values, verify imported offline key-rotation and signed revocation records, and
fail closed on invalid state; it is local mutable trust, not public publisher
verification or registry key distribution. Local lifecycle audit logs and
update/rollback exist, while public publisher identity, registry key
distribution, an OS-level sandbox beyond worker-process containment, external
security review, and marketplace services are not implemented. See
[plugins.md](plugins.md) and [plugin-adrs.md](plugin-adrs.md) for the v1 contract
and security gates.

## Data flow

1. The core starts and binds the endpoint.
2. It writes `runtime.json` containing the endpoint, a random per-run token,
   PID, protocol version, and server version.
3. A connector reads the handshake, opens the socket, and sends
   `initialize` with the token.
4. The connector sends `workspace/register` plus `diagnostics/publish`,
   `git/publish`, and `activity/publish`.
5. Registration normalizes the project path, derives a stable workspace ID,
   reuses an existing record for the same path, and attempts an engine-side git
   collection with the local git executable. Connector git publications can
   still refresh the status.
6. The core normalizes diagnostics, updates in-memory state, persists the
   affected workspace, and emits `CoreEvent::ProjectUpdated`.
7. The Tauri bridge serializes the event to the webview; React refetches the
   dashboard and the project view.
8. On exit, the core removes the handshake file if it still belongs to this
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

## Diff and editor handoff flow

This flow is also desktop-only and separate from connector collection:

1. The user opens a changed file or selects Open in editor from a diagnostic,
   preview, or Git row.
2. For a diff, React invokes `read_project_diff`; the Tauri command validates
   the relative path inside the registered root (rejecting traversal,
   symlink/reparse escapes, and sensitive paths) and runs bounded local git
   commands without a shell to collect staged, unstaged, and untracked unified
   sections. The diff is returned for display only and defaults to diff mode in
   the preview, with a read-only Monaco toggle.
3. For Open in editor, React invokes `open_project_location`. Rust resolves and
   validates the relative path inside the registered root (deleted files use
   the nearest existing ancestor), selects a detected VS Code-family CLI, and
   launches fixed arguments (`--reuse-window --goto <abs>:line:column` when a
   line is present, `--reuse-window <abs>` otherwise). If no CLI launches, it
   falls back to the OS file manager; if that also fails it returns an error and
   the frontend copies the absolute `path:line:column` to the clipboard and
   shows a toast.
4. Neither flow writes project files, persists contents, notifies connectors,
   or uploads data. Git remains inspection-only: no staging, committing, or
   branch operations exist.

## Local tools flow

The local tool workflows are explicit actions. Desktop-only tools are invoked by
React through a specific Tauri command; the read-only environment, dependency
inventory, local npm installed-state check, and raw port subset can also be
requested by the CLI through the documented local IPC methods back to the same
engine:

1. React invokes a specific Tauri command from an explicit user action, or the
   CLI sends one documented read-only IPC request to the running engine.
2. The shell resolves the registered project root or validates the submitted
   connection details, API workspace metadata, database profile metadata, HTTP
   health-probe URL, or container action and hex ID; container listing takes no
   input and resolves registered project roots only for exact Compose
   working-directory attribution. The engine resolves the workspace for IPC
   metadata requests and runs environment/port work in blocking tasks.
3. The adapter performs one bounded operation: probe a toolchain, read direct
   dependency declarations and local npm installed-state metadata, run a
   validated task through fixed arguments, list local TCP listeners, open a
   validated loopback service URL in the default browser, send one explicit
   HTTP health probe, list Docker containers or perform a confirmed
   fixed-argument start/stop/restart action, read one source file or collect
   one per-file diff, open a validated project location in an editor CLI or
   file manager, assemble a bounded in-memory metadata search index from
   existing local tool data, send one HTTP request, inspect a read-only schema,
   run one read-only query, or scan bounded files. API secrets and database
   passwords are read from the operating system credential store only when a
   request or connection is prepared.
4. The result returns to the webview for display. Service output continues over
   `developaa://service` until the process exits or is stopped; when local
   persistence is explicitly enabled, sanitized lines are also appended to
   bounded per-workspace JSONL files.
5. Nothing is uploaded. Saved API collections, environment metadata, redacted
   request history, database profile metadata, and bounded query history are
   the tool records persisted in Sled; opt-in persisted service logs are stored
   outside Sled as bounded JSONL files. API secret values and database passwords
   stay in the operating system credential store. Source and diff contents,
   database schema snapshots, query results, container inspection and control
   results, HTTP health probe results, metadata search indexes, session exit
   records, and other session tool results are not persisted.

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
`git`, `activity`, `api`, `database`) under the platform data directory:

- Windows: `%LOCALAPPDATA%\Developaa`
- Unix: `$XDG_DATA_HOME/developaa` or `~/.local/share/developaa`

Projects survive desktop restarts. A restored project whose folder no longer
exists is marked unavailable when it is read; the record and its stored state
are retained so the developer can reconnect the folder or remove the workspace.
Removing a workspace through `workspace/unregister` or the desktop
`remove_project` command deletes its records. Desktop removal first stops
managed processes started from that project; it does not delete project files.

Sled remains the structured workspace persistence engine. Bundled SQLite is used
only by the read-only database driver and is not a second store or an engine
migration. Opt-in managed-service logs are stored separately under
`service-logs/` in the application data directory: logging is off by default, a
`settings.json` preference enables it, each workspace maps to a hex-encoded
`ws-*.jsonl` file, credential-like values are redacted before writing, lines are
truncated to 8 KiB, and files compact to 500 lines and 256 KiB retained per
workspace when they exceed twice the limit. The service log setting, retention
display, and clear controls are explicit, and workspace removal deletes its
persisted log file. Persisted service logs are excluded from the application log
export. Source-viewer and diff-preview contents are never written to Sled.
Open-in-editor outcomes and clipboard fallback copies are not persisted.
Container inspection
and control results and HTTP health probe results are session-only and not
persisted. Metadata search indexes are
assembled in memory per request and never persisted. The `api` record contains
collections, environment metadata (secret variables keep only their name and
flag), and redacted history; API secret values are stored only in the operating
system credential store. The `database` record contains PostgreSQL, MySQL, and
SQLite profile metadata (URLs cannot embed passwords; SQLite URLs are local file
paths) and bounded query history (SQL text, profile names, status including
cancelled, timing, and redacted errors). PostgreSQL and MySQL passwords are
stored only in the operating system credential store; SQLite profiles have no
password. Schema snapshots and query result rows are not persisted.

## Current vs planned modules

| Module or area | Status | Notes |
| --- | --- | --- |
| `apps/desktop` shell | Current | Tauri 2, embedded core and IPC server |
| Desktop UI stack | Current | React 19, TypeScript, Vite, Tailwind CSS v4, shadcn/ui-style components, Radix, `lucide-react`, bundled fonts |
| Extensions and integrations view | Current | Local package install, capability grants (including high-risk security capabilities), run, enable/disable, uninstall, publisher trust display, audit export, and connector status |
| Read-only source, diff, and editor handoff | Current | Monaco lazy-loaded source preview and on-demand staged/unstaged/untracked diff preview (bounded 256 KiB per section with binary/truncation flags, read-only); scoped `read_project_source`/`read_project_diff`; `open_project_location` validates paths inside the registered root, opens a detected VS Code-family CLI with fixed arguments, falls back to the OS file manager, then copies the absolute path in the frontend if both fail; no persistence or upload |
| Rust core, IPC, diagnostics, git, projects, analysis | Current | Local intelligence foundation |
| Sled persistence | Current | Versioned migrations, pre-migration backup, duplicate-path reconciliation |
| VS Code connector | Current | Metadata only; no source contents; protocol/capability negotiation, structured errors, bounded rate-limit retry, 8 MiB frame/outbound-buffer bound, and backoff reconnect |
| JetBrains connector | Current | Metadata only; IntelliJ Platform 2024.3+ plugin over a dependency-free Java 21 core; Unix socket or `AsynchronousFileChannel` named pipe; same protocol limits and retry/reconnect behavior; builds against the IntelliJ Platform SDK |
| Neovim connector | Current | Metadata only; pure Lua over `vim.uv` pipes; same protocol limits and retry/reconnect behavior; headless conformance checks |
| Connector conformance | Current | Reusable local kit (`tests/connector-kit.mjs`) and suite (`tests/connector-conformance.mjs`) for wire protocol 1.0, the compiled VS Code client, the headless Neovim connector, and the Java JetBrains core via its probe; guide and checklist in `docs/protocol/connectors.md` |
| Environment inspector | Current | Base toolchain probes, requirement-driven package-manager probes, declared-version comparison, manifests, and discovered project tasks (package scripts with detected manager, Cargo, Go, Make, Composer) per workspace. Read-only: no install or switch |
| Dependency inventory | Current | Direct declarations from seven manifest formats plus resolved versions from `package-lock.json`, `pnpm-lock.yaml` (`packages` section), `yarn.lock` (Classic and Berry), `Cargo.lock`, `poetry.lock`, `Pipfile.lock`, and `composer.lock`. Direct, local, and transitive entries are marked; Python names use PEP 503 normalization, Composer names are lowercase, custom-registry/git/URL/unconfirmed sources are not treated as public registry identities, and `go.sum` is reported without parsing. The resolved snapshot can be exported as CycloneDX 1.5 JSON, direct registry-identified resolved versions can be compared with current npm/crates.io/PyPI/Packagist latest releases on explicit action, registry-identified entries can be checked against OSV.dev on explicit action, and direct registry-identified npm entries can be compared with local `node_modules` metadata on explicit local action with no network access. Cargo, Python, and Composer installed state, pnpm symlink layouts, Yarn Plug'n'Play, declared-range compatibility, and fix data are not checked |
| Service manager | Current | Discovered package-manager/Cargo/Go/Make/Composer tasks validated against a fresh catalog with fixed-argument commands and no shell, duplicate-start guard, process metadata, global Services view and status-bar indicator, bounded session stdout/stderr (8 KiB lines with truncation marker), failure/exit visibility, opt-in bounded local persisted logs with retention/clear controls and project-removal cleanup, restart, session exit status, and process-tree stop on stop/project removal/app exit; explicit HTTP health probes send one bounded GET and report status/timing metadata for the session without changing listener health labels |
| Local port inspection | Current | TCP listeners with process metadata; managed-service correlation for the tracked PID and its descendants via the process-parent map (exact-PID fallback when parent data is unavailable), with validated loopback open-in-browser action |
| HTTP health probe | Current | Explicit one-shot GET to a validated HTTP/HTTPS URL with no embedded credentials, no redirect following, 5-second total and 3-second connect timeouts, 64 KiB discarded body-read bound, URL-omitting errors, and session-only status/timing output; no response headers/bodies, persistence, or automatic probing |
| Container inspection and controls | Current | Explicit Docker CLI `docker ps` listing (latest 100 containers, fixed arguments, 10-second timeout, bounded output) with exact Compose working-directory project attribution and session-only results; separate confirmed `start`/`stop`/`restart` actions validate a 12–64-character hex ID, use fixed Docker CLI arguments without a shell (20-second timeout, bounded output), and keep results session-only; no container logs, `exec`/`rm`, or Compose launch |
| Metadata search | Current | On-demand bounded in-memory index over registered project metadata, diagnostics, declared and resolved dependencies, local TCP listeners, and desktop actions; local filtering, project links, truncation/failure reporting, no source indexing, persistence, or network access; UI labeled "Metadata Search" / "Workspace metadata search" and states source files are not indexed |
| API inspector | Current | HTTP/HTTPS requests, headers, bodies, response inspection, timing, collections, environments, redacted history, keyring secrets, and local import/export |
| Database inspector | Current | Workspace-scoped PostgreSQL and MySQL profiles with keyring passwords plus read-only SQLite file profiles, schema tree, bounded history, read-only SELECT/WITH/EXPLAIN through a single-statement gate with explicit cancellation, and CSV/JSON result export |
| Security inspection | Current | Unified bounded local scan combining the built-in pattern rules with active installed security extensions (shared report for desktop Security view/project Security tab and CLI `security scan`), per-source status/coverage gaps, 500-finding cap, and source/rule attribution; advisory lookup is a separate dependency action |
| Headless daemon | Current | Same core and IPC server as the desktop |
| Shared environment and ports | Current | `developaa-environment`: read-only requirement evaluation, fixed tool probes, project task discovery (package scripts with detected manager, Cargo, Go, Make, Composer), and local TCP listener collection with process-parent data used by desktop and IPC; no writes, installs, or network |
| Task-oriented CLI | Current | Read-only `status`, `projects`, `project`, `diagnostics`, `dependencies [--installed]`, `ports`, `environment`, `api`, `database`, `services`, and `doctor` over authenticated local IPC with JSON output and stable exit codes, plus local OS file-manager `open` after read-only workspace resolution; requires a running engine for engine commands; no API/database mutations or requests/queries, service controls, network checks, or source viewing; `ports` omits desktop managed-service annotations and `services` is empty on a headless engine; local `security scan` also resolves the workspace over IPC when reachable and falls back to local Core storage; `plugin` subcommands are local and reject `--json` |
| Plugin development CLI | Current | Scaffold, build, pack, validate, keygen, sign, install, update, rollback, list, run, enable, disable, uninstall, audit, trust-signer, and separate local publisher-trust roots/rotation/revocation/import; rejects `--json` and remains local |
| Plugin host and Rust SDK | Current | Local Wasmtime host, minimal workspace SDK, isolated worker mode, security scan mode and contribution/capability model, unified findings; public SDK release and registry remain open |
| Extension marketplace | Planned | No registry, publisher verification, reviews, downloads, or update service |
| Runtime switching and environment installation | Planned | Profiles compare declarations with installed versions; no install or switch workflow |
| Dependency intelligence | Partial | Explicit OSV.dev advisory lookup, fixed npm/crates.io/PyPI/Packagist latest-release comparison for registry-identified resolved versions, and an explicit local npm-only installed-state metadata check; no Cargo, Python, or Composer installed state, `go.sum` parsing, declared-range compatibility, reachability, or automatic advisory feed |
| AI development assistant integration | Planned | No AI provider or context assembly |
| SQLite engine storage | Planned | Engine workspace persistence remains Sled only; opt-in bounded service logs are local JSONL files, and the read-only SQLite driver opens user database files without storing application data |
| Release automation | Partial | Cross-platform CI and a Windows signed-release workflow are configured; no signed release has been published |

## Process model

- **Desktop mode:** the Tauri process is the core. The window closes, the core
  stops. The single-instance plugin focuses the existing window when the
  application is launched again.
- **Headless mode:** `developaa-daemon` runs the same core and IPC server
  without a UI.
- **CLI mode:** `developaa` is a short-lived client. Its engine commands
  connect to whichever desktop or headless engine owns the runtime handshake
  (exit code 4 when none is reachable) and never open Sled directly. `open`
  resolves a registered workspace over read-only IPC and then launches the local
  file manager. Its plugin subcommands work locally against the plugin store.
  `security scan` resolves the workspace over IPC when an engine is reachable
  and otherwise opens Core storage read-only to select the workspace and run the
  local bounded scan; it does not write engine data.
- Both engine hosts open the same Sled database, so they are mutually exclusive.
  A second engine process fails to acquire the database lock rather than
  corrupting state.

## Design constraints

- Analysis logic stays in Rust; React presents results and collects explicit
  form input for local tools.
- Workspace metadata collection is push-based from connectors. The engine core
  does not crawl source trees or read arbitrary project files on its own. It
  reads supported manifests and lockfiles for environment/task discovery and
  dependency inventory and runs `git status` for git collection, both against a
  registered project root and only on registration, refresh, or an explicit
  request. Per-file diffs, source display, security scan file collection, and
  editor handoff are desktop shell/CLI commands on explicitly requested
  validated root-relative paths. Connectors may run only one fixed, read-only
  `git status` command without a shell for git metadata; they never modify
  project files.
- Project identity is derived from the normalized path, so the desktop and a
  connector converge on one workspace record for the same folder. Task launch
  revalidates the requested task id against a freshly discovered catalog,
  rebuilds commands from fixed argument lists without shell interpolation, and
  isolates/terminates managed process trees on stop, project removal, and app
  exit. Path handling for diffs and open-in-editor stays inside registered roots
  and rejects escapes and sensitive files.
- Source-file reads for display use only the scoped `read_project_source`
  command, per-file Git diffs use only the scoped `read_project_diff` command
  (bounded local git read-only commands on one validated path), security scans
  use the shared bounded collector/scanner and, for extensions, read only
  scan-listed regular UTF-8 files (<=1 MiB) inside the canonical project root
  through the isolated scan worker, and editor handoff uses only
  `open_project_location` (validated relative path, fixed editor-CLI or
  file-manager arguments). Source contents are not persisted; security findings
  and evidence stay in the in-memory scan report/UI (or printed CLI output), and
  only scan outcome/audit metadata is written to the plugin audit log.
- Environment inspection reads root-level manifests and version files, then
  executes fixed version probes with the ambient PATH; task discovery reads
  those manifests (package scripts with detected manager, Cargo, Go, Make,
  Composer) without running them. Comparisons are advisory;
  Developaa never installs, upgrades, or switches tools.
- Dependency inventory reads direct declarations plus supported root-level
  lockfiles. The inventory itself does not read dependency directories or
  contact registries. A separate explicit local action reads
  `node_modules/<package>/package.json` metadata for direct registry-identified
  npm entries resolved in `package-lock.json`, `pnpm-lock.yaml`, or `yarn.lock`,
  with canonicalized root
  containment, symlink/reparse-point rejection, 200-package, 256 KiB-per-file,
  and 4 MiB-total limits, no network access, no writes, and session-only
  results; Cargo, Python, and Composer installed state, transitive-package
  installed state, pnpm symlink layouts, Yarn Plug'n'Play, and declared-range
  compatibility are not checked. Registry latest-release and advisory checks are
  separate explicit actions: the desktop confirms first, then the latest-release
  check sends only direct registry-identified package names to fixed
  npm/crates.io/PyPI/Packagist endpoints, while the advisory check sends
  registry-identified package names, versions, and ecosystems to fixed OSV.dev
  endpoints, both with bounded requests, responses, and time.
- The security scan reads bounded text files only when the developer starts a
  scan: up to 5,000 files at most 1 MiB each, depth 12, skipping symlinks and
  ignored dependency/build directories. The built-in scanner never returns
  matched values. An active installed extension with all four security
  capabilities granted runs in its own isolated scan worker and can read only
  listed files; findings are validated, attributed to declared rule metadata,
  deduplicated, and capped at 500. Coverage gaps from failed/skipped/truncated
  sources are reported as partial; disabled and not-granted sources are opt-outs.
  Scan reports are session-only and findings are never written to the audit log.
- Container listing runs only fixed `docker ps` arguments through the installed
  Docker CLI on explicit action, without a shell, with a 10-second timeout and
  bounded output; confirmed start, stop, and restart actions accept only a
  validated action and 12–64-character hex container ID, use fixed Docker CLI
  arguments without a shell with a 20-second timeout and bounded output, and
  require confirmation in the UI (not enforced in Rust). Neither reads container
  logs or runs `exec`/`rm`/Compose, and results stay session-only. Both contact
  the configured Docker daemon/context, which may be remote.
- Explicit HTTP health probes accept one validated HTTP/HTTPS URL without
  embedded credentials, send one GET without following redirects, bind total and
  connect time and discard at most 64 KiB of body, return only status and timing
  metadata for the session, omit the URL from errors, and never alter
  managed-service listener health.
- Metadata Search indexes existing in-memory metadata and diagnostics, the
  supported dependency inventory for at most 50 available projects, and local
  TCP listeners, with project, diagnostic, dependency, port, and field limits
  and truncation/failure reporting. It never indexes source files, never
  persists, and never contacts the network; the UI states that source files are
  not indexed and this is not full-text source search.
- API and database adapters open connections only for a submitted request,
  schema inspection, or query, and the registry and advisory adapters connect
  only after UI confirmation. They are not background network activity. Saved API
  collections, environment metadata, redacted request history, database profile
  metadata, and bounded database query history are workspace-scoped engine data;
  API secret values and database passwords live in the operating system
  credential store and are resolved only on send or connection. History excludes
  HTTP headers, bodies, and secret values, and API exports exclude secrets and
  history and never overwrite existing files. Database result exports exclude
  connection and query metadata and never overwrite existing files.
- Service output is session-scoped and is not written to Sled. Database schema
  snapshots and result rows are session-scoped; database query history stores
  local SQL text and redacted errors until cleared. Listening-port, HTTP health
  probe, and container inspection and control results are session-scoped.
- Cross-platform paths and transports are isolated behind
  `developaa-common::paths` and `developaa-ipc::transport`. The task-oriented CLI
  uses `developaa-ipc::IpcClient`; it reads no engine database directly for
  engine commands and calls only documented read-only methods. The local
  `security scan` fallback opens Core storage only to resolve a workspace when
  no engine is reachable and does not write engine data.
- Environment requirement evaluation/probes, project task discovery, and
  listening-port collection live in the shared read-only
  `developaa-environment` crate used by the desktop and the IPC server. The
  desktop applies managed-service port annotations around that shared result
  using tracked PIDs and the process-parent map (exact-PID fallback); the raw
  IPC/CLI result stays annotation-free.
- New connectors implement the same JSON-RPC surface and follow the
  [connector guide](../protocol/connectors.md) and local conformance kit; no
  core changes should be required for another editor.
- New capability adapters must define their data contract, storage policy, and
  privacy boundary before they are added.
- Planned plugins go through the Plugin Host and versioned capabilities. They do
  not receive raw desktop commands, arbitrary file access, credentials, or the
  local IPC token.
- Marketplace, signing, sandbox, and review behavior must be validated before a
  public extension registry is opened.
