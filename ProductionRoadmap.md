# Developaa Production Usability Roadmap

> **Status:** Working execution plan. Not a release promise or date commitment.
>
> **Baseline date:** 2026-12-25 (current app version `0.1.0`, unsigned preview).
>
> **Relationship to [Roadmap.md](Roadmap.md):** `Roadmap.md` tracks the full
> engineering and platform scope, including the plugin ecosystem. This file
> tracks only the gap between the current app and a product a real developer
> can install, understand, and use without building connectors from source or
> falling back to another tool for the basics. If the two conflict on priority,
> this document wins for user-facing work.
>
> **Related documents:** [FEATURES.md](FEATURES.md),
> [README.md](README.md),
> [release engineering](docs/release/README.md),
> [auto-update design](docs/release/auto-update.md).

This roadmap answers one question:

> What must be true before a developer on a clean machine can download
> Developaa, add a real project, trust what the app says, run their project,
> and update the app without manual setup or source builds?

**Tracking rules**

- Mark a checkbox `[x]` only when code, tests, and docs are updated and the
  behavior was exercised by a human (or an automated UI test) through the real
  UI. Rust unit tests alone do not close a user-facing item.
- Update the milestone **Status** line whenever an item is completed or blocked.
- Record each merged change in the **Progress log** at the bottom.
- Prefer one small PR per checkbox where practical.

---

## 1. Finish line for this roadmap

A developer on a supported machine can:

1. Download and install Developaa; the OS trust/signing state is either
   handled or clearly labeled as an unsigned preview.
2. Open the app, add a project, and see truthful state: "not collected",
   "stale", or "clean" are visually and semantically distinct.
3. Install the editor connector in one click from inside the app, or use a
   first-party diagnostic source, without building anything from source.
4. Run the project's common dev tasks with the right package manager, see
   persistent logs while navigating the app, and stop/restart them.
5. Review actual changes (diff), jump to the exact file and line in their
   editor, and search what the app claims to search.
6. Update the app from inside the app without losing projects or data.
7. Get honest empty, error, loading, and disconnected states everywhere.

---

## 2. Current gap snapshot (2026-12-25)

| Area | Current state | Why it blocks real users | Priority |
| --- | --- | --- | --- |
| First-run diagnostics | Diagnostics arrive only from IDE connectors. With zero diagnostics the analyzer returns 100/100 health and the dashboard says the workspaces are "clean". | The app confidently reports a perfect score on a broken project before it has analyzed anything. | P0 |
| Connector distribution | The VS Code `.vsix` is not bundled in installers and is not on a marketplace. Onboarding shows `code --install-extension developaa-vscode-0.1.0.vsix`, which most users do not have. JetBrains/Neovim require source builds. | The headline feature is inaccessible, and onboarding calls the connector "Optional". | P0 |
| Install and updates | Unsigned Windows/Linux preview; macOS signing/notarization unavailable (Gatekeeper blocks); no auto-updater; Settings hardcodes `0.1.0`. | Users hit OS warnings, cannot update normally, and see a stale version string. | P1 (signing externally blocked) |
| Services and tasks | Only root `package.json` scripts; always launched with `npm run` even for pnpm/yarn/bun projects; no Cargo/Python/Go/Make/custom commands; no global service visibility; logs are local component state. | The dev loop cannot be run from the app, and pnpm/yarn/bun projects may fail to launch. | P1 |
| Editor and Git loop | Git is a read-only snapshot (branch/counts/recent commits, no diff, no stage/commit); file preview is read-only single-file; no "open in editor at file:line". | Users cannot inspect what changed or move from a finding to the code. | P1 |
| Search expectations | "Metadata Search" (renamed from "Cross-Project Search" in P4.5) indexes metadata, diagnostics, dependencies, ports, and actions only; it never reads source files, and the UI states that source files are not indexed. | A developer expects file/text search from a developer tool and finds nothing. | P1 (P4.5 resolved) |
| Environment and dependencies | Environment reports PATH tools and requirement mismatches but cannot install/switch anything; dependency inventory is root-level with manual advisory/outdated checks and no upgrade actions. | Diagnoses problems without closing the loop; misleading completeness for monorepos. | P2 |
| Reliability proof | CI covers Rust crates, IPC/CLI smoke, build matrices, and installed-app smoke, but there is no UI-level end-to-end suite driving real user flows, and no recorded manual cross-platform validation. | Passing CI does not prove the first-run journey works for a person. | P1 |
| Product identity | The app is too shallow to replace an IDE and too disconnected to smoothly complement one. | Scope decisions stay ambiguous and features remain snapshots. | P0 decision |

---

## 3. Milestones

### Milestone P0 - Truthful first run

**Status:** Implemented in engine, protocol, desktop UI, tests, and docs; merged
in PR #48 (`d1e698f`); verified through the real desktop UI on a fresh isolated
app-data directory on Windows (2026-12-27).
**Goal:** The app never claims a project is healthy when it has no diagnostic
source, and every diagnostics surface tells the user whether data was actually
collected.

> **Implementation note (2026-12-26):** Coverage state, nullable health and
> dashboard aggregation, stale-on-disconnect lifecycle, honest empty/connector
> copy, and docs are implemented. Automated checks cover the analyzer, core
> lifecycle, IPC smoke test, and frontend coverage copy
> (`tests/coverage-state.test.mjs`).

> **Verification note (2026-12-27):** A debug desktop build from `main` was
> driven through the real Tauri WebView via CDP with a fresh isolated
> `LOCALAPPDATA` and a real VS Code CLI/extension. The dashboard and project
> view showed `Not collected` / `Not scored` before any connector published;
> after the app installed extension 0.1.0 and an isolated VS Code window
> connected, the clean project showed `Connected`, zero issues, and `100/100`;
> closing VS Code switched the dashboard, project view, and Extensions to
> `Stale` / `Not scored` with a reconnect action. The project was registered by
> invoking the real backend command instead of the native folder picker.

#### Work

- [x] **P0.1 - Add a per-workspace diagnostic coverage state.** Track whether
      diagnostics are `not_collected`, `connected`, `stale`, or `collected`
      (use connector/bridge presence and last publication time). Expose it in
      the snapshot returned by the engine and desktop API.
      Files: `crates/developaa-core/src/core.rs`,
      `apps/desktop/src-tauri/src/lib.rs`, `apps/desktop/src/lib/types.ts`.
- [x] **P0.2 - Stop showing a health score without a diagnostic source.**
      Remove or make nullable the `100/100` result when no diagnostics were
      collected; render "No diagnostics collected" with a next action instead.
      Keep real 100/100 only for a connected, genuinely clean workspace.
      Files: `crates/developaa-analysis/src/analyzer.rs`,
      `apps/desktop/src/views/DashboardView.tsx`,
      `apps/desktop/src/views/ProjectView.tsx`.
- [x] **P0.3 - Fix misleading clean copy.** Replace "The connected workspaces
      are clean" with state-specific text on the dashboard and diagnostics
      views; distinguish "connected and clean" from "not connected" and
      "stale".
