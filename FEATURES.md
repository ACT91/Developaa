# Developaa features

Developaa is a local-first developer workspace for project state and everyday
development tools. The desktop embeds a Rust engine. It works with real local
projects and does not include sample workspaces or fabricated results.

## Project workspace

- Register, refresh, and remove project folders. Workspace identity is stable
  for the normalized path; repeated registration reconciles to the existing
  project. Removing a project does not delete project files.
- Start from a first-run guide that explains the local-first boundary, registers
  a real project folder, and states that an editor connector is required for
  diagnostics. Connector setup detects supported VS Code-family editor CLIs,
  installs the bundled VSIX with a fixed argument list, or reveals the bundled
  package and manual install steps when no CLI is found. JetBrains and Neovim
  are clearly marked as build-from-source only, with no dead install buttons.
- Package a deterministic `developaa-vscode-<version>.vsix` from the extension
  metadata and compiled output during desktop builds. The desktop exposes
  bundled-package availability and version, detected editors, installed state,
  live connections, diagnostics coverage source, extension version, workspace
  path, last publication time, and reconnect actions in Extensions and the
  project view. No desktop source string hardcodes a `.vsix` version or install
  command.
- Persist workspace state with versioned storage, pre-migration backups, and
  duplicate-path reconciliation.
- Show the installed runtime version, release channel (`Preview - unsigned`),
  and platform in Settings/About, read from the Rust runtime rather than a UI
  literal; `tests/version-display.test.mjs` guards version alignment and fails
  on hardcoded SemVer display strings.
- Settings is complete for daily use: Appearance, Editor connectors (the same
  VS Code-family install/package actions as Extensions), Preferences (persist
  service logs, off by default, backed by the stored `ServiceLogSettings`
  limits), Local core connection details, About, Data and logs (data and logs
  folders resolved from the local core, with copy and open actions that are
  disabled with a stated reason when the desktop runtime is absent), App
  updates (current version, last-checked/ready release, manual check/download),
  Diagnostics log preview, and the local privacy boundary. Paths and runtime
  facts are read from the runtime rather than hardcoded.
- Check for preview updates and download an installer only on explicit action in
  Settings: manual-only (no startup, timer, or background check), fixed GitHub
  release-list endpoint with a `Developaa/<version>` user agent, no telemetry
  or identifier, and a clear disclosure of what is contacted. Windows x86_64
  (NSIS preferred over MSI) and Linux x86_64 (`.deb`) are supported; macOS is
  reported unsupported and offered no installer. The download streams to
  `<data dir>/updates/<tag>/`, verifies declared size and the SHA-256 digest
  against the same release's `SHA256SUMS`, removes mismatched `.part` files,
  and shows a verified **Ready to install manually** state with path, digest,
  unsigned warning, and manual instructions. The app never executes, installs,
  or restarts anything automatically; signed auto-install and a signed manifest
  host/keys remain unimplemented.
- Report a registered folder that was deleted, moved, or disconnected as
  `Path unavailable`. Stored metadata is retained, and the workspace can be
  removed without treating the missing folder as healthy.
- Collect IDE diagnostics and activity through the authenticated VS Code,
  JetBrains, and Neovim connectors; normalize and deduplicate diagnostics and
  group them by project, severity, file, and rule.
- Track per-workspace diagnostic coverage (`not_collected`, `connected`,
  `collected`, or `stale`). Health scores and dashboard averages are shown only
  for workspaces with current diagnostics; uncollected and stale workspaces
  show their coverage state instead of a score. Disconnecting an editor marks
  its stored diagnostics stale, connectionless publications expire after 15
  minutes, restart and legacy stored diagnostics restore as stale, and
  Developaa does not scan source files for diagnostics on its own.
- Read local Git branch, upstream, ahead/behind counts, file-level staged and
  worktree states, a bounded recent-commit sample, and on-demand unified diffs
  for staged, unstaged, and untracked files (bounded to 256 KiB per section with
  binary and truncation indicators). Diff and source previews are read-only,
  default to diff for changed files, show staged/unstaged badges, and offer a
  Source toggle and Back/Close navigation. Git is inspection-only: staging,
  committing, checkout, and history changes remain in the IDE or terminal, and
  the Git tab says so explicitly.
