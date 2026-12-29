# External security review packet

| Field | Value |
| --- | --- |
| Project | Developaa `0.1.0` |
| Repository | <https://github.com/ACT91/Developaa> |
| Packet prepared | 2026-12-14 |
| Review status | **Not completed** |
| Independent report | None |
| Maintainer | `@ACT91` |
| Funding | Unfunded; free or sponsored review only |

This packet exists so an independent reviewer can start without reverse
engineering the project or negotiating scope. It is also the checklist the
maintainer will use to record the review when one is completed.

An AI-only scan, a dependency audit, or a maintainer self-review does **not**
satisfy the independent-review gate. Those activities are recorded separately.

## Why this review is needed

The hardening roadmap in the [product direction](../../product/vision.md)
requires an independent security review before Developaa can call its release
baseline complete. The current [review record](../review.md) is a maintainer
self-review. The project is a local-first desktop application that reads project
files, runs discovered project tasks, opens validated locations in an editor CLI
or file manager, opens local network connections, inspects
PostgreSQL, MySQL, and SQLite databases, and hosts local WebAssembly plugins, so
the review should focus on boundary crossings rather than generic web-application
checklists.

## Scope

In scope:

- the Tauri 2 desktop shell and its Rust command surface;
- the embedded Rust engine, local storage, and local IPC server;
- the read-only task-oriented CLI (`developaa` engine commands, including
  read-only API/database view and service snapshot rendering and local
  file-manager `open`), its local IPC client, workspace selector resolution, JSON
  output, and exit codes, plus the shared read-only `developaa-environment`
  environment/port provider;
- the VS Code connector and its JSON-RPC client, including protocol version
  negotiation, capability checks, structured error handling, rate-limit retry,
  bounded buffering, and reconnect behavior, plus the local connector
  conformance kit;
- the source viewer, bounded read-only Git diff preview, editor/file-manager
  location handoff with clipboard fallback, security scanner, dependency
  inventory, explicit local npm
  installed-state metadata check, environment probes and project task
  discovery, explicit
  npm/crates.io/PyPI/Packagist latest-release and OSV.dev dependency lookups,
  port inspection with managed-process-tree attribution and validated loopback
  open-in-browser, HTTP inspector, API collections/environments/history and API
  and database OS credential-store secret handling, the read-only PostgreSQL,
  MySQL, and SQLite database inspector, and import/export boundaries;
- managed project-task launch (package-manager scripts and native Cargo/Go/Make/
  Composer adapters validated against a fresh catalog with fixed arguments and
  no shell) and process-tree termination;
- application-log, plugin-audit, dependency-SBOM, API metadata, and database
  result export;
- local plugin package validation, signing, local signer pinning, explicit
  local publisher trust roots/rotation/revocation import and evaluation,
  capability grants, request/response schema validation, and the Wasmtime host;
- the release workflows, checksum generation, artifact flattening, and build
  provenance;
- dependency and supply-chain risks in shipped components.

Out of scope:

- attacks that require control of the user's operating-system account; that
  account is the documented trust boundary;
- a compromised webview that only invokes commands the UI can already invoke,
  unless the finding crosses an additional boundary;
- a compromised local database, IDE, or project that the developer has already
  chosen to trust;
- the intentional ability to send HTTP requests to localhost and private
  networks;
- running project tasks, which is equivalent to running project code in a
  terminal;
- the unimplemented auto-updater and marketplace;
- macOS signing and notarization, which require a paid Apple Developer Program
  membership and are deferred.

## What counts as an independent review

A reviewer or team must:

1. have no involvement in writing the reviewed code;
2. disclose any employment, funding, or personal relationship that could affect
   independence;
3. produce a written report with a finding ID, severity, affected code, impact,
   prerequisites, and reproduction steps for each issue;
4. distinguish confirmed findings from speculative concerns;
5. make a reasonable attempt to retest fixes, or state that retesting was not
   performed.

The report can be private. A public summary is published only with the
reviewer's consent. Credit is offered by default.

## System overview

Developaa has five trust zones:

1. **Rust host.** The Tauri shell, engine, storage, IPC server, process manager,
   and plugin host. This code is trusted, but it parses untrusted input.
2. **Webview.** The React UI and Monaco viewer. It is less trusted than the Rust
   host because a dependency or content bug could run script there. Rust
   commands must enforce their own validation.
3. **Local IPC peers.** The VS Code connector, the read-only task-oriented CLI,
   and local IPC clients authenticate with a per-run token stored in a user-only
   runtime file.
