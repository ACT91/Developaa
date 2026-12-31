# Developaa Roadmap

> **Status:** Working execution plan. This is not a release promise, a date
> commitment, or a statement that the described work exists today.
>
> **Current baseline:** the local desktop application, embedded Rust engine,
> read-only task-oriented CLI, VS Code, JetBrains, and Neovim connectors, project
> intelligence, environment and dependency inspection, task-oriented service
> management (package-manager detection and native manifest adapters), local
> port attribution, read-only Git diffs and open-in-editor, metadata search, API
> and database inspectors, unified security scan with extension rules, source
> viewer, and headless daemon are implemented.
>
> **Related documents:**
> [Product direction](docs/product/vision.md),
> [architecture overview](docs/architecture/overview.md),
> [extension platform design](docs/architecture/plugins.md),
> [security and privacy](docs/security/privacy.md),
> [security review](docs/security/review.md),
> [release engineering](docs/release/README.md),
> [auto-update design](docs/release/auto-update.md), and
> [changelog](CHANGELOG.md).

This roadmap answers two questions:

1. What remains before Developaa is a complete, release-grade tool for working
   developers?
2. What remains before an outside developer can build, test, install, and
   eventually publish an extension without access to Developaa's internal code?

The second question has a hard rule: **third-party plugins cannot safely begin
before the plugin host, permission model, sandbox, and public SDK exist**. A
marketplace listing is not the starting point; it is the reward for finishing
the platform underneath it.

---

## 1. The finish line

There are two distinct finish lines.

### Finish line A — Developer-ready product

Developaa is a credible daily tool when:

- it installs cleanly on supported operating systems and upgrades without
  losing data;
- the workflows it claims to support work against real local projects;
- empty, error, loading, and unavailable states are truthful and actionable;
- a release can be built, tested, signed, and rolled back reproducibly;
- the local-first boundary is documented and enforced in code.

### Finish line B — Plugin Developer Preview

A developer outside this repository can:

1. install a development build of Developaa;
2. run a CLI command to scaffold a plugin;
3. implement a plugin using a published SDK and manifest specification;
4. run it against a real local Developaa host;
5. validate permissions, compatibility, and package contents;
6. build a signed local package;
7. install, enable, disable, update, roll back, and uninstall it;
8. read one complete, current developer guide without needing internal code.

Only after Finish line B should the marketplace be treated as the next product
step. A public registry without a trustworthy host would be a security and
support liability.

### Finish line C — Public ecosystem

A reviewed third-party extension can be published, discovered, installed,
updated, suspended, and uninstalled, while the desktop remains fully usable
offline without an account.

---

## 2. Where the product stands today

### Shipped and working

