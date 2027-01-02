# Security and privacy

Developaa is a local-first tool. There is no account, no telemetry endpoint, and
no background upload of workspace data. Its implemented data paths are:

1. **IDE metadata collection.** The VS Code, JetBrains, and Neovim connectors
   send project metadata to the local engine over an authenticated local socket.
   They never send source contents.
2. **Local repository and process inspection.** Git state and on-demand diffs
   are collected by running the developer's installed git executable in a
   registered project root. Dependency inventory reads supported manifests and
   lockfiles at that root, and an explicit local npm installed-state check reads
   `node_modules/<package>/package.json` metadata at that root. Listening port
   inspection reads the operating system's TCP listener
   and process tables. None of these paths contacts a remote service. Docker
   container inspection and confirmed start/stop/restart controls are separate
   explicit actions that ask the developer's configured Docker CLI/daemon, as
   described below.
3. **Desktop source viewing, diff, editor handoff, and explicit security scan.**
   The read-only Monaco viewer reads one local source file on demand, and an
   on-demand diff runs the local git executable for one path. Both must stay
   inside a registered project root, and their contents are never persisted or
   uploaded. Open-in-editor launches a detected local editor CLI (or the OS file
   manager as fallback) with fixed arguments for a validated project location;
   if both launches fail, the desktop frontend copies the absolute location to
   the local clipboard. An explicit security scan (desktop Security view/project
   Security tab or CLI `security scan`) reads bounded local text files, sends
   only the bounded scan file list and listed-file reads to granted security
   extension workers, and keeps results in the session report/CLI output.
4. **Desktop and CLI tool actions.** Environment probes, dependency
   installed-state metadata checks, project task launch, explicit HTTP health
   probes, container inspection and confirmed start/stop/restart controls, HTTP
   requests, PostgreSQL, MySQL, and SQLite schema inspection and queries, and the
   security scan run only when the developer explicitly invokes them. The
   task-oriented CLI can invoke only the read-only subset through the local
   engine (dependency inventory, local npm installed-state metadata,
   environment inspection/tool probes, raw listening ports, saved API
   collections/environment metadata/redacted history, saved database profile
   metadata/query history, and the desktop's in-memory managed-service
   snapshot); it makes no network request and writes no engine data. The CLI
   `open` command is a local OS action that resolves a registered workspace
   over read-only IPC and then opens that validated folder in the local file
   manager without a shell. The CLI `security scan` command resolves the
   workspace through a reachable engine or falls back to opening local Core
   storage to select it, then performs the bounded scan locally with the local
   plugin/trust stores and shared scanner crate; it does not read source files
   over IPC. Results are session-scoped except for the saved profile, history,
   and workspace records described below. Managed-service output is also
   session-scoped unless the developer explicitly enables opt-in local service
   log persistence; persisted service logs stay in local app data, are
   sanitized before writing, bounded, and clearable.
5. **Explicit registry latest-release check.** After a confirmation step in the
   desktop, package names of direct registry-identified lockfile entries are
   requested from fixed `registry.npmjs.org`, `crates.io`, `pypi.org`, and
   `repo.packagist.org` endpoints described below. Versions, project names,
   paths, file contents, and the SBOM are not sent, and results are
   session-scoped.
6. **Explicit OSV.dev advisory check.** After a confirmation step in the
   desktop, package names, versions, and ecosystems of registry-identified
   lockfile entries are sent to the fixed `api.osv.dev` endpoint described
   below. Project names, paths, file contents, and the SBOM are not sent, and
   results are session-scoped.
7. **Metadata search.** Opening or refreshing the desktop Metadata Search view
   assembles a bounded in-memory index from existing project metadata and
   diagnostics, the supported manifests and lockfiles read by the dependency
   inventory for at most 50 available projects, and the local TCP listener
   table. It never reads source files (the UI states source files are not
   indexed and this is not full-text source search), never persists the index,
   and contacts no network service.