4. **Project and plugin content.** Source files, manifests, project task
   definitions (`package.json` scripts, `Cargo.toml`, `go.mod`, `Makefile`,
   `composer.json`), and `.dap` plugin packages. Project content is untrusted
   until the developer acts on it; project tasks are explicitly trusted when
   launched. Plugin guests are untrusted WASM.
5. **Network peers.** HTTP servers and PostgreSQL and MySQL servers. Responses,
   rows, and errors are untrusted input. Local SQLite database files are
   untrusted local input opened read-only.

The detailed threat model is in [threat-model.md](threat-model.md). The
entry-point inventory is in [attack-surface.md](attack-surface.md).

## Build and test

Requirements: Rust 1.97+, Node.js 20+, npm 10+, and the Tauri platform
prerequisites. The hosted CI matrix runs on Windows, macOS, and Ubuntu.

From the repository root:

```sh
# Rust engine, protocol, storage, IPC, and plugin host
cargo test --workspace --locked

# Desktop shell (separate Cargo workspace)
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --locked

# Desktop frontend and VS Code connector
npm ci --prefix apps/desktop
npm run build --prefix apps/desktop
npm ci --prefix extensions/vscode
npm run compile --prefix extensions/vscode

# End-to-end local checks
cargo build -p developaa-daemon --locked
node tests/ipc-smoke.mjs
node tests/cli-e2e.mjs
node scripts/build-internal-plugins.mjs
node tests/plugin-cli-e2e.mjs
```

Linux desktop prerequisites:

```sh
sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev librsvg2-dev libayatana-appindicator3-dev iproute2 lsof
```

The release build is not required for a source review. If a packaged build is
needed, `npm run tauri:build --prefix apps/desktop` produces the platform
bundle after the prerequisites are installed.