- Open files, findings, previews, and Git rows in a detected VS Code-family
  editor CLI using fixed arguments (no shell): diagnostics open at
  `file:line:column` via `--reuse-window --goto`, while files without a line
  open with `--reuse-window`; locations are validated inside the registered
  project root (including deleted files via an existing ancestor, with
  traversal, symlink escapes, and sensitive paths rejected). If no editor CLI
  launches, the app falls back to revealing the location in the OS file
  manager; if that also fails, it copies the absolute `path:line:column` (or
  path) to the clipboard and shows an error toast.
- Show dependency inventory coverage alongside the data: collection is
  root-only, lists the ecosystems checked from root manifests (`npm`, `cargo`,
  `python`, `go`, `composer`), skipped ecosystems when root Maven
  (`pom.xml`), Gradle (`build.gradle`/`build.gradle.kts`), or Bundler
  (`Gemfile`) manifests are present, and skipped scopes (nested manifests plus
  npm/yarn workspaces, pnpm workspaces, Cargo workspace members, and Go
  workspaces). The desktop dependency tab and CLI text output report these
  limits. Install and upgrade actions are out of scope: Developaa reports
  declarations and lockfiles and never installs, upgrades, or changes
  dependency files.
- Inspect direct dependencies from `package.json`, `Cargo.toml`, `pyproject.toml`,
  `requirements.txt`, `Pipfile`, `go.mod`, and `composer.json`, and resolved
  versions from root-level `package-lock.json`, `pnpm-lock.yaml` (packages
  section), `yarn.lock` (Classic and Berry), `Cargo.lock`, `poetry.lock`,
  `Pipfile.lock`, and `composer.lock`. Resolved entries mark direct, local
  (Cargo workspace or path; pnpm directory or link; Yarn workspace, portal,
  link, or file; Poetry directory or file; Pipfile path or file; Composer
  path), and transitive packages. Python package names use PEP 503
  normalization and Composer names are lowercase. Custom registries, git
  resolutions, direct URLs, and unconfirmed entries are parsed but not treated
  as public registry identities. `go.sum` is reported without parsing because
  its checksum entries are not a resolved dependency snapshot. The
  inventory itself does not read installed packages. On an explicit local action,
  direct registry-identified npm entries resolved in `package-lock.json`,
  `pnpm-lock.yaml`, or `yarn.lock` are compared with
  `node_modules/<package>/package.json` metadata (name and version only): the
  check rejects symlinked and reparse-point paths, keeps metadata under the
  registered root, caps checked packages at 200, each metadata file at 256 KiB,
  and total reads at 4 MiB, reports match, mismatch, missing, and unverified
  states plus skipped entries and truncation, and performs no network access or
  writes; results stay in the session. pnpm symlink layouts and Yarn Plug'n'Play
  projects have no regular `node_modules` metadata and appear unverified or
  missing. Cargo, Python, and Composer installed state, transitive-package
  installed state, declared-range compatibility, automatic advisory feeds, and
  fixes are not included. The resolved snapshot can be exported as a CycloneDX
  1.5 JSON SBOM to a new local file; package URLs are emitted only for confirmed
  npm, crates.io, PyPI, and Packagist entries, and the export includes no
  license, hash, or advisory data. Direct registry-identified resolved packages
  can be compared with current npm, crates.io, PyPI, and Packagist latest
  releases after explicit confirmation; only package names are sent, results
  stay in the session, and the network check does not verify installed state,
  declared-range compatibility, advisories, or fixes. Registry-identified
  entries can also be checked against OSV.dev after a separate explicit
  confirmation; only package names, versions, and ecosystems are sent, results
  stay in the session, and the advisory check does not prove installed state,
  reachability, or fixes.
- Preview one source file on demand inside a registered project root. The
  viewer is read-only, checks path containment, symlinks, sensitive files,
  encoding, binary content, and size, shows changed-file badges, toggles
  between diff and read-only Monaco source, and offers Open in editor, Back, and
  Close actions. Diff mode is on demand, shows staged, unstaged, and untracked
  sections, and flags binary content and diffs truncated at 256 KiB per section;
  it performs no staging, committing, or other Git writes.
