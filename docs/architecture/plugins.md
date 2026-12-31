# Plugin platform

Developaa includes a local plugin host for Rust WebAssembly components. The
host, local package installer, capability permission checks, CLI, desktop
lifecycle UI, local Ed25519 package signatures, explicit local publisher trust
roots with signed key rotation and revocation records, active-version rollback,
local audit log, adversarial runtime fixtures, worker-process containment, a
shared unified security scan report, and three internal plugins
(`workspace-overview`, `git-hygiene`, and `security-xss`) are implemented.
External distribution is not ready: public publisher identity and registry
verification, an external security review, and an external Developer Preview
remain open.

The binding decisions are in [plugin ADRs](plugin-adrs.md). The public contracts
for this implementation are the [manifest schema](../../schemas/plugins/manifest-v1.schema.json),
[capability schema](../../schemas/plugins/capability-v1.schema.json),
[local signature schema](../../schemas/plugins/signature-v1.schema.json), and
[local publisher trust schema](../../schemas/plugins/publisher-trust-v1.schema.json).

## Package and validation

A `.dap` package is a ZIP containing `manifest.json`, one WASM component
entrypoint, and optional declared static assets. A signed package also contains
the reserved `signature.json` entry. The manifest includes a reverse DNS ID,
SemVer version, API version, requested capability IDs, and SHA-256 file hashes.
It may also declare UI contributions and an optional `security.rules` catalog.
The validator rejects malformed manifests, unsupported capabilities, undeclared
files, path traversal, duplicate paths, symlinks, excessive package size, and
hash mismatches. A security contribution requires all four `security.*`
capabilities, and requesting any `security.*` capability without a contribution
is rejected; rule IDs are unique, bounded, and cannot reuse a built-in rule ID. `plugin pack` and `plugin build` write deterministic archives:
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
not establish a trusted publisher. Public marketplace publisher verification
does not exist; the separate local publisher trust store is described below.

### Local publisher trust

A manifest may declare an optional reverse-DNS `publisherId`. It is matched
only against an explicitly configured local publisher trust store and does not
by itself authenticate identity or require a network service.

The trust store is a separate JSON file (schema
[`publisher-trust-v1.schema.json`](../../schemas/plugins/publisher-trust-v1.schema.json)).
The desktop uses `publisher-trust.json` next to its default plugin store; the CLI
defaults to `<data-dir>/publisher-trust.json` and accepts the global
`--publisher-trust-store <FILE>` override. `plugin publisher-trust trust-root`
records an explicit local root key for a publisher ID after checking that the
key ID derives from the public key; replacing an existing root requires
`--replace`. `plugin publisher-trust rotate` creates an offline dual-signed
key-rotation record, `plugin publisher-trust revoke` creates a signed
key-revocation record, and `plugin publisher-trust import` verifies signed
records offline before appending them to an already trusted publisher chain.
Rotations must continue from the active key without reusing keys, and
revocations must be signed by the trusted root or current active key; revoking
the root revokes the chain. `plugin publisher-trust list` and `remove` inspect
and remove local entries. Creating records does not alter trust or installed
versions, and importing records never changes the local signer pin or package
grants.

Trust evaluation is offline and local. `PublisherTrustStatus` reports one of
`verified`, `unverified`, `untrusted`, `rotated`, `revoked`, or `mismatch`.
Install and update accept `verified` and `unverified`, preserving local
side-loading when no local publisher policy matches. They reject `untrusted`
(including unsigned packages declaring a locally trusted publisher or a
non-current trusted key), `mismatch` (a key belonging to a trusted publisher
whose package declares a different or absent `publisherId`), `rotated`
predecessor keys on new installs/updates, and `revoked` keys. Run and rollback
also accept `rotated` for packages already installed, but reject `revoked`,
`untrusted`, and `mismatch`. A missing trust store means no local publisher
policy; a malformed, oversized, symlinked, or inconsistent store fails closed.
Local publisher trust is explicit local mutable state: it is not public
publisher verification, independent review, or marketplace policy, and it stays
separate from the local per-plugin signer pin (rotation or revocation does not
replace the pin, so a new signer still requires an explicit `plugin trust-signer`
decision when the plugin ID already has a pin).

## Runtime and host boundary

Components run with Wasmtime and WASI Preview 2. A normal `run` invocation
uses:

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

