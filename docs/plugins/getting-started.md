# Getting started with a Developaa plugin

This walkthrough creates a Rust WebAssembly component, packages it as a `.dap`
file, signs it with a local developer key, installs it, and runs it through the
same host boundary used by the desktop app. The commands use the locally built
`developaa` CLI; there is no published CLI package yet.

## Prerequisites

| Tool | Requirement |
| --- | --- |
| Rust | 1.97 or newer |
| Cargo target | `wasm32-wasip2` |
| Developaa CLI | Built from this repository |

```sh
rustup target add wasm32-wasip2
cargo build -p developaa-daemon --bin developaa
```

Use `target/debug/developaa` (or `target\debug\developaa.exe` on Windows) in the
examples below. The CLI commands need the Developaa data directory only when
they run a plugin or inspect audit state. The default plugin store is
`<data-dir>/plugins`; `--data-dir` and `--plugin-store` override both paths.

## 1. Scaffold a project

Plugin IDs use reverse-DNS form: lower-case segments separated by `.` or `-`.
The destination must not already exist.

```sh
developaa plugin new dev.example.hello "Hello Plugin" ../hello-plugin \
  --publisher "Your Name"
```

The generated project contains:

| Path | Purpose |
| --- | --- |
| `Cargo.toml` | Builds a `cdylib` for `wasm32-wasip2` |
| `src/lib.rs` | Implements the exported `run` function |
| `sdk/` | Small guest SDK source bundled so the template builds without a registry release |
| `wit/plugin.wit` | Host import and plugin export contract |
| `package/manifest.json` | Source manifest used by `plugin build` and `plugin pack` |
| `package/plugin.wasm` | Created by `plugin build` |
| `dist/` | Created by `plugin build` for the `.dap` output |

The publisher string is a display label, not a verified identity. Pass the
optional `--publisher-id dev.example.publisher` to record a stable reverse-DNS
`publisherId` used only for matching an explicitly configured local publisher
trust store.

## 2. Implement the plugin

The component exports one function:

```wit
world plugin {
  import host;
  export run: func() -> string;
}
```

`run` returns a string. Return JSON when the caller needs structured output.
Errors from host calls are returned as `Err(string)`; convert them into a JSON
object if the caller should display them.

The generated `src/lib.rs` shows the SDK helper:

```rust
use developaa_plugin_sdk::call_json;
use serde_json::json;

wit_bindgen::generate!({
    path: "wit",
    world: "plugin",
});

struct Plugin;

impl Guest for Plugin {
    fn run() -> String {
        match call_json(
            developaa::plugin::host::call,
            "workspace.projects.read",
            &json!({}),
        ) {
            Ok(projects) => json!({
                "projectCount": projects.as_array().map_or(0, Vec::len),
            })
            .to_string(),
            Err(error) => json!({ "error": error }).to_string(),
        }
    }
}

export!(Plugin);
```

There is no plugin logging API or argument channel in v1. `run` cannot receive a
command ID, so every declared command button invokes the same entrypoint. The
host records lifecycle events and capability denials in its own audit log; a
plugin cannot read that log.

## 3. Build the package

```sh
developaa plugin build ../hello-plugin
```

`plugin build` runs:

```sh
cargo build --release --target wasm32-wasip2
```

and then copies the component into `package/plugin.wasm` and writes
`dist/<id-with-dashes>-<version>.dap`. Use `--output` to choose another package
path. Use `plugin pack` when you already have a built component or additional
declared static assets:

```sh
developaa plugin pack ../hello-plugin/package ../hello-plugin/dist/custom.dap
```

`pack` recalculates every SHA-256 hash in the output manifest. The source
manifest keeps its placeholder values; always pack after changing files. Output
paths are never overwritten.

`pack` and the packaging step of `build` are deterministic: `manifest.json` is
written first as canonical pretty-printed JSON, declared payload files follow in
sorted path order, and every ZIP entry uses Deflated level 6, a fixed
1980-01-01 00:00:00 timestamp, and Unix mode `0644`. Source file modification
times, directory iteration order, and undeclared source files do not affect the
result. Packing the same declared contents and manifest twice with the same
Developaa release produces byte-identical packages; the Cargo-produced component
bytes still determine the entrypoint content.

## 4. Validate before installing

```sh
developaa plugin validate \
  ../hello-plugin/dist/dev-example-hello-0.1.0.dap
```

Validation prints the parsed manifest and signature status. It checks the ZIP
structure, manifest, entrypoint, declared files, hashes, path traversal,
duplicate paths, symlinks, package and unpacked size limits, and the optional
local signature. A package with a hash mismatch or an unsupported capability is
rejected before install.

