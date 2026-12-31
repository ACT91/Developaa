# Plugin manifest and package reference

This page describes the shipped v1 manifest, `.dap` package layout, UI
contributions, signature record, local signer pin, local publisher trust store,
and validation limits. JSON Schemas are the machine-readable source of truth:

- [manifest-v1.schema.json](../../schemas/plugins/manifest-v1.schema.json)
- [capability-v1.schema.json](../../schemas/plugins/capability-v1.schema.json)
- [signature-v1.schema.json](../../schemas/plugins/signature-v1.schema.json)
- [publisher-trust-v1.schema.json](../../schemas/plugins/publisher-trust-v1.schema.json)

The host rejects unknown fields. A manifest that validates against the JSON
Schema can still fail host validation if it names an unsupported capability, an
unsafe path, a duplicate UI ID, or a file that is not present in the package.

## Package layout

A `.dap` file is a ZIP archive. It contains:

| Entry | Required | Notes |
| --- | --- | --- |
| `manifest.json` | yes | UTF-8 JSON, at most 256 KiB |
| Entrypoint, normally `plugin.wasm` | yes | Must be listed in `files`; at most 16 MiB |
| Other files declared in `files` | no | Static assets; at most 64 MiB unpacked in total |
| `signature.json` | no | Present in locally signed packages |
| `permissions.json` | no | Reserved for the installed store; must not be packaged |

Every non-directory entry other than `manifest.json` and `signature.json` must be
declared in `files`. `permissions.json`, `signature.json`, and `manifest.json`
are reserved names and cannot be declared as payload files. Directory entries are
ignored. Symlinks, duplicate paths, path traversal, backslashes, empty path
segments, and undeclared files are rejected.

The default package size limit is 20 MiB for the archive and 64 MiB for unpacked
content. A package can contain at most 256 ZIP entries and 255 declared files.

## Deterministic packaging

`plugin pack` and the packaging step of `plugin build` write reproducible
archives:

- `manifest.json` comes first as pretty-printed JSON in fixed field order.
  `files` is re-serialized in sorted path order with recalculated lower-case
  SHA-256 hashes; capability and UI array order from the source manifest is
  preserved, and absent optional fields are omitted.
- Declared payload files follow in sorted archive-path order. Undeclared source
  files are ignored; symlinks and non-regular entries are rejected.
- Every ZIP entry uses Deflated compression at level 6, the fixed DOS timestamp
  1980-01-01 00:00:00, and Unix regular-file mode `0644`, with no extra fields
  or comments.
- The archive is staged beside the output, validated, and then linked to the
  requested path; an existing output is never overwritten.

Packaging the same declared file contents and manifest with the same Developaa
release produces byte-identical `.dap` files on Windows, macOS, and Linux,
independent of source file modification times, directory creation order, or
undeclared files. `plugin build` still depends on the Cargo-produced entrypoint
bytes: if compilation emits a different component, the package content and
hashes differ. Archive bytes are not covered by package signatures, so packaging
or manifest-formatting changes across releases do not invalidate an existing
signature.

## Manifest example

```json
{
  "manifestVersion": "1",
  "id": "dev.example.git-report",
  "name": "Git Report",
  "description": "Summarizes dirty repositories and shows a local notification.",
  "version": "0.1.0",
  "publisher": "Example Developer",
  "apiVersion": "1",
  "runtime": "wasm32-wasip2",
  "entrypoint": "plugin.wasm",
  "capabilities": [
    {
      "id": "git.status.read",
      "version": "1",
      "reason": "Read working-tree counts for registered projects."
    },
    {
      "id": "notifications.create",
      "version": "1",
      "reason": "Notify the developer when a repository has uncommitted changes."
    },
    {
      "id": "ui.panel",
      "version": "1",
      "reason": "Display the report in a host-owned panel."
    }
  ],
  "ui": {
    "panels": [
      {
        "id": "repository-status",
        "title": "Repository status",
        "capability": "ui.panel"
      }
    ]
  },
  "files": {
    "plugin.wasm": "0000000000000000000000000000000000000000000000000000000000000000"
  }
}
```

Source manifests may use all-zero hashes. `plugin build` and `plugin pack`
recalculate them in the generated package; do not install a source directory
directly. Always validate the resulting `.dap`.

## Field reference