- [x] **P0.4 - Rework onboarding step 3.** Stop calling the editor connector
      "Optional" while diagnostics depend on it; replace the dead copy command
      with the connector install action from Milestone P1 (or state honestly
      that it is required for editor diagnostics).
- [x] **P0.5 - Add tests for all three states.** Engine tests for empty,
      connected-clean, and stale diagnostics; UI state checks; verify manually
      on a fresh data directory.
- [x] **P0.6 - Update documentation and limitations.** `FEATURES.md`,
      `Roadmap.md` known limitations, and onboarding copy must describe the
      coverage-state behavior.

#### Definition of done

- [x] A project with no connector shows "diagnostics not collected" and no
      health score anywhere (dashboard, project overview, project switcher).
- [x] A connected clean project shows zero issues and a legitimate 100/100.
- [x] A disconnected/stale connector is visibly stale, not clean.
- [x] No UI surface uses the word "clean" for a workspace with no diagnostic
      source.
- [x] Automated tests cover the states and the dashboard copy.

---

### Milestone P1 - One-click connector and real diagnostics access

**Status:** Implemented and merged in PR #49 (`9f4b395`), stacked on P0:
deterministic VSIX packaging bundled as a desktop resource, fixed-argument
editor detection/install/reconnect/open commands, honest live connector status
in onboarding, Extensions, and project view, build-from-source wording for
JetBrains and Neovim, unit/packaging tests, and a mocked-IPC headless browser
UI smoke test. Verified through the real desktop UI on a fresh isolated
app-data directory on Windows with a real VS Code CLI/extension; clean-machine
verification (clean OS plus opening the workspace from the app's reconnect
action) remains open, so the first DoD item and milestone stay open.
**Goal:** A VS Code user goes from fresh install to live diagnostics without
running a terminal command or building anything.

> **Implementation note (2026-12-27):** Packaging runs automatically from
> desktop `dev`/`build` after `npm ci` in `extensions/vscode`; generated VSIX
> and `connector.json` are ignored build outputs mapped as the `connector`
> resource. Desktop commands detect `code`, `code-insiders`, `cursor`,
> `codium`, `windsurf`, and `code-oss` on PATH and in standard install
> locations, install with a fixed argument list and no shell (the Windows
> explorer.exe reveal uses a fixed `raw_arg` form), and expose honest
> missing-package/no-CLI/probe-error states. `tests/connector-packaging.test.mjs`,
> `tests/coverage-state.test.mjs`, and `tests/connector-ui-smoke.mjs` cover
> packaging, helper states, and installed/not-installed/install-failed UI in
> Chromium with mocked Tauri IPC.

> **Verification note (2026-12-27):** A debug desktop build from `main` was
> driven through the real Tauri WebView via CDP against a fresh isolated
> `LOCALAPPDATA` and a real VS Code CLI/extension. With the extension
> uninstalled, onboarding showed `Bundled VS Code extension v0.1.0`,
> `Not installed`, and `Install v0.1.0`; clicking install added
> `developaa.developaa-vscode@0.1.0` to VS Code and the UI showed
> `Installed v0.1.0`. An isolated VS Code window running the bundled extension
> connected (`Connected now: Visual Studio Code (extension v0.1.0)`), and the
> clean project showed `Connected` / `100/100`; closing VS Code switched the
> project and Extensions views to `Stale`, `Not scored`, and `Reconnect editor`.
> A second fresh run with VS Code removed from PATH showed the no-CLI state with
> the actual bundled VSIX path and `Install from VSIX...` instructions. Project
> registration and launching the isolated VS Code profile were scripted outside
> the UI; the reconnect button was not clicked to avoid disturbing existing
> VS Code windows. Clean-machine verification remains open.

#### Work

- [x] **P1.1 - Produce and bundle the VS Code VSIX in the desktop app.**
      Build the extension in the release pipeline and bundle the artifact as a
      Tauri resource in `apps/desktop/src-tauri/tauri.conf.json`. Update
      `docs/release/README.md`, which currently says it is not bundled.
- [x] **P1.2 - Add connector installation from the app.** Add a desktop command
      that detects installed VS Code-family CLIs (`code`, `code-insiders`,
      `cursor`, `codium`, etc. as available) and installs the bundled VSIX
      with a fixed argument list (no shell interpolation). If no CLI is found,
      open the actual bundled VSIX path or folder and show correct
      instructions.
- [x] **P1.3 - Replace every hardcoded install command.** Update
      `apps/desktop/src/views/OnboardingView.tsx` and
      `apps/desktop/src/views/ExtensionsView.tsx` to call the install action
      instead of showing `developaa-vscode-0.1.0.vsix`; ensure version bumps
      do not require editing TSX strings.
- [x] **P1.4 - Show connector status properly.** In Extensions and the project
      view, show which editor connected, extension version, workspace, last
      diagnostic publication, and a reconnect action when stale.
- [x] **P1.5 - Make JetBrains and Neovim honest.** Either provide a packaged
      install path or clearly mark them as build-from-source connectors with
      no dead buttons. Do not claim support that requires the user to compile
      the repository.
- [x] **P1.6 - Add tests for install detection and UI states.** Unit tests for
      editor detection/argument construction; UI test for installed, not
      installed, and install-failed states.

#### Definition of done

- [ ] On a clean machine with VS Code, a new user clicks install in the app,
      opens a project, and live diagnostics appear without a terminal.
      *Real fresh-data-directory install + live diagnostics were verified on
      Windows; clean-machine proof and app-initiated workspace open/reconnect
      remain pending.*
- [x] If no supported editor is installed, the UI shows accurate alternate
      steps instead of a command pointing at a missing file.
- [x] Connector state is visible and truthful when the editor closes or
      disconnects.
- [x] No user-facing string hardcodes a `.vsix` version.

---

### Milestone P2 - Install, update, and release trust

**Status:** In progress. Runtime version/channel labeling and a manual-only
update check with checksum-verified download are implemented and real-UI
verified on Windows; signed in-app installation, a published update, and
clean-machine verification remain blocked (see Roadmap.md Milestone 2 and the
release docs).
**Goal:** Users can install without confusion, see the real version, and update
inside the app without losing data.

#### Work

- [x] **P2.1 - Make the version real.** Replace the hardcoded `"0.1.0"` in
      `apps/desktop/src/views/SettingsView.tsx` with the runtime/app version
      and add a test that fails if it drifts from release metadata.
      *Verified 2026-12-28: Settings/About reads version, channel, and platform
      from the Rust runtime; `tests/version-display.test.mjs` guards against
      drift and hardcoded SemVer literals, and the real desktop UI showed
      `Version 0.1.0`.*
- [ ] **P2.2 - Implement the in-app update flow.** Read
      `docs/release/auto-update.md` first. Add check-for-update, available,
      downloading, ready-to-restart, up-to-date, and error states, with the
      update check policy consistent with local-first expectations (explicit
      or clearly disclosed network call). Never update silently.
      *Partial 2026-12-28: explicit manual-only check, available, downloading,
      checksum-verified ready-to-install-manually, up-to-date, and error states
      are implemented and real-UI verified; nothing is installed or executed
      automatically. Signed in-app install/ready-to-restart, automatic
      execution, and the signed manifest remain blocked.*
