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
capability quota, and a two-second per-call host-handler deadline. Security
scan mode uses separate limits: 100 million fuel, a 30-second guest timeout, a
60-second worker deadline, `min(files * 2 + 256, 20000)` capability calls, at
most 1,000 finding events, only the four security capabilities, and only the
security handlers.

The WASI context has no filesystem preopens, inherited standard streams,
environment variables, arguments, TCP, or UDP access. Developaa data is exposed
only through registered host capabilities. Successful handler responses are
validated against the v1 response schemas before returning; invalid responses
fail and are audited. The CLI and desktop run each plugin invocation in a
separate worker process by re-executing the host executable in an internal
hidden mode. The parent sends a bounded JSON request over stdin, validates
bounded NDJSON notification and final events on stdout, and enforces a
30-second hard deadline (`DEFAULT_WORKER_TIMEOUT`, configurable through the
public isolated-invocation API). On timeout, malformed, oversized, or extra
output, callback failure, or abnormal exit the parent kills and waits for the
worker. The worker independently revalidates the installed package and
signature, saved grants, and enabled state, reconstructs its router from the
request payload snapshot, and writes capability audit failures; the parent waits
for the worker to exit before appending the final `run` audit outcome. The
worker exits after emitting its final event, which terminates any handler
thread still detached from a timed-out capability call.

This is process containment, not an operating-system sandbox. The worker runs
under the same OS user and has the same filesystem and network reachability as
the host process; the internal environment marker selects a mode and is not a
security boundary. Fuel and memory limits do not protect against Wasmtime
vulnerabilities or bugs in host handlers. The guest wall-clock timeout stops
runaway guest code but does not interrupt a running host handler or cover
package validation and compilation. Each host dispatch waits up to the
configured handler deadline and returns a structured failure for timeouts or
panics; in-process `WasmPluginHost` callers still leave a timed-out handler
detached on its thread, whereas CLI and desktop invocations terminate detached
handler threads with the worker process. Calls beyond the per-invocation quota
are rejected before handler dispatch, and only the first rejected call is
audited. External security review remains an open gate.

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
key, not publisher identity. Local signer pinning and explicit replacement, plus
separate explicit local publisher trust, are described in ADR-006.

## ADR-003: Manifest and capability versions

The manifest is defined by
[`manifest-v1.schema.json`](../../schemas/plugins/manifest-v1.schema.json);
capability requests, host-call request and response payloads, UI
contributions, and the security rule contribution and security capability
definitions are defined by
[`capability-v1.schema.json`](../../schemas/plugins/capability-v1.schema.json)
(`$defs.hostCallPayloads`, `$defs.hostCallResponses`, `$defs.uiContribution`,
`$defs.securityRuleDefinition`, and the security request/response `$defs`). A
manifest `security` block requires all four security capabilities; requesting
any `security.*` capability without it is rejected.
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

Metadata read capabilities accept only an empty JSON object, and
`notifications.create` accepts only a bounded `title` and `message` with no
unexpected fields. Manifest-only `ui.panel` and `ui.command` contributions
cannot be called or registered as handlers. Security capabilities accept only
their bounded payloads (`{}` for context/list, `{path}` for file read, and at
most 500 validated findings for report); `security.file.read` requires a file
from the host-collected scan list and rejects escapes, symlinks, non-regular
files, oversized/binary/non-UTF-8 files. In scan mode the router is created with
the scan call limit and registers only security handlers; in normal `run` only
`security.scan.context` is registered and returns `{ "active": false }`.
Handler responses are validated against
`$defs.hostCallResponses`; missing required fields, unexpected fields, and wrong
types return `HandlerFailed` and are audited as failed capability calls.
`git.status.read` responses are sanitized to documented Git fields (with
defaulted counts and changed-file paths), excluding `changedFileDetails`,
`recentCommits`, and other project fields. A timed-out handler cannot be
cancelled inside the worker and may keep running detached until the invocation
finishes; the worker process exits after its final event and the parent kills
and waits for it at the hard deadline, terminating detached handler threads.
The guest wall-clock timeout does not interrupt a running handler. The router
appends denied and failed capability calls to the local plugin audit log when
an audit context is configured by the CLI or desktop host; the parent appends
the final `run` outcome only after the worker has exited. Project reads expose
metadata only; Git details, diagnostics, and other scoped data stay behind
their own capabilities. Process containment is local and is not an OS sandbox;
individual handler cancellation inside a live process is not provided, and
external security review and public publisher identity and key distribution
remain required before external distribution. The implemented v1 capability
IDs are listed in the capability schema.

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
uninstalls, run outcomes, scan source outcomes (bounded failure detail only,
never payloads or findings), and capability denials in
`<plugin store>/.state/audit.log`. The worker writes capability failures while
it runs; the parent waits for the worker to exit before appending the final
`run` outcome so those writes do not overlap. The log rotates at 1 MiB and can
be inspected or exported as JSON Lines. It is local and mutable, not
tamper-resistant external evidence. Plugin-owned data management is not
implemented. Host capability calls are capped at 64 per invocation by default,
configurable by the host. Runtime fuel, memory, instance/table, payload, and
call-quota limits are enforced.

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
publisher string. Local pinning is not publisher authentication.

