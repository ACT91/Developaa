# Changelog

All notable changes to Developaa are recorded here. The project has published
an unsigned Windows/Linux preview; the first version is `0.1.0`, and no signed
stable release exists yet.

## 0.1.0 — Unreleased

### Desktop workspace

- Register, refresh, and remove real local projects without sample data or
  fabricated results.
- First-run welcome guide explains the local-first boundary, registers a real
  folder, states that an editor connector is required for diagnostics, and
  embeds live connector setup (detect VS Code-family CLIs, install the bundled
  VSIX, or reveal the package path and manual steps). It can be reopened from
  the command palette, and empty project states point to adding a folder.
- Bundle a deterministic VS Code-family VSIX and descriptor in desktop dev and
  build outputs, generated from extension metadata and compiled output with
  local packaging scripts. The Extensions and project views report the bundled
  package, detected editors, installed extension version, live connections,
  workspace path, diagnostics coverage source and extension version, last
  publication time, and stale reconnect actions. JetBrains and Neovim remain
  build-from-source connectors with no in-app installer. The in-app install
  flow was exercised through the real desktop UI on a fresh data directory on
  Windows with a real VS Code CLI/extension; clean-machine verification and a
  fresh preview build are pending, and the published `v0.1.0-preview.1`
  installers predate it.
- Dashboard with project health, diagnostics, Git state, and editor activity.
- Git view with branch synchronization, file-level staged and worktree states,
  a bounded recent-commit sample, and on-demand unified diffs for staged,
  unstaged, and untracked files (bounded to 256 KiB per section with binary and
  truncation indicators). Diff and source previews are read-only, default to
  diff for changed files, show staged/unstaged badges, and offer a read-only
  Source toggle, Back/Close navigation, and Open in editor. Git is
  inspection-only and says so; staging, committing, branch switching, and
  history changes stay in the IDE or terminal.
- Open diagnostics, previews, changed files, and Git rows in a detected
  VS Code-family editor with fixed arguments: diagnostics use
  `--reuse-window --goto <abs>:line:column` and file-only opens use
  `--reuse-window <abs>`. Paths are validated inside the registered project root
  (including deleted files via an existing ancestor; traversal, symlink escapes,
  and sensitive paths are rejected). If no editor CLI launches, the app falls
  back to revealing the location in the OS file manager; if that also fails, the
  frontend copies the absolute `path:line:column` (or path) to the clipboard and
  shows an error toast.
- Environment profiles compare declared Node.js, npm, pnpm/Yarn/Bun, Python,
  Rust, Go, and Docker requirements with locally installed versions. Results
  are advisory; no installation, upgrade, or version switching is performed.
- Dependency inventory links direct declarations with resolved versions from
  root-level package-lock.json, pnpm-lock.yaml (packages section), yarn.lock
  (Classic and Berry), Cargo.lock, poetry.lock, Pipfile.lock, and composer.lock,
  marking direct, local (Cargo workspace/path, pnpm directory/link, Yarn
  workspace/portal/link/file, Poetry directory/file, Pipfile path/file, Composer
  path), and transitive packages. Python names use PEP 503 normalization and
  Composer names are lowercase; custom registries, git resolutions, direct
  URLs, and unconfirmed entries are parsed but not treated as public registry
  identities. go.sum is reported but not parsed because its checksum entries
  are not a resolved snapshot. The inventory itself does not read installed
  packages, and automatic advisory feeds are not read.
- Export the resolved dependency snapshot as a CycloneDX 1.5 JSON SBOM to a new
  local file chosen by the developer. Package URLs are derived conservatively
  from lockfile entries (npm, crates.io, PyPI, and Packagist only when registry
  identity is confirmed), unparsed or truncated lockfiles are marked in the BOM,
  the export contains no license, hash, installed-state, or advisory data, and
  existing files are never overwritten.
