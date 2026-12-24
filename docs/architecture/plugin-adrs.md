# Plugin platform decisions

Status: Accepted for the local v1 implementation. The runtime, package
validator, permission router, local lifecycle, CLI, and desktop UI exist. This
record describes the shipped boundary and the remaining gates; it is not a
security certification.

## ADR-001: WASM-only plugin runtime

Plugins execute as WebAssembly components using WASI Preview 2 and Wasmtime.
Native plugin binaries and arbitrary host-process execution are out of scope.
The host applies a default 10-million fuel budget, a five-second guest
wall-clock timeout via epoch interruption, a 32 MiB memory cap, bounded
instance/table counts, bounded input/output, a 64-call per-invocation host
capability quota, and a two-second per-call host-handler deadline.

The WASI context has no filesystem preopens, inherited standard streams,
environment variables, arguments, TCP, or UDP access. Developaa data is exposed
only through registered host capabilities. Successful handler responses are
validated against the v1 response schemas before returning; invalid responses
fail and are audited. Components run in the application
process, so this is not process-level isolation. Fuel and memory limits do not
protect against Wasmtime vulnerabilities or bugs in host handlers. The
wall-clock timeout stops runaway guest code but does not interrupt a running
host handler or cover package validation and compilation. Each host dispatch
waits up to the configured handler deadline and returns a structured failure for
timeouts or panics; a timed-out handler cannot be forcibly stopped and may
finish detached on its worker thread. Calls beyond the per-invocation quota are
rejected before handler dispatch, and only the first rejected call is audited.
External security review remains an open gate.

## ADR-002: Local package format

A `.dap` ZIP contains `manifest.json`, the declared WASM entry point, and
optional declared static assets. A signed package adds the reserved
`signature.json` entry. Validation rejects traversal, duplicate paths, symlinks,
oversized packages, undeclared files, and file hash mismatches. Local
installation requires no registry.

`plugin pack` and the packaging step of `plugin build` write deterministic
archives: canonical pretty-printed `manifest.json` first with recalculated
hashes and sorted `files` keys, declared payload files in sorted path order,
fixed Deflated level 6, DOS timestamp 1980-01-01 00:00:00, and Unix regular-file
mode `0644`, ignoring source modification times, directory order, and undeclared
files. Identical declared contents and manifest under the same Developaa release
produce byte-identical `.dap` files on every platform. Cargo-produced component
bytes remain an input, so compiler differences still change the package.
`plugin sign` rewrites the same canonical layout, re-serializes the manifest,
and appends `signature.json` last. Because `signedAt` records signing time,
re-signing changes archive bytes and signature; verification covers the parsed
manifest and declared hashes, not ZIP metadata.

`plugin sign` creates an Ed25519 signature over the parsed manifest, including
its declared file hashes, and writes a new archive. The host verifies the
signature before install and when reading an installed package. The signature
key is self-asserted; it provides integrity and proves possession of the local
key, not publisher identity. Local signer pinning and explicit replacement are
described in ADR-006.

## ADR-003: Manifest and capability versions

The manifest is defined by
[`manifest-v1.schema.json`](../../schemas/plugins/manifest-v1.schema.json);
capability requests, host-call request and response payloads, and UI
contributions are defined by
[`capability-v1.schema.json`](../../schemas/plugins/capability-v1.schema.json)
(`$defs.hostCallPayloads`, `$defs.hostCallResponses`, and
`$defs.uiContribution`).
`apiVersion` is the Developaa capability API major version. Plugin IDs use a
reverse-DNS form and versions use SemVer. Unknown fields and unsupported
capabilities fail validation. The runtime currently accepts a defined subset
of v1 capabilities, based on registered host handlers.

## ADR-004: Capability router

Plugins call `developaa:plugin/host@1.0.0.call` with a capability ID and JSON
payload. The router checks the installed grant, enforces 1 MiB request/response
limits, validates the documented per-capability request payload schema, checks
the successful response against the documented v1 response schema, and
dispatches to a registered host handler on a worker thread with a two-second
default deadline (`CapabilityRouter::with_handler_timeout` accepts a non-zero
custom duration). Every capability dispatch counts toward a 64-call
per-invocation quota (`CapabilityRouter::with_call_limit` accepts a non-zero
custom limit), including denied calls and calls with invalid request payload
shapes; further calls return `CallLimitExceeded` before handler dispatch, and
only the first excess call is audited so a looping guest cannot amplify audit
writes.
Timeouts and panics return structured errors and are audited.
Plugins receive no Rust references or direct application-state access. Denied
and unknown capabilities return errors.

