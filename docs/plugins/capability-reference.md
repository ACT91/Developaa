# Capability reference and permission model

Capabilities are the only way a plugin receives Developaa data or performs a
host action. A plugin must declare each capability in `manifest.json` and the
user must grant it at install time. The host checks the saved grant on every
call, not only at install.

There are no high-risk capabilities in v1. There is no source-file content,
arbitrary filesystem, process execution, HTTP, database, or raw Tauri access.
Project paths and file names are still sensitive local data, so read
capabilities are treated as medium risk rather than harmless metadata.

## Risk levels and approval rules

| Level | Meaning | Capabilities |
| --- | --- | --- |
| Low | Adds host UI or a local notification; no project data beyond what another granted capability returns | `notifications.create`, `ui.panel`, `ui.command` |
| Medium | Reveals local project paths, project names, file names, diagnostic messages, or Git state; not source contents | `workspace.projects.read`, `diagnostics.read`, `git.status.read` |
| High | Would expose source contents, secrets, arbitrary files, network, process execution, or writes | None in v1 |

Approval rules:

- Install reviews every requested capability and its reason. No capability is
  granted implicitly by declaring it.
- The desktop requires an explicit selection per capability. The CLI interactive
  install asks once for the package; `--yes` approves every declared capability
  and is intended for scripted local testing.
- An unsigned first version may be side-loaded with a warning. Any later version
  requires a local signature, and updates require a signed, strictly newer
  version. A signed install or update must also match the plugin ID's local
  pinned signer unless the developer explicitly replaces it with
  `plugin trust-signer`.
- An optional manifest `publisherId` is evaluated separately against the local
  publisher trust store. Install/update reject packages declaring a locally
  trusted publisher without its current active key signature, packages signed
  by a trusted publisher key with a different or missing `publisherId`, rotated
  predecessor keys, revoked keys, and a malformed trust store; run/rollback also
  reject untrusted, mismatched, and revoked keys but still allow rotated
  predecessors for already-installed versions. Packages with no matching local
  publisher entry remain side-loadable under the local signature and signer-pin
  rules. Local publisher trust is explicit local mutable state, not public
  publisher verification or independent review.
- Updates preserve grants for capabilities that remain requested. Newly
  requested capabilities require approval and are reported separately.
  Capabilities that were requested before but declined remain declined.
- Removing a capability from a manifest drops that grant during an update.
- There is no post-install grant editor for a specific version. To remove a
  grant, uninstall and reinstall the version with fewer capabilities, or update
  to a version that no longer requests it.
- Disabling or uninstalling a plugin prevents calls; uninstalling removes its
  saved grants. Denied and failed calls are written to the local audit log.

A grant is scoped to one installed plugin ID and version. Another plugin cannot
use it. There is no cross-plugin permission delegation.

## Calling the host

The component import is:

```wit
package developaa:plugin@1.0.0;

interface host {
  call: func(capability: string, payload-json: string) -> result<string, string>;
}
```

The request payload and successful handler response are JSON strings. Every
request payload and successful handler response must match the schema for its
capability: read capabilities accept only an empty JSON object request, and
`notifications.create` accepts only `title` and `message`. Unexpected fields
are rejected. The guest SDK helper wraps encoding and decoding:

```rust
let projects = call_json(
    developaa::plugin::host::call,
    "workspace.projects.read",
    &json!({}),
)?;
```

Limits:

- Request and response payloads are at most 1 MiB each.
- `run` output is at most 1 MiB.
- Each plugin invocation can make at most 64 host capability calls by default
  (the host may configure a different non-zero limit). Every capability
  dispatch counts, including denied calls and calls with invalid request
  payload shapes; later calls return a call-limit error before a handler is
  dispatched.
- Capability calls are synchronous; a plugin cannot start a background task.
- A denied call returns an error string to the guest and is audited as `denied`.
  A handler failure returns an error string and is audited as `failed`.
- An unsupported capability, malformed JSON, oversized payload, missing host
  handler, or payload that does not match the documented request or response
  shape returns an error. It is not silently ignored.

The host validates request payloads against `$defs.hostCallPayloads` and
successful handler responses against `$defs.hostCallResponses` in
`capability-v1.schema.json`. A handler response with a missing required field,
an unexpected field, or a wrong type becomes an audited `failed` capability
call. The guest must still handle errors and optional fields defensively.

## Read capabilities

### `workspace.projects.read`

Risk: medium. Reveals registered project identities, local root paths, language,
framework, IDE metadata, and availability. It does not return Git details, editor
activity, or analysis details.

Request: `{}` (an empty JSON object; no other fields are accepted).

Response: an array of project metadata objects:

```json
[
  {
    "id": "ws-0123456789abcdef0123",
    "name": "example-app",
    "rootPath": "D:\\Projects\\example-app",
    "language": "TypeScript",
    "framework": "React",
    "ide": { "name": "Visual Studio Code", "version": "1.96.0" },
    "available": true,
    "lastSeenAt": "2026-01-01T00:00:00Z",
    "updatedAt": "2026-01-01T00:00:00Z"
  }
]
```

`id` and `name` are required; `framework`, `ide`, and other response fields may
be absent. When `ide` is present it contains string `name` and `version` fields.
An unavailable project keeps its stored record and has `"available": false`; its
root path may no longer exist. No demo projects are synthesized. An empty
registry returns `[]`. Unexpected response fields are rejected.

Git status, editor activity, and diagnostic counts require their own
capabilities. Do not assume a field exists just because the desktop displays it.

### `diagnostics.read`

Risk: medium. Reveals diagnostic messages and file paths. It does not return
source contents.