| Field | Required | Rules |
| --- | --- | --- |
| `manifestVersion` | yes | Exactly `"1"` |
| `id` | yes | Reverse-DNS style, at most 160 characters; lower-case ASCII letters, digits, `.` and `-`; must contain a `.`; no empty segments |
| `name` | yes | 1 to 80 characters |
| `description` | no | At most 500 characters |
| `version` | yes | SemVer, at most 100 characters; see [versioning](versioning-and-compatibility.md) |
| `publisher` | yes | 1 to 120 characters; a self-asserted display label, not a verified identity |
| `publisherId` | no | Optional reverse-DNS identifier using the same syntax as `id`, at most 160 characters; matched only against an explicitly configured local publisher trust store and not proof of identity by itself |
| `apiVersion` | yes | Exactly `"1"` |
| `runtime` | yes | Exactly `"wasm32-wasip2"` |
| `entrypoint` | yes | Safe relative path ending in `.wasm`; must be listed in `files` |
| `capabilities` | yes | Array of at most 32 unique capability requests; may be empty |
| `files` | yes | Object of at least one and at most 255 safe relative paths mapped to lower-case SHA-256 hex hashes |
| `ui` | no | Declarative panels and commands; see below |
| `security` | no | Security rule contribution; requires all four `security.*` capability requests; see below |

The plugin ID is the stable identity used by grants, the active-version marker,
rollback, uninstall, and audit events. Changing it creates a different plugin
and does not inherit the previous plugin's grants. Changing `publisher` or
`publisherId` does not change the plugin ID. `plugin new --publisher-id <id>`
writes the optional field into the scaffolded manifest. Older packages without
`publisherId` remain valid; they cannot match a trusted publisher's current key
and are `mismatch` if their signing key belongs to a locally trusted publisher.

### Capability requests

Each entry is:

```json
{ "id": "diagnostics.read", "version": "1", "reason": "Count current errors." }
```

`id` must be one of the supported capability IDs. `version` is exactly `"1"`.
`reason` is optional and at most 240 characters. Duplicate IDs are rejected.
Requesting a capability does not grant it; installation records grants
separately. See the [capability reference](capability-reference.md).

### UI contributions

`ui.panels` supports at most 8 entries and `ui.commands` at most 16. Each entry
has:

| Field | Rules |
| --- | --- |
| `id` | 1 to 64 characters; starts with a lower-case letter or digit; lower-case letters, digits, `.`, `_`, `-`; unique within its list |
| `title` | 1 to 80 characters |
| `capability` | Optional, but if present must be `ui.panel` for panels or `ui.command` for commands |

A non-empty panel list requires the `ui.panel` capability, and a non-empty
command list requires `ui.command`. Those capabilities must also be declared in
`capabilities`. UI entries are metadata for host-rendered controls; they are not
HTML, CSS, JavaScript, or React code.

### Security rule contributions

A plugin that contributes security findings declares a `security` object with a
non-empty `rules` array (at most 64 rules) and requests all four security
capabilities: `security.scan.context`, `security.files.list`,
`security.file.read`, and `security.findings.report`. Requesting any
`security.*` capability without the `security` contribution, or omitting any of
the four capabilities while declaring the contribution, is rejected. The
contribution also makes the plugin an active scan source: while an active
version is installed, a scan reports it as `disabled`, `not-granted`, `failed`,
or `ran` unless it has no security contribution. Older installed versions that
are not active are not scan sources.

```json
"security": {
  "rules": [
    {
      "id": "xss-dangerous-html-sink",
      "title": "Dangerous DOM HTML sink",
      "category": "injection",
      "severity": "high",
      "description": "Detects assignments to innerHTML/outerHTML and related calls.",
      "remediation": "Prefer textContent or sanitize markup with a reviewed library."
    }
  ]
}
```

Each rule has exactly these fields:

| Field | Rules |
| --- | --- |
| `id` | 1 to 80 characters; starts with a lower-case letter or digit; lower-case letters, digits, `.`, `_`, `-`; unique within the plugin; cannot reuse a built-in rule ID (`private-key`, `aws-key-marker`, `credential-assignment`, `weak-transport-config`) |
| `title` | Non-empty, at most 80 characters, no control characters |
| `category` | One of `secret`, `injection`, `transport`, `authentication`, `configuration` |
| `severity` | One of `critical`, `high`, `medium`, `low` |
| `description` | Non-empty, at most 500 characters, no control characters |
| `remediation` | Non-empty, at most 500 characters, no control characters |

