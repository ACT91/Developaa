# Security and privacy

Developaa is a local-only tool. There is no account, no telemetry endpoint, and
no code path that uploads workspace data. Its implemented data paths are:

1. **IDE metadata collection.** The VS Code connector sends project metadata to
   the local engine over an authenticated local socket. It never sends source
   contents.
2. **Desktop source viewing.** The read-only Monaco viewer reads one local source
   file on demand. The file must be inside a registered project root, and its
   contents are never persisted or uploaded.
3. **Desktop tool actions.** Environment probes, npm script launch, HTTP
   requests, PostgreSQL queries, and the pattern-based security scan run only
   when the developer explicitly invokes them. Their results are session-scoped,
   with the exceptions described below.

The distinction matters. The extension is not a source collector, and the
desktop viewer and local tools are not protocol features available to IDE
connectors.

## What the VS Code extension collects

The connector and the core exchange metadata only:

| Category | Fields |
| --- | --- |
| Diagnostics | file path, severity, message, rule code, source, line, column |
| Git | repository flag, branch, upstream, ahead/behind, staged/modified/untracked/deleted/renamed counts, changed file paths |
| Workspace | root path, project name, detected language and framework, package manager, IDE name/version, timestamps |
| Activity | active file path, language identifier, timestamp |

Diagnostic messages can contain fragments of code chosen by the compiler or
linter, but the connector never sends file contents or full source buffers.

## What the extension never collects

- Source file contents or diffs
- Terminal history, commands, or output
- `.env` files, secrets, tokens, certificates, or credentials
- Clipboard, browser history, or screen contents
- Keystrokes or telemetry

The connector does not walk the source tree. It listens to VS Code diagnostic
events and shells out to `git status`. It has no API for reading source buffers
and does not receive source text from the desktop viewer.

## Desktop read-only source viewer

The desktop includes a read-only Monaco source viewer. The only path that reads
source contents is the scoped `read_project_source` Tauri command. The command
is not exposed over JSON-RPC and is not available to the VS Code extension or
any other connector.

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
webview, a compromised same-user process, or a malicious local plugin. There is
no plugin system today.

## Desktop local tools

These workflows are separate from IDE metadata collection. Each starts from an
explicit action in the desktop UI and runs on the local machine.

### Environment inspection

For a selected registered workspace, the desktop reads recognised manifest
files and `package.json` scripts to report declared tooling. It also executes
fixed version probes for Git, Node.js, npm, Python, Rust, and Docker. It does not
read `.env` files or credentials, and it does not install or switch runtimes.
Probe results are held in the desktop session and are not persisted.

### Service management

Only scripts declared in the selected project's `package.json` can be launched.
Starting a script executes project-defined code with the developer's operating
system privileges, exactly as running the same npm command in a terminal would.
It is not sandboxed.

Managed process metadata and captured stdout/stderr are held in memory for the
current desktop session. They are not written to the engine store or to log
files. Stopping a managed process terminates its process tree on Windows and the
child process on other platforms. Containers and arbitrary shell commands are
outside this boundary.

### API inspector

The local engine sends the submitted HTTP or HTTPS request directly. There is no
proxy service and no upload path, but the target receives whatever URL, headers,
and body the developer enters. A request can reach a local or private network
address; Developaa does not impose a URL allowlist. Request and response data are
displayed in memory and are not persisted. Saved collections and environment
profiles are not implemented.

### PostgreSQL inspector

The developer supplies a connection URL. It is kept in the desktop view for the
current session and is not persisted by Developaa. The connection is opened in a
read-only transaction; queries are limited to `SELECT`, `WITH`, and `EXPLAIN`,
with a statement timeout and bounded rows. Result data is displayed in memory
and is not written to the engine store. PostgreSQL is the only supported driver.

### Security inspection

The scan reads bounded text files under a registered project root, looking for
private key blocks, likely credential assignments, cloud credential markers, and
disabled TLS verification. It returns rule, file, line, and a description, never
the matched value. Results are capped and remain in the desktop session; they are
not persisted. The scanner is pattern-based and does not query a vulnerability
database or generate an SBOM.

## Plugin boundary (planned)

No third-party extension runs inside the desktop today. The Extensions view
reports live connector and capability state; it has no downloadable catalog,
install control, permission prompt, or execution path.

The planned extension platform would add a **Plugin Host** between extension
code and the core. Under that design:

- plugins do not receive raw Tauri commands, arbitrary filesystem paths,
  credentials, environment variables, or the local IPC token;
- WASM/Wasmtime is the default sandbox, with trusted native plugins in a
  separate process;
- network access, process execution, credential use, and mutation operations
  each require a separate explicit permission;
- high-risk permissions are shown at install and re-approved when widened by an
  update;
- packages are signed and integrity-checked, and the host enforces API
  compatibility and resource limits;
- installs, permission grants, capability calls, failures, updates, and
  uninstalls are recorded in a local audit log;