- Compare direct registry-identified resolved versions with current npm,
  crates.io, PyPI, and Packagist latest releases only after explicit
  confirmation. The check sends only package names to fixed endpoints for at
  most 100 distinct direct package versions with bounded concurrency, timeouts,
  redirects, and response sizes; local, transitive, unconfirmed, and
  rejected-name entries are not requested, results stay in the session, and the
  network check does not verify installed state, declared-range compatibility,
  advisories, or fixes.
- Check registry-identified resolved packages against OSV.dev only after
  explicit confirmation. The check sends only package names, versions, and
  ecosystems to fixed endpoints with bounded queries, timeouts, concurrency, and
  response sizes; results show advisory IDs, summaries, aliases, and severity
  when OSV states it, stay in the session, and do not prove installed state,
  reachability, or fixes.
- Check installed state locally on explicit action for direct registry-identified
  npm entries resolved in package-lock.json, pnpm-lock.yaml, or yarn.lock by
  reading node_modules/<package>/package.json metadata. The check is local-only
  with no network access, confirmations, or writes; it rejects symlinked and
  reparse-point paths, keeps metadata under the registered root, caps checked
  packages at 200, each metadata file at 256 KiB, and total reads at 4 MiB,
  reports match, mismatch, missing, and unverified states plus skipped entries
  and truncation, and keeps results session-only. Cargo, Python, and Composer
  installed state, pnpm symlink layouts, Yarn Plug'n'Play, transitive-package
  installed state, declared-range compatibility, and package.json contents
  beyond name and version are not checked.
- API inspector collections, folders, saved requests, environments, variable
  placeholders, authentication helpers, and bounded request history. Collection
  and environment metadata plus redacted history are stored by the local engine
  for each registered workspace. Secret variable values are stored in the
  operating system credential store and are never written to the engine database,
  returned to the view, or included in exports; stale credentials are removed
  when variables or workspaces disappear. Import and export exchange versioned
  collection and environment metadata without secrets or history; imports merge
  atomically without overwriting existing items and exports never overwrite an
  existing file. Sensitive raw headers and embedded URL credentials are
  rejected, and history records only redacted URLs and errors, never headers or
  bodies. Every request remains an explicit action.
- Save workspace-scoped PostgreSQL, MySQL, and SQLite connection profiles.
  PostgreSQL and MySQL passwords are stored only in the operating system
  credential store and inserted into the connection URL in memory; SQLite
  profiles require an absolute file path, reject credentials, and are opened
  read-only. Inspect a bounded schema tree, browse bounded local query history
  with redacted errors, and run explicit read-only `SELECT`, `WITH`, and
  `EXPLAIN` queries in a read-only transaction or read-only SQLite connection
  with timeouts, row/cell limits, and a dialect-aware single-statement gate.
  Saved profile URLs reject embedded passwords, fragments, and unsafe options;
  MySQL accepts only documented connection parameters and SQLite only
  `mode=ro`, `immutable`, and `cache`. An explicit Cancel action while a query
  is running stops only the active query for the selected workspace and profile
  (PostgreSQL `pg_cancel_backend`, MySQL `KILL QUERY`, or a local SQLite
  progress-handler interrupt) and records a `cancelled` history entry without
  rows or error text; existing read-only limits and timeouts are unchanged.
  Result snapshots can be exported as CSV or versioned
  `developaa.database.result` v1 JSON to a new file without connection or query
  metadata. Writes and migrations are not implemented.
