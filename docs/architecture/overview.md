# Architecture overview

Developaa is split into a presentation layer, a local analysis engine, and
stateless IDE connectors. The engine is the only component that persists data;
the desktop is the only component that renders it.

## Components

### Desktop (`apps/desktop`)

- React 18 + TypeScript, built with Vite.
- Tauri 2 shell in `src-tauri`.
- Embeds `developaa-core` and the IPC server in-process.
- Exposes three Tauri commands to the webview:
  - `get_dashboard` → `DashboardSnapshot`
  - `get_project` → `ProjectSnapshot`
  - `get_runtime_status` → connection and storage metadata
- Bridges `CoreEvent` values to the webview on `developaa://event`.
- Falls back to realistic demo data **only** when running outside Tauri. A
  Tauri build never masks a core failure with demo data.

### Core (`crates/developaa-core`)

The core is a library, not an HTTP service. It owns:

- the project registry (`developaa-projects`)
- normalized diagnostics (`developaa-diagnostics`)
- git status snapshots (`developaa-git`)
- editor activity
- analysis summaries and the dashboard (`developaa-analysis`)
- sled persistence (`developaa-storage`)
- a `broadcast` event stream for subscribers

State is held behind `RwLock` inside `Arc<Core>`, so command handlers and event
forwarders can share it cheaply.

### IPC (`crates/developaa-ipc`)

- Binds a Windows named pipe (`\\.\pipe\developaa`) or a Unix domain socket.
- Speaks newline-delimited JSON-RPC 2.0.
- Requires an `initialize` handshake with the runtime token within 15 seconds.
- Limits connections to 32 and frames to 8 MiB.
- Forwards core events to connected clients as JSON-RPC notifications.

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

It never reads file contents, terminals, or environment files.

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

## Process model

- **Desktop mode:** the Tauri process is the core. The window closes, the core
  stops.
- **Headless mode:** `developaa-daemon` runs the same core and IPC server
  without a UI.
- Both open the same sled database, so they are mutually exclusive. A second
  process fails to acquire the database lock rather than corrupting state.

## Design constraints

- Analysis logic stays in Rust; React only presents results.
- All collection is push-based from connectors; the core does not crawl source
  trees or read files.
- Cross-platform paths and transports are isolated behind
  `developaa-common::paths` and `developaa-ipc::transport`.
- New connectors implement the same JSON-RPC surface; no core changes should
  be required for another editor.
