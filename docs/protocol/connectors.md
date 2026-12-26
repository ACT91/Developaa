# Connector development guide

IDE connectors are thin, metadata-only local IPC clients. This guide is for a
connector author implementing the Developaa protocol without reading core
internals. The protocol is documented in [ipc.md](ipc.md).

Current connectors: VS Code (`extensions/vscode`), JetBrains
(`extensions/jetbrains`), and Neovim (`extensions/neovim`) are implemented and
pass the connector conformance suite.

## Contract

- **Metadata only.** Send workspace/project metadata, normalized diagnostics,
  Git status, and active-file identity. Never send source contents, diffs,
  terminal output, `.env` files, credentials, or clipboard data.
- **Local only.** Connect to the endpoint in the runtime handshake file. There
  is no TCP or network transport for connectors.
- **Explicit and bounded.** Publish on editor events with debouncing and keep
  diagnostics and changed-file lists within the documented caps. Do not launch
  shells, editors, build tools, or arbitrary processes, and never modify project
  files. Git metadata may be collected with one fixed, read-only
  `git --no-optional-locks -C <root> status --porcelain=v2 --branch
  --untracked-files=normal` invocation without a shell, with a timeout and
  bounded output; no other process execution is permitted. If git is
  unavailable or the folder is not a repository, publish a non-repository
  status instead.

## 1. Discovery and authentication

Read the per-user runtime handshake file written by the desktop app or headless
engine:

- Windows: `%LOCALAPPDATA%\Developaa\runtime.json`
- Unix: `$XDG_RUNTIME_DIR/developaa/runtime.json` (or the documented fallback)

The file contains `endpoint`, a random per-run `token`, versions, and process
metadata. Treat the token as a secret: never print, log, or persist it. Redact
it from any error output.

Connect to `endpoint` with the platform local socket API (named pipe on Windows,
Unix domain socket elsewhere) and speak newline-delimited JSON-RPC 2.0. Each
frame is one JSON object followed by `\n`, UTF-8, with an 8 MiB limit in both
directions.

## 2. Handshake and negotiation