Read capabilities accept only an empty JSON object, and `notifications.create`
accepts only a bounded `title` and `message` with no unexpected fields.
Manifest-only `ui.panel` and `ui.command` contributions cannot be called or
registered as handlers. Handler responses are validated against
`$defs.hostCallResponses`; missing required fields, unexpected fields, and wrong
types return `HandlerFailed` and are audited as failed capability calls.
`git.status.read` responses are sanitized to documented Git fields (with
defaulted counts and changed-file paths), excluding `changedFileDetails`,
`recentCommits`, and other project fields. A timed-out worker cannot
be cancelled and may keep running detached; the guest wall-clock timeout does
not interrupt a running handler. The router appends denied and failed
capability calls to the local plugin audit log when an audit context is
configured by the CLI or desktop host. Project reads expose metadata only; Git
details, diagnostics, and other scoped data stay behind their own capabilities.
Process isolation and handler cancellation remain required before external
distribution. The implemented v1 capability IDs are listed in the capability
schema.

## ADR-005: Permissions and local lifecycle

The install UI displays requested capabilities and persists the grants chosen by
the user. Grants are scoped to an installed plugin version and checked on every
host call. Local install, list, run, enable, disable, update, rollback, and
uninstall are implemented. A store-level `active` marker selects the version
used by the desktop and by `plugin run` when no version is supplied. Installing
a newer version changes the marker; rollback selects an older installed version
and re-enables it. Uninstall removes the package and its grants, then selects a
remaining version if the active one was removed. The first signed install pins
the signer for the plugin ID; removing the last installed version clears the pin
and active marker.

Updates inherit grants for capabilities that remain requested. Capabilities
newly requested by the next manifest are reported separately and require
approval; capabilities requested previously but declined stay declined. This is
enforced by the CLI update flow through a shared grant-transition helper and by
the desktop's per-capability install selection. It is not a signature-level
permission diff.

The local audit log records installs, updates, rollbacks, enable/disable,
uninstalls, run outcomes, and capability denials in
`<plugin store>/.state/audit.log`. It rotates at 1 MiB and can be inspected or
exported as JSON Lines. It is local and mutable, not tamper-resistant external
evidence. Plugin-owned data management is not implemented. Host capability
calls are capped at 64 per invocation by default, configurable by the host.
Runtime fuel, memory, instance/table, payload, and call-quota limits are
enforced.

## ADR-006: Signing and publisher trust

Local developer keys use Ed25519. `plugin keygen` writes an unencrypted key file;
`plugin sign` creates `signature.json` and a new `.dap` archive. The host
verifies the algorithm, key ID, manifest digest, and signature before install,
and rejects a changed manifest or payload. The desktop and CLI display the key
ID and signed time.

The first version of a plugin can be side-loaded without a signature, with a
warning. Installing another version of an already-installed plugin requires a
local signature, and the CLI update command also requires the new version to be
newer than the active one. A signed package may be installed locally even when
the key is not published anywhere.

The first signed install records the package's `keyId` and public key as the
local pinned signer for the plugin ID in
`<plugin store>/.state/<plugin-id>/trusted-signer.json`. While a pin exists,
install and update reject unsigned packages and packages signed by a different
key with `SignerMismatch`. `plugin trust-signer <signed-package>` explicitly
pins or replaces the signer from a validated signed package; it does not alter
grants or installed versions. Removing the last installed version clears the
pin. The record is local mutable state: an attacker who can write the plugin
store can replace it, and the pin does not re-check rollback or run of versions
that were already installed.

The public key travels inside the signature record, so any key can sign any
publisher string. Local pinning is not publisher authentication. Trusted
publisher-key distribution, verified publisher rotation, revocation, and
marketplace signer policy remain unimplemented and are required before external
distribution.

## ADR-007: UI contributions

Plugins can declare bounded panel and command metadata in the manifest. The
desktop renders a contribution only when its matching `ui.panel` or `ui.command`
capability is granted, through host-owned UI; plugins cannot inject JavaScript,
HTML, CSS, or React components into the webview. Returned plugin output is
displayed as data. Accessibility and UI lifecycle behavior still need external
usability review.

## External preview security gate

Current coverage includes package path/hash validation, local signature
verification, local signer pinning and explicit replacement, grant checks,
payload limits, schema smoke checks, audit-log
writes, active-version rollback, fuel exhaustion, rejection of components that
reserve or grow past the memory cap, the guest wall-clock timeout, oversized
output, guest traps, missing and malformed exports, empty filesystem preopens,
blocked TCP socket creation, denied, failed, timed-out, and panicking capability
handlers, malformed capability payloads, invalid request and response shapes,
the per-invocation host-call quota, and an end-to-end signed
install/run/update/rollback/uninstall path. The runtime
fixtures are in-process WAT components, not compiled third-party guests or an
external review. Before an external preview, add process-level isolation or
equivalent containment, cancellation/containment for timed-out handler workers,
trusted publisher-key distribution and revocation, and an external security
review.
