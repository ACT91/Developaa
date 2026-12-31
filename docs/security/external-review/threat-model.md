# Developaa threat model

This threat model is written for an external reviewer and for automated
scanners. It describes the intended security boundaries, the attacker models
that matter, and the severity guidance for this project. It is not a claim that
every control is perfect.

## Project and scope

Developaa is a local-first desktop workspace built with Rust, Tauri 2, React,
and a local WebAssembly plugin host. It inspects registered project folders,
displays IDE diagnostics and read-only Git state/diffs, runs discovered project
tasks (package scripts through the detected package manager and fixed native
Cargo/Go/Make/Composer adapters), opens validated locations in a local editor
CLI or file manager, saves API
collections and environments and database connection profiles, sends HTTP
requests using OS credential-store secrets, runs explicit HTTP health probes,
queries saved PostgreSQL and MySQL profiles in read-only transactions or local
SQLite files read-only, lists Docker containers and performs confirmed
start/stop/restart lifecycle actions on explicit action, compares direct
registry-identified
resolved dependency versions with current npm/crates.io/PyPI/Packagist latest
releases, checks resolved versions against OSV.dev on explicit actions, and compares direct
registry-identified npm entries resolved in `package-lock.json`,
`pnpm-lock.yaml`, or `yarn.lock` with local `node_modules` metadata on an
explicit local action. It performs bounded local security scans (built-in
credential/transport patterns plus rules from installed active security
extensions), previews source files, and runs local `.dap` plugins.

The review covers the repository at `0.1.0`, including:

- `apps/desktop/src-tauri` — Tauri shell, commands, process manager, log export;
- `crates/` — engine, protocol, IPC, storage, projects, diagnostics, Git,
  analysis, API model/redaction, database model/redaction, plugin host, plugin
  SDK, daemon;
- `extensions/vscode` — local IDE connector;
- `.github/workflows` and release scripts — build and release integrity;
- the local plugin preview, but not a marketplace or remote registry.

## Assets

- source code and project files that the developer opens;
- project names, paths, Git state, diagnostics, and activity metadata;
- the local IPC token and runtime handshake file;
- saved database profile metadata with local file paths for SQLite,
  PostgreSQL/MySQL passwords in the OS credential store, local query history,
  schema snapshots, and query results;
- HTTP request and response data, API collections and environment metadata,
  redacted request history, and API secret values in the OS credential store;
- local export files, including API metadata and database result exports;
- application logs and plugin audit records;
- plugin packages, manifests, signatures, capability grants, and audit logs;
- session-only security scan reports, including bounded extension finding
  message/evidence text (not persisted to Sled or logs);
- release artifacts, checksums, and provenance.

## Trust boundaries

### Operating-system account

The user's OS account is the primary trust boundary. Developaa does not defend a
machine against a process running as the same user. Such a process can read the
runtime token, the Sled database, logs, and project files, can invoke the local
IPC endpoint, and may be able to read API secrets through the operating system
credential store depending on platform policy. This is documented in the privacy
and review records.

### Webview to Rust host

The React webview is less trusted than the Rust host. A dependency compromise,
CSP bypass, or content-injection bug could run script in the webview and invoke
any registered Tauri command. Therefore:

- the Rust command layer must validate paths, URLs, queries, script names,
  plugin packages, API workspace metadata, database profiles and secrets,
  import/export destinations, and secret variable/profile declarations;
- container listing accepts no webview-supplied input, must keep its `docker ps`
  arguments fixed, and must stay read-only and bounded; container lifecycle
  actions accept an action and container ID, must restrict the action to
  `start`/`stop`/`restart`, require a 12–64-character ASCII hexadecimal ID, use
  fixed Docker CLI arguments without a shell, and bound time and output; UI
  confirmation is not enforced in Rust, so a compromised webview can invoke an
  action for any valid hex ID;
- explicit HTTP health probes accept one URL, must allow only `http`/`https`
  URLs with a host and no embedded credentials, send one GET without following
  redirects, enforce time and discarded-body bounds, return only status/timing
  metadata, omit the URL from errors, and persist nothing; a compromised webview
  can invoke a probe without UI confirmation;
- registry latest-release checks accept no webview-supplied URL and must keep
  endpoints fixed, send only direct registry-identified package names, and stay
  bounded; a compromised webview can invoke them and the OSV.dev advisory check
  without the UI confirmation step;
- the local npm installed-state check accepts only a workspace ID, must stay
  within the canonical registered root, reject symlinks and platform reparse
  points, and enforce package, file, and byte caps with no network or writes;
- `scan_project_security` accepts only a workspace ID, must run on the
  registered canonical project root with the shared bounded collector (5,000
  files, 1 MiB per file, depth 12, ignored dependency/build directories and
  symlinks skipped), run the built-in pattern scan and each eligible installed
  security extension independently, and keep the report session-only. A
  compromised webview can invoke a scan without an extra UI confirmation; the
  scan can read bounded local project source and pass the bounded file list and
  listed-file reads only to active granted security extensions inside isolated
  scan workers. Extension failures must stay per-source, findings must be
  revalidated/attributed/deduplicated/capped at 500, and scan audit entries must
  not contain payloads, source text, or findings;
