# Getting started

This guide gets all three moving parts running on one machine: the desktop app,
the embedded Rust core, and the VS Code connector.

## Prerequisites

| Tool | Minimum | Tested |
| --- | --- | --- |
| Rust (cargo) | 1.92 | 1.100.1 |
| Node.js | 20 | 26.14.0 |
| npm | 10 | 11.21.3 |
| VS Code | 1.85 | 1.96.x |
| git | any recent | 2.x |

Platform notes:

- **Rust version:** the Tauri 2 desktop shell in `apps/desktop/src-tauri` sets the
  Rust minimum (Tauri 2.13 requires 1.92). The core crates and daemon build with
  older toolchains, but the full repository uses the higher minimum.
- **Windows:** WebView2 is required by Tauri. It ships with current Windows 10
  and 11. Tauri also needs the MSVC build tools.
- **Linux:** install WebKitGTK and the usual Tauri system packages for your
  distribution.
- **macOS:** Xcode command-line tools.

## 1. Build and test the Rust workspace

From the repository root:

```bash
cargo build --workspace
cargo test --workspace
```

This builds the core libraries, the IPC transport, and the headless daemon.

To verify the full local stack without opening the desktop, run the smoke test.
It builds the daemon, starts it on a private endpoint, performs the token
handshake, registers a temporary workspace, publishes diagnostics/git/activity,
and checks the dashboard:

```bash
node tests/ipc-smoke.mjs
```

## 2. Run the desktop app

```bash
cd apps/desktop
npm install
npm run tauri:dev
```

The first Tauri compile downloads and builds the webview shell and can take
several minutes. When the window opens:

1. The core creates the data directory and opens sled.
2. It binds the named pipe or Unix socket.
3. It writes `runtime.json`.
4. React loads the dashboard and listens for `developaa://event`.

If no connector has registered a workspace yet, the dashboard shows an empty
state. That is expected on first launch.

### UI-only preview

```bash
cd apps/desktop
npm run dev
```

Open `http://localhost:1420` in a browser. Outside Tauri the app uses realistic
demo data so you can work on the UI without a core. The badge shows
**Demo data**. Inside Tauri the app never uses demo data.

### Production build

```bash
npm run tauri:build
```

Use `npm run tauri:build -- --no-bundle` if you want just the executable, or
when installer tooling (WiX/NSIS) is not installed.

## 3. Build and run the VS Code connector

```bash
cd extensions/vscode
npm install
npm run compile
```

### Option A: Extension Development Host

1. Open `extensions/vscode` in VS Code.
2. Press `F5`.
3. In the new window, open a project folder.
4. Check the status bar for the Developaa item.

### Option B: Package and install

```bash
npx @vscode/vsce package --allow-missing-repository
code --install-extension developaa-vscode-0.1.0.vsix
```

Reload VS Code after installing.

### What should happen

The extension:

1. reads `runtime.json` from the platform default (or `developaa.runtimeFile`);
2. connects to the named pipe/socket;
3. sends `initialize` with the token;
4. registers the primary workspace folder;
5. publishes diagnostics, git status, and active-editor activity.

The desktop badge switches to **Live core** and the project appears within a
second or two.

## 4. Headless mode

```bash
cargo run -p developaa-daemon
```

Useful flags:

```bash
cargo run -p developaa-daemon -- --data-dir D:\tmp\developaa-data
cargo run -p developaa-daemon -- --token dev-token
cargo run -p developaa-daemon -- --no-runtime-file
```

The daemon and the desktop cannot run at the same time because sled holds an
exclusive lock on the data directory. Stop one before starting the other.

## Data locations

| Purpose | Windows | Unix |
| --- | --- | --- |
| Data + database | `%LOCALAPPDATA%\Developaa` | `$XDG_DATA_HOME/developaa` or `~/.local/share/developaa` |
| Runtime handshake | `%LOCALAPPDATA%\Developaa\runtime.json` | `$XDG_RUNTIME_DIR/developaa/runtime.json` or the data dir |
| IPC endpoint | `\\.\pipe\developaa` | `<runtime dir>/developaa.sock` |

## Troubleshooting

### Badge stays on “Demo data”

That is expected in a browser. Inside Tauri, **Demo data** means the app is not
in a Tauri context; check that you launched it with `npm run tauri:dev`, not
`npm run dev`.

### Connector stays disconnected

1. Confirm the desktop or daemon is running.
2. Confirm `runtime.json` exists:
   ```powershell
   Get-Content "$env:LOCALAPPDATA\Developaa\runtime.json"
   ```
3. Run **Developaa: Show Connection Status** from the command palette.
4. Run **Developaa: Reconnect to Desktop**.
5. Open the **Developaa** output channel for reconnect logs.

### `cargo test` fails with a file lock

Stop the desktop app and daemon. Sled keeps the database open while the process
runs.

### Port 1420 is already in use

Vite is configured with `strictPort: true`. Stop the other dev server or change
the port in `vite.config.ts` and `src-tauri/tauri.conf.json` together.

### Linux: socket permission denied

Check that `$XDG_RUNTIME_DIR` is set and owned by you. The core creates the
socket with mode `0600` inside `developaa/`.

### Extension compiled but nothing happens

VS Code does not load TypeScript directly. Run `npm run compile` (or `npm run
watch`) so `out/extension.js` exists, then reload the Extension Development
Host.

## Where to make changes

- New analysis rule: `crates/developaa-analysis`
- New diagnostic normalization: `crates/developaa-diagnostics`
- New RPC method: `crates/developaa-protocol/src/methods.rs`, then dispatch in
  `crates/developaa-ipc/src/server.rs`
- New desktop view: `apps/desktop/src/views`, wire it in `App.tsx`
- New connector: implement the handshake and publish methods from
  [docs/protocol/ipc.md](../protocol/ipc.md)
