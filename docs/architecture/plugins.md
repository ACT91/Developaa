# Plugin platform

Developaa includes a local plugin host for Rust WebAssembly components. The
host, local package installer, capability permission checks, CLI, desktop
lifecycle UI, local Ed25519 package signatures, active-version rollback, local
audit log, and two internal plugins are implemented. External distribution is
not ready: trusted publisher identity, adversarial runtime fixtures, an external
security review, and an external Developer Preview remain open.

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
hash mismatches.

Hashes verify file integrity. A local Ed25519 signature binds the manifest and
declared hashes to a developer key, and the host verifies it before install.
This proves integrity of the manifest and declared files plus possession of the
self-asserted local key. It does not prove publisher identity or signer
continuity across versions. The first version of a plugin may be
side-loaded unsigned with a distinct warning; installing another version
requires a local signature. Marketplace publisher verification does not exist.

## Runtime and host boundary

Components run with Wasmtime and WASI Preview 2. The host configures:

- default fuel budget of 10 million instructions;
- 32 MiB guest memory limit, with bounded component instances and tables;
- 1 MiB maximum capability request and response;
- no filesystem preopens, inherited standard streams, environment variables,
  arguments, TCP, or UDP;
- no direct core, storage, Tauri, source-viewer, or IPC-token access.

Plugins call `developaa:plugin/host@1.0.0.call` with a capability ID and JSON
payload. The router checks the persisted grant on each call and invokes only a
registered host handler. Denied calls and handler failures are appended to the
local audit log. Current capability IDs are:

- `workspace.projects.read`
- `diagnostics.read`
- `git.status.read`
- `notifications.create`
- `ui.panel`
- `ui.command`

Components execute inside the app process. Fuel and memory limits constrain the
guest, but do not provide process-level isolation or protect against Wasmtime or
host-handler vulnerabilities. There is no wall-clock cancellation contract.
The platform has not received an external security review.

## Permissions and UI

At install, the desktop shows the manifest's requested capabilities, package
signature status, and stores the user grants per installed plugin version.
Unapproved calls are denied. Panels and commands are declarative manifest
entries rendered by the host; plugins cannot inject code into the desktop
webview. The host displays plugin output as data.

The Extensions view also shows the active version, installed versions available
for rollback, local signature status, and recent audit events. Export writes the
selected audit records as JSON Lines.

## Local workflow

The desktop Extensions view and the `developaa plugin` CLI support local
install, list, run, enable, disable, update, rollback, audit inspection/export,
and uninstall. The CLI also creates developer keys, signs packages, scaffolds,
builds, packs, and validates a Rust plugin. The scaffold bundles the small Rust
guest SDK source so it builds without a public registry release.

```sh
cargo run -p developaa-daemon --bin developaa -- plugin --help
cargo run -p developaa-daemon --bin developaa -- plugin keygen developer.key
cargo run -p developaa-daemon --bin developaa -- plugin sign \
  example.dap --key developer.key --output example-signed.dap
cargo run -p developaa-daemon --bin developaa -- plugin install example-signed.dap --yes
cargo run -p developaa-daemon --bin developaa -- plugin audit --limit 50
node scripts/build-internal-plugins.mjs
node tests/plugin-cli-e2e.mjs
```

The internal plugins exercise project and diagnostic reads, Git status,
notifications, and host-rendered panel/command contributions. The local
end-to-end check covers package validation, key generation, signing, verified
signed install, execution, enable/disable, update, rollback, audit export,
uninstall, and building, installing, running, and removing a newly scaffolded
plugin.

## External preview gates

Before third-party preview, Developaa still needs:

- a trusted publisher-key flow separate from self-asserted local developer
  keys, including rotation, revocation, and signer display policy;
- tamper-resistant or externally retained audit history beyond the local
  rotating JSONL file;
- tests for denied calls from real components, dynamic memory exhaustion, and
  blocked filesystem/network access;
- per-capability payload validation and host-handler failure coverage;
- cross-platform hosted CI, a published SDK/schema reference, and an external
  security review;
- a preview with developers who are not contributors to this repository.

Marketplace work is explicitly gated on passing the external Developer Preview
and is not underway.