- a compromised webview can overwrite or delete credential-store entries for
  variables declared as secret in saved API metadata or password-bearing
  PostgreSQL/MySQL profiles declared in saved database metadata, just as it can
  send requests that resolve API secrets or run queries that resolve database
  passwords or read a saved SQLite file;
- the webview must not be the only enforcement point for a boundary;
- the CSP is defense in depth, not an authorization system.

The production CSP allows local assets, Tauri IPC, data images, and inline
styles. It does not allow remote scripts. The development CSP additionally
allows the Vite WebSocket on `localhost:1420`.

### Local IPC peers

The VS Code connector, the read-only task-oriented CLI, and other local IPC
clients authenticate to the IPC server (embedded in the desktop or headless
daemon) with a random token written to a per-user runtime file. On Unix the file
and socket are mode `0600`; on Windows the runtime-file ACL is tested. The token
is compared in constant time, `initialize` must be the first frame, and the
handshake negotiates a mutually supported protocol version from the requested
version and optional ordered `supportedProtocolVersions` list, returning
capability discovery (`supportedMethods`, `rateLimit`) and structured errors.
Frames are capped at 8 MiB, connections at 32, and handshakes time out after
15 seconds. After initialization a per-connection token bucket (default burst
80 requests, 40 per second) returns `-32006` with `kind: "rate_limited"` and
`retryAfterMs`; 20 consecutive rate-limited frames close the connection. Each
connection has a bounded 256-frame write queue with a 5-second enqueue timeout
and a 10-second per-frame write timeout. The VS Code connector checks
capabilities before sending, retries a `rate_limited` request at most twice
after the advertised bounded delay, bounds its outgoing buffer at 8 MiB, and
reconnects with bounded backoff after handshake rejection or timeout, heartbeat
failure, socket close, or an oversized frame.

The IPC surface exposes project registration, diagnostics, Git, activity,
dashboard reads, and read-only metadata methods: dependency inventory, the local
npm installed-state metadata check, environment inspection and fixed version
probes, local listening ports, saved API collections/environment
metadata/redacted history, saved database profile metadata/query history, and
the desktop host's in-memory managed-service snapshot. It does not expose
arbitrary file reads, source-file reads, security scan execution or results,
command execution, secrets, API or database mutations/queries, service controls,
mutations beyond registration and publication, or the Tauri command surface. A
same-user process can still read the token and use the documented IPC methods.
The task-oriented CLI is a client of this surface: it sends only read-only
requests, never prints the token, and makes no network requests or engine
writes; its `open` command resolves a workspace over read-only IPC and then
launches the local OS file manager for the validated directory without a shell.
Its local `security scan` command resolves the workspace over IPC when reachable
(or falls back to local Core storage to select it) and then runs the bounded
scan on local files with local plugin/trust stores; no source contents cross
the IPC socket.

### Project content

Project files, manifests, and `package.json` scripts are untrusted input. The
source viewer and per-file diff collection canonicalize the root and candidate,
rejects absolute paths, traversal, symlink/reparse escapes, sensitive names and
suffixes, non-regular files, oversized files, binary data, and dependency/build
directories; deleted diff paths are allowed only through a nearest existing
ancestor inside the root, and diff commands use fixed git arguments without a
shell, 256 KiB per section, and a 15-second timeout. `open_project_location`
validates a relative path inside the registered root (allowing deleted files
through an existing ancestor and rejecting absolute/traversal/NUL/symlink/
sensitive paths) and launches a detected VS Code-family CLI with fixed
arguments or the OS file manager as fallback; if both launches fail, the
frontend copies the absolute location to the clipboard. No project file is
modified by diff or open-location actions. The
security scan collector reads bounded local text files (5,000 files, 1 MiB each,
depth 12, ignoring symlinks and ignored dependency/build directories). Built-in
findings return only rule, file, line, and description, never the matched value.
Installed active security extensions are evaluated as independent sources; only
those with a manifest `security.rules` contribution, all four granted security
capabilities, enabled state, consistent saved grants, and accepted publisher
trust run in a scan-mode worker. The worker receives the bounded scan file list,
may lazily read only listed files with strict containment/text checks, and
reports findings that are validated and attributed in both worker and parent,
deduplicated by fingerprint, and capped at 500 with truncation/status reporting.
Extension findings may contain bounded message/evidence text supplied by the
granted extension; scan reports stay session-only (or CLI output), and scan
audit entries contain only action, outcome, and bounded failure detail.