8. **Explicit manual update check and download.** Clicking **Check for updates**
   in Settings makes one HTTPS request to the fixed GitHub release list for
   `ACT91/Developaa`; if a newer supported release exists, it also reads that
   release's `SHA256SUMS` asset. Clicking **Download update** fetches only the
   selected Windows x86_64 or Linux x86_64 installer to local app data and
   checks its declared size and SHA-256 digest. There is no startup, timed, or
   background update check, no auto-install or execution, and no telemetry. See
   [Manual update check and download](#manual-update-check-and-download).

The distinction matters. The connectors are not source collectors, and the
desktop source viewer and security scan are not protocol features available to
IDE connectors. The read-only task-oriented CLI and other authenticated local
IPC clients can request dependency inventory, the local npm installed-state
metadata check, environment inspection/tool probes, the raw listening-port
snapshot, saved API collections/environment metadata/redacted history, saved
database profile metadata/query history, and the desktop's in-memory
managed-service snapshot through the documented read-only methods. API secret
variable values are never returned (secret entries keep only their name and
flag, and the CLI defensively clears values and re-redacts history URLs/errors);
database passwords and credential-store values are never returned, and database
history errors are redacted. They do not receive source contents, the desktop
command surface, or the desktop-only managed-service port annotations. The
local CLI `security scan` is not an IPC method; it performs an explicit local
scan on the machine running the CLI after read-only workspace resolution.
`services/list` reports an empty list from a headless daemon because only the
desktop tracks managed services.

## What IDE connectors collect

The connectors and the core exchange metadata only:

| Category | Fields |
| --- | --- |
| Diagnostics | file path, severity, message, rule code, source, line, column |
| Git | repository flag, branch, upstream, ahead/behind, staged/modified/untracked/deleted/renamed counts, changed file paths |
| Workspace | root path, project name, detected language and framework, package manager, IDE name/version, timestamps |
| Activity | active file path, language identifier, timestamp |

Diagnostic messages can contain fragments of code chosen by the compiler or
linter, but the connector never sends file contents or full source buffers.

The engine can also collect git state directly with the local git executable, so
a registered project has repository status even when no connector is attached.
The connector's publication remains a faster path for editor-driven changes.

## What connectors never collect

- Source file contents or diffs
- Terminal history, commands, or output
- `.env` files, secrets, tokens, certificates, or credentials
- Clipboard, browser history, or screen contents
- Keystrokes or telemetry

The connectors do not walk the source tree. Each listens to its editor's
diagnostic events (VS Code diagnostics, JetBrains highlight info, or
`vim.diagnostic`) and runs at most one fixed, read-only
`git --no-optional-locks -C <root> status --porcelain=v2 --branch
--untracked-files=normal` command without a shell for git metadata. They have
no API for reading source buffers and do not receive source text from the
desktop viewer. The runtime token is used only for the `initialize` handshake
and is never logged, printed, or persisted by a connector.

## Desktop read-only source and diff viewer

The desktop includes a read-only Monaco source viewer and diff preview. Source
contents are read only by the scoped `read_project_source` and
`read_project_diff` Tauri commands (diff mode runs the local git executable for
one path). The commands are not exposed over JSON-RPC and are not available to
the VS Code, JetBrains, or Neovim connectors.

### Access model

- **Explicit and on demand.** A file is read only when the user opens a source
  reference in the desktop. There is no background scan, file watcher, or
  workspace-wide source index.
- **Registered project roots only.** The requested path must resolve inside a
  project root that the local core has registered. An arbitrary absolute path is
  not accepted.
- **Path containment.** The command canonicalizes the requested path and checks
  that it remains under the registered root. It rejects `..` traversal, absolute
  paths outside the root, and symlinks or platform reparse points that resolve
  outside the root. The deny list is then applied again to the canonical
  relative path, so a symlink cannot alias a blocked file inside the root.
- **Sensitive-file deny list.** The command refuses well-known secret and
  dependency/build locations, including:
  - `.env` and `.env.*` files;
  - private keys and credential files such as `*.pem`, `*.key`, `*.p12`,
    `*.pfx`, `id_rsa*`, `id_ed25519*`, `.ssh`, `.aws`, `.gnupg`, `.npmrc`,
    `.pypirc`, and `.netrc`;
  - `.git` directories;
  - `node_modules`;
  - dependency and build output directories such as `target`, `dist`, `build`,
    `out`, `.next`, `.turbo`, and `coverage`.

  The implementation owns the exact list. It is a defense-in-depth measure, not
  a guarantee that every possible secret filename is recognized.
- **Size and content limits.** The command enforces a maximum file size and
  rejects files that are not valid UTF-8 or that appear to be binary. The exact
  limits are implementation constants rather than a public security contract.
- **Read-only display.** Monaco is configured without an editing or save path.
  The viewer cannot write the file back.
- **No persistence.** The returned text is not written to Sled, Developaa logs,
  or any other project record. It is returned to the webview only for display
  while the viewer is open.
- **No analysis or upload.** The text is not sent to the core's analysis
  pipeline, the extension, a telemetry service, or a remote server. Developaa has
  no upload path.

The viewer is a file-access boundary, not a sandbox. It reduces accidental
exposure of sensitive project files; it does not defend against a compromised
webview, a compromised same-user process, or malicious plugin code. The local
plugin runtime is not a complete process-level sandbox and has not received an
independent external security review. The
[reviewer packet](external-review/README.md) is prepared, but no reviewer has
completed a report.

### Editor handoff and diff previews

Open-in-editor is an explicit local action. The desktop validates the requested
relative path inside a registered project root, allowing a deleted file through
its nearest existing ancestor while rejecting absolute paths, `..` traversal,
NUL bytes, symlink/reparse-point escapes, and sensitive files. It then runs the
selected VS Code-family CLI (from fixed candidate names and PATH/standard
locations) with fixed arguments and no shell: `--reuse-window --goto
<abs>:line:column` when a line is provided, or `--reuse-window <abs>` otherwise.
If the CLI cannot launch, the desktop falls back to revealing the location in
the OS file manager; if that also fails it returns an error and the frontend
copies the absolute `path:line:column` (or path) to the local clipboard. The
clipboard copy stays on the local machine and is never uploaded or persisted by
Developaa.

Diff previews run only on explicit request for one validated project path. The
desktop runs the local git executable without a shell to collect staged
(`diff --cached`), unstaged, and untracked (`diff --no-index`) unified sections,
each bounded to 256 KiB with a 15-second timeout and binary/truncation flags.
Sensitive and escaping paths are rejected using the same containment rules.
Diff text is returned to the webview only for display and is not written to
Sled, logs, or any project record; the command performs no Git writes.

## Desktop local tools

These workflows are separate from IDE metadata collection. Each runs on the
local machine; environment probes, dependency inventory, port inspection,
service launch, requests, queries, scans, the confirmed registry
latest-release check, and the confirmed OSV.dev advisory lookup start from an
explicit action. Git collection also runs automatically when a project is
registered or refreshed.

### Environment inspection

For a selected registered workspace, the desktop and the local IPC
`environment/inspect` method read recognised manifest files and discover
runnable tasks (package scripts with the package manager detected from
`packageManager` or lockfiles, Cargo, Go, Make, and Composer) to report declared
tooling. They also execute fixed version probes for
Git, Node.js, npm, Python, Rust, and Docker; the IPC `environment/tools` method
runs only the default probes. These paths share the read-only
`developaa-environment` crate with the desktop. Requirement comparisons include
a version-manager label, copyable install/switch hint, and explanatory guidance
(empty when satisfied), and the UI states that probes only inspect executables
on PATH and do not activate shell or version-manager overrides. On Windows,
probes resolve package-manager `.cmd` shims through `cmd.exe /C` with fixed
programs and arguments; no webview or manifest input enters the command line.
They do not read `.env` files or credentials, and they do not install, switch,
or upgrade runtimes. Task discovery only reads manifests and target/script
names; launching a task is the separate service-management action described
below. Probe and task-discovery results are session-scoped and are not
persisted.

### Dependency inventory

The desktop and the local IPC `dependencies/get` method read only the supported
dependency manifests and recognized lockfiles at the registered project root:
`package.json`, `Cargo.toml`, `pyproject.toml`, `requirements.txt`, `Pipfile`,
`go.mod`, `composer.json`, `package-lock.json`, `Cargo.lock`, `pnpm-lock.yaml`,
`yarn.lock`, `poetry.lock`, `Pipfile.lock`, and `composer.lock`. They return
direct declarations with their declared requirement, scope, and source manifest,
plus resolved versions from the supported lockfiles with a direct, local, or
transitive marker. Local means a Cargo.lock package without a registry source
(such as a workspace member or path dependency), a pnpm package whose
resolution is a directory or link, a Yarn workspace, portal, link, or file
resolution, a Poetry directory or file source, a Pipfile path or file entry, or
a Composer path package. Python project names use PEP 503 normalization and
Composer names are lowercase. Custom-registry, git, direct-URL, and unconfirmed
entries are parsed but not treated as public registry identities. `go.sum` is
reported by name without being parsed because its checksum entries are not a
resolved dependency snapshot. Inventory coverage is reported explicitly:
collection is root-only, lists the ecosystems checked from root manifests
(`npm`, `cargo`, `python`, `go`, `composer`), skipped root ecosystems when
Maven (`pom.xml`), Gradle (`build.gradle`/`build.gradle.kts`), or Bundler
(`Gemfile`) manifests exist, and skipped scopes (nested manifests below the
root, npm/yarn workspaces, pnpm workspaces, Cargo workspace members, and Go
workspaces). The inventory itself does not read installed package directories,
query a registry, check advisories, install, or upgrade packages. Lockfile
reads are bounded by file size and entry count. The inventory is computed on
request and is not persisted.

A separate explicit local action (desktop command or IPC
`dependencies/installed`, used by `developaa dependencies --installed`) verifies
direct registry-identified npm entries resolved in `package-lock.json`,
`pnpm-lock.yaml`, or `yarn.lock` against
`node_modules/<package>/package.json` metadata. It checks at most 200 distinct
direct npm package versions; transitive entries are not checked, and direct
local, git, unconfirmed, Cargo, Python, Composer, and rejected-name entries are
skipped and counted. The project root is canonicalized, and `node_modules`, each
package path segment, and `package.json` are inspected without following
symlinks or platform reparse points; the metadata file must canonically resolve
under the project root. Each metadata file is capped at 256 KiB and total
metadata reads at 4 MiB; package names must pass npm name validation, must match
the manifest name, and versions must be short ASCII version tokens. Results
report match, mismatch, missing, or unverified per package, plus checked and
skipped counts and whether a safety limit truncated the check. Only the matching
package name and validated version are returned; the action uses no network,
asks for no confirmation, writes nothing, and keeps results session-only. pnpm
symlink layouts and Yarn Plug'n'Play projects have no regular `node_modules`
metadata and appear unverified or missing. It does not check Cargo, Python, or
Composer installed state, transitive installed state, declared-range
compatibility, or advisories.

On explicit action, the resolved snapshot can be exported as a CycloneDX 1.5
JSON SBOM. The export re-reads the root manifests and lockfiles, includes the
project and package names and versions, and writes only to a new path chosen by
the developer. It refuses destinations inside the application data directory,
never overwrites, syncs the file before reporting success, and removes partial
output on failure. Package URLs are derived conservatively from lockfile entries
rather than registry metadata and are emitted only for confirmed npm, crates.io,
PyPI, and Packagist identities; unparsed or truncated lockfiles are marked in
the BOM. The export contains no license, hash, signature, installed-state, or
advisory data and uploads nothing. The resulting file is outside Developaa's
control once saved.

A separate explicit action compares direct registry-identified resolved
versions with current npm, crates.io, PyPI, and Packagist latest releases. The
desktop asks for confirmation before sending anything, and the confirmation
names the endpoints. Only the normalized package name of direct entries with a
confirmed npm, crates.io, PyPI, or Packagist registry identity is sent, at most
100 distinct direct package versions per check; transitive entries are not
requested, and direct local, git, custom-registry, direct-URL, and unconfirmed
entries are skipped and counted in the report, as are entries whose package
names fail validation. Requests go to the fixed
`https://registry.npmjs.org/{name}/latest` (with scoped npm names encoding the
slash), `https://crates.io/api/v1/crates/{name}`,
`https://pypi.org/pypi/{name}/json` (with PEP 503-normalized names), and
`https://repo.packagist.org/p2/{vendor}/{package}.json` endpoints after package
name validation. Package versions, the project name, project path, file
contents, lockfile contents, and the SBOM are not sent. Each request times out
after 10 seconds, at most 4 requests are in flight, the batch has a 30 second
budget, each response is capped at 4 MB, and redirects are disabled. The desktop
sends a `Developaa` user agent with the maintainer contact address
`mwactac@gmail.com`. Results show the lockfile-resolved version, current latest
registry release, and a comparison status (current, update available, ahead of
latest, or cannot compare) based on strict semantic versions for npm and
crates.io, conservative numeric release versions for PyPI, and a conservative
numeric stability subset for Packagist; pre-release, post-release, dev, local,
or branch versions that cannot be compared conservatively are reported as cannot
compare. Results also show attempted and skipped counts, truncation, and
per-package failure identities (lookup failed or not attempted within the time
budget); they stay in the desktop session and are not persisted. npm's `latest`
distribution tag, crates.io's highest reported stable version (falling back to
newest or max version when no stable release is reported), PyPI's reported
`info.version`, and Packagist's highest stable version in its package metadata
(falling back to the highest pre-release) are third-party registry state at
lookup time. The check does not verify installed state or whether the declared
requirement accepts the latest release, and it does not check advisories or
fixes.

