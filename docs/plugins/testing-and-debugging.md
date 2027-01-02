# Testing and debugging plugins

Developaa does not have a plugin dev server or a watch mode. The local loop is
build, pack, validate, install, run, and inspect the audit log. Use an isolated
plugin store and data directory so experiments do not disturb real installed
plugins.

## Build and inspect

```sh
developaa plugin build ../hello-plugin
developaa plugin validate ../hello-plugin/dist/dev-example-hello-0.1.0.dap
```

`validate` prints the parsed manifest and signature status. It is the fastest
way to catch malformed JSON, unknown fields, unsafe paths, unsupported
capabilities, missing files, and stale hashes. Validate the exact package you
will install, not the source directory.

`plugin pack` and the packaging step of `plugin build` are deterministic: the
same declared file contents and manifest under the same Developaa release
produce byte-identical `.dap` files, regardless of source modification times,
directory order, or undeclared source files. If a rebuild produces different
bytes, compare the entrypoint component content and the manifest first; see the
[manifest reference](manifest-reference.md#deterministic-packaging) for the
fixed ordering and ZIP metadata rules.

To inspect a package without installing it, use the desktop Extensions file
picker or `plugin validate`. There is no `plugin inspect` command and no
simulated install preview.

## Use an isolated store

All plugin commands accept global `--plugin-store` and `--data-dir` options.
Put them before the `plugin` subcommand:

```sh
developaa --plugin-store .tmp/plugins --data-dir .tmp/data plugin list
developaa --plugin-store .tmp/plugins --data-dir .tmp/data plugin install \
  ../hello-plugin/dist/dev-example-hello-0.1.0-signed.dap --yes
developaa --plugin-store .tmp/plugins --data-dir .tmp/data plugin run \
  dev.example.hello
```

The default store is `<data-dir>/plugins`. `plugin run` opens the local core and
uses registered projects in that data directory. An empty data directory is
valid and returns empty arrays; it does not create demo projects. To test against
real project data, register projects through the desktop app or VS Code
connector, or point `--data-dir` at a copy of a local data directory.

Local publisher trust defaults to `<data-dir>/publisher-trust.json`, separate
from the plugin store; the global `--publisher-trust-store <FILE>` option
overrides it. You can also exercise trust without touching the default store:

```sh
developaa --plugin-store .tmp/plugins --data-dir .tmp/data \
  --publisher-trust-store .tmp/publisher-trust.json plugin publisher-trust list
```

Delete the temporary directories to reset grants, versions, signer pins,
publisher trust, and audit history. Do not point `--plugin-store` at a directory
that contains unrelated files.

## Inspect audit events

```sh
developaa --plugin-store .tmp/plugins plugin audit --limit 20
developaa --plugin-store .tmp/plugins plugin audit --limit 1000 \
  --export .tmp/plugin-audit.jsonl
```

Events are JSON Lines with `timestamp`, `action`, `pluginId`, `version`,
`publisher`, `outcome`, and an optional `detail`. Actions include `install`,
`update`, `rollback`, `enable`, `disable`, `uninstall`, `run`, `scan`,
`capability`, `trust-signer`, `trust-publisher-root`,
`remove-trusted-publisher`, `create-publisher-rotation`,
`create-publisher-revocation`, and `import-publisher-record`. Outcomes are
`success`, `denied`, or `failed`. Capability denials and failures include the
capability ID and error text in `detail`; publisher trust failures and
key-governance events record decisions and key IDs, never private key bytes.
Scan audit events record only the action, source plugin/version, outcome, and a
bounded failure detail; payloads, scan file lists, source text, and findings are
never written to the audit log.

The log rotates at 1 MiB to `audit.log.1`; older rotated content is discarded.
It is local and mutable, not tamper-resistant evidence. Export it if another tool
needs the records.

## Common failures

| Message or symptom | Likely cause | Fix |
| --- | --- | --- |
| `plugin manifest is invalid` | Unknown field, bad ID/version, invalid path, or missing entrypoint | Compare with the [manifest reference](manifest-reference.md) and run `plugin validate` |
| `plugin requests an unsupported capability` | Capability ID is not in v1 or version is not `"1"` | Use an ID from the [capability reference](capability-reference.md) |
| `plugin file hash does not match manifest` | File changed after packing or package was edited | Rebuild, pack, and validate again |
| `plugin signature verification failed` | Manifest or payload changed after signing, wrong key file, or corrupted signature | Sign a freshly validated package |
| `is pinned to signer ...` | Package is signed by a different key than the plugin ID's local pin, or is unsigned while a pin exists | Confirm the new key is intended, then run `plugin trust-signer <signed-package>` to replace the pin before installing or updating; publisher key rotation does not replace this local pin |
| `publisher trust check failed: ...` / `publisher trust rejected ...` | Package failed local publisher trust: untrusted key or unsigned package declaring a trusted publisher, rotated predecessor on new install/update, revoked key, or publisher-ID mismatch | Review `plugin publisher-trust list` and the package manifest/signature; use the current trusted key, import a valid rotation/revocation record, or remove the local publisher entry only if that trust decision is no longer intended |
| `publisher trust store is invalid` | Local publisher trust store is malformed, oversized, symlinked, or has an invalid chain | Inspect or repair the JSON store from a backup or remove it to return to no local publisher policy; commands fail closed until it is valid |
| `installing another version ... requires a signed package` | First version was unsigned and a second version is unsigned | Sign the new package |
| `updates require a signed package` | `plugin update` received an unsigned package | Sign it, then update |
| `must be newer than active version` | Same or older SemVer, or only build metadata changed | Bump the patch/minor version or use `plugin rollback` for an installed version |
| `plugin is disabled` | Version was disabled | `plugin enable <id> <version>` |
| `security contribution requires ...` / `security capabilities require a security contribution` | Manifest declares a security rule block without all four `security.*` capabilities, requests a `security.*` capability without `security.rules`, or has invalid/duplicate/reserved rule metadata | Add all four capabilities and a valid `rules` array; see the [manifest reference](manifest-reference.md#security-rule-contributions) |
| scan source status `not-granted` | All four security capabilities are not granted for the active version | Reinstall or update and approve all four security capabilities |
| scan source status `disabled` / `skipped` | The active version is disabled, or an installed version is not the active version | Enable the version or make it active; inactive rollback versions are not scan sources |
| scan source status `failed` | The installed package is invalid, saved grants are inconsistent, publisher trust rejected the key, the scan worker failed/timed out, or a finding was invalid | Read the source message and the audit log; revalidate/reinstall the package or fix the guest's finding/rule/file references |
| scan source status `ran` with message `Results were truncated.` | A scan bound was hit (5,000 files, 1,000 finding events, or 500 findings) | Narrow the project or adjust the extension's reporting; treat the report as partial |
| `security.file.read` error saying file is not in the allowed scan file list / binary / exceeds the 1 MB limit / outside root | The extension asked for a file outside the host scan list or outside the bounded text rules | Read only paths returned by `security.files.list`; the host rejects symlinks, escapes, binary data, and oversized files |
| `security.findings.report` error mentioning rule, file, or invalid finding | A finding used an undeclared rule ID, a file outside the scan list, or invalid line/column/message/evidence | Use a declared manifest rule, a listed relative file, valid line/column bounds, and message/evidence limits from the capability reference |
| `plugin worker timed out` during a scan | The scan worker did not finish before the 60-second scan deadline, the 30-second guest timeout, or 100 million fuel | Reduce scan work; scan sources are reported as failed without failing the whole report |
| capability error containing `permission` | Capability was not granted for this installed version | Reinstall with the grant, or update with approval |
| capability error saying the payload or response is invalid | Read requests require `{}`; `notifications.create` requires only non-blank `title` and `message` strings; handler responses must match the documented response shape | Use the documented request shape in the [capability reference](capability-reference.md); if a response is invalid, report a host bug with the capability ID |
| `no host handler is registered` | Capability is declared but this host build does not implement it | Use a shipped host-callable v1 capability; `ui.panel` and `ui.command` are manifest-only |
| capability error saying `call limit` | The plugin made more than 64 host capability calls in one invocation (or a lower host-configured limit) | Batch reads instead of looping per item; every capability dispatch, including denied calls and invalid request shapes, counts against the quota |
| `host handler ... timed out` | A host capability handler exceeded the per-call deadline (two seconds by default) | Avoid blocking host work or report the handler bug; the failure is audited, and the timed-out handler cannot be cancelled inside the worker but is terminated when the normal worker exits after its final event or when the parent kills the worker at the 30-second hard deadline |
| `plugin worker timed out` | The worker process did not complete before the parent hard deadline (30 seconds by default) | Report the plugin or host-handler hang; the parent kills and waits for the worker before returning, so the worker process is reaped |
| `plugin worker failed` / `plugin worker protocol error` | The worker crashed, produced malformed, oversized, or extra output, or failed request revalidation | Treat as a host or runtime bug if it is not a deliberately terminated worker; the parent kills and waits for the worker and audits the `run` failure |
| `plugin invocation failed in plugin worker` | The guest invocation failed inside the worker (for example a trap, limit, missing export, or package/hash error) | Check the guest build and the audit detail |
| `host handler ... failed` | A host capability handler panicked, could not start, or returned a response that failed the v1 response schema | Treat as a host bug; the failure is audited and includes the validation detail |
| missing or malformed export `run` | Component does not match `wit/plugin.wit` | Regenerate bindings and export the `run` function |
| guest ran out of fuel or timed out | Infinite loop, excessive computation, or blocking guest code | Bound loops and work per invocation |
| memory limit failure | Guest allocates or grows beyond 32 MiB | Reduce allocation; stream summaries instead of copying data |
| payload or output exceeds 1 MiB | Capability JSON or `run` return is too large | Return counts or summaries, not full datasets |
| notification rejected | Title contains only whitespace or exceeds 80 UTF-8 bytes, message exceeds 500 UTF-8 bytes, either has the wrong type or is missing, or the payload has an unexpected field | Use only string `title` and `message` within the byte limits |
| UI button or panel does not appear | Matching `ui.command` or `ui.panel` grant was not approved | Reinstall/update with the UI capability granted |

A plugin cannot read arbitrary files, environment variables, process
environment, or the network. The only source-file access is `security.file.read`
in scan mode, limited to files in the host-collected scan list for a plugin that
declares a security rule contribution and has all four security capabilities
granted. The desktop source viewer and diff commands are not exposed to
plugins. If a test seems to require anything beyond that boundary, the test is
outside the v1 boundary.

## Security scan debugging

```sh
node scripts/build-internal-plugins.mjs
developaa --plugin-store .tmp/plugins --data-dir .tmp/data plugin install \
  plugins/internal/dist/security-xss-0.1.0.dap --yes
developaa security scan <workspace> --json
```

`security scan` resolves the workspace through the reachable engine first and
falls back to local Core storage, collects files within the shared bounds, runs
the built-in scanner, then runs each active installed security source
independently in scan mode. Check:

- `sources[].status`: `ran`, `disabled`, `not-granted`, `failed`, or `skipped`.
  Missing grants and disabled versions are opt-outs, not failures; `failed` or a
  truncated report means coverage is partial, not clean.
- `rules[]`: only includes extension rule metadata for sources that `ran`; the
  four built-in rules are always listed.
- `findings[]`: bounded to 500, deduplicated by fingerprint (rule, file, line,
  column, message), attributed to a source, with declared rule metadata.
- `scannedFiles` and `limits`: the bounded collection values (5,000 files, 1 MiB
  per file, depth 12, 500 findings).
- Audit events: `plugin audit` shows `scan` success/failed entries with bounded
  detail, never file contents or findings. Failed package validation, mismatched
  or invalid saved grants, publisher-trust rejection, and worker failures record
  a failed `scan` entry; `disabled` and `not-granted` opt-outs do not.

The desktop **Security** view and project Security tab call
`scan_project_security` and show the same report. Extension failures and
coverage gaps appear per source; opt-out statuses are labeled as such.

## Desktop checks

The Extensions view reads the same local store as the CLI. To test manually:

1. Install the package through the Extensions file picker and approve grants.
2. Run the active version and confirm the returned string appears in the panel or
   generic output block.
3. Disable the version and confirm run is blocked; enable it again.
4. Install a signed newer version and confirm grants are preserved or new
   permissions are requested.
5. Make the previous version active and confirm rollback.
6. Check the audit list and export.
7. Remove the version and confirm it disappears from the list.
8. With a local publisher configured, confirm package preview and installed
   rows show the evaluated trust state, check the local publisher trust panel,
   and confirm a revoked or mismatched package is rejected for run/update.
9. Install `security-xss` with all four security capabilities granted, run
   **Security scan** from the Security view and the project Security tab, and
   confirm unified findings, rule metadata, source statuses, and partial coverage
   when a source is failed/skipped/truncated; run `security scan <workspace>`
   with `--json` to compare the same report shape.

The desktop only renders a declared panel or command when its matching UI
capability was granted. Notification announcements are prefixed with the plugin
ID. Installing an update signed by a different key fails with a signer-mismatch
error; deliberately replace the local pin with `plugin trust-signer` in the CLI
before retrying. Publisher roots, rotation records, and revocation records are
also managed through `plugin publisher-trust` in the CLI; the desktop reads and
displays the same trust store but does not edit it.

## Repository checks

From the repository root:

```sh
node scripts/build-internal-plugins.mjs
node tests/plugin-schema-smoke.mjs
cargo build -p developaa-daemon --bin developaa
node tests/plugin-cli-e2e.mjs
node tests/cli-e2e.mjs
cargo test -p developaa-plugins
cargo clippy -j 1 -p developaa-plugins -p developaa-daemon --all-targets -- -D warnings
```

`build-internal-plugins.mjs` builds and validates the three real internal
plugins (`workspace-overview`, `git-hygiene`, and `security-xss`) used to
exercise the public boundary. The plugin CLI E2E covers validation, key
generation, deterministic repacking, signing, signed install, execution,
enable/disable, update with grant preservation, signer pinning and mismatch
rejection, explicit signer replacement, rollback, audit export, uninstall, a
freshly scaffolded package, explicit local publisher trust, publisher
mismatch/untrusted rejection, dual-signed rotation and revocation record
creation and import, revoked-key rejection, malformed trust-store fail-closed
behavior, trust audit events, real worker-process execution with notification
forwarding, the XSS security extension scan and findings, and direct hidden
worker-mode dispatch. `security_worker.rs` covers isolated scan-mode dispatch,
security capability bounds, rule and file validation, and scan limits; the
security crate tests cover built-in scanning, file collection, report assembly,
and validation; desktop/CLI tests cover `scan_project_security` and
`security scan`. The plugin crate's scripted-worker integration test covers
kill/reap on timeout, protocol failure, callback failure, and abnormal exit,
bounded event handling, and notification forwarding. The schema smoke check
parses the manifest, capability, signature, and publisher-trust JSON Schemas and
checks their key constraints, including the `security` contribution and
security capability request/response definitions. These are local checks, not an
external security review.

For the full workspace, use the commands in
[Getting started](../development/getting-started.md) and the CI workflow. One
parallel rustc build has previously exhausted memory in constrained
environments; use `-j 1` when needed.

## Limits of this test loop

There is no way to attach a debugger to a guest, set a guest breakpoint, or
inspect guest memory from the CLI. There is no hot reload. The host runs one
`run` invocation at a time from the CLI, and the desktop uses a bounded
background task. CLI and desktop invocations re-execute the host executable in
hidden worker mode and exchange bounded JSON/NDJSON protocol events over
stdin/stdout; the parent kills and waits for the worker on a 30-second default
hard deadline, protocol failure, callback failure, or abnormal exit. Request
and successful handler response shapes are validated against the v1 capability
schemas; invalid responses fail and are audited. The guest wall-clock timeout
does not interrupt a running host handler; each capability call has a
two-second dispatch deadline that returns an audited failure, and a timed-out
handler thread continues detached only until the worker emits its final event
and exits or the parent kills it. Every `run` invocation also allows at most 64
host capability calls by default; scan mode allows
`min(files * 2 + 256, 20000)` calls, 1,000 finding events, 100 million fuel, a
30-second guest timeout, and a 60-second worker deadline. Extra calls fail
before handler dispatch, and only the first over-quota call is audited. Security
extensions are evaluated one source at a time and can read only files in the
host-collected scan list; the host validates findings and caps the report at
500. This is same-user process containment,
not an OS sandbox: the worker has the user's filesystem and network
reachability, and the internal worker mode marker is not a security boundary.
Local publisher trust state is explicit local mutable state and does not verify
a public publisher identity; rotation and revocation are offline records you
choose to import. An OS-level sandbox beyond worker process containment,
individual cancellation inside a live worker, and external security review
remain Developer Preview gates, not features hidden behind a flag.