- Runnable task discovery and service lifecycle reliability: detect the
  package manager from `packageManager` or lockfiles and discover package
  scripts, Cargo, Go, Make, and Composer tasks. Task ids are revalidated against
  a freshly discovered catalog and launched with fixed argument lists and no
  shell. One managed process per project task, restart stops the previous
  process tree before relaunching the same task, 8 KiB output line bounds with a
  truncation marker, session-only recent exits with exit code or signal, a
  global Services view with a running/failed status-bar indicator, and listener
  health derived from tracked process liveness plus descendant-process TCP
  listener attribution (falling back to exact-PID when parent data is
  unavailable). Stop, project removal, and app exit terminate managed process
  trees. Service output
  remains in memory by default; opt-in local persistence stores sanitized output
  as bounded per-workspace JSONL files (500 lines and 256 KiB retained per
  workspace, compacted at twice the limit, 8 KiB line cap) in local app data,
  with retention display and clear controls, credential-pattern redaction before
  writing, and workspace cleanup on project removal. Exit records remain
  session-only. Explicit HTTP health probes send one GET to a validated
  HTTP/HTTPS URL (2,048-character cap, host required, embedded credentials
  rejected), disable redirects, time out after 5 seconds, discard at most
  64 KiB of response body, omit the URL from errors, and report only status and
  timing metadata for the session. Container inspection runs a fixed `docker ps`
  query only on explicit action (latest 100 containers, 10-second timeout, 1 MiB
  output cap), displays container identity, state, status, ports, and Compose
  labels, and maps a container to a registered project only when its Compose
  working-directory label matches a registered project root. Container start,
  stop, and restart are separate explicit controls that require UI confirmation,
  validate the action and a 12–64-character hex container ID, use fixed Docker
  CLI arguments without a shell (20-second timeout, bounded output), and keep
  results session-only. Listing and controls contact the configured Docker
  daemon/context, which may be remote. Container logs, `exec`/`rm`, and Compose
  launch remain unimplemented.
- Metadata search (labeled "Metadata Search"; formerly "Cross-Project Search")
  over registered project metadata, bounded diagnostics, declared and resolved
  dependencies, local TCP listening ports, and desktop actions. The index is
  assembled on demand in the desktop host with project, diagnostic, dependency,
  port, and field-size limits; truncation, unavailable projects, and inspection
  failures are reported instead of hidden. Source files are not indexed, the UI
  states that source files are not indexed and this is not full-text source
  search, nothing is uploaded or persisted, and results link back to registered
  projects or run existing desktop actions.
- IDE diagnostics through the authenticated VS Code connector, normalized and
  grouped by project, severity, file, and rule.
- Environment, dependency, project task, service, listening-port, and HTTP
  inspection.
- Read-only source and diff preview scoped to registered project roots, with a
  sensitive and build-output deny list.
- Unified bounded local security scan (desktop Security view, project Security
  tab, and `developaa security scan`) over at most 5,000 files (1 MiB each,
  depth 12), skipping symlinks and ignored dependency/build directories and
  reporting truncation. Built-in rules cover private keys, likely credentials,
  cloud credential markers, and disabled TLS verification without returning
  matched values; installed active security extensions can contribute declared
  rules (first-party `security-xss` adds five XSS rules). Eligible extension
  sources run in isolated scan-mode workers, findings are validated and
  attributed in worker and parent, deduplicated by fingerprint, and capped at
  500. Per-source status (`ran`, `disabled`, `not-granted`, `failed`,
  `skipped`) distinguishes opt-outs from partial coverage; scan findings and
  bounded extension evidence stay session-only (or printed CLI output) and scan
  audit entries contain no payloads, file lists, source text, or findings.
- Local application logs with a sanitized, review-before-save export. Redaction
  covers credential assignments, JSON fields, authorization values, cookies,
  session identifiers, cloud key names, and credentials in connection URLs.
  Existing files are never overwritten and nothing is uploaded.
- Settings/About shows the runtime version, release channel (`Preview -
  unsigned`), and platform from the app itself, with a Releases page link.
- Preview manual-only update check and checksum-verified download in Settings.
  The app contacts the fixed GitHub release list only on explicit action (no
  startup, timer, or background checks, no telemetry), offers Windows x86_64
  (NSIS preferred over MSI) and Linux x86_64 (`.deb`) installers, and reports
  macOS as unsupported. Downloads stream under `<data dir>/updates/<tag>/`,
  must match the declared size and the release's `SHA256SUMS`, and are removed
  on mismatch; a verified download shows its path, digest, unsigned warning, and
  manual instructions. The app never executes or installs the download, has no
  signed auto-updater or signed manifest, and a real cross-version install run
  remains pending.