Launching or restarting a project task is an explicit trust
decision. It runs the project's code with the developer's privileges, exactly
like a terminal. It is not sandboxed. The command only accepts a task id from a
freshly discovered catalog (package scripts with the detected package manager,
Cargo, Go, Make, and Composer tasks), revalidates it server-side, rebuilds
fixed arguments from an allow-list without shell interpolation, and allows one
managed process per project task at a time.
Captured output lines are bounded to 8 KiB with a truncation marker, and
process metadata, session output, and exit status stay in memory for the
session by default. Opt-in persisted service logs are off by default (missing
or corrupt settings fail closed to off); when enabled, credential-like values
are redacted before lines are appended to per-workspace hex-named JSONL files
under `service-logs/`, lines are capped at 8 KiB, and files retain at most 500
lines and 256 KiB per workspace by compacting at twice the limits. Clear
controls delete one workspace or all persisted logs, disabling only stops new
writes, and project removal deletes that workspace's log file. Persisted logs
are stored unencrypted in local app data, are never merged into application log
export, and are never uploaded.

Read-only container inspection is a separate explicit action that accepts no
input. It runs the installed Docker CLI with fixed arguments (`docker ps --last
100 --format <fixed tab-separated template>`) without a shell, with a 10-second
timeout, 1 MiB stdout cap, 16 KiB stderr cap, and 512-character field clipping.
Malformed lines and empty or non-hex IDs are skipped. It never modifies
containers, never reads container logs, and never runs Compose. The daemon
response is untrusted display input: fields are clipped and rendered as text,
and workspace attribution requires the Compose working-directory label to
canonicalize to exactly a registered project root (case-insensitive on Windows).
The action contacts the Docker daemon/context configured in the developer's
Docker CLI, which may be remote; results are session-only and never written to
Sled or logs.

Container start, stop, and restart are separate confirmed actions in the
service view (`control_container`). The Rust command accepts only `start`,
`stop`, or `restart` and a trimmed 12–64-character ASCII hexadecimal container
ID, then runs fixed arguments without a shell (`docker start <id>`, `docker stop
--time 10 <id>`, or `docker restart --time 10 <id>`) through the Docker CLI on
PATH with a 20-second timeout, 16 KiB stdout cap, 8 KiB stderr cap, and
512-character clipped error detail. The UI asks for confirmation naming the
container and noting the configured daemon/context may be remote, then refreshes
the snapshot; the Rust command does not enforce confirmation, so a compromised
webview can invoke it for any valid hex ID. The controls never read container
logs, run `exec`/`rm`, or run Compose, and results are session-only. They contact
the daemon/context configured in the developer's Docker CLI, which may be
remote; a timeout reports that the daemon may have accepted the action before
the CLI was stopped.

An explicit HTTP health probe (`probe_service_http`) accepts one URL up to 2,048
characters, requires an absolute `http`/`https` URL with a host, and rejects
embedded username/password credentials. It sends one GET using reqwest's
default TLS verification and a fixed Developaa user agent, with a 5-second total
timeout, 3-second connect timeout, and redirects disabled; it drains and
discards at most 64 KiB of response body and returns only the status code,
reason phrase, 2xx `healthy` flag, duration, and timestamp. The UI does not ask
for a separate confirmation before a probe, a compromised webview can invoke the
command directly, and the URL need not belong to a managed service. Probing can
reach localhost, private networks, and remote hosts, and a GET may cause side
effects on a non-idempotent endpoint. Errors use generic categories and never
echo the URL or query string; results are session-only and are never logged or
persisted.

Metadata search (`build_workspace_index`; labeled "Metadata Search" /
"Workspace metadata search") accepts no input and assembles a
bounded, session-only index from existing project summaries and diagnostics, the
existing dependency inventory of supported root manifests and lockfiles for at
most 50 available projects, and the local TCP listener snapshot. It never reads
source files, persists the index, or contacts the network; the UI states that
source files are not indexed and this is not full-text source search. Caps are
200
projects, 2,000 diagnostics, 1,500 declared and 2,500 resolved dependency
entries, and 500 ports; text fields are clipped to 512 characters, dependency
scans run at concurrency 4, and truncation, unavailable projects, snapshot and
dependency failures, skipped projects, and port errors are reported. Indexed
fields are untrusted display text rendered as text; project links resolve only
by registered workspace ID.

The local npm installed-state check re-reads the dependency inventory and reads
only `node_modules/<package>/package.json` metadata for at most 200 distinct
direct registry-identified npm entries resolved in `package-lock.json`,
`pnpm-lock.yaml`, or `yarn.lock`. Direct Cargo, Python, Composer, local, git,
unconfirmed, and rejected-name entries are skipped and counted; transitive packages are not
checked. The project root is canonicalized;
`node_modules`, each package/scope directory, and `package.json` are checked with
symlink metadata so symlinks and platform reparse points are rejected, and the
canonical metadata path must remain under the root. Only the matching manifest
name and a short ASCII version token are returned. Each metadata file is capped
at 256 KiB and total metadata reads at 4 MiB; invalid, oversized, missing, or
unreadable metadata is reported as unverified or missing, and budget exhaustion
marks truncation. The action uses no network, asks for no confirmation, writes
nothing, and keeps results session-only; it does not verify Cargo, Python,
Composer, or transitive installed state, declared-range compatibility,
advisories, or fixes.

### Plugin content

