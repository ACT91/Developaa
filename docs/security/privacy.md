# Security and privacy

Developaa is a local-only tool. There is no account, no telemetry endpoint, and
no code path that uploads workspace data.

## What is collected

The VS Code connector and the core exchange metadata only:

| Category | Fields |
| --- | --- |
| Diagnostics | file path, severity, message, rule code, source, line, column |
| Git | repository flag, branch, upstream, ahead/behind, staged/modified/untracked/deleted/renamed counts, changed file paths |
| Workspace | root path, project name, detected language and framework, package manager, IDE name/version, timestamps |
| Activity | active file path, language identifier, timestamp |

Diagnostic messages can contain fragments of code chosen by the compiler or
linter, but the connector never sends file contents or full source buffers.

## What is never collected

- Source file contents or diffs
- Terminal history, commands, or output
- `.env` files, secrets, tokens, certificates, or credentials
- Clipboard, browser history, or screen contents
- Keystrokes or telemetry

The connector does not walk the source tree. It listens to VS Code diagnostic
events and shells out to `git status`.

## Transport security

- Windows named pipe `\\.\pipe\developaa`; Unix domain socket with `0600`
  permissions in the runtime directory.
- No TCP port is opened.
- A random 256-bit-equivalent token is written to `runtime.json` for the current
  user and required during the `initialize` handshake.
- On Unix, `runtime.json` is written with mode `0600`.
- Frames are capped at 8 MiB; connections are capped at 32; handshakes time out
  after 15 seconds.

### Threat model and limits

The token protects against accidental cross-user or casual local access. It is
**not** a sandbox: any process running as the same user can read
`runtime.json` and connect, just as it can read the sled database. Developaa is
not designed to defend a machine against a compromised local account.

The IPC server does not expose file reads, command execution, or arbitrary
methods. Its entire surface is the method table in
[docs/protocol/ipc.md](../protocol/ipc.md).

## Data at rest

- Location: `%LOCALAPPDATA%\Developaa` (Windows) or
  `$XDG_DATA_HOME/developaa` / `~/.local/share/developaa` (Unix).
- Store: sled, keyed by workspace ID and record kind.
- Contents: project metadata, normalized diagnostics, last git status, last
  activity, and the runtime handshake while the core is running.
- Workspace removal deletes all records for that workspace. Uninstalling the
  app does not automatically delete the data directory; remove it manually to
  erase history.
- No encryption at rest. Rely on OS full-disk encryption for physical threat
  models.

## IDE trust

The VS Code extension declares limited support for untrusted workspaces and
only activates where workspace trust is granted, because it reads project
metadata and git state.

## Configuration controls

Each signal can be disabled independently:

- `developaa.enabled`
- `developaa.captureDiagnostics`
- `developaa.captureGit`
- `developaa.captureActivity`
- `developaa.maxDiagnostics`
- `developaa.runtimeFile` for non-standard installations

## Desktop security

The Tauri webview is served from bundled assets with a restrictive CSP. The
React app does not load remote scripts or frames. Tauri commands are limited to
read-only dashboard/project/runtime queries.

## Reporting

If you find a security issue, avoid opening a public issue with exploit
details. Contact the maintainers privately and include reproduction steps and
affected versions.