- Complete Settings coverage for daily use: editor connector management,
  stored service-log persistence preference (off by default, bounded per
  workspace), local-core details, data and logs folders resolved from the
  runtime with copy/open actions, manual update status, log preview, and the
  privacy boundary. Removed hardcoded runtime facts from the About area; the
  data folder is no longer duplicated outside Data and logs.
- Environment requirement checks now expose structured version-manager
  guidance and concise copyable install/version-switch hints, with a shared
  requirements panel (expected, actual, source, copy action, stated PATH-only
  and no-install limits) in the Environment view and project Environment tab.
- Dependency inventory now reports explicit coverage: root-only collection,
  checked ecosystems, skipped root ecosystems (Maven, Gradle, Bundler), and
  skipped scopes (nested manifests, npm/yarn and pnpm workspaces, Cargo and Go
  workspaces). The dependency tab and CLI report these limits and state that
  install/upgrade actions are not supported.
- Daily-confidence pass across primary views: truthful loading, empty, error,
  offline, and runtime-required states with retry/dismiss actions, accurate
  status-bar and plugin-host tones, guarded keyboard shortcuts, and
  accessibility improvements (page headings, live regions, pressed states,
  focus rings, labels, keyboard-accessible rows, and decorative icons hidden
  from assistive technology).

### Reliability

- Sled persistence with schema versioning, ordered migrations, pre-migration
  backups, and restore-on-failure.
- Stable path-derived workspace identity with duplicate-path reconciliation.
- Unavailable project folders remain registered and removable.
- Single-instance desktop launch focuses the existing window.
- Managed service process-tree shutdown, orphan reporting, and session-only
  output.
- Log, plugin-audit, dependency-SBOM, API, and database-result exports share one
  new-file writer that creates exclusively, syncs before success, and closes
  partial output before removing it so failed writes do not leave a locked file
  on Windows.
- Enforced startup, dashboard, diagnostics, and memory budgets in hosted CI.

### Connector protocol and conformance

- Added explicit protocol version negotiation via `protocolVersion` and ordered
  `supportedProtocolVersions`, plus capability discovery in `InitializeResult`
  (`capabilities.supportedMethods` and `capabilities.rateLimit`). Incompatible
  versions return `-32002` with `supportedVersions` and `requestedVersion`.
- Added structured JSON-RPC error data with stable `kind` and `retryable` fields
  across handshake, parse, dispatch, internal, and notification paths.
- Added a per-connection token bucket (default burst 80, 40 requests/s) with
  `-32006` `rate_limited` responses carrying `retryAfterMs`, `burst`, and
  `requestsPerSecond`; 20 consecutive rate-limited frames close the connection.
- Added a bounded 256-frame outbound write queue with 5-second enqueue and
  10-second per-frame write timeouts; writer failure closes the connection.
- Hardened the VS Code connector to validate negotiated versions and
  capabilities, check advertised methods, preserve structured error data, retry
  `rate_limited` requests at most twice with bounded backoff, enforce the 8 MiB
  frame/outbound-buffer limit, and reconnect with backoff after handshake
  rejection/timeout, heartbeat failure, or socket close.
- Added the connector development guide and conformance checklist in
  `docs/protocol/connectors.md`, plus a reusable local conformance kit
  (`tests/connector-kit.mjs`) and CI-run suite
  (`tests/connector-conformance.mjs`) covering the wire protocol and compiled
  VS Code client. JetBrains and Neovim connectors remain unimplemented.

### Task-oriented CLI