A `.dap` package is untrusted until validated. The host validates the manifest
and file hashes, verifies a local Ed25519 signature for updates, pins the first
signed package's local developer key per plugin ID (a different key requires
explicit `plugin trust-signer` replacement; the pin is local mutable state, not
publisher identity or revocation), evaluates an optional `publisherId` offline
against a separate explicit local publisher trust store (explicitly trusted root
keys, imported dual-signed rotation records, imported signed revocation records,
fail-closed state validation, and no network or registry verification; it is
local mutable policy, not public publisher authentication or independent
review), stores explicit
per-plugin capability grants, and runs the guest as WebAssembly with fuel,
memory, instance, table, payload, output, and wall-clock limits. The WASI context
has no filesystem preopens, inherited standard streams, environment variables,
arguments, TCP, or UDP. Host callbacks expose only registered capability
handlers. Each capability dispatch waits at most a configurable two-second
handler deadline and turns invalid request or response payload shapes, timeouts,
or panics into audited capability failures. Successful handler responses are
validated against `$defs.hostCallResponses`; missing required fields, unexpected
fields, and wrong types fail the call, and `git.status.read` responses are
sanitized to documented Git fields without `changedFileDetails`,
`recentCommits`, or other project fields. Each normal invocation has a 64-call
host capability quota by default (scan mode uses
`min(files * 2 + 256, 20000)`); excess calls fail before handler dispatch and
only the first excess call is audited. The router enforces the per-capability v1
request payload schemas: metadata read capabilities and
`security.scan.context`/`security.files.list` require an empty JSON object,
`notifications.create` accepts only bounded `title` and `message` strings with no
unexpected fields, `security.file.read` accepts only a bounded listed-file path,
`security.findings.report` accepts at most 500 validated findings per call, and
manifest-only `ui.panel`/`ui.command` contributions cannot be host-called or
registered as handlers. A security contribution in the manifest (1-64 bounded
rules, unique IDs, built-in IDs reserved) requires all four high-risk
`security.*` capabilities; requesting any `security.*` capability without the
contribution is rejected. In normal `run`, only `security.scan.context` is
registered and returns `{ "active": false }`. In scan mode the router grants and
registers only the four security handlers with 100 million fuel, a 30-second
guest wall-clock timeout, a 60-second parent worker deadline, and at most 1,000
finding events. `security.file.read` canonicalizes root and target, accepts only
a file from the supplied scan list, and rejects symlinks, non-regular files,
escapes/path mismatches, files over 1 MiB, NUL/binary content, invalid UTF-8, and
responses over 1 MiB. Findings are validated in worker and parent (declared rule
ID, listed relative file, line 1-10,000,000, column 1-10,000, non-empty message
<=500 UTF-8 bytes, optional evidence <=240 UTF-8 bytes), deduplicated by
fingerprint, attributed to declared host rule metadata and source ID, and capped
at 500 in the report with truncation flagged.

CLI and desktop plugin invocations run the runtime and handlers in a
re-executed same-user worker process with bounded JSON/NDJSON protocol events
and a 30-second default parent hard deadline (60 seconds for scan mode). The
parent validates every event, forwards notifications (outside scan mode), and
kills and waits for the worker on timeout, malformed/oversized/extra output,
callback failure, or abnormal exit. A normal worker exits after its final event,
terminating any handler thread still detached from a timed-out call; the parent
waits for the worker to exit before appending the final `run` or `scan` audit
outcome. Each security source is evaluated independently; disabled and
not-granted sources are reported as opt-outs, inactive rollback versions are not
scan sources, and invalid packages/failed workers are per-source failures rather
than whole-scan failures. Scan audit events contain only action, outcome, and a
bounded failure detail, never payloads, file lists, source text, or findings.
This is process containment, not an OS
sandbox: a Wasmtime bug, a host-handler bug, or a slow host handler still shares
the host user's privileges and filesystem/network reachability. An OS-level
sandbox, individual live-process handler cancellation, and an external security
review remain open.

### Network peers

The HTTP inspector sends requests to arbitrary `http` and `https` URLs, including
localhost and private networks. Methods are limited, headers are validated,
request bodies are capped at 1 MB, responses at 5 MB, and the timeout is 60
seconds. Saved and resolved URLs reject embedded credentials, and sensitive raw
headers require environment placeholders or authentication helpers. Templates
are substituted in a single pass. Collections, non-secret environment variables,
environment metadata, and redacted history are stored per workspace in Sled with
count and size bounds; secret values live only in the OS credential store and
are resolved only when the developer sends a request. History records redacted
URLs and errors without headers, bodies, or secrets. Imports are capped at 32 MB
and merge atomically without overwriting existing items; exports contain no
secrets or history and only write new files outside application data. Redirects
follow the HTTP client defaults. The inspector is not an SSRF protection layer;
reaching local services is intentional for a developer tool.