- Workspace metadata search (labeled "Metadata Search" in navigation) searches
  across registered project metadata, bounded diagnostics, declared and
  resolved dependencies, local TCP listening ports, and desktop actions from one
  local view. Results link to registered projects, and matching actions can be
  run directly. The UI states that source files are not indexed and that this is
  not full-text source search. The bounded index is built on demand in the
  desktop host, reports truncation and unavailable stages, never indexes source
  files, never persists, and never contacts the network.

## IDE connector protocol

- The VS Code, JetBrains, and Neovim connectors and the engine negotiate
  protocol version and capabilities during `initialize`, report incompatible
  versions with actionable structured errors, check advertised methods before
  sending, preserve structured JSON-RPC error details, retry `rate_limited`
  requests within a bounded budget, enforce the 8 MiB frame/outbound-buffer
  limit, and reconnect and republish metadata after handshake, heartbeat, or
  socket failures. Connectors send metadata only and never source contents,
  diffs, terminal output, `.env` files, clipboard data, or credentials.
- Each connector may run only one fixed, read-only
  `git --no-optional-locks -C <root> status --porcelain=v2 --branch
  --untracked-files=normal` invocation without a shell for git metadata; no
  other process execution, shell, or project-file modification is allowed.
- The engine applies a per-connection token bucket (default burst 80, 40
  requests/s), returns `-32006` with `retryAfterMs` when over budget, closes
  connections after 20 consecutive rate-limited frames, and bounds the outbound
  write queue to 256 frames with enqueue and write timeouts.
- Connector authors can follow the connector development guide and conformance
  checklist in
  [`docs/protocol/connectors.md`](docs/protocol/connectors.md), and run the
  reusable local conformance kit (`tests/connector-kit.mjs`) through
  `tests/connector-conformance.mjs`. The suite covers the wire protocol and the
  compiled VS Code client, headless Neovim connector, and Java JetBrains core
  via its conformance probe.

## Task-oriented CLI

The `developaa` binary provides read-only engine commands over authenticated
local IPC to the running desktop app or headless engine:

```sh
cargo run -p developaa-daemon --bin developaa -- --help
cargo run -p developaa-daemon --bin developaa -- status
cargo run -p developaa-daemon --bin developaa -- projects --json
cargo run -p developaa-daemon --bin developaa -- doctor
```

- Commands: `status`, `projects`, `project <workspace>`, `diagnostics
  [workspace] [--severity]`, `dependencies <workspace> [--installed]`, `ports`,
  `environment <workspace>`, `api <workspace>`, `database <workspace>`,
  `services`, `open <workspace>`, and `doctor`. Workspace selectors accept an
  exact workspace ID, a path, or a unique name.
- `--json` prints machine-readable JSON for engine commands and is rejected for
  plugin commands. `--runtime-file` or `DEVELOPAA_RUNTIME_FILE` selects a
  non-default runtime handshake file.
- Stable exit codes: 0 success, 1 command/doctor failure, 2 usage or unsupported
  option combination, 3 workspace selector not found or ambiguous, 4 engine
  unavailable, unreachable, or handshake failure.
- Engine commands are read-only over authenticated local IPC: they never print
  the runtime token, write engine data, or contact the network. `dependencies
  --installed` runs the same local npm-only metadata check available in the
  desktop; the network latest-release and advisory checks remain desktop-only.
  `ports` returns raw local TCP listeners without the desktop's managed-service
  `workspaceId`/`script` annotations. `api` reports saved collections,
  environment metadata, and redacted history without API secret values;
  `database` reports password-free profiles and query history with redacted
  errors; `services` lists the desktop's tracked managed processes (empty on a
  headless engine) without stream output or lifecycle control. `open` is a
  local OS action: after resolving the workspace read-only over IPC, it opens
  the validated registered folder in the local file manager without a shell.
  API/database mutations and request/query execution, network checks, source
  viewing, and service controls remain unavailable through the CLI.