A separate explicit action checks resolved versions against OSV.dev. The
desktop asks for confirmation before sending anything, and the confirmation
names the endpoint. Only the package name, version, and ecosystem of entries
with a confirmed npm, crates.io, PyPI, or Packagist registry identity are sent,
at most 500 distinct package versions per check; local, git, custom-registry,
and unconfirmed entries are skipped and counted in the report. The request goes
to the fixed
`https://api.osv.dev/v1/querybatch` endpoint, which returns advisory IDs, and
detail requests for at most 40 unique IDs go to
`https://api.osv.dev/v1/vulns/{id}`. The project name, project path, file
contents, lockfile contents, and SBOM are not sent. The batch request times out
after 20 seconds, each detail request after 8 seconds, and the detail phase has
a 30 second budget with at most 6 requests in flight. Response bodies are capped
at 4 MB for the batch and 512 KB per detail. Results are displayed in the
desktop session with package, version, advisory ID, summary, severity when the
OSV record states one, and aliases; they are not persisted. OSV.dev is a
third-party service and the results reflect its records at lookup time. The
advisory check does not verify installed state, reachability, or available
fixes, and an empty result is not a safety guarantee. Installed-state checking
is the separate local action described above.

### Git collection

Registration and explicit refresh run `git status --porcelain=v2 --branch` with
the developer's installed git executable inside the registered root. The
resulting branch, upstream, ahead/behind counts, change counts, and changed file
paths are stored as part of the workspace git snapshot. Developaa does not
contact a remote git server, and the connector may publish a fresher snapshot
from the IDE.

### Listening-port inspection

The desktop and the local IPC `ports/list` method ask the operating system for
listening TCP sockets through the shared `developaa-environment` collector:
`netstat` and `tasklist` on Windows, with `lsof` or `ss` as fallbacks on
Unix-like systems. They report address, port, process name, and PID for local
listeners. In the desktop, a PID that matches a service started by Developaa
in the current session, or a descendant of that PID found through the process
parent map, is labeled with that workspace and task id; when parent-process
data is unavailable it falls back to exact-PID matching. The raw IPC/CLI result
carries no managed-service annotations. The attribution is limited to managed
process trees and is not a general process-ownership oracle. The view does not
capture packets, inspect traffic, scan remote hosts, or infer port conflicts,
and its results are not persisted.

### Service management

Only tasks from a freshly discovered catalog for the selected registered
project can be launched or restarted: `package.json` scripts run through the
package manager detected from `packageManager`/lockfiles (npm, pnpm, Yarn, or
Bun), `Cargo.toml` build/check/test/run tasks, `go.mod` build/test/run tasks,
validated `Makefile` targets, and validated `composer.json` scripts. The
requested task id is revalidated server-side and commands are rebuilt from a
fixed allow-list of programs and argument lists with no shell interpolation.
Starting or restarting a task executes project-defined code with
the developer's operating system privileges, exactly as running the same
project task in a terminal would. It is not sandboxed. At most one managed
process per project task is tracked at a time; another start is rejected while
that task is running or has an orphaned record. Stop, project removal, and app
exit terminate the managed process tree.

Managed process metadata, bounded captured stdout/stderr (8 KiB per line, with
longer lines ending in a truncation marker), and session exit records (exit code
or signal) are held in memory for the current desktop session. Session output
and exit records are not written to Sled. Local persistence of service output is
a separate, explicit opt-in that is off by default; a corrupt or missing setting
is treated as off.

When local persistence is enabled, each stdout/stderr line is checked against
the same credential-pattern redaction used by application log export and then
appended as a JSONL record containing timestamp, workspace ID, PID, script name,
stream, and sanitized line. Records are stored under `service-logs/` in the
application data directory in per-workspace files named from the hex-encoded
workspace ID, so workspace IDs cannot escape the directory. The service view
shows the retention limits and provides clear controls: up to 500 lines and
256 KiB are retained per workspace (the newest records win), lines are capped at
8 KiB with a truncation marker, and stored files compact to that retention when
they exceed twice the limits. Turning persistence off stops new writes without
deleting existing logs; clearing removes persisted files while keeping the
setting, and removing a project deletes its persisted log file. Persisted logs
are stored unencrypted in local app data, remain excluded from the application
log export, and are never uploaded. Redaction is pattern-based defense in depth,
so persisted output can still contain project paths and other non-credential
text from the process.

Stopping or restarting a managed task terminates its process tree on Windows
and its process group on Unix-like systems; restart then relaunches the same
validated task. Removing a project and app shutdown stop managed process trees
started from that project. Listener health in the service view is derived from
tracked process liveness and local TCP listener attribution to the managed PID
or its descendants (exact-PID fallback when parent data is unavailable), not from
application-level HTTP probes. Application-level HTTP health probes are a
separate explicit action described below. Container start, stop, and restart are
separate confirmed actions described under Container inspection and controls.
Arbitrary shell commands are outside this boundary.

The read-only CLI `services` command (IPC `services/list`) returns the desktop
host's currently recorded managed-service metadata: PID, workspace ID, script,
start time, and running/orphaned state. It does not return captured
stdout/stderr, exit history, or session logs, and it does not stop, restart, or
reap processes. A headless daemon has no managed-service map and reports an
empty list. The snapshot reflects the desktop's recorded state until existing
service operations refresh it.