The database inspector uses saved workspace-scoped profiles for PostgreSQL,
MySQL, and SQLite. PostgreSQL URLs accept only `postgres://` or
`postgresql://` with a host (or host query parameter); MySQL URLs require
`mysql://` with a host and accept only documented connection parameters
(`sslmode`/`ssl-mode`, `charset`, `collation`, `timezone`/`time-zone`,
`statement-cache-capacity`, and `tls-sni-servername`). Both reject embedded
passwords, fragments, and likely credential query parameters; passwords live
only in the OS credential store under the `developaa.database` service and are
inserted into the URL in memory at connection time. SQLite profiles require an
absolute `sqlite://` path, reject credentials, hosts, ports, fragments,
`:memory:`, relative paths, `file:` URIs, percent-encoded separators or
delimiters, and NUL bytes, and allow only `mode=ro`, `immutable`, and `cache`
options; they have no password and are opened read-only with bundled SQLite
without URL-parsing fallback. Stale credentials are removed when profiles or
workspaces disappear or a profile switches to SQLite. Schema inspection and
queries use a read-only transaction for PostgreSQL (`BEGIN READ ONLY`) and
MySQL (`START TRANSACTION READ ONLY`) and a read-only connection for SQLite,
with a 10 second connect timeout; schema inspection reads `information_schema`
or `sqlite_schema`/`pragma_table_info`, caps at 300 tables and 2,000 columns,
and marks truncation. Queries are restricted to `SELECT`, `WITH`, or `EXPLAIN`
after leading SQL comments, must pass a dialect-aware single-statement check
that rejects multiple statements, unterminated literals/comments, MySQL
executable comments, and MySQL `SELECT ... INTO OUTFILE`/`DUMPFILE`, have a 15
second timeout, fetch at most 501 rows, display at most 500 rows, reject results
over 256 columns, and bound cells to 32K characters plus a truncation marker.
The database user's grants (PostgreSQL/MySQL) or local file permissions (SQLite)
are the real write boundary. Read-only enforcement and statement gates are
defense in depth, not a sandbox for database functions with side effects. Query
history is local, bounded to 50 entries, stores SQL text and redacted errors,
and can be cleared; SQL text may contain literal values the developer typed.
Schema snapshots and result rows stay in memory, and result exports write only
new files outside application data without connection metadata or SQL text. An
explicit cancel action is scoped to the active query for the selected workspace
and profile: it records cancellation intent, aborts before query submission
when no server target is known, and otherwise opens a separate short-lived
same-profile connection (10 second connect timeout, 5 second cancel timeout) to
call `pg_cancel_backend` for the recorded PostgreSQL backend PID or `KILL QUERY`
for the recorded MySQL connection ID (MySQL requires privileges over that
connection). SQLite cancellation interrupts the local query with a progress
handler reading atomic flags. A user-cancelled attempt is recorded in history as
`cancelled` without a row count or error; cancellation leaves the read-only
transaction, query limits, and 15 second timeout unchanged. Writes and
migrations remain unimplemented.

The registry latest-release check compares direct registry-identified resolved
versions with current latest releases only after a confirmation step in the
desktop UI. It validates package names, builds fixed `registry.npmjs.org`,
`crates.io`, `pypi.org`, and `repo.packagist.org` URLs, sends only package names
for at most 100 distinct direct package versions, disables redirects, and bounds
concurrency, time, timeouts, and response size. Transitive entries are not
requested, and local, git, custom-registry, direct-URL, unconfirmed, and
rejected-name direct entries are skipped. Results are session-only and reflect
third-party registry state; they do not establish installed state,
declared-range compatibility, advisories, or fixes. Python and Packagist version
comparisons are conservative numeric release comparisons and mark
pre-release, post-release, dev, local, or branch forms as cannot compare unless
strings are exactly equal. The Rust command accepts no URL, but a compromised
webview could invoke it without the UI confirmation step.

The OSV.dev advisory check sends a fixed-schema query to `api.osv.dev` only
after a confirmation step in the desktop UI. It sends the names, versions, and
ecosystems of registry-identified lockfile entries, never project paths, file
contents, or the SBOM, and bounds the number of queries and detail requests,
response sizes, concurrency, and time. The Rust command accepts no URL, but a
compromised webview could invoke it without the UI confirmation step.

### Release supply chain

Tag-driven release workflows build installers, flatten assets, generate
`SHA256SUMS`, attest artifacts, and create a draft release. The signed workflow
fails closed when signing secrets are missing. The current public preview is
unsigned and Windows/Linux only. GitHub Actions are referenced by tag rather than
commit SHA, which is a supply-chain hardening opportunity.

## Attacker models

| ID | Attacker | Capability | Primary concern |
| --- | --- | --- | --- |
| A1 | Malicious project | Controls files, manifests, and `package.json` scripts in a project the developer registers or opens | path escape, source exfiltration, script argument injection, scan/log injection |
| A2 | Malicious plugin | Controls a `.dap` package the developer installs | host escape, capability bypass, resource exhaustion, audit tampering |
| A3 | Compromised webview | Runs script in the webview through a dependency or content bug | invoking commands with arbitrary paths, URLs, queries, or export destinations |
| A4 | Same-user process | Runs as the developer on the same machine | reading the IPC token, database, logs, and project files; calling IPC methods |
| A5 | Malicious network peer | Controls an HTTP, PostgreSQL, or MySQL endpoint, a Docker daemon/context target, an npm/crates.io/PyPI/Packagist registry response, or an OSV.dev response the developer contacts | response parsing, resource exhaustion, error leakage, query side effects, untrusted registry, advisory, or container text |
| A6 | Compromised dependency or build | Controls a crate, npm package, action, or build step | code execution in the app or release artifact |
| A7 | Release attacker | Can alter artifacts, tags, or release metadata | unsigned or substituted installers, checksum mismatch, provenance mismatch |

