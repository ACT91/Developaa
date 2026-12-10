# Plugin platform decisions

Status: Accepted for the local v1 implementation. The runtime, package
validator, permission router, local lifecycle, CLI, and desktop UI exist. This
record describes the shipped boundary and the remaining gates; it is not a
security certification.

## ADR-001: WASM-only plugin runtime

Plugins execute as WebAssembly components using WASI Preview 2 and Wasmtime.
Native plugin binaries and arbitrary host-process execution are out of scope.
The host applies a default 10-million fuel budget, a 32 MiB memory cap, bounded
instance/table counts, and bounded input/output.

The WASI context has no filesystem preopens, inherited standard streams,
environment variables, arguments, TCP, or UDP access. Developaa data is exposed
only through registered host capabilities. Components run in the application
process, so this is not process-level isolation. Fuel and memory limits do not
protect against Wasmtime vulnerabilities or bugs in host handlers. Wall-clock
cancellation and external security review remain open gates.

## ADR-002: Local package format

A `.dap` ZIP contains `manifest.json`, the declared WASM entry point, and
optional declared static assets. Validation rejects traversal, duplicate paths,
symlinks, oversized packages, undeclared files, and file hash mismatches. Local
installation requires no registry. Package signatures are not implemented.

## ADR-003: Manifest and capability versions

The manifest is defined by
[`manifest-v1.schema.json`](../../schemas/plugins/manifest-v1.schema.json);
capability requests and UI contributions are defined by
[`capability-v1.schema.json`](../../schemas/plugins/capability-v1.schema.json).
`apiVersion` is the Developaa capability API major version. Plugin IDs use a
reverse-DNS form and versions use SemVer. Unknown fields and unsupported
capabilities fail validation. The runtime currently accepts a defined subset
of v1 capabilities, based on registered host handlers.

## ADR-004: Capability router

Plugins call `developaa:plugin/host@1.0.0.call` with a capability ID and JSON
payload. The router checks the installed grant, parses JSON, enforces 1 MiB
request/response limits, and dispatches to a registered host handler. Plugins
receive no Rust references or direct application-state access. Denied and
unknown capabilities return errors.

The current router does not validate operation-specific payload schemas, add a
wall-clock deadline, or record capability calls in an audit log. Those controls
are required before external distribution. The implemented v1 capability IDs
are listed in the capability schema.

## ADR-005: Permissions and local lifecycle

The install UI displays requested capabilities and persists the grants chosen by
the user. Grants are scoped to an installed plugin version and checked on every
host call. Local install, list, enable, disable, run, and uninstall are
implemented. Uninstall removes the package and its grants.

Update, rollback, plugin-owned data management, lifecycle audit records, and
call-rate limits are not implemented. Runtime fuel, memory, instance/table,
and payload limits are enforced.

## ADR-006: Signing and publisher trust

Plugin packages are currently unsigned. SHA-256 file hashes detect content
changes but do not authenticate a publisher. Signing format, trusted-key
distribution, signer display, rotation, and revocation must be implemented
before signed plugin packages or an external Developer Preview.

## ADR-007: UI contributions

Plugins can declare bounded panel and command metadata in the manifest. The
desktop renders contributions through host-owned UI; plugins cannot inject
JavaScript, HTML, CSS, or React components into the webview. Returned plugin
output is displayed as data. Accessibility and UI lifecycle behavior still
need external usability review.

## External preview security gate

Current coverage includes package path/hash validation, grant checks, payload
limits, schema smoke checks, and an end-to-end local install/run/disable/enable/
uninstall path. Before an external preview, add adversarial component fixtures
for denied calls, fuel exhaustion, memory exhaustion, unavailable WASI file and
network access, malformed payloads, and host-handler failures. Add package
signature verification and rollback tests, then complete an external security
review.