### HTTP health probes

An explicit HTTP health probe uses the URL entered in the service view and runs
only when the developer submits it. The URL must be an absolute `http` or
`https` URL of at most 2,048 characters with a host and without embedded
username or password credentials. The desktop creates a reqwest client with a
5-second total timeout, a 3-second connect timeout, redirects disabled, and a
fixed `Developaa/<version>` user agent, then sends one GET directly (there is no
proxy service). It reads and discards at most 64 KiB of response body. Only the
HTTP status code, reason phrase, a point-in-time `healthy` flag for 2xx status,
elapsed milliseconds, and a timestamp return to the desktop session; response
headers and bodies are not shown, stored, logged, or uploaded. Failure messages
are generic and do not include the URL or query string. The target receives the
entered URL and query string, can be on localhost or a private network, and may
receive a GET with side effects on a non-idempotent endpoint. Probing is not
continuous monitoring and does not change managed-service listener health or
associate a URL with a managed process. Probe results are session-only.

### Container inspection and controls

Read-only container inspection runs only when the developer invokes it. The
desktop executes the installed Docker CLI with fixed arguments (`docker ps
--last 100 --format <fixed tab-separated template>`) without a shell, with a
10-second timeout and bounded standard output (1 MiB) and standard error
(16 KiB). It parses container ID, name, image, state, status, ports, and the
Compose project, service, and working-directory labels into a session-only list;
fields are clipped to 512 characters and malformed lines are skipped. A
container is attributed to a registered project only when its Compose
working-directory label canonicalizes to exactly that project root (compared
case-insensitively on Windows); otherwise it is shown unassigned. The inspection
action never reads container logs and never runs Compose. The command contacts
the Docker daemon selected by the developer's Docker CLI configuration; if that
context points to a remote daemon, the explicit inspection action contacts that
daemon. Results are not persisted, written to Sled, or uploaded.

Container start, stop, and restart are separate explicit controls available on an
inspected container after the developer confirms a dialog naming the container
and noting that the configured Docker daemon/context may be remote and that
runtime state will change. The desktop accepts only `start`, `stop`, or
`restart` and a trimmed 12–64-character ASCII hexadecimal container ID, then
runs fixed Docker CLI arguments without a shell (`docker start <id>`, `docker
stop --time 10 <id>`, or `docker restart --time 10 <id>`) with a 20-second
timeout, 16 KiB stdout cap, and 8 KiB stderr cap. The action result returns only
the action and container ID to the session; the view then refreshes the
container snapshot. A timeout error states that the daemon may have accepted the
action before the CLI was stopped. These controls never read container logs, run
`docker exec`/`rm`, or run Compose. The Rust command validates the action and ID
but does not enforce the UI confirmation step, so a compromised webview could
invoke it directly within those limits. Docker's own authorization is the real
boundary for what the CLI can change on the configured daemon, which may be
remote. Control results are session-only.

### Metadata search

Metadata search (labeled "Metadata Search" / "Workspace metadata search";
formerly "Cross-project search") runs in the desktop and reads existing local
data on request. It assembles an in-memory snapshot from the engine's registered
project summaries and diagnostics, the bounded dependency inventory (supported
manifests and root-level `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`,
`Cargo.lock`, `poetry.lock`, `Pipfile.lock`, and `composer.lock`) for at most 50
available projects, and the local TCP listener
inspection described above. It does not read source files or installed package directories, the UI states that source files are not indexed and this is not full-text source search, and it contacts no
network service.

The index is bounded to 200 projects, 2,000 diagnostics, 1,500 declared
dependency entries, 2,500 resolved dependency entries, and 500 ports, with
dependency scans run at concurrency 4 and text fields clipped to 512
characters. Truncation, unavailable projects, diagnostics snapshot failures,
dependency inventory failures, skipped projects beyond the dependency cap, and
port inspection errors are reported in the view. Filtering happens in the
desktop webview over the returned index; nothing is persisted or uploaded, and
the next open, refresh, or engine-reported workspace change rebuilds it. Source
file contents and source indexing are outside this feature.

### API inspector

The local engine sends the submitted HTTP or HTTPS request directly. There is no
proxy service and no upload path, but the target receives whatever URL, headers,
and body the developer enters. A request can reach a local or private network
address; Developaa does not impose a URL allowlist.

Collections, folders, saved requests, environment metadata, and request history
are stored per registered workspace in the local engine database. Non-secret
environment variables are stored there as well. Secret variables keep only their
name and secret flag in the engine; their values are stored separately in the
operating system credential store under the `developaa.api` service and are
resolved only when the developer explicitly sends a request. Secret values are
never returned to the view, logged, or included in exports. Removing or renaming
a secret variable or removing a workspace cleans up stale credential-store
entries.

Templates use `{{NAME}}` placeholders and are substituted in a single pass.
Sensitive raw headers such as `Authorization`, `Proxy-Authorization`, `Cookie`,
`Set-Cookie`, `X-Api-Key`, and `Api-Key` must use placeholders or authentication
helpers, and saved or resolved URLs reject embedded credentials. Authentication
helpers reference environment variables for Bearer tokens, Basic passwords, and
API-key headers. Request and response bodies and headers are displayed in memory
only.

Request history is bounded and records the method, redacted URL, request name,
environment name, status or redacted error, timing, and timestamp. It never
stores request headers, bodies, response bodies, or secret values. URL userinfo
and sensitive query or fragment parameters are redacted, and error messages have
literal secret values and embedded URLs redacted before storage.

Import and export use a versioned `developaa.api.export` v1 JSON document that
contains collections and environment metadata only, with a 32 MB bound. Imports
merge atomically without overwriting existing items and reject duplicate IDs;
exports exclude secret values and history and use the same new-file-only writer
as other exports. Neither operation uploads anything.

The read-only CLI `api` command (IPC `api/get`) returns the saved collections,
environment metadata, and redacted history for one registered workspace. It
never returns secret values: secret variables carry only their name and flag,
and the CLI defensively clears any value and re-redacts history URLs and
errors before display. It cannot send requests, edit collections/environments,
or read or write credential-store values.

### Database inspector

Connection profiles (name, driver, and URL without a password) and a bounded
query history are stored per workspace in Sled. PostgreSQL profiles require
`postgres://` or `postgresql://` with a host or host query parameter. MySQL
profiles require `mysql://` with a host and accept only documented connection
parameters (`sslmode`/`ssl-mode`, `charset`, `collation`, `timezone`/`time-zone`,
`statement-cache-capacity`, and `tls-sni-servername`). Both reject embedded
passwords, fragments, and likely credential parameters. SQLite profiles require
an absolute `sqlite://` path and reject credentials, hosts, ports, fragments,
`:memory:`, relative paths, `file:` URIs, percent-encoded path separators or
query/fragment delimiters, and NUL bytes; only `mode=ro`, `immutable`, and
`cache` options are accepted. PostgreSQL and MySQL passwords are stored only in
the operating system credential store under the `developaa.database` service
with the account `{workspace_id}:{profile_id}`; they are inserted into the
connection URL only in memory at connection time and are never written to Sled,
history, result exports, or logs. SQLite profiles have no password and do not
touch the credential store; stale credentials are removed when profiles or
workspaces disappear or when a profile changes to SQLite.

Query history is local, capped at 50 entries, and clearable; it records the
profile ID and name, driver, SQL text, status, duration, row count, timestamp,
and a redacted error, but never result rows or connection URLs. The SQL text is
the statement the developer typed and can contain literal values.

