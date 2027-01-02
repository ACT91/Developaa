# Developaa plugin developer guide

Developaa plugins are WebAssembly components that run inside a local Developaa
host worker process. They receive project data only through explicitly granted
capabilities. The guest has no ambient filesystem, environment, process,
network, or Tauri access.

This guide covers the local Developer Preview tooling that ships in this
repository. The plugin SDK and CLI are not published to a public registry, and
the external Developer Preview has not run yet. A developer can build and test a
plugin from this checkout, but there is no marketplace or publisher-verified
distribution channel.

## Status and trust boundary

Implemented locally:

- Rust guest SDK source, project template, and `developaa plugin` CLI;
- `.dap` package validation, deterministic package archives, SHA-256 file
  integrity, local Ed25519 signing, and local per-plugin signer pinning with
  explicit `plugin trust-signer` replacement;
- a separate local publisher trust store for optional manifest `publisherId`
  values: explicit local publisher root trust, offline dual-signed key-rotation
  records, signed key-revocation records, fail-closed verification, and
  trust-state display in the CLI and desktop;
- per-capability grants, update/rollback, enable/disable, uninstall, and a local
  audit log;
- a Wasmtime/WASI Preview 2 host with fuel, memory, payload, guest
  wall-clock limits, a 64-call per-invocation host-call quota, and a
  two-second per-call host-handler deadline, run inside a re-executed worker
  process per CLI/desktop invocation with bounded JSON/NDJSON protocol events
  and a 30-second parent hard deadline that kills and waits for the worker;
- v1 request and response schema validation: invalid response shapes become
  audited failures, and `git.status.read` responses exclude
  `changedFileDetails` and `recentCommits`;
- a security rule contribution and four high-risk `security.*` capabilities for
  explicit local scans: the host passes only a bounded scan file list and
  bounded reads of listed files to a granted extension worker, validates and
  attributes its findings, and merges them with the built-in scanner into one
  shared desktop/CLI report with per-source coverage status;
- CLI and desktop Extensions views over the same local plugin store, plus the
  desktop Security view/project Security tab and `developaa security scan`.

Not implemented:

- a public crate or npm package for the SDK;
- public publisher identity or registry verification, public publisher-key
  distribution, and marketplace signer policy (the local publisher trust store
  is explicit local state, not a registry);
- a hosted registry, marketplace, install links, update checks, or ratings
  (the local package store, signing, and trust tooling are not a registry);
- an OS-level sandbox beyond same-user worker-process containment, individual
  cancellation of a timed-out handler inside a live process, or an external
  security review;
- scoped plugin storage, host-mediated HTTP, process execution, or a plugin
  logging API.

A local signature proves that the package manifest and declared file hashes were
signed by a key in the package. It does not prove who the publisher is, and any
key can sign any publisher string. After the first signed install, the plugin ID
is pinned locally to that key; installs and updates from another key fail until
you explicitly run `plugin trust-signer` with a signed package. The pin is local
mutable state, not a trusted publisher identity or revocation list.

Independently, a package may declare an optional reverse-DNS `publisherId`.
`plugin publisher-trust trust-root` records an explicitly trusted local
publisher root key in a separate `publisher-trust.json` store, separate from the
plugin store and signer pin. Offline `rotate` and `revoke` records are
dual-signed or signed with publisher keys, verified on `import`, and evaluated
locally to `verified`, `unverified`, `untrusted`, `rotated`, `revoked`, or
`mismatch`. Packages from a locally trusted publisher must match its current
active key and declared publisher ID for install/update; revoked/mismatched keys
are rejected, while rotated predecessor keys only remain runnable/rollbackable
for already-installed packages. Local trust state fails closed when malformed and
is never public publisher verification, independent review, or marketplace
policy. Treat packages as untrusted local code and grant only capabilities you
understand.

## Quick start

From the repository root, build the CLI:

```sh
cargo build -p developaa-daemon --bin developaa
rustup target add wasm32-wasip2
```

Create, build, validate, sign, and run a plugin:

```sh
developaa plugin new dev.example.hello "Hello Plugin" ../hello-plugin --publisher "Your Name"
developaa plugin build ../hello-plugin
developaa plugin validate ../hello-plugin/dist/dev-example-hello-0.1.0.dap
developaa plugin keygen ../hello-plugin/developer.key
developaa plugin sign \
  ../hello-plugin/dist/dev-example-hello-0.1.0.dap \
  --key ../hello-plugin/developer.key \
  --output ../hello-plugin/dist/dev-example-hello-0.1.0-signed.dap
developaa plugin install ../hello-plugin/dist/dev-example-hello-0.1.0-signed.dap
developaa plugin run dev.example.hello
```

