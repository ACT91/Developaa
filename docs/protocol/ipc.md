# Local IPC protocol

Developaa connectors talk to the core over a private local endpoint using
newline-delimited JSON-RPC 2.0. There is no TCP listener and no network
transport.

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
    "client": { "name": "developaa-vscode", "version": "0.1.0", "kind": "ide" }
  }
}
```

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
      "liveUpdates": true
    },
    "connectionId": "…"
  }
}
```

Failures use `-32001` (unauthorized) or `-32002` (unsupported version) and the
connection is closed.

## Methods

All parameters and results use camelCase JSON.

| Method | Params | Result |
| --- | --- | --- |
| `initialize` | `token`, `protocolVersion`, `client` | `InitializeResult` |
| `ping` | `{}` | `{ version, uptimeSeconds }` |
| `workspace/register` | `workspaceId`, `path`, optional `ide`, `language`, `framework` | `ProjectInfo` |
| `workspace/unregister` | `workspaceId` | `null` |
| `diagnostics/publish` | `workspaceId`, `diagnostics[]` | `ProjectSnapshot` |
| `git/publish` | `workspaceId`, `status` | `ProjectSnapshot` |
| `activity/publish` | `workspaceId`, `activity` | `ProjectSnapshot` |
| `project/get` | `workspaceId` | `ProjectSnapshot` |
| `project/list` | `{}` | `ProjectSummary[]` |
| `dashboard/get` | `{}` | `DashboardSnapshot` |

`diagnostics/publish`, `git/publish`, and `activity/publish` may also be sent as
notifications (no `id`, no response). `workspace/register` must be a request
because the connector needs the assigned project info.

`workspace/register` treats the project path as the identity. The core normalizes
the path, derives a stable `ws-` identifier, and reuses an existing record when
the same folder is already registered. The `workspaceId` supplied in the request
is not authoritative; connectors must use the `id` returned in `ProjectInfo` for
all later publishes and unregisters.

`ProjectInfo.available` and `ProjectSummary.available` report whether the
registered root directory exists and is reachable when the response is
generated. An unavailable project keeps its stored metadata and diagnostics but
cannot be refreshed or inspected until the folder is restored.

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

## Errors

| Code | Meaning |
| --- | --- |
| `-32700` | Parse error |
| `-32600` | Invalid request |
| `-32601` | Method not found |
| `-32602` | Invalid params |
| `-32603` | Internal error |
| `-32001` | Unauthorized (bad token/handshake) |
| `-32002` | Unsupported protocol version |
| `-32004` | Workspace or project not found |
| `-32005` | Not initialized |

## Versioning

`PROTOCOL_VERSION` is currently `1.0`. The server requires an exact match and
returns `-32002` otherwise. Breaking wire changes bump the version; additive
fields are allowed within a version.

## Operational limits

- 32 concurrent connections.
- 8 MiB per frame.
- 15 s handshake deadline.
- 2,000 diagnostics per update by default in the VS Code connector, capped at
  5,000 and clamped by the core's diagnostics manager.
- A 200-file cap on changed paths reported by the VS Code connector.