- [ ] **P2.3 - Verify update preserves data.** Automated or scripted test that
      an existing project list, settings, and history survive an update;
      document the manual verification.
      *Partial 2026-12-28: storage migration tests cover project list, settings,
      API history, and the pre-migration backup, and docs/release/README.md now
      records the manual installer-over-installer verification procedure. No
      real cross-version installer update has been run yet.*
- [x] **P2.4 - Label the release channel in-app.** Show "Preview - unsigned"
      (or signed status) in Settings/About, with links to checksums and the
      release notes.
      *Verified 2026-12-28: About shows `Preview - unsigned` and the runtime
      platform; available-update cards show release notes, `SHA256SUMS`, and
      allowlisted GitHub release links, exercised by mocked-IPC and real
      desktop UI checks.*
- [x] **P2.5 - Track signing as an external dependency.** Windows certificate
      (paid certificate or SignPath reapplication) and Apple Developer
      signing/notarization. Until available, explicitly state which platforms
      are usable from a normal install and keep macOS out of "supported for
      users" or document the bypass clearly.
      *Recorded 2026-12-28: SignPath Foundation declined on 2026-12-14 and
      invites reapplication; paid Apple Developer signing is out of budget and
      deferred. Docs name Windows x86_64 and Linux x86_64 previews as the only
      normal-install targets and exclude macOS from publication and in-app
      updates.*
- [ ] **P2.6 - Verify clean install and uninstall on each claimed OS.** Record
      the machine/version/date and result; include free disk and data paths.
      *Hosted CI clean-install smoke exists for Windows, macOS, and Linux, but
      per-OS interactive records and a P2 update-install/uninstall run are not
      yet recorded; local P2 verification used a fresh data directory on one
      Windows dev machine, not a clean OS.*
- [ ] **P2.7 - Revisit the target matrix.** Add Intel macOS, Linux ARM, RPM,
      or AppImage only after the existing targets are trustworthy.
      *Not started; target matrix unchanged.*

#### Definition of done

- [x] Settings shows the installed version from the app itself.
      *Real desktop UI verified 2026-12-28: `Version 0.1.0`, `Preview -
      unsigned`, `Windows x86_64`.*
- [ ] An existing preview user can discover and install an update in the app
      without losing projects.
      *The preview flow can discover and checksum-verify a download, but it
      never installs in-app, the published `v0.1.0-preview.1` predates the UI,
      and no cross-version install preserving data has been run.*
- [x] Signed builds exist, or the app and download page clearly mark the build
      as an unsigned preview and do not claim blocked platforms are supported.
      *The app labels the channel `Preview - unsigned`; the published
      `v0.1.0-preview.1` release page is titled "(unsigned preview)" and lists
      only Windows/Linux (macOS not included); docs exclude macOS from normal
      install and in-app updates.*
- [ ] A recorded clean-install and update run exists on every OS claimed as
      supported.
      *Still open: hosted CI install-smoke runs predate P2 and no update-install
      run is recorded on Windows or Linux; the local verification was a fresh
      data directory on an existing Windows development machine.*

---

### Milestone P3 - Run the project

**Status:** Implemented in the working tree on `main` (pending commit/merge);
real-UI verified on Windows for npm, pnpm, Yarn, Bun, Cargo, Go, Make, and
Composer tasks, including stop, project-removal, and app-exit process cleanup.
All P3 Definition-of-done items are checked; cross-OS real-UI verification
remains unrun.
**Goal:** The service runner works with the project's actual package manager
and the app can run more than root npm scripts.

> **Implementation note (2026-12-29):** `EnvironmentTask` discovery in
> `crates/developaa-environment` detects the package manager from
> `packageManager` then lockfiles (`pnpm-lock.yaml`, `yarn.lock`,
> `bun.lock`/`bun.lockb`, `package-lock.json`) with npm fallback, and discovers
> tasks from `package.json`, `Cargo.toml`, `go.mod`, `Makefile`, and
> `composer.json`. `apps/desktop/src-tauri/src/service_runner.rs` validates the
> requested task id against a freshly discovered catalog and builds a
> fixed-argument `CommandSpec` (no shell interpolation) for npm/pnpm/Yarn/Bun,
> Cargo, Go, validated Make targets, and validated Composer scripts. The
> desktop adds a global Services view, status-bar running/failed indicator,
> session log retention across navigation (with the existing opt-in local
> persistence), restart/stop and failure banners, and ancestor-PID port
> attribution with Open-in-browser. Stop, project removal, and app shutdown
> terminate managed process trees.

> **Verification note (2026-12-29):** A debug desktop build on `main` was driven
> through the real Tauri WebView via CDP against an isolated app-data directory
> and a fixture Node+Cargo Git repository. It verified the task catalog (npm
> scripts and Cargo tasks), `npm run dev` start, descendant-process port
> attribution, the `Open :<port>` button, session logs surviving navigation,
> status-bar "1 running" and "1 failed · 1 running", Restart replacing the PID
> while retaining logs and reattributing the port, a failing script with exit
> code 3 and stderr, `cargo run` completion with exit 0 and output, and Stop,
> project removal, and graceful app shutdown each terminating the process tree
> and freeing the port. `cargo test -p developaa-environment --locked` and
> desktop tests cover task discovery, package-manager command specs/shim launch
> (pnpm/Yarn/Bun shims invoked without npm), Cargo smoke, Make target/Composer
> validation, multi-workspace stop isolation, and partial-stop failure.

> **Toolchain verification note (2026-12-29):** Real pnpm 12.31.0, Yarn
> 1.22.22, Bun 1.5.0, Go 1.27.5, GNU Make 4.4.1, PHP 8.6.1, and Composer 2.11.4
> were installed locally under the user profile. Desktop service-runner tests
> launched real npm/pnpm/Yarn/Bun scripts and real Go/Make/Composer tasks with
> marker output and exit 0 (each tool is skipped if absent from PATH). A second
> real-UI CDP run verified the project Environment tab and global Services
> catalog for Go/Make/Composer and real lockfile-detected pnpm/Yarn/Bun projects
> (`pnpm-lock.yaml`, `yarn.lock`, `bun.lock`): each manager's smoke script exited
> 0 with marker output and a Recent exit row, each manager's long-running HTTP
> task started, attributed its port, stopped via Services, and freed the port,
> and Go/Make/Composer tasks exited 0 with marker output. That rerun used a
> separately identified debug build to avoid the concurrently running dev app's
> single-instance lock and skipped only the external named-pipe diagnostics
> publish subtest because the dev app held the fixed pipe; the earlier run on
> the same day covered that subtest and the dashboard and Diagnostics
> open-in-editor actions. Non-Windows real-UI runs were not run.

#### Work

- [x] **P3.1 - Make scripts package-manager aware.** Detect the manager from
      `packageManager` and lockfiles (`pnpm-lock.yaml`, `yarn.lock`,
      `bun.lock`/`bun.lockb`, `package-lock.json`), fall back to npm, and
      invoke the correct tool on Windows and Unix. Replace the hardcoded
      `npm`/`npm.cmd` in `script_command` in
      `apps/desktop/src-tauri/src/lib.rs`.
      *Command construction and shim launch are tested; real npm, pnpm, Yarn,
      and Bun launches were verified through the desktop UI and direct smoke
      tests.*
