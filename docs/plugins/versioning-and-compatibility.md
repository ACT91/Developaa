# Versioning, compatibility, and migration

Developaa uses four version numbers. They answer different questions and must
not be conflated.

| Version | Location | Meaning |
| --- | --- | --- |
| `manifestVersion` | manifest | Shape of the manifest document |
| `apiVersion` | manifest | Capability API major version the plugin targets |
| `version` | manifest | SemVer release of this plugin |
| `schemaVersion` | `signature.json`, developer key files, `trusted-signer.json`, and `publisher-trust.json` records | Local signing, signer-pin, and publisher-trust formats |

The current values are `manifestVersion: "1"`, `apiVersion: "1"`,
`runtime: "wasm32-wasip2"`, and signature/key/signer-pin/publisher-trust
`schemaVersion: "1"`. The host rejects other values rather than guessing.

## SemVer rules for plugin releases

`version` must be valid SemVer. The host parses it with a SemVer library, and
`plugin update` requires the new version to compare strictly greater than the
active version. Build metadata does not affect SemVer precedence, so
`1.0.0+build.2` is not newer than `1.0.0+build.1` for update purposes. Use a
pre-release or a patch bump when you need a distinct newer release.

Guidance:

- patch: bug fix or documentation-only package change;
- minor: backward-compatible capability or behavior addition;
- major: breaking output, permission, or behavior change;
- pre-release (`-beta.1`): local testing before a stable release.

Installing a version that is already present fails. Installing another version
requires a signed package. `plugin update` additionally requires the new version
to be newer than the active version; `plugin install` does not enforce that
ordering, so prefer `update` for normal upgrades. `plugin rollback` activates an
older installed version without downloading anything. Once a signed version is
installed, the plugin ID is pinned to that local signer; installing or updating
with a different key requires an explicit `plugin trust-signer <signed-package>`
replacement. Uninstalling the last installed version clears the pin.

An optional manifest `publisherId` is additive in manifest v1, but the schema
still rejects unknown fields: packages that use it require a host release whose
manifest validator accepts `publisherId` (this implementation). Older hosts
would reject the package during validation rather than ignore the field. Local
publisher trust is stored separately in `publisher-trust.json`; it never edits
the plugin store, signer pin, or package signatures, and public/registry
publisher identity verification remains unimplemented.

The plugin ID is more stable than the version. Keep the same ID for releases that
should share grants, rollback history, and audit history. Changing the ID creates
a separate plugin with no inherited grants or versions. Changing `publisher` or
`publisherId` does not change the ID, and a local signature does not prove that
either value is authentic.

## API compatibility

`apiVersion` is the major version of the host capability contract. A plugin with
`apiVersion: "1"` may call only the capability IDs and payload shapes documented
for v1. The host does not provide a compatibility shim for another API version.

Within API v1, request payloads and successful handler responses are validated
against the per-capability definitions in
[`capability-v1.schema.json`](../../schemas/plugins/capability-v1.schema.json)
(`$defs.hostCallPayloads` and `$defs.hostCallResponses`): read capabilities
accept only an empty JSON object request, and `notifications.create` accepts only
bounded `title` and `message` strings with no unexpected fields. Response
validation rejects missing required fields, unexpected fields, and wrong types;
invalid responses are audited as failed capability calls. `git.status.read`
returns a sanitized response with documented Git fields, zero-defaulted counts,
and no `changedFileDetails` or `recentCommits`. Adding, removing, or changing
request or response payload shapes requires the compatibility review described
below. Host resource limits such as the 64-call per-invocation host-call quota
are enforced independently of payload shapes; plugins should not assume
unlimited host calls within one invocation.

- capability IDs and their version string are exact matches;
- adding a capability requires a host change, documentation, and permission
  review;
- removing a capability requires a new API major version and a deprecation
  window;
- changing a response shape incompatibly requires a new API major version;
- additive response fields require a matching schema and host update and should
  be tolerated as optional by guests; the current host rejects unexpected
  fields in handler responses and plugins must not depend on undocumented fields.

The manifest schema currently rejects unknown fields. Adding an optional
manifest field is therefore not automatically backward-compatible: an older host
would reject a package that uses it. Such a change needs a host release that
accepts the field and a documented compatibility statement, or a new
`manifestVersion`.

`runtime` is fixed to `wasm32-wasip2` for this implementation. Native binaries
and other component targets are not supported.

## API stability status

The v1 capability surface is the intended Developer Preview surface, but it is
not yet declared frozen because the external Developer Preview has not run. The
implemented local tooling is usable, and the schemas are versioned, but a preview
can still expose a missing or badly shaped capability that requires a change.

The intended stable policy after the preview gate is:

- v1 remains supported for at least one published Developaa minor release and no
  fewer than 90 days after a replacement major API is announced;
- a deprecated capability remains callable for that window and is labeled as
  deprecated in this reference;
- removal happens only in a new `apiVersion`, never by silently changing the
  meaning of a v1 ID;
- security fixes may deny or tighten a capability immediately, with a documented
  reason, if leaving it callable would endanger users;
- breaking manifest or signature formats use a new schema version and an
  explicit migration note.

This policy is planned, not exercised: no public API release or external preview
has happened yet.

## Migration checklist

There is no automatic migration of plugin source, installed packages, grants, or
signing keys. Migrate explicitly:

1. Read the capability reference and note removed, renamed, or changed entries.
2. Update `apiVersion` and `manifestVersion` only when the host documentation
   says the old value is no longer accepted.
3. Replace removed capability calls and update request/response handling.
4. Update `version` with the appropriate SemVer increment.
5. Rebuild and pack, then validate the `.dap` before signing.
6. Sign with a key you control and validate the signed package. If this plugin
   ID is already pinned to a different key, run `plugin trust-signer` only after
   confirming the replacement key is intended. If the package declares a
   locally trusted `publisherId`, also review the publisher root, rotation, and
   revocation state with `plugin publisher-trust list`; a new key requires the
   publisher chain to have an imported rotation.
7. Install or update into an isolated plugin store and run the plugin against
   real local project data.
8. Review the new grant prompt. An update preserves grants only for capabilities
   that remain requested; new capabilities require approval, and previously
   declined capabilities stay declined.
9. Test rollback to the previous installed version before relying on the update.

For a new plugin ID, install as a new plugin and review grants from scratch.
Uninstalling the old ID removes its versions, grants, active marker, and local
signer pin, but it does not delete your source project or signing key.

## Signature and key format changes

A signature record with a different `schemaVersion` is rejected by this host.
Key files with a different `schemaVersion` are rejected by `plugin sign`.
Local signer replacement uses `plugin trust-signer` and keeps
`schemaVersion: "1"` in the local pin record; it is not publisher-key
verification or revocation.

The local publisher trust store uses `schemaVersion: "1"` and the contracts in
[`publisher-trust-v1.schema.json`](../../schemas/plugins/publisher-trust-v1.schema.json).
Rotation and revocation records are verified offline before import and reject
unsupported schema versions, bad key derivation, non-chaining rotations, and
invalid signatures; importing them never changes packages, grants, or the local
signer pin. There is no automatic migration from a trust layout that never
existed, and no migration to a future trust format is defined yet. Public
publisher key distribution and marketplace policy remain separate unimplemented
gates.

Re-sign after every manifest or payload change. If a package is modified after
signing, validation fails with a manifest digest or file-hash error. Do not
"repair" a signed package by editing the ZIP in place. Rebuild, pack, and sign a
new archive.