The read-only CLI `database` command (IPC `database/get`) returns saved profile
metadata (name, driver, and password-free URL) and bounded query history for one
registered workspace, with history errors defensively re-redacted. It cannot
execute queries or schema inspection, cancel queries, export results, or edit
profiles, and it never returns database passwords, resolved connection URLs, or
result rows. Because query history stores the developer-typed SQL text, CLI
output can include literal values the developer previously typed into a query
until that history is cleared.

Schema inspection reads `information_schema` metadata for PostgreSQL and MySQL
and `sqlite_schema`/`pragma_table_info` for SQLite, capped at 300 tables and
2,000 columns, and marks truncation. Schema inspection and queries open a
read-only transaction for PostgreSQL (`BEGIN READ ONLY`) and MySQL
(`START TRANSACTION READ ONLY`), or open the SQLite file read-only with
`SQLITE_OPEN_READONLY` semantics and without URL-parsing fallback. Queries are
limited to `SELECT`, `WITH`, and `EXPLAIN` after leading SQL comments, must pass
a dialect-aware single-statement check (rejecting multiple statements,
unterminated literals/comments, MySQL executable comments, and MySQL
`SELECT ... INTO OUTFILE`/`DUMPFILE`), and enforce a 16,384-character query
limit, 10 second connect timeout, 15 second query timeout, 500 displayed rows,
rejection of results over 256 columns, and cells bounded to 32K characters plus
a truncation marker. MySQL user queries use the text protocol, and binary or
blob columns are rendered as hex based on the returned column type.

Cancellation targets only the active query for the selected workspace and
profile and bypasses the database mutation lock. It records cancellation
intent immediately and aborts the query before submission when no server target
is known yet. For PostgreSQL, Developaa reads `pg_backend_pid()` before starting
the read-only transaction and opens a separate short-lived connection using the
same saved profile (10 second connect timeout, 5 second cancel timeout) to run
bound `SELECT pg_cancel_backend($1)` with the recorded PID. For MySQL, it reads
`CONNECTION_ID()` and opens a separate same-profile connection to run
`KILL QUERY` for that numeric connection ID; the account needs the same-user
privilege to stop its own query. For SQLite, a local progress handler checks
shared atomic cancel and timeout flags and is removed after the query. A query
cancelled by explicit user action is recorded in local history as `cancelled`
with no row count or error message. Cancellation does not change the read-only
transaction, limits, or timeouts. Schema snapshots and query results stay in
memory and are not written to the engine store. Exporting a result snapshot
writes CSV or `developaa.database.result` v1 JSON only to a new local file chosen
by the developer, excluding connection details and query text. PostgreSQL, MySQL,
and SQLite are the supported read-only drivers; writes and migrations are not
implemented.

### Security inspection

A scan runs only on explicit action from the desktop Security view, the project
Security tab, or the local CLI `security scan <workspace>` command; there is no
background or timed scan. It canonicalizes the registered project root and
collects at most 5,000 files, skipping symlinks, files over 1 MiB, depth beyond
12, and ignored dependency/build directories (`.git`, `.hg`, `.svn`,
`node_modules`, `target`, `dist`, `build`, `vendor`, `.next`, `.cache`). The
built-in scanner reads those bounded text files (lossily decoding UTF-8 and
skipping NUL/binary files) for private key blocks, likely credential
assignments, cloud credential markers, and disabled TLS verification. Built-in
findings return rule, file, line, and a description, never the matched value.

Installed active security extensions that declare a `security.rules`
contribution run in scan mode only if all four high-risk `security.*`
capabilities are granted and publisher trust accepts the package. In scan mode
the host sends the bounded scan file list to that extension's isolated worker
and serves bounded reads (<=1 MiB, strict UTF-8 text, no symlinks/escapes) only
for listed files. The worker returns finding candidates that are validated in
both the worker and parent, attributed to the extension's declared rule
metadata and source ID, deduplicated by fingerprint, and capped with the whole
report at 500 findings. Extension findings may contain bounded message (<=500
UTF-8 bytes) and optional evidence (<=240 UTF-8 bytes) supplied by the granted
extension; built-in findings and scan reports do not contain full source files
beyond that bounded evidence. The report also includes per-source status
(`ran`, `disabled`, `not-granted`, `failed`, `skipped`), rule summaries (only for
sources that ran), scanned file count, limits, and truncation. Results remain in
the desktop session or CLI output and are not persisted in Sled or application
logs. Only a `scan` audit event with plugin ID/version, publisher, outcome, and
bounded failure detail is appended to the local plugin audit log when a security
source is attempted; payloads, file contents, and findings are never written
there. The scanner is pattern-based and does not query a vulnerability database
or make network requests. The local npm installed-state check, SBOM export, the
confirmed registry latest-release check, and the confirmed OSV.dev advisory
check are separate dependency actions.

### Local logs and reviewed export

The desktop writes rotating daily application logs in its local data directory.
Logging covers runtime lifecycle and service state, not source contents, API
request or response bodies, database rows, managed-service output, or plugin
payloads. Opt-in persisted service logs are a separate bounded store under
`service-logs/` and are never merged into the application log preview or export.

The diagnostics action reads only the newest `developaa.log*` file, capped at
50 MB. It selects a bounded, newest-first tail of at most 256 KiB and skips any
individual line over 8 KiB. Before display, it redacts credential-like
assignments, quoted JSON fields, bearer/basic authorization values, cookies,
session identifiers, and credentials embedded in database or cache URLs. The
preview shows the exact bytes that would be saved.

Saving requires the preview's one-time snapshot identifier, writes only to a new
file outside the log directory, and never overwrites an existing file. The
export path does not upload anything. Redaction is pattern-based defense in
depth, so a developer should still review the preview before sharing it.

Settings also surfaces the data and logs folders resolved by the local core,
and the Data and logs copy/open actions create and reveal only those fixed
directories (`<data dir>` and `<data dir>/logs`). The persisted service-log
preference is stored by the local core in `<data dir>/service-logs/settings.json`
and is off by default.

### Manual update check and download

The preview desktop app has an explicit, manual-only update check in Settings.
No update request is made at startup, on a timer, or in the background. A
request starts only when the developer clicks **Check for updates** or
**Download update**, and the Settings section discloses that the check is
manual-only and sends no account, device, installation, or usage identifier.

The update check sends one HTTPS GET to the fixed
`https://api.github.com/repos/ACT91/Developaa/releases?per_page=20` endpoint
with a `Developaa/<version>` user agent. As with any GitHub request, GitHub
can see the user's IP address and standard request metadata; Developaa adds no
identifier. If a newer non-draft release has a supported installer for Windows
x86_64 or Linux x86_64, the app also fetches that release's `SHA256SUMS`
asset. macOS and other platforms are reported as unsupported for in-app
updates and no installer is offered.

Response and transfer limits are fixed: 20-second check timeout, 10-second
connect timeout, 900-second download timeout, at most 1 MiB for the release
list, 256 KiB for `SHA256SUMS`, and 512 MiB for the installer. Only HTTPS
origins for `github.com`, `api.github.com`, and GitHub release asset hosts
are accepted; release page and checksum links are restricted to
`https://github.com/ACT91/Developaa/releases`. Redirects are followed only to
allowlisted origins (at most five hops), and an installer's initial download URL
must stay under the release download prefix.