| Area | Current state |
| --- | --- |
| Desktop runtime | Tauri 2 shell with embedded Rust engine and React 19 UI |
| Local transport | Authenticated JSON-RPC over a named pipe or Unix socket |
| Persistence | Sled-backed records with schema v2 migrations, pre-migration backups, and duplicate-path reconciliation |
| Headless mode | `developaa-daemon` |
| Project lifecycle | Stable path-derived identity, duplicate reuse, refresh, removal |
| Diagnostics | Normalization, deduplication, severity filtering, coverage states (`not_collected`, `connected`, `collected`, `stale`), health score only when diagnostics are current, priority queue |
| Git | Engine-side status collection with local git; connector publications; read-only on-demand staged/unstaged/untracked diffs; inspection-only Git tab (no staging/committing/branching) |
| Environment | Git, Node.js, npm, Python, Rust, and Docker probes; declared-requirement comparison; manifests; discovered project tasks (package scripts with detected manager, Cargo, Go, Make, Composer) |
| Dependencies | Direct declarations from seven manifest formats; resolved versions from `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, `Cargo.lock`, `poetry.lock`, `Pipfile.lock`, and `composer.lock`; explicit local npm-only installed-state check; CycloneDX 1.5 SBOM export; explicit OSV.dev advisory lookup; explicit npm/crates.io/PyPI/Packagist latest-release comparison |
| Services | Discovered package-manager/Cargo/Go/Make/Composer tasks validated against a fresh catalog with fixed-argument commands, duplicate-start guard, global Services view and status-bar indicator, bounded session output, failure/exit visibility, restart, and process-tree stop on stop/project removal/app exit |
| Ports | Local TCP listeners with process metadata and managed-service correlation for the tracked PID and its descendants (exact-PID fallback when parent data is unavailable), with validated open-in-browser action |
| API inspector | HTTP/HTTPS requests, collections, environments, redacted history, keyring secrets, import/export |
| Databases | PostgreSQL, MySQL, and SQLite: keyring-backed read-only profiles (SQLite local files opened read-only), schema tree, bounded history, explicit query cancellation, and CSV/JSON result export |
| Security | Unified bounded local scan: built-in credential/TLS rules plus installed active security extensions (including five XSS rules from `security-xss`), host-validated/attributed findings, 500-finding cap, per-source status and partial coverage, shared by the desktop Security views and local CLI `security scan` |
| Source and editor | Read-only Monaco viewer and on-demand staged/unstaged/untracked diff preview scoped to registered project roots; open-in-editor at validated `file:line:column` (VS Code-family CLI, OS file-manager fallback, clipboard copy of absolute location on both-launch failure) |
| IDE integration | VS Code, JetBrains, and Neovim metadata connectors; desktop bundles a deterministic VS Code-family VSIX with in-app detection, installation, status, and reconnect controls (fresh-data real-UI verification on Windows; clean-machine validation pending) |
| Release and updates | Runtime version/channel/platform display in Settings/About; manual-only preview update check and SHA-256-verified installer download for Windows x86_64 and Linux x86_64 (never auto-installed; macOS unsupported for updates; signed auto-update not implemented) |
| Extensions view | Local `.dap` install, permission grants (including high-risk security capabilities), run, enable/disable, rollback, uninstall, local publisher trust display, audit history |

### Known limitations

These are not hidden defects; they are the remaining scope.

- Future schema changes still need additional ordered migrations.
- The hosted Windows, macOS, and Linux CI matrix passed on 2026-12-14 ([run 49257883415](https://github.com/ACT91/Developaa/actions/runs/49257883415)); the unsigned [v0.1.0-preview.1](https://github.com/ACT91/Developaa/releases/tag/v0.1.0-preview.1) Windows/Linux preview is public, but no signed release has been published.
- Preview Settings shows the runtime version, `Preview - unsigned`, and
  platform, and offers a manual-only update check with checksum-verified
  installer download for Windows x86_64 and Linux x86_64; the app never installs
  or executes the download, macOS is reported unsupported, and the published
  `v0.1.0-preview.1` predates this UI. Signed auto-install, a signed manifest
  host/keys, clean-install records on each claimed OS, and a real
  installer-over-installer update preserving data remain open.
- CI covers Rust tests, desktop builds, connector compilation, deterministic
  VSIX packaging tests, a headless browser UI smoke test for connector states
  with mocked Tauri IPC, IPC/CLI smoke, connector conformance, plugin schemas,
  and plugin package lifecycle. Real Tauri UI and cross-platform adapter
  end-to-end coverage remains.
- The hosted matrix verifies builds and automated checks on macOS and Linux;
  interactive desktop validation and additional platform-specific behavior
  coverage remain.
- Diagnostics come only from editor connectors; Developaa does not scan source
  files or ship a built-in analyzer. Each workspace reports diagnostic coverage
  (`not_collected`, `connected`, `collected`, or `stale`). A health score or
  dashboard average is shown only when diagnostics are current; stored
  diagnostics become stale when the publishing connector disconnects, when a
  connectionless publication is older than 15 minutes, after an engine restart,
  or when legacy stored diagnostics lack coverage metadata. The desktop build
  generates and bundles a deterministic VS Code-family VSIX plus descriptor,
  detects supported VS Code-family CLIs, and installs the package with a fixed
  argument list; when no supported CLI exists it shows the bundled package path
  and manual install steps. Extensions and the project view show the connected
  editor, extension version, workspace, last publication, and a reconnect
  action when coverage is stale. This flow is covered by desktop unit tests,
  packaging tests, and a mocked-IPC browser UI smoke test, and was exercised
  through the real desktop UI on a fresh data directory on Windows with a real
  VS Code CLI/extension (install, live connected clean 100/100, stale after
  editor close, and no-CLI manual-install guidance). Clean-machine verification
  (clean OS plus app-initiated workspace open/reconnect) and a fresh preview
  build are still pending, and the published `v0.1.0-preview.1` installers
  predate it. The JetBrains and Neovim connectors require source builds and have
  no in-app installer; the UI states that honestly.
- API collections, environment metadata, and redacted request history are
  stored in the local engine database per workspace; secret values live only in
  the OS credential store. Import/export covers collections and environment
  metadata without secrets or history, and there is no cross-device or cloud
  sync.
- PostgreSQL, MySQL, and SQLite profiles, schema tree, bounded query history,
  explicit query cancellation, and CSV/JSON result export are implemented.
  PostgreSQL and MySQL passwords live only in the OS credential store, SQLite
  profiles are absolute local file paths opened read-only, query history stays
  local and clearable, and writes or migrations are not supported.
- Service output is held in memory for the current session by default. Opt-in
  local persistence stores sanitized output in bounded per-workspace JSONL
  files (500 lines and 256 KiB retained per workspace, compacted at twice the
  limit, 8 KiB per line) with visible retention and clear controls; turning it
  off only stops new writes, and project removal deletes that workspace's
  persisted logs. Process-exit records remain session-only. Container inspection
  runs a fixed `docker ps` query against the Docker CLI's configured daemon on
  explicit action (latest 100 containers, 10-second timeout, bounded output),
  shows name, image, state, status, ports, and Compose labels, and attributes
  containers to registered projects only by exact Compose working-directory
  match. Container start, stop, and restart are separate confirmed actions that
  validate the action and a 12–64-character hex container ID, use fixed Docker
  CLI arguments without a shell (20-second timeout, bounded output), and keep
  results session-only. Container logs, `exec`/`rm`, and Compose launch are not
  implemented; a Docker context pointing at a remote daemon means these explicit
  actions contact that daemon. Service health shows tracked process liveness plus
  local TCP listener attribution to the managed PID or its descendants (falling
  back to exact-PID matching when parent data is unavailable). Explicit HTTP
  health probes send one
  GET to a validated HTTP/HTTPS URL without embedded credentials, disable
  redirects, time out after 5 seconds, discard at most 64 KiB of response body,
  omit the URL from errors, and report only session status/timing metadata
  without changing listener health. Runnable tasks are discovered from package
  scripts (launched through the detected npm, pnpm, Yarn, or Bun manager),
  Cargo, Go, Make, and Composer; task ids are validated against a freshly
  discovered catalog and commands use fixed argument lists without a shell. Stop,
  project removal, and app exit terminate managed process trees. Session output
  survives navigation in a global Services view with a status-bar running/failed
  indicator; real pnpm/Yarn/Bun binaries and Go/Make/Composer toolchains were
  real-UI verified on Windows (smoke and long-running tasks), non-Windows
  real-UI verification remains unrun, and generic custom commands are deferred.
- Environment inspection does not install, switch, or pin runtimes.
- Dependency inventory reads direct declarations and resolved versions from
  root-level `package-lock.json`, `pnpm-lock.yaml` (`packages` section),
  `yarn.lock` (Classic and Berry), `Cargo.lock`, `poetry.lock`, `Pipfile.lock`,
  and `composer.lock`, can export a CycloneDX 1.5 SBOM of that resolved
  snapshot, can compare direct registry-identified resolved versions with
  current npm, crates.io, PyPI, and Packagist latest releases on an explicit,
  confirmed action, can check registry-identified resolved versions against
  OSV.dev on a separate explicit, confirmed action, and can compare direct
  registry-identified npm entries resolved in `package-lock.json`,
  `pnpm-lock.yaml`, or `yarn.lock` with `node_modules/<package>/package.json`
  metadata on an explicit local action. The local installed-state check reads at
  most 200 packages, 256 KiB per metadata file, and 4 MiB total, rejects
  symlinks and platform reparse points, makes no network request or write, and
  keeps results session-only; pnpm symlink layouts and Yarn Plug'n'Play
  projects appear unverified or missing. It does not check Cargo, Python, or
  Composer installed state, transitive packages, declared-range compatibility,
  `go.sum` (reported but not parsed because its checksum entries are not a
  resolved snapshot), or automatic advisory feeds. Custom-registry, git,
  direct-URL, and unconfirmed lockfile entries are parsed but not treated as
  public registry identities.
- Git remains inspection-only (D5): staging, committing, branch switching, and
  full history views are not implemented, and the Git tab says so. Changed files
  show on-demand read-only staged/unstaged/untracked unified diffs bounded to
  256 KiB per section with binary/truncation indicators. Diagnostics, previews,
  and Git rows open validated project locations in a detected VS Code-family
  CLI (`--reuse-window --goto <abs>:line:column` or `--reuse-window <abs>`),
  fall back to the OS file manager, then copy the absolute location to the
  clipboard on failure.
- Listening-port attribution follows the managed process and its descendants
  through the process-parent map, falling back to exact-PID matching when parent
  data is unavailable; it is not a general ownership oracle for unrelated
  processes.
- Metadata Search (labeled "Metadata Search" and "Workspace metadata search";
  formerly "Cross-project search"; D6) covers local project metadata,
  diagnostics, declared and resolved dependencies, listening ports, and actions
  only. It does not index source files, the UI states this is not full-text
  source search, and its bounded index reports truncation and inspection
  failures; dependency inspection is capped at 50 available projects per
  refresh.
- The CLI provides plugin development and lifecycle commands plus read-only
  engine commands (`status`, `projects`, `project`, `diagnostics`,
  `dependencies`, `ports`, `environment`, `api`, `database`, `services`,
  `open`, `doctor`) over authenticated local IPC, with JSON output and stable
  exit codes. `api`/`database` return saved metadata and redacted history without
  secret values or passwords; `services` lists desktop-tracked processes (empty
  on a headless engine); `open` launches the local OS file manager after
  read-only workspace resolution. It does not expose API/database mutations or
  query execution, service lifecycle controls, network registry/advisory
  checks, or source viewing, and `ports` omits desktop-only managed-service
  annotations.
- Connector protocol negotiation, capability discovery, structured errors,
  per-connection rate limits, bounded outbound queue, and reconnect/backpressure
  behavior are implemented for protocol 1.0, with a reusable local conformance
  kit (`tests/connector-kit.mjs`), a conformance suite
  (`tests/connector-conformance.mjs`), and a connector development guide. Those
  checks cover the wire protocol, the compiled VS Code client, the headless
  Neovim connector, and the Java JetBrains core through its conformance probe;
  the JetBrains plugin UI glue compiles locally against the IntelliJ Platform
  SDK (hosted CI builds the core/probe only) but is not driven by an IDE UI
  test. The M4 gate for two additional connectors is met by
  the JetBrains and Neovim connectors (validated locally and configured in hosted
  CI); M2 release distribution gates remain open.
- The WASM plugin host, manifest validator, deterministic `.dap` packaging, capability router, Rust SDK crate, plugin CLI, local install flow, local Ed25519 signatures with per-plugin signer pinning, explicit local publisher trust roots with offline rotation/revocation records, update/rollback, lifecycle audit log, same-user worker-process containment for CLI/desktop plugin invocations, scripted-worker supervision tests, security rule/capability contribution and scan-mode worker support, and three internal plugins (`workspace-overview`, `git-hygiene`, `security-xss`) exist. In-process adversarial fixtures and security-worker tests cover denied host calls, failed, timed-out, and panicking handlers, malformed payloads, per-invocation host-call quotas, fuel and memory limits, oversized output, traps, missing or malformed exports, empty filesystem preopens, blocked TCP creation, guest wall-clock timeouts, scan-list-only file reads, escape/symlink/binary rejection, finding validation/truncation, and scan audit content. Public publisher identity verification, public/registry publisher-key distribution, an OS-level sandbox beyond same-user worker process containment, external security review, and marketplace are not implemented.
- There is no AI integration.
- Sled data and persisted service logs are not encrypted at rest.

---

## 3. What remains now

| Remaining area | Work still required | Milestone |
| --- | --- | --- |
| Data safety | Additional ordered migrations; broader corruption recovery | M1 |
| Runtime reliability | Cross-platform process-tree verification, performance budgets | M1 |
| Release engineering | Hosted CI and clean-install smoke confirmed; publish signed packages; updater; independent security review | M2 |
| Daily workflows | Remaining dependency intelligence; runtime profiles, database drivers/profiles/schema/history/export/cancellation, first-run onboarding, API persistence, service restart/lifecycle/listener reliability, persisted service logs, explicit HTTP health probes, container inspection and confirmed lifecycle controls, and metadata search are complete | M3 |
| Reach | Read-only task-oriented CLI, connector protocol hardening, conformance kit, connector guide, and JetBrains and Neovim connectors implemented; M4 release distribution remains tied to M2 gates | M4 |
| Plugin contracts | ADRs, v1 manifest/capability schemas (including `security.rules` and the four `security.*` capabilities), per-capability host request/response payload validation, and a sanitized `git.status.read` response exist; external threat-model review remains | M5 |
| Plugin runtime | WASM host, capability router with request/response schema validation, package validation, resource limits (including per-invocation host-call quota and distinct security scan-mode fuel/timeout/call/finding limits), guest wall-clock timeout, host-handler deadlines, same-user worker-process containment for CLI/desktop invocations (normal and scan modes), local lifecycle, permission UI, local signatures, distinct local publisher trust roots/rotation/revocation, audit log, update/rollback, and in-process adversarial/security-worker fixtures; public publisher identity, an OS-level sandbox, individual live-process handler cancellation, and external review remain | M6 |
| Internal proof | Three internal plugins (`workspace-overview`, `git-hygiene`, `security-xss`) run through the host and consume v1 capabilities; broaden capability and failure coverage | M7 |
| Developer kit | Rust SDK crate, plugin CLI, template, validation, local install, local signing, local publisher trust, update/rollback, audit, docs; public SDK release, public publisher identity, external preview remain | M8 |
| Marketplace | Registry service, publisher identity, review pipeline, discovery, updates, suspension, policy | M9 |
| Depth | Advisory intelligence, trend history, opt-in AI, more integrations | M10 |

### The critical path to outside plugin developers

If the immediate goal is "developers can start adding extensions", the required
sequence is:

**M1 → M2 → M5 → M6 → M7 → M8**

M3 and M4 improve the product and can run in parallel, but they do not block the
plugin Developer Preview. M9 must not start before M8 passes.

The shortest honest answer to "what remains now" is:

1. continue validating data and runtime reliability across operating systems;
2. run CI on hosted runners and complete signed release setup;
3. define exactly what a plugin is allowed to do;
4. build a host that enforces those definitions;
5. prove it with internal plugins;
6. publish the SDK, CLI, docs, signing, and local install flow.

---

## 4. Milestones

Each milestone has a goal, the reason it exists, the concrete work, and a
definition of done. A milestone is not complete because code exists; it is
complete when the tests, UI states, documentation, and security boundary agree
with the behavior.

**Relative sizes:** S = a focused piece of work; M = a short multi-part effort;
L = a substantial subsystem; XL = a multi-release program. No calendar dates are
implied.

---

### Milestone 1 — Reliability and data safety

**Status:** Implemented and verified on hosted Windows, macOS, and Linux CI ([run](https://github.com/ACT91/Developaa/actions/runs/49103535797)). This includes storage migrations and duplicate-path reconciliation, unavailable-project handling, desktop single-instance wiring, managed-process shutdown/orphan handling, platform behavior checks, and enforced performance budgets.
**Relative size:** L
**Depends on:** nothing
**Why it matters:** Every later feature, including plugins, adds stored state and
new failure modes. If the storage and process lifecycle are not versioned and
tested now, every future release risks data loss or silent corruption.

#### Work

1. **Add a storage schema version and migration runner.**
   Persist a schema version alongside workspace records. Add ordered migrations
   that run before the engine accepts work. Back up the data directory before a
   destructive migration and restore it if migration fails. Test upgrades from
   the current record shapes.

2. **Reconcile existing workspace identity.**
   Old installations may contain random workspace IDs or duplicate paths from
   before stable identity. On startup, detect duplicates by normalized path,
   keep the most recently seen record, and remove redundant records only after a
   successful backup. Preserve the existing ID when a path match is unambiguous
   so open connectors keep working.

3. **Handle unavailable projects honestly.**
   A registered folder can be deleted, disconnected, or moved. Decide and
   implement one behavior: keep the record and show "path unavailable" with a
   repair/remove action. Do not silently delete project metadata or pretend the
   project is healthy.

4. **Harden the process lifecycle.**
   Reap exited services, handle already-dead PIDs, terminate process trees
   correctly on each platform, stop managed processes during application
   shutdown, and show orphan state when termination fails. Add tests using
   controlled child-process fixtures rather than launching a real project.

5. **Add single-instance behavior.**
   Two desktop instances currently compete for the same Sled lock. Detect a
   running instance, focus the existing window, or show a clear actionable error
   instead of a generic database failure. Keep the desktop/daemon mutual
   exclusion documented and tested.

6. **Establish performance budgets.**
   The hosted CI gate restores 500 projects plus 5,000 diagnostics within 10 s,
   builds a 500-project dashboard within 2 s, publishes 5,000 diagnostics within
   2 s, and keeps the benchmark process below 256 MiB resident memory. A live
   port refresh must find a controlled listener within 10 s. CI measured restore
   at 28–152 ms, dashboard construction at 11–29 ms, diagnostics publication at
   47–174 ms, and benchmark-process resident memory at 38–49 MiB across the
   three hosted operating systems. The memory figure includes the test process,
   not just the core library.

7. **Verify Windows, macOS, and Linux behavior.**
   The hosted matrix tests path normalization, named pipes versus Unix sockets,
   managed process-tree termination, live port collection, and source-viewer
   containment through symlinks/junctions. Unix runtime files and sockets are
   checked for owner-only permissions; Windows runtime-file ACLs are checked for
   broad write access. Desktop tests, workspace tests, clippy, and the M1
   performance gate pass on all three operating systems.

#### Definition of done

- A migration test upgrades the previous persistence shape without data loss.
- Duplicate persisted paths are reconciled deterministically.
- A missing project root produces a clear unavailable state.
- Managed services stop or are reported as orphans on app shutdown.
- A second desktop instance cannot corrupt state.
- macOS and Linux builds and tests pass.
- Performance budgets are documented and measured.
- README and architecture docs describe the new lifecycle behavior.

---

### Milestone 2 — Release engineering and security baseline

**Status:** Implementation and unsigned validation complete; signed-release validation and independent review remain. CI, expanded end-to-end coverage, installer builds, clean-install smoke jobs, version alignment, reviewed log export, upgrade-preservation coverage, third-party notices, and an internal security review record are implemented. Hosted run 49257883415 passed every job on Windows, macOS, and Linux, including MSI, DMG, and DEB clean-install smoke. No paid signing credentials are configured. The free SignPath Foundation OSS program declined the application on 2026-12-14 for insufficient public visibility and invited a reapplication; the record is in [docs/release/signpath-application.md](docs/release/signpath-application.md). macOS signing requires the paid Apple Developer Program and is deferred. A manual unsigned Windows/Linux preview workflow and a code signing policy are in place, and the unsigned v0.1.0-preview.1 Windows/Linux preview is published. No signed release has been produced. A public security policy, external-review packet, threat model, attack-surface inventory, private vulnerability reporting, CodeQL, Dependabot security updates, and secret scanning are now in place. The free Anthropic OSS Scanner enrollment was submitted on 2026-12-15 (PR #1757, CLA signed; awaiting review), and the Striga audit request was submitted on 2026-12-15. No response or independent report exists yet.
**Relative size:** L
**Depends on:** M1 for stable storage; CI can be started immediately
**Why it matters:** A tool developers install must be reproducible, signed,
upgradeable, and diagnosable. A plugin ecosystem amplifies every release and
security mistake.

#### Work

1. **Add continuous integration.**
   Implemented: hosted jobs run formatting, Clippy, Rust tests, desktop
   type-check/build/tests, extension compile, IPC/CLI smoke and connector
   conformance, plugin platform tests, package builds, install smoke, and
   dependency audits on Windows, macOS, and Linux. A `CI required` aggregate job
   is the single required status check on `main`.

2. **Add end-to-end tests.**
   Implemented: the IPC smoke test covers handshake authentication, rejected
   tokens and protocol versions, frame limits, registration, diagnostics and Git
   publication, dashboard reads, and workspace removal. The connector
   conformance suite covers version negotiation and fallback, capability
   discovery, structured errors, rate-limit recovery, frame limits, and VS Code
   connector handshake, rate-limit retry/cap, and reconnect behavior. Desktop tests cover
   managed service start/stop/restart, duplicate-start rejection, bounded output
   lines, exit status, and process trees. The PostgreSQL and MySQL adapters run
   against disposable hosted databases; HTTP adapter tests cover rejected
   targets and oversized bodies. Installer smoke jobs exercise the installed
   application lifecycle.

3. **Build installable packages.**
   Implemented: tag-driven Windows MSI/NSIS, macOS DMG, and Linux DEB builds;
   application icons, version metadata, the MIT license, generated third-party
   notices, and documented supported platforms. The signed release workflow is
   configured but has not been exercised with production secrets.

4. **Add release versioning and notes.**
   Implemented: one version across the Cargo workspace, desktop crate, Tauri
   bundle, desktop frontend and lockfile, and VS Code extension and lockfile,
   enforced by `scripts/verify-release-version.mjs`; [CHANGELOG.md](CHANGELOG.md)
   records user-visible changes; GitHub generates release notes from merged
   work. The protocol has an independent compatibility version.

5. **Design auto-update deliberately.**
   The signed update design (opt-in checks, separate manifest and platform
   signatures, stable/beta channels, local rollout buckets, offline behavior,
   atomic installation, health checks, backup-before-migration, and
   post-migration rollback limits) is documented in
   [docs/release/auto-update.md](docs/release/auto-update.md). Preview builds
   additionally implement a manual-only update check and checksum-verified
   installer download for Windows x86_64 and Linux x86_64 in Settings; it never
   installs or executes the installer, sends no telemetry, and has no signed
   manifest or signed auto-updater yet.

6. **Add local diagnostics and log export.**
   Implemented: rotating local logs, a bounded sanitized preview of the newest
   log, credential and session redaction, a one-time snapshot identifier, save
   only to a new path outside the log directory, and no upload.

7. **Complete a security review.**
   Implemented as an internal maintainer review in
   [docs/security/review.md](docs/security/review.md). It records IPC, command,
   CSP, path, SQL, HTTP, process, log, plugin, dependency, and release controls,
   fixed findings, accepted risks, and open release gates. A public
   [security policy](SECURITY.md),
   [external-review packet](docs/security/external-review/README.md),
   [threat model](docs/security/external-review/threat-model.md), and
   [attack-surface inventory](docs/security/external-review/attack-surface.md)
   are prepared, and free automated scanning and private reporting are enabled.
   The free Anthropic OSS Scanner enrollment is submitted
   ([PR #1757](https://github.com/anthropics/oss-scanner/pull/1757), CLA
   signed on 2026-12-15; awaiting review), and the Striga audit request was
   submitted on 2026-12-15. No independent reviewer has completed a report.

#### Definition of done

- [ ] A tag produces installers on all supported platforms. Stable tags produce
  a draft release; the unsigned `v0.1.0-preview.1` preview is published, but no
  signed tag has been validated. Windows signing was declined by the free
  SignPath Foundation program in December 2026 for insufficient public
  visibility; macOS signing requires the paid Apple Developer Program.
- [x] A clean machine can install, launch, register a project, and remove it.
  Hosted MSI, DMG, and DEB smoke jobs passed on Windows, macOS, and Linux in
  run 49257883415.
- [x] Upgrading preserves existing project data. The storage upgrade test covers
  project, diagnostic, Git, and activity records plus the pre-migration backup;
  an installer-to-installer upgrade test remains outstanding.
- [x] The CI matrix is green and required. Run 49257883415 passed on all three
  platforms, and `main` requires the `CI required` status check.
- [x] Logs and diagnostic export contain no source contents, secrets, or database
  credentials. Redaction and review-before-save are implemented and tested.
- [x] The security review is documented and unresolved findings are either fixed
  or explicitly accepted. The review is internal; independent review remains an
  open gate.

---

### Milestone 3 — Daily-driver completeness

**Status:** Complete — all eight delivery slices implemented. Explicit
exclusions: Cargo, Python, and Composer installed-state checks, `go.sum`
parsing, declared-range compatibility checks,
container logs, container `exec`/`rm`, and Compose launch are not implemented.
**Relative size:** XL, split into smaller releases
**Depends on:** M1 and M2 for safe storage and releases
**Why it matters:** Plugins should extend a complete product, not compensate for
missing core workflows. This milestone closes the largest gaps between
"interesting local dashboard" and "tool used every day".

#### Delivery slices

The milestone ships as independent slices, ordered so read-only, local-first
surfaces land before credential-backed persistence and new network actions.

| # | Slice | Roadmap work | Status |
| --- | --- | --- | --- |
| 1 | First-run onboarding and truthful empty states | 7 | Complete |
| 2 | Git workspace depth: history, changed-file details, and branch visibility; no staging or committing | 6 | Complete |
| 3 | Environment profiles: expected runtime compared with what is installed, with actionable guidance and no silent installation | 4 | Complete |
| 4 | Dependency intelligence: declared, installed, and resolved state; explicit advisory check; SBOM export | 5 | Complete — resolved versions for npm, Cargo, Python, and Composer lockfiles, CycloneDX 1.5 SBOM export, the explicit OSV.dev advisory check, the explicit npm/crates.io/PyPI/Packagist latest-release comparison for direct resolved versions, and the explicit local npm-only installed-state check for direct registry-identified entries are complete; Cargo, Python, and Composer installed state, declared-range compatibility, and `go.sum` parsing are not checked |
| 5 | API inspector persistence: collections, environments, history, keyring secrets, import/export, and redaction | 1 | Complete |
| 6 | Database inspector depth: keyring profiles, schema tree, history, cancellation, result export, and additional drivers | 2 | Complete — PostgreSQL, MySQL, and SQLite drivers with keyring profiles, schema tree, bounded history, explicit query cancellation, and CSV/JSON result export |
| 7 | Services reliability: opt-in persisted logs with retention, restart, health checks, and bounded container integration | 3 | Complete — duplicate-start guard, bounded output lines, restart controls, session exit status, liveness and managed PID/descendant listener attribution (exact-PID fallback), opt-in persisted logs with bounded retention, explicit HTTP health probes, and Docker inspection plus confirmed start/stop/restart controls are implemented; container logs, `exec`/`rm`, and Compose launch are out of scope |
| 8 | Metadata search and commands over metadata, diagnostics, dependencies, ports, and actions; source indexing stays out of scope | 8 | Complete — bounded in-memory desktop index with local filtering, project links, and runnable commands; no source indexing, persistence, or network access; UI labeled Metadata Search and states source files are not indexed |

#### Work

1. **API inspector: collections, environments, history, and secrets.**
   Add saved requests, folders/collections, environment variables, request
   history, import/export, and authentication helpers. Store secrets in the OS
   credential store, not in plain project files. Redact secrets in logs and
   exports. Keep every request an explicit action.

2. **Database inspector: profiles, schema browsing, and more drivers.**
   Add saved connection profiles backed by the OS credential store, a schema
   tree, query history, query cancellation, result export, and additional
   drivers. Keep read-only defaults prominent. Writes and migrations require a
   separate, explicit boundary if they are ever added. Implemented:
   workspace-scoped PostgreSQL, MySQL, and SQLite profiles (passwords stored only
   in the keyring for PostgreSQL and MySQL; SQLite profiles are absolute local
   files opened read-only), a bounded schema tree, query history with redacted
   errors, explicit read-only queries with a dialect-aware single-statement
   gate, explicit cancellation of the active backend, and CSV or versioned JSON
   result export.

3. **Services: history, restart, health, and containers.**
   Add opt-in persisted logs with retention, restart controls, basic health
   checks, and bounded container inspection. Keep arbitrary command execution
   behind explicit trust and permission.
   Implemented: package-manager-aware task discovery (package scripts using the
   detected npm/pnpm/Yarn/Bun manager, Cargo, Go, Make, and Composer tasks
   validated against a freshly discovered catalog with fixed-argument commands
   and no shell), backend duplicate-start guard (one managed process per
   project task), bounded 8 KiB output lines with a truncation marker, restart
   that stops the previous process tree before relaunching the validated task,
   session-only recent exit status with exit code or signal, global Services
   view and status-bar running/failed indicator, health labels derived from
   tracked process liveness plus local TCP listener attribution to the managed
   PID or its descendants (exact-PID fallback when parent data is unavailable),
   process-tree termination on stop/project removal/app exit, and opt-in
   persisted local service logs that are off by default,
   redact credential-like values before writing, keep bounded per-workspace
   retention (500 lines / 256 KiB retained, compacted at twice the limit), expose
   retention and clear controls, are removed with their project, and remain
   excluded from the application log export, and container inspection that runs a
   fixed read-only `docker ps` query only on explicit action (latest 100
   containers, 10-second timeout, bounded output) and attributes Compose
   containers by exact working-directory match. Process exit records stay
   session-only. Explicit HTTP health probes send one GET to a validated
   HTTP/HTTPS URL (no embedded credentials, no redirects, 5-second timeout,
   64 KiB discarded body-read bound) and report only status/timing metadata for
   the session. Confirmed container start, stop, and restart actions validate
   the action and a 12–64-character hex container ID, use fixed Docker CLI
   arguments without a shell (20-second timeout, bounded output), and keep
   results session-only; container logs, `exec`/`rm`, and Compose launch are not
   implemented.

4. **Environment profiles and runtime management.**
   Associate a project with an expected runtime/toolchain profile, compare it to
   what is installed, and surface actionable guidance. Installation or version
   switching must be explicit, reversible, and never silent.

5. **Dependency intelligence.**
   Read resolved versions from lockfiles (`package-lock.json`, `pnpm-lock.yaml`
   packages, `yarn.lock` Classic/Berry, `Cargo.lock`, `poetry.lock`,
   `Pipfile.lock`, and `composer.lock` are implemented), export a CycloneDX 1.5
   SBOM of the resolved snapshot (implemented), compare direct resolved versions
   with current npm, crates.io, PyPI, and Packagist latest releases on an explicit
   network action (implemented), check advisories through an explicit, confirmed
   OSV.dev lookup (implemented), and distinguish declared, resolved, and
   installed states. An explicit local installed-state action (implemented)
   reads `node_modules/<package>/package.json` metadata for direct
   registry-identified npm entries resolved in `package-lock.json`,
   `pnpm-lock.yaml`, or `yarn.lock`, with no network access or writes and
   bounded package, file, and byte limits; pnpm symlink layouts and Yarn
   Plug'n'Play projects appear unverified or missing. Cargo, Python, and
   Composer installed state, transitive-package installed state, `go.sum`
   parsing, and declared-range compatibility with the latest release are not
   checked.

6. **Git workspace depth.**
   Add commit history, changed-file details, and branch visibility. Decide
   deliberately whether staging and committing belong in Developaa or remain an
   IDE responsibility. Do not drift into rebuilding an editor. Implemented:
   branch/upstream/file states, bounded recent commits, read-only staged,
   unstaged, and untracked diffs, and open-in-editor at validated project
   locations; Git is inspection-only (no staging, committing, or branch
   switching), and a changed file opens its diff by default with a read-only
   source toggle and Back/Close navigation.

7. **Onboarding and first-run experience.**
   A new installation should explain the local-first model, help the developer
   register a project, show how to install the VS Code connector, and provide a
   truthful empty state with no sample project.

8. **Metadata search and commands (formerly Cross-project search).**
   Search project metadata, diagnostics, dependencies, ports, and actions from
   one place. Keep source indexing out of scope unless it receives its own
   explicit consent and containment design. Implemented: a local desktop view
   builds a bounded in-memory index on demand (200 projects, 2,000 diagnostics,
   1,500 declared and 2,500 resolved dependency entries, 500 listening ports,
   dependency inspection for at most 50 available projects, and 512-character
   field clipping), filters locally, reports truncation and inspection
   failures, links hits to registered projects, and runs existing desktop
   actions. Nothing is persisted or uploaded; source files are not indexed, the
   UI is labeled Metadata Search / Workspace metadata search and states this is
   not full-text source search.

#### Definition of done

- Common API, database, service, and environment workflows survive an app
  restart.
- Secrets are stored outside project files and never appear in logs.
- Every network or mutating action is explicit and visibly identified.
- The first-run flow works without fabricated content.
- The product can support a normal local development session without requiring
  another panel for the workflows it claims to cover.

---

### Milestone 4 — Reach: CLI and more editors

**Status:** In progress — read-only task-oriented CLI, connector protocol hardening, conformance kit, connector guide, and the JetBrains and Neovim connectors are implemented; the connector conformance checks pass locally and are configured in hosted CI. Release distribution remains tied to the open M2 gates.
**Relative size:** L for the CLI and protocol; XL including two connectors
**Depends on:** M2 for release distribution; M3 is helpful but not required
**Why it matters:** Developers work in terminals and editors. A workspace tool
that only exists in a desktop window will always be a destination they forget to
open.

#### Work

1. **Build a task-oriented CLI.**
   Implemented: the read-only subset is available in the `developaa` binary:
   `status`, `projects`, `project`, `diagnostics`, `dependencies` (with
   `--installed` for the local npm metadata check), `ports`, `environment`,
   `api`, `database`, `services`, `open`, `doctor`, and local `security scan
   <workspace>` (text or `--json`), with `--runtime-file`/
   `DEVELOPAA_RUNTIME_FILE` on the engine commands and stable exit codes (0
   success, 1 command/doctor failure, 2 usage, 3 workspace selector not found
   or ambiguous, 4 engine unavailable or handshake failure). Engine commands
   connect to the running desktop or headless engine over authenticated local
   IPC, negotiate a supported protocol version, and call only documented
   read-only methods (`services` reports desktop-managed process metadata and is
   empty on the headless daemon); they do not write engine data or contact the
   network. `api`/`database` show saved state and redacted history without
   secret values, passwords, or query execution. `open` resolves a registered
   workspace over read-only IPC and launches the local OS file manager for the
   validated folder without a shell. `ports` returns raw listeners without the
   desktop's managed-service annotations. Plugin lifecycle subcommands remain
   unchanged and reject `--json`. Local `security scan` resolves the workspace
   through IPC when reachable or falls back to opening local Core storage to
   select it, then runs the shared bounded built-in and security-extension scan
   locally with local plugin/trust stores; it does not expose source contents
   over IPC, persist findings, or write engine data. API/database mutations and
   request/query execution, service lifecycle controls, network checks, source
   viewing, and direct IPC desktop GUI launch remain unimplemented.
   Original target: Introduce a `developaa` binary with commands such as
   `status`, `projects`, `project`, `diagnostics`, `dependencies`, `ports`,
   `environment`, `open`, and `doctor`. Support JSON output and stable exit codes
   for scripts and CI. The CLI talks to the same engine and data; it is not a
   second implementation.

2. **Harden the connector protocol.**
   Implemented for protocol 1.0: explicit version negotiation
   (`protocolVersion`/`supportedProtocolVersions`), capability discovery
   (`supportedMethods`, `rateLimit`), structured errors with stable
   `kind`/`retryable` data and `-32006` rate limiting, bounded write-queue
   backpressure, timeouts, and VS Code, Neovim, and JetBrains connector
   retry/backoff/reconnect behavior. A reusable local conformance kit
   (`tests/connector-kit.mjs`) and a suite (`tests/connector-conformance.mjs`)
   verify the wire protocol, the compiled VS Code client, the headless Neovim
   connector, and the Java JetBrains core through its standalone conformance
   probe.

3. **Ship the JetBrains connector.**
   Implemented in `extensions/jetbrains`: a dependency-free Java 21 core
   (`LocalTransport`, client, service, collectors, and metadata models), a
   standalone conformance probe, and an IntelliJ Platform 2024.3+ plugin
   (project service, diagnostics/activity providers, settings, actions, startup,
   and project-close shutdown). It publishes workspace metadata, diagnostics,
   git state from one fixed read-only `git status`, and active-file identity
   using the same metadata-only contract; no source contents. See
   [extensions/jetbrains/README.md](extensions/jetbrains/README.md).

4. **Ship the Neovim connector.**
   Implemented in `extensions/neovim`: a pure-Lua connector using `vim.uv`
   pipes, `vim.diagnostic`, a fixed read-only git command, and a pure-Lua SHA-1
   for workspace identity, with minimal `setup()` configuration, commands, and
   an installation guide. See
   [extensions/neovim/README.md](extensions/neovim/README.md).

5. **Document connector development.**
   Implemented: [docs/protocol/connectors.md](docs/protocol/connectors.md)
   documents the handshake, registration, publication, reconnect, limits, and a
   conformance checklist, and points to the conformance kit.

#### Definition of done

- The CLI reports real engine state, supports JSON output and stable exit codes,
  and can be used in a script; the read-only CLI part is implemented.
- Connector protocol negotiation, capabilities, structured errors,
  backpressure, rate limits, reconnect behavior, the conformance kit, and the
  connector guide with checklist are implemented for protocol 1.0; the
  wire-protocol and VS Code, Neovim, and JetBrains checks pass locally and are
  wired into hosted CI.
- At least two IDE connectors beyond VS Code pass the same contract tests. Met
  locally by the JetBrains and Neovim connectors; hosted CI is configured to run
  the same suite on Linux, Windows, and macOS.
- Connector version mismatches fail with an actionable message. Implemented in
  the engine `-32002` structured error and the VS Code, Neovim, and JetBrains
  client status/log messages.

---

### Milestone 5 — Plugin contracts and threat model

**Status:** ADRs, v1 schemas (including security rule contributions and security capabilities), deterministic package archive rules, per-capability host request/response payload validation, sanitized `git.status.read` responses, local plugin-ID signer pinning, and the separate explicit local publisher trust contract with offline rotation/revocation records implemented; public publisher identity and external threat-model review remain
**Relative size:** M, mostly design and specification
**Depends on:** nothing technically, but M1 storage decisions should be
understood
**Why it matters:** The most expensive plugin mistakes are architectural. Once
third parties depend on a manifest or permission model, changing it is costly.
The decisions constrain the implemented local host and identify controls still required before external distribution.

#### Work

1. **Write the architecture decision records.**
   Decide and record:
   - runtime model: WASM/Wasmtime as the default, native as a deferred exception;
   - package archive format and deterministic build rules;
   - manifest schema and compatibility fields;
   - capability API v1, versioning, and deprecation policy;
   - permission taxonomy, risk classes, and consent requirements;
   - UI contribution model;
   - plugin storage isolation and quotas;
   - signing, trust, key rotation, and revocation (local developer-key signing,
     per-plugin signer pinning, explicit signer replacement, and separate
     explicit local publisher roots with offline rotation/revocation records
     are implemented; public publisher identity and trusted key distribution
     remain);
   - lifecycle states and audit events;
   - side-loading policy and update channels.

2. **Define manifest v1 and publish a JSON Schema.**
   The v1 schema defines `manifestVersion`, `id`, `name`, `version`, `publisher`,
   `apiVersion`, `runtime`, `entrypoint`, requested capabilities, file hashes,
   optional UI contributions, and an optional `security.rules` catalog (1–64
   bounded unique rules that requires all four `security.*` capabilities). See
   `schemas/plugins/manifest-v1.schema.json`.

3. **Define capability API v1.**
   The implemented v1 set is `workspace.projects.read`, `diagnostics.read`,
   `git.status.read`, `notifications.create`, `ui.panel`, `ui.command`, and the
   high-risk security scan set `security.scan.context`, `security.files.list`,
   `security.file.read`, and `security.findings.report` (requiring a manifest
   `security.rules` contribution). Host handlers are registered explicitly; see
   `schemas/plugins/capability-v1.schema.json`. Operation-specific request
   payload definitions are in `$defs.hostCallPayloads` and response definitions
   in `$defs.hostCallResponses`: read capabilities and scan context/file-list
   capabilities require an empty JSON object, `notifications.create` requires
   only bounded `title` and `message` strings, `security.file.read` accepts only
   a scan-listed path, `security.findings.report` accepts at most 500 validated
   findings for declared rules/listed files, and `ui.panel`/`ui.command` are
   manifest-only contributions that cannot be host-called. The router validates
   request shapes and grants before dispatch, validates successful handler
   responses before returning them, and sanitizes `git.status.read` to
   documented Git fields only. Normal `run` keeps ordinary limits and exposes
   only an inactive `security.scan.context` response; only explicit scan mode
   with all four capabilities granted serves bounded listed-file reads in an
   isolated scan worker with separate limits.
   Defer arbitrary source reading outside the bounded scan contract, arbitrary
   filesystem access, process execution, credential access, and native plugins
   until each has its own boundary and threat review. A permission that cannot
   be enforced must not ship.

4. **Write the threat model.**
   Cover permission bypass, supply-chain tampering, resource exhaustion,
   plugin-to-plugin data leakage, malicious UI, update attacks, signature key
   compromise, data exfiltration, and the native-plugin exception.

5. **Define the UI contribution contract.**
   Prefer declarative views and host-provided components over arbitrary HTML or
   React injection. Define theming, keyboard navigation, accessibility, loading
   and error states, and how a plugin view reports unsupported capabilities.

6. **Decide the trust and distribution model.**
   Decide whether local side-loading is allowed with a distinct warning, whether
   the marketplace is the only trust channel, how developer keys differ from
   publisher keys, and how incompatible or revoked plugins are handled offline.
   Local side-loading, explicit local developer keys, the separate local
   publisher trust store with offline rotation/revocation records, and
   fail-closed handling of untrusted, mismatched, and revoked packages are
   implemented; public publisher identity and marketplace distribution policy
   remain future decisions.

#### Definition of done

- Manifest schema validates example packages and rejects malformed ones.
- Capability IDs, versions, requested grants, UI contributions, and per-capability host-call request and response payloads are schema-defined. The host validates request shapes and notification byte limits before dispatch, validates handler response shapes before returning them, rejects unexpected fields in either direction, prevents host calls to manifest-only UI capabilities, and excludes undocumented Git fields from `git.status.read`.
- Permission names, risk levels, and approval rules are written down.
- The threat model and abuse cases are reviewed.
- The UI contribution model has an implementation plan that does not expose the
  desktop DOM or Tauri command surface.
- Implemented host behavior and known gaps are described in the ADRs; external security review is still required.

---

### Milestone 6 — Plugin host and sandbox

**Status:** Core host, deterministic local package archives, local lifecycle, local signatures with per-plugin signer pinning and explicit replacement, separate explicit local publisher trust roots with offline verified rotation/revocation records, audit log, update/rollback, guest wall-clock timeout, host-handler deadlines, per-invocation host-call quota, request/response schema validation with Git response sanitization, security contribution validation and bounded scan-mode worker support with distinct fuel/timeout/call/finding limits, same-user worker-process containment for CLI/desktop plugin invocations with bounded JSON/NDJSON protocol and hard parent deadline, scripted-worker and security-worker tests, and in-process adversarial runtime fixtures implemented; public publisher identity and trusted key distribution, an OS-level sandbox, individual live-process handler cancellation, and external review remain
**Relative size:** XL
**Depends on:** M5
**Why it matters:** This is the security boundary. A plugin host that only works
for cooperative plugins is not a host; it is a suggestion.

#### Work

1. **Create the plugin host module.**
   A new core module/crate (working name `developaa-plugins`) owns manifest
   parsing, package validation, compatibility checks, permission grants,
   capability routing, lifecycle, and audit events. It must be usable by both
   the desktop and the headless daemon.

2. **Implement package validation.**
   Verify the archive structure, manifest schema, entry point, digest, declared
   files, size limits, and compatibility before load. Reject unknown or
   undeclared contributions.

3. **Integrate the WASM runtime.**
   Use Wasmtime or an equivalent reviewed runtime. Define the host ABI and
   provide only capability calls. Plugins receive no ambient filesystem,
   environment, process, or network access.

4. **Enforce resource limits.** Implemented for fuel, memory, output-size,
   instance/table counts, a 64-call per-invocation host capability quota
   (`CapabilityRouter::with_call_limit` accepts a non-zero custom limit), a
   five-second guest wall-clock timeout via Wasmtime epoch interruption, and a
   two-second per-call host-handler deadline via worker-thread dispatch
   (`CapabilityRouter::with_handler_timeout` accepts a non-zero custom
   duration). Every capability dispatch counts toward the quota, including
   denied calls and calls with invalid request payload shapes; excess calls
   fail before handler dispatch, and only the first excess call is audited. Timeouts and handler panics return audited
   failures. A runaway guest is stopped without corrupting shared state. A
   timed-out handler cannot be forcibly cancelled inside the live process and
   may continue detached on its worker thread until the invocation exits.
   CLI and desktop invocations run the runtime and handlers in a re-executed
   same-user worker process with bounded JSON/NDJSON events and a 30-second
   default parent hard deadline; the parent kills and waits for the worker on
   timeout, protocol violation, callback failure, or abnormal exit, and a
   normal worker exits after its final event, terminating detached handler
   threads. Security scan mode uses separate limits (100 million fuel, 30-second
   guest wall-clock, 60-second worker deadline, `min(files*2+256, 20000)` calls,
   at most 1,000 finding events), grants only the four security capabilities,
   and serves only scan-listed regular UTF-8 files (<=1 MiB) with canonical
   containment checks; findings are revalidated and capped in the parent. This
   is process containment, not an OS sandbox; the worker has the
   same filesystem and network reachability as the host, and an OS-level
   sandbox and individual live-process handler cancellation remain open.

5. **Implement the capability router and permission broker.**
   Every call checks the manifest declaration, the approved grant, the current
   workspace scope, and the plugin's state. Undeclared or denied calls return a
   structured error and are audited.

6. **Add scoped plugin storage.**
   Namespaced storage with quotas, export, and an uninstall choice: keep or
   delete plugin-owned data. Plugins cannot read another plugin's namespace.

7. **Build the contribution host.**
   Render declared views, commands, settings, and status items through
   host-provided components. A plugin crash or missing capability produces a
   contained error state, not a blank application.

8. **Implement the lifecycle state machine.**
   Install, enable, disable, update, roll back, and uninstall. Keep the previous
   version for rollback. Save state atomically. A failed update leaves the prior
   version usable. Signed installs pin the local signer for the plugin ID, later
   installs and updates require the same key unless `plugin trust-signer`
   explicitly replaces the pin, and removing the last installed version clears
   the pin. A separate local publisher trust store can require an optional
   manifest `publisherId` from a locally trusted root's current key, reject
   revoked or mismatched keys, and apply offline-imported rotation/revocation
   records without changing the local signer pin.

9. **Add the local audit log.**
   Record installs, permission grants, capability denials, failures, updates,
   rollbacks, disables, and uninstalls. Make the log inspectable and exportable
   by the developer.

10. **Connect the Extensions view to real host state.** Implemented: local packages, capability grants, run, enable/disable, and uninstall reflect installed state.

11. **Build adversarial fixtures.** Implemented as in-process WAT components
    that cross the real host import and WASI linking boundary. Coverage includes
    denied and failed capability calls, timed-out and panicking host handlers,
    malformed payloads, per-invocation host-call quotas, fuel exhaustion,
    memory reservation and growth beyond 32 MiB, oversized output, guest traps,
    missing and malformed exports, empty filesystem preopens, blocked TCP socket
    creation, and the five-second guest wall-clock timeout. Package path
    traversal is covered by validator tests. A re-executed scripted-worker
    supervision test covers notification forwarding, request serialization,
    kill/reap on timeout, malformed/oversized/extra output, callback failure,
    and abnormal exit; the CLI end-to-end test runs compiled guests through the
    worker process with notification forwarding and direct hidden worker-mode
    dispatch. Security-worker tests in
    `crates/developaa-plugins/tests/security_worker.rs` cover scan-mode limits,
    scan-list-only reads, escape/symlink/binary rejection, finding
    validation/truncation, and scan audit content. The guest timeout does not
    interrupt a running host handler, and a timed-out handler thread cannot be
    forcibly cancelled inside a live worker; CLI/desktop invocations terminate
    it when the worker exits after its final event or the parent kills the
    worker at the hard deadline.

#### Definition of done

- Internal unsigned test packages install, run, disable, enable, and uninstall. A signed scaffolded package exercises install, update, rollback, and audit; local Ed25519 signing, per-plugin signer pinning, mismatch rejection, explicit signer replacement, and verification pass end-to-end tests.
- Undeclared or ungranted capability calls are denied and written to the local audit log.
- Capability requests and successful handler responses are validated against the v1 schemas; invalid shapes become audited failures, and `git.status.read` omits `changedFileDetails`, `recentCommits`, and other undocumented fields.
- Fuel exhaustion and guest traps are surfaced as invocation failures. Tests cover fuel exhaustion, instantiation and growing past the 32 MiB memory cap, oversized output, missing or malformed exports, denied, failed, timed-out, and panicking capability calls with audit events, per-invocation host-call quota rejection with single-excess auditing, empty filesystem preopens, blocked TCP creation, a guest wall-clock timeout, and worker-process supervision (notification forwarding, timeout kill/reap, protocol violations, callback failure, and abnormal exit); Wasmtime and host-handler vulnerabilities and OS-level sandboxing remain.
- Resource limits are enforced and tested. The guest wall-clock timeout covers guest execution and not package compilation; each host capability call has a separate two-second dispatch deadline, the router caps host calls at 64 per normal invocation by default, and CLI/desktop invocations run inside a re-executed same-user worker process with a 30-second default hard parent deadline (60 seconds for security scan mode) that kills and waits for the worker. Security scan mode applies its own fuel, wall-clock, call (`min(files*2+256, 20000)`), and finding-event limits and registers only the four security handlers. A timed-out handler cannot be cancelled inside the live worker but is terminated when the worker exits after its final event or the parent kills it; an OS-level sandbox and individual live-process handler cancellation remain open.
- No plugin storage capability is exposed in v1.
- Audit logging is local and mutable; trusted remote retention and external review remain M6 gates.
- The UI displays only real installed state, active version, signature status, and audit history.

---

### Milestone 7 — Internal plugins

**Status:** Three internal plugins (`workspace-overview`, `git-hygiene`, `security-xss`) implemented through public host boundaries; signed lifecycle, update, rollback, and audit exercised locally; security source rules/capabilities and scan-mode limits covered by tests
**Relative size:** L
**Depends on:** M6
**Why it matters:** A platform is not proven by a hello-world fixture. Internal
plugins must use the same public boundary that third parties will use and expose
every design flaw before the SDK is frozen.

#### Work

1. **Build one read-only plugin.**
   Choose a real workflow that needs project metadata, manifests, dependencies,
   diagnostics, or analysis. It must show real engine data and must not use a
   privileged internal shortcut. Implemented as `workspace-overview`
   (project/diagnostic reads), with `security-xss` exercising the high-risk
   read-only scan capabilities over bounded scan-listed source files.

2. **Build one action plugin.**
   Choose a workflow that exercises an explicit permission such as host-mediated
   HTTP or scoped storage. Do not add process execution merely to make the demo
   more impressive; use a capability the host can defend. Implemented as
   `git-hygiene` (Git status reads, notification, and UI contributions).

3. **Consume every v1 capability.**
   If a capability is never used by a real plugin, remove it from v1. If a
   plugin needs something missing, add it only after a permission and threat
   review. The three internal plugins exercise project/diagnostic reads, Git
   status/notification/UI, and all four `security.*` capabilities (the latter
   only in scan mode with explicit grants).

4. **Exercise the full lifecycle.**
   Install the plugins, approve permissions, disable, enable, run, and uninstall. `tests/plugin-cli-e2e.mjs` also covers local signing, verified install, update, rollback, audit export, a newly scaffolded package, and the security scan lifecycle (security findings, disabled/not-granted statuses, scan audit).

5. **Measure the developer experience.**
   Record where the SDK, manifest, error messages, and documentation were
   confusing. Fix those before external developers see them.

6. **Review security and performance.**
   Confirm that each plugin has the minimum permissions, that failures are
   contained, and that plugin views do not degrade desktop responsiveness.

#### Definition of done

- Three internal plugins (`workspace-overview`, `git-hygiene`, `security-xss`) run on the public host boundary.
- Every v1 capability has a real consumer, including the four granted `security.*` scan capabilities.
- No plugin has a private backdoor into the engine, Tauri commands, or storage.
- Install, enable, disable, run, uninstall, update, rollback, and audit transitions are exercised locally.
- The capability list is reduced to what the host can enforce and support.

---

### Milestone 8 — SDK, CLI, and plugin Developer Preview

**Status:** Local SDK, CLI, template, signing, local publisher trust, install, update/rollback, audit, security-extension capability/rule documentation, developer documentation, and clean SDK package dry run implemented; public SDK release, public publisher identity/key distribution, and external preview remain
**Relative size:** XL
**Depends on:** M7
**Why it matters:** This is the milestone that answers "when can developers
start adding plugins?"

#### Work

1. **Publish the SDK.**
   Provide a typed `@developaa/sdk` (or equivalent) with plugin definition,
   activation/deactivation, capability clients, declarative view and command
   registration, scoped storage, structured errors, and logging. The SDK must
   not expose core internals or a path around the host.

2. **Publish the plugin CLI.**
   Implement `developaa plugin init`, `create`, `dev`, `validate`, `build`, and
   `package`. `dev` connects to a local host and reports capability denials and
   lifecycle errors clearly. `publish` is reserved for the marketplace
   milestone.

3. **Provide templates.**
   At least a TypeScript/AssemblyScript or Rust WASM template, a minimal
   manifest, a test setup, and a packaging configuration. Templates must build on
   a clean machine using documented toolchains.

4. **Publish the developer documentation.** Implemented locally in the
   [plugin developer guide](docs/plugins/README.md) and its getting-started,
   manifest, capability, versioning, and testing references. Coverage includes
   scaffolding, the manifest and capability contracts, permission risk and
   approval rules, UI contributions, packaging, signing, versioning,
   compatibility, migration, and local debugging. Public hosting and an external
   preview remain.

5. **Implement local signing and install.** Implemented: developer keys sign
   local packages; the host verifies the digest and signature, presents
   requested permissions, and installs only after explicit approval.
   Side-loading shows a distinct trust warning.

6. **Complete the local lifecycle UI.** Installed plugins show version,
   publisher, permissions, health, update availability, rollback, disable, and
   uninstall. Permission widening requires new approval. Audit history is
   visible. Implemented: version, signature status, grants, active state,
   enable/disable, run, rollback, uninstall, audit history, and host rendering of
   panels and commands only when their UI capability is granted. Updates preserve
   grants for still-requested capabilities, report newly requested permissions
   for approval, and keep declined permissions declined. Health and update
   availability remain absent because there is no registry.

7. **Define API stability.** The versioning policy and a 90-day/minor-release
   deprecation window are documented in the
   [versioning reference](docs/plugins/versioning-and-compatibility.md). v1 is the
   intended Developer Preview surface; the freeze takes effect after the external
   preview closes.

8. **Run an external developer preview.**
   Recruit a small number of developers who have not worked on the codebase.
   Observe them build a real plugin from documentation only. Fix every blocker
   before calling the preview complete.

#### Definition of done — Plugin Developer Preview

- A developer on a clean machine installs Developaa and the CLI.
- They scaffold a plugin from a template without repository access.
- They run it against a real local host.
- They use only documented public APIs.
- They validate the manifest, permissions, and package.
- They sign and install the plugin locally.
- They update, roll back, disable, and uninstall it.
- The host enforces permissions and records audit events.
- The tutorial and reference documentation are current.
- No demo data or simulated install path exists.

At this point, developers can begin adding plugins.

---

### Milestone 9 — Marketplace and ecosystem

**Status:** Later — gate is M8
**Relative size:** XL
**Depends on:** M8, plus a reviewed trust and operations model
**Why it matters:** Distribution turns a local extension system into an
ecosystem. It also introduces hosting, identity, abuse, review, and security
response obligations. Doing it too early would expose users to unverified code.

#### Work

1. **Build the registry service.**
   Package metadata, versions, compatibility ranges, signing keys, downloads,
   update channels, and search. The service must be optional; the desktop stays
   fully usable offline.

2. **Add publisher identity and verification.**
   Publisher accounts, signing-key association, key rotation, revocation, and a
   clear distinction between a local developer key and a verified publisher.

3. **Build the review pipeline.**
   Automated manifest, compatibility, permission, signature, and package
   validation, followed by human review of permission justification and policy
   compliance. Define states: draft, submitted, validated, in review, verified,
   rejected, suspended, delisted.

4. **Build the marketplace UI.**
   Discover, search, categories, compatibility filtering, Installed, Updates,
   My Extensions, permission display, source/license links, and offline states.
   No listing may be fabricated.

5. **Implement update channels and rollback.**
   Stable/beta channels, permission-change approval, version pinning, staged
   rollout, and rollback. A suspended or revoked package cannot silently remain
   active.

6. **Add security response.**
   Advisory reporting, package suspension, forced disable for critical issues,
   publisher notification, and a documented incident process.

7. **Define policy and legal surfaces.**
   Terms, privacy policy, acceptable use, review guidelines, licensing, and
   support. Paid plugins remain optional and are not committed.

8. **Add community signals carefully.**
   Reviews, ratings, and aggregate download counts may require a network
   service. They must not introduce silent desktop telemetry.

#### Definition of done

- A reviewed third-party package can be published, discovered, installed,
  updated, suspended, and uninstalled.
- Permission changes require explicit re-approval.
- Revoked packages cannot run.
- The marketplace is optional and the core remains offline-first.
- Security reports and suspension have an owned process.
- No listing, download count, review, or publisher is fabricated.

---

### Milestone 10 — Deeper intelligence and scale

**Status:** Later — after the platform is stable
**Relative size:** XL and ongoing
**Why it matters:** These capabilities differentiate Developaa, but they depend
on completed data structures, explicit privacy boundaries, and a mature release
process.

#### Work

1. **Dependency advisory intelligence.**
   Extend the explicit OSV.dev advisory check with broader advisory coverage,
   declared-range compatibility checks, fix guidance, and reachability context
   on top of the existing resolved inventory and CycloneDX SBOM export. Any
   network lookup must stay explicit, documented, and removable.

2. **Trend history.**
   Record diagnostics, health, dependency, and service trends with a bounded
   local retention policy. Provide export and deletion. Do not imply team or
   cloud analytics.

3. **Opt-in AI assistance.**
   Require explicit context selection, a preview of exactly what will be shared,
   provider configuration, and a local-only option. Never silently upload source,
   diagnostics, credentials, or runtime state.

4. **More first-party and third-party integrations.**
   Docker, GitHub, cloud services, and other workflows should preferably arrive
   through the plugin platform rather than expanding the core's permission
   surface indefinitely.

5. **Scale testing.**
   Test hundreds of registered projects, large monorepos, thousands of
   diagnostics, many listening ports, and long-running sessions. Keep the UI
   responsive and the engine bounded.

6. **Accessibility and localization readiness.**
   Complete keyboard navigation, screen-reader labels, focus management,
   contrast, reduced motion, and string externalization where practical.

#### Definition of done

- Each capability ships with its own acceptance criteria, privacy review, and
  tests.
- No deeper-intelligence feature weakens the local-first default.
- The application remains responsive at the documented scale limits.

---

## 5. Recommended order

### Path A — Product first

`M1 → M2 → M3 → M4 → M5 → M6 → M7 → M8 → M9 → M10`

Use this if the priority is a complete developer tool before opening the
extension ecosystem. It produces the strongest product but delays third-party
plugin development.

### Path B — Plugin Developer Preview first

`M1 → M2 → M5 → M6 → M7 → M8`, with M3 and M4 in parallel or immediately after.

Use this if the priority is letting developers build plugins as soon as
possible. It is the shorter path, but the product will still have the daily
workflow gaps listed in M3 and M4.

### Recommended approach

Run **M1 and M2 now**. Start **M5 design work in parallel** because it is mostly
specification and can expose decisions that affect storage and permissions.
Then choose Path A or Path B explicitly. Do not start M9 until M8 is complete,
regardless of which path is chosen.

---

## 6. Decisions that must be made before coding the host

Record each decision as an ADR and link it from the plugin architecture document.

- [x] WASM component model, host ABI, and supported authoring languages.
- [x] Package archive format and deterministic build rules. ADR-002 defines the
  canonical entry order, fixed ZIP metadata, and re-serialized manifest; tests
  cover byte-identical `plugin pack` output, unchanged signed-package metadata,
  and CLI repacking.
- [x] Manifest v1 fields and compatibility semantics.
- [x] Capability API v1 and its error model.
- [x] Permission names, risk levels, and approval rules.
- [x] Declarative UI contribution model.
- [ ] Plugin storage namespaces, quotas, and uninstall behavior.
- [x] Signing format, developer keys, and separate local publisher trust
  (explicit root keys, offline rotation/revocation records, and fail-closed
  evaluation). Public publisher identity and trusted registry key distribution
  remain M9.
- [ ] Side-loading policy and update channels.
- [x] Native plugin policy. The recommended first answer is "deferred".
- [x] Audit log retention and export format.
- [ ] Marketplace identity and whether accounts are required for publishing.
- [ ] Policy for reviews, suspension, and security reports.

A decision is not complete until the schema, documentation, and enforcement plan
agree.

---

## 7. Risks and how to control them

| Risk | Consequence | Control |
| --- | --- | --- |
| Sandbox is weaker than documented | Plugin can read files, execute code, or exfiltrate data | WASM-only v1, no ambient capabilities, adversarial tests, external security review |
| Capability API expands too early | Permanent compatibility burden and permission sprawl | Narrow v1, remove unused capabilities, freeze only after internal plugins |
| Marketplace launches before trust controls | Users install malicious or broken packages | M8 gate, signed local install first, review pipeline before public registry |
| Storage changes without migrations | Lost projects, diagnostics, or plugin state | M1 schema version, backups, migration tests |
| Native plugin pressure | OS-specific isolation and review complexity | Defer native; require a separate design and explicit exception process |
| UI contributions become arbitrary webviews | Phishing, data leakage, inconsistent UX | Declarative views; host-rendered components; no desktop DOM access |
| Cross-platform process and port behavior diverges | Services or ports appear wrong on macOS/Linux | CI matrix and platform-specific tests in M1 |
| Product gaps delay the plugin platform | Ecosystem arrives before the core is useful | Explicit Path A/Path B choice; do not silently expand scope |
| Marketplace becomes mandatory | Violates local-first promise | Offline desktop, optional marketplace, no account for local use |
| Telemetry creeps in through marketplace metrics | Privacy promise becomes false | No desktop telemetry; aggregate registry counts only; document clearly |

---

## 8. Definition of done for every milestone

Use this checklist before marking any milestone complete.

- [ ] The behavior is implemented in Rust or TypeScript, not simulated in the UI.
- [ ] Unit and integration tests cover the happy path and failure states.
- [ ] Permission, path, size, timeout, and resource limits are enforced in the
      owning layer, not only in React.
- [ ] Loading, empty, error, unavailable, and offline states are truthful.
- [ ] No demo project, fake service, fabricated listing, or placeholder result
      was added.
- [ ] Documentation and limitations are updated.
- [ ] The security and privacy boundaries are reviewed.
- [ ] Performance was measured where the change can affect responsiveness.
- [ ] Release notes and compatibility notes are written.
- [ ] The change works on every supported operating system or the limitation is
      documented and tested.

---

## 9. Explicit non-goals

These are not planned unless a future decision changes them.

- A full replacement for VS Code, JetBrains, or Neovim.
- Compatibility with the full VS Code extension API.
- Executing arbitrary npm packages or native binaries as plugins.
- Granting plugins unrestricted filesystem, process, network, or credential
  access.
- Letting plugins call the desktop source-viewer command or read source by
  default.
- A mandatory marketplace account or network connection for normal use.
- Silent telemetry, background uploads, or fabricated community content.
- Paid plugins, until licensing, payouts, refunds, and review are designed.
- Cloud-hosted project storage or a team analytics service.

---

## 10. Immediate next actions

Start with these, in order:

1. Add a storage schema version and migration tests, including duplicate path
   reconciliation and backup/restore. **M1 — implemented; hosted Windows/macOS/Linux tests pass**
2. Add the CI matrix, end-to-end test suite, signed packaging, and local log
   export. **M2 — implementation and unsigned validation complete: hosted matrix
   green on all three platforms, end-to-end and clean-install coverage, package
   builds, version alignment, reviewed log export, upgrade-preservation test,
   and internal security review exist. The free Windows SignPath Foundation
   path, unsigned preview workflow, and code signing policy are prepared, and
   the unsigned v0.1.0-preview.1 Windows/Linux preview is published. Signed-tag
   validation, independent review, and installer-to-installer upgrade coverage
   remain; macOS signing requires paid Apple credentials. The external-review
   packet is prepared, but no reviewer has completed a report**
3. Write the plugin ADR set: runtime, package, manifest, capabilities,
   permissions, UI contributions, signing, and lifecycle. **M5 — design recorded; implementation limits documented**
4. Publish manifest v1 JSON Schema and capability v1 definitions. **M5 — operation-specific host-call request/response payload definitions and host validation implemented; schemas available in-repository, public publication pending**
5. Complete the plugin threat model, including adversarial fixtures. **M5/M6 — local threat-model limits documented; in-process adversarial runtime fixtures and scripted-worker supervision tests implemented; external review pending**
6. Build the `developaa-plugins` host boundary and WASM capability router. **M6 — core host, local signatures, separate local publisher trust roots with offline rotation/revocation, audit, fuel/memory/output limits, guest wall-clock timeout, per-call host-handler deadlines, per-invocation host-call quota, request/response schema validation, Git response sanitization, same-user worker-process containment with hard parent deadline, rollback, and adversarial runtime fixtures implemented; public publisher identity, an OS-level sandbox, individual live-process handler cancellation, and external review remain**
7. Ship one read-only internal plugin and one action internal plugin. **M7 — both implemented; lifecycle execution verification in CI**
8. Publish the SDK, CLI, templates, docs, signing, and local install flow. **M8 — local tooling and signed packages exist; public SDK release and external preview remain**
9. Complete the external Developer Preview and fix every blocker. **M8 gate — not started**
10. Only then begin the marketplace registry, review pipeline, publisher
    identity, and security response. **M9**

When items 1–9 are complete, developers can start adding plugins. When item 10
is complete, the ecosystem can begin to grow publicly.
