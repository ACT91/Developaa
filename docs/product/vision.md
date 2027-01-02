# Product direction

**One workspace for the state of your development environment.**

> **Document status:** Product direction and current scope. The application has a
> working local foundation: project intelligence, environment inspection, npm
> service management, HTTP and database inspectors, a local security scan, a
> read-only source viewer, and metadata connectors for VS Code, JetBrains, and
> Neovim. Items marked **planned** are not implemented. No dates, delivery commitments, benchmarks,
> screenshots, or demo data are implied.

## 1. Position

Developaa is a local-first desktop workspace for understanding and operating the
tools around a software project. It is not an IDE, a cloud developer portal, a
hosted AI service, or a general-purpose terminal.

It connects to the developer's existing tools, gives their metadata one local
project identity, and brings common local workflows into the same application:
environment inspection, service control, API requests, database queries, and
security checks.

The product claim is not that one application replaces every specialist tool.
The claim is that the context between those tools should not have to be
reconstructed by hand.

## 2. The fragmentation problem

A modern workflow is a collection of tools with separate state. The IDE knows
diagnostics. The terminal knows running services. Docker Desktop knows
containers. A version manager knows runtimes. An API client knows requests. A
database client knows schemas. Logs, dependency findings, and runtime state each
live somewhere else.

Each tool may be good on its own. The problem is the seams:

- configuration is duplicated across tools;
- credentials live in separate stores;
- history is fragmented;
- the same project has several identities: an IDE workspace, a git repository, a
  compose project, a database name, an API collection;
- cross-tool questions require manual reconstruction.

### A concrete case

A developer is working on a React frontend with a Node.js API, PostgreSQL, and a
Docker Compose stack. A checkout request fails.

The IDE reports a TypeScript diagnostic. The terminal shows the API restarting.
The API client returns a 500 from a stale local port. The database client shows
the right schema, but the running migration is unclear. Git shows a large diff
without indicating what matters. A dependency scanner reports an advisory that
may be unrelated. An AI assistant receives a manually assembled summary with no
access to local runtime state.

No single tool is responsible for the whole picture. A shared local environment
could be.

### Why existing categories do not close the gap

- **IDE built-ins** are strong inside one editor and workspace, but do not own
  service control, API collections, database browsing, or cross-tool context.
- **Cloud developer portals** require accounts, network access, and data
  movement that many developers do not want for local work.
- **Point tools** solve one category well but add another configuration surface
  and another place where context drifts.
- **AI assistants** are useful in conversation, but context is usually assembled
  manually and disconnected from local runtime state.

Developaa does not need to win each category. It needs to make local project
context shared, inspectable, and privacy-preserving across categories.

## 3. Product principles

1. **Local-first by default.** Core workflows must run on the developer's machine
   without an account or a cloud dependency.
2. **One local project identity.** Diagnostics, git state, activity, scripts,
  requests, and future capability data should attach to the same project.
3. **Evidence over magic.** Health scores, findings, and status must be
   explainable and must never be fabricated.
4. **Thin integrations, not lock-in.** Connect existing tools rather than
   replacing or forking them.
5. **Explicit boundaries.** Metadata collection, source viewing, network access,
   process execution, and AI context each require a documented boundary.
6. **Offline-safe presentation.** Fonts, icons, and source assets are bundled. No
   CDN is required at runtime.
7. **Progressive delivery.** Ship a narrow vertical slice and expand only when
   the foundation is real.
8. **Developer ownership.** Local data can be inspected and removed. No hidden
   telemetry.

## 4. How a developer uses it

### Step 1 — Open a project

The developer opens a project directory through a connected IDE. Developaa
registers the workspace and identifies languages, frameworks, manifests,
package scripts, git state, and available runtime information. Registration
normalizes the path and derives a stable workspace identity, so the desktop and
the connector converge on one record for the same folder. The engine collects
git state with the local git executable when a project is registered or
refreshed, even if no IDE is attached.

**Current:** available through the VS Code, JetBrains, and Neovim connectors.
Manual registration, refresh, and removal from the desktop are also supported. Removal stops managed
processes for that project before deleting its engine records; project files are
not touched.

### Step 2 — Understand the environment