The [Anthropic OSS Scanner](https://github.com/anthropics/oss-scanner) build is
described by the Dockerfile in `.oss-scanner/Dockerfile`. It builds both Rust
workspaces, both npm projects, and runs the test suites without network access
after dependency fetching.

## Review focus

Ranked by expected risk:

1. **Webview-to-Rust boundary.** Can a compromised or buggy webview invoke a
   command with a path, URL, query, task id, plugin package, or export
   destination that crosses a boundary? The Tauri command surface is listed in
   [attack-surface.md](attack-surface.md). For `build_workspace_index`
   (Metadata Search), check
   that indexing stays bounded, local, in-memory, and metadata-only with no
   source file reads or network access, reports truncation and failures, and is
   labeled as not full-text source search.
2. **File access and export writes.** `read_project_source`, `read_project_diff`,
   and `open_project_location` must stay inside a registered root and reject
   sensitive files; diff collection and open-location use fixed arguments
   without a shell, and open-location only falls back to the OS file manager or
   clipboard copy of the absolute location. `check_dependency_installed_state`
   must read only `package.json` metadata under the registered root's
   `node_modules` without following symlinks or reparse points, stay within the
   package/file/byte caps, and perform no network access or writes. `export_logs`,
   `export_plugin_audit`, `export_dependency_sbom`, `export_api_workspace`, and
   `export_database_result` must not overwrite existing files or write inside
   application data; `import_api_workspace` reads a bounded 32 MB import file.
   Check symlink/reparse behavior and time-of-check versus time-of-use.
3. **Command and process execution.** `start_project_script` and
   `restart_project_script` accept only a task id from a freshly discovered
   project catalog (package scripts through the detected npm/pnpm/Yarn/Bun
   manager, plus Cargo, Go, validated Make, and validated Composer adapters);
   check task revalidation, fixed-argument construction without shell
   interpolation, Makefile/Composer parsing bounds, process-tree termination on
   stop/project removal/app exit, port attribution to descendants with exact-PID
   fallback, `open_service_url` loopback-only validation, and output handling.
   `list_containers` accepts no input; check that its `docker ps` arguments stay
   fixed with no shell, timeout/output bounds hold, listing stays separate from
   lifecycle actions, and Compose attribution requires an exact canonicalized
   working-directory match. `control_container` must accept only
   `start`/`stop`/`restart` plus a 12–64-character hex container ID, run fixed
   Docker CLI arguments without a shell, enforce the 20-second timeout and
   output bounds, never read logs or run `exec`/`rm`/Compose, and remember UI
   confirmation is not enforced in Rust and the configured Docker
   daemon/context may be remote.
4. **HTTP, API secrets, database, registry, and advisory lookups.** Check URL
   and header validation, type restriction, redirects, response limits, template
   and authentication-helper handling, header and URL redaction, history and
   export boundaries, API and database credential-store account scoping and
   cleanup, profile URL validation across PostgreSQL, MySQL, and SQLite
   (including SQLite path and read-only opening rules), import bounds and merge
   behavior, read-only enforcement, keyword and single-statement gates,
   timeouts, explicit cancellation scope and permissions for
   `pg_cancel_backend`, `KILL QUERY`, and SQLite interrupts, and error leakage.
   SSRF is an accepted local-tool behavior, but a bypass of the documented
   limits is not. For the explicit HTTP health probe (`probe_service_http`),
   check URL validation (HTTP/HTTPS only, host required, 2,048-character cap,
   embedded credentials rejected), GET-only behavior, disabled redirects,
   5-second total and 3-second connect timeouts, the 64 KiB discarded body-read
   bound, generic errors that omit the URL and query, and that response headers
   and bodies are not returned, persisted, or logged; probes can reach
   localhost, private networks, and remote hosts, and no separate confirmation
   is enforced in Rust. For the npm/crates.io/PyPI/Packagist latest-release
   check, check the fixed endpoints, package-name validation and encoding,
   redirect policy, direct-only selection, query and response caps, time budget,
   and that only package names leave the machine; the UI confirmation is not
   enforced in Rust. For the
   OSV.dev advisory check, check the fixed endpoints, query and detail caps, and
   that no paths or file contents leave the machine; the UI confirmation is not
   enforced in Rust.
5. **Local IPC and task-oriented CLI.** Check token generation, constant-time
   comparison, handshake ordering, framing limits, connection limits, runtime-file
   permissions, and Windows ACL handling. For the CLI, check that engine commands
   use only the documented read-only methods, skip notifications safely while
   waiting for matching response IDs, bound connect/handshake/request waits, never
   print or log the runtime token, resolve workspace selectors read-only, make no
   network requests or engine writes, and do not expose desktop-only
   managed-service port annotations; check that `api/get`/`database/get` never
   return secret values or passwords, CLI output clears API secret values and
   re-redacts history URLs/errors, `services/list` is empty on a headless daemon
   and never reaps or streams output (`script` carries the validated task id),
   `environment/inspect` only discovers task metadata without executing tasks,
   and `open` only launches the OS file
   manager for an existing registered directory without a shell; plugin
   subcommands must keep their existing local lifecycle behavior and reject
   `--json`.
6. **Plugin host.** Check package/manifest validation, hash coverage, signature
   verification, local signer pinning and explicit replacement, the separate
   local publisher trust store (explicit roots, offline rotation/revocation
   record verification, fail-closed parsing, and install vs execution policy),
   capability routing and request/response schema validation, Git response
   sanitization, fuel/memory/time/output limits, host handler behavior, and
   whether a guest can reach ambient capabilities.
7. **Log and audit redaction.** Check whether source contents, credentials,
   database rows, HTTP bodies, or unredacted service output can reach
   application logs or exports, and whether opt-in persisted service logs can
   write without opt-in, bypass redaction/retention, escape `service-logs/`, or
   mix into application log export.
8. **Release integrity.** Check whether unsigned or signed artifacts can be
   published from an unintended ref, whether checksums and attestations bind to
   the actual assets, and whether the workflow fails closed.
9. **Dependencies and build.** Check lockfiles, advisory exceptions, action
   pinning, and whether a compromised dependency can reach a trust boundary.

## Known accepted risks

The following are documented in [the review record](../review.md) and are not
treated as new findings unless the reviewer can show a boundary crossing:

- a same-user process can read the IPC token and the Sled database;
- Sled data is not encrypted at rest; it contains API collections, non-secret
  environment variables, environment metadata, and redacted history, while API
  secret values are kept in the operating system credential store;
- opt-in persisted service logs are stored unencrypted in local app data, can
  contain non-credential process output such as project paths, and remain until
  cleared or the project is removed;
- API secret protection depends on the operating system credential store; a
  same-user process may be able to access stored secrets;
- a compromised webview can invoke the API secret commands to overwrite or delete
  credential-store entries for declared variables, and can aim API requests at
  arbitrary reachable HTTP/HTTPS targets;
- the HTTP inspector and explicit HTTP health probes can reach localhost,
  private networks, and remote hosts; a probe is one GET that may cause side
  effects on a non-idempotent endpoint and can be invoked by a compromised
  webview without UI confirmation;
- a compromised webview can invoke the fixed npm/crates.io/PyPI/Packagist
  latest-release check without the UI confirmation step, sending only direct
  registry-identified package names within the documented bounds, and the
  results are third-party registry state rather than installed-state or
  declared-range verification;
- a compromised webview can invoke the fixed OSV.dev advisory lookup without the
  UI confirmation step, sending registry package names, versions, and
  ecosystems only;
- local npm installed-state results can be stale, missing, or unverified because
  the check covers only direct registry-identified npm entries resolved in
  `package-lock.json`, `pnpm-lock.yaml`, or `yarn.lock` under `node_modules`
  within the registered root; Cargo, Python, and Composer installed state,
  hoisted workspace or pnpm symlink layouts, Yarn Plug'n'Play, declared-range
  compatibility, advisories, and fixes are not checked;
- project tasks run with the developer's privileges and are not sandboxed;
- container inspection and confirmed lifecycle controls contact the Docker
  daemon/context configured in the developer's Docker CLI (which may be remote)
  and display daemon-provided container fields and Compose labels as untrusted
  text, with project attribution limited to an exact canonicalized Compose
  working-directory match; a compromised webview can invoke `control_container`
  without UI confirmation, but only for a valid hex ID and fixed
  start/stop/restart action, and Docker's own authorization is the real
  boundary;
- `style-src 'unsafe-inline'` remains in the CSP;
- plugin invocations run in a re-executed same-user worker process, not an OS
  sandbox; the per-call host-handler deadline bounds guest waiting, the host
  caps capability calls at 64 per invocation by default, and the parent kills
  and waits for the worker at a 30-second default hard deadline, but a
  timed-out handler may continue detached on its worker thread until the worker
  exits or is killed, and the worker has the same filesystem and network
  reachability as the host;
- no signed Windows or macOS release exists yet.

Accepted risks are still useful review targets: if one can be turned into a
higher-impact issue than documented, report it.

## Reporting

Use GitHub private vulnerability reporting:

<https://github.com/ACT91/Developaa/security/advisories/new>

For a review engagement, contact `@ACT91` through GitHub to agree on a private
channel before sharing a report. Do not put vulnerability details in a public
issue.

Please include the finding ID, severity, affected file and line, prerequisites,
reproduction, impact, and any suggested fix. The maintainer will record each
finding in [the review record](../review.md), fix or explicitly accept it, and
ask the reviewer to retest where practical.

## Logistics

- **Compensation:** none. This is an unfunded project. The review must be free,
  volunteer, or sponsored by an open-source audit program.
- **Estimated effort:** a focused review of the highest-risk paths is roughly
  2–5 reviewer-days. A full review of every command and plugin path is larger.
- **Access:** the repository is public; no test account is needed. The reviewer
  can build from source or use the unsigned preview.
- **Data:** use disposable projects and test databases. Do not test against
  third-party systems.
- **Credit:** offered by default, including a link to the reviewer's site or
  profile if desired.
- **Disclosure:** coordinate with the maintainer. No fixed 90-day deadline is
  imposed; the goal is a fix or mitigation before publication.

## Completion criteria

The independent-review gate is complete only when:

1. a written report from an independent reviewer exists;
2. every finding is fixed, explicitly accepted with a rationale, or shown to be
   out of scope;
3. fixes are retested or the lack of retesting is recorded;
4. the review record names the reviewer or team, the date, the scope, and the
   report location (or states that the report is private);
5. a public summary is published if the reviewer consents.

Until then, the status remains **not completed**, and the roadmap keeps the gate
open.

## Current outreach

| Route | Status | Notes |
| --- | --- | --- |
| Anthropic OSS Scanner | Submitted 2026-12-15 | [PR #1757](https://github.com/anthropics/oss-scanner/pull/1757); CLA signed 2026-12-15, awaiting maintainer review; free, model-generated reports, not a human review and not a substitute for this gate |
| Striga open-source audit | Submitted 2026-12-15 | [Request text](striga-request.md); free audit for qualifying OSS projects, awaiting a response, acceptance is discretionary |
| OSTIF | Not applied | Funded audits target widely used or critical projects; Developaa is too early |
| Volunteer reviewer | Sought | Contact `@ACT91` if you can perform an independent review |

This table is updated when a route is actually submitted or accepted. "Prepared"
does not mean "in progress" or "completed".