- Added the `developaa` read-only engine commands over authenticated local IPC:
  `status`, `projects`, `project`, `diagnostics` (with severity filtering),
  `dependencies` (with `--installed` for the local npm metadata check), `ports`,
  `environment`, `api` (saved API collections, environment metadata, and
  redacted history without secret values), `database` (password-free profiles
  and query history with redacted errors), `services`, `open`, `doctor`, and
  local `security scan <workspace>` (text or `--json`; resolves the workspace
  through a reachable engine or local Core storage fallback and runs the shared
  bounded scan locally without exposing source contents over IPC or writing
  engine data).
  Workspace selectors accept an exact workspace ID, a path, or a unique name.
  `--json` prints JSON for engine commands and `security scan` and is rejected
  for plugin commands;
  `--runtime-file`/`DEVELOPAA_RUNTIME_FILE` selects a non-default handshake
  file. Exit codes are stable: 0 success, 1 command or failed doctor check, 2
  usage/unsupported option combination, 3 workspace selector not found or
  ambiguous, 4 engine unavailable or handshake failure.
- Added the reusable authenticated `developaa-ipc` client with a 15-second
  handshake timeout, 30-second request timeout, notification skipping while
  awaiting a matching response ID, and CLI connect/handshake bound of 25 seconds.
  The runtime token is never printed or logged.
- Added read-only IPC methods `dependencies/get`, `dependencies/installed`,
  `ports/list`, `environment/inspect`, `environment/tools`, `api/get`,
  `database/get`, and `services/list`. `api/get` never returns API secret
  values, and CLI output defensively clears secret variables and re-redacts API
  history URLs/errors and database history errors. `database/get` returns no
  passwords, resolved connection URLs, or rows; displayed query history includes
  the developer-typed SQL text. `services/list` returns the desktop host's
  in-memory managed-service metadata sorted by PID (empty on the headless daemon)
  without reaping processes, streaming output, or emitting events. `open` is a
  local OS action rather than an IPC method: it resolves a registered workspace
  read-only, requires the folder to exist, and launches the platform file
  manager with one path argument and no shell.
- Moved environment requirement evaluation/probing and listening-port collection
  into the shared `developaa-environment` crate used by both the desktop and IPC
  server, and shared managed-service snapshot types through the protocol crate.
- Added `crates/developaa-ipc` client tests, `tests/cli-e2e.mjs` (run in CI)
  covering real engine commands, empty API/database/service views, JSON output,
  token non-disclosure, missing-workspace exit 3, `open` failure paths, and exit
  codes, plus `crates/developaa-daemon/tests/cli_populated_views.rs` covering
  populated API/database/services output, defensive redaction, and no
  secret/token leakage.
- Added local `security scan <workspace>` with text and `--json` output. It
  resolves the workspace through the read-only IPC surface when an engine is
  reachable and otherwise opens local Core storage to select it, then runs the
  shared bounded built-in and security-extension scan locally with local plugin
  and trust stores. It does not expose source contents over IPC, persist
  findings, or write engine data.
- The read-only CLI/raw IPC results still make no network requests and no
  writes; `ports` omits the desktop's managed-service annotations. API/database
  mutations and request/query execution, service lifecycle controls, source
  viewing, network latest-release/advisory checks, and direct IPC desktop GUI
  launch remain desktop-only or unimplemented.

### Plugin platform (local preview)

- Wasmtime host with manifest validation, explicit capabilities, fuel, memory,
  output, instance, and guest wall-clock limits.
- Per-call host-handler deadlines (two seconds by default, configurable by the
  router) with worker-thread dispatch and audited timeout and panic failures.
