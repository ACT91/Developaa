# Developaa

Developaa is a local-first developer workspace for inspecting project state and
using common development tools from one desktop application. It uses a Rust
engine, a Tauri 2 desktop shell, and authenticated metadata connectors for
VS Code, JetBrains, and Neovim.

It operates on real local projects. There are no sample workspaces, fabricated
results, accounts, telemetry endpoints, or background uploads.

## Start the desktop

Requirements: Rust 1.97+, Node.js 20+, npm 10+, and the platform prerequisites
for Tauri.

```sh
(cd extensions/vscode && npm ci)
cd apps/desktop
npm ci
npm run tauri:dev
```

The desktop `dev`, `build`, and `tauri:build` scripts compile
`extensions/vscode` and bundle a deterministic VS Code-family VSIX plus a
`connector.json` descriptor under `apps/desktop/src-tauri/connector/`. Run
`npm ci` in `extensions/vscode` first; packaging fails with a clear message if
the extension's local TypeScript compiler is missing. To generate the package
directly, run `node scripts/package-vscode-extension.mjs`.

In onboarding and Extensions, Developaa detects VS Code-family CLIs (`code`,
`code-insiders`, `cursor`, `codium`, `windsurf`, and `code-oss`), installs the
bundled VSIX using a fixed argument list, and shows which editor is installed,
connected, and publishing diagnostics. If no supported CLI exists, it shows the
bundled VSIX path and manual "Install from VSIX..." steps instead of a dead
command. JetBrains and Neovim connectors remain build-from-source only with no
in-app installer. The flow was exercised through the real desktop UI on a fresh
data directory on Windows with a real VS Code CLI/extension; the published
`v0.1.0-preview.1` installers predate bundled connector packaging, and
clean-machine verification plus a fresh preview build are still pending. Until
a connector publishes diagnostics, workspaces show `Not collected` coverage and
no health score.

## Headless engine

```sh
cargo run -p developaa-daemon
```

The desktop and daemon share a local storage directory. Run only one at a time.
A second desktop launch focuses the existing window instead of opening another
engine. A registered project whose folder is deleted or disconnected is shown as
`Path unavailable`; its stored metadata remains and it can still be removed.

The same crate builds the `developaa` CLI, which connects to the running desktop
or headless engine over authenticated local IPC for read-only commands:

```sh
cargo run -p developaa-daemon --bin developaa -- --help
cargo run -p developaa-daemon --bin developaa -- status
cargo run -p developaa-daemon --bin developaa -- projects --json
```

Engine commands cover `status`, `projects`, `project`, `diagnostics`,
`dependencies` (with `--installed` for the local npm metadata check), `ports`,
`environment`, `api`, `database`, `services`, and `doctor`, plus local
file-manager `open` after read-only workspace resolution. They support JSON
output, `--runtime-file` or `DEVELOPAA_RUNTIME_FILE`, and stable exit codes, and
never write engine data or contact the network. `api` and `database` omit secret
values/passwords and re-redact history errors; `services` reports the desktop's
tracked process metadata and is empty on a headless engine. A running engine is
required for engine commands. Local `developaa plugin` commands remain
unchanged and reject `--json`. `developaa security scan <workspace>` supports
text and `--json` output, resolves the workspace through an engine when
reachable or falls back to local Core storage, and runs the shared bounded local
scan (built-in rules plus installed active security extensions). API/database
mutations, request/query execution, service controls, source viewing, and
network dependency checks remain desktop-only.

## Plugin development

The repository includes a Rust guest SDK, a plugin template, a local plugin CLI,
the Wasmtime host, three internal WASM plugins (`workspace-overview`,
`git-hygiene`, and `security-xss`), and a unified local security scan shared by
the desktop Security view/project Security tab and `developaa security scan`.

```sh
cargo run -p developaa-daemon --bin developaa -- plugin --help
node scripts/build-internal-plugins.mjs
node tests/plugin-cli-e2e.mjs
```