Rule IDs are the identifiers the guest uses with `security.findings.report`; the
host attaches the declared title, category, severity, description, remediation,
source ID, and source name to each accepted finding. In a normal `run`
invocation a security plugin still runs with the ordinary limits and only
`security.scan.context` returns `{ "active": false }`. The other security
handlers are unavailable in `run` mode; the scan-only capabilities exist for the
explicit local security scan. See the [capability reference](capability-reference.md#security-scan-capabilities)
for request/response shapes, file and finding bounds, and scan-mode limits.

The shipped desktop behavior is intentionally small:

- each panel displays the latest string returned by the plugin's `run` function;
- each command button invokes the same `run` function and has no command
  argument or separate handler;
- the host displays output as text and does not evaluate it.

## Local signature record

A signed package adds `signature.json`:

```json
{
  "schemaVersion": "1",
  "algorithm": "ed25519",
  "keyId": "ed25519:0123456789abcdef",
  "publicKey": "64 lower-case hex characters",
  "manifestSha256": "64 lower-case hex characters",
  "signedAt": "2026-01-01T00:00:00.000Z",
  "signature": "128 lower-case hex characters"
}
```

The signature covers the parsed manifest, including the ID, version, publisher,
optional publisherId, capability requests, UI entries, the optional `security`
rule contribution, and declared file hashes.
It does not cover arbitrary ZIP metadata. Verification checks the algorithm, key
ID derivation, manifest digest, and Ed25519 signature. `signedAt` is recorded but
is not a trusted timestamp.

`plugin sign` rewrites a validated package in the same canonical order and fixed
ZIP metadata used by packaging: `manifest.json` (re-serialized), declared files
in sorted path order, then `signature.json` last. Because `signedAt` records the
signing time, re-signing changes the signed archive bytes and signature even
when the manifest and files are unchanged.

The developer key file produced by `plugin keygen` is a separate JSON file with
`schemaVersion`, `algorithm`, `publicKey`, and an unencrypted `privateKey`. Keep
it local and out of source control. A key ID is derived from the public key; the
same key can sign packages for any plugin ID and any publisher label.

## Local signer pin

After the first signed install, the host records the plugin ID's signer in
`<plugin store>/.state/<plugin-id>/trusted-signer.json`:

```json
{
  "schemaVersion": "1",
  "pluginId": "dev.example.git-report",
  "keyId": "ed25519:0123456789abcdef",
  "publicKey": "64 lower-case hex characters",
  "trustedAt": "2026-01-01T00:00:00.000Z"
}
```

The pin is written atomically when a signed install completes and no pin exists
for the plugin ID; `plugin trust-signer <signed-package>` can also set or
replace it explicitly, including before the first install. A different key is
never accepted implicitly. While a pin exists,
install and update reject unsigned packages and packages signed by another key
with a `SignerMismatch` error. The record is validated on read (schema version,
plugin ID, key ID derivation from the public key, regular file, and size limit)
and fails closed when corrupt. Uninstalling the last installed version removes
the pin. The record is local mutable state, not part of a `.dap`, is unsigned,
and is not tamper-resistant. An unsigned first install creates no pin, and the
pin does not re-check rollback or run of versions that were already installed.

## Local publisher trust

The optional manifest `publisherId` is evaluated against a separate trust store
whose JSON schema is
[`publisher-trust-v1.schema.json`](../../schemas/plugins/publisher-trust-v1.schema.json).
The store is not inside a package and is not the same file as
`trusted-signer.json`. The desktop reads `publisher-trust.json` next to its
default plugin store; the CLI defaults to `<data-dir>/publisher-trust.json` and
accepts the global `--publisher-trust-store <FILE>` option.

Trust entries are created and changed only explicitly with
`plugin publisher-trust`:

- `trust-root <publisher-id> --key-id <id> --public-key <hex>` records a root
  key; the key ID must derive from the public key, and an existing entry needs
  `--replace`;
- `rotate <publisher-id> --previous-key <FILE> --next-key <FILE> --output <FILE>`
  writes an offline dual-signed rotation record;
- `revoke <publisher-id> --signer-key <FILE> --revoked-key-id <id>
  --revoked-public-key <hex> --reason <TEXT> --output <FILE>` writes a signed
  revocation record;
- `import <FILE>` verifies a rotation or revocation record offline and appends
  it only to an already trusted publisher's valid chain;
- `list` and `remove <publisher-id>` inspect and remove local entries.

The store is local mutable state. It contains no private keys, makes no network
requests, is not signed as a whole, and is not public publisher identity or
marketplace verification. Malformed, oversized, symlinked, or inconsistent
store contents fail closed. A missing store means no local publisher policy.
Trust states are `verified`, `unverified`, `untrusted`, `rotated`, `revoked`,
and `mismatch`: install/update accept `verified` and `unverified`, run/rollback
also accept `rotated` for already-installed packages, and `untrusted`,
`mismatch`, and `revoked` are rejected. Rotated predecessor keys are rejected
for new installs and updates. Publisher rotation/revocation never modifies the
local signer pin or installed versions; updating to a new key when a pin exists
still requires an explicit `plugin trust-signer` replacement.

## Validation order and failure behavior

`plugin validate`, install, update, and run all revalidate the package or
installed directory. Validation checks:

1. archive size and entry count;
2. safe, unique paths and no symlink entries;
3. manifest size, JSON shape, and unknown fields;
4. identity, version, API, runtime, entrypoint, capability, UI, security
   rule, and file rules;
5. presence and SHA-256 digest of every declared file;
6. absence of undeclared files;
7. signature format and signature verification when present.

Install and update additionally check local publisher trust after package
validation, then check the plugin ID's local signer pin: a package value
rejected by local publisher trust (including a malformed trust store) fails,
an existing pin requires the package to be signed by the pinned key, and an
unsigned first install creates no pin. A failed validation is reported before
installation. A package that becomes
corrupt after installation is rejected when listed, run, updated, or used for
rollback. Uninstall still works for a corrupt installed package so the user can
remove it.

## Resource limits at runtime

The manifest cannot raise these host limits:

| Limit | Value |
| --- | --- |
| Guest fuel | 10,000,000 instructions for `run`; 100,000,000 for scan mode |
| Guest wall-clock time | 5 seconds per `run`, including instantiation; 30 seconds in scan mode |
| Host handler dispatch | 2 seconds per capability call by default (host-configurable) |
| Worker process deadline | 30 seconds per CLI/desktop `run`; 60 seconds per security scan; parent kills and waits for the worker |
| Host capability calls | 64 per `run` by default (host-configurable non-zero limit); `min(files * 2 + 256, 20000)` in scan mode; every capability dispatch counts, including denied calls and invalid request payload shapes |
| Finding events | At most 1,000 per scan worker |
| Guest memory | 32 MiB |
| Component size | 16 MiB |
| Capability request, response, or `run` output | 1 MiB |
| Worker protocol request / output | 8 MiB request, 7 MiB line, 8 MiB total stdout, 64 notification events, 64 KiB error, 64 KiB retained stderr |
| Capability request or response count | one call at a time through the host import |

In scan mode the worker refuses a plugin without a `security` contribution and
registers only the security handlers: `security.scan.context`,
`security.files.list`, `security.file.read`, and `security.findings.report`.
It grants only the four security capabilities even if the manifest also
requests metadata or notification capabilities. Normal `run` mode keeps the
ordinary handlers and limits, grants the requested capabilities, and exposes
only an inactive `security.scan.context` response.

The wall-clock timeout stops runaway guest code. It does not cover package
compilation and does not interrupt a running host handler. Each capability call
has a separate two-second handler deadline by default; after a timeout or
handler panic the guest receives a failure and the host records a failed audit
event, while a timed-out handler thread may continue detached until the worker
process exits. Requests and successful handler responses are validated against
the capability schema; missing required fields, unexpected fields, and wrong
types fail the call and are audited, and `git.status.read` returns only
documented Git fields. Calls beyond the per-invocation quota fail before handler
dispatch, and only the first excess call is audited. CLI/desktop runs use a
re-executed same-user worker process, not an OS sandbox; the worker
independently revalidates the installed package, signature, saved grants, and
enabled state, and the parent waits for it to exit before appending the final
`run` audit outcome. Scan invocations use the same worker containment with the
60-second scan deadline, allow only the four security capabilities, and report
each extension's outcome as a source in the unified scan report; the parent
deduplicates and caps findings at 500, attributes declared rule metadata, and
records only a bounded scan audit outcome without findings or payloads. The
public in-process `WasmPluginHost` API remains available without the parent
worker deadline.
