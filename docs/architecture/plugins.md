# Plugin platform

Developaa includes a local plugin host for Rust WebAssembly components. The
host, local package installer, capability permission checks, CLI, desktop
lifecycle UI, and two internal plugins are implemented. External distribution
is not ready: plugin package signing, publisher verification, update/rollback,
lifecycle audit logs, adversarial runtime coverage, and an external security
review remain open.

The binding decisions are in [plugin ADRs](plugin-adrs.md). The public contracts
for this implementation are the [manifest schema](../../schemas/plugins/manifest-v1.schema.json)
and [capability schema](../../schemas/plugins/capability-v1.schema.json).

## Package and validation

A `.dap` package is a ZIP containing `manifest.json`, one WASM component
entrypoint, and optional declared static assets. The manifest includes a reverse
DNS ID, SemVer version, API version, requested capability IDs, and SHA-256 file
hashes. The validator rejects malformed manifests, unsupported capabilities,
undeclared files, path traversal, duplicate paths, symlinks, excessive package
size, and hash mismatches.

Hashes verify file integrity. They do not prove who published a package.
Packages are currently unsigned and carry no verified publisher identity.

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
registered host handler. Current capability IDs are:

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

At install, the desktop shows the manifest's requested capabilities and stores
the user grants per installed plugin version. Unapproved calls are denied.
Panels and commands are declarative manifest entries rendered by the host;
plugins cannot inject code into the desktop webview. The host displays plugin
output as data.

## Local workflow

The desktop Extensions view and the `developaa plugin` CLI support local
install, list, run, enable, disable, and uninstall. The CLI also scaffolds,
builds, packs, and validates a Rust plugin. The scaffold bundles the small Rust
guest SDK source so it builds without a public registry release.

```sh
cargo run -p developaa-daemon --bin developaa -- plugin --help
node scripts/build-internal-plugins.mjs
node tests/plugin-cli-e2e.mjs
```

The internal plugins exercise project and diagnostic reads, Git status,
notifications, and host-rendered panel/command contributions. The local
end-to-end check covers package validation, install, enable/disable, execution,
listing, uninstall, and building a newly scaffolded plugin.

## External preview gates

Before third-party preview, Developaa still needs:

- signed plugin packages and a trusted publisher-key flow;
- lifecycle audit history and update/rollback support;
- tests for denied calls from real components, fuel/memory exhaustion, and
  blocked filesystem/network access;
- per-capability payload validation and host-handler failure coverage;
- cross-platform hosted CI, a published SDK/schema reference, and an external
  security review;
- a preview with developers who are not contributors to this repository.

Marketplace work is explicitly gated on passing the external Developer Preview
and is not underway.