## Security goals

1. No source contents, telemetry, credentials, project paths, or lockfile
   contents are uploaded by Developaa. The outbound dependency actions are the
   confirmed registry latest-release check, which sends direct
   registry-identified package names only, and the confirmed OSV.dev advisory
   check, which sends registry-identified package names, versions, and
   ecosystems.
2. The source viewer, per-file diff collection, open-location action, and
   security scan collection cannot read or target outside a registered project
   root, sensitive files are denied to viewer/diff/open-location, scan
   collection skips symlinks and ignored dependency/build directories within
   its caps, and diff/open-location use fixed arguments without a shell.
3. Exports write only new files outside application data and never overwrite
   existing files.
4. Only tasks from a freshly discovered project catalog can be launched or
   restarted, with fixed arguments rebuilt server-side and no shell; they run in
   the project root with explicit user action, only one managed process per
   project task is tracked at a time, and stop/project removal/app exit
   terminate managed process trees.
5. The HTTP and database inspectors enforce their documented methods, schemes,
   limits, timeouts, read-only transactions or read-only SQLite opens, and
   credential-store boundaries, and secret values remain in the OS credential
   store. Explicit HTTP health probes send only one GET to a validated
   HTTP/HTTPS URL without embedded credentials, do not follow redirects, bound
   time and discarded body bytes, and return only status/timing metadata.
6. The IPC token is not exposed to the webview or plugin guests; handshake
   ordering, protocol negotiation, capability discovery, structured error
   fields, framing, per-connection rate limits, and the bounded write queue are
   enforced. A connector checks advertised capabilities before sending, bounds
   its own outbound buffering, retries only structured `rate_limited` errors
   within a bounded budget, and reconnects with bounded backoff after protocol,
   heartbeat, or socket failures.
7. Plugin guests cannot reach ambient filesystem, network, environment, or
   process capabilities, and capability grants are checked on every call.
   Security extensions can receive bounded scan-listed source text only in
   scan mode when their manifest declares a security rule contribution and all
   four high-risk security capabilities are granted; normal `run` exposes only
   an inactive scan context, and scan workers have their own fuel/timeout/call/
   finding limits and validation.
8. Application logs, audit logs, and exports do not contain source contents,
   scan findings or evidence, HTTP bodies,
   database rows, service output, or unredacted credentials; opt-in persisted
   service logs stay off by default, redact credentials before writing, remain
   bounded, and cannot escape their directory or survive project removal. API
   secret values and database passwords stay in the OS credential store and are
   excluded from exports and history/error redaction; database result exports
   exclude connection and query metadata. Security scan reports stay
   session-only (or CLI output); built-in findings omit matched values and
   extension findings contain only bounded validated message/evidence text.
9. Release artifacts are attributable to a workflow and commit, checksums match
   the published assets, and the signed workflow fails closed.
10. Dependency advisories are visible and exceptions are narrow and justified.
11. Container listing runs only fixed `docker ps` arguments without a shell,
    bounds time and output, never modifies containers, persists nothing, and
    contacts only the Docker daemon/context configured by the developer.
    Container lifecycle actions accept only `start`/`stop`/`restart` and a
    12–64-character ASCII hexadecimal ID, use fixed Docker CLI arguments without
    a shell, require UI confirmation (not enforced in Rust), bound time and
    output, never read logs or run `exec`/`rm`/Compose, and persist nothing.
12. Explicit HTTP health probes send one GET to a validated `http`/`https` URL
    without embedded credentials, do not follow redirects, bound total and
    connect time and discarded body bytes, return only status/timing metadata,
    omit URLs from errors, persist nothing, and never alter managed-service
    health labels.
13. Metadata search indexes only local metadata, diagnostics, supported
    dependency files, and local TCP listeners, stays bounded, reports partial
    results and failures, never indexes source contents, labels the scope in the
    UI as not full-text source search, never persists its index, and contacts no
    network service.
14. Registry latest-release checks use fixed npm/crates.io/PyPI/Packagist
    endpoints, validate package names, send only direct registry-identified
    package names, disable redirects, stay bounded, report attempted, skipped,
    truncated, and per-package failure state honestly, keep results session-only,
    and never claim to verify installed state or declared-range compatibility.
15. Local npm installed-state checks read only bounded `node_modules` metadata
    under the canonical registered root, reject symlinks and platform reparse
    points, report match, mismatch, missing, or unverified plus skipped and
    truncation honestly, make no network request or write, keep results
    session-only, and never claim Cargo, Python, Composer, transitive, or
    declared-range verification.