- [x] **P3.2 - Test with pnpm, yarn, and bun fixtures.** At minimum verify the
      command construction and one real launch/smoke path where the tool is
      available in CI.
      *Shim tests launch pnpm/Yarn/Bun shims with fixed arguments without npm;
      real pnpm/Yarn/Bun smoke and long-running tasks were verified in the
      desktop UI from real lockfiles, available-manager/Cargo/Go/Make/Composer
      smoke tests run when tools are present, and real npm/Cargo launches were
      verified through the desktop UI.*
- [x] **P3.3 - Add non-Node task support or custom commands.** Support common
      project tasks detected from existing manifests (for example Cargo,
      Python, Go, Make, Composer), and/or validated user-defined commands
      scoped to a project. Keep argument handling consistent with the existing
      security model.
      *Native adapters cover Cargo, Go, Make, and Composer; Cargo, Go, Make,
      and Composer tasks were verified in the real UI with marker output and
      exit 0. Custom commands are deferred per D4.*
- [x] **P3.4 - Make service output reliable across navigation.** Ensure logs
      survive switching tabs and have a clear/retention story; add a global
      running-services indicator and surface non-zero exits/errors visibly.
      *Real UI verified logs across navigation, the global Services view and
      status-bar counts, and non-zero exit/stderr banners; clear controls are
      present in the session output/exit lists, and opt-in local persistence
      remains off by default with its existing redaction/bounds.*
- [x] **P3.5 - Verify process cleanup.** Confirm stop, project removal, and
      app exit always terminate the process tree on supported OSes; keep and
      extend the existing supervision tests.
      *Verified through the Windows real UI for stop, project removal, and app
      exit (port freed each time), with desktop supervision/isolation/partial-
      failure tests extended; non-Windows real-UI verification was not run.*
- [x] **P3.6 - Link ports to services where practical.** When a started script
      owns a detected port, surface it next to the service with an optional
      open-in-browser action.
      *Real UI verified descendant-process attribution and the Open button;
      URL validation/open behavior is covered by Rust tests and mocked UI
      smoke rather than opening the user's browser during verification.*

#### Definition of done

- [x] pnpm, yarn, and bun projects launch scripts successfully (or a clearly
      tested fallback exists) without calling npm.
      *Verified in the real desktop UI on Windows with real pnpm 12.31.0, Yarn
      1.22.22, and Bun 1.5.0 detected from `pnpm-lock.yaml`, `yarn.lock`, and
      `bun.lock`: each ran a smoke script to exit 0 and a long-running HTTP task
      that was stopped and freed its port without invoking npm. Fixed-argument
      command specs and shim launches also pass.*
- [x] At least one non-Node project type can run a task from the app.
      *`cargo run`, Go, Make, and Composer tasks executed and completed in the
      real UI.*
- [x] Running services and their logs remain visible while navigating; exit
      failures are obvious.
- [x] No managed process remains after stop, project removal, or app exit in a
      tested run.
      *Verified in the Windows real-UI run for all three paths; Rust tests
      cover workspace isolation and partial-stop failure.*

---

### Milestone P4 - Close the editor and Git loop

**Status:** Implemented in the working tree on `main` (pending commit/merge);
real-UI verified on Windows for open-in-editor at `file:line:column`, diffs,
inspection-only Git, metadata search naming, and the OS file-manager fallback.
The final copy-path-on-failure fallback is covered by Rust tests and the
mocked-IPC Chromium UI smoke, not by forcing both OS launches to fail in the
real app; the clean-machine part of the first DoD item remains open (P6).
**Goal:** From any finding or changed file, the user can see what changed and
open the exact location in their editor.

> **Decisions recorded (2026-12-29):** D1 companion dashboard, D2
> connector-first diagnostics with truthful empty states, D4 native manifest
> task adapters with custom commands deferred, D5 read-only Git, D6 rename
> existing search to metadata search and state source files are not indexed.
> See section 5.

> **Implementation note (2026-12-29):** `open_project_location` validates the
> relative path inside the registered project root (allowing deleted files via
> the nearest existing ancestor, rejecting absolute/traversal/NUL paths,
> symlink escapes, and sensitive files), launches a detected VS Code-family CLI
> with fixed arguments (`--reuse-window --goto <abs>:line:column` when a line is
> present, `--reuse-window <abs>` otherwise), falls back to revealing the
> location in the OS file manager, and returns a clear error so the frontend
> copies `path:line:column` to the clipboard with a toast. On-demand
> `read_project_diff` returns bounded staged, unstaged, and untracked unified
> diff sections (256 KiB per section, binary and truncation flags, timeout and
> sensitive/escaping path rejection). The preview defaults to diff for changed
> files, exposes a read-only Monaco source toggle, shows staged/unstaged badges
> and Open in editor, and has Back/Close; diagnostics, overview, Git, and
> preview surfaces expose open-in-editor. Search labels/copy now read
> Metadata Search / Workspace metadata search and state that source files are
> not indexed.

> **Verification note (2026-12-29):** The debug desktop build on Windows was
> driven through the real Tauri WebView via CDP with an isolated app-data
> directory, a fixture Git repository, and a fake `code.cmd` PATH shim. It
> verified exact editor args `--reuse-window --goto <abs>:2:7` from dashboard and
> Diagnostics (diagnostic file/line/column) and `--reuse-window <abs>` from
> preview and Git rows, success toasts, staged+unstaged sections with both
> markers, preview header `staged modified`/`unstaged modified` badges,
> read-only Monaco toggle, Back and Close, untracked/binary/truncated (256 KB)
> diffs, inspection-only Git copy with no mutating action buttons, and
> Metadata Search title/scope/input labels with old naming absent. A second
> launch with PATH and ProgramFiles sanitized and no editor CLI verified the
> real file-manager fallback toast and opened Explorer on the fixture (only the
> test window was closed). Mocked-IPC Chromium smoke covers the clipboard
> copy-path fallback, binary/empty states, and error toasts; Rust tests cover
> path containment, sensitive/escaping rejection, diff bounds/timeout/binary
> detection, editor selection/args, file-manager fallback, and both-fail
> messages.

#### Work

- [x] **P4.1 - Record the product identity decision.** Decide "companion
      dashboard" vs "standalone workspace" (D1 below). All items in this
      milestone assume the recommended companion first; adjust if the decision
      differs.
      *D1 recorded 2026-12-29: companion dashboard.*
- [x] **P4.2 - Add open-in-editor at file and line.** On diagnostics, changed
      files, and file preview, add an action that opens the editor at
      `path:line` (VS Code family CLI, then OS default/open-folder fallback,
      then copy path). Validate paths remain inside the registered project
      root.
      *Real UI verified CLI at file:line:column and file-only opens plus the
      file-manager fallback; copy-path fallback and both-fail errors are covered
      by mocked-IPC UI smoke and Rust tests.*