- Worker-process containment for CLI and desktop plugin invocations: each
  invocation re-executes the host executable in hidden worker mode with a
  `DEVELOPAA_INTERNAL_PLUGIN_WORKER` marker and exchanges bounded JSON/NDJSON
  protocol v1 events over stdin/stdout (8 MiB request, 7 MiB line, 8 MiB total
  stdout, 64 notification events, 1 MiB result, 64 KiB error, 64 KiB retained
  stderr). The worker independently revalidates the installed package,
  signature, saved grants, and enabled state, reconstructs its router from
  serialized payload snapshots, and writes capability failure audit events;
  the parent validates every event, forwards notifications to CLI stderr or the
  desktop `pluginNotification` event, enforces a 30-second default hard
  deadline (`DEFAULT_WORKER_TIMEOUT`), and kills and waits for the worker on
  timeout, malformed/oversized/extra output, callback failure, or abnormal
  exit. On timeout or protocol failure the parent kills and reaps the worker;
  a normal worker exits after its final event, terminating any handler thread
  still detached from a timed-out call. The parent appends the final `run`
  audit outcome only after the worker exits so audit writes do not overlap.
  This is same-user process containment, not an OS sandbox; the worker has the
  same filesystem and network reachability as the host, and the environment
  marker is a mode selector rather than a security boundary. In-process
  `WasmPluginHost` API callers still leave timed-out handler threads detached.
- Per-invocation host capability quota (64 calls by default, configurable by
  the router) that counts every capability dispatch, including denied and
  invalid request-shape calls, rejects excess calls before handler dispatch,
  and audits only the first excess call so a looping guest cannot amplify audit
  writes.
- Local Ed25519 package signing, install, update, rollback, enable/disable, and
  uninstall.
- Deterministic `.dap` packaging for `plugin pack` and `plugin build`:
  canonical pretty-printed `manifest.json` first, declared files sorted by path,
  Deflated level 6, fixed 1980-01-01 ZIP timestamps, and Unix mode `0644`,
  ignoring source modification times and undeclared files; `plugin sign`
  rewrites the same canonical layout and appends `signature.json` last, with
  re-signing varying only in `signedAt` and the signature.
- Local lifecycle audit log and host-rendered panels and commands.
- Local per-plugin signer pinning: the first signed install records the package
  Ed25519 key ID and public key under `.state/<plugin-id>/trusted-signer.json`;
  installs and updates reject unsigned or different-key packages until
  `plugin trust-signer <signed-package>` explicitly replaces the pin, and
  removing the last installed version clears it. The pin is local mutable state,
  not publisher identity or revocation.
- Optional manifest `publisherId` (reverse-DNS, additive in manifest v1 and
  validated before use) with a separate local publisher trust store
  (`publisher-trust.json`, separate from the plugin store and signer pin). The
  CLI provides `plugin publisher-trust trust-root/list/remove/rotate/revoke/import`
  plus global `--publisher-trust-store <FILE>`, and `plugin new --publisher-id`
  scaffolds the field. Trust roots are explicit local keys checked for key-ID
  derivation; rotation records are offline dual-signed and must chain from the
  active key without key reuse; revocation records are signed by the trusted
  root or active key; import verifies records offline and applies them only to
  an already trusted local publisher. Evaluation is offline and reports
  `verified`, `unverified`, `untrusted`, `rotated`, `revoked`, or `mismatch`:
  install/update accept `verified` and `unverified`, run/rollback also accept
  `rotated` for already-installed packages, and reject revoked, mismatched, or
  untrusted packages; a missing store means no local publisher policy and
  malformed, oversized, symlinked, or inconsistent stores fail closed. Trust
  changes, rotations, revocations, imports, and rejected operations are audited.
  The desktop shows evaluated trust states and the local publisher-root list
  (read-only; managed through the CLI). This store is local mutable state and
  does not change the local signer pin, installed versions, grants, or packages;
  it is not public publisher identity verification, registry key distribution,
  independent review, or marketplace policy.
- Per-capability v1 request payload schemas enforced before dispatch and
  successful handler response schemas enforced before returning: read
  capabilities accept only an empty JSON object, `notifications.create` accepts
  only bounded `title` and `message` fields, unexpected or mistyped fields are
  rejected and audited as failures, and manifest-only `ui.panel`/`ui.command`
  contributions cannot be host-called or registered as handlers.