16. The task-oriented CLI connects only to the authenticated local IPC endpoint,
    calls only documented read-only methods, bounds handshake and request waits,
    never prints the runtime token, makes no network request, and does not write
    engine data; `api`/`database` clear API secret values and re-redact history
    errors/URLs, `services` exposes only the desktop's recorded process metadata,
    and `open` only launches the platform file manager for an existing directory
    after IPC resolution without a shell. Plugin subcommands keep their local
    lifecycle behavior and reject `--json`. Local `security scan` resolves a
    workspace over IPC when reachable or via local Core fallback when no engine
    is running, then performs the shared bounded scan locally with local plugin
    and trust stores; it does not expose source contents over IPC or write engine
    data.
17. Connector clients negotiate protocol versions and capabilities, check the
    engine's advertised methods before sending, preserve structured error data,
    retry only structured `rate_limited` errors within a bounded budget, enforce
    the 8 MiB frame/outbound-buffer limit, and reconnect with bounded backoff
    after handshake, heartbeat, or socket failures. The conformance kit is a
    local test harness, not evidence of independent review or security
    certification.

## Severity guidance

Use this guidance to keep reports consistent. A finding's severity should reflect
the boundary crossed, not only the code pattern.

- **Critical** — remote code execution with no user action; source or credential
  exfiltration to a remote party; authentication bypass across OS users; a
  plugin guest escaping to arbitrary host filesystem, network, or process
  access; release artifact substitution without detection.
- **High** — arbitrary file read or write as the user from a malicious project or
  plugin; command injection through project metadata; IPC token disclosure to a
  webview or plugin; a documented boundary bypass that exposes source contents
  or credentials; signed-release verification bypass.
- **Medium** — local denial of service that requires a user action; bypass of a
  defense-in-depth limit with no additional boundary crossing; sensitive
  information in logs that requires the same-user boundary; a plugin capability
  check that can be bypassed without host escape.
- **Low** — hardening gaps, missing validation with no demonstrated impact,
  sanitizer or redaction gaps that do not expose a secret, documentation that
  overstates a control.
- **Informational** — observations, defense-in-depth suggestions, and questions.

If a finding requires the attacker to already control the user's OS account, say
so explicitly. It may still be a valid hardening issue, but it is inside the
documented trust boundary and should be rated accordingly.

## Accepted risks

These are documented in the review record and should not be reported as new
unless the reviewer can show a higher-impact consequence:

- same-user processes can read the runtime token and Sled data;
- Sled data is not encrypted at rest; stored API metadata, non-secret
  variables, database profile metadata (URLs without passwords and SQLite local
  file paths), and local query history (including typed SQL text) are readable
  there, while API secret values and PostgreSQL/MySQL passwords are kept in the
  OS credential store;
- API secret and PostgreSQL/MySQL password protection depends on the operating
  system credential store, and a compromised webview can invoke the secret
  commands for declared API variables or saved password-bearing database
  profiles;
- the HTTP inspector and explicit HTTP health probes can reach localhost,
  private networks, and remote hosts; a health probe is a single GET that may
  have side effects on a non-idempotent endpoint, and a compromised webview can
  invoke it without UI confirmation;
- project tasks run with the developer's privileges and are not sandboxed;
- container inspection and confirmed lifecycle controls contact the Docker
  daemon/context configured in the developer's Docker CLI, which may be remote;
  container names, images, state, status, ports, and Compose labels are
  displayed as untrusted daemon text, and container labels can influence
  attribution only through exact Compose working-directory matching; a
  compromised webview can invoke `control_container` directly without UI
  confirmation, but only for a validated hex ID and fixed start/stop/restart
  arguments, and Docker's own authorization is the real boundary;
- a compromised webview can invoke the fixed npm/crates.io/PyPI/Packagist
  latest-release check or OSV.dev advisory lookup without UI confirmation; the
  latest-release check sends only direct registry-identified package names
  within documented bounds, results reflect third-party registry state, and
  neither check establishes installed state, reachability, fixes, or
  declared-range compatibility;
- the local npm installed-state check covers only direct registry-identified
  npm entries resolved in `package-lock.json`, `pnpm-lock.yaml`, or `yarn.lock`
  under the registered root; Cargo, Python, Composer, and transitive packages, hoisted workspace or
  pnpm symlink layouts, Yarn Plug'n'Play, stale or hand-edited metadata,
  declared-range compatibility, advisories, and fixes are not covered, and
  results may be missing or unverified;
- `style-src 'unsafe-inline'` remains in the CSP;
- plugin invocations run in a re-executed same-user worker process, not an OS
  sandbox; the per-call host-handler deadline bounds guest waiting, the host
  caps capability calls at 64 per normal invocation by default (scan mode uses
  `min(files * 2 + 256, 20000)` calls, 100 million fuel, a 30-second guest
  timeout, and at most 1,000 finding events), and the parent kills
  and waits for the worker at a 30-second default hard deadline (60 seconds for
  scan mode), but a
  timed-out handler may continue detached on its worker thread until the worker
  exits or is killed, and the worker has the same filesystem and network
  reachability as the host;