- [x] **P4.3 - Show real Git diffs.** Clicking a changed file should show a
      diff (staged and unstaged) instead of only the full file. Keep it
      read-only if staging/committing stays out of scope.
      *Real UI verified staged, unstaged, untracked, binary, and truncated
      diff display.*
- [x] **P4.4 - Decide Git write scope.** Either add stage/commit/branch
      actions with confirmations or document clearly that Git is inspection
      only and rely on P4.2/P4.3. Do not leave the UI half-promising both.
      *D5 recorded 2026-12-29: inspection only; real UI verified the explicit
      read-only copy and no stage/commit/branch/push action buttons.*
- [x] **P4.5 - Resolve the search expectation.** Either implement local source
      text/file search or rename "Cross-Project Search" to match what it
      actually indexes, and state the scope in the UI. If source search is
      added, keep it local, bounded, and gitignore-aware.
      *D6 recorded 2026-12-29: renamed to Metadata Search / Workspace metadata
      search with "Source files are not indexed; this is not full-text source
      search." Real UI verified the labels and scope copy; local source search
      remains deferred.*
- [x] **P4.6 - Improve file preview navigation.** Add open-in-editor and a
      clear back path from the preview; show whether a changed file is staged
      or unstaged in the preview header.
      *Real UI verified preview default diff, staged/unstaged header badges,
      read-only Source toggle, Open in editor, Back, and Close.*

#### Definition of done

- [ ] A diagnostic and a changed file both offer one-click open in the editor
      at the right file/line on a fresh machine.
      *Real-UI verified on Windows with isolated app data and a fake editor CLI
      shim: diagnostics opened at `file:line:column`, preview/Git rows opened
      the file, and the file-manager fallback ran when no CLI existed; the final
      clipboard copy-path fallback is covered by mocked-IPC UI smoke and Rust
      tests. Clean-machine verification remains pending (P6).*
- [x] Changed files display an actual diff for staged and unstaged changes.
- [x] The search label and UI copy match the real scope; adding or renaming
      source search is tested.
      *Renaming is covered by the mocked-IPC smoke assertions and real-UI
      checks; source search was not added.*
- [x] The Git tab never implies editing actions it does not support.

---

### Milestone P5 - Daily confidence and truthful limits

**Status:** Implemented on `feature/p5-daily-confidence` (pending commit/merge)
and verified in the real desktop UI on Windows; P5.1-P5.5 and all P5
Definition-of-done items are checked. Cross-OS real-UI verification remains
unrun.
**Goal:** Secondary daily tools stop at honest boundaries and guide the user
instead of dead-ending.

> **Implementation note (2027-01-02):** `EnvironmentRequirement` now includes a
> structured `versionManager` and concise `installHint` (empty when satisfied)
> alongside explanatory `guidance`; probes still check only executables on PATH
> and never activate shell/version-manager overrides or install/switch tools.
> The shared `RequirementsPanel` renders expected/actual/source values, the
> PATH-only warning, guidance, a copy action, and the no-install footer in the
> Environment view and project Environment tab. `DependencyInventory` now
> carries `InventoryCoverage` (root-only flag, checked root ecosystems, skipped
> Maven/Gradle/Bundler root manifests, and skipped scopes: nested manifests,
> npm/yarn and pnpm workspaces, Cargo workspace members, Go workspaces); the
> desktop Dependencies tab and CLI text output display these limits and state
> that install/upgrade actions are not supported. Settings adds editor connector
> management, a persisted service-log preference backed by the local core's
> `ServiceLogSettings` (off by default, bounded to 500 lines/256 KB per
> workspace), runtime-resolved data/logs folders with copy and fixed-directory
> open commands, local core/About facts, manual-only update status, log
> diagnostics preview, and privacy boundary; hardcoded runtime facts were
> removed. Primary views now use shared loading/error components with retry or
> dismiss actions, stated disabled reasons, truthful uncollected/offline tones,
> guarded keyboard shortcuts, live status regions, page/section heading
> hierarchy, labels, focus rings, and decorative icons hidden from assistive
> technology.

> **Verification note (2027-01-02):** `cargo fmt --all -- --check`, workspace and
> desktop Clippy with `-D warnings`, `cargo test --workspace --locked -j 2`,
> desktop `cargo test --locked`, internal plugin build/tests, `cli-e2e`,
> `connector-ui-smoke` (including P5 guidance/copy, coverage limits, Settings
> errors, headings/live regions/hidden icons, and shortcut guards + Escape),
> node packaging/version/coverage unit tests, and desktop
> `npm run build`/`tsc --noEmit` passed. A real debug Tauri UI run via CDP with
> an isolated identifier and fresh `LOCALAPPDATA` on Windows verified uncollected
> dashboard state and live status region, mismatch guidance/copy with real
> Node/Rust versions, missing-tool guidance/copy with a restricted PATH,
> project Environment/Dependencies tabs with coverage limits and no nested
> manifest leakage, Settings runtime facts/folder path copy/persisted service
> log preference across reload, and palette shortcut guard/Escape. Folder-open
> UI actions are covered by Rust tests and mocked-IPC smoke rather than opening
> the user's file manager during verification; non-Windows real-UI and a manual
> screen-reader/keyboard-only pass were not run.

#### Work

- [x] **P5.1 - Environment guidance is actionable.** Keep the no-install
      policy, but provide copyable install/version-manager guidance and make
      the PATH-only limitation visible next to mismatches.
      *Shared `RequirementsPanel` and API fields implemented; verified in
      mocked-IPC smoke and real Windows UI for mismatch and missing tools;
      version managers are named but never activated.*
- [x] **P5.2 - Dependency inventory coverage is visible.** Show which
      ecosystem/workspace scopes were checked and which were skipped; avoid
      implying monorepo-wide coverage for root-only data. Decide whether
      upgrade/install actions are in scope for v1; if not, say so.
      *Root-only coverage and skipped ecosystems/scopes are shown in the
      Dependencies tab and CLI, and install/upgrade actions are explicitly out
      of scope and never mutate dependency files; verified in smoke and real
      Windows UI (nested `left-pad` was not shown).*
- [x] **P5.3 - Settings completeness.** Add connector management, data
      location/open logs, update status, and preferences; remove any remaining
      hardcoded values.
      *Settings now covers connectors, persisted service-log preference,
      runtime-resolved data/logs paths with copy/open actions, local core/About,
      update status, diagnostics preview, and privacy boundary; real Windows UI
      verified paths/copy/preference persistence, and Rust/mocked-IPC tests
      cover fixed-directory open behavior and error states.*
- [x] **P5.4 - Empty, error, loading, and offline pass.** Review every view for
      truthful states and actionable next steps; an unavailable feature must
      say why.
      *Shared loading/error states, retry/dismiss actions, disabled reasons,
      and truthful status/offline tones added across primary views; verified by
      mocked-IPC smoke and real Windows UI, with non-Windows real-UI unrun.*
