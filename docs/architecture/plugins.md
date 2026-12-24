# Plugin platform

Developaa includes a local plugin host for Rust WebAssembly components. The
host, local package installer, capability permission checks, CLI, desktop
lifecycle UI, local Ed25519 package signatures, active-version rollback, local
audit log, in-process adversarial runtime fixtures, and two internal plugins are
implemented. External distribution is not ready: trusted publisher identity, an
external security review, and an external Developer Preview remain open.

The binding decisions are in [plugin ADRs](plugin-adrs.md). The public contracts
for this implementation are the [manifest schema](../../schemas/plugins/manifest-v1.schema.json),
[capability schema](../../schemas/plugins/capability-v1.schema.json), and
[local signature schema](../../schemas/plugins/signature-v1.schema.json).

## Package and validation

A `.dap` package is a ZIP containing `manifest.json`, one WASM component
entrypoint, and optional declared static assets. A signed package also contains
the reserved `signature.json` entry. The manifest includes a reverse DNS ID,
SemVer version, API version, requested capability IDs, and SHA-256 file hashes.
The validator rejects malformed manifests, unsupported capabilities, undeclared
files, path traversal, duplicate paths, symlinks, excessive package size, and
hash mismatches. `plugin pack` and `plugin build` write deterministic archives:
`manifest.json` first (canonical pretty-printed JSON with sorted file hashes),
declared payload files in sorted path order, fixed 1980-01-01 ZIP timestamps,
Deflated level 6, and Unix mode `0644`; source modification times and undeclared
files do not affect the bytes. `plugin sign` rewrites the same canonical layout
and appends `signature.json`; `signedAt` makes re-signing change the archive
bytes, while verification covers the parsed manifest and hashes rather than ZIP
metadata.

Hashes verify file integrity. A local Ed25519 signature binds the manifest and
declared hashes to a developer key, and the host verifies it before install.
This proves integrity of the manifest and declared files plus possession of the
self-asserted local key. It does not prove publisher identity. The first version
of a plugin may be side-loaded unsigned with a distinct warning; installing
another version requires a local signature. After the first signed install, the
plugin ID is pinned to that developer key: installs and updates with another key
(or unsigned) fail until an explicit `plugin trust-signer` replacement. The pin
is local mutable state, cannot revoke previously installed versions, and does
not establish a trusted publisher. Marketplace publisher verification does not
exist.

## Runtime and host boundary

Components run with Wasmtime and WASI Preview 2. The host configures:

- default fuel budget of 10 million instructions;
- five-second guest wall-clock timeout via Wasmtime epoch interruption;
- two-second per-call host-handler deadline by default, configurable through
  `CapabilityRouter::with_handler_timeout`;
- 64 host capability calls per plugin invocation by default, configurable
  through `CapabilityRouter::with_call_limit`;
- 32 MiB guest memory limit, with bounded component instances and tables;
- 1 MiB maximum capability request and response;
- no filesystem preopens, inherited standard streams, environment variables,
  arguments, TCP, or UDP;
- no direct core, storage, Tauri, source-viewer, or IPC-token access.

Plugins call `developaa:plugin/host@1.0.0.call` with a capability ID and JSON
payload. The router checks the persisted grant and validates the v1 request
payload schema on each call, invokes only a registered host handler on a worker
thread, checks the 1 MiB response limit, and validates the successful response
against the v1 response schema before returning it. Invalid response fields
become `HandlerFailed` errors and are audited. Every capability dispatch through
the router counts against a 64-call per-invocation quota, including denied
calls and calls with invalid request payload shapes; calls beyond it return
`CallLimitExceeded` without dispatching a handler, and only the first excess
call is audited. Read capabilities accept only an empty
JSON object, `notifications.create` accepts only bounded `title` and `message`
strings, and manifest-only `ui.panel` and `ui.command` contributions cannot be
host-called or registered as handlers. Denied calls, invalid request or response
shapes, call-limit rejections, and handler failures, timeouts, and panics are
appended to the local audit log.
Current capability IDs are:

- `workspace.projects.read`
- `diagnostics.read`
- `git.status.read`
- `notifications.create`
- `ui.panel`
- `ui.command`