- an active installed security extension with all four security capabilities
  granted can read bounded text from files in the host-collected scan list
  during an explicit scan, and its reported message/evidence text (bounded to
  500/240 UTF-8 bytes) is shown in the session report; this is the documented
  high-risk capability contract, while normal plugin runs and the desktop source
  viewer are not exposed to plugins, disabled/not-granted sources are opt-outs,
  failed/skipped/truncated sources are partial coverage, and a compromised
  webview can trigger a scan for any registered workspace without an extra UI
  confirmation;
- no signed Windows or macOS release exists yet.

## Questions for the reviewer

1. Can a compromised webview turn any command into arbitrary file read, write,
   or execution beyond the documented UI action?
2. Can a malicious project make the source viewer, diff collection, security
   scan, dependency inventory, or open-location action read outside the
   registered root or follow a symlink/reparse point?
3. Can a malicious manifest (`package.json`, `Cargo.toml`, `go.mod`, `Makefile`,
   `composer.json`) influence the task id, program, arguments, working
   directory, shell, or process tree in a way the command does not intend?
4. Can the HTTP inspector or API secret handling be made to leak data, bypass
   its limits, resolve unexpected variables, or follow a redirect into an
   unintended scheme or credential scope?
5. Can the PostgreSQL, MySQL, or SQLite inspector escape read-only enforcement,
   execute multiple statements or MySQL file-output clauses, bypass profile URL
   validation, leak connection credentials or stored passwords in
   errors/history/exports, read or write an unintended SQLite path, cancel
   another workspace/profile's query or an arbitrary backend, or exceed schema,
   result, history, or export bounds?
6. Can an IPC peer bypass the handshake, replay a token, exceed framing,
   connection, rate-limit, or write-queue limits, or reach an unintended
   method? Can a connector misread negotiated versions or capabilities, retry
   beyond the bounded budget, or leak the runtime token through logs or errors?
7. Can a malicious plugin package pass validation with a manifest/hash mismatch,
   reach a capability it was not granted, or block the host indefinitely? Can a
   security extension read outside the scan file list or canonical root, receive
   source text in normal `run`, bypass rule/file/finding validation or the 500
   finding cap, bypass scan-mode fuel/timeout/call/finding limits, inject
   findings or audit/log content, or make a failed/skipped/truncated source
   appear clean?
8. Logs, history, or exports contain source contents, credentials, database rows,
   HTTP headers or bodies, or unredacted service output despite the redaction
   rules? Can opt-in persisted service logs write anything while disabled, escape
   the `service-logs/` directory, bypass retention or redaction, survive project
   removal, or mix into application log export?
9. Can the release workflow publish an artifact from an unintended ref, omit an
   artifact from the checksum, or produce a checksum/provenance mismatch?
10. Can a compromised dependency or action reach a trust boundary that the
    project claims is isolated?
11. Can malicious container names, images, status, ports, or Compose labels
    inject content, misattribute a container to a registered project beyond the
    exact working-directory match, or bypass the timeout and output limits in
    container listing? Can `control_container` be made to run arbitrary Docker
    commands, address an invalid identifier, use a shell, bypass validation or
    timeout bounds, or affect anything beyond the confirmed start/stop/restart
    action? Do listing and lifecycle actions contact only the configured Docker
    daemon/context?
12. Can metadata search read source contents or arbitrary files, exceed its
    item or field bounds, persist its index, contact the network, present
    metadata-only results as full-text source search, or run an
    action without the same boundary as the existing desktop commands? Are
    truncation, unavailable projects, and inspection failures reported
    honestly?
13. Can registry latest-release checks be pointed at arbitrary hosts, send
    versions or project metadata, exceed direct-only/query/time/response bounds,
    follow redirects, or present third-party registry answers as installed-state,
    declared-range, advisory, or fix verification?
14. Can the local npm installed-state check escape the registered root through
    symlinks, platform reparse points, or path handling, exceed its package,
    file, or byte limits, return unvalidated metadata, perform writes or network
    access, or present its results as Cargo, Python, Composer, transitive, or
    declared-range verification?
15. Can an explicit HTTP health probe be made to use a non-HTTP scheme, follow a
    redirect, send embedded credentials, exceed its URL, time, or body-read
    bounds, return or persist response headers or bodies, echo the URL in
    errors, or present a single status snapshot as continuous monitoring or
    managed-service health?
16. Can the security scan (desktop `scan_project_security`, project Security
    tab, or local CLI `security scan`) be made to read outside the registered
    root, follow symlinks, exceed the 5,000-file/1 MiB/depth-12/500-finding
    bounds, persist findings or source evidence in Sled/logs/audit export, let a
    non-security plugin run in scan mode, expose source files or findings to
    connectors or IPC peers, or report a clean/complete result when a built-in or
    extension source failed, was skipped, or was truncated?

## Out of scope

- attacks that require control of the user's OS account, unless the finding
  crosses an additional boundary;
- the intentional local-network reachability of the HTTP inspector;
- arbitrary code execution through a project task the developer explicitly
  launched;
- the unimplemented auto-updater and marketplace;
- macOS signing and notarization, which require a paid Apple Developer Program
  membership and are deferred.