Security scan mode is a distinct invocation with its own limits: 100 million
fuel, a 30-second guest wall-clock timeout, a 60-second parent worker deadline,
`min(files * 2 + 256, 20000)` capability calls, and at most 1,000 finding events.
It grants and registers only the four security capabilities (metadata reads,
notifications, and UI contributions are unavailable), validates the plugin's
security rule contribution, and exposes only a bounded file list and bounded
reads of listed files. The four security capabilities are still declared in the
manifest, approved per version, and checked on every call like other
capabilities.

The CLI and desktop do not execute a plugin inside the host process. Each
invocation re-executes the current executable in an internal worker mode with a
`DEVELOPAA_INTERNAL_PLUGIN_WORKER` marker and exchanges bounded protocol v1 JSON
over stdin/stdout. The parent verifies publisher trust, grants, and enabled
state, builds sanitized snapshot payloads, and sends one request (up to 8 MiB)
containing the store/install paths, manifest, signature, permissions, enabled
state, and payloads. The worker independently revalidates the installed package
and signature, checks the saved grants are still requested and equal the
request, and confirms the enabled state. It reconstructs the router with only
the supplied payloads, writes capability audit failures, and emits bounded
NDJSON: at most 64 notification events, one final result (1 MiB) or error
(64 KiB), 7 MiB per line, and 8 MiB total stdout; stderr is drained with a
64 KiB retained prefix. The parent validates every event and forwards
notifications to CLI stderr or the desktop `pluginNotification` event.

The parent enforces a 30-second hard deadline by default
(`DEFAULT_WORKER_TIMEOUT`, configurable through
`invoke_installed_isolated_with_options`). On timeout, malformed, oversized, or
extra output, callback failure, or abnormal exit it kills and waits for the
worker before returning. A normal worker emits its final event and exits, which
terminates any capability-handler thread still detached from a timed-out call;
the parent waits for the worker to exit before appending the final `run` audit
outcome. This is process containment, not an OS sandbox: the worker runs under
the same OS user with the same filesystem and network reachability, and the
internal environment marker is only a mode selector, not an authentication or
security boundary. No `plugin run` command takes a custom timeout yet; the
configurable options are the public Rust API.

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
- `security.scan.context`
- `security.files.list`
- `security.file.read`
- `security.findings.report`

Fuel and memory limits constrain the guest, and the epoch-based timeout stops
runaway guest code. The guest timeout does not cover package validation or
compilation and does not interrupt a running host handler. The per-call handler
deadline bounds how long the guest waits for a handler result inside the worker,
returning a structured failure and audit event when the deadline expires or the
handler panics. A timed-out handler cannot be cancelled inside the worker and
may continue detached there until the invocation exits; the CLI/desktop worker
process exits after its final event, and the parent kills and waits for it at
the hard deadline, terminating detached handler threads. The in-process
`WasmPluginHost` API remains available for runtime tests and embedding and does
not gain process containment, handler cancellation, or protection against
Wasmtime or host-handler vulnerabilities. The process boundary is not an OS
sandbox and the platform has not received an external security review.

Capability payloads are scoped to the requested permission. In particular,
`workspace.projects.read` returns project metadata only; Git details require
`git.status.read`, diagnostics require `diagnostics.read`, and editor activity is
not exposed through a v1 capability. `git.status.read` returns only documented
Git fields, defaulting counts to zero and `changedFiles` to `[]`; it omits
`changedFileDetails`, `recentCommits`, and other project fields. The schema
definitions for requests and responses are in `$defs.hostCallPayloads` and
`$defs.hostCallResponses`.

### Security scan orchestration

The shared `developaa-security` crate defines security categories, severities,
built-in rules (`private-key`, `aws-key-marker`, `credential-assignment`,
`weak-transport-config`), fingerprints, bounded file collection, strict and
lossy file readers, finding/rule validation, the built-in scanner, and unified
report assembly. The desktop command `scan_project_security` and CLI
`security scan <workspace>` both canonicalize the project root, collect files
(5,000 files, 1 MiB each, depth 12, skipping symlinks and ignored dependency or
build directories, including `.git`, `.hg`, `.svn`, `node_modules`, `target`,
`dist`, `build`, `vendor`, `.next`, and `.cache`), run the built-in scanner, run
`scan_security_extensions` off the desktop UI thread (in `spawn_blocking` for
the desktop), and assemble the report. The CLI resolves the workspace through a
reachable engine first and falls back to local Core storage, reusing the shared
scan orchestration and local plugin/trust stores.

