# Security review record

| Field | Value |
| --- | --- |
| Scope | Developaa `0.1.0` desktop, embedded engine, local IPC, read-only task-oriented CLI, VS Code, JetBrains, and Neovim connectors, local plugin preview (including security extension scan capabilities), unified local security scan, explicit HTTP health probes, manual preview update check/download, confirmed container lifecycle controls, and release baseline |
| Review date | 2026-12-13 |
| Readiness update | 2026-12-31 |
| Review type | Maintainer self-review of code, tests, and configuration |
| Independent review | Not performed; reviewer packet prepared, OSS Scanner enrollment and Striga audit request submitted, no reviewer engaged |
| Automated scanning | CodeQL for Actions, JavaScript/TypeScript, and Rust; Dependabot security updates; secret scanning with push protection |
| Clean-install validation | Passed on Windows, macOS, and Linux in hosted [run 49257883415](https://github.com/ACT91/Developaa/actions/runs/49257883415) |
| Status | Baseline recorded; release signing and independent external review remain outstanding |

This record is the M2 security baseline. It is not a claim that the product has
passed an independent penetration test or a third-party audit. Findings are
kept in the repository so later work can verify or close them rather than
rediscover them.

## External review readiness

Prepared on 2026-12-14 and updated on 2026-12-15, without changing the
conclusion that no independent review has been completed:

- A public [security policy](../../SECURITY.md) defines supported versions,
  private reporting, scope, response expectations, and good-faith research.
- An [external review packet](external-review/README.md) defines the engagement
  scope, build and test commands, reporting process, logistics, and completion
  criteria.
- A [threat model](external-review/threat-model.md) and
  [attack-surface inventory](external-review/attack-surface.md) give a reviewer
  the trust boundaries, attacker models, entry points, and severity guidance.
- The [Anthropic OSS Scanner enrollment](external-review/oss-scanner-enrollment.md)
  was submitted on 2026-12-15 as
  [anthropics/oss-scanner#1757](https://github.com/anthropics/oss-scanner/pull/1757).
  The CLA was signed on 2026-12-15; acceptance is discretionary and no decision
  has been made. It is automated external
  scanning, not an independent human review.
- A [Striga open-source audit request](external-review/striga-request.md) was
  submitted on 2026-12-15 by email from the published contact address. No
  response yet; acceptance is discretionary.
- GitHub private vulnerability reporting, CodeQL, Dependabot security updates,
  and secret scanning with push protection are enabled on the public repository.
  The additional secret-scanning modes that require a paid plan are not
  enabled.

These are readiness measures. They do not close SEC-12.

## Method

The review covered the implementation, the automated tests that exercise it,
the dependency audit configuration, the Tauri bundle configuration, and the
release workflow. It focused on the boundaries named in the M2 plan:

- IPC authentication and transport, including protocol version negotiation,
  capability discovery, structured errors, per-connection rate limits, bounded
  backpressure, and VS Code, JetBrains, and Neovim connector
  retry/backoff/reconnect behavior;
- connector process boundary: metadata-only collection and at most one fixed,
  read-only `git status` command without a shell;
- read-only task-oriented CLI IPC client, workspace resolution, JSON output,
  exit codes, saved API/database read views, managed-service snapshot view, and
  local file-manager `open` action;
- shared read-only environment and port provider (`developaa-environment`);
- Tauri command validation and webview capabilities;
- content security policy and remote-content exposure;
- path containment for source preview and project registration;
- unified security scan containment, extension scan-mode source access, finding
  validation/attribution, coverage truthfulness, and CLI local fallback;
- local npm installed-state metadata path containment and size limits;
- SQL read-only enforcement;
- HTTP request target expectations and response limits;
- process launch and managed-service lifecycle;
- explicit HTTP health probes;
- container inspection and confirmed lifecycle controls;
- local logs, diagnostic export, and redaction;
- plugin host permissions and resource limits;
- dependency audit configuration and advisory exceptions;
- release signing and package integrity.

## Control summary

| Area | Implemented control | Residual risk |
| --- | --- | --- |
| IPC authentication | A 256-bit random token is written to the runtime handshake file. `initialize` must be the first request, the token is compared in constant time, and incompatible protocol versions are rejected with `-32002` carrying the engine's `supportedVersions` and the client's `requestedVersion`; mutually supported fallback versions are negotiated from `supportedProtocolVersions`. Handshake results advertise capabilities (`supportedMethods`, `rateLimit`). | A process running as the same OS user can read the runtime file and use the token. The OS user account is the trust boundary. |
| IPC transport | Named pipe on Windows, Unix socket on Unix-like systems. Unix socket mode is `0600`; runtime file mode is `0600`; Windows runtime-file ACLs are tested for broad write access. Handshake timeout, 8 MiB frame limit, connection cap, and structured error data (`kind`, `retryable`) apply on every path. After initialization a per-connection token bucket (default burst 80, 40 requests/s) returns `-32006` with `retryAfterMs` and closes the connection after 20 consecutive rate-limited frames. The outbound queue is bounded to 256 frames with a 5 s enqueue timeout and 10 s per-frame write timeout; overflow or writer failure closes the connection. | The local endpoint is not an authorization boundary by itself. All requests still require the runtime token. Rate limits and backpressure bound resource use per connection; they are not a sandbox against the same OS user. |
| Read-only CLI state views and `open` | `api/get` returns saved API collections, environment metadata, and redacted history for one registered workspace; secret variables are serialized with no value and credential-store entries are never read. `database/get` returns saved profile metadata (no passwords), password-free URLs, and bounded query history with redacted errors and stored SQL text; it never returns passwords, resolved connection URLs, or rows. The CLI defensively clears API secret values and re-redacts API history URLs/errors and database history errors before output. `services/list` returns only the hosting desktop's recorded in-memory managed-service metadata (PID, workspace, script, start time, state), sorted by PID, with no output/exit history and an empty list from the headless daemon; it does not reap processes, refresh state, or emit events. `open` resolves a workspace over read-only IPC, requires the registered root to be an existing directory, and launches the platform file manager (`explorer.exe`, `open`, or `xdg-open`) with one fixed path argument, no shell, and null stdio. | Same-user processes already share the runtime token and Sled access, so the CLI exposes no broader trust boundary. API metadata, non-secret environment variables, request history, database profile metadata, and SQL history become visible to any authenticated local IPC client; query history can contain literal values the developer typed until cleared. `open` trusts the OS file-manager handler for the validated directory and has no automated GUI-launch success test; a missing workspace exits 3 and an unavailable folder exits 1. |
| Connector conformance | The VS Code, Neovim, and JetBrains connectors validate the negotiated protocol and required capabilities, check `supportedMethods`, preserve structured errors, retry `rate_limited` requests at most twice with a clamped `retryAfterMs`, bound outgoing buffering at 8 MiB, ping on an interval, and reconnect with 2–10 s backoff (including after handshake rejection/timeout, heartbeat failure, oversized frames, and socket close) before re-registering and republishing. The local kit and suite (`tests/connector-conformance.mjs`) verify negotiation/fallback, capability discovery, structured errors, rate-limit recovery, and the engine's oversized-frame close, plus the compiled VS Code client, headless Neovim connector, and Java JetBrains core via its conformance probe (collectors, service publication, faults, and deactivation) against the headless engine and local fault-injection servers. | The suite exercises the shared Java core through a probe and the editor headless/service paths; IntelliJ Platform UI glue (settings, actions, listeners, highlight collection) is compiled locally against the IDE SDK (the hosted matrix builds the core/probe only) and is not driven by an IDE UI test, and Neovim/JetBrains checks are configured in the hosted CI connector matrix. Passing local checks is not a security certification or independent review. |
| Tauri command surface | Commands are registered explicitly in `invoke_handler`; the webview loads local bundled assets only; dialog capability is limited to open/save; no shell, HTTP, or filesystem plugin is exposed to the webview. | Any script running in the webview can invoke registered commands. CSP, local-only content, and dependency review are the protections against that. |
| CSP | Production CSP allows `self`, Tauri IPC, data images, and inline styles only. The development-server WebSocket is confined to `devCsp`. | `style-src 'unsafe-inline'` remains because the UI uses inline style attributes. There is no nonce-based style policy. |
| Path containment and local handoff | Source preview and per-file diff collection canonicalize the project root and candidate, reject absolute paths, traversal, symlink/reparse escapes, sensitive names and suffixes, non-regular files, oversized files, binary data, and dependency/build directories; deleted diff paths are allowed only via a nearest existing ancestor inside the root, and diff commands use fixed git arguments without a shell with 256 KiB per section and 15-second bounds. `open_project_location` validates the relative path inside the root (allowing deleted files via an existing ancestor; rejecting absolute/traversal/NUL/symlink-escaping/sensitive paths) and launches a detected VS Code-family CLI with fixed arguments (`--reuse-window --goto <abs>:line:column` with a line, `--reuse-window <abs>` otherwise), falling back to the OS file manager; on both-launch failure the frontend copies the absolute location to the clipboard. Registration canonicalizes the selected directory and requires a directory. | A project can still contain secrets under ordinary source names or inside an allowed file. The deny list is heuristic. Editor/file-manager launch runs a locally installed program with fixed arguments for a validated path; a compromised webview can invoke it directly, and the path is still inside a registered root. Diff content is returned only for display and never persisted. |
| Database inspection | Saved PostgreSQL/MySQL profiles reject embedded passwords, fragments, and unsafe query parameters; SQLite profiles require an absolute `sqlite://` file path and reject credentials, fragments, and unsafe options. PostgreSQL and MySQL passwords are stored only in the operating system credential store under the `developaa.database` service with workspace/profile accounts; SQLite profiles have no password, and stale credential-store entries are removed with stale profiles or workspaces or when a profile changes to SQLite. Schema inspection caps tables/columns at 300/2,000 with truncation marked and reads `information_schema` (PostgreSQL/MySQL) or `sqlite_schema`/`pragma_table_info` (SQLite); PostgreSQL uses `BEGIN READ ONLY`, MySQL `START TRANSACTION READ ONLY`, and SQLite a bundled read-only connection. Queries pass a read-only keyword gate after leading SQL comments (`SELECT`, `WITH`, `EXPLAIN`) and a dialect-aware single-statement check that rejects multiple statements, unterminated literals or comments, MySQL executable comments, and MySQL `SELECT ... INTO OUTFILE`/`DUMPFILE`; they run with 16,384-character, 10-second connect, and 15-second query limits, fetch 501/display 500 rows, reject more than 256 columns, and bound cells to 32K characters plus a truncation marker. PostgreSQL/MySQL queries run in a read-only transaction; SQLite opens the validated absolute file read-only with no URL-parsing fallback. Explicit `cancel_database_query` is scoped to the one active workspace/profile query, bypasses the database mutation mutex, records cancellation intent, aborts before submission when no target is known, and for PostgreSQL/MySQL opens a separate short-lived same-profile connection (10-second connect, 5-second cancel timeout), re-checks the active query, and calls bound `pg_cancel_backend($1)` or `KILL QUERY {connection_id}`; SQLite uses a local progress handler reading atomic cancel/timeout flags. Cancelled attempts are recorded as `cancelled` history entries without a row count or error. History is local, bounded to 50 entries, redacts stored passwords and embedded URLs in errors, and can be cleared. Result export is CSV or versioned JSON written only to a new file outside application data without connection or query metadata. | The database user's own grants are the real write boundary for PostgreSQL/MySQL, and SQLite file permissions are the local boundary. Read-only transactions, keyword/statement gates, and read-only opening are defense in depth, not a sandbox for database functions with side effects. PostgreSQL cancellation requires the same role to cancel its backend; MySQL `KILL QUERY` requires privileges over the connection and SQLx runs without the optional RSA feature, so `caching_sha2_password` accounts rely on TLS (the default preferred mode requires server TLS support). If cancellation is rejected, the error is shown and the query remains bounded by the 15-second timeout. Query history stores SQL text in unencrypted Sled and may contain literal values typed by the developer until cleared. A compromised webview can invoke the database secret commands for saved profiles and request cancellation of the active query. |
| HTTP inspector | Only `http` and `https` are accepted; methods are limited to GET, POST, PUT, PATCH, DELETE, and HEAD; headers are validated; request bodies are capped at 1 MB; responses at 5 MB; timeout is 60 seconds. Saved and resolved URLs reject embedded credentials, and sensitive raw headers require placeholders or authentication helpers. | Requests to localhost, private networks, and arbitrary hosts are intentional for a developer tool. There is no SSRF allowlist, and redirects follow reqwest defaults. A compromised renderer could reach reachable services as the user. |
| API persistence and secrets | Collections, environment metadata, and redacted history are validated and stored per workspace in Sled with size, count, and ID bounds. Secret variable values are stored only in the operating system credential store under workspace-scoped accounts; they are resolved only on explicit send, never returned to the webview, and removed when variables or workspaces disappear. History records redacted URLs and errors only, never headers, bodies, or secrets. Imports are bounded to 32 MB, versioned, atomic, and reject duplicate IDs; exports exclude secrets and history and write only new files outside application data. | Metadata, non-secret variables, redacted URLs, request names, and environment names are stored unencrypted in Sled. Secret protection depends on the operating system credential store; a same-user process may be able to access it. Redaction is pattern-based defense in depth. A compromised webview can invoke the API commands directly, including overwriting or deleting credential-store entries for declared variables; request targets remain arbitrary by design. |
| Process launch | Only tasks from a freshly discovered catalog for the selected registered project can be started or restarted: `package.json` scripts through the package manager detected from `packageManager`/lockfiles (npm, pnpm, Yarn, Bun), `Cargo.toml` build/check/test/run tasks, `go.mod` build/test/run tasks, validated `Makefile` targets, and validated `composer.json` scripts. The requested task id is revalidated server-side and commands are rebuilt from a fixed allow-list of programs and argument lists with no shell; only one managed process per project task is allowed at a time, the process runs in the project root, and Unix processes use a process group. Captured output lines are bounded to 8 KiB with a truncation marker; process metadata, session output, and exit status stay in memory by default; stop, project removal, and app exit terminate managed process trees. Opt-in persisted service logs are off by default (corrupt settings fail closed to off), redact credential-like values before writing to per-workspace hex-named JSONL files under `service-logs/`, retain at most 500 lines / 256 KiB per workspace with compaction at twice the limit, and expose clear controls. Persisted files are removed with their project and remain excluded from application log export. Restart revalidates the task, stops the tracked process tree, and launches the same task again. Listener health reflects tracked liveness plus local TCP correlation to the managed PID or its descendants (falling back to exact-PID when parent data is unavailable); application-level HTTP health checks are a separate explicit probe that does not alter these labels; `open_service_url` opens only validated loopback/unspecified/localhost listener URLs through the default browser. | Project tasks execute arbitrary project-defined code with the developer's OS privileges, exactly like a terminal. It is explicitly not sandboxed. Listener attribution covers only managed process trees and falls back to exact-PID matching; it is not a general ownership oracle. Persisted service logs are stored unencrypted in local app data and can contain project paths or non-credential output; redaction is pattern-based defense in depth. |
| HTTP health probe | `probe_service_http` accepts one URL, trims it, rejects empty or over-2,048-character input, requires an absolute `http` or `https` URL with a host, and rejects embedded username/password credentials. It creates a reqwest client with a 5-second total timeout, 3-second connect timeout, disabled redirects, and a fixed Developaa user agent, sends one GET, drains and discards at most 64 KiB of body, and returns only status code, reason phrase, `healthy` (2xx), duration, and timestamp. Errors use generic categories and never echo the URL or query string; results are session-only and not logged or persisted. | The probe sends one GET with the entered URL and query string directly to any reachable HTTP/HTTPS target, including localhost and private networks; GET can cause side effects on a non-idempotent endpoint. A compromised webview can invoke the Rust command directly without UI confirmation. TLS verification uses reqwest defaults; redirects are not followed and response headers or bodies are never returned or stored. `healthy` is a point-in-time 2xx status, not proof of service health or association with a managed process. |
| Container inspection and controls | `list_containers` takes no input and runs only fixed `docker ps --last 100 --format <fixed template>` arguments through the Docker CLI on PATH, without a shell. Output is bounded to 1 MiB stdout, 16 KiB stderr, and 10 seconds, with 512-character field clipping; malformed lines and empty or non-hex IDs are skipped. `control_container` accepts only `start`, `stop`, or `restart` and a trimmed 12–64-character ASCII hexadecimal container ID, then runs fixed `docker start <id>`, `docker stop --time 10 <id>`, or `docker restart --time 10 <id>` arguments without a shell, with a 20-second timeout, 16 KiB stdout cap, 8 KiB stderr cap, and 512-character clipped error detail. The UI asks for confirmation naming the container and noting that the configured daemon/context may be remote, then refreshes the snapshot. Neither command reads container logs, runs `exec`/`rm`, or runs Compose. Containers are attributed to registered projects only by canonicalized exact Compose working-directory match (case-insensitive on Windows); results are session-only and not persisted. | The Docker CLI is a locally installed executable on PATH, and both listing and lifecycle actions contact the daemon/context configured in the developer's Docker CLI, which may be remote. Container names, images, state, status, ports, and Compose labels are untrusted display text from the daemon; they are clipped and rendered as text, and a container that can set Compose labels can choose the working-directory label used for project attribution. A compromised webview can call `control_container` directly without UI confirmation, but Rust still restricts it to validated hex IDs and fixed start/stop/restart actions; Docker's own authorization is the real boundary. A timed-out action reports that the daemon may have accepted it before the CLI was stopped. |
| Logs and export | Local rotating logs contain lifecycle and error events, not source contents, HTTP bodies, database rows, or managed-service output. Export previews a bounded tail, redacts credential-like values, requires the preview snapshot ID, refuses to overwrite, rejects destinations inside the log directory, and saves exactly the reviewed bytes. | Redaction is pattern-based defense in depth. Logs can contain project paths, project names, error strings, and endpoint information. A developer must still review the preview. |
| Dependency installed-state check | An explicit local command re-reads the dependency inventory, selects only direct registry-identified npm entries resolved in `package-lock.json`, `pnpm-lock.yaml`, or `yarn.lock` (at most 200 distinct package versions), and skips and counts direct Cargo, Python, Composer, local, git, unconfirmed, and rejected-name entries; transitive entries are not checked. It canonicalizes the project root, checks `node_modules`, each package/scope directory, and `package.json` with symlink metadata without following symlinks or platform reparse points, requires the canonical metadata path to remain under the root, validates npm package names, requires the manifest name to match, and accepts only short ASCII version tokens. Reads are capped at 256 KiB per metadata file and 4 MiB total; output reports match, mismatch, missing, or unverified per package plus checked and skipped counts and truncation. It uses no network, asks for no confirmation, writes nothing, and keeps results session-only. | Installed metadata can be stale, hand-edited, or reflect a different package-manager layout: hoisted workspaces outside the project root, pnpm symlink layouts, and Cargo, Python, Composer, or transitive packages are not verified and appear missing or unverified where applicable. The check does not verify declared-range compatibility, advisories, or fixes. A compromised webview can invoke it, but it is local, read-only, bounded, and returns only validated package names and versions. |
| Dependency SBOM export | An explicit action rebuilds the resolved dependency inventory and writes CycloneDX 1.5 JSON only to a new file outside application data. The writer creates exclusively, syncs before success, and removes partial output on failure. Package URLs are emitted only for conservative registry matches, unparsed or truncated lockfiles are marked, and no network or advisory lookup occurs. | The BOM contains project and package names and versions plus derived package URLs. It is not a vulnerability assessment and does not prove installed state. The developer chooses whether to share the saved file. |
| Dependency latest-release check | The UI asks for confirmation, then an explicit command re-reads resolved entries, selects only direct entries with a confirmed npm, crates.io, PyPI, or Packagist registry identity, skips entries whose package names fail validation, and requests at most 100 distinct direct package versions. Package names are validated, scoped npm names encode the slash, and requests use only fixed `registry.npmjs.org`, `crates.io`, `pypi.org`, and `repo.packagist.org` URLs; versions, paths, lockfile contents, and SBOM are not sent. Redirects are disabled; per-request timeout is 10 s, total budget 30 s, concurrency is 4, and each response is capped at 4 MB. Parsed latest versions must be strict semantic versions for npm and crates.io, and conservative numeric release versions for PyPI and Packagist; conservative comparisons mark incomparable versions as cannot compare, and results are sorted with updates first. Output reports attempted and skipped counts, truncation, and per-package failure identities (lookup failed or not attempted within the time budget) and stays session-only. | npm's `latest` tag, crates.io's reported stable/newest version, PyPI's reported `info.version`, and Packagist's highest stable or pre-release version are third-party registry state at lookup time and may be incomplete or change. The check does not prove installed state, declared-range compatibility, advisories, or fixes. The Rust command does not enforce UI confirmation, so a compromised webview can invoke it and send direct package names only. |
| Dependency advisory check | The UI asks for confirmation, then an explicit command re-reads resolved entries, skips local, git, and unconfirmed identities, and sends only package name, version, and ecosystem for at most 500 distinct versions with a confirmed npm, crates.io, PyPI, or Packagist identity to fixed OSV.dev endpoints. Batch timeout is 20 s, detail timeout 8 s, detail budget 30 s, at most 6 concurrent detail requests and 40 detail IDs, with 4 MB batch and 512 KB detail response caps. Detail URLs accept only OSV-shaped IDs, and responses are mapped in request order. | OSV.dev is a third-party service; results reflect its records at lookup time and may be incomplete. The check does not prove installed state, reachability, or fixes. The Rust command does not enforce UI confirmation, so a compromised webview can invoke it and send package identities only. |
| Metadata search | `build_workspace_index` takes no input and assembles a bounded in-memory index from existing project summaries and diagnostics, the existing dependency inventory (supported root manifests and lockfiles) for at most 50 available projects, and the local TCP listener snapshot. Caps are 200 projects, 2,000 diagnostics, 1,500 declared and 2,500 resolved dependency entries, and 500 ports; fields are clipped to 512 characters and dependency scans run at concurrency 4. Truncation, unavailable projects, snapshot failures, dependency failures, skipped projects, and port errors are reported. No source files are read, nothing is persisted, and no network is contacted. | The results repeat local metadata already available through dedicated commands; diagnostics and dependency/port strings are untrusted display text and are rendered as text. The index is a transient convenience snapshot with partial results marked when caps or failures occur. The UI is labeled "Metadata Search" / "Workspace metadata search" and states that source files are not indexed and this is not full-text source search (D6; formerly called Cross-Project Search). |
| Security scan and extension boundary | `scan_project_security` and local CLI `security scan` canonicalize the registered root and collect at most 5,000 files (1 MiB each, depth 12), skipping symlinks, NUL/binary reads for built-in scanning, and ignored dependency/build directories (`.git`, `.hg`, `.svn`, `node_modules`, `target`, `dist`, `build`, `vendor`, `.next`, `.cache`) and reporting truncation. Built-in rules cover private keys, likely credentials, cloud markers, and disabled TLS verification without returning matched values. A security extension declares a bounded `security.rules` catalog (1–64 rules) and all four high-risk `security.*` capabilities; security-prefixed requests without a contribution are rejected. Each installed active security source is evaluated independently: valid package, enabled state, saved-grant consistency, all four grants, and accepted publisher trust, else it is reported disabled/not-granted/failed/skipped. Eligible sources run in an isolated scan-mode worker with 100M fuel, 30s guest wall-clock, 60s worker deadline, `min(files*2+256, 20000)` calls, <=1,000 finding events, and only the four security handlers (normal `run` keeps 10M fuel/5s/30s/64 calls and exposes only `{active:false}` for scan context, with no scan-file handlers). `security.file.read` accepts only a listed file and rejects symlinks, non-regular files, escapes/path mismatches, >1 MiB files, NUL/binary, invalid UTF-8, and responses >1 MiB; `security.findings.report` accepts <=500 findings per call for declared rule IDs and listed files, validates line/column/message/evidence/file bounds, caps findings in worker and parent, attributes to declared rule metadata/source, deduplicates by fingerprint, and caps the report at 500 with truncation. Results are session-only (or CLI stdout); scan audit entries record only `scan`/outcome/bounded failure detail and never payloads, file lists, source text, or findings. Disabled/not-granted sources are opt-outs; failed/skipped/truncated sources mark partial coverage so the UI never reports clean. | A granted security extension can read bounded text from files in the host-collected scan list during an explicit scan, and its version/rule metadata is shown with findings; findings may contain bounded message/evidence text supplied by the extension and are rendered as untrusted display text. Scan quality is pattern-based, bounded by the collection/finding caps, and not a full audit. A compromised webview can trigger a scan for a registered workspace without an additional confirmation step, and scan extension code shares the same-user worker containment boundary as other plugins (not an OS sandbox). |
| Plugin host | WASM only, manifest and package validation, local signer pinning with explicit replacement for signed installs/updates, separate explicit local publisher trust store (optional manifest `publisherId`, explicit local roots, offline dual-signed rotation and signed revocation records, fail-closed offline evaluation, rejected mismatched/revoked/untrusted packages), explicit capability grants, per-capability v1 request and response schema validation (empty object for reads, exact bounded `title`/`message` for notifications, security capability payload/response `$defs`, manifest-only `ui.*` contributions not host-callable, invalid handler responses fail and are audited, and `git.status.read` strips `changedFileDetails`/`recentCommits`), fuel, 32 MiB memory, 16 MiB package, output and payload limits, instance/table limits, a 64-call per-invocation host capability quota, a five-second guest wall-clock timeout, and a two-second per-call host-handler deadline. Handlers run on worker threads; invalid payload shapes, denials, failures, timeouts, and panics are audited locally; over-quota calls are rejected before handler dispatch and only the first excess call is audited; local publisher trust changes, imports, and trust failures are audited. CLI and desktop invocations re-execute the host executable in hidden worker mode, independently revalidate the installed package, signature, grants, enabled state, and (for scans) active-version/publisher-trust eligibility, exchange bounded JSON/NDJSON protocol events (8 MiB request, 7 MiB line, 8 MiB stdout, 64 notifications, 1 MiB result, 64 KiB error, 64 KiB retained stderr), forward notifications (CLI stderr or desktop `pluginNotification`; not in scan mode), and enforce a 30-second default parent hard deadline (60 seconds for scan mode) that kills and waits for the worker on timeout, malformed/oversized/extra output, callback failure, or abnormal exit; the parent waits for worker exit before appending the final `run` or `scan` audit outcome, and a normal worker exits after its final event, terminating detached handler threads. Scan mode grants/registers only the four security handlers under scan limits. | This is same-user process containment, not an OS sandbox: the worker shares the user's filesystem and network reachability, and the internal environment marker is a mode selector rather than a security boundary. The guest timeout does not interrupt a running host handler, and a timed-out handler cannot be cancelled inside a live worker and may continue detached on its thread until the worker exits or is killed. Wasmtime or host-handler vulnerabilities remain outside what these limits contain, and in-process `WasmPluginHost` API callers do not gain the worker boundary. The publisher trust store is local mutable state you configure explicitly, not public publisher identity verification, trusted registry key distribution, revocation propagation, independent review, or a marketplace boundary, and its records can be tampered with locally. The host is a local preview, not a marketplace boundary. |
| Dependency audit | RustSec runs in CI on the workspace and desktop lockfiles. `.cargo/audit.toml` has one temporary ignore for `RUSTSEC-2026-0724`: the desktop lockfile pins `zbus` 5.19.3, which includes the backported fix, while the advisory still lists only `>=6.9.0` as patched; remove it when [rustsec/advisory-db#3841](https://github.com/rustsec/advisory-db/pull/3841) updates the range. The desktop lockfile's `zbus` 5.19.3 and `zvariant` 5.15.3 include the fixes for `RUSTSEC-2026-0740`, `RUSTSEC-2026-0741`, and `RUSTSEC-2026-0752`. SQLx 0.9.1 in the desktop shell enables `runtime-tokio`, `tls-rustls-ring`, `postgres`, `mysql`, `sqlite-bundled`, and `json`, excluding the optional `mysql-rsa` feature so the desktop lockfile contains no `rsa` crate (`RUSTSEC-2023-0071`); bundled `libsqlite3-sys` is 0.40.0 within SQLx's `<0.41.0` constraint. Workspace and desktop `wasmtime`/`wasmtime-wasi` 51.0.2 include the fixes for `RUSTSEC-2026-0691`, `RUSTSEC-2026-0692`, and `RUSTSEC-2026-0693`. npm audit runs at moderate severity for the desktop and connector. | Audit results depend on advisory coverage and freshness. Any future advisory exception must be narrow, documented, and removed when the affected dependency is updated or eliminated. |
| Manual update check and preview download | `get_app_info` returns runtime version, channel, signing status, platform, and release URL with no network. `check_for_updates` is explicit/manual only (no startup, timer, or background check), sends no payload or identifier, uses a `Developaa/<version>` user agent, and fetches only the fixed GitHub release list (20 s timeout, 1 MiB cap) plus `SHA256SUMS` for a newer supported release (256 KiB cap). URLs are restricted to allowlisted HTTPS GitHub origins, redirects are limited to those origins, and installer selection is Windows x86_64 NSIS/MSI or Linux x86_64 DEB; macOS/other platforms are rejected. `download_update` streams only the selected allowlisted asset to a `.part` file under `<data dir>/updates/<tag>/` (900 s timeout, 512 MiB cap), enforces the declared size, verifies SHA-256 against `SHA256SUMS`, deletes mismatched or failed partial files, atomically renames only on success, and never executes or installs it. `reveal_downloaded_update` canonicalizes and confines the path to the updates root before launching the OS file manager; `open_release_link` accepts only `https://github.com/ACT91/Developaa/releases` paths without credentials or ports. A debug-only loopback override accepts only `http://127.0.0.1:<port>` and is compiled out of release builds. | The preview installers are unsigned and `SHA256SUMS` comes from the same GitHub release, so the digest detects corruption or mismatch but does not prove independent publisher authenticity; there is no signed manifest or pinned key. GitHub sees request IP/user-agent metadata. A compromised webview can invoke the update commands directly to trigger network access, write a bounded installer under app data, or open the file manager/default browser for validated paths/links. Downloaded installers remain unencrypted under app data until the user deletes or runs them. |
| Release integrity | Tag-driven builds are designed to produce Authenticode-signed Windows installers, Developer ID-signed and notarized macOS bundles, SHA-256 checksums, and GitHub build provenance. The workflow fails closed when required secrets are missing. | No signing secrets are configured and no signed release has been produced or verified end to end. |

## Findings

### Fixed in this review cycle

| ID | Finding | Resolution |
| --- | --- | --- |
| SEC-01 | The log export saved raw log content that could include credential-like values. | Export now builds a sanitized preview and saves only the exact reviewed snapshot. Redaction covers key/value credentials, quoted JSON fields, authorization headers, cookies, session identifiers, cloud key names, and credentials embedded in connection URLs. Tests cover each case. |
| SEC-02 | RustSec exceptions for optional SQLx drivers were stored in a nested directory that the CI action did not use, so the desktop audit failed. | Configuration moved to repository-root `.cargo/audit.toml`, which the action reads for both lockfiles. The ignore list has no SQLx entries; locking SQLx 0.9.1 without `mysql-rsa` and with `libsqlite3-sys` 0.40.0 removed the need for those exceptions. The only current ignore is the temporary `RUSTSEC-2026-0724` metadata-lag entry described in the dependency audit row. |
| SEC-03 | The production CSP allowed a development-server WebSocket connection. | The production CSP now allows only Tauri IPC and local assets. The development WebSocket is confined to `devCsp`. |
| SEC-04 | Linux and macOS installer smoke jobs had fragile artifact and executable discovery. | The jobs now fail when no package is found, resolve absolute paths, discover the macOS app bundle from the mounted DMG, answer its embedded license prompt, keep the macOS temporary path within the Unix socket limit, and verify the executable before launch. |
| SEC-05 | No automated proof that an upgraded database keeps project data. | Added `upgrading_from_v1_preserves_project_data`, which upgrades seeded project, diagnostic, Git, and activity records and verifies the pre-migration backup. |
| SEC-13 | No third-party license or notice inventory was bundled with installers. | `scripts/generate-third-party-notices.mjs` generates an inventory from both Cargo workspaces and both npm lockfiles. The notice file and MIT license are bundled as application resources. |
| SEC-14 | The plugin-audit export used `std::fs::write` with an arbitrary destination, so it could truncate or overwrite any file writable by the user. | The export now rejects destinations inside application data, refuses existing files, creates the target exclusively, syncs it, and removes partial output on failure. A regression test covers both refusals. |

### Accepted risks for `0.1.0`

| ID | Risk | Why accepted | Exit condition |
| --- | --- | --- | --- |
| SEC-06 | A same-user process can read the runtime token and call the local IPC surface. | The product is a local developer tool with no multi-user daemon. Authenticating against other OS users would require a different trust model and platform service. | Revisit before any shared-machine, remote, or server mode. |
| SEC-07 | Sled data is not encrypted at rest. | It is stored under the user's profile and contains project metadata, diagnostics, Git status, activity, API collections, non-secret environment variables, environment metadata, redacted request history, database profile metadata (URLs without passwords and SQLite local file paths), and local query history (SQL text, profile names, status, and redacted errors), not source contents, HTTP headers, request or response bodies, API secret values, database passwords, or database result rows. API secret values and PostgreSQL/MySQL passwords are stored only in the operating system credential store. | Revisit if Sled begins storing secrets, or if additional credential-backed features or drivers add sensitive metadata; keep query-history clearing available. |
| SEC-08 | The HTTP inspector can reach localhost, private networks, and arbitrary hosts. | Local API testing is a core workflow. The action is explicit; the inspector persists only workspace metadata and redacted history, not headers, bodies, or secret values. | Add an optional private-network warning or allowlist if remote content or untrusted plugins can drive requests. |
| SEC-09 | Project tasks run with the developer's privileges and are not sandboxed. | This matches the documented behavior of running the same project task in a terminal. Sandboxing arbitrary build tooling is out of scope. | Keep the explicit action and warning; never auto-run tasks on registration. |
| SEC-10 | `style-src 'unsafe-inline'` remains in the CSP. | The UI relies on inline style attributes; removing it requires a nonce/hash migration across the component library. | Replace inline styles or add a nonce-based policy. |
| SEC-11 | Timed-out host-handler workers may continue running detached. | The host is a local preview with no third-party marketplace. Guest execution has fuel, memory, output, and wall-clock limits. Every capability dispatch waits at most the configured handler deadline (two seconds by default), and each invocation is capped at 64 host capability calls by default (scan mode uses `min(files*2+256, 20000)` calls with 100M fuel, a 30-second guest timeout, and at most 1,000 finding events) so a guest cannot spawn unbounded handler workers or audit writes; timeouts, panics, and excess calls return an audited error without blocking the guest indefinitely, and built-in handlers perform bounded in-memory, event-emit, or CLI work. CLI and desktop invocations run in a re-executed same-user worker process with a 30-second default hard parent deadline (60 seconds for scan mode); the parent kills and waits for the worker on timeout, malformed/oversized/extra output, callback failure, or abnormal exit, and a normal worker exits after its final event, terminating detached handler threads. | A timed-out handler cannot be cancelled inside a live worker, and this is same-user process containment rather than an OS sandbox. Add OS-level sandboxing if isolation from the host user's filesystem and network reachability becomes a requirement. |
| SEC-20 | A granted security extension reads bounded project source text and its findings can include extension-supplied message/evidence text. | Security scanning is an explicit local action. Scan mode is restricted to valid active installed packages with a manifest `security.rules` contribution, all four high-risk `security.*` grants, consistent saved grants, and accepted publisher trust; the worker receives only the bounded scan file list and strict bounded reads of listed files inside the canonical root, with its own fuel/timeout/call/finding limits. Findings are validated in worker and parent, attributed to declared rule metadata, bounded to 500-byte messages and 240-byte optional evidence, deduplicated, capped at 500, rendered as text, and kept session-only/CLI stdout; scan audit entries omit payloads/file lists/source/findings. Normal `run` exposes only an inactive scan context. | Revisit if scans become automatic/background, extension source access expands beyond the bounded explicit scan, normal `run` exposes scan handlers, findings/evidence become persisted or sent over network/IPC, or dedicated OS-level sandboxing is required. |
| SEC-12 | No independent security review or penetration test has been performed. | This baseline is an internal review. The public policy, reviewer packet, threat model, attack-surface inventory, and automated scanning improve readiness, but no external reviewer has produced a report. | Engage an independent reviewer, record the report and dispositions, and retest fixes before the Developer Preview or marketplace. |
| SEC-15 | Container inspection and confirmed lifecycle controls contact the Docker daemon/context configured in the developer's Docker CLI, which may be remote. | Listing is explicit and read-only with fixed `docker ps` arguments and no shell. Start, stop, and restart require confirmation in the UI, accept only a hex container ID and one of three actions, use fixed Docker CLI arguments without a shell, bound time and output, and keep results session-only; Docker contexts are the developer's own local configuration. | Revisit if lifecycle actions become automatic, expand beyond start/stop/restart, accept arbitrary Docker arguments or identifiers, or if project registrations can drive daemon actions. |
| SEC-16 | Registry latest-release checks contact third-party npm, crates.io, PyPI, and Packagist services, and a compromised webview can invoke the command without UI confirmation. | The action is explicit, uses fixed endpoints and validated names, sends only direct registry-identified package names, disables redirects, bounds queries/time/concurrency/response size, and keeps results session-only. Registry answers may be incomplete or change, and the check does not establish installed state, declared-range compatibility, advisories, or fixes. | Revisit if the check sends versions or project metadata, accepts arbitrary endpoints, or is presented as installed-state or compatibility verification. |
| SEC-17 | Local npm installed-state results can be stale, incomplete, or unverified for a real project. | The check reads only direct registry-identified npm entries resolved in `package-lock.json`, `pnpm-lock.yaml`, or `yarn.lock` from `node_modules/<package>/package.json` under the canonical project root, rejects symlinks/reparse points, caps packages/files/bytes, uses no network or writes, and keeps results session-only. It does not cover Cargo, Python, or Composer, transitive packages, hoisted workspace or pnpm symlink layouts, Yarn Plug'n'Play, declared-range compatibility, advisories, or fixes; metadata can be stale or hand-edited. | Revisit if the check follows links, leaves the registered root, adds Cargo or automatic checks, or is presented as full environment or compatibility verification. |
| SEC-18 | Explicit HTTP health probes can contact localhost, private networks, and remote hosts, and a GET can cause side effects on a non-idempotent endpoint. | The probe is an explicit UI action accepting only `http`/`https` URLs without embedded credentials; it sends one GET, does not follow redirects, uses 5-second total and 3-second connect timeouts, discards the body after at most 64 KiB, returns only status/timing metadata, omits the URL from errors, and keeps results session-only. The Rust command does not enforce UI confirmation or require the URL to belong to a managed service. | Revisit if probes follow redirects, accept credentials or non-HTTP schemes, return or store bodies or headers, run automatically or continuously, or are presented as managed-service health. |
| SEC-19 | Read-only CLI state views expose saved API metadata/history and database profile metadata/SQL history to any authenticated local IPC client. | These are existing local Sled records under the same OS-user trust boundary as the runtime token; API secret values and database passwords are never returned, API history is redacted and defensively re-redacted, database history errors are re-redacted, and `services/list` returns only in-memory process metadata from the desktop (empty on headless). | Revisit if API/database mutation or query methods are exposed over IPC, if secret values or passwords can enter responses, or if database SQL history is expanded or shared beyond local output. |

### Open release gates

| ID | Gate | Current state |
| --- | --- | --- |
| REL-01 | Signed Windows and macOS artifacts validated end to end. | Workflow configured and creates a draft release; the unsigned `v0.1.0-preview.1` Windows/Linux preview is published, but no signed artifact exists, no paid signing credentials are configured, no stable tag has been exercised, the free SignPath Foundation program declined Windows signing on 2026-12-14 for insufficient public visibility, paid signing is out of budget, and macOS signing requires the paid Apple Developer Program. |
| REL-02 | Hosted clean-install smoke green on all three platforms. | Passed for MSI, DMG, and DEB in hosted [run 49257883415](https://github.com/ACT91/Developaa/actions/runs/49257883415). |
| REL-03 | Automated cross-version installer upgrade test. | Storage migration is tested; installer-to-installer upgrade is not. |
| REL-04 | Signed auto-updater implementation and review. | Preview manual-only update check and checksum-verified download are implemented and reviewed with unit, mocked-IPC UI, and real debug-UI loopback-fixture tests; the app never installs or executes the download. Signed in-app installation, signed manifest host/keys, automatic rollback, and the signed updater design remain unimplemented. |

## Evidence

The following automated checks support the control summary:

- IPC authentication, invalid token, protocol mismatch, frame limit, registration,
  diagnostics, Git publication, dashboard read, and removal:
  `node tests/ipc-smoke.mjs`.
- Connector protocol negotiation, capability discovery, structured errors,
  per-connection rate limits and recovery, frame limits, plus VS Code client,
  headless Neovim connector, and Java JetBrains core probe handshake,
  capability, rate-limit, collector, service, fault, and deactivation behavior:
  `node tests/connector-conformance.mjs` (after compiling
  `extensions/vscode`, running `./gradlew :probe:installDist` in
  `extensions/jetbrains` with JDK 21, and making Neovim 0.10+ available) using
  the reusable `tests/connector-kit.mjs`.
- Protocol version selection/fallback/rejection and structured server/client
  errors, token-bucket bounds, and full-queue timeout:
  `crates/developaa-common` `version` tests and `crates/developaa-ipc`
  `server`/`client` tests (`token_bucket_bounds_bursts_and_reports_retry_delay`,
  `structured_errors_and_rate_limits_carry_machine_readable_data`,
  `enqueue_times_out_when_the_write_queue_is_full`,
  `skips_notifications_and_maps_rpc_errors`,
  `bounds_request_wait_with_a_timeout`).
- Task-oriented CLI: `node tests/cli-e2e.mjs` exercises real engine status,
  projects, project selector resolution (ID, unique name, path), diagnostics and
  severity filtering, dependency inventory plus local npm installed-state check,
  ports, environment inspection, empty API/database/services views, doctor, JSON
  output, token non-disclosure, missing-workspace exit 3 for `project`/`api`/
  `database`/`open`, `open` failure on an unavailable folder without launching a
  GUI, and exit codes 0, 2, 3, and 4. The daemon integration test
  `crates/developaa-daemon/tests/cli_populated_views.rs` seeds real API/database
  history and a desktop-like managed-service snapshot, runs the compiled CLI,
  and checks JSON/human output, secret and token non-disclosure, defensive API
  and database error redaction, and populated service rendering.
- Shared environment and port provider: requirement parsing/evaluation, version
  extraction, manifest requirement collection, socket address parsing, platform
  listener parser fixtures, and a live loopback listener within the refresh
  budget: `crates/developaa-environment` `environment` and `ports` tests.
- IPC transport permissions and constant-time comparison:
  `crates/developaa-ipc` transport/server tests.
- Runtime handshake file permissions and Windows ACL checks:
  `crates/developaa-protocol/src/runtime.rs` tests.
- Path containment, sensitive-file rejection, and symlink escapes:
  desktop `source_tests`; plus diff/open-location path validation tests listed
  under "Diff collection and editor handoff".
- Service lifecycle: duplicate-start rejection, restart replacement, restart
  validation and termination failure handling, orphan rejection, bounded output
  lines, nonzero exit status, process-tree termination, and managed PID or
  descendant port attribution (exact-PID fallback): desktop `source_tests`
  (`rejects_duplicate_script_while_process_is_tracked`,
  `restarts_a_tracked_service_with_a_new_process`,
  `keeps_old_service_when_restart_termination_fails`,
  `refuses_to_restart_an_orphaned_service`,
  `bounds_service_output_lines_and_reports_truncation`,
  `reports_nonzero_exit_status_for_finished_fixture`,
  `attributes_ports_only_to_exact_managed_pid`,
  `attributes_descendant_listeners_to_their_managed_root`,
  `terminates_descendants_of_a_managed_service`,
  `failed_stop_keeps_the_service_visible_and_retryable`,
  `shutdown_stops_managed_service_fixtures`).
- Opt-in persisted service logs: default-off no-op with no directory or file
  creation, opt-in persistence across reopen and disable stopping new writes,
  corrupt settings failing closed to off, credential redaction before disk
  writes, workspace filename isolation, selective and full clearing, line/byte
  retention compaction, and length truncation: desktop `service_logs` tests.
- HTTP health probes: one GET with a single status snapshot, non-success and
  redirect handling without following redirects, unsupported-scheme and
  embedded-credential rejection, input-length bounds, timeout bounding, and URL
  non-disclosure in errors: desktop `health_probe` tests
  (`sends_one_get_and_reports_status_without_returning_the_body`,
  `reports_non_success_status_and_does_not_follow_redirects`,
  `rejects_unsupported_targets_and_embedded_credentials`,
  `timeout_errors_omit_the_target_url`).
- Container inspection and controls: fixed-argument listing parsing,
  malformed-line and non-hex ID rejection, field clipping, exact canonicalized
  Compose working-directory attribution, bounded command output, timeout,
  failure, and missing-command handling, plus lifecycle action restriction, hex
  container-ID validation, and fixed start/stop/restart argument construction:
  desktop `containers` tests
  (`parses_containers_and_maps_compose_working_directory`,
  `bounded_runner_reports_success_failure_truncation_and_timeout`,
  `container_runner_fixture`,
  `validates_container_ids_and_builds_fixed_lifecycle_arguments`). Live daemon
  lifecycle execution is not exercised by local unit tests; those tests verify
  validation and fixed argument construction.
- Metadata search: metadata/diagnostics/dependency/port assembly and
  serialization contract, port failure reporting without failing the index,
  index caps, truncation flags, field clipping, and deterministic ordering:
  desktop `search` tests
  (`compiles_metadata_diagnostics_dependencies_and_ports_honestly`,
  `reports_port_collection_failures_without_failing_the_index`,
  `enforces_index_limits_and_clips_oversized_fields`). The UI labels and
  scope copy are covered by the mocked-IPC Chromium smoke and real-UI checks.
- Diff collection and editor handoff: project-root containment, sensitive and
  escaping path rejection, staged/unstaged/untracked sections, truncation,
  binary detection, timeout bounds, editor selection and fixed arguments,
  file-manager fallback, and both-fail errors: `developaa-git` `collect_file_diff`
  tests; desktop tests (`resolves_open_locations_inside_the_project_root_only`,
  `blocks_sensitive_and_escaping_diff_paths`,
  `collects_a_diff_for_a_project_repository`, connector `open_location_*` and
  editor/fallback tests); mocked-IPC Chromium smoke covers clipboard fallback.
  Real-UI Windows checks exercised the fake editor CLI and the real Explorer
  fallback but did not force both launches to fail in the real app.
- Database read-only adapters, cancellation, and SQLite local-file behavior:
  desktop `postgres_adapter_reads_metadata_and_rows_without_writes` against a
  disposable hosted PostgreSQL service (includes cancelling `pg_sleep` and
  checking the recorded `cancelled` history entry) and
  `mysql_adapter_reads_metadata_rows_and_cancels_without_writes` against a
  disposable hosted MySQL service (includes schema, binary/text row display,
  write/OUTFILE/multi-statement rejection, read-only transaction enforcement,
  and cancelling `SLEEP` with `KILL QUERY`). SQLite read-only execution, schema,
  row cap, write/multi-statement rejection, cancellation, secret rejection, and
  cleanup are covered by desktop `database` tests. Database model, profile URL,
  query gate, secret redaction, cancelled-history validation, bounded history,
  and JSON/CSV export tests: `crates/developaa-database` tests, core
  `persists_bounded_database_profiles_and_history`, and desktop `database`
  tests (`stores_profile_passwords_only_in_the_credential_store_and_cleans_up`,
  `cancellation_tracks_only_the_active_workspace_and_profile_query`,
  `cancelled_query_stops_before_connecting`,
  `cancel_before_backend_pid_marks_the_active_query_without_connecting`,
  `mysql_binary_column_types_use_hex_display`,
  `prepares_bounded_result_exports_without_connection_metadata`).
- Log sanitization, bounded tail, oversized lines, preview generation, log
  directory rejection, and existing-file rejection: desktop `log_export_tests`.
- Plugin fuel, memory, output, trap, export, filesystem, network, and wall-clock
  limits, router host-call quotas, registered-handler grants/errors, and
  two-second default host-handler deadlines with timeout/panic auditing: plugin
  runtime and router tests (`a_guest_call_to_a_slow_handler_is_timed_out_and_audited`,
  `a_guest_call_to_a_failing_handler_is_reported_and_audited`,
  `slow_handler_is_timed_out_and_audited`,
  `panicking_handler_fails_promptly_and_is_audited`,
  `router_handler_timeout_must_be_non_zero_and_defaults_to_two_seconds`,
  `router_call_limit_defaults_and_rejects_zero`,
  `router_bounds_capability_calls_and_audits_the_first_excess_once`,
  `denied_capability_calls_count_toward_the_call_limit`,
  `a_looping_guest_is_stopped_by_the_host_call_limit_and_audited_once`).
- Plugin capability request/response schema enforcement and Git response
  sanitization: plugin tests
  (`capability_requests_enforce_the_documented_shapes_and_byte_limits`,
  `capability_responses_enforce_the_documented_shapes`,
  `router_rejects_invalid_request_shapes_and_audits_failed_calls`,
  `router_rejects_invalid_handler_responses_and_audits_failed_calls`,
  `git_status_payload_excludes_details_commits_and_unknown_fields`);
  `tests/plugin-schema-smoke.mjs` checks `hostCallPayloads` and
  `hostCallResponses` in the capability schema.
- Plugin worker-process containment and supervision: `developaa-plugins`
  scripted-worker integration test (`tests/worker_supervision.rs`) covers
  request serialization, notification forwarding, kill/reap on timeout,
  malformed/oversized/extra output, callback failure, and abnormal exit; its
  unit tests cover bounded protocol decoding, NDJSON writing, stderr draining,
  and worker request revalidation (package/grants/enabled/active-version drift);
  the CLI end-to-end test runs compiled guests through the worker process with
  notification forwarding and direct hidden worker-mode dispatch.
- Security scan and extension boundary: `crates/developaa-security` tests cover
  built-in rules/messages, bounded collection (ignored dirs, symlinks, large and
  binary files), cross-source finding dedupe/500 cap/truncation, and rule/finding
  validation; `crates/developaa-plugins` tests cover security manifest
  contribution/all-capability validation, security capability request/response
  shapes and bounds, disabled/not-granted sources, mismatched saved grants,
  invalid packages and security-capability manifests as failed sources,
  inactive rollback exclusion, and worker RE validation; `tests/security_worker.rs`
  covers scan-mode wiring, valid findings/truncation, and rejection of unknown
  rules/files outside the scan list; `tests/plugin-cli-e2e.mjs` exercises
  `security scan` JSON/text with built-in and `security-xss` findings, rule
  coverage, disabled/not-granted statuses, offline workspace resolution, and
  scan audit; `tests/connector-ui-smoke.mjs` covers partial coverage vs opt-out
  source statuses and the project Security tab. A Windows real-UI CDP run on
  2026-12-31 used an isolated debug build with a distinct identifier and fresh
  `LOCALAPPDATA` to verify Extensions install/grants/audit/copy, the unified
  Security view and project Security tab with built-in plus `security-xss`
  findings/rules and secret redaction, disabled and not-granted opt-outs with
  no scan audit entry, and a tampered package reported as a failed source with
  partial coverage and a bounded failed scan audit entry. Non-Windows real-UI
  and clean-machine verification were not run; status is tracked in
  `ProductionRoadmap.md`.
- Storage migration, backup, failed-migration restore, idempotence, and v1 data
  preservation: `crates/developaa-storage` migration tests.
- Dependency audits: hosted `Dependency security audit` plus npm audit steps.
- Clean install and lifecycle: hosted installer smoke jobs for MSI, DEB, and DMG;
  all passed in run 49257883415.
- Plugin-audit export destination safety: desktop
  `plugin_audit_export_refuses_existing_files_and_app_data`.
- CycloneDX generation, conservative package URLs, deduplication, local
  components, and SBOM new-file export: `crates/developaa-projects` `sbom` tests
  and desktop `sbom_export_writes_new_cyclonedx_json_and_refuses_reuse`.
- Installed-state target preparation, direct-only npm registry-identity
  filtering, deduplication, package cap, metadata match/mismatch/missing/
  unverified parsing, invalid names/JSON/versions and oversized metadata,
  missing `node_modules`, symlink/junction rejection for `node_modules` and
  package directories, total read budget truncation, and deterministic status
  ordering: `crates/developaa-projects` `installed` tests.
- Outdated query preparation, direct-only and registry-identity filtering,
  deduplication, query cap, fixed URL construction, package-name and version
  validation, npm/crates.io/PyPI/Packagist response parsing, strict
  semantic-version comparison for npm/crates.io and conservative numeric
  comparison for PyPI/Packagist, incomparable marking, report status ordering,
  and per-package failure identities and ordering: `developaa-projects`
  `outdated` tests.
- Python and Composer lockfile parsing, PEP 503 and lowercase name
  normalization, direct matching, conservative registry identity, and local
  source marking: `developaa-projects` `lockfile` and `registry` tests.
- OSV query preparation, registry-identity filtering, deduplication, query caps,
  ordered response mapping, pagination marking, identifier validation, and
  detail parsing: `crates/developaa-projects` `advisory` tests. HTTP body caps:
  desktop `http_adapter_rejects_responses_over_the_display_limit`.
- API model validation, variable substitution, authentication helpers, header
  and URL credential rules, secret exclusion, URL/error redaction, history
  bounds and deduplication, and import/export exclusion of secrets and history:
  `crates/developaa-api` tests. Workspace persistence, cleanup, and atomic merge:
  `crates/developaa-core` API tests. Credential-store boundary, stale-credential
  cleanup, redacted history recording, and bounded import reads: desktop
  `api` and `api_command_tests`.
- Automated code scanning: the advanced CodeQL workflow in
  `.github/workflows/codeql.yml` covers Actions, JavaScript/TypeScript, and
  Rust. The raw Rust plugin template is excluded because it contains unrendered
  placeholders; see `.github/codeql/codeql-config.yml`.
- Security intake: GitHub private vulnerability reporting, Dependabot security
  updates, and secret scanning with push protection are enabled.

## Review conclusion

The local-first boundary and the highest-risk local interfaces have explicit
controls and tests. No critical or high-severity vulnerability is known in the
reviewed code as of this record. The accepted risks are bounded to a local,
single-user developer tool.

This is not a release sign-off. The open gates above, especially signed-release
validation and independent review, must be closed or explicitly accepted before
calling the release security-complete. The readiness work recorded above makes
an external engagement practical; it does not substitute for the reviewer's
report.