Components execute inside the app process. Fuel and memory limits constrain the
guest, and the epoch-based timeout stops runaway guest code. The guest timeout
does not cover package validation or compilation and does not interrupt a
running host handler. The per-call handler deadline bounds how long the guest
waits for a handler result, returning a structured failure and audit event when
the deadline expires or the handler panics. A timed-out handler cannot be
forcibly stopped and may continue detached on its worker thread. None of these
controls provides process-level isolation, handler cancellation, or protection
against Wasmtime or host-handler vulnerabilities. The platform has not received
an external security review.

Capability payloads are scoped to the requested permission. In particular,
`workspace.projects.read` returns project metadata only; Git details require
`git.status.read`, diagnostics require `diagnostics.read`, and editor activity is
not exposed through a v1 capability. `git.status.read` returns only documented
Git fields, defaulting counts to zero and `changedFiles` to `[]`; it omits
`changedFileDetails`, `recentCommits`, and other project fields. The schema
definitions for requests and responses are in `$defs.hostCallPayloads` and
`$defs.hostCallResponses`.

Runtime tests use in-process WAT components that cross the real host import and
WASI linking boundary. They cover denied and failed capability calls with audit
events, timed-out and panicking host handlers, malformed capability payloads and
invalid request and response shapes, fuel exhaustion, memory reservation and growth
beyond 32 MiB, oversized output, guest traps, missing and malformed exports,
empty filesystem preopens, blocked TCP socket creation, the 64-call quota with
a non-default router limit, and the guest wall-clock timeout. These fixtures
demonstrate the configured controls; they are not an external security review or
a substitute for one.

## Permissions and UI

At install, the desktop shows the manifest's requested capabilities, package
signature status, and stores the user grants per installed plugin version.
Unapproved calls are denied. Updates inherit the active version's grants for
capabilities that remain requested, report newly requested capabilities for
approval, and keep previously declined capabilities declined. Panels and
commands are declarative manifest entries rendered by the host only when their
matching UI capability is granted; plugins cannot inject code into the desktop
webview. The host displays plugin output as data.

The Extensions view also shows the active version, installed versions available
for rollback, local signature status, and recent audit events. Export writes the
selected audit records as JSON Lines.

## Local workflow

The desktop Extensions view and the `developaa plugin` CLI support local
install, list, run, enable, disable, update, rollback, audit inspection/export,
and uninstall. The CLI also creates developer keys, signs packages, explicitly
pins or replaces a plugin ID's local signer, scaffolds, builds, packs, and
validates a Rust plugin. The scaffold bundles the small Rust guest
SDK source so it builds without a public registry release. Developer
documentation is in the [plugin developer guide](../plugins/README.md).

```sh
cargo run -p developaa-daemon --bin developaa -- plugin --help
cargo run -p developaa-daemon --bin developaa -- plugin keygen developer.key
cargo run -p developaa-daemon --bin developaa -- plugin sign \
  example.dap --key developer.key --output example-signed.dap
cargo run -p developaa-daemon --bin developaa -- plugin trust-signer example-signed.dap
cargo run -p developaa-daemon --bin developaa -- plugin install example-signed.dap --yes
cargo run -p developaa-daemon --bin developaa -- plugin audit --limit 50
node scripts/build-internal-plugins.mjs
node tests/plugin-cli-e2e.mjs
```

The internal plugins exercise project and diagnostic reads, Git status,
notifications, and host-rendered panel/command contributions. The local
end-to-end check covers package validation, key generation, signing, verified
signed install, execution, enable/disable, update, grant preservation across
updates, local signer pinning, mismatch rejection, explicit signer replacement,
rollback, audit export, uninstall, and building, installing, running, and
removing a newly scaffolded plugin.

## External preview gates

Before third-party preview, Developaa still needs:

- a trusted publisher-key flow separate from self-asserted local developer
  keys and the local plugin-ID signer pin, including verified publisher
  rotation, revocation, and signer display policy;
- tamper-resistant or externally retained audit history beyond the local
  rotating JSONL file;
- process-level isolation or equivalent containment, cancellation/containment
  for timed-out handler workers, and broader coverage of WASI interfaces and
  host handler failures beyond the tested error, panic, timeout, and
  per-invocation call-quota paths (capability request and response shapes are
  validated against the v1 schemas);
- cross-platform hosted CI, a published SDK/schema reference, and an external
  security review;
- a preview with developers who are not contributors to this repository.

Marketplace work is explicitly gated on passing the external Developer Preview
and is not underway.