The desktop probes installed Git, Node.js, npm, Python, Rust, and Docker versions
for a selected workspace. It lists manifests at the project root and discovers
runnable tasks from `package.json` (using the detected npm, pnpm, Yarn, or Bun
manager), `Cargo.toml`, `go.mod`, `Makefile`, and `composer.json`. A dependency inventory reads direct declarations
from supported manifests and resolved versions from root-level
`package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, `Cargo.lock`, `poetry.lock`,
`Pipfile.lock`, and `composer.lock`, and shows package, requirement, scope,
resolved version, and source file.

**Current:** environment profiles compare declared requirements with versions
on `PATH`, and dependency inventory links direct declarations with resolved
versions. An explicit local action compares direct registry-identified npm
entries resolved in `package-lock.json`, `pnpm-lock.yaml`, or `yarn.lock` with
`node_modules/<package>/package.json` metadata (name and version only), subject
to path-containment, symlink/reparse-point rejection, and size limits; it uses
no network and writes nothing. Cargo, Python, and Composer installed-package
verification, pnpm symlink layouts, Yarn Plug'n'Play, declared-range
compatibility, automatic advisory feeds, runtime installation, and version
switching are not implemented. Direct registry-identified resolved versions can
be compared with current npm, crates.io, PyPI, and Packagist latest releases
after explicit confirmation, and resolved entries with a confirmed registry
identity can be checked against OSV.dev after separate explicit confirmation.
`go.sum` is reported without parsing because its checksum entries are not a
resolved snapshot.

### Step 3 — Run and monitor services

Discovered project tasks can be started, restarted, and stopped from the
desktop, using the detected package manager for package scripts and fixed
command adapters for Cargo, Go, Make, and Composer. Developaa associates each
process with its project, allows one managed process per project task at a
time, shows PID and start time, captures stdout and stderr with an 8 KiB
per-line bound and truncation marker, records recent session exits with exit
code or signal, and can stop the process tree. A global Services view and a
status-bar indicator keep running and failed tasks visible across navigation.
A local port view lists TCP listeners and attributes listeners owned by a
managed process or its descendants (falling back to exact-PID matching when
parent data is unavailable); the service view derives listener health from that
correlation and offers an Open-in-browser action after URL validation.

**Current:** package scripts (npm, pnpm, Yarn, or Bun), Cargo, Go, Make targets,
and Composer scripts are discovered; task ids are validated against a freshly
discovered catalog and launched with fixed arguments and no shell. Generic
user-defined custom commands remain out of scope. Output stays in memory by default, with optional
local persistence that is off by default, stores sanitized bounded logs per
workspace, and is clearable and removed with the project. Process-exit records
remain session-only. Docker containers can be inspected on explicit action
through the installed Docker CLI (latest 100, 10-second timeout, bounded
output); matching to registered projects uses exact Compose working-directory
labels, and results stay in the session. Separate confirmed start, stop, and
restart controls validate the action and a 12–64-character hex container ID, use
fixed Docker CLI arguments without a shell (20-second timeout, bounded output),
and keep results session-only. Explicit HTTP health probes send one GET to a
validated HTTP/HTTPS URL without embedded credentials, disable redirects, time
out after 5 seconds, discard at most 64 KiB of body, and show only session
status/timing metadata without changing listener health. Container logs,
`exec`/`rm`, Compose launch, arbitrary commands, and cross-session exit history
are not implemented. A Docker context pointing at a remote daemon means explicit
listing and control actions contact that daemon. A broken task
can be investigated beside its output, its listeners, and project metadata.
Stop, project removal, and app exit terminate managed process trees.

### Step 4 — Inspect APIs

Send GET, POST, PUT, PATCH, DELETE, and HEAD requests with headers and a body.
Inspect status, headers, response body, and elapsed time.

**Current:** available. Saved collections, folders, requests, environment
profiles, authentication helpers, redacted request history, keyring secrets, and
local metadata import/export are implemented.

### Step 5 — Inspect a database

Connect to PostgreSQL, MySQL, or SQLite, read schema metadata, and execute
read-only `SELECT`, `WITH`, and `EXPLAIN` statements with bounded results and
timeouts.

**Current:** PostgreSQL, MySQL, and SQLite are supported read-only drivers.
Saved profiles, a schema tree, bounded query history, read-only queries,
explicit cancellation of the running query, and CSV/JSON result export are
implemented. Writes and migrations are not implemented.

### Step 6 — Monitor code and development activity

IDE connectors publish diagnostics, git status, workspace metadata, and active
file identity over authenticated local IPC. The desktop consolidates this into a
dashboard, project views, diagnostics, and git activity. Changed files open a
read-only staged/unstaged/untracked diff (bounded to 256 KiB per section with
binary and truncation indicators), and diagnostics, previews, and Git rows can
open the validated location in a detected VS Code-family editor CLI, falling
back to the OS file manager and then clipboard copy on failure.

**Current:** VS Code, JetBrains, and Neovim connectors; metadata only. Git stays
inspection-only: staging, committing, branch switching, and history writes remain
in the IDE or terminal. Source files are not indexed for search.

### Step 7 — Inspect security problems

A local unified scan checks bounded project text files with built-in rules for
private key blocks, likely credential assignments, cloud credential markers, and
disabled TLS verification, and with installed active security extensions such as
the first-party XSS pattern plugin. Findings identify source, rule, file, line,
severity, message, remediation, and optional bounded evidence. Built-in findings
never show the matched secret value; extension findings contain only bounded
message/evidence text reported by that extension.

**Current:** available as a bounded local scan, not a full security audit. The
security report shows per-source status (`ran`, `disabled`, `not-granted`,
`failed`, `skipped`), rule metadata, file/truncation limits, and partial
coverage when a source fails, is skipped, or is truncated; disabled and
not-granted sources are opt-outs. The desktop Security view/project Security tab
and `developaa security scan <workspace>` share the same report. The resolved
dependency inventory can be exported as a CycloneDX 1.5 SBOM, direct resolved
versions can be compared with current npm, crates.io, PyPI, and Packagist latest
releases, and registry-identified entries can be checked against OSV.dev, each
on an explicit, confirmed action. Direct registry-identified npm entries
resolved in `package-lock.json`, `pnpm-lock.yaml`, or `yarn.lock` can also be
checked against local `node_modules` metadata on an explicit local action with
no network access. Package reachability analysis and broader advisory
intelligence are planned.

## 5. Capability areas

| Area | Status | Current scope |
| --- | --- | --- |
| Project Intelligence | Available | Dashboard, diagnostics, engine-collected git state, activity, health score, project views |
| Environment Inspector | Available | Toolchain probes with declared-requirement comparison, manifests, and discovered project tasks (package scripts with detected manager, Cargo, Go, Make, Composer) per workspace; no install or switch |
| Dependency Inventory | Available | Direct declarations from seven manifest formats plus resolved versions from `package-lock.json`, `pnpm-lock.yaml` (`packages` section), `yarn.lock` (Classic and Berry), `Cargo.lock`, `poetry.lock`, `Pipfile.lock`, and `composer.lock`; direct, local, and transitive markers; explicit local npm-only installed-state check for direct registry-identified entries (no network or writes); CycloneDX 1.5 SBOM export; explicit OSV.dev advisory lookup; explicit npm/crates.io/PyPI/Packagist latest-release comparison for direct resolved versions; Cargo, Python, and Composer installed state, declared-range compatibility, `go.sum` parsing, and fix data not checked |
| Services & Process Output | Available | Discovered package-manager/Cargo/Go/Make/Composer tasks, duplicate-start guard, process metadata, global Services view and status-bar indicator, bounded session stdout/stderr, opt-in bounded local persisted logs with retention/clear controls, restart, exit/failure status, descendant-process port attribution and open-in-browser, cleanup on stop/project removal/app exit, explicit HTTP health probes, and Docker container inspection with confirmed start/stop/restart controls and exact Compose working-directory attribution; no container logs, `exec`/`rm`, or Compose launch |
| Metadata Search | Available | Bounded local in-memory index over project metadata, diagnostics, declared and resolved dependencies, local TCP listeners, and desktop actions, with truncation/failure reporting and project links; source files are not indexed and the UI states this is not full-text source search |
| Local Ports | Available | TCP listeners with process metadata and managed-service correlation by exact PID or descendant process tree (exact-PID fallback when parent data is unavailable) |
| API Inspector | Available | HTTP/HTTPS requests, collections, environments, keyring secrets, redacted history, import/export |
| Database Inspector | Available | Keyring-backed PostgreSQL and MySQL profiles, path-based read-only SQLite profiles, schema tree, bounded history, read-only queries with explicit cancellation, CSV/JSON result export |
| Git Workspace | Partial | Branch, upstream, file states, a bounded commit sample, read-only staged/unstaged/untracked diffs with binary/truncation indicators, and open-in-editor at validated project locations; the Git tab is inspection-only, so staging, committing, and branch switching remain in the IDE |
| Security Inspection | Partial | Unified bounded local scan with built-in credential/TLS rules plus installed active security extensions (including five XSS rules from `security-xss`), host-validated/attributed findings, per-source status and partial-coverage reporting, desktop/CLI shared report, and 500-finding cap; advisory lookup is a separate dependency action; broader advisory intelligence is planned |
| Extension Platform | Partial | Local Wasmtime host, Rust SDK, plugin CLI/template, permissions, local signing/publisher trust, worker containment, three internal plugins, security rule/capability scan contribution, and unified findings; public registry, marketplace, public publisher identity, and OS sandbox remain planned |
| AI Integration | Planned | No provider or context assembly surface |
| CLI | Available (read-only) | Read-only engine commands (`status`, `projects`, `project`, `diagnostics`, `dependencies`, `ports`, `environment`, `api`, `database`, `services`, `doctor`) over authenticated local IPC with JSON output and stable exit codes, plus local OS file-manager `open` after read-only workspace resolution, local plugin lifecycle commands, and local `security scan <workspace>` (workspace resolution via IPC when reachable, else local Core fallback; text/`--json`); no API/database mutations or query execution, service controls, network dependency checks, or source viewing; `ports` omits desktop managed-service annotations and `services` is empty on a headless engine |
| Additional IDE connectors | Available | JetBrains (IntelliJ Platform 2024.3+) and Neovim (0.10+) metadata connectors |

### 5.1 Project intelligence

The engine normalizes diagnostics from the connector, deduplicates findings,
tracks git state and active-editor activity, computes an explainable health score,
and exposes a cross-project priority queue. Git state can be collected directly
with the local git executable, and project identity is derived from the
normalized path so repeated registration does not create duplicate workspaces.

The health score is a triage aid, not a quality verdict. The product should show
the evidence behind a summary, not a score in isolation.

### 5.2 Environment inspection

The environment surface answers a narrow, concrete question: what does this
workspace expect, and what is actually installed?

It reports fixed tool probes, manifests, and discovered runnable tasks, and
compares declared requirements with versions on `PATH`. Package scripts use the
manager detected from `packageManager` or lockfiles (npm, pnpm, Yarn, or Bun);
Cargo, Go, Make, and Composer tasks are discovered from their manifests. It
does not install, switch, or pin runtimes. Requirement results carry structured
version-manager guidance and copyable install/switch hints, and the UI states
that probes only inspect executables on PATH and do not activate shell or
version-manager overrides. Runtime installation and version switching remain
future work and should be introduced only with clear versioning and rollback.

The dependency inventory is a declaration and lockfile view, not a package
manager. It reads direct declarations from supported manifests, labels their
scope, and links them to resolved versions from `package-lock.json`,
`pnpm-lock.yaml` (`packages` section), `yarn.lock` (Classic and Berry),
`Cargo.lock`, `poetry.lock`, `Pipfile.lock`, and `composer.lock`. Coverage is
explicitly root-only: the UI and CLI list checked ecosystems and skipped
ecosystems/scopes (Maven/Gradle/Bundler root manifests, nested manifests,
npm/yarn and pnpm workspaces, Cargo workspace members, and Go workspaces).
Install and upgrade actions are not supported; Developaa reports declarations
and lockfiles only and never changes dependency files. The resolved
snapshot can be exported as a CycloneDX 1.5 JSON SBOM to a new local file;
package URLs are derived conservatively from lockfile entries and emitted only
for confirmed npm, crates.io, PyPI, and Packagist identities, and the export
carries no license, hash, installed-state, or advisory data. On separate
explicit actions, the desktop asks for confirmation and either compares direct
registry-identified resolved versions with current npm, crates.io, PyPI, and
Packagist latest releases, sending only package names, or checks
registry-identified entries against OSV.dev, sending only package names,
versions, and ecosystems. A separate explicit local action checks direct
registry-identified npm entries resolved in `package-lock.json`,
`pnpm-lock.yaml`, or `yarn.lock` against `node_modules/<package>/package.json`
metadata: it reads only the matching package name and validated version, rejects
symlinked and platform reparse-point paths, keeps metadata under the registered
root, caps checked packages at 200, each metadata file at 256 KiB, and total
reads at 4 MiB, reports match, mismatch, missing, and unverified states plus
skipped entries and truncation, uses no network, and writes nothing. The
read-only task-oriented CLI exposes the dependency inventory, the local npm
installed-state check, environment inspection, port listing, saved API/database
metadata with redacted history, and the desktop managed-service snapshot through
the same engine and shared crates; it does not expose the confirmed network
checks, requests/queries, mutations, or service controls. Cargo, Python, and Composer installed
state, transitive-package installed state, pnpm symlink layouts, Yarn
Plug'n'Play, declared-range compatibility, `go.sum` parsing, automated advisory
feeds, reachability, and fix guidance remain future work.

### 5.3 Services and logs

Service management targets discovered project tasks: package scripts run
through the detected npm, pnpm, Yarn, or Bun manager, and Cargo, Go, Make, and
Composer tasks run through fixed native adapters. The requested task id is
revalidated against a freshly discovered catalog, and commands use fixed
argument lists with no shell interpolation. It is deliberately bounded: the
desktop will not run arbitrary shell commands or attach to unknown processes.

The service view shows managed process state, allows restart, and captures
stdout/stderr for the current session with an 8 KiB per-line bound; longer lines
end with a truncation marker. Recent exits with exit code or signal are held
for the current session only. Local persistence is opt-in and off by default:
when enabled, credential-like values are redacted before output is written to
bounded per-workspace JSONL files in local app data (up to 500 lines and 256 KiB
retained per workspace, compacted at twice the limit). The view displays these
retention limits with clear controls; disabling persistence stops new writes
without deleting existing logs, and project removal deletes that workspace's
persisted logs. Persisted logs are not merged into the application log export
and are not uploaded. Docker container inspection is explicit: the desktop runs
`docker ps` with fixed arguments through the installed Docker CLI (latest 100
containers, 10-second timeout, bounded output), shows name, image, state,
status, ports, and Compose labels, and attributes containers to registered
projects only when the Compose working-directory label matches the project root.
The listing is read-only, does not read container logs, and keeps results in
memory. Separate start, stop, and restart controls require UI confirmation,
validate a 12–64-character hex container ID, run fixed Docker CLI arguments
without a shell with a 20-second timeout and bounded output, and keep results
session-only. If the Docker CLI context points to a remote daemon, these
explicit listing and control actions contact it. Container logs, `exec`/`rm`,
and Compose launch are not implemented. Explicit HTTP health probes send one GET
to a validated HTTP/HTTPS URL without embedded credentials, disable redirects,
time out after 5 seconds, discard at most 64 KiB of body, and show session
status/timing metadata without changing the listener health below. The CLI
`services` command lists the desktop's tracked process metadata (PID, workspace,
script, start time, running/orphaned state) read-only and returns an empty list
on a headless engine; it does not control processes or read captured output.

Listener health in the service view is derived from tracked process liveness
and local port attribution below; when port inspection is unavailable, the view
says so instead of guessing. Explicit HTTP health probes are point-in-time
checks and do not change those labels. Local port inspection complements the
service list with the operating system's listening TCP sockets. It reports
address, port, process name, and PID, and attributes a listener to a managed
service when its PID matches the tracked process or a descendant found through
the process-parent map (falling back to exact-PID matching when parent data is
unavailable). Attributed ports appear next to the service with an Open action
that validates the loopback/address and port before opening the system browser.
It does not capture traffic, scan remote hosts, or infer conflicts.

### 5.4 API inspector

The API inspector is a direct HTTP client for development. Requests are explicit
user actions and are not proxied by Developaa. It supports saved collections,
folders, requests, environment variables, authentication helpers referencing
environment variables, keyring-backed secret values, redacted request history,
local import/export of collection and environment metadata, response inspection,
and timing.

Everything attaches to the registered workspace identity rather than a separate
configuration store. Secret values live only in the operating system credential
store, history excludes headers and bodies, and import/export excludes secret
values and history. The read-only CLI `api` command shows the saved collections,
environment metadata (secret variables without values), and redacted history
for a workspace; it cannot send requests or edit state. Cross-device sync,
collection scripts, and arbitrary authentication schemes are not implemented.

### 5.5 Database inspector

The database surface is read-only by design. Workspace-scoped connection
profiles support PostgreSQL, MySQL, and SQLite. PostgreSQL and MySQL profile
URLs keep passwords out of saved metadata and store passwords only in the
operating system credential store; SQLite profiles point to an absolute local
file opened read-only and do not store passwords. Schema inspection reads a
bounded catalog (`information_schema` for PostgreSQL and MySQL, `sqlite_schema`
and `pragma_table_info` for SQLite) and marks truncation. Explicit queries
accept only `SELECT`, `WITH`, and `EXPLAIN`, must pass a dialect-aware
single-statement gate, run in a read-only transaction (PostgreSQL and MySQL) or
on a read-only SQLite connection, enforce timeouts, and bound returned rows,
columns, and cell size. An explicit Cancel action while a query runs stops only
that active query: PostgreSQL uses `pg_cancel_backend`, MySQL uses `KILL QUERY`
over a separate same-profile connection, and SQLite interrupts locally with a
progress handler. Cancelled attempts are recorded as `cancelled` history
entries without rows or error text; existing read-only limits and timeouts are
unchanged. Local query history is bounded and clearable, with redacted errors;
result snapshots can be exported as CSV or versioned JSON. The read-only CLI
`database` command shows saved profiles (password-free) and bounded query
history with redacted errors; it cannot execute queries, cancel queries, export
results, or edit profiles, and displayed query history can contain literals the
developer typed until cleared.

Writes and migrations are outside the current boundary.

### 5.6 Security inspection

The current scanner is a bounded local unified scan. Built-in rules catch
private key blocks, likely credential assignments, cloud credential markers, and
disabled TLS verification without returning matched values. Installed active
extensions that declare a `security.rules` contribution and all four granted
`security.*` capabilities run in isolated scan mode over the same bounded file
list; the first-party `security-xss` plugin adds five XSS rules. The host
validates and attributes findings, deduplicates by fingerprint, caps the report
at 500 findings, and reports per-source status and truncation. Findings may
carry bounded extension-supplied message/evidence text and stay in the session
report (or CLI output); scan audit entries record only outcome and bounded error
detail, never payloads or findings. The scan is useful for common local issues
and must not be presented as a full audit.

Dependency inventory, local npm installed-state metadata checking, CycloneDX
SBOM export, explicit npm/crates.io/PyPI/Packagist latest-release comparison, and
an explicit, confirmed OSV.dev advisory check are available from the dependency
view.
Reachability analysis, automatic advisory feeds, and fix guidance are planned.
Any registry or advisory lookup that requires a network connection stays an
explicit, documented action: latest-release checks send only direct
registry-identified package names, and advisory checks
send only registry-identified package names, versions, and ecosystems.

### 5.7 AI integration

No AI provider or assistant surface exists today. A future integration should
consume explicitly selected local context, show what is being shared, and never
silently upload source, diagnostics, credentials, or runtime state.

### 5.8 Metadata search

The view is labeled **Metadata Search** (formerly "Cross-Project Search") and
brings project metadata, diagnostics, declared and resolved dependencies,
listening ports, and desktop actions into one place. It builds a bounded local
in-memory index on demand, filters in the desktop, reports truncation and
inspection failures, links results back to registered projects, and can run
existing desktop actions. Source file contents are not indexed, the UI states
that source files are not indexed and this is not full-text source search, and
no index is persisted or uploaded.

### 5.9 Editor and Git loop

Diagnostics, changed-file rows, and previews open the matching location in a
detected VS Code-family editor CLI using fixed arguments without a shell:
`--reuse-window --goto <abs>:line:column` when a line is known and
`--reuse-window <abs>` otherwise. Requested paths resolve inside the registered
project root (deleted files are allowed through their nearest existing
ancestor; absolute, traversal, NUL, symlink-escaping, and sensitive paths are
rejected). If no editor CLI launches, the app reveals the location in the OS
file manager; if that also fails, it copies the absolute location to the
clipboard and reports the error.

Changed files open a read-only unified diff with staged, unstaged, and
untracked sections collected locally on demand through the installed git CLI,
bounded to 256 KiB per section with binary and truncation indicators. The
preview defaults to diff for changed files, shows staged/unstaged badges,
toggles to read-only Monaco source, and provides Back and Close. Git remains
inspection-only: no staging, committing, branch switching, or history writes are
performed, and the Git tab states that explicitly. Generic custom task commands
and local source-text search remain deferred decisions.

## 6. Connected context

The differentiating value is not a larger list of panels. It is the relationship
between them.

When a service stops, the application can place that event beside:

- the project that started it;
- the script and process metadata;
- captured stdout and stderr;
- diagnostics reported by the IDE;
- current git state;
- the environment that the script expected.

The current release implements the local pieces and the shared project identity.
Automated cross-tool root-cause analysis, historical correlation, and
dependency-aware impact analysis are future work.

## 7. Extension platform

The repository now includes a local Wasmtime plugin host, Rust SDK crate,
plugin CLI and template, local installation UI, worker-process containment for
CLI/desktop plugin invocations, a unified security scan with extension
contribution/capability support, and three internal WASM plugins
(`workspace-overview`, `git-hygiene`, and `security-xss`). The runtime applies
fuel and memory limits, validates v1 request and response schemas (sanitizing
`git.status.read` responses to documented Git fields), and routes only
individually granted capabilities. Security extensions declare rules plus all
four high-risk `security.*` capabilities; scan mode uses its own limits (100
million fuel, 30-second guest timeout, 60-second worker deadline, file-count
based call quota capped at 20,000, 1,000 finding events), grants only those
capabilities, and exposes only the bounded scan file list and strict reads of
listed files. Local signing, per-plugin signer pinning, a separate explicit
local publisher trust store with offline root/rotation/revocation evaluation,
update/rollback, and an audit log exist. Each CLI/desktop invocation re-executes
the host executable in hidden worker mode over a bounded JSON/NDJSON protocol
with a 30-second default hard parent deadline (60 seconds for scans) that kills
and waits for the worker; the worker exits after its final event, terminating
detached handler threads. This is same-user process containment, not an OS
sandbox. Public publisher identity verification, registry key distribution, an
OS-level sandbox, individual live-process handler cancellation, and an external
security review remain gates.

The external Developer Preview must pass before marketplace work begins. See
[the plugin architecture](../architecture/plugins.md) for the implementation
boundary and outstanding gates.
## 8. Architecture

```text
Experience          Desktop (available) · read-only CLI (available) · plugin CLI (available) · IDE connectors (VS Code, JetBrains, Neovim available)
                    │