- Security extension platform: manifest `security.rules` catalogs (1–64 bounded
  unique rules, built-in IDs reserved) require all four high-risk capabilities
  (`security.scan.context`, `security.files.list`, `security.file.read`,
  `security.findings.report`), and security-prefixed capability requests
  without a contribution are rejected. Normal `run` keeps 10M fuel, 5-second
  guest timeout, 30-second worker deadline, and 64 calls, and exposes only an
  inactive `security.scan.context` response. Eligible active security sources
  (valid package, enabled, saved grants consistent, all four capabilities
  granted, publisher trust accepted) run independently in scan mode with 100M
  fuel, 30-second guest wall-clock, 60-second worker deadline,
  `min(files*2+256, 20000)` calls, at most 1,000 finding events, and only the
  four security handlers. `security.file.read` accepts only a listed scan file
  and rejects symlinks, non-regular files, escapes/path mismatches, files over
  1 MiB, NUL/binary content, invalid UTF-8, and responses over 1 MiB; findings
  are validated in worker and parent for declared rules and listed files,
  bounded to 500 UTF-8-byte messages and 240-byte optional evidence,
  attributed, deduplicated, and capped at 500 in the unified report with
  truncation and per-source status. Scan audit entries record only
  `scan`/outcome/bounded detail. Added the first-party `security-xss` WASM plugin
  with five XSS rules over web source files as the third internal plugin, plus
  shared `developaa-security` types/scanner/report assembly and desktop
  `scan_project_security` integration.
- Security request/response schema definitions in
  `schemas/plugins/capability-v1.schema.json` (`security.scan.context`,
  `security.files.list`, `security.file.read`, `security.findings.report`,
  including payload/response `$defs`), manifest security contribution schema,
  and host-call response validation.
- `git.status.read` responses are sanitized to documented Git fields with
  zero-defaulted counts and `changedFiles` defaulting to `[]`; `changedFileDetails`,
  `recentCommits`, and other project fields are excluded and rejected by the
  response schema.
- Rust guest SDK, plugin CLI, template, schemas, and developer documentation.
- Public publisher identity and registry verification, trusted public
  publisher-key distribution, an OS-level sandbox beyond same-user worker
  process containment, individual cancellation of a timed-out handler inside a
  live process, marketplace distribution, and an independent external security
  review remain outstanding. The reviewer packet is prepared, but no reviewer
  has completed a report.

### Release engineering

- Hosted CI matrix on Windows, macOS, and Linux covering formatting, Clippy,
  Rust tests, desktop tests and build, connector compile, IPC and CLI smoke tests,
  plugin platform tests, and the M1 performance gate.
- Unsigned MSI/NSIS, DMG, and DEB package builds with clean-install jobs that
  install, launch, authenticate, register and remove a temporary project, then
  uninstall. The MSI, DMG, and DEB jobs pass on Windows, macOS, and Linux.
- Tag-driven signed release workflow with Windows Authenticode, Apple Developer
  ID signing and notarization, SHA-256 checksums, GitHub build provenance, and
  generated release notes. Stable tags create a draft release that must be
  verified and published manually; prerelease tags are ignored.
- Manual unsigned preview workflow that builds Windows MSI/NSIS and Linux DEB
  packages, generates `SHA256SUMS`, attests the artifacts, and creates a draft
  prerelease. It is the free path while Windows signing is unavailable.
- Published the unsigned `v0.1.0-preview.1` Windows/Linux preview with
  `SHA256SUMS` and GitHub attestations. The preview does not include macOS and
  is not a substitute for a signed release.
- Published code signing policy for the free SignPath Foundation OSS program,
  including roles, build controls, scope, and privacy references. SignPath
  declined the application on 2026-12-14 for insufficient public visibility and
  invited a reapplication as the project grows; Windows packages remain
  unsigned.
