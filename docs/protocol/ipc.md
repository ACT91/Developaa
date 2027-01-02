# Local IPC protocol

Developaa connectors and the read-only task-oriented CLI talk to the core over
a private local endpoint using newline-delimited JSON-RPC 2.0. There is no TCP
listener and no network transport.

- **Windows:** named pipe `\\.\pipe\developaa`
- **Unix:** `$XDG_RUNTIME_DIR/developaa/developaa.sock` (or
  `~/.local/share/developaa/developaa.sock` when `XDG_RUNTIME_DIR` is unset)

## Discovery

The core writes a runtime handshake file at:

- Windows: `%LOCALAPPDATA%\Developaa\runtime.json`
- Unix: `<runtime dir>/runtime.json`

```json
{
  "endpoint": "\\\\.\\pipe\\developaa",
  "token": "7b0c…",
  "pid": 23144,
  "protocolVersion": "1.0",
  "serverVersion": "0.1.0",
  "startedAt": "2026-12-07T18:22:11.482Z"
}
```

The token is random per run. On Unix the file is written with mode `0600`. The
file is removed on a clean shutdown if it still belongs to the exiting process.

## Framing

Each message is a single JSON object followed by `\n`. UTF-8. A frame may not
exceed **8 MiB**. Implementations should use a buffered reader and accumulate
until a newline, then parse.

## Handshake

The first frame on every connection **must** be a request with
`id` and method `initialize`. The server closes the connection if no valid
handshake arrives within **15 seconds**.

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "initialize",
  "params": {
    "token": "7b0c…",
    "protocolVersion": "1.0",
    "supportedProtocolVersions": ["1.0"],
    "client": { "name": "developaa-vscode", "version": "0.1.0", "kind": "ide" }
  }
}
```

`protocolVersion` is the client's preferred version. `supportedProtocolVersions`
is an optional ordered list of protocol versions the client can also speak; it
is additive within protocol 1.0. The server picks `protocolVersion` when it
supports it, otherwise the first version in `supportedProtocolVersions` that it
supports. The client must reject a selected version it does not support.

`client.name` identifies the editor client (for example `Visual Studio Code`
or `developaa-vscode`). `client.version` is the connector extension version the
editor is actually running. The core retains both for the lifetime of the
initialized connection and reports them on `diagnosticCoverage` and through the
desktop connector status; connection ids and tokens are never exposed.

Success:

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "result": {
    "protocolVersion": "1.0",
    "serverVersion": "0.1.0",
    "capabilities": {
      "diagnostics": true,
      "git": true,
      "activity": true,
      "analysis": true,
      "liveUpdates": true,
      "supportedMethods": [
        "ping",
        "workspace/register",
        "workspace/unregister",
        "diagnostics/publish",
        "git/publish",
        "activity/publish",
        "project/get",
        "project/list",
        "dashboard/get",
        "dependencies/get",
        "dependencies/installed",
        "ports/list",
        "environment/inspect",
        "environment/tools",
        "api/get",
        "database/get",
        "services/list"
      ],
      "rateLimit": { "burst": 80, "requestsPerSecond": 40 }
    },
    "connectionId": "…"
  }
}
```

`capabilities` is the discovery surface for connectors. The five feature flags
advertise diagnostics, Git, activity, analysis, and live-update notifications.
`supportedMethods` lists the request and notification methods dispatchable
after `initialize`. An empty or omitted `supportedMethods` (an older engine that
omits this additive field) means "not advertised" and clients treat it as
allowing documented protocol 1.0 methods; a non-empty list must include every
method the client calls. `rateLimit` advertises the connection's token-bucket
budget when present.