- A running desktop or headless engine is required; the CLI is not a second
  engine implementation. Local `developaa plugin` commands remain unchanged and
  do not use the engine connection.
- Shared read-only environment requirement evaluation/probes, project task
  discovery, and listening-port collection live in
  `crates/developaa-environment`, used by both the desktop and the IPC server.

## Developer tools

- Inspect installed Git, Node.js, npm, Python, Rust, and Docker versions, plus
  pnpm/Yarn/Bun/Go when a project declares them; compare declared requirements
  in package.json, version files, and project manifests; and list project
  manifests and discovered runnable tasks from package.json scripts (with the
  detected npm, pnpm, Yarn, or Bun manager from `packageManager` or lockfiles),
  Cargo.toml (build, check, test, run), go.mod (build, test, run), Makefile
  (discovered targets with validated names), and composer.json scripts.
  Comparison is advisory: Developaa never installs, upgrades, or switches
  tools. Requirement results include structured version-manager guidance and a
  concise copyable install/version-switch hint (empty when satisfied); the
  Environment view and project Environment tab show expected, actual, and
  source values, expose the hint with a Copy action, and state next to
  actionable mismatches that probes only check executables on PATH and do not
  activate shell or version-manager overrides.
- Primary views present truthful loading, empty, error, offline, and
  runtime-required states with retry or dismiss actions and stated reasons for
  disabled controls instead of dead ends or false success tones. Navigation
  headings, labels, live status regions, toggle pressed states, dialog
  behavior, focus rings, and keyboard shortcut guards (ignored while typing or
  while a dialog is open) are covered by the accessibility pass; decorative
  icons are hidden from assistive technology.
- Start, restart, and stop project tasks through the package manager or native
  manifest adapter selected above. Task ids are validated server-side against a
  freshly discovered catalog, and commands use fixed argument lists with no
  shell interpolation. Only one managed process per project task is allowed at
  a time; restart stops the previous process tree before relaunching the same
  task, and Stop removes the tree and frees its port. View process IDs, live
  session output bounded to 8 KiB per line with a truncation marker, and recent
  session exits with exit code or signal; failures surface a banner and
  status-bar count, and logs/status survive switching tabs and views. A global
  Services view lists managed processes, runnable tasks, recent exits, and
  session output across projects. Output stays in memory for the current
  session by default. Optional local persistence is off by default; when
  enabled, credential-like values are redacted before sanitized output is
  written to bounded per-workspace local files (up to 500 lines and 256 KiB
  retained per workspace, compacted at twice the limit), with visible retention
  and clear controls and cleanup when a project is removed. Exit records remain
  session-only. Stop, project removal, and app shutdown terminate managed
  process trees.
- Run an explicit HTTP health probe from the service view. The URL must be an
  absolute HTTP/HTTPS URL without embedded credentials; the probe sends one GET,
  does not follow redirects, times out after 5 seconds, reads and discards at
  most 64 KiB of body, and reports only the HTTP status, timing, and timestamp
  for the session. Response headers and bodies are not shown, stored, or
  logged, and probe results do not change managed-service listener health.
- Inspect Docker containers on explicit action using the installed Docker CLI
  and its configured daemon (latest 100 containers, 10-second timeout, bounded
  output). The snapshot displays container name, image, state, status, ports,
  and Compose project/service labels, and attributes a container to a registered
  project only when the Compose working-directory label matches that project
  root. Separate confirmed start, stop, and restart controls validate the action
  and a 12–64-character hex container ID, run fixed Docker CLI arguments without
  a shell with a 20-second timeout and bounded output, and keep results
  session-only. Developaa does not read container logs, run `exec`/`rm`, or run
  Compose files; listing and controls contact the configured Docker daemon,
  which may be remote.
- Inspect local TCP listeners and correlate services by managed process ID and
  descendant process tree (falling back to exact-PID matching when parent data
  is unavailable), surfacing attributed ports next to the service with an
  Open-in-browser action that validates the address/port before opening the
  system default browser. The service view reports `Listening on :<port>` or
  `No listener observed` from local listener correlation and shows when listener
  inspection is unavailable; explicit HTTP health probes are separate
  point-in-time checks.