## 5. Create a local signing key

```sh
developaa plugin keygen ../hello-plugin/developer.key
```

The generated developer key file contains the `keyId` (derived from the 32-byte
Ed25519 public key) and the public key; use those values with
`plugin publisher-trust trust-root` when you deliberately want to trust that
publisher root. The key is an unencrypted Ed25519 private key. Keep it out of
source control and back it up. The key ID is derived from the public key.
Signing proves possession of this key and integrity of the manifest and declared
hashes; it does not prove publisher identity. Optional explicit local publisher
trust is separate from local signing and is described in section 9.

Sign the package as a new archive:

```sh
developaa plugin sign \
  ../hello-plugin/dist/dev-example-hello-0.1.0.dap \
  --key ../hello-plugin/developer.key \
  --output ../hello-plugin/dist/dev-example-hello-0.1.0-signed.dap
```

Signing does not overwrite the unsigned archive. Re-sign after every pack or
manifest change because the signature covers the parsed manifest and file
hashes, not the ZIP container bytes. The signed archive is rewritten in the same
canonical order and fixed ZIP metadata as packaging, with `signature.json`
appended last; `signedAt` records the signing time, so re-signing changes the
signed archive bytes and signature. The first signed install records this key
as the plugin's local pinned signer; keep the key file for future updates.

## 6. Install

Review and approve the requested capabilities:

```sh
developaa plugin install \
  ../hello-plugin/dist/dev-example-hello-0.1.0-signed.dap
```

The CLI prints the manifest, signature status, and capability reasons, then
asks for confirmation. `--yes` approves every capability declared by the
package, so use it only after reviewing the package. The desktop Extensions view
lets you select capabilities individually.

The first version of a plugin may be installed unsigned, with a warning.
Installing any later version requires a signed package. Install records the
grants per installed version and makes that version active. If the package is
signed and the plugin has no pinned signer yet, install pins the package's
`keyId` and public key for the plugin ID. While pinned, installing or updating
with a different key or an unsigned package fails with a signer-mismatch error.

## 7. Run, disable, and enable

```sh
developaa plugin run dev.example.hello
```

Without a version, `run` uses the active version. Pass one explicitly to run
another installed version:

```sh
developaa plugin run dev.example.hello 0.1.0
```

The command prints the string returned by `run`. A denied capability is reported
as an error from the host call and is appended to the audit log as `denied`.
Plugin traps, fuel exhaustion, memory limits, malformed exports, and timeouts are
reported as invocation failures and audited as `failed`.

```sh
developaa plugin disable dev.example.hello 0.1.0
developaa plugin enable dev.example.hello 0.1.0
```

Disabling keeps the package and grants. Running a disabled version fails and is
audited.

## 8. Update and roll back

Build, sign, and install a newer version with `plugin update`:

```sh
developaa plugin update path/to/plugin-0.2.0-signed.dap
```

Updates require a signed package whose SemVer version is strictly newer than the
active version. The package must also be signed by the plugin ID's local pinned
signer; a different key or an unsigned package fails with a signer-mismatch
error. Grants for capabilities still requested by the new manifest are
preserved. Newly requested capabilities are listed separately and require
approval. Capabilities that were requested before but declined remain declined;
they are not silently granted by an update.

If you intentionally replace a developer key, generate and sign the new package
with the new key, then pin that signer explicitly before updating:

```sh
developaa plugin trust-signer \
  ../hello-plugin/dist/dev-example-hello-0.2.0-signed.dap
developaa plugin update \
  ../hello-plugin/dist/dev-example-hello-0.2.0-signed.dap
```

`plugin trust-signer` validates the package and updates only the local signer
pin for its plugin ID; it does not install anything, change grants, or verify
publisher identity. Previously installed versions remain rollback targets, and
the desktop Extensions view reports signer mismatches without changing the pin.
The last uninstall clears the pin. Run `plugin trust-signer` only for a key and
package you intend to trust.

Rollback activates an already installed version and keeps the other versions:

```sh
developaa plugin rollback dev.example.hello --to 0.1.0
```

Without `--to`, rollback selects the newest installed version that is not active.
An update failure leaves the previous active version usable. Rollback is not a
download: only versions already present in the local store can be activated.

## 9. Optional local publisher trust

A package may declare `publisherId`. To make install and update require that
identifier to match a key you explicitly trust, configure the separate local
trust store:

