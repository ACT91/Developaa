# Developaa — JetBrains connector

Connects IntelliJ Platform IDEs (IntelliJ IDEA Community/Ultimate and other
2024.3+ IDEs built on the same platform) to the Developaa desktop app or
headless `developaa-daemon`. The connector is a metadata-only local IPC client:
it registers the project and publishes normalized diagnostics, read-only git
status, and active-file identity over the authenticated named pipe or Unix
domain socket. It never sends source file contents, diffs, terminal output,
`.env` files, clipboard data, or credentials.

Requires JDK 21 for builds, and an IDE with build `243` (2024.3) or newer. The
connector core has no third-party dependencies; the plugin uses only the
IntelliJ Platform API. No network access, account, or external plug-in is
required.

## Build

```sh
cd extensions/jetbrains
./gradlew :probe:installDist          # builds the core + conformance probe
./gradlew :plugin:buildPlugin         # builds build/distributions/*.zip
```

On Windows use `gradlew.bat`. The plugin module downloads IntelliJ IDEA
Community 2024.3.1 through the IntelliJ Platform Gradle Plugin (2.1.0). The
`core` and `probe` modules build without the IDE SDK.

Install the built ZIP from **Settings → Plugins → ⚙ → Install Plugin from
Disk…**, or run `./gradlew :plugin:runIde` for a sandbox IDE.

## Settings

**Settings → Tools → Developaa**:

| Setting | Default | Meaning |
| --- | --- | --- |
| Enable Developaa connector | on | Master switch per IDE instance |
| Connect automatically | on | Connect when a project opens |
| Runtime handshake file | platform default | Optional custom `runtime.json` path |
| Publish diagnostics metadata | on | Normalized diagnostics from open editors |
| Publish read-only git status | on | Fixed read-only `git status` metadata |
| Publish active file path and language | on | Workspace-relative active file and language |
| Maximum diagnostics | 2000 | Clamped to 100–5000 |

The runtime file defaults to:

- Windows: `%LOCALAPPDATA%\Developaa\runtime.json`
- Unix: `$XDG_RUNTIME_DIR/developaa/runtime.json` (documented fallbacks apply)

Settings are stored in `developaa.xml` in the IDE configuration directory.
No runtime token or workspace data is persisted.

## Actions

Available under **Tools**:

- **Developaa Status** — connection state, endpoint, negotiated protocol and
  capabilities, workspace, and privacy summary.
- **Developaa Log** — recent local connector log lines (bounded in memory, last
  100 shown).
- **Reconnect Developaa** — reconnect to the desktop app.

## What is sent

- Workspace metadata: normalized project root path, project name, detected
  language/framework, and IDE build version.
- Diagnostics for open editors inside the project root: relative file path,
  severity (`error`, `warning`, `information`, `hint`), message, line, column,
  optional inspection tool ID, and source `jetbrains`.
- Git metadata: repository flag, branch, upstream, ahead/behind counts,
  staged/modified/untracked/deleted/renamed counts, and up to 200 changed paths.
- Active editor metadata: workspace-relative file path, language/file type, and
  timestamp.

## What is never sent

Source file contents, full document text, diffs, terminal output, `.env` files,
clipboard contents, secrets, or credentials. The connector does not crawl the
source tree; it only inspects project manifest metadata, open-editor diagnostic
highlights, and the active file path. The runtime token is read from
`runtime.json` and used only for the `initialize` handshake; it is never logged,
printed, or persisted by the connector.

Git state is collected with one fixed, read-only command
(`git --no-optional-locks -C <root> status --porcelain=v2 --branch
--untracked-files=normal`) without a shell, with a timeout and bounded output.
The connector does not run arbitrary processes, stage or commit, or modify
project files; `--no-optional-locks` prevents optional index locks. If git is
unavailable or the folder is not a repository, a non-repository status is
published instead.

## Module layout

- `core/` — platform-independent client (`LocalTransport`, `DevelopaaClient`,
  `ConnectorService`, `WorkspaceContext`, `GitCollector`, `Json`, and metadata
  models). It implements the full protocol, lifecycle, rate-limit, and frame
  behavior with no IntelliJ dependency.
- `probe/` — standalone CLI (`ConformanceProbe`) used by the repository
  conformance suite to exercise collectors, engine protocol, service
  publication, and fault scenarios.
- `plugin/` — IntelliJ Platform glue: project service, diagnostics/activity
  providers, settings, actions, startup, and project-close shutdown.

## Protocol behavior

- Local named pipe / Unix domain socket only; newline-delimited JSON-RPC 2.0.
  Unix uses Java 21 `SocketChannel` with `UnixDomainSocketAddress`; Windows
  uses an `AsynchronousFileChannel` over the named pipe so reads and writes do
  not serialize behind one another.
- `initialize` first, with `protocolVersion` `"1.0"` and
  `supportedProtocolVersions`, an 8-second handshake deadline, and validation of
  capabilities (`diagnostics`, `git`, `activity`, required methods).
- Checks advertised `supportedMethods` before requests or notifications.
- Preserves structured errors (`code`, `kind`, `retryable`, `retryAfterMs`,
  `supportedVersions`) and reports version mismatches with an actionable message.
- Retries `rate_limited` requests at most twice using clamped `retryAfterMs`
  (10 ms–5 s) and logs each retry.
- Bounds outgoing frames and queued bytes at 8 MiB, rejects inbound frames over
  8 MiB, and reconnects with exponential backoff after handshake, heartbeat, or
  socket failures. After reconnecting it re-registers and republishes
  diagnostics, git state, and activity.
- Sends a `ping` heartbeat every 30 seconds with a 5-second timeout.
- Closing a project disconnects and releases timers, sockets, and listeners.

## Conformance

From the repository root, with JDK 21 on `PATH` or `JAVA_HOME`/`DEVELOPAA_JAVA`
set and the probe built (`:probe:installDist`):

```sh
node tests/connector-conformance.mjs
```

The suite runs the Neovim and JetBrains connector checks after the existing
VS Code and protocol checks. To run only the connector suite pieces, see
`tests/jetbrains-conformance.mjs`; it exercises the real Java core through the
probe against the temporary headless engine and local fault-injection servers.

## Troubleshooting

1. Start the Developaa desktop app or headless daemon.
2. Open **Tools → Developaa Status** and check the runtime file path and state.
3. Make sure the desktop wrote `runtime.json` in the platform location above.
4. Use **Tools → Reconnect Developaa** and inspect **Tools → Developaa Log**.
5. For a custom runtime file, set it in **Settings → Tools → Developaa**.

## Privacy

All data stays on this machine. The engine endpoint is a local named pipe or
Unix domain socket authenticated with a per-run token. The connector sends
metadata only and never sends source contents. See the repository's
`docs/security/privacy.md` and `docs/protocol/connectors.md`.
