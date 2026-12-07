# Developaa — VS Code connector

Connects Visual Studio Code to the Developaa desktop app. Developaa is a local
developer-intelligence dashboard: this extension is the collector that feeds it
diagnostics, git state, and editor activity over an authenticated local socket.

## Requirements

- The Developaa desktop app (or headless `developaa-daemon`) must be running.
- No account, network access, or cloud service is involved.

## What it sends

- Language diagnostics across open workspace files: severity, message, rule
  code, source, file path, line, and column.
- Git metadata: branch, upstream, ahead/behind counts, staged/modified/
  untracked/deleted/renamed counts, and changed file paths.
- Workspace metadata: root path, detected language/framework, IDE version.
- Active file path and language identifier.

## What it never sends

Source file contents, diffs, terminal history or output, `.env` files, secrets,
or credentials. The extension does not crawl the source tree; it listens to
VS Code diagnostic events and runs `git status`.

## Settings

| Setting | Default | Purpose |
| --- | --- | --- |
| `developaa.enabled` | `true` | Master switch |
| `developaa.autoConnect` | `true` | Reconnect when the desktop starts |
| `developaa.runtimeFile` | platform default | Custom `runtime.json` path |
| `developaa.captureDiagnostics` | `true` | Publish diagnostics |
| `developaa.captureGit` | `true` | Publish git state |
| `developaa.captureActivity` | `true` | Publish active file/language |
| `developaa.maxDiagnostics` | `2000` | Cap per update (100–5000) |

## Commands

- **Developaa: Reconnect to Desktop**
- **Developaa: Show Connection Status**
- **Developaa: Open Runtime Folder**

The status bar item shows the current state: connected, connecting, waiting,
disabled, or error.

## Troubleshooting

1. Start the desktop app.
2. Run **Developaa: Show Connection Status** and check the runtime file path.
3. Ensure the desktop wrote `runtime.json`:
   - Windows: `%LOCALAPPDATA%\Developaa\runtime.json`
   - Unix: `$XDG_RUNTIME_DIR/developaa/runtime.json`
4. Run **Developaa: Reconnect to Desktop**.
5. Open the **Developaa** output channel for logs.

## Privacy

All data stays on this machine. The core is bound to a named pipe or Unix
domain socket, authenticated with a per-run token. See the repository's
`docs/security/privacy.md` for the full policy.
