# Developaa

**Developer intelligence that runs on your machine.**

Developaa connects your IDE to a local Rust engine and a React desktop app. It
turns the diagnostics, git state, and editor activity scattered across your
workspaces into one live overview of what needs attention — without uploading
source code anywhere.

```
┌────────────────────┐        authenticated local IPC        ┌─────────────────────┐
│  VS Code extension │  ───────────────────────────────▶   │   Rust core         │
│  diagnostics       │   named pipe / Unix domain socket     │   analysis          │
│  git state         │   JSON-RPC 2.0                        │   storage           │
│  workspace + file  │                                       │   project registry  │
└────────────────────┘                                       └──────────┬──────────┘
                                                                        │ events
                                                                        ▼
                                                             ┌─────────────────────┐
                                                             │  React + Tauri      │
                                                             │  dashboard          │
                                                             └─────────────────────┘
```

The desktop app embeds the core and the IPC server. A headless daemon is also
available for editor-only setups.

## Repository layout

| Path | What lives there |
| --- | --- |
| `apps/desktop` | React 18 + TypeScript UI and the Tauri 2 shell in `src-tauri` |
| `crates/developaa-core` | Shared state, snapshots, dashboard, events, persistence |
| `crates/developaa-analysis` | Health scoring and diagnostic summaries |
| `crates/developaa-diagnostics` | Normalization, deduplication, size limits |
| `crates/developaa-git` | `git status --porcelain=v2` collector and parser |
| `crates/developaa-projects` | Workspace registry and manifest-based language detection |
| `crates/developaa-ipc` | Named pipe / Unix socket transport and JSON-RPC server |
| `crates/developaa-storage` | Sled-backed local persistence |
| `crates/developaa-daemon` | Headless engine binary |
| `crates/developaa-protocol` | Shared domain types, RPC envelope, method names |
| `extensions/vscode` | First-party VS Code collector |
| `docs` | Architecture, protocol, security, and development guides |
| `schemas` | JSON schemas for the runtime handshake and core events |

## Quick start

Prerequisites: Rust 1.92+ (tested with 1.100), Node 20+ (tested with 26),
npm 10+, and VS Code 1.85+ if you want live IDE data. Tauri uses the system
WebView2 runtime on Windows and WebKitGTK on Linux.

```bash
# 1. Install desktop dependencies
cd apps/desktop
npm install

# 2. Run the desktop app with the embedded core
npm run tauri:dev
```

The app starts in **Demo data** mode in a plain browser. Inside Tauri it always
talks to the embedded core; the badge switches to **Live core**.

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
`runtime.json`, registers the workspace, and publishes diagnostics and git
state. The dashboard updates over live events.

### Headless core

Use the daemon when you want analysis and persistence without the desktop
window:

```bash
cargo run -p developaa-daemon
```

Only one core can own the data directory at a time. Stop the daemon before
starting the desktop app (and vice versa); sled keeps an exclusive lock.

## Development commands

```bash
# Rust
cargo test --workspace
cargo build --workspace

# End-to-end local IPC check (starts a temporary daemon)
node tests/ipc-smoke.mjs

# Desktop UI
cd apps/desktop
npm run dev        # browser preview with demo data
npm run build      # type-check and production build
npm run tauri:dev  # desktop with live core
npm run tauri:build

# VS Code extension
cd extensions/vscode
npm run compile
npm run watch
```

See [docs/development/getting-started.md](docs/development/getting-started.md)
for the full setup, architecture notes, and troubleshooting.

## Privacy

Developaa collects metadata only:

- diagnostics: severity, message, rule code, source, file path, line/column
- git: branch, upstream, ahead/behind, change counts, changed file paths
- workspace: root path, detected language/framework, IDE name/version
- activity: active file path and language identifier

It never collects source file contents, terminal history or output, `.env`
files, secrets, or credentials. There is no cloud component and no network
upload path. See [docs/security/privacy.md](docs/security/privacy.md).

## Status

Early vertical slice (`0.1.0`): VS Code → local IPC → Rust analysis → React
dashboard, with persistence and live updates. JetBrains and Neovim connectors,
deeper historical trends, and packaged installers are next.

## License

MIT
