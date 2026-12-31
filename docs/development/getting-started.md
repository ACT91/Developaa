# Getting started

This guide gets all three moving parts running on one machine: the desktop app,
the embedded Rust core, and the IDE connectors.

## Prerequisites

| Tool | Minimum | Tested |
| --- | --- | --- |
| Rust (cargo) | 1.97 | 1.100.1 |
| Node.js | 20 | 26.14.0 |
| npm | 10 | 11.21.3 |
| VS Code | 1.85 | 1.96.x |
| JDK (JetBrains build) | 21 | 21.0.13.1 |
| Neovim | 0.10 | 0.13.0 |
| git | any recent | 2.x |

Platform notes:

- **Rust version:** wasmtime 51 in the plugin host sets the repository minimum
  (1.97). SQLx 0.9 in the database layer requires 1.94 and Tauri 2.13 requires
  1.92; the full repository therefore requires 1.97.
- **Windows:** WebView2 is required by Tauri. It ships with current Windows 10
  and 11. Tauri also needs the MSVC build tools.
- **Linux:** install WebKitGTK and the usual Tauri system packages for your
  distribution.
- **macOS:** Xcode command-line tools.
- **Network for the first install:** `npm install` and the first Cargo build need
  access to the npm and crate registries. After dependencies are present, the
  desktop's local UI assets do not require a CDN or network connection.

### Desktop UI dependencies

The desktop UI uses React 19, TypeScript, Tailwind CSS v4, shadcn/ui-style
components with Radix primitives, `lucide-react`, and Monaco Editor. Fonts are
bundled with `@fontsource` Inter and JetBrains Mono. Icons, fonts, and Monaco are
part of the frontend build; the app does not load them from a CDN at runtime.

`npm install` in `apps/desktop` installs the UI dependencies, including the
Monaco packages. Monaco is used only for the read-only local source viewer. It
is not an editing surface, and the desktop does not persist or upload the files
it displays. See [security/privacy.md](../security/privacy.md) for the boundary.

## 1. Build and test the Rust workspace

From the repository root:

```bash
cargo build --workspace
cargo test --workspace
```

This builds the core libraries, the shared read-only environment crate, the IPC
transport, the headless daemon, and the `developaa` CLI binary.

To verify the full local stack without opening the desktop, run the smoke tests.
`tests/ipc-smoke.mjs` builds the daemon, starts it on a private endpoint,
performs the token handshake, registers a temporary workspace, publishes
diagnostics/git/activity, and checks the dashboard. `tests/cli-e2e.mjs` also
exercises the read-only `developaa` CLI commands, JSON output, and stable exit
codes against a headless engine. Compile the VS Code extension, build the JetBrains conformance probe (JDK 21+),
and have Neovim 0.10+ available, then `tests/connector-conformance.mjs` runs the
reusable protocol conformance kit and the compiled VS Code client, headless
Neovim connector, and Java JetBrains core against a temporary headless engine
(version negotiation, capabilities, structured errors, rate limits, frame
limits, and reconnect scenarios):

```bash
node tests/ipc-smoke.mjs
node tests/cli-e2e.mjs
(cd extensions/vscode && npm run compile)
(cd extensions/jetbrains && ./gradlew :probe:installDist)
node tests/connector-conformance.mjs
```

On Windows invoke `gradlew.bat`; put Neovim on `PATH` or set `DEVELOPAA_NVIM`
to the `nvim` executable, and set `JAVA_HOME` or `DEVELOPAA_JAVA` for Java.

## 2. Run the desktop app

The desktop `dev` and `build` scripts package the VS Code connector before
starting Vite or compiling Rust. Install the extension dependencies first so
the packager can use `extensions/vscode/node_modules/typescript`; the packager
fails with a clear error if that local compiler is missing.

```sh
cd extensions/vscode
npm ci
cd ../../apps/desktop
npm ci
npm run tauri:dev
```

`npm run connector:package` compiles the extension and writes the deterministic
`developaa-vscode-<version>.vsix` plus `connector.json` descriptor to both
`extensions/vscode/` and `apps/desktop/src-tauri/connector/`. The descriptor is
mapped into the desktop bundle as the `connector` Tauri resource. If the
generated package is missing at runtime, the UI reports that honestly instead
of pointing at a nonexistent file. Run `node scripts/package-vscode-extension.mjs`
from the repository root to package manually.