Request: `{}` (an empty JSON object; no other fields are accepted).

Response: an array with one entry per diagnostic across all registered projects:

```json
[
  {
    "workspaceId": "ws-0123456789abcdef0123",
    "projectName": "example-app",
    "diagnostic": {
      "file": "src/App.tsx",
      "severity": "warning",
      "code": "no-unused-vars",
      "source": "eslint",
      "message": "'legacy' is assigned but never used.",
      "line": 12,
      "column": 7
    }
  }
]
```

`file`, `severity`, `message`, `line`, and `column` are required. `severity` is
`error`, `warning`, `information`, or `hint`; `line` and `column` are
non-negative integers. `code` and `source` are optional. An empty result returns
`[]`. Projects with no current diagnostics contribute no entries. Unexpected
response fields are rejected.

### `git.status.read`

Risk: medium. Reveals branch names, upstream names, change counts, and changed
file paths. It does not return file contents or diffs.

Request: `{}` (an empty JSON object; no other fields are accepted).

Response: an array with Git state for each registered repository:

```json
[
  {
    "workspaceId": "ws-0123456789abcdef0123",
    "projectName": "example-app",
    "git": {
      "isRepository": true,
      "branch": "main",
      "upstream": "origin/main",
      "ahead": 1,
      "behind": 0,
      "staged": 0,
      "modified": 2,
      "untracked": 1,
      "deleted": 0,
      "renamed": 0,
      "changedFiles": ["src/App.tsx", "README.md"],
      "collectedAt": "2026-01-01T00:00:00Z"
    }
  }
]
```

Projects without Git state are omitted. `isRepository`, the change counts,
`changedFiles`, and `collectedAt` are always present; counts default to zero and
`changedFiles` defaults to `[]`. `branch` and `upstream` are optional. The host
strips `changedFileDetails`, `recentCommits`, and any other fields from
`git.status.read` responses, and the response schema rejects them. An empty
result returns `[]`.

## Action and UI capabilities

### `notifications.create`

Risk: low to medium. Displays developer-supplied text attributed to the plugin.
It cannot open a URL, run a command, or read data. The per-invocation host call
quota bounds notices; a plugin cannot emit unlimited notifications in one run.

Request:

```json
{
  "title": "Git workspace check",
  "message": "2 registered repositories have uncommitted changes."
}
```

`title` must be a string containing non-whitespace text and at most 80 UTF-8
bytes. `message` must be a string of at most 500 UTF-8 bytes. The payload must be
a JSON object containing only these two fields; unexpected fields are rejected.
Successful response:

```json
{ "delivered": true }
```

The desktop shows a local in-app announcement prefixed with the plugin ID. The
CLI writes the notification to stderr prefixed with the plugin ID. Delivery is
local only; nothing is sent to a remote service.

### `ui.panel`

Risk: low. Declares host-rendered panels. A panel cannot inject HTML, CSS,
JavaScript, or React. It displays the string returned by `run` as preformatted
text.

This is a manifest contribution, not a host call. A non-empty `ui.panels` array
requires the `ui.panel` capability. Each entry has an `id`, `title`, and optional
`capability: "ui.panel"`. The desktop shows a panel only when the capability was
granted. Without a granted panel, run output is shown in the host's generic
output block.

### `ui.command`

Risk: low. Declares host-rendered buttons. A command cannot inject code and
cannot pass arguments or a command ID to the guest. Every button invokes the same
exported `run` function.

This is a manifest contribution, not a host call. A non-empty `ui.commands` array
requires the `ui.command` capability. Each entry has an `id`, `title`, and
optional `capability: "ui.command"`. The desktop shows a command button only
when the capability was granted; otherwise the host's generic **Run** button is
still available for an enabled active plugin.

## Not available in v1

The following are deliberately absent, not merely undocumented:

- reading arbitrary files, including project source;
- writing files or persisting plugin-owned storage;
- environment variables, arguments, inherited standard streams, or process
  spawning;
- TCP/UDP sockets or host-mediated HTTP;
- reading the IPC token, Tauri command surface, database, or another plugin's
  grants;
- long-running background execution, timers, or event subscriptions;
- plugin-defined settings, themes, status items, or arbitrary UI trees;
- command-specific handlers, command arguments, or panel actions;
- a plugin logging API or access to the host audit log.

A plugin that needs one of these must wait for a new reviewed capability. Do not
add a native sidecar or a second IPC channel to work around the host.

## Runtime failures

Every invocation is subject to the host limits: 10 million fuel units, a
five-second guest wall-clock timeout including instantiation, 32 MiB of guest
memory, 16 MiB component size, 1 MiB payload/output limits, and 64 host
capability calls by default. Each host capability call also has a two-second
handler deadline by default. A granted capability call with an invalid request
or response shape, a denied or over-quota call, an exceeded guest limit, a trap,
or a host-handler timeout or panic produces a capability or invocation failure
and a `failed` audit event. Only the first over-quota call is audited; further
excess calls return the error without appending more audit entries.

The guest timeout stops runaway guest code. It does not interrupt a running host
handler, and it does not cover package validation or component compilation. The
handler deadline bounds how long the guest waits for a result; a timed-out
handler cannot be cancelled inside the live worker and may continue detached on
its worker thread until the invocation returns. CLI and desktop invocations run
the runtime and handlers in a re-executed same-user worker process: the worker
exits after its final event and the parent kills and waits for it at a 30-second
default hard deadline, terminating detached handler threads. This is process
containment, not an OS sandbox, and a Wasmtime or host-handler vulnerability
remains outside what these limits can contain.