Each installed active-version plugin with a security contribution (or raw
manifest requesting security capabilities) is evaluated as an independent
source; inactive rollback versions are not scan sources. Valid packages are
checked for enabled state, saved-grant consistency, all four granted security
capabilities, publisher trust for execution, and then invoked in a scan-mode
worker. Missing grants report `not-granted`, disabled versions report
`disabled`, and package/validation/trust/worker failures report `failed`;
non-active valid packages report `skipped`. Findings are validated in both the
worker and parent, attributed to the extension rule metadata and source, and
deduplicated by fingerprint across sources. The report caps findings at 500,
flags truncation when a file, built-in, worker, or finding bound was hit, and
lists rules only for built-in and sources that actually `ran`. Extension failures
never fail the whole scan. Scan audit events record only the action `scan`,
outcome `success` or `failed`, and a bounded error detail; scan payloads, file
contents, and findings are not written to the audit log. The desktop UI treats
failed, skipped, or truncated sources as a partial coverage gap, while disabled
and not-granted sources are shown as opt-outs.

Runtime tests use in-process WAT components that cross the real host import and
WASI linking boundary. They cover denied and failed capability calls with audit
events, timed-out and panicking host handlers, malformed capability payloads and
invalid request and response shapes, fuel exhaustion, memory reservation and growth
beyond 32 MiB, oversized output, guest traps, missing and malformed exports,
empty filesystem preopens, blocked TCP socket creation, the 64-call quota with
a non-default router limit, and the guest wall-clock timeout. A separate
re-executed scripted-worker test covers parent kill and reap on timeout,
malformed, oversized, and extra output, callback failure, abnormal exit,
notification forwarding, and request serialization. The CLI end-to-end test
runs real compiled guests through the worker process, including notification
forwarding, the XSS security extension scan, and worker-mode dispatch. The
isolated security worker tests and crate tests cover scan-mode context, guarded
file reads, finding/rule/file validation, scan limits, and per-source report
statuses. These fixtures demonstrate the configured controls; they are not an
external security review or a substitute for one.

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
for rollback, local signature status, local publisher trust state, trusted
publisher roots with active/rotated/revoked key summaries, and recent audit
events. Publisher trust is managed through the CLI commands above; the desktop
reads the same local trust store. Export writes the selected audit records as
JSON Lines.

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
cargo run -p developaa-daemon --bin developaa -- plugin publisher-trust trust-root \
  dev.example.publisher --key-id ed25519:<16-hex-key-id> --public-key <64-hex-public-key>
cargo run -p developaa-daemon --bin developaa -- plugin publisher-trust list
cargo run -p developaa-daemon --bin developaa -- plugin install example-signed.dap --yes
cargo run -p developaa-daemon --bin developaa -- plugin audit --limit 50
node scripts/build-internal-plugins.mjs
node tests/plugin-cli-e2e.mjs
```

The internal plugins exercise project and diagnostic reads, Git status,
notifications, host-rendered panel/command contributions, and the five XSS
security rules over bounded scan file reads. The local end-to-end check covers
package validation, key generation, signing, verified signed install, execution,
enable/disable, update, grant preservation across updates, local signer pinning,
mismatch rejection, explicit signer replacement, rollback, audit export,
uninstall, building, installing, running, and removing a newly scaffolded
plugin, explicit local publisher root trust, publisher mismatch and
untrusted-package rejection, dual-signed rotation and signed revocation record
creation and import, revoked-key rejection for run and update, malformed
trust-store fail-closed behavior, trust audit events, and security scan
findings/audit output (including disabled and missing-grant source statuses).

## External preview gates

Before third-party preview, Developaa still needs:

- a public publisher identity and registry verification service, trusted
  distribution of publisher roots, and marketplace signer policy separate from
  the explicit local publisher trust store and local per-plugin signer pin;
- tamper-resistant or externally retained audit history beyond the local
  rotating JSONL file;
- broader coverage of WASI interfaces and host handler failures beyond the
  tested error, panic, timeout, and per-invocation call-quota paths (capability
  request and response shapes are validated against the v1 schemas);
- an OS-level sandbox if isolation from the host user's filesystem and network
  reachability is required beyond the current same-user worker process
  containment;
- cross-platform hosted CI, a published SDK/schema reference, and an external
  security review;
- a preview with developers who are not contributors to this repository.

Marketplace work is explicitly gated on passing the external Developer Preview
and is not underway.