The first Tauri compile downloads and builds the webview shell and can take
several minutes. When the window opens:

1. The core creates the data directory and opens Sled.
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

Open `http://localhost:1420` in a browser to inspect the UI shell. The browser
does not fabricate workspace data and reports that the desktop runtime is
required. Use Tauri for the working product; the title bar shows **Local
Engine** when the embedded core is connected.

The preview uses the same bundled UI assets as the desktop build. It does not
exercise the Rust core or the local source command.

### Type-checking and production build

```bash
npm run build
```

`npm run build` runs `connector:package`, `tsc --noEmit` for type-checking, and
then `vite build` for the production frontend. There is no separate `typecheck`
script in `package.json`.

To build the desktop executable and installer bundle:

```bash
npm run tauri:build
```

Use `npm run tauri:build -- --no-bundle` if you want just the executable, or
when installer tooling (WiX/NSIS) is not installed. The Tauri build invokes
`npm run build` through its `beforeBuildCommand`, so the same type-check runs
there too.

### Source viewer and editor notes

The read-only source viewer and diff preview read one file or collect one
per-file diff on demand through scoped desktop commands. Only paths inside a
registered project root are eligible, and sensitive/dependency/build files are
denied; diffs are bounded to 256 KiB per staged/unstaged/untracked section with
binary and truncation indicators. The viewer is not a general file browser.
Changed files default to read-only diff with a Source toggle, staged/unstaged
badges, Back/Close, and Open in editor. Open in editor and diagnostic links
validate the location inside the registered root and launch a detected
VS Code-family editor CLI with fixed arguments (`--reuse-window --goto
<path>:line:column` when a line is known, otherwise `--reuse-window <path>`),
falling back to the OS file manager and then copying the absolute location to
the clipboard if both fail. Git is inspection-only: staging, committing, branch
switching, and history changes stay in your IDE or terminal. See
[security/privacy.md](../security/privacy.md).

### Local tool notes

The environment, services, API, database, and security views require the desktop
runtime. They are not available in the browser preview.

- **Environment** runs fixed version probes, reads manifests at the project
  root, and discovers runnable tasks (package scripts with the detected npm,
  pnpm, Yarn, or Bun manager, plus Cargo, Go, Make, and Composer tasks). No
  runtime installation is performed.
- **Services** can launch only tasks from the freshly discovered project
  catalog. Package scripts run through the detected package manager and native
  Cargo, Go, Make, and validated Composer targets use fixed argument lists with
  no shell interpolation; the task id is revalidated server-side. Starting a
  task executes that project's code with your user privileges. A global
  Services view and status bar keep running/failed tasks visible across
  navigation, attributed listening ports offer Open in browser, and Stop,
  project removal, and app exit terminate managed process trees. Output stays
  in memory for the session unless opt-in local persistence is enabled.
- **Metadata Search** (formerly Cross-project Search) filters local metadata,
  diagnostics, dependencies, ports, and actions only; source files are not
  indexed and it is not full-text source search.
- **API inspector** saves workspace-scoped collections, folders, requests,
  environments, and redacted history in the local engine. Secret variables are
  stored in the operating system credential store and resolved only when you
  explicitly send a request. Import/export exchanges collection and environment
  metadata without secret values or history, and exports never overwrite
  existing files.
- **Database inspector** saves workspace-scoped PostgreSQL, MySQL, and SQLite
  connection profiles. PostgreSQL and MySQL passwords live in the operating
  system credential store; SQLite profiles are absolute local paths opened
  read-only without a password. It loads a bounded schema tree, keeps bounded
  local query history, and runs explicit read-only queries through a
  single-statement gate in a read-only transaction or read-only SQLite
  connection. The SQL text in history is local, clearable, and may contain
  literal values you typed. An explicit Cancel button while a query is running
  stops only that active query (PostgreSQL `pg_cancel_backend`, MySQL
  `KILL QUERY`, or SQLite local interrupt) and records a cancelled history entry
  without rows or error text; existing read-only limits and timeouts are
  unchanged. Result exports write CSV or versioned JSON to a new file without
  connection details or query text. Writes and migrations are not implemented.