The first frame must be `initialize` with the runtime token, preferred
`protocolVersion` (`"1.0"`), and an ordered `supportedProtocolVersions` list:

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "initialize",
  "params": {
    "token": "<runtime token>",
    "protocolVersion": "1.0",
    "supportedProtocolVersions": ["1.0"],
    "client": { "name": "My Editor", "version": "0.1.0", "kind": "ide" }
  }
}
```

The engine echoes the selected `protocolVersion` in
`InitializeResult`. If negotiation fails it returns `-32002` with
`data.kind: "unsupported_version"`, `data.supportedVersions`, and
`data.requestedVersion`, then closes the connection. Show an actionable message
that names the engine's supported versions and the connector's supported
versions; do not loop tightly on a mismatch.

Validate the handshake result before using the connection:

- `protocolVersion` is one of the versions the connector supports;
- `serverVersion` and `connectionId` are non-empty strings;
- `capabilities` advertises the flags and methods the connector requires
  (`diagnostics`, `git`, `activity`, and the publication/registration methods);
- store `capabilities.supportedMethods` and `capabilities.rateLimit` for
  capability routing and rate-limit handling. An empty or omitted
  `supportedMethods` means the engine did not advertise a method list; treat
  documented protocol 1.0 methods as allowed. A non-empty list is authoritative.

The engine handshake deadline is 15 s. Bound the client-side exchange and close
the socket on timeout; the reference connectors use an 8 s client-side
handshake deadline, within the engine's 15 s window.

## 3. Registration and publication

Register the primary workspace folder with `workspace/register`, send metadata
only, and use the returned `id` for every later call. The path, not the supplied
`workspaceId`, is the project identity; re-registering the same normalized path
returns the same project ID.

```json
{
  "jsonrpc": "2.0",
  "id": 2,
  "method": "workspace/register",
  "params": {
    "workspaceId": "local-note",
    "path": "/path/to/project",
    "ide": { "name": "My Editor", "version": "0.1.0" },
    "language": "TypeScript",
    "framework": "React"
  }
}
```

Publish with the documented methods:

- `diagnostics/publish` — normalized diagnostics (file path relative to root
  when possible, severity `error`/`warning`/`information`/`hint`, message, line,
  column, optional code/source). Respect the 2,000 default and 5,000 cap.
  Publishing over an IPC connection marks the workspace `connected` for that
  connection; closing the connection marks its workspaces `stale` until the
  connector reconnects and republishes. Reconnect and republish so coverage
  becomes current again.
- `git/publish` — repository flag, branch/upstream, ahead/behind counts,
  changed-file counts and paths (200-file cap), optional file details and
  recent-commit sample, and `collectedAt`. Do not send diffs or file contents.
- `activity/publish` — active file path, language identifier, timestamp.

`diagnostics/publish`, `git/publish`, and `activity/publish` may be requests or
notifications. `workspace/register` must be a request because the connector
needs the returned project ID. `workspace/unregister` removes a project's
engine record (not the files on disk); call it when replacing the registered
workspace.

## 4. Notifications and capability checks

After initialization the engine pushes `project/updated` (`{ snapshot }`) and
`projects/changed` (`{ projects }`) notifications. Ignore unknown notification
methods. Check `supportedMethods` before invoking optional methods and degrade
with a clear log message instead of failing silently.

## 5. Structured errors

Every engine error has `code`, `message`, and a `data` object with `kind` and
`retryable` (plus error-specific fields such as `retryAfterMs`,
`supportedVersions`, or `details`). Preserve these fields in connector error
types instead of reducing errors to a string. Version mismatches and
unsupported methods should produce actionable messages; never include the
runtime token in errors.

## 6. Rate limits, backpressure, and reconnect

- The engine advertises `rateLimit` (`burst`, `requestsPerSecond`). A request
  over budget returns `-32006` with `kind: "rate_limited"`, `retryable: true`,
  `retryAfterMs`, `burst`, and `requestsPerSecond`. The connection remains open.
  Back off using `retryAfterMs` (clamp to a sane bound) and retry only bounded
  retryable operations, logging each retry. Notifications over budget are
  dropped; sustained over-budget traffic (20 consecutive frames) closes the
  connection.
- Bound outgoing buffers and frame sizes. The reference connector closes the
  connection and reconnects rather than queueing outgoing data beyond the 8 MiB
  frame/buffer limit. It also rejects inbound frames over 8 MiB.
- Reconnect with bounded exponential backoff (2 s to 10 s in the reference
  client). On disconnect reject pending requests, clear handshake state, and
  schedule one reconnect timer; avoid overlapping sockets and duplicate timers.
- Send a periodic heartbeat (`ping`). If a heartbeat times out or the socket
  closes, tear down the socket and reconnect. After reconnecting, re-register
  the workspace and republish diagnostics, Git state, and activity.
- `stop()`/deactivation must clear timers, destroy the socket, and reject pending
  work so the connector does not leak connections.

## 7. Conformance checklist

Use this checklist when adding an editor connector:

- [ ] Reads the runtime handshake file and never logs or persists the token.
- [ ] Connects over the local named pipe / Unix socket only.
- [ ] Sends `initialize` first with `protocolVersion` and
      `supportedProtocolVersions` within the bounded handshake deadline (10 s or
      less in the client; engine deadline 15 s).
- [ ] Validates the negotiated `protocolVersion`, `serverVersion`,
      `connectionId`, and required capabilities.
- [ ] Checks `supportedMethods` before sending a method.
- [ ] Registers with `workspace/register` and uses the returned project `id`.
- [ ] Publishes only metadata, diagnostics, Git state, and activity within the
      documented caps; never source contents, diffs, terminal output, or
      secrets.
- [ ] Preserves structured error fields (`code`, `kind`, `retryable`,
      `retryAfterMs`, `supportedVersions`) and reports version mismatches with
      an actionable message.
- [ ] Handles `rate_limited` with bounded `retryAfterMs` backoff and logs
      retries.
- [ ] Bounds outgoing data and handles the 8 MiB frame limit in both directions.
- [ ] Closes and reconnects on protocol, heartbeat, or socket failure with
      bounded backoff, no duplicate timers, and re-registers/republishes after
      reconnect.
- [ ] Supports deactivation without leaking timers, sockets, or pending
      requests.
- [ ] Passes `node tests/connector-conformance.mjs` (after
      `npm run compile` in `extensions/vscode`, and with the JetBrains probe
      built via `:probe:installDist` and `DEVELOPAA_NVIM` set for the Neovim
      checks), or passes the reusable wire-level checks in
      `tests/connector-kit.mjs` against the connector.

## 8. Conformance kit

`tests/connector-kit.mjs` is a local, offline Node test kit:

- `startHeadlessEngine({ repoRoot, build })` builds and starts a temporary
  headless engine with a private endpoint and temporary data directory.
- `createRawClient(socket)` is a newline JSON-RPC client that preserves
  structured error `data` and supports notifications and close detection.
- `runConnectorProtocolChecks(engine)` verifies protocol 1.0 negotiation
  (including fallback), capability discovery, unsupported-version and
  unauthorized errors, initialize ordering, structured method/params/not-found
  errors, metadata registration/publication/read/removal, per-connection rate
  limits with recovery, and the 8 MiB frame limit.
- `runVscodeConnectorChecks(engine)` exercises the compiled VS Code connector
  client against the engine and local fault-injection servers for actionable
  version errors, capability validation, rate-limit retry and retry cap,
  handshake timeout reconnect, and heartbeat-failure reconnect.
- `runNeovimConnectorChecks(engine)` (`tests/neovim-conformance.mjs`) drives the
  real Neovim connector headlessly through the same engine and fault scenarios,
  including collector parity, service publication, frame limits, and clean
  deactivation.
- `runJetbrainsConnectorChecks(engine)` (`tests/jetbrains-conformance.mjs`) runs
  the Java connector core through the standalone conformance probe against the
  same engine and fault scenarios, including collector parity, service
  publication, frame limits, and clean deactivation.

The runner `tests/connector-conformance.mjs` starts the temporary engine, runs
the protocol, VS Code, Neovim, and JetBrains suites, and cleans up. It makes no
network requests and leaves no persistent data. `tests/connector-kit.mjs` is
also the model for a connector author's own harness: implement the same
exchange over the connector's client and assert the same fields and behavior.