Clicking **Download update** streams only the selected installer to a
`.part` file under `<data dir>/updates/<tag>/`, checks the streamed byte
count against the release metadata, computes its SHA-256 digest, and compares
it with the entry in the same release's `SHA256SUMS`. The file is renamed into
place only when both match; a size mismatch, checksum mismatch, or interrupted
transfer deletes the `.part` file and reports an error. Results and downloaded
files are not tracked with telemetry. The downloaded installer is never
executed or installed by the app: the verified state shows its path, size,
digest, unsigned warning, and manual installation instructions, and **Show
downloaded file** opens the OS file manager after an explicit click. **Release
notes** and **SHA256SUMS** open the allowlisted GitHub release URLs in the
default browser.

The digest check detects transfer corruption or a mismatch between the installer
and `SHA256SUMS` from the same GitHub release. It is not a signed manifest and
does not establish independent publisher authenticity; preview installers are
unsigned and labeled `Preview - unsigned`. A debug-only loopback override for
local UI verification accepts only `http://127.0.0.1:<port>` and is compiled
out of release builds.

## Plugin boundary (local development)

Developaa runs local `.dap` packages as WebAssembly components through Wasmtime.
The host validates manifests and file hashes, checks each capability call
against persisted per-plugin grants, validates v1 request and successful
response payload schemas, and applies fuel, memory, instance, table, and payload
limits. Read capabilities accept only an empty JSON object, `notifications.create`
accepts only bounded `title` and `message` strings with no unexpected fields,
and manifest-only `ui.panel`/`ui.command` contributions cannot be host-called.
Handler responses with missing required or unexpected fields fail and are
audited; `git.status.read` responses exclude `changedFileDetails`,
`recentCommits`, and other undocumented fields.

The configured WASI context has no filesystem preopens, inherited standard
streams, environment variables, arguments, TCP, or UDP access. Host callbacks
expose only registered versioned capabilities. Plugins do not receive raw
Tauri commands, arbitrary filesystem paths, credentials, or the local IPC token.
A security extension is the one v1 case that receives project source text: only
in scan mode, only when its manifest has a `security.rules` contribution and all
four high-risk `security.*` capabilities are granted, and only for files in the
host-collected scan list (normal `run` has no scan context and returns
`{ "active": false }` for `security.scan.context`; the other security handlers
are unavailable). In scan mode the host grants/registers only the four security
capabilities, not metadata/notification/UI handlers, and applies scan-specific
limits: 100 million fuel, a 30-second guest wall-clock timeout, a 60-second
parent worker deadline, `min(files * 2 + 256, 20000)` capability calls, and at
most 1,000 finding events. `security.file.read` accepts only a listed path and
rejects symlinks, non-regular files, escapes/path mismatches, files over 1 MiB,
NUL/binary data, invalid UTF-8, and responses over 1 MiB;
`security.findings.report` accepts at most 500 findings per call and requires a
declared rule ID and a listed file. Evidence is bounded to 240 UTF-8 bytes and
messages to 500 UTF-8 bytes. Findings and evidence are returned to the session
report/UI/CLI, never written to the plugin audit log; scan audit events record
only `scan`, outcome, and bounded failure detail.
Each capability dispatch waits up to a two-second default handler deadline;
invalid request or response payload shapes, over-quota calls, timeouts, and
panics become failed capability calls recorded in the local plugin audit log
without payloads.
Each router allows 64 capability calls per normal invocation by default (or the
scan-mode limit above); later attempts return an error before handler dispatch,
and only the first over-quota call is audited. A timed-out handler cannot be
forcibly cancelled inside the live
worker and may continue detached on its worker thread until the invocation
returns; CLI and desktop invocations run the runtime and handlers in a
re-executed same-user worker process with a 30-second default parent hard
deadline (60 seconds for scan mode). The worker exits after its final event and
the parent kills and waits
for it on timeout, protocol violation, callback failure, or abnormal exit,
terminating detached handler threads and writing the final `run`/`scan` audit
outcome only after the worker has exited.

This is a development sandbox boundary, not a security certification. Worker
process containment is not an OS sandbox: the worker shares the user's OS
privileges and filesystem and network reachability, and the internal worker
mode marker is a mode selector, not a security boundary. Resource limits,
WASM isolation, and the process boundary do not protect against Wasmtime
vulnerabilities or bugs in host capability handlers. Local Ed25519 signatures
verify package integrity, and updates and rollbacks are recorded in a local
audit log. The first signed install pins the local developer key for the plugin
ID; a different key requires explicit `plugin trust-signer` replacement before
install or update. Local signatures and pins do not establish publisher
identity or revocation, and a first side-loaded version may be unsigned. A
separate explicit local publisher trust store can evaluate an optional manifest
`publisherId` against locally trusted roots, offline-imported dual-signed
rotation records, and signed revocation records; it fails closed when invalid,
does not change the local signer pin, and remains explicit local mutable state
rather than public publisher identity verification or trusted registry key
distribution. An OS-level sandbox beyond same-user worker process containment,
individual cancellation of a timed-out handler inside a live process, and an
independent external security review remain outstanding. The
[reviewer packet](external-review/README.md) is prepared, but no reviewer has
completed a report. Treat third-party `.dap` files as untrusted and install
only packages whose code you trust.

See [the extension platform architecture](../architecture/plugins.md) for the
host design, API, and remaining security gates.
## Transport security

- Windows named pipe `\\.\pipe\developaa`; Unix domain socket with `0600`
  permissions in the runtime directory.
- No TCP port is opened.
- A random 256-bit-equivalent token is written to `runtime.json` for the current
  user and required during the `initialize` handshake.
- On Unix, `runtime.json` is written with mode `0600`.
- The handshake negotiates a mutually supported protocol version, returns
  capability metadata (supported methods and the per-connection rate limit),
  and returns structured errors with machine-readable `kind` and `retryable`
  data.
- Frames are capped at 8 MiB; connections are capped at 32; handshakes time out
  after 15 seconds. After initialization each connection has a token bucket
  (default burst 80 requests, 40 per second); sustained over-budget frames (20
  consecutive) close the connection. Each connection has a bounded 256-frame
  write queue with 5-second enqueue and 10-second per-frame write timeouts, so a
  slow client cannot grow server memory without bound.

The JSON-RPC surface serves IDE connectors, the read-only task-oriented CLI, and
other authenticated local clients. It does not expose source-file reads,
arbitrary file reads, command execution, security scans, or arbitrary methods.
It includes
read-only metadata methods for dependency inventory, local npm installed-state
metadata, environment probes, local listening ports, saved API
collections/environment metadata/redacted history, saved database profile
metadata/query history, and the desktop host's in-memory managed-service
snapshot. The method table and structured-error, negotiation, rate-limit, and
backpressure behavior are documented in [docs/protocol/ipc.md](../protocol/ipc.md). The VS Code,
JetBrains, and Neovim connectors use only this metadata surface, validate
negotiated capabilities, log no runtime token, bound outgoing buffering, and
reconnect with bounded backoff. The desktop's `read_project_source` and
`scan_project_security` commands are separate Tauri commands and are not part of
that protocol; the CLI's local `security scan` does not expose file contents
over IPC either.

### Threat model and limits

The token protects against accidental cross-user or casual local access. It is
**not** a sandbox: any process running as the same user can read `runtime.json`
and connect, just as it can read the Sled database. Developaa is not designed to
defend a machine against a compromised local account. The task-oriented CLI uses
the same runtime handshake file and token, sends only documented read-only
requests, and never prints the token; its engine commands make no network
request or engine write.