- disable, rollback, and uninstall remain available to the developer;
- the plugin host cannot call the desktop's scoped `read_project_source`
  command, and a future source-reading capability would need its own boundary;
- marketplace listing review and publisher verification precede public
  distribution.

None of these controls is implemented. The current threat model does not include
malicious plugins, and the proposed sandbox must not be described as a security
guarantee. See
[the extension platform architecture](../architecture/plugins.md) for the full
design and open questions.

## Transport security

- Windows named pipe `\\.\pipe\developaa`; Unix domain socket with `0600`
  permissions in the runtime directory.
- No TCP port is opened.
- A random 256-bit-equivalent token is written to `runtime.json` for the current
  user and required during the `initialize` handshake.
- On Unix, `runtime.json` is written with mode `0600`.
- Frames are capped at 8 MiB; connections are capped at 32; handshakes time out
  after 15 seconds.

The JSON-RPC surface is for IDE connectors. It does not expose file reads,
command execution, or arbitrary methods. The method table is documented in
[docs/protocol/ipc.md](../protocol/ipc.md). The desktop's `read_project_source`
command is a separate Tauri command and is not part of that protocol.

### Threat model and limits

The token protects against accidental cross-user or casual local access. It is
**not** a sandbox: any process running as the same user can read `runtime.json`
and connect, just as it can read the Sled database. Developaa is not designed to
defend a machine against a compromised local account.

The desktop tools add explicit local surfaces: file reads (source viewer and
security scan), process execution (npm scripts), and outbound connections (API
and PostgreSQL). Their containment, read-only, script allowlist, and
session-scoped storage rules are the relevant controls. A compromised desktop
webview could invoke the registered Tauri commands, so validation must be
enforced in Rust rather than relying on the React UI. The CSP limits remote
content but is not a substitute for command-level validation.

Starting a project script is equivalent to running that project's code. The
developer should treat the project as trusted before launching a service. The
API inspector can address any HTTP target reachable from the machine, including
private network services; this is intentional for local development and is not
an SSRF protection layer.

There is no encryption at rest and no process sandbox. See the limitations
below.

## Data at rest

- Location: `%LOCALAPPDATA%\Developaa` (Windows) or
  `$XDG_DATA_HOME/developaa` / `~/.local/share/developaa` (Unix).
- Store: Sled, keyed by workspace ID and record kind. SQLite is a planned
  evolution, not a current dependency.
- Contents: project metadata, normalized diagnostics, last git status, last
  activity, and the runtime handshake while the core is running.
- Source-viewer contents are not stored in the database or in Developaa logs.
- Workspace removal deletes all records for that workspace. Uninstalling the
  app does not automatically delete the data directory; remove it manually to
  erase history.
- No encryption at rest. Rely on OS full-disk encryption for physical threat
  models.
- The local token and local transport do not provide confidentiality against a
  same-user process that can read the data directory.

## IDE trust

The VS Code extension declares limited support for untrusted workspaces and only
activates where workspace trust is granted, because it reads project metadata and
git state. The desktop source viewer is a separate desktop action and is not
triggered by the extension.

## Configuration controls

Each signal can be disabled independently:

- `developaa.enabled`
- `developaa.captureDiagnostics`
- `developaa.captureGit`
- `developaa.captureActivity`
- `developaa.maxDiagnostics`
- `developaa.runtimeFile` for non-standard installations

There is no background source collection to disable. The desktop viewer reads a
file only when invoked, and the deny list and containment checks apply to every
request.

## Desktop security

The Tauri webview is served from bundled assets with a restrictive CSP. The
React app does not load remote scripts, frames, fonts, or source-viewer assets
from a CDN. Inter, JetBrains Mono, icons, and Monaco are bundled with the
frontend. Monaco is loaded only when a source preview is opened.

The desktop command surface is deliberately bounded:

- `get_dashboard`, `get_project`, `get_runtime_status` — read-only snapshots;
- `register_project` — adds a selected directory to the local registry;
- `read_project_source` — one scoped, read-only file for the viewer;
- `inspect_environment` — version probes and manifest metadata for a registered
  workspace;
- `start_project_script`, `stop_project_script`, `list_managed_services` — npm
  script lifecycle and metadata;
- `send_http_request` — one explicit HTTP/HTTPS request;
- `inspect_postgres` — one read-only PostgreSQL query;
- `scan_project_security` — bounded local pattern scan.

No command provides a general file browser, arbitrary shell execution, or
unrestricted process control. `read_project_source` enforces the
registered-root, containment, deny-list, and size/UTF-8/binary checks described
above. The Tauri capability file grants only the default core permissions; the
custom commands are registered by the desktop shell.

The source viewer is part of the current desktop. Any change to the viewer must
preserve this boundary; documentation must not describe it as a general-purpose
editor or a source-analysis feature.

## Reporting

If you find a security issue, avoid opening a public issue with exploit
details. Contact the maintainers privately and include reproduction steps and
affected versions.