Failures use structured JSON-RPC errors (see
[Errors](#errors)) and the connection is closed. This includes `-32001`
(unauthorized), `-32002` (unsupported protocol version, with
`supportedVersions` and `requestedVersion`), `-32005` (initialize was not the
first request), and `-32602` (invalid initialize parameters).

## Methods

Parameters and results use camelCase JSON except where noted; `ping` returns
`uptime_seconds` in snake_case (matching its serialized result struct).

| Method | Params | Result |
| --- | --- | --- |
| `initialize` | `token`, `protocolVersion`, optional `supportedProtocolVersions`, `client` | `InitializeResult` |
| `ping` | `{}` | `{ version, uptime_seconds }` |
| `workspace/register` | `workspaceId`, `path`, optional `ide`, `language`, `framework` | `ProjectInfo` |
| `workspace/unregister` | `workspaceId` | `null` |
| `diagnostics/publish` | `workspaceId`, `diagnostics[]` | `ProjectSnapshot` |
| `git/publish` | `workspaceId`, `status` | `ProjectSnapshot` |
| `activity/publish` | `workspaceId`, `activity` | `ProjectSnapshot` |
| `project/get` | `workspaceId` | `ProjectSnapshot` |
| `project/list` | `{}` | `ProjectSummary[]` |
| `dashboard/get` | `{}` | `DashboardSnapshot` |
| `dependencies/get` | `workspaceId` | `DependencyInventory` |
| `dependencies/installed` | `workspaceId` | `InstalledReport` |
| `ports/list` | `{}` | `ListeningPort[]` |
| `environment/inspect` | `workspaceId` | `EnvironmentSnapshot` |
| `environment/tools` | `{}` | `EnvironmentTool[]` |
| `api/get` | `workspaceId` | `ApiWorkspaceState` |
| `database/get` | `workspaceId` | `DatabaseWorkspaceState` |
| `services/list` | `{}` | `ManagedServiceInfo[]` |

`diagnostics/publish`, `git/publish`, and `activity/publish` may also be sent as
notifications (no `id`, no response). `workspace/register` must be a request
because the connector needs the assigned project info.

The last eight methods are the read-only local IPC surface used by the
task-oriented CLI and are also available to other authenticated local clients.
`dependencies/get` reads supported root manifests and root-level lockfiles for a
registered workspace and does not read installed packages or contact registries.
Its `coverage` object reports root-only collection, checked ecosystems, skipped
root ecosystems (Maven, Gradle, Bundler), and skipped scopes (nested manifests,
npm/yarn and pnpm workspaces, Cargo and Go workspaces); install and upgrade
actions are not supported.
`dependencies/installed` additionally runs the local npm-only installed-state
metadata check under the canonical registered root: bounded
`node_modules/<package>/package.json` reads, symlink/reparse-point rejection, no
network, and no writes. `environment/inspect` reads root-level manifests,
discovers runnable project tasks (package scripts with the package manager
detected from `packageManager`/lockfiles, Cargo, Go, Make, and Composer
metadata without executing them), and runs fixed version probes against the
engine host's ambient `PATH`; `environment/tools` runs only the default fixed
version probes. Each requirement evaluation includes a version-manager label,
copyable install/switch hint, and explanatory guidance (empty when satisfied);
the probe checks executables on PATH only and does not activate shell or
version-manager overrides. Neither installs, switches, or launches tools. `ports/list` collects local TCP listeners with
`netstat`/`tasklist` or `lsof`/`ss` and returns them sorted by port, address, and
PID. The raw IPC result contains no desktop managed-service annotations
(`workspaceId` and `script`); those are added only inside the desktop host.
`api/get` returns the registered workspace's saved API collections, environment
metadata, and bounded redacted request history; secret variables keep only their
name and `secret: true` flag with no value, and the result never includes
credential-store values. `database/get` returns the workspace's saved
connection profiles (without passwords) and bounded query history, including
the stored SQL text; errors are redacted, and no result rows or resolved
connection URLs are returned. `services/list` returns the set of desktop-managed
project task processes currently tracked by the engine host as sorted
`ManagedServiceInfo` entries (`pid`, `workspaceId`, `script`, `startedAt`,
`state`), where `script` carries the validated task id (for example a package
script name or a `cargo:run`/`go:test`-style native task id). The desktop
provides this in-memory session snapshot; a headless
`developaa-daemon` has no service map and returns an empty list. It does not
reap processes, refresh service state, capture output, or emit service events.
All eight methods are read-only and make no network requests; none can mutate
API or database state, start or stop services, or expose secret values.
Environment, port, API, and database read models are shared between the desktop
and IPC where applicable.

`api/get` and `database/get` return `NOT_FOUND` for an unknown workspace, like
`project/get`. `services/list` takes no workspace and reports process state
recorded by the desktop host until existing service operations refresh it.

`workspace/register` treats the project path as the identity. The core normalizes
the path, derives a stable `ws-` identifier, and reuses an existing record when
the same folder is already registered. The `workspaceId` supplied in the request
is not authoritative; connectors must use the `id` returned in `ProjectInfo` for
all later publishes and unregisters.

`ProjectInfo.available` and `ProjectSummary.available` report whether the
registered root directory exists and is reachable when the response is
generated. An unavailable project keeps its stored metadata and diagnostics but
cannot be refreshed or inspected until the folder is restored.

### Diagnostic coverage and health

`ProjectSummary` and `ProjectSnapshot` include a `diagnosticCoverage` object:

```json
{
  "state": "connected",
  "lastPublishedAt": "2026-12-07T18:24:02.000Z",
  "source": "developaa-vscode",
  "extensionVersion": "0.1.0"
}
```

`lastPublishedAt`, `source`, and `extensionVersion` are omitted when unknown.
`source` is the client name sent in `initialize`; `extensionVersion` is the
client `version` reported in `initialize` (the connector extension version).
Connection identity is runtime-only and never persisted. `state` is one of:

- `not_collected`: no diagnostics have been published for the workspace yet.
- `connected`: `diagnostics/publish` was received over an active initialized
  IPC connection. The state remains `connected` until that connection closes or
  publishes again. When the connection closes, workspaces whose latest
  diagnostics came from it become `stale`, and the core emits
  `project/updated` and `projects/changed`.
- `collected`: diagnostics were published through the connectionless core path
  (an embedded caller rather than IPC) within the last 15 minutes. Older
  publications become `stale`.
- `stale`: stored diagnostics exist, but the publishing connector disconnected,
  the 15-minute connectionless freshness window elapsed, the engine restarted
  (connector-sourced records are not restored as current), or legacy stored
  diagnostics have no coverage metadata.

`analysis.healthScore` is present only when `diagnosticCoverage.state` is
`connected` or `collected`. A current empty diagnostics list legitimately
produces `healthScore: 100`; `not_collected` and `stale` omit the field.
`DashboardSnapshot.averageHealth` averages only workspaces with a health score
and is omitted when none do; `diagnosticsCoveredProjects` counts the workspaces
included in that average. `totalErrors` and `totalWarnings` still sum stored
diagnostics, so clients must present them together with coverage state rather
than treating zero stored issues as a completed clean scan.

### Diagnostic shape

```json
{
  "file": "src/app/page.tsx",
  "severity": "error",
  "code": "TS2322",
  "source": "typescript",
  "message": "Type 'string' is not assignable to type 'number'.",
  "line": 84,
  "column": 7
}
```

`file` should be relative to the workspace root when possible; the core also
normalizes absolute paths that fall inside the project root. Severity is one of
`error`, `warning`, `information`, `hint`.

### Git shape

```json
{
  "isRepository": true,
  "branch": "feature/billing",
  "upstream": "origin/feature/billing",
  "ahead": 3,
  "behind": 1,
  "staged": 2,
  "modified": 5,
  "untracked": 2,
  "deleted": 0,
  "renamed": 1,
  "changedFiles": ["src/app/page.tsx"],
  "changedFileDetails": [
    {
      "path": "src/app/page.tsx",
      "indexStatus": "M",
      "worktreeStatus": ".",
      "untracked": false,
      "conflicted": false
    }
  ],
  "recentCommits": [
    {
      "hash": "9e01e936be3e6ed9115b6a259265bc2378a1e823",
      "shortHash": "9e01e93",
      "author": "Stanley Gersom",
      "authoredAt": "2026-12-15T09:50:35+02:00",
      "summary": "Merge pull request #13"
    }
  ],
  "collectedAt": "2026-12-07T18:24:02.000Z"
}
```

Values come from `git status --porcelain=v2 --branch` and a bounded `git log`
sample. The engine is read-only: it never stages, commits, checks out branches,
or rewrites history. Connectors must not send file contents or diffs, and may
publish counts without the file detail or commit sample; the engine keeps its
last read-only sample in that case.

## Notifications from the core

After initialization, the core pushes JSON-RPC notifications. There is no
subscription call; every authenticated connection receives core events.

| Method | Params |
| --- | --- |
| `project/updated` | `{ snapshot: ProjectSnapshot }` |
| `projects/changed` | `{ projects: ProjectSummary[] }` |

`projects/changed` is also used when a project is removed. The desktop does not
use this socket; it subscribes directly to the in-process `CoreEvent` stream.
Both carry the same information.

## Task-oriented CLI client

The `developaa` binary's engine commands connect to the running desktop or
headless engine using the runtime handshake file (the platform default,
`--runtime-file`, or `DEVELOPAA_RUNTIME_FILE`). They send `initialize` with
`kind: "cli"` and the runtime token, then call only the read-only methods listed
above: `ping`, `project/list`, `project/get`, `dashboard/get`,
`dependencies/get`, `dependencies/installed`, `ports/list`,
`environment/inspect`, `environment/tools`, `api/get`, `database/get`, and
`services/list`. `api` and `database` resolve a workspace selector read-only
before calling `api/get` or `database/get`; they defensively clear any API
secret variable values and re-redact API history URLs/errors and database
history errors before rendering. `services` calls `services/list` and reports
an empty list when connected to the headless daemon. `open <workspace>` is not
an IPC action: it resolves the workspace read-only over IPC and then launches
the local OS file manager for the validated registered folder without a shell;
it exits with code 3 for a missing workspace and code 1 when the folder is
unavailable or the file manager cannot be launched.

The reusable `developaa-ipc` client sends `supportedProtocolVersions`, validates
the negotiated version, skips live-update notifications while waiting for the
response with the matching request ID, applies a 15-second handshake timeout and
a 30-second request timeout, and never logs or prints the runtime token. Its
errors retain RPC error `data` (`kind`, `retryable`, `retryAfterMs`). The CLI
bounds connect plus handshake at 25 seconds; an unsupported-version response is
reported with the engine's advertised `supportedVersions`. Engine commands are
read-only: they do not write engine data, contact the network, expose
latest-release/advisory checks, invoke service lifecycle actions, mutate API or
database state, trigger requests or queries, or read source files over IPC.
Local `plugin` lifecycle subcommands stay local to the plugin store and reject
`--json`. Local `security scan <workspace>` supports text and `--json` output:
it resolves the workspace through the read-only IPC surface when an engine is
reachable and otherwise falls back to opening local Core storage; the bounded
source scan itself is local, not an IPC method, and does not expose source
contents to remote or connector clients.

## Connector behavior

A conforming connector performs the version and capability negotiation above,
uses the `id` returned by `workspace/register`, and keeps every call within the
documented metadata surface. The reference connectors — VS Code
(`extensions/vscode/src/client.ts`), Neovim (`extensions/neovim/lua/developaa`),
and JetBrains (`extensions/jetbrains/core`) — share this behavior:

- sends `supportedProtocolVersions`, validates the negotiated version, and
  rejects a result that lacks `diagnostics`, `git`, `activity`, or a required
  advertised method with an actionable message;
- checks `supportedMethods` before sending a request or notification and
  surfaces JSON-RPC errors with their structured `code`, `kind`, `retryable`,
  and `retryAfterMs` fields;
- retries a `rate_limited` request at most twice, after waiting the advertised
  `retryAfterMs` clamped to 10 ms–5 s, and logs each retry; other errors are
  returned to the caller;
- bounds outgoing buffered data and frame size at the 8 MiB protocol limit,
  closes the connection instead of buffering without bound, and reconnects with
  exponential backoff from 2 s to 10 s;
- pings every 30 seconds with a 5 s timeout and reconnects if a heartbeat fails
  or the connection drops, then re-registers the workspace and republishes
  state after the next successful handshake;
- treats inbound server frames above 8 MiB as a protocol violation and
  reconnects.

A version mismatch must produce an actionable error naming the engine's
supported versions and the connector's supported versions. See the
[connector guide](connectors.md) for the implementation checklist and the
conformance kit.

## Errors

Every server error carries a `data` object with at least stable machine-readable
`kind` and boolean `retryable` fields. Additional fields are error-specific.

```json
{
  "code": -32006,
  "message": "rate limit exceeded; retry in 25 ms",
  "data": {
    "kind": "rate_limited",
    "retryable": true,
    "retryAfterMs": 25,
    "burst": 80,
    "requestsPerSecond": 40
  }
}
```

| Code | `kind` | `retryable` | Extra `data` | Meaning |
| --- | --- | --- | --- | --- |
| `-32700` | `parse_error` | `false` | — | Parse error |
| `-32600` | `invalid_request` | `false` | — | Invalid request, or repeated `initialize` |
| `-32601` | `method_not_found` | `false` | — | Unknown method |
| `-32602` | `invalid_params` | `false` | `details` | Invalid params or invalid request payload |
| `-32603` | `internal_error` | `false` | — | Internal error |
| `-32001` | `unauthorized` | `false` | — | Unauthorized (bad token/handshake) |
| `-32002` | `unsupported_version` | `false` | `supportedVersions`, `requestedVersion` | Unsupported protocol version |
| `-32004` | `not_found` | `false` | — | Workspace or project not found |
| `-32005` | `not_initialized` | `false` | — | `initialize` was not the first request |
| `-32006` | `rate_limited` | `true` | `retryAfterMs`, `burst`, `requestsPerSecond` | Per-connection rate limit exceeded |
| `-32600` | `handshake_timeout` | `false` | — | No valid handshake within 15 s (sent before closing) |

A parse error or malformed frame received after initialization returns `-32700`
without closing the connection. Unknown notifications are ignored (no response
is sent for a notification); unknown requests receive `-32601`.

## Versioning

`PROTOCOL_VERSION` is currently `1.0`, and `SUPPORTED_PROTOCOL_VERSIONS` is
`["1.0"]`. The server selects the requested version when supported, otherwise
the first mutually supported version from the client's ordered
`supportedProtocolVersions`, and returns `-32002` with its supported versions
when none match. Breaking wire changes bump the major/minor protocol version;
additive fields are allowed within a version and older implementations ignore
unknown fields. Capability flags, `supportedMethods`, and `rateLimit` are
additive fields within `1.0`.

## Rate limits and backpressure

- Each connection gets a token bucket after initialization, advertised in
  `capabilities.rateLimit` (default burst 80 requests, refill 40 per second).
  Requests and notifications share the bucket.
- A request over budget receives `-32006` with `kind: "rate_limited"`,
  `retryable: true`, `retryAfterMs`, `burst`, and `requestsPerSecond`; the
  connection stays open. Over-budget notifications are dropped without a
  response, because notifications never have responses. After 20 consecutive
  over-budget frames the connection is closed.
- Each connection has a bounded outbound write queue of 256 frames. Enqueueing
  a frame waits at most 5 s, each frame write has a 10 s timeout, and the first
  timeout or write error closes the connection instead of growing memory. A
  live-update broadcast that cannot be enqueued within the bound also closes
  the connection.
- Inbound frames are limited to 8 MiB; exceeding the limit closes the
  connection before buffering an unbounded frame.

## Operational limits

- 32 concurrent connections.
- 8 MiB per frame in both directions.
- 15 s handshake deadline.
- 2,000 diagnostics per update by default in the connectors, capped at 5,000
  and clamped by the core's diagnostics manager.
- A 200-file cap on changed paths reported by the connectors.
- 256-frame outbound queue per connection, 5 s enqueue timeout, 10 s per-frame
  write timeout.
- Per-connection rate limit: burst 80, 40 requests per second; 20 consecutive
  rate-limited frames close the connection.
- The task-oriented CLI bounds connect plus handshake at 25 seconds, requests
  at 30 seconds, and workspace selection to the engine's project list.
- The reference connectors use an 8 s handshake and request timeout by default,
  30 s ping interval with a 5 s ping timeout, 2 s–10 s exponential reconnect
  backoff, at most two rate-limit retries, and an 8 MiB outbound buffer bound.