The first signed install pins that developer key for the plugin ID. Updating
with a different key fails until you deliberately replace the pin with
`developaa plugin trust-signer <signed-package>`.

On Windows, use `.\target\debug\developaa.exe` for `developaa`, or add the
binary to `PATH`. The exact output name follows the plugin ID and version.

## Documentation map

| Guide | Contents |
| --- | --- |
| [Getting started](getting-started.md) | Scaffold, build, validate, sign, install, run, update, roll back, uninstall, and use the desktop view |
| [Manifest reference](manifest-reference.md) | Package layout, every manifest field, UI contributions, signatures, and size limits |
| [Capability reference](capability-reference.md) | Permission risk guidance, request and response shapes, UI behavior, and error semantics |
| [Versioning and compatibility](versioning-and-compatibility.md) | SemVer, API versions, deprecation policy, and migration rules |
| [Testing and debugging](testing-and-debugging.md) | Local test loops, audit inspection, common failures, and repository checks |

The implementation boundary is described in
[Plugin architecture](../architecture/plugins.md) and
[plugin decisions](../architecture/plugin-adrs.md). The machine-readable
contracts are the [manifest schema](../../schemas/plugins/manifest-v1.schema.json),
[capability schema](../../schemas/plugins/capability-v1.schema.json),
[signature schema](../../schemas/plugins/signature-v1.schema.json), and
[publisher trust schema](../../schemas/plugins/publisher-trust-v1.schema.json).

## What a plugin can do today

A plugin exports one `run` function. It may request these capabilities:

| Capability | Access |
| --- | --- |
| `workspace.projects.read` | Registered project summaries |
| `diagnostics.read` | Current diagnostics for registered projects |
| `git.status.read` | Git status for registered projects |
| `notifications.create` | Local desktop notification events and CLI output (bounded by the host call quota) |
| `ui.panel` | Declare host-rendered panels that display `run` output |
| `ui.command` | Declare host-rendered buttons that invoke `run` |
| `security.scan.context` | High risk; confirm scan mode and receive workspace ID/name during an explicit scan (returns `active: false` in normal `run`) |
| `security.files.list` | High risk; read the host-collected bounded scan file list during a scan |
| `security.file.read` | High risk; read bounded UTF-8 text from listed scan files during a scan |
| `security.findings.report` | High risk; report validated findings into the unified scan report |

The four security capabilities require a manifest `security.rules` contribution
and all four capability requests; in scan mode only those capabilities are
registered and granted. Outside scan mode they are unavailable except for the
inactive `security.scan.context` response. Security extension source text is
sent only to that extension's isolated worker, and findings include only
bounded message/evidence text plus host-attributed rule metadata, not the
matched file contents.

A plugin cannot receive arguments, keep background timers, open a network
connection, read an arbitrary file or the desktop source viewer, execute a
process, or write to the Developaa database. Every capability call is checked
against the manifest and the saved grant at call time. The host validates v1
requests and successful handler responses against
[`capability-v1.schema.json`](../../schemas/plugins/capability-v1.schema.json)
(`hostCallPayloads` and `hostCallResponses`): read capabilities require `{}`,
`notifications.create` requires only bounded `title` and `message` strings, and
`ui.panel`/`ui.command` are manifest contributions that cannot be host-called.
Responses with missing required or unexpected fields fail and are audited;
`git.status.read` omits changed-file status details and commit history. Each
normal `run` invocation can make at most 64 host capability calls by default;
scan mode allows `min(files * 2 + 256, 20000)` calls, 100 million fuel, a
30-second guest timeout, and a 60-second worker deadline. Extra calls fail
before handler dispatch, and only the first excess call is audited. Security
scan files are bounded to 5,000 files, 1 MiB per file, depth 12, and 500
findings in the unified report; inactive rollback versions are not scan
sources. See the [capability reference](capability-reference.md) for exact
security request/response shapes and the [testing guide](testing-and-debugging.md#security-scan-debugging)
for scan commands.

## Release gates

The plugin platform is not ready for third-party distribution until it has:

- a public publisher identity and key-distribution service, plus registry and
  marketplace signer policy (explicit local publisher roots, rotation, and
  revocation exist only as local trust state);
- an external security review;
- an OS-level sandbox if isolation from the host user's filesystem and network
  reachability is required beyond same-user worker process containment;
- hosted cross-platform CI and signed installers;
- an external Developer Preview with developers who are not contributors.

Marketplace work is deliberately gated on those items and has not started.
