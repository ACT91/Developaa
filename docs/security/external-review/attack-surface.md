# Attack surface inventory

This inventory lists the entry points a reviewer should trace. Line numbers
move, so entries use function and file names. The Tauri commands are registered
in `apps/desktop/src-tauri/src/lib.rs` in `run()`.

## Tauri commands

The webview can invoke these commands. The Rust side must enforce every
boundary; the React UI is not a security control. The production CSP allows only
local assets and Tauri IPC, but a compromised webview is still in the threat
model.

| Command | Input | Boundary and controls | Evidence |
| --- | --- | --- | --- |
| `get_dashboard` | none | Reads the local dashboard snapshot. No path or network input. | desktop unit tests |
| `register_project` | `path` | Canonicalizes the path and requires a directory. It does not require a project marker, so a webview that can call it could register a broad directory. | `source_tests`; manual review |
| `remove_project` | `workspace_id` | Stops managed process trees for the workspace before unregistering and deletes its persisted service log file. | `failed_stop_keeps_the_service_visible_and_retryable`; `shutdown_stops_managed_service_fixtures`; `service_logs` tests |
| `get_project` | `workspace_id` | Reads stored project metadata. | desktop tests |
| `refresh_project` | `workspace_id` | Runs local Git status in the registered root. | core/Git tests |
| `inspect_dependencies` | `workspace_id` | Reads supported manifests and root-level `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, `Cargo.lock`, `poetry.lock`, `Pipfile.lock`, and `composer.lock`; bounded file sizes and entry counts. Python names use PEP 503 normalization, Composer names are lowercase, custom-registry/git/URL/unconfirmed sources are not treated as public registry identities, and `go.sum` is reported without parsing because checksum entries are not a resolved snapshot. No registry, installed-package, or advisory access; installed-state checking is the separate local command below. | core tests |
| `check_dependency_installed_state` | `workspace_id` | Re-reads the dependency inventory and selects at most 200 distinct direct registry-identified npm entries resolved in `package-lock.json`, `pnpm-lock.yaml`, or `yarn.lock`; direct Cargo, Python, Composer, local, git, unconfirmed, and rejected-name entries are skipped and counted, and transitive entries are not checked. Canonicalizes the project root, rejects symlinks and platform reparse points on `node_modules`, package/scope directories, and `package.json`, requires the canonical metadata path under the root, validates npm package names, requires the metadata name to match and the version to be a short ASCII token, caps each metadata file at 256 KiB and total metadata reads at 4 MiB, and reports match, mismatch, missing, or unverified per package plus checked/skipped counts and truncation. Results are session-only; no network, confirmation, or writes. | `installed` tests |
| `export_dependency_sbom` | `workspace_id`, destination | Re-reads the resolved dependency inventory and writes CycloneDX 1.5 JSON only to a new file outside application data; never overwrites; syncs before success and removes partial output on failure. Package URLs are derived conservatively from lockfile entries, and unparsed or truncated lockfiles are marked. No network, license, hash, installed-state, or advisory access. | `sbom` tests; `sbom_export_writes_new_cyclonedx_json_and_refuses_reuse` |
| `check_dependency_updates` | `workspace_id` | Re-reads the resolved inventory and selects at most 100 distinct direct package versions with confirmed npm, crates.io, PyPI, or Packagist registry identities; transitive entries are not requested and direct local, git, custom-registry, direct-URL, unconfirmed, and rejected-name entries are skipped. Validates package names (and PEP 503-normalizes Python names) and sends only the package name to fixed `registry.npmjs.org/{name}/latest` (scoped npm slash encoded), `crates.io/api/v1/crates/{name}`, `pypi.org/pypi/{name}/json`, and `repo.packagist.org/p2/{vendor}/{package}.json` endpoints. Redirects disabled; 10 s per-request timeout, 30 s total budget, concurrency 4, 4 MB response cap. Parses strict semantic versions for npm/crates.io and conservative numeric release versions for PyPI/Packagist (pre-release, post-release, dev, local, and branch forms are marked cannot compare unless exact string equality), reports attempted and skipped counts, truncation, and per-package failure identities (lookup failed or not attempted within the time budget), and keeps results session-only. Does not send versions, project metadata, or lockfile contents. The Rust command does not enforce UI confirmation. | `outdated` tests; desktop HTTP response-cap test |
| `check_dependency_advisories` | `workspace_id` | Re-reads the resolved inventory and queries fixed OSV.dev endpoints only for entries with confirmed npm, crates.io, PyPI, or Packagist registry identities (OSV ecosystems `npm`, `crates.io`, `PyPI`, `Packagist`); local, git, custom-registry, direct-URL, and unconfirmed entries are skipped. Caps at 500 queries, 40 detail IDs, and 6 concurrent detail requests; 20 s batch timeout, 8 s per-detail timeout, 30 s detail budget; 4 MB batch and 512 KB detail response caps. Sends only package name, version, and ecosystem; no path, lockfile contents, or SBOM. Reports advisory IDs, summaries, aliases, and severity only when OSV supplies it; results are session-only. The Rust command does not enforce the UI confirmation step. | `advisory` tests; desktop HTTP response-cap test |
| `inspect_environment` | `workspace_id` | Reads root-level manifests and version files, discovers runnable project tasks without executing them (package scripts with the detected npm/pnpm/Yarn/Bun manager, Cargo, Go, validated Make targets, validated Composer scripts), then runs fixed version probes for Git, Node, npm, Python, Rust, Docker, plus pnpm/Yarn/Bun/Go when declared. Comparisons are advisory and never install, switch, or launch tools. Uses the shared `developaa-environment` crate. | `developaa-environment` `environment` tests |
| `list_listening_ports` | none | Runs `netstat`/`tasklist` or `lsof`/`ss` through the shared `developaa-environment` collector; parses local TCP listeners and labels listeners belonging to a tracked managed-service PID or its descendants via the process-parent map, falling back to exact-PID matching when parent data is unavailable. | `developaa-environment` `ports` tests (`parses_socket_addresses`, `finds_a_live_loopback_listener_within_the_port_refresh_budget`, platform parser tests); `attributes_ports_only_to_exact_managed_pid`; `attributes_descendant_listeners_to_their_managed_root` |
| `open_service_url` | host, port | Validates a loopback/unspecified/`localhost` listener address with a nonzero port and launches the OS default browser for the fixed HTTP URL without a shell; rejects non-loopback addresses. | `update` unit tests; real-UI open-button check |
| `list_containers` | none | Runs fixed `docker ps --last 100 --format <tab-separated Go template>` through the Docker CLI on PATH, without a shell; 10-second timeout, 1 MiB stdout cap, 16 KiB stderr cap, and 512-character field clipping. Skips malformed lines and empty or non-hex IDs; never modifies containers, reads container logs, or runs Compose. Workspace attribution is only a canonicalized exact match between the Compose working-directory label and a registered project root (case-insensitive on Windows); results are session-only. Contacts the Docker daemon/context configured in the developer's Docker CLI, which may be remote. | `containers` tests (`parses_containers_and_maps_compose_working_directory`, `bounded_runner_reports_success_failure_truncation_and_timeout`, `container_runner_fixture`) |
| `control_container` | `action`, `container_id` | Accepts only `start`, `stop`, or `restart` and a trimmed 12–64-character ASCII hexadecimal container ID. Runs fixed `docker start <id>`, `docker stop --time 10 <id>`, or `docker restart --time 10 <id>` arguments through the Docker CLI on PATH without a shell; 20-second timeout, 16 KiB stdout cap, 8 KiB stderr cap, and 512-character clipped error detail. The UI asks for confirmation (not enforced in Rust) and refreshes the snapshot; never reads container logs, runs `exec`/`rm`, or runs Compose. Results are session-only. Contacts the configured Docker daemon/context, which may be remote; timeout reports that the daemon may have accepted the action. | `validates_container_ids_and_builds_fixed_lifecycle_arguments`; `container_runner_fixture` |
| `probe_service_http` | `url` | Requires a non-empty trimmed `http`/`https` URL of at most 2,048 characters with a host and no embedded username/password credentials. Sends one GET with redirects disabled, 5-second total timeout, 3-second connect timeout, and fixed Developaa user agent; drains and discards at most 64 KiB of body. Returns only status, reason phrase, 2xx `healthy` flag, duration, and timestamp; generic error categories do not echo the URL; results are session-only and not persisted or logged. The Rust command does not enforce a UI confirmation step, and the URL can target localhost, private networks, or remote hosts. | `health_probe` tests (`sends_one_get_and_reports_status_without_returning_the_body`, `reports_non_success_status_and_does_not_follow_redirects`, `rejects_unsupported_targets_and_embedded_credentials`, `timeout_errors_omit_the_target_url`) |
| `get_api_workspace` | `workspace_id` | Reads stored API collections, environment metadata (secret variables keep only name and flag), and redacted history for a registered workspace. Never returns secret values. | core API tests; desktop `api` tests |
| `save_api_workspace` | `workspace_id`, collections, environments | Validates IDs, counts, names, templates, headers, URL credential rejection, and payload size before persisting; preserves history; stores secret variables as `value: null`; removes stale credential-store entries for removed or renamed secret variables. | core API tests; `removes_stale_and_workspace_credentials_when_metadata_changes` |
| `send_api_request` | `workspace_id`, optional `environment_id`, request spec, optional request name | Allows `http`/`https`; limits methods to GET/POST/PUT/PATCH/DELETE/HEAD; validates header names/values and requires placeholders for sensitive raw headers; caps body at 1 MB and response at 5 MB; 60 s timeout. Resolves environment variables and credential-store secrets only at send time; records redacted URL and error history without headers, bodies, or secrets. Local/private targets and redirects are accepted risk. | `api_model` tests; `api_send_resolves_secrets_and_records_redacted_history`; HTTP adapter tests |
| `set_api_secret` | `workspace_id`, `environment_id`, variable name, value | Requires the variable to exist as a declared secret in saved workspace state; writes only to the OS credential store under the `developaa.api` service and `workspace:environment:variable` account. Never writes secret values to Sled or returns them. | desktop `api` tests |
| `clear_api_secret` | `workspace_id`, `environment_id`, variable name | Requires a declared secret variable; removes that credential-store entry. | desktop `api` tests |
| `get_api_secret_status` | `workspace_id` | Returns only `present` booleans for declared secret variables; never returns values. | desktop `api` tests |
| `clear_api_history` | `workspace_id` | Clears the workspace's redacted request history while preserving collections and environments. | core API tests |
| `import_api_workspace` | `workspace_id`, path | Reads at most 32 MB from the chosen file, parses a versioned `developaa.api.export` v1 document, rejects duplicate IDs, and merges atomically without overwriting existing state. Imports contain collections and environment metadata only; secret values and history are never imported. | `api_model` tests; core import tests; `bounded_api_import_reader_rejects_directories_and_missing_files` |
| `export_api_workspace` | `workspace_id`, destination | Exports collections and environment metadata as versioned JSON without secret values or history. Writes only to a new file outside application data using the exclusive create/sync/remove-partial writer. | `api_model` tests; export writer tests |
| `start_project_script` | `workspace_id`, `script` (task id) | Discovers the current task catalog for the project and requires `script` to be a task id in it (package scripts run through the detected package manager; Cargo, Go, Make, and Composer tasks use validated native adapters). Commands are rebuilt from a fixed allow-list of programs and argument lists with no shell interpolation. Rejects a second start while the same project task is tracked as running or orphaned; runs in the canonical root; pipes output to the session with an 8 KiB per-line cap and truncation marker. `script` is kept as the field name for compatibility. | `rejects_duplicate_script_while_process_is_tracked`; `bounds_service_output_lines_and_reports_truncation`; `service_runner` tests; process-tree tests |
| `restart_project_script` | `pid` | Requires a tracked non-orphaned PID, re-discovers and re-validates the task id and canonical root before stopping anything, then terminates the tracked process tree and launches the same validated task again with a new PID. Validation failure leaves the old process untouched; termination failure leaves it orphaned and does not spawn a replacement. | `restarts_a_tracked_service_with_a_new_process`; `keeps_old_service_when_restart_termination_fails`; `refuses_to_restart_an_orphaned_service` |
| `stop_project_script` | `pid` | Stops a managed process tree on Windows or process group on Unix-like systems; returns orphan state on failure. | process-tree tests |
| `dismiss_orphaned_service` | `pid` | Verifies the PID is no longer running before forgetting it. | orphan tests |
| `list_managed_services` | none | Returns session-scoped managed process state, reaps exited processes, and emits session-only exit status events (exit code or signal). | `reaps_a_service_after_its_fixture_exits`; `reports_nonzero_exit_status_for_finished_fixture` |
| `get_service_log_settings` | none | Returns the opt-in persisted service log setting and retention limits. Defaults to off; missing or corrupt settings fail closed to off. | `logging_is_off_by_default_and_writes_nothing`; `corrupt_settings_fail_closed_to_off` |
| `set_service_log_persistence` | `enabled` | Writes the explicit local opt-in preference. Enabling only starts appending future sanitized service output; disabling stops new writes without deleting existing logs. | `opt_in_persists_across_reopen_and_can_be_disabled` |
| `list_persisted_service_logs` | optional `workspace_id` | Reads bounded, sanitized per-workspace JSONL records from `service-logs/`; workspace IDs are hex-encoded into filenames so they cannot traverse directories. Reads are capped by per-workspace line/byte retention and a global returned-line cap. | `isolates_workspaces_and_clears_selectively`; `enforces_line_and_byte_retention_without_losing_newest_lines` |
| `clear_persisted_service_logs` | optional `workspace_id` | Deletes one workspace's or all persisted `.jsonl` log files while preserving the opt-in setting; refuses path traversal through hex-encoded filenames. | `isolates_workspaces_and_clears_selectively` |
| `preview_logs` | none | Reads the newest log, caps at 50 MB, takes a 256 KiB tail, redacts credential patterns, stores a one-time snapshot. Managed-service output is excluded. | `log_export_tests` |
| `export_logs` | destination, snapshot ID | Requires the preview snapshot; writes only a new file outside the log directory; never overwrites; saves exactly the reviewed bytes. | `log_export_tests` |
| `discard_log_export_preview` | snapshot ID | Clears the one-time preview. | `log_export_tests` |
| `scan_project_security` | `workspace_id` | Canonicalizes the registered root and collects at most 5,000 files (1 MiB each, depth 12), skipping symlinks, ignored dependency/build directories (`.git`, `.hg`, `.svn`, `node_modules`, `target`, `dist`, `build`, `vendor`, `.next`, `.cache`), binary/non-UTF-8 files for built-in scanning, and reporting truncation. Runs the built-in pattern scan (rule/file/line/message, never the matched value) and, in `spawn_blocking`, each eligible active installed security extension: valid package, enabled, saved grants consistent, all four high-risk `security.*` capabilities granted, and publisher trust accepted. Each extension runs in an isolated scan-mode worker with its own limits (100M fuel, 30s guest wall-clock, 60s worker deadline, `min(files*2+256, 20000)` calls, <=1,000 finding events, only the four security capabilities). `security.file.read` accepts only a listed scan file and rejects symlinks/non-regular/escapes/path mismatches/>1 MiB/NUL/binary/invalid UTF-8/oversized responses; `security.findings.report` accepts <=500 validated findings per call only for declared rules and listed files. Findings are revalidated/attributed/deduplicated/capped at 500 in the parent; per-source status (`ran`, `disabled`, `not-granted`, `failed`, `skipped`) and truncation are reported; disabled/not-granted are opt-outs and failed/skipped/truncated mark partial coverage. Results are session-only; scan audit entries record only action/outcome/bounded detail, never payloads, file lists, or findings. | `developaa-security` scan/validation tests; `developaa-plugins` security worker tests; desktop `security` tests; `tests/plugin-cli-e2e.mjs` |
| `get_database_workspace` | `workspace_id` | Reads stored PostgreSQL, MySQL, and SQLite connection profiles (URLs without passwords; SQLite local paths) and bounded query history for a registered workspace. Never returns password values. | core database tests; desktop `database` tests |
| `save_database_workspace` | `workspace_id`, profiles | Validates profile IDs, count, names, and URLs: PostgreSQL requires `postgres://`/`postgresql://` with a host or host query parameter; MySQL requires `mysql://` with a host and only documented parameters (`sslmode`/`ssl-mode`, `charset`, `collation`, `timezone`/`time-zone`, `statement-cache-capacity`, `tls-sni-servername`); SQLite requires an absolute `sqlite://` path and only `mode=ro`, `immutable`, and `cache`. All reject embedded passwords, fragments, unsafe parameters, and duplicate canonical option aliases; bounds the persisted state to 8 MB; preserves history and removes stale credential-store entries for deleted profiles or profiles that no longer support passwords. | core `persists_bounded_database_profiles_and_history`; `developaa-database` tests; desktop `stores_profile_passwords_only_in_the_credential_store_and_cleans_up` |
| `set_database_secret` | `workspace_id`, `profile_id`, value | Requires the profile to exist in saved workspace metadata, rejects SQLite profiles, and validates password size and NUL bytes; writes only to the OS credential store under the `developaa.database` service and `workspace:profile` account. Never writes passwords to Sled or returns them. | desktop `database` tests |
| `clear_database_secret` | `workspace_id`, `profile_id` | Requires a saved password-supporting profile and removes that credential-store entry; SQLite profiles are rejected without keyring access. | desktop `database` tests |
| `get_database_secret_status` | `workspace_id` | Returns only `present` booleans for saved password-supporting profiles and `false` for SQLite without accessing the credential store; never returns passwords. | desktop `database` tests |
| `clear_database_history` | `workspace_id` | Clears the workspace's local query history while preserving connection profiles. | core database tests |
| `inspect_database_schema` | `workspace_id`, `profile_id` | Loads a saved profile and optional keyring password in memory; 10 s connect timeout; opens `BEGIN READ ONLY` for PostgreSQL, `START TRANSACTION READ ONLY` for MySQL, or a read-only bundled SQLite connection for SQLite; reads `information_schema` or `sqlite_schema`/`pragma_table_info` with 301/2001 fetch limits, caps at 300 tables and 2,000 columns, and marks truncation; rolls back or closes. Errors redact stored passwords and embedded URLs. | `developaa-database` tests; desktop `postgres_adapter_reads_metadata_and_rows_without_writes`, `mysql_adapter_reads_metadata_rows_and_cancels_without_writes`, and SQLite tests |
| `run_database_query` | `workspace_id`, `profile_id`, query | Loads a saved profile and optional keyring password in memory; validates a bounded query (16,384 chars) whose first word after leading SQL comments is `SELECT`, `WITH`, or `EXPLAIN`, then applies a dialect-aware single-statement check that rejects multiple statements, unterminated literals/comments, MySQL executable comments, and MySQL `SELECT ... INTO OUTFILE`/`DUMPFILE`. PostgreSQL reads `pg_backend_pid()` and MySQL reads `CONNECTION_ID()` before the read-only transaction; SQLite opens the validated absolute path read-only with `SQLITE_OPEN_READONLY` semantics and no URL-parsing fallback. 10 s connect timeout and 15 s query timeout; fetches 501/returns 500 rows, rejects results over 256 columns, and bounds cells to 32K characters plus a truncation marker; fails closed on timeout. MySQL user queries use the text protocol (`raw_sql`), and binary/blob columns are rendered as hex by column type. Records bounded local history with the SQL text, metadata, status, and redacted error or cancellation; result stays in memory. The DB user's grants or SQLite file permissions are the real write boundary. | `developaa-database` tests; desktop `postgres_adapter_reads_metadata_and_rows_without_writes`, `mysql_adapter_reads_metadata_rows_and_cancels_without_writes`, and SQLite tests |
| `cancel_database_query` | `workspace_id`, `profile_id` | Targets only the active read-only query matching the workspace and profile; records cancellation intent immediately, returns `requested: false` when no matching query is active, and aborts before query submission when no server target is known. PostgreSQL and MySQL open a separate short-lived same-profile connection (10 s connect timeout, 5 s cancel timeout), re-check that the query is still active after connecting, then run bound `SELECT pg_cancel_backend($1)` with the recorded backend PID or numeric `KILL QUERY {connection_id}`; SQLite sets a shared atomic flag watched by its progress handler. Errors redact stored passwords and embedded URLs. Does not wait on the query mutex and cannot target schema inspection, another workspace/profile, or an arbitrary PID/connection ID. User-cancelled attempts are recorded as `cancelled` history entries with no row count or error. | desktop cancellation and SQLite tests; hosted PostgreSQL and MySQL e2e cancellation in `postgres_adapter_reads_metadata_and_rows_without_writes` and `mysql_adapter_reads_metadata_rows_and_cancels_without_writes` |
| `export_database_result` | destination, format, result snapshot | Accepts only `csv` or `json`; validates result row/column bounds and serializes CSV or versioned `developaa.database.result` v1 JSON capped at 32 MB. Excludes connection details and query text, and writes only to a new file outside application data using the shared exclusive create/sync/remove-partial writer. | desktop `prepares_bounded_result_exports_without_connection_metadata`; export writer tests |
| `build_workspace_index` | none | Metadata Search (labeled "Metadata Search" / "Workspace metadata search"; formerly Cross-Project Search). Assembles a bounded in-memory index from existing project summaries and diagnostics, the existing dependency inventory (supported root manifests and `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, `Cargo.lock`, `poetry.lock`, `Pipfile.lock`, and `composer.lock`) for at most 50 available projects, and the local TCP listener snapshot. Caps: 200 projects, 2,000 diagnostics, 1,500 declared and 2,500 resolved dependency entries, 500 ports; dependency scans run at concurrency 4 and fields are clipped to 512 characters. Truncation, unavailable projects, snapshot failures, dependency failures, skipped projects, and port errors are reported. Reads no source files, persists nothing, contacts no network, and the UI states that source files are not indexed and this is not full-text source search. | `search` tests (`compiles_metadata_diagnostics_dependencies_and_ports_honestly`, `reports_port_collection_failures_without_failing_the_index`, `enforces_index_limits_and_clips_oversized_fields`) |
| `get_runtime_status` | none | Returns endpoint, versions, data directory, connection counts. The IPC token is not included. | desktop tests |
| `inspect_plugin_package` | package path | Validates manifest, hashes, signature status, and local publisher trust state; does not install. | plugin validation and publisher-trust tests |
| `list_installed_plugins` | none | Lists local plugin versions, grants, and evaluated local publisher trust state. | plugin tests; publisher-trust validation |
| `install_plugin_package` | package path, granted capabilities | Validates the package, evaluates local publisher trust, checks or creates the plugin ID's local pinned signer, and writes an installed version; grants are explicit. | plugin install, signer-pin, and publisher-trust tests |
| `uninstall_plugin` | id, version | Finds the installed version; removes files and grants. A corrupt package can still be removed. | plugin tests |
| `set_installed_plugin_enabled` | id, version, enabled | Validates the installed package before toggling. | plugin tests |
| `rollback_plugin` | id, version | Activates an installed older version; validates the target and re-applies execution publisher trust policy. | plugin update/rollback and publisher-trust tests |
| `list_plugin_audit` | limit | Clamps to 1–1000 events; reads the local audit log. | `developaa-plugins` audit tests |
| `export_plugin_audit` | destination | Writes JSONL only to a new file outside application data; never overwrites; syncs and removes partial output on failure. | `plugin_audit_export_refuses_existing_files_and_app_data` |
| `list_publisher_trust` | none | Reads local publisher trust entries and key-chain summaries; no private keys, no network, no writes. | publisher-trust tests |
| `run_plugin` | id, version | Validates the installed package, applies execution publisher trust policy (rejecting untrusted, mismatched, and revoked keys while allowing rotated predecessors for already-installed packages), and checks grants; builds a capability router with a 64-call default host capability quota; validates per-capability request payload schemas before dispatch and successful handler responses before returning them (empty object for reads, exact bounded `title`/`message` for notifications, strict documented response shapes, no host calls to manifest-only `ui.panel`/`ui.command`); sanitizes `git.status.read` to documented Git fields without `changedFileDetails` or `recentCommits`; runs the guest with fuel, memory, output, and wall-clock limits; runs host handlers on worker threads with a two-second default deadline and returns audited failures for invalid request/response shapes, timeouts, or panics; rejects over-quota calls before handler dispatch and audits only the first excess call; records audit events. Normal `run` registers `security.scan.context` returning `{active:false}` for a security-contribution package and registers no `security.file.read`/`security.files.list`/`security.findings.report` handlers, so normal runs cannot read scan files. | plugin runtime, router, security, and publisher-trust tests |
| `read_project_source` | `workspace_id`, relative path | Rejects absolute paths, traversal, symlink/reparse escapes, sensitive names/suffixes, non-regular files, files over 1 MB, binary/non-UTF-8 data, and dependency/build directories. | `source_tests` |
| `read_project_diff` | `workspace_id`, relative path | Applies registered-root containment and sensitive-path checks (allowing deleted files only via a nearest existing ancestor inside the root), then runs bounded read-only local `git diff --cached`, `git diff`, and untracked `git diff --no-index` commands with fixed arguments and no shell for that one path. Caps each section at 256 KiB with a 15-second timeout and binary/truncation flags; returns display-only content and performs no Git writes. | `developaa-git` diff tests; `blocks_sensitive_and_escaping_diff_paths`; `collects_a_diff_for_a_project_repository` |
| `open_project_location` | `workspace_id`, relative path, optional line/column | Validates the relative path inside the registered root (rejecting absolute/traversal/NUL/symlink-escaping/sensitive paths; deleted files allowed via a nearest existing ancestor), selects a detected VS Code-family CLI, and launches fixed arguments (`--reuse-window --goto <abs>:line:column` when a line is present, `--reuse-window <abs>` otherwise), falling back to the OS file manager. If both launches fail it returns an error; the frontend copies the absolute location to the clipboard. | `resolves_open_locations_inside_the_project_root_only`; connector `open_location_*` and editor/fallback tests |

### Command surface risks to trace

- `register_project` accepts any canonical directory. A compromised webview
  could register a broad root and then use `read_project_source` to read files
  inside it, subject to the deny list. Determine whether this is an accepted
  webview-compromise consequence or a boundary that should require a native
  dialog.
- Several commands accept file paths (`register_project`,
  `inspect_plugin_package`, `install_plugin_package`, `export_logs`,
  `export_plugin_audit`, `export_dependency_sbom`, `import_api_workspace`,
  `export_api_workspace`, `export_database_result`). The UI obtains them from
  native dialogs, but the Rust commands do not prove the path came from a dialog.
  Check whether a compromised webview can exploit this beyond the documented UI
  action.
- `send_api_request`, `inspect_database_schema`, `run_database_query`, and
  `cancel_database_query` are intentionally able to reach arbitrary
  local/private targets. Check whether their validation and limits can be
  bypassed, not whether SSRF is possible by design. For database access, trace
  profile validation (PostgreSQL/MySQL URL schemes and parameters, SQLite
  absolute path-only read-only opens), the keyword gate, dialect-aware
  single-statement check, READ ONLY transactions or read-only SQLite opens,
  timeouts, row/column/cell caps, and error redaction, and verify cancellation
  is scoped to the active workspace/profile's recorded backend PID or connection
  ID rather than arbitrary targets.
- A compromised webview can call the API and database secret commands directly.
  API secrets are scoped to secret variables declared in saved workspace
  metadata, and database passwords are scoped to saved connection profiles; the
  webview could overwrite or delete stored values, or send requests/queries that
  resolve them to arbitrary targets. Check account scoping, stale cleanup, and
  that secret values never enter Sled, history, exports, errors, or logs. The
  database query history deliberately stores local SQL text and may contain
  literal values the developer typed; check bounds, redaction, and cleanup.
- `check_dependency_updates` accepts no URL and sends only bounded package names
  of direct registry-identified dependencies to fixed npm/crates.io/PyPI/Packagist
  endpoints, but a compromised webview can invoke it without the UI confirmation
  step. Check URL construction, package-name validation and scoped-name encoding,
  redirect policy, response and time bounds, and that no versions, paths, or
  lockfile contents leave the machine.
- `check_dependency_advisories` accepts no URL and sends only bounded package
  identities to fixed OSV.dev endpoints, but a compromised webview can invoke it
  without the UI confirmation step. Check whether the endpoint, query shape, and
  response limits preserve that boundary; packaging the request as an explicit
  confirmation only in the UI is a known accepted risk.
- `check_dependency_installed_state` accepts only `workspace_id`, performs no
  network access or writes, and reads only `node_modules/<package>/package.json`
  metadata under the canonical registered root with symlink/reparse-point
  rejection and package/file/byte caps. Check path containment and
  time-of-check versus time-of-use handling, that only validated package names
  and versions are returned, and that the result is not presented as Cargo or
  declared-range verification.
- `list_containers` accepts no input and runs a fixed read-only `docker ps`
  command with bounded output and a timeout. A Docker CLI context can point at a
  remote daemon, so the explicit action can contact a remote endpoint; check that
  listing stays separate from lifecycle actions, the arguments stay fixed,
  malformed or oversized output is handled safely, and workspace attribution
  requires an exact canonicalized working-directory match.
- `control_container` accepts only an action and container ID. Check that the
  action is restricted to `start`/`stop`/`restart`, the ID is validated as
  12–64 ASCII hexadecimal characters, Docker arguments stay fixed with no shell,
  timeout and output bounds hold, and logs, `exec`, `rm`, and Compose are
  unreachable. UI confirmation is not enforced in Rust, so a compromised webview
  can invoke the command for any valid hex ID; Docker's own authorization is the
  real boundary, and the configured daemon/context may be remote.
- `probe_service_http` accepts one URL. Check scheme/host/credential/length
  validation, GET-only and no-redirect behavior, total/connect timeouts, the
  64 KiB discarded body-read bound, generic errors that omit the URL and query
  string, and that headers and bodies are never returned, persisted, or logged.
  There is no separate UI confirmation step beyond submitting the probe, and the
  URL can target localhost, private networks, or remote hosts; check that the
  UI does not present a single 2xx snapshot as continuous monitoring or
  managed-service health.
- `build_workspace_index` accepts no input and assembles a bounded, session-only
  index from already-registered project metadata and diagnostics, the existing
  dependency inventory of supported root manifests and lockfiles for at most 50
  available projects, and the local TCP listener snapshot. Check that it never
  reads source files, persists nothing, contacts no network, enforces the item
  and field caps, and reports truncation and failures. The React view filters
  the returned snapshot locally; it does not add a backend query endpoint. The
  UI must keep labeling it Metadata Search and stating that source files are
  not indexed, not full-text source search.
- `scan_project_security` accepts only `workspace_id` and runs on the canonical
  registered root. Check that collection skips symlinks and ignored
  dependency/build directories, enforces the 5,000-file/1 MiB/depth-12 and
  500-finding caps, and reports truncation; that only eligible active installed
  security extensions (valid package, enabled, saved-grant consistency, all
  four `security.*` grants, accepted publisher trust) run in scan mode with only
  the four security handlers and scan limits; that `security.file.read` stays
  within listed regular UTF-8 files (<=1 MiB) inside the root and rejects
  symlinks/escapes/path mismatches; that findings are revalidated in worker and
  parent, attributed to declared rule metadata, deduplicated, capped at 500, and
  that per-source failures stay isolated. Check that reports/findings stay
  session-only and that scan audit entries contain no payloads, file lists,
  source text, or findings. A compromised webview can trigger a scan without an
  additional confirmation step; disabled/not-granted sources are reported as
  opt-outs while failed/skipped/truncated sources are partial coverage.
- `read_project_diff` accepts one relative path and runs bounded read-only git
  diff commands without a shell. Check root containment and sensitive-path
  checks, deletion/ancestor handling, the 256 KiB per-section cap, the 15-second
  timeout, binary/truncation flags, and that no Git write operation, arbitrary
  pathspec, or shell is reachable through the path input.
- `open_project_location` accepts one relative path plus optional line/column
  and launches a detected editor CLI or the OS file manager. Check root
  containment, sensitive-path rejection, deletion/ancestor handling, fixed
  editor arguments (`--reuse-window --goto <abs>:line:column` or
  `--reuse-window <abs>`), no shell, and that the fallback error does not leak
  unrelated data. A compromised webview can trigger an editor/file-manager
  launch for a validated path inside a registered root; the frontend clipboard
  fallback runs only when both launches fail.
- `open_service_url` accepts a host and port and launches the OS default
  browser. Check that only loopback/unspecified/`localhost` hosts and nonzero
  ports are accepted, the URL is built as a fixed HTTP URL, and no shell or
  arbitrary URL is reachable.
- `start_project_script` and `restart_project_script` accept a task id from a
  freshly discovered catalog (the field remains `script`). Check that the task
  is revalidated server-side, programs/arguments are rebuilt from a fixed
  allow-list without shell interpolation, package-manager detection is bounded,
  Makefile/Composer parsing rejects unsafe names or duplicate/ambiguous targets,
  and process-tree termination covers descendants.

## Local IPC

The protocol is documented in `docs/protocol/ipc.md`. The transport is a Windows
named pipe or a Unix domain socket; there is no TCP listener.

| Method | Input | Controls |
| --- | --- | --- |
| `initialize` | token, protocol version, optional supported versions, client info | Must be the first frame; token compared in constant time; negotiates the requested version or the first mutually supported fallback, else returns `-32002` with `supportedVersions` and `requestedVersion`; returns capability discovery (`supportedMethods`, `rateLimit`); 15 s handshake timeout; failures use structured errors and close the connection. |
| `ping` | none | Requires an initialized connection. |
| `workspace/register` | workspace ID, path, optional IDE/language/framework | Registers a project path in the engine. The desktop command has its own canonicalization; check the IPC path too. |
| `workspace/unregister` | workspace ID | Removes project data. |
| `diagnostics/publish` | workspace ID, diagnostics | Stores IDE-provided diagnostics; request or notification. |
| `git/publish` | workspace ID, Git status | Stores IDE-provided Git state; request or notification. |
| `activity/publish` | workspace ID, activity | Stores IDE-provided activity; request or notification. |
| `project/get` | workspace ID | Reads a project snapshot. |
| `project/list` | none | Lists projects. |
| `dashboard/get` | none | Reads the dashboard. |
| `dependencies/get` | workspace ID | Reads supported root manifests and root-level lockfiles for a registered workspace; bounded, with no registry access or writes. |
| `dependencies/installed` | workspace ID | Runs the local npm-only installed-state metadata check under the canonical registered root with the same package/file/byte caps and symlink/reparse rejection as the desktop command; no network or writes; returns match, mismatch, missing, or unverified plus checked/skipped counts and truncation. |
| `ports/list` | none | Runs the shared listener collector (`netstat`/`tasklist` or `lsof`/`ss`) in a blocking task and returns raw sorted `ListeningPort[]`; no desktop managed-service annotations. |
| `environment/inspect` | workspace ID | Reads root-level manifests/version files, discovers runnable project tasks (package scripts with detected package manager, Cargo, Go, Make, Composer) without executing them, and runs fixed version probes on the engine host's ambient PATH; advisory only, no install, switch, or launch. |
| `environment/tools` | none | Runs the default fixed version probes only. |
| `api/get` | workspace ID | Reads the workspace's saved API collections, environment metadata, and bounded redacted request history; secret variables carry no value and credential-store entries are never read; unknown workspace returns `NOT_FOUND`; read-only, no request execution or mutations. |
| `database/get` | workspace ID | Reads the workspace's saved profile metadata (name, driver, password-free URL) and bounded query history with redacted errors and stored SQL text; never returns passwords, resolved URLs, or result rows; unknown workspace returns `NOT_FOUND`; no query execution, cancellation, export, or mutations. |
| `services/list` | none | Returns the desktop host's recorded in-memory managed-service metadata sorted by PID (PID, workspace ID, script carrying the validated task id, start time, running/orphaned state); empty list on the headless daemon; no output/exit history, no process reaping, no state refresh, no events. |

There is no security-scan IPC method. Source reads, scan execution, and scan
results stay off the IPC socket; connectors and other IPC peers cannot invoke a
scan or request source contents.

Relevant code:

- `crates/developaa-ipc/src/transport.rs` — endpoint binding, permissions.
- `crates/developaa-ipc/src/connection.rs` — framing and connection state.
- `crates/developaa-ipc/src/server.rs` — handshake, protocol negotiation, capability discovery, structured errors, rate limits, bounded write queue, method dispatch.
- `crates/developaa-ipc/src/client.rs` — reusable authenticated client for the read-only CLI; sends `supportedProtocolVersions`, preserves structured error data, skips notifications, and bounds waits.
- `crates/developaa-protocol/src/runtime.rs` — runtime handshake file and token.
- `crates/developaa-protocol/src/methods.rs` and `message.rs` — method/capability schemas, negotiated `initialize` shape, and structured error kinds/codes.
- `crates/developaa-core/src/server.rs` — method handlers.
- `crates/developaa-environment/src/environment.rs` and `ports.rs` — shared read-only environment and port inspection used by the desktop and IPC.
- `crates/developaa-api` and `crates/developaa-database` — shared saved-state models, validation, and redaction used by desktop, Core, and IPC `api/get` / `database/get`.
- `crates/developaa-protocol/src/types.rs` — shared managed-service snapshot types used by the desktop provider and `services/list`.
- `crates/developaa-daemon/src/bin/developaa.rs` — plugin lifecycle CLI, local `security scan` command (workspace resolution via IPC or local Core fallback, shared scanner/plugin orchestration), and read-only engine commands, including API/database redaction, services rendering, and local file-manager `open`.
- `crates/developaa-security` — shared security model, bounded file collection, built-in scanner, finding/rule validation, report assembly.
- `crates/developaa-plugins/src/security.rs` — security contribution/capability validation and scan-mode worker orchestration; `runner.rs`/`worker.rs` implement normal and scan worker modes and limits.
- `extensions/vscode/src/client.ts`, `runtime.ts`, and `runtime-info.ts` — connector side (protocol negotiation/capabilities, structured errors, rate-limit retry, bounded outbound buffer, reconnect/backoff).

Tests: `crates/developaa-ipc` transport/server/client tests,
`crates/developaa-common` protocol-version tests, `tests/ipc-smoke.mjs`,
`tests/cli-e2e.mjs`, `crates/developaa-daemon/tests/cli_populated_views.rs`,
`tests/connector-kit.mjs`, `tests/connector-conformance.mjs`, and
`tests/plugin-cli-e2e.mjs` (local `security scan` text/JSON, built-in plus
extension findings, source statuses, and scan audit).

Once initialized, each connection is additionally bounded by a per-connection
token bucket (default burst 80 requests, 40 per second): over-budget requests
receive `-32006` with `data.kind: "rate_limited"`, `data.retryable: true`,
`retryAfterMs`, `burst`, and `requestsPerSecond`, and 20 consecutive
rate-limited frames close the connection. Every connection has a 256-frame
outbound write queue with a 5-second enqueue timeout and 10-second per-frame
write timeout; a full queue or writer failure closes it. Errors during and after
the handshake carry `data.kind` and `data.retryable` plus error-specific fields
(for example `supportedVersions`/`requestedVersion` for `-32002`, `details` for
`-32602`, and `retryAfterMs` for `-32006`). The VS Code connector checks
capabilities before sending, retries at most two `rate_limited` requests after
a bounded `retryAfterMs` clamp, bounds its own buffered output at 8 MiB, and
reconnects with 2–10 s backoff after handshake rejection/timeout, heartbeat
failure, socket close, or an oversized frame.

## Task-oriented CLI

`developaa` has two command groups. Engine commands (`status`, `projects`,
`project`, `diagnostics`, `dependencies [--installed]`, `ports`, `environment`,
`api`, `database`, `services`, `open`, `doctor`) read the runtime handshake file,
connect only to the local IPC endpoint, negotiate a supported protocol version,
preserve structured error data, and call only the read-only methods listed above.
`api` and `database` resolve the workspace then call `api/get` / `database/get`;
the CLI defensively clears API secret variable values and re-redacts API history
URLs/errors and database history errors before output. `services` calls
`services/list` and is empty on a headless daemon. `open` is not an IPC action:
it resolves the workspace read-only, checks that the registered root is an
existing directory, and launches the platform file manager (`explorer.exe`,
`open`, or `xdg-open`) with one path argument, no shell, and null stdio. Engine
commands never print the runtime token, write engine data, or make network
requests. Workspace selectors resolve read-only against `project/list` by exact
ID, canonicalized path, or case-insensitive unique name; missing or ambiguous
selectors exit with code 3, unavailable `open` folders exit with code 1, and
engine/unreachable/handshake failures exit with code 4. `ports` reports raw
listeners without desktop managed-service annotations. Plugin subcommands remain
local plugin-store lifecycle operations and reject `--json`. Local
`security scan <workspace>` supports text and `--json` output; it resolves the
workspace over read-only IPC when an engine is reachable and otherwise falls
back to opening local Core storage to select it, then runs the shared bounded
local scan (built-in rules plus eligible active installed security extensions)
against the registered root using local plugin/trust stores. The scan itself is
local, not an IPC method, and its report/findings are printed rather than
persisted. `--runtime-file` or `DEVELOPAA_RUNTIME_FILE` selects a non-default
handshake path supplied by the local caller.

## Process and OS execution

- Environment probes: `inspect_environment` in the desktop and
  `environment/inspect` / `environment/tools` over IPC use the shared
  `developaa-environment` crate to run fixed commands with fixed arguments
  (`git --version`, `node --version`, etc.) and the ambient PATH, and to read
  root manifests for project task discovery without executing tasks. They never
  install, upgrade, switch, or launch a tool.
- Port inspection: the desktop `list_listening_ports` and IPC `ports/list` use
  the shared `developaa-environment` collector, which runs `netstat`/`tasklist`
  on Windows and `lsof`/`ss` on Unix-like systems, and collects a process-parent
  map. The desktop adds managed-service annotations for a tracked PID and its
  descendants (exact-PID fallback); the raw IPC result stays annotation-free.
  `open_service_url` launches the default browser only for a validated
  loopback/unspecified/`localhost` listener URL and nonzero port, without a
  shell.
- Task-oriented CLI: engine commands run no local commands themselves except
  `open`, which spawns the platform file manager with one validated directory
  path and no shell after read-only IPC resolution; other engine commands ask the
  authenticated engine to run only the documented read-only metadata, version
  probe, installed-state, port, API/database state, or service-snapshot methods.
  Plugin subcommands keep their existing local lifecycle behavior. Local
  `security scan` reads bounded project files and runs the shared scanner; when
  an engine is unreachable it opens Core storage only to resolve the workspace
  and does not write engine data, and it launches plugin workers only for
  eligible granted security extensions.
- Git: registration and refresh run the developer's `git` executable with fixed
  status arguments in the project root. `read_project_diff` runs fixed read-only
  `git diff --cached`, `git diff`, and untracked `git diff --no-index` arguments
  for one validated path, without a shell, with 256 KiB per-section and
  15-second bounds; it never stages, commits, checks out, or rewrites history.
- Project tasks: `start_project_script` and `restart_project_script` run a task
  revalidated against a freshly discovered catalog. Package scripts use the
  detected package manager (`npm run`, `pnpm run`, `yarn run`, `bun run`) and
  native adapters use fixed Cargo/Go/Make/Composer argument lists; this is
  arbitrary project code by design. No shell interpolation is used, and one
  managed process per project task is enforced in the backend.
- Editor and file-manager handoff: `open_project_location` validates a relative
  path inside a registered root and launches a detected VS Code-family CLI with
  fixed arguments (`--reuse-window --goto <abs>:line:column` when a line is
  present, `--reuse-window <abs>` otherwise), falling back to the OS file
  manager. No shell is used; if both launches fail the frontend copies the
  absolute location to the clipboard.
- Container listing: `list_containers` runs only `docker ps --last 100
  --format <fixed template>`, with no shell and fixed arguments. It is read-only,
  never modifies containers or runs `exec`/`logs`/Compose, and keeps results in
  memory. It contacts whichever daemon/context the installed Docker CLI is
  configured to use, which may be remote.
- Container lifecycle controls: `control_container` accepts only `start`,
  `stop`, or `restart` and a validated 12–64-character hex container ID, then
  runs fixed `docker start <id>`, `docker stop --time 10 <id>`, or `docker
  restart --time 10 <id>` with no shell, a 20-second timeout, and bounded output.
  It never reads logs, runs `exec`/`rm`/Compose, or persists results, and
  contacts the configured Docker daemon/context, which may be remote.
- Process termination: `stop_project_script`, `restart_project_script`,
  project removal, and app shutdown terminate the managed process tree on
  Windows and the process group on Unix-like systems. Restart re-discovers and
  re-validates the task before stopping the old process.

Relevant code: `apps/desktop/src-tauri/src/lib.rs`,
`apps/desktop/src-tauri/src/service_runner.rs`,
`apps/desktop/src-tauri/src/connector.rs`,
`apps/desktop/src-tauri/src/health_probe.rs`,
`apps/desktop/src-tauri/src/containers.rs`, `crates/developaa-git`,
`crates/developaa-environment`, `crates/developaa-core`.

## Plugin host

- Package validation: `crates/developaa-plugins/src/lib.rs`.
- Runtime and limits: `crates/developaa-plugins/src/runtime.rs`.
- Security contribution, capabilities, and scan orchestration:
  `crates/developaa-plugins/src/security.rs`; worker modes/limits in
  `crates/developaa-plugins/src/runner.rs` and `worker.rs`.
- Scanner/collection/report model: `crates/developaa-security/src/lib.rs`.
- Signing: `crates/developaa-plugins/src/signing.rs`.
- Local publisher trust: `crates/developaa-plugins/src/trust.rs`.
- Audit log: `crates/developaa-plugins/src/audit.rs`.
- CLI: `crates/developaa-daemon/src/bin/developaa.rs`.
- Internal plugins: `plugins/` (`workspace-overview`, `git-hygiene`,
  `security-xss`).

Tests: `crates/developaa-security` unit tests (collection limits, built-in
rules, validation bounds, report assembly), `crates/developaa-plugins` unit
tests (including invalid request and response shapes, Git response
sanitization, host-call quota, host-handler timeout and panic cases, security
capability/contribution validation, and publisher trust root/rotation/revocation
validation) plus `tests/security_worker.rs` (scan worker limits, listed-file
reads, finding validation, tampered findings/escapes, audit contents),
`tests/plugin-schema-smoke.mjs`, `tests/plugin-cli-e2e.mjs`,
`scripts/build-internal-plugins.mjs`.

Capability request and response schemas are defined in
`schemas/plugins/capability-v1.schema.json` under `$defs.hostCallPayloads` and
`$defs.hostCallResponses`. Requests are validated before host-handler dispatch,
and successful handler responses are size-checked and schema-validated before
returning to the guest. `git_status_payload` in
`crates/developaa-plugins/src/lib.rs` constructs documented `git.status.read`
responses directly from project summaries and excludes `changedFileDetails`,
`recentCommits`, and other project fields.

## Storage

- Sled database: `crates/developaa-storage/src/storage.rs`. Workspace `api`
  records hold collections, environment metadata, and redacted history only;
  workspace `database` records hold connection profile metadata without
  passwords (including SQLite local file paths) and bounded query history.
- Migrations and backup: `crates/developaa-storage/src/migration.rs`.
- API secrets: OS credential store via the `keyring` crate, service
  `developaa.api`; account scope is workspace, environment, and variable.
- Database profiles: OS credential store via the `keyring` crate, service
  `developaa.database`; account scope is workspace and profile for PostgreSQL
  and MySQL. SQLite profiles have no password and never access the credential
  store. Stale entries are removed when profiles or workspaces disappear or a
  profile switches to SQLite.
- Data location: platform data directory; logs are under `logs/`, opt-in
  persisted service logs under `service-logs/` (default off, hex-named
  per-workspace JSONL files, redacted before writing, compacted at twice the
  500-line / 256 KiB retention limit, excluded from application log export),
  plugins under `plugins/`, and the separate local publisher trust store at
  `publisher-trust.json` next to the default plugin store (no private keys; not
  signed as a whole).
- The database and persisted service logs are not encrypted at rest (accepted
  risk). API exports contain collections and environment metadata only, and
  database result exports contain only columns, rows, and the truncation flag;
  neither includes secret values or history/connection metadata.

Tests: `crates/developaa-storage` migration and preservation tests.

## Release pipeline

- `.github/workflows/ci.yml` — tests, package builds, install smoke, dependency
  audit, required status.
- `.github/workflows/preview-release.yml` — unsigned Windows/Linux preview,
  asset flattening, checksums, attestation, draft prerelease.
- `.github/workflows/release.yml` — signed draft release; fails closed without
  signing secrets.
- `scripts/create-release-checksums.mjs` — rejects nested or duplicate asset
  names before writing `SHA256SUMS`.
- `scripts/verify-release-version.mjs` — version alignment gate.
- `scripts/generate-third-party-notices.mjs` — license inventory.

## Network and remote content

- HTTP inspector: `send_api_request` in the desktop crate (workspace-scoped API
  collections, environments, and keyring secrets).
- Explicit HTTP health probe: `probe_service_http` in the desktop crate sends
  one GET to a validated user-entered `http`/`https` URL (no credentials, no
  redirects, 5-second timeout, 64 KiB discarded body bound) and returns only
  status and timing metadata.
- Database inspector: `inspect_database_schema`, `run_database_query`,
  `cancel_database_query`, and `export_database_result` in the desktop crate
  (workspace-scoped PostgreSQL/MySQL profiles with keyring passwords, and local
  read-only SQLite files).
- Dependency registry check: `check_dependency_updates` in the desktop crate
  uses fixed npm, crates.io, PyPI, and Packagist endpoints with direct package
  names only.
- Dependency advisory check: `check_dependency_advisories` in the desktop crate
  uses fixed OSV.dev endpoints with package names, versions, and ecosystems of
  registry-identified entries.
- The local npm installed-state check (`check_dependency_installed_state` and
  IPC `dependencies/installed`) reads bounded `node_modules` metadata only and
  is not a network action.
- Security scan (`scan_project_security` and local CLI `security scan`): reads
  bounded local project text files and passes only the bounded scan file list and
  listed-file reads to eligible security-extension scan workers; no network
  access and no persistence of findings/evidence.
- Task-oriented CLI: no network access; engine commands use only the read-only
  local IPC methods above, `open` only launches the local file manager, and
  `security scan` performs a local bounded source scan after workspace
  resolution (IPC or local Core fallback).
- No telemetry endpoint, account system, or upload path.
- The desktop loads local bundled assets only; the development server is
  confined to `devCsp`.

## Out of scope for this inventory

- the unimplemented auto-updater and marketplace;
- macOS signing/notarization;
- third-party services the developer explicitly contacts;
- attacks that require the user's OS account.