Interface           Tauri command surface · authenticated local JSON-RPC
                    │
Intelligence        Rust engine: registry · diagnostics · git · activity · analysis
                    │
Tool adapters       Environment · dependencies · services · ports · HTTP · database · security · source preview
                    │
Platform            Tokio · Sled · local runtime handshake · Tauri packaging
```

The engine is a library embedded by the desktop and by the headless daemon. It is
not an HTTP service. The task-oriented CLI talks to the running engine over
authenticated local IPC; it is not a second implementation. IDE connectors are
stateless metadata adapters. Desktop tool adapters are explicit local actions;
the read-only environment, dependency, port, saved API/database metadata, and
managed-service snapshot subset is available over authenticated local IPC to the
CLI, while source viewing, network checks, service lifecycle controls, HTTP
requests, and database queries remain desktop-only. The CLI `open` command
resolves a registered workspace over read-only IPC and then launches the local
OS file manager for the validated folder. Local `security scan` resolves the
workspace over IPC when reachable and otherwise falls back to local Core
storage; the scan itself runs locally with the shared security crate and plugin
stores, not through an IPC method.

## 9. Surfaces

| Surface | Status | Role |
| --- | --- | --- |
| Desktop | Available | Primary local workspace and all current tool surfaces |
| VS Code connector | Available | Metadata-only project registration and collection |
| Headless daemon | Available | Engine without the desktop window |
| Task-oriented CLI | Available (read-only) | Scriptable local status, diagnostics, dependencies, ports, environment, saved API/database metadata, services, `open`, and doctor over authenticated local IPC; requires a running engine for engine commands; local plugin lifecycle and `security scan` commands (scan resolves workspace via IPC or local Core fallback) |
| JetBrains connector | Available | Metadata-only project registration and collection for IntelliJ Platform 2024.3+ |
| Neovim connector | Available | Metadata-only project registration and collection for Neovim 0.10+ |
| Plugin platform | Partial | Local permissioned Wasmtime host, SDK, CLI/UI, signing/trust, worker containment, three internal plugins, and unified security scan contribution; public registry/marketplace planned |

## 10. Local-first and privacy

- No account, telemetry endpoint, or background upload path.
- IDE connectors publish metadata only and never source contents.
- Git state is collected locally with the installed git executable; dependency
  inventory reads supported manifests at a registered project root; port
  inspection reads the operating system's listener table. None of these paths
  contacts a remote service.
- The source viewer reads one file on demand inside a registered project root,
  with containment, deny-list, encoding, binary, and size checks. Contents are
  never persisted.
- API requests and database connections or file opens are explicit developer
  actions. They are made directly from the local machine without a proxy.
- Metadata search assembles a bounded session-only index from local project
  metadata, diagnostics, supported dependency files, and TCP listeners; it does
  not read source files, persist, or contact the network.
- Diff previews run the installed git CLI read-only on explicit request and are
  session-only; open-in-editor validates the location inside the registered root
  and launches a local editor CLI or OS file manager with fixed arguments, while
  clipboard copy happens in the desktop frontend if both fail.
- The task-oriented CLI connects only to the authenticated local engine, sends
  documented read-only requests (including saved API/database metadata and
  redacted history and the desktop managed-service snapshot), never prints the
  runtime token or secret values/passwords, and makes no network request or
  engine write; `open` launches the local OS file manager for a validated
  registered directory.
- Service output is session-scoped in memory by default. Opt-in persisted service
  logs stay local in the application data directory, are sanitized before
  writing, bounded, and clearable, and are not written to Sled. Container
  inspection results are session-scoped and not persisted. Database profile
  passwords live in the operating system credential store; profile metadata and
  bounded query history are local engine data, while schema snapshots and query
  result rows are session-scoped.
- Built-in security findings never include the matched secret value. Extension
  security findings include only host-validated bounded message/evidence text
  reported by the granted extension, are attributed to declared rule metadata,
  and stay in the session report/CLI output; the plugin audit log records only
  scan outcome and bounded failure detail, never payloads, source text, or
  findings. Security scans read bounded local files on explicit action: up to
  5,000 files at most 1 MiB each, depth 12, skipping symlinks and ignored
  dependency/build directories. Only an active extension with all four security
  capabilities granted receives scan-listed file contents, inside its isolated
  scan worker; the desktop source viewer is not exposed to plugins.
- Sled data and persisted service logs are not encrypted at rest. Rely on OS
  full-disk encryption for physical threat models. Developaa is not a sandbox.

The full policy is in [security and privacy](../security/privacy.md).

## 11. Roadmap

No dates or delivery commitments are implied.

1. **Foundation — current.** Project intelligence, VS Code, JetBrains, and
   Neovim connectors, environment
   and dependency inspection, task-oriented service management with package
   manager detection and native manifest adapters, local port attribution,
   read-only Git diffs and open-in-editor, metadata search, explicit HTTP health
   probes, API and database inspectors, container inspection and confirmed
   lifecycle controls, local security scan, source preview, and headless
   engine.
2. **Hardening — in progress.** Process lifecycle tests, network and database
   limits, packaging, accessibility, and documentation accuracy.
3. **Reach.** Read-only task-oriented CLI and the JetBrains and Neovim
   connectors are implemented; remaining environment profiles.
4. **Data and services.** Saved API collections, read-only database
   profiles/schema/history for PostgreSQL, MySQL, and SQLite, explicit query
   cancellation, explicit HTTP health probes, and confirmed container
   start/stop/restart controls are implemented. Service history and remaining
   cross-tool depth are ongoing; additional database features are not
   committed.
5. **Extension platform.** Local plugin host, SDK, signed local installation,
   worker containment, and security-scan extensions are implemented; a reviewed
   public marketplace and registry remain planned.
6. **Deeper intelligence.** Dependency advisory context, trend history, and
   explicit AI context assembly.

## 12. What Developaa is and is not

| Developaa is | Developaa is not |
| --- | --- |
| A local developer workspace | A replacement for VS Code or IntelliJ |
| A project intelligence and inspection surface | A code editor |
| An environment, service, API, and database console | A cloud developer portal |
| A metadata connector consumer | A source-code upload service |
| A local-first product with explicit boundaries | A sandbox or a complete security audit |
| An extensible platform in design | A functioning plugin marketplace |

## 13. Current status

The desktop application, Rust engine, read-only task-oriented CLI, VS Code,
JetBrains, and Neovim connectors, project intelligence, developer tool views,
plugin host, local Rust SDK, plugin CLI, template, worker-process containment
for CLI/desktop plugin invocations, in-process adversarial runtime fixtures,
scripted-worker supervision tests, the unified local security scan with
extension rules, and three internal plugins (`workspace-overview`,
`git-hygiene`, `security-xss`) are implemented. The read-only CLI covers engine
status, projects, project details, diagnostics, dependency inventory plus the
local npm installed-state check, ports, environment inspection, saved
API/database metadata with redacted history, desktop managed-service listing,
local file-manager `open`, and doctor with JSON output and stable exit codes;
API/database mutations and query execution, service controls, source viewing,
and network dependency checks remain desktop-only. Local `security scan`
resolves the workspace via IPC when an engine is reachable and otherwise uses
local Core storage to run the shared bounded scan; desktop Security view/project
Security tab and CLI share the unified report shape. The host supports local
package installation, execution, local signing, update/rollback, a lifecycle
audit log, a guest wall-clock timeout, a two-second per-call host-handler
deadline with audited timeout and panic failures, request/response schema
validation with Git response sanitization, same-user worker-process containment
with a 30-second default parent hard deadline (60 seconds for scan mode), and
in-process adversarial runtime tests. Security extensions declare a
`security.rules` contribution and all four high-risk capabilities, run in
scan mode with separate fuel/timeout/call/finding limits, and can read only
bounded host-listed files; reports mark failed/skipped/truncated sources as
partial coverage and disabled/not-granted sources as opt-outs. The host also
supports explicit local publisher trust roots and offline-verified
rotation/revocation records in a separate local store, shown in the CLI and
desktop. The external Developer Preview is not ready: public publisher identity
and registry key distribution, an OS-level sandbox beyond same-user worker
process containment, individual live-process handler cancellation, external
security review, and a preview with non-contributor developers remain.
Marketplace work is gated on that preview.

There is no demo mode, sample workspace, or fabricated project data. A first-run
guide explains the local boundary, registers a real folder, and points to the
optional VS Code connector; empty project states keep the same truthful state.