- Version-alignment gate across the Cargo workspace, desktop crate, Tauri
  bundle, frontend and lockfile, and VS Code extension and lockfile, plus
  `tests/version-display.test.mjs` guarding runtime version display, channel
  labeling, update command wiring, and absence of hardcoded UI SemVer literals.
- Generated third-party notices from the Rust and npm lockfiles, bundled with
  the application alongside the MIT license.
- RustSec and npm dependency audits. The desktop shell uses SQLx 0.9.1 with
  `runtime-tokio`, `tls-rustls-ring`, `postgres`, `mysql`, `sqlite-bundled`,
  and `json`; the MySQL RSA feature is not enabled, so the desktop lockfile
  contains no `rsa` crate (`RUSTSEC-2023-0071`). Bundled `libsqlite3-sys` is
  0.40.0 within SQLx's `<0.41.0` constraint. The workspace and desktop
  lockfiles use `wasmtime` and `wasmtime-wasi` 51.0.2, which include the fixes
  for `RUSTSEC-2026-0691`, `RUSTSEC-2026-0692`, and `RUSTSEC-2026-0693`;
  wasmtime 51 sets the documented Rust minimum at 1.97. `.cargo/audit.toml`
  has one temporary ignore for `RUSTSEC-2026-0724`: the desktop lockfile pins
  `zbus` 5.19.3, which includes the backported fix, while the advisory still
  lists only `>=6.9.0` as patched
  ([rustsec/advisory-db#3841](https://github.com/rustsec/advisory-db/pull/3841)).
  The desktop lockfile's `zbus` 5.19.3 and `zvariant` 5.15.3 include the fixes
  for `RUSTSEC-2026-0740`, `RUSTSEC-2026-0741`, and `RUSTSEC-2026-0752`.

### Security baseline

- Authenticated IPC handshake with constant-time token comparison, frame and
  connection limits, and owner-only runtime credentials.
- Tauri command surface restricted to the local webview, with a production CSP
  that does not allow development-server connections.
- Read-only PostgreSQL, MySQL, and SQLite database access and bounded HTTP
  request/response handling.
- No telemetry, accounts, background uploads, or silent network activity.
- Plugin-audit exports now reject destinations inside application data, refuse
  existing files, create the target exclusively, and remove partial output on
  failure. This closes an arbitrary-overwrite path in the previous export.
- Security scan containment and extension boundaries: canonical registered-root
  collection caps (5,000 files, 1 MiB each, depth 12), symlink/ignored-directory
  skipping, built-in findings never return matched values, extension scan
  workers receive only bounded scan-listed UTF-8 file reads and run with scan
  limits, findings/evidence are host-validated and session-only, and scan audit
  entries never contain payloads, file lists, source text, or findings. The
  desktop Security view and project Security tab report source status and
  partial coverage truthfully (disabled/not-granted opt-outs; failed/skipped/
  truncated coverage gaps).
- Public [security policy](SECURITY.md) with GitHub private vulnerability
  reporting, scope, response expectations, and good-faith research terms.
- External-review packet with engagement scope, build and test commands,
  [threat model](docs/security/external-review/threat-model.md), and
  [attack-surface inventory](docs/security/external-review/attack-surface.md).
- CodeQL for Actions, JavaScript/TypeScript, and Rust; Dependabot security
  updates; and secret scanning with push protection enabled on the public
  repository.
- Internal security review recorded in
  [docs/security/review.md](docs/security/review.md); signed-release validation
  and an independent external review remain outstanding.
- Anthropic OSS Scanner enrollment submitted as
  [anthropics/oss-scanner#1757](https://github.com/anthropics/oss-scanner/pull/1757);
  CLA was signed on 2026-12-15 and upstream acceptance is pending, and the
  reports are model-generated rather than an independent human review. The
  Striga audit request was submitted on 2026-12-15; there is no response yet.