- **Security inspection** reads bounded local files only when a scan is started:
  built-in credential/TLS rules never display matched values, and installed
  active security extensions receive only the bounded scan file list and
  bounded UTF-8 reads in an isolated scan worker. Findings are validated and
  attributed to declared rule metadata, deduplicated, and capped at 500 with
  truncation reported; the Security view/project tab and `developaa security
  scan <workspace>` share this report. Missing grants/disabled sources are
  opt-outs; failed/skipped/truncated sources are coverage gaps, not clean.

The existing VS Code connector documents are unrelated to these desktop tool
surfaces. It remains a metadata-only collector; security scanning is not exposed
through connectors or the IPC surface.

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

The desktop app packages the extension automatically during `npm run dev` and
`npm run build`. In the app, open **Extensions & Integrations** (or onboarding
step 03) to detect VS Code-family CLIs (`code`, `code-insiders`, `cursor`,
`codium`, `windsurf`, `code-oss`) and install the bundled VSIX with a fixed
argument list. The same panel shows the connected editor, extension version,
workspace, last diagnostic publication, and a **Reconnect editor** action when
coverage is stale. If no supported CLI is found, it shows the actual bundled
VSIX path and manual **Install from VSIX...** steps.

For a manual development install outside the app:

```bash
node scripts/package-vscode-extension.mjs
```

Then in VS Code run **Extensions: Install from VSIX...** and choose the
generated `extensions/vscode/developaa-vscode-<version>.vsix` (or run
`code --install-extension` with that generated path), then reload VS Code.
Replace `<version>` with the version in `extensions/vscode/package.json`. The
packager removes stale versioned VSIX files, supports `--no-compile` for tests,
and fails clearly if `extensions/vscode` was compiled without first running
`npm ci` there. JetBrains and Neovim have no in-app installer and remain
build-from-source connectors. The in-app install flow was exercised through
the real desktop UI on a fresh data directory on Windows with a real VS Code
CLI/extension; the published `v0.1.0-preview.1` installers predate bundled
connector packaging, and clean-machine verification plus a fresh preview build
are still pending.

### What should happen

The extension:

1. reads `runtime.json` from the platform default (or `developaa.runtimeFile`);
2. connects to the named pipe/socket;
3. sends `initialize` with the token;
4. registers the primary workspace folder;
5. publishes diagnostics, git status, and active-editor activity.

Until the connector publishes diagnostics, the project shows `not_collected`
coverage and no health score. While this connection stays open the workspace is
`connected`; closing the editor marks its stored diagnostics `stale` until the
connector reconnects and republishes.

The desktop title bar switches to **Local Engine** and the project appears within
a second or two. The extension sends metadata only; it does not read or transmit
source contents. The desktop's source viewer is a separate local path and does
not give the extension source access.

### JetBrains and Neovim connectors

- **JetBrains:** with JDK 21, run `./gradlew :plugin:buildPlugin` in
  `extensions/jetbrains` (`gradlew.bat` on Windows), install the ZIP from
  **Settings → Plugins → ⚙ → Install Plugin from Disk…**, then open a project.
  Check **Tools → Developaa Status**. The plugin targets IntelliJ Platform
  2024.3+ (build `243`). See
  [`extensions/jetbrains/README.md`](../../extensions/jetbrains/README.md).
- **Neovim:** add `extensions/neovim` to Neovim's `runtimepath` and call
  `require("developaa").setup()`. Run `:DevelopaaStatus` to check the
  connection. See
  [`extensions/neovim/README.md`](../../extensions/neovim/README.md).

Both connectors use the same metadata-only protocol, fixed read-only git
command, and local transport as the VS Code extension.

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

The daemon and the desktop cannot run at the same time because Sled holds an
exclusive lock on the data directory. Stop one before starting the other.

### Task-oriented CLI

`developaa-daemon` is a headless core process. `developaa` is the
task-oriented CLI; both binaries are built by
`cargo build -p developaa-daemon --locked`. Engine commands are read-only and
connect to the running desktop app or headless engine through the local runtime
handshake file:

```bash
cargo run -p developaa-daemon --bin developaa -- --help
cargo run -p developaa-daemon --bin developaa -- status
cargo run -p developaa-daemon --bin developaa -- projects --json
cargo run -p developaa-daemon --bin developaa -- dependencies demo-app --installed
cargo run -p developaa-daemon --bin developaa -- --runtime-file D:\tmp\runtime.json doctor --json
```

Available engine commands are `status`, `projects`, `project <workspace>`,
`diagnostics [workspace] [--severity]`, `dependencies <workspace> [--installed]`,
`ports`, `environment <workspace>`, `api <workspace>`, `database <workspace>`,
`services`, `open <workspace>`, and `doctor`. Workspace selectors accept an exact
workspace ID, a path, or a unique case-insensitive name. `--json` prints
machine-readable output, `--runtime-file` or `DEVELOPAA_RUNTIME_FILE` selects a
non-default handshake file, and exit codes are stable: 0 success, 1 command or
doctor failure, 2 usage or unsupported option combination, 3 workspace selector
not found or ambiguous, 4 engine unavailable or handshake failure. The CLI never
prints the runtime token, writes no engine data, and makes no network requests.
`ports` returns raw listener metadata without the desktop's managed-service
annotations. `api` and `database` report saved collections/profiles and redacted
history without secret values, passwords, or query/request execution; `services`
lists desktop-tracked managed process metadata (empty on a headless engine).
`open` resolves a registered workspace over read-only IPC and opens the
validated folder in the local OS file manager without a shell. Plugin lifecycle
commands are unchanged, stay local, and reject `--json`:

```bash
cargo run -p developaa-daemon --bin developaa -- plugin --help
```

## Data locations

| Purpose | Windows | Unix |
| --- | --- | --- |
| Data + database | `%LOCALAPPDATA%\Developaa` | `$XDG_DATA_HOME/developaa` or `~/.local/share/developaa` |
| Runtime handshake | `%LOCALAPPDATA%\Developaa\runtime.json` | `$XDG_RUNTIME_DIR/developaa/runtime.json` or the data dir |
| IPC endpoint | `\\.\pipe\developaa` | `<runtime dir>/developaa.sock` |

The current engine store is Sled. Bundled SQLite is linked only for the
read-only SQLite database driver; it is not the engine store or a migration
path.

## Troubleshooting

### Browser reports that the desktop runtime is required

That is expected in a browser. Launch the working product with
`npm run tauri:dev` instead of `npm run dev`.

### Desktop build reports TypeScript is not installed for the VS Code extension

Run `npm ci` in `extensions/vscode` before running `npm run dev`,
`npm run build`, or `npm run tauri:build` in `apps/desktop`. The desktop
packages the bundled VSIX using the extension's local TypeScript compiler and
intentionally fails instead of bundling a stale or missing package.

### TypeScript errors during the desktop build

Run `npm run build` from `apps/desktop`; it performs the `connector:package`
packaging step and the `tsc --noEmit` check before Vite builds. There is no
separate package script for type-checking.

### Missing fonts, icons, or Monaco assets

Confirm that `npm install` completed in `apps/desktop` and that the Vite build
reports no asset errors. The desktop bundles `@fontsource` fonts, `lucide-react`
icons, and Monaco with the frontend; it does not fetch them from a CDN. If a
build replaces or strips local assets, restore the local import/bundling path
rather than adding a CDN fallback.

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
- UI theme tokens and Tailwind setup: `apps/desktop/src/index.css`
- Shared UI primitives: `apps/desktop/src/components/ui`
- Tauri commands and the core bridge: `apps/desktop/src-tauri/src/lib.rs`
- New connector: implement the handshake, negotiation, capabilities, limits,
  and publish methods from
  [docs/protocol/connectors.md](../protocol/connectors.md) and
  [docs/protocol/ipc.md](../protocol/ipc.md), then validate with
  `node tests/connector-conformance.mjs` (or adapt the checks from
  `tests/connector-kit.mjs`)

When adding a view, follow the current React 19 and Tailwind v4 patterns in the
repository rather than introducing a second component or styling system.