Packages can be installed locally and granted specific host capabilities. The
host validates capability requests and successful handler responses against the
v1 schemas; invalid response shapes are audited, and `git.status.read` excludes
`changedFileDetails` and `recentCommits`. CLI and desktop plugin invocations run
the runtime and handlers in a re-executed same-user worker process with bounded
JSON/NDJSON protocol events and a 30-second default hard parent deadline that
kills and waits for the worker; this is process containment, not an OS sandbox.
`plugin pack` and `plugin build` write deterministic `.dap` archives with
canonical manifest ordering and fixed ZIP metadata. `plugin keygen` creates an
Ed25519 developer key, `plugin sign` produces a
signed package that the host verifies before install, and a signed install pins
that key for the plugin ID. Installing or updating with a different key fails
until `plugin trust-signer` explicitly replaces the pin. The first version of a
plugin may be side-loaded unsigned; installing another version requires a
signature. Update, rollback, and a local lifecycle audit log are implemented.
Local signatures and pins prove integrity and local key continuity, not
publisher identity. A package may also declare an optional `publisherId` that is
evaluated offline against a separate local publisher trust store: explicit local
publisher roots, dual-signed key-rotation records, and signed key-revocation
records. This store is explicit local mutable state, not public publisher
verification, registry distribution, independent review, or a marketplace.
A security plugin declares a `security.rules` contribution and all four
high-risk `security.*` capabilities; scan mode runs it in an isolated worker
with only bounded reads of the host-collected scan file list, validates and
attributes its findings, and reports per-source coverage. Normal `run` keeps
ordinary limits and exposes only an inactive scan context. See the
[plugin developer guide](docs/plugins/README.md) for the scaffold, packaging,
signing, local publisher trust, install, security scan, and testing workflow.

## Releases and local data

Developaa is pre-release: the first public build is the unsigned
[`v0.1.0-preview.1`](https://github.com/ACT91/Developaa/releases/tag/v0.1.0-preview.1)
preview for Windows and Linux. No signed installer has been published yet.
Hosted CI builds Windows MSI/NSIS, macOS DMG, and Linux DEB packages and passes
clean-install smoke on all three platforms. Stable tags are configured to
produce a draft release with checksums and provenance once signing credentials
are available. Windows signing is blocked: the free SignPath Foundation program
declined the application on 2026-12-14 for insufficient public visibility and
invited a reapplication as the project grows; see the
[application record](docs/release/signpath-application.md). macOS signing and
notarization require the paid Apple Developer Program and are deferred. Supported
targets, version alignment, the release checklist, and upgrade and rollback
behavior are in [docs/release/README.md](docs/release/README.md). Preview
builds show the runtime version and `Preview - unsigned` channel in Settings
and offer a manual-only update check with checksum-verified installer download
for Windows x86_64 and Linux x86_64; the app never auto-installs, macOS is
unsupported for in-app updates, and the published `v0.1.0-preview.1` predates
this UI. Signed auto-update remains unimplemented; see
[docs/release/auto-update.md](docs/release/auto-update.md).

Project data is stored locally under the platform data directory and is kept
across application upgrades. Logs stay local and are exported only through a
sanitized preview that the developer reviews first. The security baseline and
accepted risks are recorded in
[docs/security/review.md](docs/security/review.md). Report suspected
vulnerabilities through GitHub private vulnerability reporting as described in
[SECURITY.md](SECURITY.md). The
[external review packet](docs/security/external-review/README.md) is prepared,
but no independent security review has been completed yet.

## Code signing policy

Windows release packages are intended to be signed through the free SignPath
Foundation program if the project is accepted. The Foundation declined the
December 2026 application for insufficient public visibility and asked the
project to reapply once it has broader recognition; the record is in
[docs/release/signpath-application.md](docs/release/signpath-application.md).
Until a signing route is available, they are unsigned.
The signing scope, roles, build process, and privacy and uninstallation
references are in
[docs/release/code-signing-policy.md](docs/release/code-signing-policy.md).

## Feature guide and project status

See [FEATURES.md](FEATURES.md) for the current feature set, usage boundaries,
build commands, and remaining release gates. The ordered engineering plan is in
[Roadmap.md](Roadmap.md). User-visible changes are recorded in
[CHANGELOG.md](CHANGELOG.md).

## License

MIT