- Save API requests in collections and folders, define environments with
  non-secret variables and secret variable names, and inspect a bounded request
  history of redacted URLs, status, timing, and redacted errors. Secret values
  are stored only in the operating system credential store, never in project
  files or the local engine database, and are resolved only when an explicit
  send is submitted. Authentication helpers reference environment variables for
  Bearer tokens, Basic passwords, and API-key headers. Collection and
  environment metadata can be merged from a versioned local export or written
  to a new export file; neither operation includes secret values or history,
  and imports never overwrite existing items.
- Send explicit HTTP/HTTPS API requests with headers and bodies; inspect status,
  response headers/body, and elapsed time. Marked sensitive headers must use
  variable placeholders, and saved or resolved URLs reject embedded credentials.
- Save workspace-scoped PostgreSQL, MySQL, and SQLite connection profiles,
  inspect a bounded schema tree, browse bounded local query history, and run
  explicit read-only `SELECT`, `WITH`, and `EXPLAIN` queries with timeouts and
  row/cell limits. PostgreSQL and MySQL profiles keep passwords only in the
  operating system credential store and use `READ ONLY` transactions; SQLite
  profiles point to an absolute local file opened read-only with
  `SQLITE_OPEN_READONLY` semantics and never store a password. A dialect-aware
  single-statement check rejects multiple statements, unterminated strings or
  comments, MySQL executable comments, and MySQL `SELECT ... INTO OUTFILE` or
  `DUMPFILE`. Saved URLs reject embedded passwords, fragments, and unsafe
  options, and passwords never appear in saved profile URLs or the engine
  database. An explicit Cancel button while a query is running stops the active
  query (PostgreSQL `pg_cancel_backend`, MySQL `KILL QUERY` over a separate
  same-profile connection, or SQLite's local interrupt handler) and records a
  `cancelled` history entry; existing read-only limits and timeouts are
  unchanged. Query result snapshots can be exported as CSV or versioned JSON to
  a new file without connection metadata. Writes and migrations are outside the
  boundary.
- Run a local unified security scan over bounded project text files: built-in
  rules catch private key blocks, likely credentials, cloud credential markers,
  and disabled TLS verification without displaying matched values, while
  eligible installed security extensions add declared rules (the first-party
  `security-xss` plugin contributes five XSS rules). Findings include source,
  rule, file, line, severity, message, remediation, and optional bounded
  extension evidence; the host validates and attributes findings,
  deduplicates them, caps the report at 500, and reports per-source status
  (`ran`, `disabled`, `not-granted`, `failed`, `skipped`) plus truncation.
  Disabled/not-granted sources are opt-outs; failed/skipped/truncated sources
  mark partial coverage. The desktop Security view/project Security tab and
  local CLI `developaa security scan <workspace> [--json]` share this report.
  Scanning reads at most 5,000 files (1 MiB each, depth 12), skips symlinks and
  ignored dependency/build directories, and makes no network request; results
  stay in the session/CLI output, and scan audit entries contain no payloads,
  file lists, source text, or findings.
- Review a bounded, sanitized preview of the latest rotating application log,
  then save that exact preview to a new path the developer chooses. Credential-like
  values are redacted, existing files are not overwritten, and nothing is uploaded.

## Plugin development tools

Developaa has a local plugin workflow based on Wasmtime WASM components. The
host validates `.dap` packages and hashes, validates v1 capability request and
response payload schemas, stores capabilities granted per plugin, applies
fuel/memory/table/payload limits, enforces a 64-call
per-invocation host capability quota and a two-second per-call host-handler
deadline with audited timeout, panic, and excess-call failures, and provides
only registered host capabilities. WASI runs without filesystem preopens,
inherited streams, environment variables, arguments, or TCP/UDP access.
`plugin pack` and `plugin build` write deterministic archives (canonical
`manifest.json` first, declared files in sorted path order, fixed 1980-01-01 ZIP
timestamps, Deflated level 6, and Unix mode `0644`); `plugin sign` rewrites the
same canonical layout and appends `signature.json` last, so re-signing varies
only with `signedAt` and the signature.

The desktop Extensions view and CLI can install, list, run, enable, disable,
update, roll back, and uninstall local plugins. Signed installs pin the plugin
ID's local Ed25519 signer; later installs and updates require the same key
unless `plugin trust-signer` explicitly replaces the pin, and removing the last
installed version clears it. Updates preserve grants for capabilities that
remain requested, report new permission requests for approval, and keep
previously declined capabilities declined. Three first-party plugins exercise
workspace/diagnostic reads, Git status/notification/UI contributions, and
security scanning with five XSS rules. A Rust guest SDK crate and a plugin
template are included in the repository.

A security extension declares a bounded `security.rules` catalog (1–64 rules)
and requests all four high-risk capabilities: `security.scan.context`,
`security.files.list`, `security.file.read`, and `security.findings.report`.
Security-prefixed capabilities without a contribution are rejected. Normal
`run` remains under ordinary limits (10M fuel, 5-second guest timeout, 30-second
worker deadline, 64 calls) and exposes only an inactive
`security.scan.context` response; normal runs cannot read scan files. During an
explicit scan, each eligible active installed version (valid package, enabled,
saved grants consistent, all four capabilities granted, publisher trust
accepted) runs in its own isolated scan-mode worker with 100M fuel, 30-second
guest wall-clock, 60-second worker deadline, `min(files*2+256, 20000)` calls,
and at most 1,000 finding events. Scan mode registers only the four security
handlers: the worker receives the bounded scan file list, may lazily read only
listed regular UTF-8 files (<=1 MiB) inside the canonical project root with
symlink/escape/binary rejection, and reports findings only for declared rule
IDs and listed files. Findings are validated in both worker and parent,
attributed to declared rule metadata, deduplicated by fingerprint, and capped
at 500 with truncation flagged. Per-source status is reported independently;
disabled/not-granted sources are opt-outs and failed/skipped/truncated sources
mark partial coverage. Scan audit entries record action/outcome/bounded failure
detail only, never payloads, file lists, source text, or findings.

The host validates v1 request payload schemas before dispatch and handler
response schemas before returning a result: read capabilities accept only an
empty JSON object, `notifications.create` accepts only bounded `title` and
`message` strings, missing or unexpected response fields fail the call and are
audited, and manifest UI contributions cannot be host-called. `git.status.read`
responses include only documented Git fields, defaulting counts to zero and
`changedFiles` to `[]`, and omit `changedFileDetails`, `recentCommits`, and
other project fields. The
[plugin developer guide](docs/plugins/README.md) covers scaffolding, packaging,
signing, signer pinning, installation, security extension scanning, testing,
and the v1 manifest and capability reference.

```sh
cargo run -p developaa-daemon --bin developaa -- plugin --help
cargo run -p developaa-daemon --bin developaa -- plugin keygen developer.key
cargo run -p developaa-daemon --bin developaa -- plugin sign \
  plugin.dap --key developer.key --output plugin-signed.dap
cargo run -p developaa-daemon --bin developaa -- plugin trust-signer plugin-signed.dap
cargo run -p developaa-daemon --bin developaa -- plugin audit --limit 50
node scripts/build-internal-plugins.mjs
node tests/plugin-cli-e2e.mjs
```

Local Ed25519 signatures are verified when present and the first signed install
pins that developer key for the plugin ID; a different signer requires an
explicit `plugin trust-signer` replacement. The first version of a
plugin can be side-loaded unsigned; installing another version requires a
signature. A package signature and local pin check the manifest, declared file
hashes, and local signer continuity, not the publisher's identity or revocation.
The host also records installs, updates, rollbacks, signer pin changes,
enable/disable, uninstalls, run/scan outcomes, and capability denials in a local
JSONL audit log that can be inspected or exported. The SDK and schemas are
present in the repository but are not published to a public registry. There is
no plugin registry or marketplace.

## Runtime and privacy

- The desktop uses an embedded Rust engine. A headless daemon is available for
  local workflows; only one engine can own a storage directory at a time. A
  second desktop launch focuses the running window.
- IDE communication uses authenticated JSON-RPC over a Windows named pipe or
  Unix domain socket with protocol version negotiation, capability discovery,
  structured errors, per-connection rate limits (advertised before use), and
  bounded framing/write queues. The read-only task-oriented CLI uses the same
  authenticated local IPC surface to request status, project, diagnostic,
  dependency, environment, port, saved API/database metadata with redacted
  history, and desktop managed-service snapshot reads from the running engine;
  it never prints the runtime token, exposes secret values or passwords, writes
  engine data, or contacts the network. Its `open` command launches the local OS
  file manager only after resolving a registered workspace over read-only IPC.
  Local plugin lifecycle commands remain local and reject `--json`; local
  `security scan <workspace>` supports text/`--json`, resolves the workspace
  through a reachable engine or local Core storage fallback, and runs the shared
  bounded scan with local plugin/trust stores without exposing source contents
  over IPC or writing engine data.
- Project data stays local. There is no account, telemetry endpoint, or
  background upload path.
- API requests, database connections, explicit HTTP health probes, and container
  inspection or confirmed lifecycle controls happen only after an explicit
  action. Service output is in-memory for the session by default; opt-in
  persisted service logs stay in local app data, are stored unencrypted,
  sanitized before writing, bounded and clearable. Container inspection/control
  results and health-probe results are session-only. Database connection details
  remain session-only. Logs remain local unless the developer exports and shares
  them.

## Build and run

Requirements: Rust 1.97+, Node.js 20+, and npm 10+. For the desktop shell, use
the platform's Tauri prerequisites.

```sh
(cd extensions/vscode && npm ci)
cd apps/desktop
npm ci
npm run tauri:dev
```

For the headless engine and CLI:

```sh
cargo run -p developaa-daemon
cargo run -p developaa-daemon --bin developaa -- --help
```

## Current release gates

Hosted CI runs formatting, Clippy, Rust and desktop tests, the connector
builds (VS Code extension and JetBrains core/probe), deterministic VSIX
packaging tests, diagnostic coverage-state checks, version-display checks
(`tests/version-display.test.mjs`), a headless browser UI smoke test for
connector and update states, IPC/CLI smoke tests, the
connector conformance suite (VS Code, Neovim, and JetBrains core/probe), plugin
platform tests, and the M1 performance gate on Windows, macOS, and Linux. It
also builds unsigned MSI/NSIS, DMG, and DEB packages and
runs clean-install smoke jobs that install, launch, authenticate, register and
remove a temporary project, then uninstall. The MSI, DMG, and DEB smoke jobs
pass on all three platforms. The in-app connector install flow was also
exercised through the real desktop UI on a fresh data directory on Windows with
a real VS Code CLI/extension; clean-machine interactive verification remains
pending. The manual-only update check and checksum-verified download flow was
exercised through the real debug desktop UI on Windows against a loopback
release fixture (up-to-date, available, download progress, verified download,
restored ready state, file-manager reveal, tampered payload rejection, HTTP
error, and ready state clearing); a real update across two published builds and
clean-machine verification remain pending.

The task catalog and service runner were exercised through the same real debug
Tauri UI on Windows with a fixture Node+Cargo Git repository: npm and Cargo task
discovery, dev server start, descendant-process port attribution and the
Open-in-browser button, logs across navigation, status-bar running/failed
indicators, restart with a new PID, failing script exit code/stderr, Cargo
output, Stop, project removal, and app shutdown (each freeing the port). The
editor loop was exercised in the same real UI with a fake editor CLI shim and
fixture diffs: `--reuse-window --goto <path>:line:column` from diagnostics,
`--reuse-window <path>` from preview/Git rows, staged/unstaged/untracked,
binary, and truncated (256 KiB) diffs, preview staged/unstaged badges,
read-only Monaco source toggle, Back/Close, inspection-only Git copy, and
Metadata Search labels/scope; a second launch with editor CLIs hidden verified
the OS file-manager fallback. With locally installed real pnpm 12.31.0, Yarn
1.22.22, Bun 1.5.0, Go 1.27.5, GNU Make 4.4.1, PHP 8.6.1, and Composer 2.11.4,
a second real-UI run verified lockfile-detected pnpm/Yarn/Bun task catalogs,
smoke scripts exiting 0, long-running pnpm/Yarn/Bun HTTP tasks with port
attribution and Stop freeing the port, and Go/Make/Composer tasks exiting 0
with marker output; desktop service-runner smoke tests launched all seven real
toolchains when on PATH. Copy-path-on-failure fallback is covered by the
mocked-IPC Chromium UI smoke and Rust tests rather than by forcing both OS
launches to fail in the real app. A separate real debug-UI run on Windows with
an isolated identifier and fresh data directory installed `security-xss` with
its four security grants and verified the unified Security view and project
Security tab: built-in plus extension findings and rules, built-in secret
redaction, disabled and not-granted opt-outs without scan audit, and a
tampered-package failed source with partial coverage and bounded failed scan
audit. Non-Windows real-UI runs and clean-machine verification remain
unverified.

The tag-driven release workflow is configured to add Windows Authenticode
signing, macOS Developer ID signing and notarization, SHA-256 checksums, and
GitHub build provenance, and, once credentials are configured, it creates a
draft release for manual verification. The first public build is the unsigned
[`v0.1.0-preview.1`](https://github.com/ACT91/Developaa/releases/tag/v0.1.0-preview.1)
Windows/Linux preview. No signed release has been published, no paid signing
credentials are configured, and the signing path has not been validated.
Windows signing is blocked: the free SignPath Foundation program declined the
application on 2026-12-14 for insufficient public visibility and invited a
reapplication as the project grows; macOS signing requires the paid Apple
Developer Program and is deferred. The manual workflow can prepare later
unsigned previews. Windows x86_64, Apple Silicon macOS, and Ubuntu 24.04+
x86_64 are the currently built targets; Windows x86_64 and Linux x86_64 are the
platforms claimed for normal installation and in-app update checks, while Apple
Silicon macOS is built/smoke-tested in CI only, is not published, and is
reported unsupported for in-app updates. Intel macOS, Linux ARM64, RPM, and
AppImage are not produced.

Upgrades preserve the local data directory, and storage migrations create a
pre-migration backup. Preview Settings offers a manual-only update check and
checksum-verified download (Windows x86_64 and Linux x86_64 only) that never
installs or executes the installer; signed auto-install and update channel
support do not exist yet, so installation remains manual. A real
installer-over-installer update run preserving data across two published
packages remains outstanding. See
[release engineering](docs/release/README.md) for the platform matrix, release
checklist, rollback limits, and outstanding release gates.

The log export shows a bounded, sanitized preview and saves exactly that
reviewed content to a new path the developer chooses. The plugin-audit export
uses the same new-file-only rule and refuses destinations inside application
data. Nothing is uploaded; the
[security review](docs/security/review.md) records controls and accepted risks.
Suspected vulnerabilities go through the private process in
[SECURITY.md](SECURITY.md). The
[external review packet](docs/security/external-review/README.md) is prepared,
but no independent review has been completed.

Local package signatures, per-plugin local signer pinning with explicit
replacement, plugin update/rollback, lifecycle audit logs, a guest
wall-clock timeout, a two-second per-call host-handler deadline with worker-thread
dispatch, a 64-call per-invocation host capability quota, v1 request/response
schema validation with `git.status.read` sanitization, in-process adversarial
runtime fixtures for denied host calls, timed-out or panicking handlers,
malformed request/response payloads, excess calls, resource limits, traps, and
blocked filesystem/network access, and same-user worker-process containment for
CLI/desktop plugin invocations are implemented. Each CLI/desktop invocation
re-executes the host executable in hidden worker mode, validates bounded
JSON/NDJSON protocol events, and enforces a 30-second default hard parent
deadline that kills and waits for the worker; a normal worker exits after its
final event, terminating detached timed-out handler threads. This is process
containment, not an OS sandbox: the worker has the user's filesystem and
network reachability. Trusted plugin publisher identity, verified publisher
rotation or revocation, an OS-level sandbox beyond same-user worker-process
containment, individual cancellation of a timed-out handler inside a live
process, an independent security review (packet prepared, no reviewer engaged),
and the external Developer Preview remain before a public plugin ecosystem.
Marketplace work is gated on that preview.