- [x] **P5.5 - Keyboard and accessibility pass.** Focus order, labels, and
      dialog behavior on the primary flows.
      *Heading hierarchy, labels, live status regions, focus-visible rings,
      keyboard-accessible rows, dialog labels, and shortcut guards were added;
      shortcut guard and Escape behavior plus DOM semantics were verified in
      mocked-IPC smoke and real Windows UI. A manual screen-reader pass remains
      unverified.*

#### Definition of done

- [x] No primary view shows a dead end: every empty/error state offers a next
      action or explains the boundary.
      *Covered by Rust/mocked-IPC smoke scenarios for loading, error, empty,
      offline, and runtime-missing states and by real Windows UI checks for the
      uncollected dashboard and requirement errors; non-Windows real-UI remains
      unverified.*
- [x] Environment and dependency views state their coverage limits where the
      data is shown, not only in docs.
      *Verified in mocked-IPC smoke and real Windows UI; probes are PATH-only
      and dependency inventory is root-only by design.*
- [x] Settings contains the controls a real user needs (update, connectors,
      data/logs) and no hardcoded version or stale path.
      *Verified in mocked-IPC smoke and real Windows UI with runtime-sourced
      version/platform and data/log paths; updates stay manual-only and
      connector setup remains VS Code-family install plus build-from-source
      JetBrains/Neovim.*

---

### Milestone P6 - Reliability proof before calling it usable

**Status:** Not started; each item should be added incrementally as earlier
milestones land.
**Goal:** Passing CI means the user journey was exercised, not just the engine.

#### Work

- [ ] **P6.1 - Add a UI-level end-to-end test harness.** Choose one
      (Playwright against the built web UI with mocked/real IPC, or Tauri
      WebDriver) and cover: first launch onboarding, add project, no-connector
      truthful state, connected fixture diagnostics, start/stop script, Settings
      version, update states (mocked network).
- [ ] **P6.2 - Upgrade installed-app smoke to exercise real user flows.** The
      existing smoke drives engine/IPC behavior; add checks that the packaged
      app window loads and reaches the same core states.
- [ ] **P6.3 - Record manual validation per release.** Write
      `docs/release/manual-validation.md` with a per-OS checklist (install,
      onboarding, add project, connector install, run script, diff, update) and
      record date, OS, installer, and result for each release candidate.
- [ ] **P6.4 - Enforce user-flow proof for "Complete".** Update contributor
      guidance so a roadmap label "Complete" requires linked UI or manual
      verification, not only Rust tests.
- [ ] **P6.5 - Extend CI to the items above on Windows, macOS, and Linux**
      where the platform supports it.

#### Definition of done

- [ ] The core first-run path is covered by an automated UI test that fails
      if the journey regresses.
- [ ] Every release candidate has a signed-off manual validation record for
      each supported OS.
- [ ] No milestone item is marked complete without a user-level verification
      reference (test run, manual record, or PR evidence).

---

## 4. Deferred (not part of this roadmap)

Do not start these until P0-P4 are usable by an outside developer:

- Public plugin SDK, marketplace, public/registry publisher trust,
  third-party plugin ecosystem, and plugin packaging polish. (The local
  permissioned plugin host, local signing/publisher-trust store, three internal
  plugins, and the extension-capable bounded security scan exist; public
  distribution and third-party ecosystem remain deferred.)
- Full source editing, debugger, terminal emulator, or full Git client beyond
  the decision recorded in P4.4.
- Database writes, migrations, or schema editing.
- Cloud sync, accounts, team collaboration, telemetry endpoints.
- Broader analyzer rule catalogs or additional languages without connector
  distribution in place.

---

## 5. Decisions needed

Check one box per decision before starting the dependent work.

- [x] **D1 - Product identity.** Companion dashboard (recommended first) vs
      standalone workspace. *Blocks P4 scope and deferred list.* Decision
      2026-12-29: companion dashboard. Developaa runs tasks, inspects state,
      and hands off to the IDE/terminal rather than replacing an editor or
      owning Git writes in v1.
- [x] **D2 - First-party diagnostics fallback.** Connector-first with truthful
      empty states (recommended), or built-in linters/type-checkers in v1.
      *Affects P0 and P1.* Decision 2026-12-29: connector-first with truthful
      not-collected/stale/not-scored states; built-in linters and
      type-checkers remain out of scope for v1.
- [x] **D3 - Signing path.** Pursue paid certificate/SignPath reapplication,
      or stay a clearly labeled unsigned preview. *Affects P2 and supported-OS
      claims.* Decision 2026-12-28: stay a clearly labeled unsigned preview
      until credentials exist; SignPath Foundation declined on 2026-12-14 and
      invited reapplication, and paid Windows/Apple certificates are out of
      budget. The app shows `Preview - unsigned` and never claims signed or
      auto-installing updates.
- [x] **D4 - Non-Node task runner scope.** Native adapters, generic validated
      custom commands, or defer to a later release. *Affects P3.* Decision
      2026-12-29: native manifest adapters for package scripts (via detected
      npm/pnpm/Yarn/Bun), Cargo, Go, Make, and Composer with fixed validated
      arguments and no shell; generic user-defined command execution is
      deferred to a later release.
- [x] **D5 - Git scope.** Read-only diff only, or add stage/commit/branch
      operations. *Affects P4.* Decision 2026-12-29: read-only inspection only.
      Developaa shows status, history, and staged/unstaged/untracked diffs;
      stage, commit, branch, push, pull, and discard stay in the IDE or
      terminal, and the Git tab states this explicitly.
- [x] **D6 - Source search scope.** Implement local source search or rename the
      existing search and document its scope. *Affects P4.* Decision
      2026-12-29: keep metadata/index search only and rename the UI to
      "Metadata Search" / "Workspace metadata search" with explicit copy that
      source files are not indexed; local source search is deferred.
- [x] **D7 - Supported OS matrix for the first usable release.** Which targets
      are actually claimed as supported given signing and packaging limits?
      *Affects P2 and P6.* Decision 2026-12-28: claim Windows x86_64 and Linux
      x86_64 for normal installation from the unsigned preview (with WebView2 /
      WebKitGTK requirements documented), and exclude macOS from publication,
      normal-install claims, and in-app updates until Apple signing and
      notarization exist. Intel macOS, Linux ARM, RPM, and AppImage stay out.
- [x] **D8 - Update check policy.** Manual-only check or disclosed startup
      check, consistent with local-first privacy. *Affects P2.* Decision
      2026-12-28: manual-only explicit check in Settings; no startup, timed, or
      background check and no telemetry or identifier. The UI discloses what the
      check contacts, and downloads happen only on an explicit click.

---

## 6. Recommended order

| Order | Work | Why first | Size |
| --- | --- | --- | --- |
| 1 | P0 truthfulness | Small change with the highest trust impact; fixes the false "clean/100" claim before everything else. | S |
| 2 | P1 one-click VS Code connector | Unlocks the app's headline value for a normal user. | M |
| 3 | P3 package-manager-aware runner + persistent logs | Immediate daily utility; fixes real pnpm/yarn/bun failures. | M |
| 4 | P4 open-in-editor, diffs, search decision | Connects the dashboard to actual developer actions. | M |
| 5 | P2 update flow + truthful version + channel labeling | Makes the app maintainable by non-developers; signing can proceed externally in parallel. | M/L |
| 6 | P6 UI and installed-app flow tests | Add alongside each step; make them a release gate before the first "usable" release. | M |
| 7 | P5 daily confidence polish | Clean up remaining boundaries once the core loop works. | S/M |