The desktop tools add explicit local surfaces: file reads (source and diff
preview, bounded security scan reads including isolated extension workers, and
local npm installed-state metadata check), process execution (discovered
project tasks), local editor/file-manager launches for validated project
locations plus clipboard fallback, explicit HTTP health probes and validated
loopback open-in-browser actions, container inspection and confirmed lifecycle
controls through the Docker CLI, and outbound connections (API, PostgreSQL,
MySQL, probed HTTP/HTTPS targets, the configured Docker daemon/context, the
confirmed registry latest-release check, and the confirmed OSV.dev advisory
check) as well as local SQLite file reads. Their containment, read-only, task
allow-list, path-containment, editor/file-manager launch, credential-store, and
storage rules are the relevant controls. The read-only task-oriented CLI reaches
only the documented local IPC subset (dependency inventory, local npm
installed-state metadata, environment inspection/tool probes, raw listening
ports, saved API/database state metadata and redacted history, and the
desktop's managed-service snapshot) and cannot invoke these desktop-only
surfaces through IPC; its `open` command is a local OS file-manager launch after
read-only IPC workspace resolution, and its `security scan` command performs
the same local bounded scan (with local plugin/trust stores) after resolving the
workspace via IPC or local Core fallback. A compromised desktop webview could
invoke the registered Tauri commands, so validation must be enforced in Rust
rather than relying on the React UI. The CSP limits remote content but is not a
substitute for command-level validation.

Starting a project task is equivalent to running that project's code. The
developer should treat the project as trusted before launching a service. The
API inspector can address any HTTP target reachable from the machine, including
private network services; this is intentional for local development and is not
an SSRF protection layer. API secret values and database profile passwords
depend on the operating system credential store and are not encrypted by
Developaa; a process running as the same user may be able to read them, just as
it can read the Sled database.

There is no encryption at rest and no process sandbox. See the limitations
below.

## Data at rest

- Location: `%LOCALAPPDATA%\Developaa` (Windows) or
  `$XDG_DATA_HOME/developaa` / `~/.local/share/developaa` (Unix).
- Store: Sled, keyed by workspace ID and record kind, plus an opt-in
  `service-logs/` directory of per-workspace JSONL service log files and its
  `settings.json` preference. Bundled SQLite is linked only for the read-only
  SQLite database driver; it is not the engine store or a migration path.
- Contents: project metadata, normalized diagnostics, last git status, last
  activity, API collections and environment metadata with redacted request
  history, database connection profiles (URLs without passwords) and query
  history, the runtime handshake while the core is running, installed plugin
  files and grants, a store-level active-version marker, and the local plugin
  audit log. API secret variable values and PostgreSQL/MySQL profile passwords
  are not in Sled; they are stored only in the operating system credential
  store. SQLite profiles have no stored password. Service logs are absent unless
  local persistence was explicitly enabled; when present they are sanitized
  bounded service output stored unencrypted under `service-logs/`, not in Sled.
  Availability checks read only whether the registered root directory exists.
- The plugin audit log records plugin ID, version, publisher string, action
  (including `scan`), outcome, timestamp, and a bounded error detail. It does not
  record capability payloads, scan file lists, source contents, findings, or
  credentials. It is local, mutable, rotates at 1 MiB, and can be exported by
  the developer.
- The plugin store keeps a local signer pin per plugin ID with the key ID,
  public key, and pin timestamp. It is mutable local state, is not signed or
  tamper-resistant, and is removed when the last installed version is
  uninstalled.
- Developer signing keys created by `plugin keygen` are unencrypted files at the
  path the developer chose. Private key bytes are never copied into `.dap`
  packages or the plugin store.
- Source-viewer and diff-preview contents, security scan reports/findings and
  extension payloads, dependency inventory results,
  installed-state results, latest-release results,
  advisory results, listening-port results, container inspection and control
  results, HTTP health probe results, metadata search indexes, database
  schema snapshots, and database query
  result snapshots are not stored in the database or in Developaa logs.
  Open-in-editor outcomes and clipboard-fallback copies are not persisted by
  Developaa. API request and
  response headers, bodies, and secret values are not stored in Sled or in
  Developaa logs; saved API exports exclude secrets and history. Database query
  history stores the developer's SQL text and redacted errors locally; literal
  values typed into SQL are the developer's responsibility and can be cleared.
  Managed-service output is not stored unless local persistence is enabled, and
  even then it is kept only in the separate bounded `service-logs/` JSONL store,
  never in Sled or the application log files.
- Workspace removal deletes all records for that workspace, removes its API and
  database credentials from the operating system credential store, and deletes
  its opt-in persisted service log file. Desktop removal stops managed processes
  started from that project first, and never deletes project files. Uninstalling
  the app does not automatically delete the data directory or operating system
  credential-store entries; remove them manually to erase history.
- No encryption at rest. Rely on OS full-disk encryption for physical threat
  models.
- The local token and local transport do not provide confidentiality against a
  same-user process that can read the data directory.

## IDE trust

The VS Code extension declares limited support for untrusted workspaces and only
activates where workspace trust is granted, because it reads project metadata and
git state. The JetBrains plugin is configured in IDE settings and connects only
for a non-default open project; the Neovim connector is enabled through its
explicit `setup()` call. Each connector runs one fixed read-only `git status`
command without a shell and treats git unavailability as non-repository
metadata. The desktop source viewer, diff preview, and open-in-editor/file
location actions are separate desktop actions and are not triggered by any
connector.

## Configuration controls

Each signal can be disabled independently:

- `developaa.enabled`
- `developaa.captureDiagnostics`
- `developaa.captureGit`
- `developaa.captureActivity`
- `developaa.maxDiagnostics`
- `developaa.runtimeFile` for non-standard installations

The JetBrains plugin exposes equivalent enable, auto-connect, runtime-file,
per-signal capture, and diagnostic-cap settings under Settings → Tools →
Developaa; the Neovim connector exposes the corresponding `setup()` options.
Connector logs and status are local and bounded in memory; connectors do not
persist workspace data or the runtime token.

There is no background source collection to disable. The desktop viewer reads a
file only when invoked; security scans run only on explicit action; the deny
list and containment checks apply to viewer and scan requests, and extension
scan access additionally requires all four granted security capabilities.

## Desktop security

The Tauri webview is served from bundled assets with a restrictive CSP. The
React app does not load remote scripts, frames, fonts, or source-viewer assets
from a CDN. Inter, JetBrains Mono, icons, and Monaco are bundled with the
frontend. Monaco is loaded only when a source preview is opened.

The desktop command surface is deliberately bounded:

- `get_dashboard`, `get_project`, `get_runtime_status` — read-only snapshots;
- `register_project`, `remove_project`, `refresh_project` — registry mutation,
  engine git collection, and removal that stops managed processes first;
- `read_project_source` - one scoped, read-only file for the viewer;
- `read_project_diff` - bounded read-only staged/unstaged/untracked unified diff
  for one validated project path (local git CLI without a shell, 256 KiB per
  section, 15-second timeout, binary/truncation flags, no Git writes);
- `open_project_location` - validates one relative project path inside the
  registered root (allowing deleted files via an existing ancestor) and opens a
  detected VS Code-family CLI with fixed arguments or the OS file manager; the
  frontend copies the absolute location to the clipboard if both launches fail;
- `inspect_environment` — version probes and manifest metadata for a registered
  workspace;
- `inspect_dependencies` — direct declarations from supported manifests plus
  resolved versions from root-level lockfiles in a registered workspace;
- `check_dependency_installed_state` — an explicit local check of direct
  registry-identified npm entries resolved in `package-lock.json`,
  `pnpm-lock.yaml`, or `yarn.lock` against `node_modules/<package>/package.json`
  metadata; bounded to 200 checked packages, 256 KiB per metadata file, and
  4 MiB total reads, with canonical root containment and symlink/reparse-point
  rejection; no network, writes, or persistence, and results are session-only;
- `export_dependency_sbom` — an explicit CycloneDX 1.5 JSON export of the
  resolved dependency snapshot to a new local file outside application data;
- `check_dependency_updates` — an explicit npm/crates.io/PyPI/Packagist
  latest-release lookup for direct registry-identified resolved package names;
  the UI asks for confirmation first, endpoints are fixed, package names are
  validated, redirects are disabled, requests and responses are bounded, no
  versions, paths, or contents are sent, and results are session-only;
- `check_dependency_advisories` — an explicit OSV.dev lookup of
  registry-identified resolved package names, versions, and ecosystems; the UI
  asks for confirmation first, endpoints are fixed, requests and responses are
  bounded, no paths or contents are sent, and results are session-only;
- `start_project_script`, `restart_project_script`, `stop_project_script`,
  `dismiss_orphaned_service`, `list_managed_services` — project task lifecycle
  and session metadata: the task id is revalidated against a freshly discovered
  catalog and commands use fixed argument lists without a shell; output lines
  are bounded to 8 KiB with a truncation marker and duplicate starts are
  rejected; stop, project removal, and app exit terminate managed process
  trees;
- `get_service_log_settings`, `set_service_log_persistence`,
  `list_persisted_service_logs`, `clear_persisted_service_logs` — explicit
  opt-in local persistence of sanitized, bounded service output (off by default,
  hex-named per-workspace JSONL files, credential-pattern redaction before
  writing, retention display and clear controls, project-removal cleanup);
  session output stays in memory when persistence is off, and persisted logs are
  excluded from the application log export;
- `list_listening_ports` — local TCP listeners annotated with managed-service
  correlation for the tracked PID and its descendants (exact-PID fallback when
  parent data is unavailable);
- `open_service_url` - explicit open-in-browser action for a listening address
  and nonzero port, restricted to loopback/unspecified/localhost listeners and
  launched through the OS default browser with a fixed HTTP URL and no shell;
- `list_containers` — explicit Docker CLI container listing (latest 100
  containers, fixed read-only arguments, 10-second timeout, bounded output) with
  session-only results and exact Compose working-directory project attribution;
- `control_container` — explicit confirmed Docker CLI `start`, `stop`, or
  `restart` for a validated 12–64-character hex container ID, using fixed
  arguments without a shell and a 20-second timeout with bounded output;
  results are session-only and contact the configured Docker daemon/context,
  which may be remote;
- `probe_service_http` — explicit one-shot GET to a validated `http`/`https`
  URL without embedded credentials, no redirect following, 5-second timeout, at
  most 64 KiB discarded body, URL-omitting errors, and session-only status and
  timing output; headers and bodies are not returned, logged, or persisted;
- `build_workspace_index` — explicit local in-memory metadata search index
  over existing project metadata, diagnostics, supported manifests/lockfiles
  (up to 50 available projects), and local TCP listeners; bounded and
  field-clipped, with truncation and failure reporting, no source file reads,
  no persistence, and no network access;
- `get_api_workspace`, `save_api_workspace`, `clear_api_history` — read and
  persist workspace-scoped collections, environment metadata, and redacted
  history; saves validate bounds and IDs and preserve history;
- `send_api_request` — one explicit HTTP/HTTPS request after resolving
  environment variables and keyring secrets, with redacted history recording;
- `set_api_secret`, `clear_api_secret`, `get_api_secret_status` — operating
  system credential-store writes, removals, and presence checks for declared
  secret variables; values are never returned;
- `import_api_workspace`, `export_api_workspace` — explicit bounded local import
  (atomic merge without overwrites) and new-file-only export of collections and
  environment metadata without secrets or history;
- `get_database_workspace`, `save_database_workspace`, `clear_database_history`
  — read and persist workspace-scoped PostgreSQL, MySQL, and SQLite connection
  profiles and bounded query history; saves validate profile URLs and bounds,
  preserve history, and remove stale credentials for deleted profiles or
  profiles that no longer use passwords;
- `set_database_secret`, `clear_database_secret`, `get_database_secret_status`
  — operating system credential-store writes, removals, and presence checks for
  saved PostgreSQL/MySQL connection profiles; passwords are never returned and
  SQLite profiles do not access the credential store;
- `inspect_database_schema` — one explicit read-only schema inspection using a
  saved profile (and keyring password for PostgreSQL/MySQL);
- `run_database_query` — one explicit read-only PostgreSQL, MySQL, or SQLite
  query with bounded results, redacted error history, and locally stored SQL
  text;
- `cancel_database_query` — explicit cancellation of the active query for the
  selected workspace and profile; sends PostgreSQL `pg_cancel_backend` or MySQL
  `KILL QUERY` over a separate same-profile connection, interrupts SQLite
  locally, or aborts before submission when no server target exists, and records
  a cancelled history entry;
- `export_database_result` — CSV or versioned JSON export of the displayed
  query result snapshot to a new local file outside application data;
- `scan_project_security` — explicit bounded local unified scan: built-in
  credential/TLS pattern rules plus installed active security extensions
  (validated packages, saved grants, all four security capabilities, publisher
  trust, isolated scan worker with bounded reads/findings), 5,000-file/1 MiB/
  depth-12 limits, 500-finding cap, per-source status/truncation, session-only
  results, and audit outcome/bounded-error entries without payloads or
  findings;
- `get_app_info`, `get_update_state` — read runtime version, channel,
  signing status, platform, and the current session's last update result or
  verified download path; no network;
- `check_for_updates` — explicit manual release-list check against the fixed
  GitHub endpoint, with optional `SHA256SUMS` fetch for a newer supported
  release, bounded responses, fixed timeouts, and no request payload;
- `download_update` — explicit download of the selected allowlisted
  installer asset to `<data dir>/updates/<tag>/`, streaming to `.part`,
  checking declared size and SHA-256 digest from `SHA256SUMS`, removing a
  mismatched file, and never executing or installing it;
- `reveal_downloaded_update` — explicit OS file-manager reveal of the
  validated downloaded installer path inside `<data dir>/updates/`;
- `open_release_link` — explicit default-browser open of a validated
  `https://github.com/ACT91/Developaa/releases` link;
- `preview_logs`, `export_logs`, `discard_log_export_preview` — sanitized log
  review and explicit save;
- plugin package inspection, install, enable/disable, run, rollback, uninstall,
  and audit read/export — local host lifecycle on explicit actions; the plugin
  scan contribution is exercised only through `scan_project_security` or the
  local CLI `security scan`.

No command provides a general file browser, arbitrary shell execution, or
unrestricted process control. `read_project_source` enforces the
registered-root, containment, deny-list, and size/UTF-8/binary checks described
above. `read_project_diff` applies the same containment and sensitive-path
checks before running bounded read-only git diff commands for one path, and
`open_project_location` resolves only validated relative paths inside a
registered root before using fixed editor-CLI or file-manager arguments. The Tauri capability file grants only the default core permissions; the
custom commands are registered by the desktop shell.

The source viewer, diff preview, and open-location command are part of the
current desktop. Any change must preserve these boundaries; documentation must
not describe them as a general-purpose editor, file browser, or source-analysis
feature.

## Review record and release boundary

The [security review record](review.md) lists the controls, fixed findings,
accepted risks, and open release gates for this baseline. Supported platforms,
signing, checksums, upgrade behavior, and the release checklist are documented
in [release engineering](../release/README.md). The preview app implements the
manual update check and checksum-verified download described in
[auto-update.md](../release/auto-update.md); signed in-app installation,
automatic execution, and the signed manifest described there are not
implemented.

## Reporting

If you find a security issue, avoid opening a public issue with exploit
details. Contact the maintainers privately and include reproduction steps and
affected versions.