A package can also declare an optional reverse-DNS `publisherId`. The host
evaluates it offline against a separate local publisher trust store
(`publisher-trust.json` by default next to the plugin store, or the documented
CLI override). `plugin publisher-trust trust-root` records an explicit local
root key after verifying that `keyId` derives from the public key; an existing
root is replaced only with `--replace`. `plugin publisher-trust rotate` creates
an offline dual-signed rotation record between a previous and next key, and
`plugin publisher-trust revoke` creates a signed revocation record. `import`
verifies these records offline before appending them: the publisher must already
be locally trusted, rotations must continue from the active key without reusing
keys, revocations must be signed by the trusted root or current active key, and
revoking the root revokes the chain. `list` and `remove` inspect and remove
local entries. Creating or importing records never changes installed versions,
grants, or the local signer pin; a new signer still requires an explicit
`plugin trust-signer` replacement when a pin exists.

Evaluation yields `verified` (trusted publisher, matching `publisherId`, current
active key), `unverified` (no local publisher policy matches, preserving local
side-loads), `untrusted` (declares a trusted publisher but is unsigned or signed
by a non-current/unrelated key), `rotated` (trusted rotated predecessor key),
`revoked`, or `mismatch` (signing key belongs to a trusted publisher but the
manifest omits or declares another `publisherId`). Install and update allow
`verified` and `unverified`; run and rollback additionally allow `rotated` for
already-installed packages. `untrusted`, `mismatch`, and `revoked` are rejected,
and `rotated` is rejected for new installs and updates. A missing store means
no local publisher policy; malformed, oversized, symlinked, or inconsistent
store data fails closed. Trust decisions and failures are audited locally. This
store is explicit local mutable state, not public publisher identity
verification, registry key distribution, independent review, or marketplace
signer policy, and those external pieces remain unimplemented.

## ADR-007: UI contributions

Plugins can declare bounded panel and command metadata in the manifest. The
desktop renders a contribution only when its matching `ui.panel` or `ui.command`
capability is granted, through host-owned UI; plugins cannot inject JavaScript,
HTML, CSS, or React components into the webview. Returned plugin output is
displayed as data. Accessibility and UI lifecycle behavior still need external
usability review.

## External preview security gate

Current coverage includes package path/hash validation, local signature
verification, local signer pinning and explicit replacement, explicit local
publisher root trust with offline-verified rotation and revocation records and
fail-closed trust enforcement, grant checks, payload limits, schema smoke
checks, audit-log writes, active-version rollback, fuel exhaustion, rejection of
components that reserve or grow past the memory cap, the guest wall-clock
timeout, oversized output, guest traps, missing and malformed exports, empty
filesystem preopens, blocked TCP socket creation, denied, failed, timed-out, and
panicking capability handlers, malformed capability payloads, invalid request
and response shapes, the per-invocation host-call quota, bounded worker-process
NDJSON requests and events, worker kill/reap on timeout, protocol failure,
callback failure, and abnormal exit, detached-handler termination through
worker exit, notification forwarding, and an end-to-end signed
install/run/update/rollback/uninstall path plus a scaffolded publisher trust
workflow, the XSS security extension scan through the CLI, isolated scan-mode
worker tests for file/finding validation and limits, and per-source report
status tests. The runtime fixtures are in-process WAT components, not compiled
third-party guests or an external review. The worker process is process
containment, not an OS sandbox: it shares the user's OS privileges and
filesystem/network reachability, and the internal mode marker is not a security
boundary. Before an external preview, add public/registry publisher identity
and key distribution beyond the local trust store and an external security
review; add OS-level sandboxing if the threat model requires isolation from the
host user's resources rather than containment of plugin execution.