**Suggested first PR:** Milestone P0 only (coverage state, no fake health or
"clean" copy, tests for empty/connected/stale). Keep it small and merge before
starting connector bundling.

---

## 7. Progress log

Add a row for every merged PR; keep the newest rows at the bottom.

| Date | Milestone / Item | PR or commit | Verification | Notes |
| --- | --- | --- | --- | --- |
| 2026-12-25 | Baseline gap analysis recorded | - | Code inspection and docs review | Roadmap created; no product changes yet |
| 2026-12-26 | P0.1-P0.6 implemented (pending UI verification and merge) | `feature/p0-truthful-first-run` | Workspace/desktop fmt, Clippy, and tests; `npm run build`; `node --test tests/coverage-state.test.mjs`; `tests/ipc-smoke.mjs`; `tests/cli-e2e.mjs` | Coverage state and nullable health; stale on disconnect, expiry, restart, and legacy records; honest empty and connector-install copy; docs updated; interactive fresh-data-directory check remains open |
| 2026-12-27 | P1.1-P1.6 implemented in source (pending clean-machine/real Tauri UI verification and merge) | `feature/p1-one-click-connector` | Desktop fmt, Clippy, and tests incl. connector detection/install/opener cases; deterministic packager tests; `node --test tests/coverage-state.test.mjs tests/connector-packaging.test.mjs`; `node tests/connector-ui-smoke.mjs` (Chromium, mocked Tauri IPC); `npm run build`; extension compile/check | Bundled VSIX + descriptor resource; fixed-argument CLI detection/install/reconnect/reveal; honest missing/no-CLI/install-failed states; Extensions/project live connector and coverage details; JetBrains/Neovim build-from-source wording; docs updated; real clean-machine Tauri install + live diagnostics remains open |
| 2026-12-27 | P0.1-P0.6 merged (PR #48) and fresh-data real-UI verified | `d1e698f` (merge of #48) | Real debug Tauri UI via CDP on isolated fresh `LOCALAPPDATA` with real VS Code CLI/extension: Not collected/Not scored → Installed → Connected 100/100 → Stale/Not scored after editor close; CI green; workspace/desktop fmt, Clippy, tests, IPC smoke, browser UI smoke, and conformance | P0 work and DoD checked; verification was Windows dev machine with real installed VS Code, not a clean OS |
| 2026-12-27 | P1.1-P1.6 merged (PR #49) and fresh-data real-UI verified; clean-machine DoD item remains open | `9f4b395` (merge of #49), `ed94ef1` (test portability fix) | CI green on Linux/macOS/Windows incl. Rust, desktop packages, install smoke; `node tests/connector-conformance.mjs` passed locally with Neovim 0.13.0 and Temurin JDK 21; real debug Tauri UI + real VS Code CLI/extension verified bundled v0.1.0, app Install → Installed, live connected extension 0.1.0, connected clean 100/100, stale/reconnect after closing VS Code, and no-CLI bundled-path instructions; mocked-IPC Chromium smoke covers all states | P1.1-P1.6 and DoD items 2-4 checked; clean-machine/new-user proof and app-initiated workspace open/reconnect remain open, and published `v0.1.0-preview.1` predates the flow |
| 2026-12-28 | P2.1, P2.4, P2.5 done; P2.2/P2.3 partial; P2.6/P2.7 and signed auto-install open (PR #51) | `feature/p2-install-update-trust` | Desktop/storage/update Rust tests incl. tampered-artifact and migration preservation; `node --test tests/coverage-state.test.mjs tests/connector-packaging.test.mjs tests/version-display.test.mjs`; `node tests/connector-ui-smoke.mjs`; desktop `npm run build`; real debug Tauri UI via CDP with isolated fresh `LOCALAPPDATA` and loopback release fixture on Windows verified About runtime version/channel/platform, no requests before explicit check, up-to-date, available notes/size/SHA-256/links, download progress, SHA-256-verified ready state with manual instructions and no execution, file-manager reveal, tampered payload rejection with leftover cleanup, HTTP 500 error state, and restored ready state | Manual-only update check + checksum-verified download implemented; no signed auto-install, no published update run, no installer-over-installer data-preservation run, no per-OS clean-install record; published `v0.1.0-preview.1` predates the UI. Decisions D3 (unsigned preview), D7 (Windows x86_64 + Linux x86_64 only; exclude macOS), D8 (manual-only check) recorded. |
| 2026-12-29 | P3.1-P3.6 and P4.1-P4.6 implemented in source (P3/P4 remaining DoD items open; pending commit/merge) | `main` working tree (uncommitted) | `cargo fmt --all -- --check`; workspace and desktop `cargo clippy ... -D warnings`; `cargo test --workspace --locked`; desktop `cargo test --locked` (98 passed, 2 ignored); `node --test tests/coverage-state.test.mjs tests/connector-packaging.test.mjs tests/version-display.test.mjs`; `node tests/connector-ui-smoke.mjs`; `node tests/ipc-smoke.mjs`; `node tests/cli-e2e.mjs`; `node tests/connector-conformance.mjs`; `node tests/plugin-schema-smoke.mjs`; desktop `npm run build`/`tsc --noEmit`; debug desktop build; real debug Tauri UI via CDP on Windows verified task catalog (npm/Cargo), npm start/port attribution/Open-in-browser/status bar/log persistence/restart/failure exit 3/Cargo run exit 0/global Services/Stop/project-removal port cleanup/app-shutdown cleanup, open-in-editor fixed arguments from dashboard/diagnostics/preview/Git, file-manager fallback when editor CLIs hidden, staged/unstaged/untracked/binary/truncated diffs, read-only Monaco toggle, Back/Close, inspection-only Git copy, and Metadata Search labels/scope | Implemented: fresh-catalog task validation with fixed-argument adapters (package manager detection; Cargo/Go/Make/Composer), global services UI/status bar/session logs, descendant-PID port attribution, validated loopback Open-in-browser, bounded per-file Git diffs, validated editor handoff with file-manager fallback and clipboard copy, inspection-only Git, Metadata Search renaming/scope copy. Caveats: real pnpm/Yarn/Bun/Go/Make/Composer toolchains and cross-OS real-UI runs unverified locally; clipboard-on-both-launch-failure covered by unit/mocked-IPC tests only; P3 package-manager DoD and P4 clean-machine DoD remain open; P2 signed/auto-install and published-update gaps remain parked. |
| 2026-12-29 | P3 package-manager DoD closed with real local toolchains; P4 clean-machine item still open | `main` working tree (uncommitted) | Installed pnpm 12.31.0, Yarn 1.22.22, Bun 1.5.0, Go 1.27.5, GNU Make 4.4.1, PHP 8.6.1, Composer 2.11.4 locally; `cargo fmt --all -- --check`; workspace/desktop `cargo clippy ... -D warnings`; `cargo test --workspace --locked`; desktop `cargo test --locked` (99 passed, 2 ignored; real npm/pnpm/Yarn/Bun/Go/Make/Composer smoke exercised); `node --test tests/coverage-state.test.mjs tests/connector-packaging.test.mjs tests/version-display.test.mjs`; `node tests/ipc-smoke.mjs`; `node tests/cli-e2e.mjs`; `node tests/connector-conformance.mjs`; `node tests/plugin-schema-smoke.mjs`; `node tests/plugin-cli-e2e.mjs`; `node tests/connector-ui-smoke.mjs`; desktop `npm run build`; second real debug Tauri UI via CDP on Windows verified real pnpm/Yarn/Bun/Go/Make/Composer task catalogs, smoke tasks exiting 0 with marker output and Recent exit rows, long-running pnpm/Yarn/Bun HTTP tasks with port attribution and Stop freeing the port, and clean project removal | P3 DoD now checked: pnpm/Yarn/Bun projects launch without npm and non-Node tasks run from the app. Latest real-UI rerun used a separately identified debug build to avoid the concurrently running dev app's single-instance lock and skipped only the external named-pipe diagnostics publish subtest because the dev app held the fixed pipe (covered by the earlier same-day real-UI run). Still open: P4 clean-machine proof, clipboard copy-path on both launch failures (mocked-IPC/unit tested), non-Windows real-UI runs, and parked P2 signed/auto-install and published-update gaps. |
| 2026-12-31 | Security extension platform and unified scan implemented and real-UI verified on Windows (pending commit/merge) | `feature/security-extension-platform` working tree (uncommitted) | `cargo fmt --all -- --check`; workspace/desktop `cargo clippy ... -D warnings`; `cargo test --workspace --locked -j 2`; desktop `cargo test --locked` (99 passed, 2 ignored); `node scripts/build-internal-plugins.mjs`; `node tests/plugin-schema-smoke.mjs`; `node tests/plugin-cli-e2e.mjs`; `node tests/connector-ui-smoke.mjs`; `node tests/cli-e2e.mjs`; `node --test tests/coverage-state.test.mjs tests/connector-packaging.test.mjs tests/version-display.test.mjs`; desktop `npx tsc --noEmit` and `npm run build`; real debug Tauri UI via CDP with isolated identifier and fresh `LOCALAPPDATA` verified Extensions install/grants/audit/copy, unified Security view scan with built-in + `security-xss` findings/rules/redaction, disabled and not-granted opt-outs without scan audit, tampered-package failed source with partial coverage and bounded failed scan audit, and project Security tab restored-package scan | Unified bounded built-in + extension security scan (`developaa-security`, plugin security contributions/capabilities, scan-mode worker limits, host-validated/attributed findings, `security-xss` third internal plugin with five XSS rules, desktop `scan_project_security`, local CLI `security scan` with IPC/local-Core workspace resolution); UI reports per-source coverage truthfully; schemas/docs/roadmap updated. P5/P6 remain open; no P5/P6 checkboxes closed. Real Tauri UI verification was on Windows only with an isolated verify build (does not disturb the running dev app); clean-machine and non-Windows real-UI remain unverified. |
| 2027-01-02 | P5.1-P5.5 daily confidence and truthful limits implemented and real-UI verified on Windows (pending commit/merge) | `feature/p5-daily-confidence` working tree (uncommitted) | `cargo fmt --all -- --check`; workspace/desktop `cargo clippy ... -D warnings`; `cargo test --workspace --locked -j 2`; desktop `cargo test --locked`; `node scripts/build-internal-plugins.mjs`; `node tests/plugin-schema-smoke.mjs`; `node tests/plugin-cli-e2e.mjs`; `node tests/cli-e2e.mjs`; `node tests/connector-ui-smoke.mjs`; `node --test tests/coverage-state.test.mjs tests/connector-packaging.test.mjs tests/version-display.test.mjs`; desktop `npm run build`/`tsc --noEmit`; real debug Tauri UI via CDP with isolated identifier and fresh `LOCALAPPDATA` verified mismatch and missing requirement guidance/copy, project Environment/Dependencies coverage limits (no nested-manifest leakage), Settings runtime facts/copy/persisted service-log preference, uncollected dashboard/status live region, and palette shortcut guard/Escape | P5.1-P5.5 and all P5 DoD items checked. Limits recorded: probes are PATH-only and never activate version managers; dependency inventory is root-only and never installs/upgrades; folder-open actions covered by Rust/mocked-IPC tests; connector setup remains VS Code-family install plus build-from-source others; update checks remain manual-only; real-UI verification was Windows-only and a manual screen-reader pass was not run. |

---

## 8. Definition of done for every item

- [ ] The behavior exists in Rust/TypeScript and is visible through the real
      desktop UI, not simulated in frontend state.
- [ ] Unit or integration tests cover the happy path and failure/disconnected
      states.
- [ ] Empty, loading, error, stale, and unavailable states are truthful and
      actionable.
- [ ] Bound checks remain intact (paths inside registered roots, bounded
      output/size, no shell interpolation, timeouts where applicable).
- [ ] `FEATURES.md`, `Roadmap.md` limitations, and user-facing docs are updated
      to match reality.
- [ ] The item was exercised manually or through a UI-level automated test on
      at least one supported desktop OS; cross-platform impact is noted.
- [ ] No new fake data, placeholder results, hardcoded versions, or claims
      that a future feature already works.

---

## 9. Evidence map (where the gaps live)

Useful starting points when picking up an item:

| Gap | Primary locations |
| --- | --- |
| Diagnostics only from connectors | `crates/developaa-core/src/core.rs` (`publish_diagnostics`, snapshots), `crates/developaa-analysis/src/analyzer.rs` |
| 100/100 and "clean" with no data | `crates/developaa-analysis/src/analyzer.rs` (`health_score`), `apps/desktop/src/views/DashboardView.tsx` |
| Unbundled VSIX and install command | `apps/desktop/src/views/OnboardingView.tsx`, `apps/desktop/src/views/ExtensionsView.tsx`, `apps/desktop/src-tauri/tauri.conf.json`, `docs/release/README.md` |
| Script runner hardcoded to npm | `apps/desktop/src-tauri/src/lib.rs` (`script_command`, `resolve_script_root`, `start_project_script`), `apps/desktop/src/views/project/ProjectServicesTab.tsx`, `crates/developaa-environment/src/environment.rs` |
| Git read-only and no diff | `crates/developaa-git/src/collector.rs`, `apps/desktop/src/views/ProjectView.tsx` (Git tab) |
| Search indexes metadata only | `apps/desktop/src-tauri/src/search.rs`, `apps/desktop/src/views/SearchView.tsx` |
| Read-only source preview | `apps/desktop/src-tauri/src/lib.rs` (preview command), `apps/desktop/src/views/ProjectView.tsx` |
| Release and update gaps | `docs/release/README.md`, `docs/release/auto-update.md`, `apps/desktop/src/views/SettingsView.tsx`, `.github/workflows/release.yml` |
| Missing UI end-to-end coverage | `tests/installed-app-smoke.mjs`, `.github/workflows/ci.yml` |