```sh
developaa plugin publisher-trust trust-root dev.example.publisher \
  --key-id ed25519:<16-hex-key-id> \
  --public-key <64-hex-public-key>
developaa plugin publisher-trust list
```

The trust store defaults to `<data-dir>/publisher-trust.json`; pass the global
`--publisher-trust-store <FILE>` option to use another file. It is separate
from the plugin store and from the local signer pin. Replacing an existing root
requires `--replace`.

To rotate a publisher key, create an offline dual-signed record from the old and
new developer keys, then import it after reviewing both keys:

```sh
developaa plugin publisher-trust rotate dev.example.publisher \
  --previous-key old.key --next-key new.key --output rotation.json
developaa plugin publisher-trust import rotation.json
```

To revoke a key, create and import a signed revocation record:

```sh
developaa plugin publisher-trust revoke dev.example.publisher \
  --signer-key new.key \
  --revoked-key-id ed25519:<16-hex-key-id> \
  --revoked-public-key <64-hex-public-key> \
  --reason "key compromise" --output revocation.json
developaa plugin publisher-trust import revocation.json
```

Creating records does not change local trust; `import` verifies them offline and
updates only the local trust store. Keeping a publisher's rotation and revocation
records current is a manual local responsibility; there is no network, registry,
or public publisher verification. Once the publisher is trusted, install/update
accept only its current active key with the matching `publisherId` (`verified`),
reject unrelated or unsigned packages declaring that publisher (`untrusted`),
publisher-ID mismatches (`mismatch`), rotated predecessor keys on new installs or
updates (`rotated`), and revoked keys (`revoked`). A rotated predecessor already
installed may still run or be restored by rollback. Packages with no matching
local publisher policy remain `unverified` and keep the local side-loading rules.
A malformed trust store fails closed.

Local publisher trust and the local signer pin are separate decisions. A
rotation or imported revocation record does not change the pin; if a plugin ID
already has a pin, replacing it still requires `plugin trust-signer` on the
package signed by the new key. `plugin publisher-trust remove <publisher-id>`
removes the local entry and its records.

## 10. Inspect the audit log and uninstall

```sh
developaa plugin audit --limit 50
developaa plugin audit --limit 50 --export plugin-audit.jsonl
developaa plugin list
developaa plugin uninstall dev.example.hello 0.1.0
```

The audit log is local JSON Lines in `<plugin-store>/.state/audit.log`. It records
installs, updates, rollbacks, enable/disable, uninstalls, signer pin changes
(`trust-signer`), local publisher trust changes and imports, run outcomes, and
capability denials/failures. It rotates at
1 MiB and is not tamper-resistant external evidence. Uninstall removes the
selected version and its grants; removing the last installed version of a
plugin also clears its local signer pin. Uninstall does not remove the plugin's
source project or your signing key.

## 11. Use the desktop Extensions view

Open **Extensions** in the desktop app. The view supports local packages only:

1. Choose a `.dap` file to inspect its manifest, signature status, and local
   publisher trust status (`verified`, `unverified`, `untrusted`, `rotated`,
   `revoked`, or `mismatch`).
2. Review each requested capability. A local signature warning is shown; do not
   treat a local signature or local publisher trust entry as independent review
   or public publisher verification.
3. Install with only the capabilities you approve.
4. Run the active version, enable or disable it, make another installed version
   active, uninstall a version, or export recent audit events. The Extensions
   view also lists locally trusted publisher roots with active, rotated, and
   revoked key summaries; manage those entries with the CLI commands above.

When you inspect an update, capabilities granted to the active version are
preselected if the new manifest still requests them. New or previously declined
capabilities start unchecked. Panels show the latest `run` output as text, and
declared commands are labels for invoking that same `run` function.

A security extension also declares a `security.rules` catalog and requests all
four high-risk `security.*` capabilities. Normal `run` remains a bounded
metadata plugin call; the security capabilities are exercised only by a local
security scan from the desktop Security view/project Security tab or
`developaa security scan <workspace>`. Scan findings are attributed to the
extension's declared rules and combined with the built-in scanner. Missing
grants or a disabled active version are reported as opt-outs; extension failures
and truncation mark the report as partial. See the
[capability reference](capability-reference.md#security-scan-capabilities) for
the exact shapes and limits, and
[testing and debugging](testing-and-debugging.md#security-scan-debugging) for a
runnable scan check.

## Next steps

- [Manifest reference](manifest-reference.md)
- [Capability reference](capability-reference.md)
- [Versioning and compatibility](versioning-and-compatibility.md)
- [Testing and debugging](testing-and-debugging.md)
