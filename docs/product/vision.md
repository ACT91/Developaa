# Product and technical vision

**One Environment. Every Developer Workflow.**

> **Document status:** This is a product and technical direction document, not a
> description of shipped functionality. The current `0.1.0` codebase implements
> a narrow Project Intelligence slice: a VS Code metadata connector, an
> authenticated local Rust engine, Sled persistence, a Tauri/React desktop
> dashboard, and a scoped read-only source viewer. The eight capability areas
> below are proposed product surfaces.
> Items marked **planned** or **proposed** are not implemented. No dates,
> delivery commitments, benchmarks, or screenshots are implied.

## 1. Positioning

Developaa is a local-first developer environment. It is not another IDE, a cloud
developer portal, or a hosted AI service. It is the shared local layer that
connects the tools a developer already uses and gives them one project context.

"One Environment" means one place where the developer can understand:

- what the project is and how it is structured;
- what is broken in the editor right now;
- which runtime, toolchain, and services the project needs;
- what the API and data layers look like during development;
- what changed in git and why it matters;
- what the logs and local services are doing;
- which dependencies and security findings need attention;
- what context is available to an AI assistant, with explicit consent.

"Every Developer Workflow" does not mean replacing every specialist tool. It
means giving the specialist workflows a shared local home, a common project
identity, and a consistent privacy boundary.

## 2. The fragmentation problem

### 2.1 The daily reality

A full-stack workflow is not one tool. It is a collection of tools with separate
state:

| Question | Where the answer usually lives today |
| --- | --- |
| Which diagnostics block this workspace? | The IDE problems panel |
| Is the API running on the expected runtime? | A version manager, terminal, or container shell |
| What did this request actually return? | An API client with its own collections and environments |
| Which table or migration backs this field? | A database client with its own connection profile |
| Why did the service restart? | A terminal, container dashboard, or log file |
| Is this dependency vulnerable? | A scanner or package-manager audit output |
| What changed since the last working state? | A git client, IDE source control view, or terminal |
| What should I change next? | An AI chat after manually copying context from several tools |

Each tool may be excellent on its own. The problem is the seams between them.
Configuration is duplicated. Credentials live in separate stores. History is
fragmented. A project has several identities: an IDE workspace, a compose
project, a database name, an API collection, a git repository, and a cloud
project. Cross-tool questions require manual reconstruction.

### 2.2 A concrete scenario

A developer is working on a TypeScript storefront backed by a Node.js API,
PostgreSQL, Redis, and a Docker Compose stack. A checkout request fails.

1. The IDE shows a TypeScript diagnostic in the storefront. It is a symptom, not
   the cause.
2. The terminal shows the API container restarting. The reason is buried in log
   output from another service.
3. The API client shows a 500 response, but its environment points at a stale
   local port.
4. The database client has the right schema, but the developer is not sure
   whether the running migration matches the branch.
5. The git client shows a large diff, but not which changed file is relevant to
   the failing request.
6. A dependency scanner reports an advisory, but not whether the affected
   package is reachable from the failing path.
7. The AI assistant receives a manually assembled summary and cannot see the
   local runtime or request state at all.

The developer spends time reconstructing context rather than fixing the problem.
No single tool is responsible for the whole picture. A shared local environment
could be.

### 2.3 Why existing categories do not solve it

- **IDE built-ins** are excellent inside one editor and one workspace, but they
  do not own runtime management, API collections, database browsing, service
  logs, or dependency triage across tools.
- **Cloud developer portals** provide a shared view, but require accounts,
  network access, and data movement that many developers do not want for local
  work.
- **Point tools** solve one category well, but each adds another configuration
  surface and another place where project context can drift.
- **AI coding assistants** are powerful inside a conversation, but context is
  usually assembled manually and is disconnected from local runtime and service
  state.

Developaa's opportunity is not to win each category. It is to make the local
project context shared, inspectable, and privacy-preserving across categories.

## 3. Product principles

1. **Local-first by default.** The core workflows must run on the developer's
   machine without an account or a cloud dependency.
2. **One local source of truth.** Projects, diagnostics, git state, activity, and
   future capability data should attach to the same project identity.
3. **Evidence over magic.** Health scores and summaries should be explainable.
   The current health score is a triage aid, not a quality verdict.
4. **Thin integrations, not lock-in.** IDE connectors and future plugins should
   adapt existing tools rather than fork or replace them.
5. **Explicit boundaries.** Metadata collection, source viewing, network access,
   and AI context should each have a documented boundary.
6. **Offline-safe presentation.** Fonts, icons, and the source viewer are bundled
   with the desktop app. No CDN is required at runtime.
7. **Progressive delivery.** Ship a narrow, real vertical slice before expanding
   into new capability areas.
8. **Developer ownership.** The developer should be able to inspect, export, and
   delete local data. No hidden telemetry.

## 4. The three experiences

| Experience | Status | Primary job |
| --- | --- | --- |
| **Desktop** | Available in a narrow form | The local command center for project intelligence, and the future home for environment, API, database, logs, security, and AI surfaces. |
| **CLI** | Planned | Scriptable, headless access to the same local engine for terminals, automation, and repeatable checks. |
| **IDE integrations** | VS Code available; JetBrains and Neovim planned | Thin, native collectors that publish metadata and invoke desktop-owned workflows without embedding the engine. |

### 4.1 Desktop

The desktop is the reference experience. It embeds the Rust core and IPC server,
so it can run without a separate service. It is responsible for presentation,
navigation, and the read-only source viewer.

Current desktop scope:

- dashboard with project health and priority issues;
- project list and project detail views;
- diagnostics and git views;
- settings and runtime status;
- live updates from the core;
- a read-only local source viewer;
- a VS Code-like shell with an activity bar, explorer, tabs, bottom panel,
  status bar, and command palette.

Planned desktop scope is described in section 9. The desktop is not a full IDE
and does not aim to replace one.

### 4.2 CLI

There is no task-oriented CLI binary today. `developaa-daemon` is a long-running
headless core, not a command-line client.

The planned CLI would expose the same local engine for:

- quick status and project summaries;
- diagnostics and git checks in a terminal;
- daemon lifecycle and connection diagnostics;
- machine-readable JSON output and meaningful exit codes;
- automation that should not open a desktop window.

The CLI should call the local API rather than reading the Sled database
directly. It should follow the same privacy boundaries as the desktop. Section
13 describes a proposed command shape; none of it is implemented.

### 4.3 IDE integrations

VS Code is available today as a metadata collector. It:

- discovers the runtime handshake file;
- connects to the named pipe or Unix domain socket;
- authenticates with the per-run token;
- registers the primary workspace;
- publishes diagnostics, git state, and active-editor activity.

It does not read source contents. JetBrains and Neovim connectors are planned.
They should follow the same thin, push-based model rather than embedding a
second analysis engine.

## 5. The eight proposed capability areas

The table gives the honest status. Only Project Intelligence has a shipped
subset; Git Workspace has a shipped status view but not a full workflow. The
other areas are planned or proposed and have no implementation in the
repository.

| # | Capability area | Status | Current reality |
| --- | --- | --- | --- |
| 1 | Project Intelligence | Available subset | Dashboard, diagnostics, git status, activity, health score, project views |
| 2 | Environment & Runtime Manager | Planned | No runtime discovery, environment profiles, service control, or process manager |
| 3 | API Inspector | Planned | No HTTP client, collections, environments, or request history |
| 4 | Database Inspector | Planned | No database drivers, schema browser, or query surface |
| 5 | Git Workspace | Available subset | Git status only; no staging, commit, branch, or history workflow |
| 6 | Logs & Service Monitoring | Planned | No log tailing, service health, or lifecycle control |
| 7 | Security & Dependency Intelligence | Planned | No dependency inventory, advisory engine, or security scanner |
| 8 | AI Development Assistant Integration | Planned | No AI provider, context assembly, or assistant surface |

### 5.1 Project Intelligence

**Status: available subset.**

Project Intelligence is the current product. The core maintains a project
registry, normalized diagnostics, git status, editor activity, and an explainable
health score. The dashboard surfaces the highest-severity issues across projects;
the project view provides detail and filters.

Planned expansion:

- historical trends rather than only the latest snapshot;
- cross-project dependency and ownership context;
- "what changed" summaries tied to git and diagnostics;
- a richer project model that future capability areas can attach to.

The health formula and method tables belong in the architecture documentation,
not in this vision document.

### 5.2 Environment & Runtime Manager

**Status: planned. No process manager exists today.**

The intended scope is to discover the runtimes a project needs, show which
versions are active, and make environment configuration visible next to the
project. This could include language runtimes, package managers, environment
variable profiles, and local service definitions.

The boundary matters:

- discovery should be read-only until the user explicitly starts or changes
  something;
- environment variables and credentials must not be collected silently;
- service lifecycle operations would be explicit local actions;
- no cloud environment or remote container orchestration is assumed.

This area is not implemented. The current core does not scan for runtimes or
manage processes.

### 5.3 API Inspector

**Status: planned. No API client exists today.**

The intended scope is a local request workspace: compose a request, choose an
environment, inspect the response, and keep a local history. It should attach
requests and environments to the same project identity used by the rest of
Developaa.

Open design questions include:

- which protocols to support first;
- how collections are stored and exported;
- how secrets in environment files are referenced without copying them into
  logs or snapshots;
- how to make outbound requests visible and explicit.

Any network request is an explicit user action, not background telemetry. No API
inspector, HTTP client, or request store is present in `0.1.0`.

### 5.4 Database Inspector

**Status: planned. No database drivers exist today.**

The intended scope is a local database workspace: connection profiles, schema
browsing, and safe queries tied to the current project. A read-only first version
would be the least risky starting point.

This area has no implementation. In particular:

- SQLite is not the current storage engine; Sled is.
- SQLite is a planned evolution of Developaa's own persistence, not evidence of a
  database inspector.
- There are no PostgreSQL, MySQL, SQLite, or other database drivers in the
  current workspace.

### 5.5 Git Workspace

**Status: available subset (status only).**

Today the core collects `git status --porcelain=v2` data: branch, upstream,
ahead/behind, change counts, and changed paths. The desktop presents that state.

A fuller Git Workspace is planned but not implemented. Candidate scope includes
staging and commit workflows, branch and history views, and conflict context.
It should remain a local git client, not a hosted code-review service.

### 5.6 Logs & Service Monitoring

**Status: planned. No log viewer or process manager exists today.**

The intended scope is to attach local log sources and service health to a
project, then show recent output and failures in one place. Combined with the
Environment & Runtime Manager, this could eventually include explicit start,
stop, and restart actions.

The current codebase does not tail logs, inspect containers, manage processes,
or collect service state. This is a proposed direction, not a hidden feature.

### 5.7 Security & Dependency Intelligence

**Status: planned. No security engine exists today.**

The intended scope is dependency inventory, advisory context, and triage that
helps a developer decide what matters in the current project. It should connect
a finding to the affected package, project, and relevant change rather than
producing another isolated report.

Important constraints:

- vulnerability data may require a network feed; if so, it must be an explicit,
  documented, opt-in path;
- secret detection must not persist the secret it finds;
- findings should be explainable and linked to evidence;
- no security engine, scanner, advisory cache, or SBOM generator is implemented
  today.

### 5.8 AI Development Assistant Integration

**Status: planned. No AI feature exists today.**

The intended scope is a provider-agnostic integration that can receive context
the developer explicitly selects: a project summary, a diagnostic, a diff, a
request/response pair, a schema, or a log excerpt. The assistant should not
silently receive the whole workspace.

Constraints:

- context selection is explicit and visible;
- source contents are not uploaded by default;
- local models and remote providers could both be supported in principle, but
  the network boundary must be clear;
- no model provider is bundled, and no assistant surface exists in `0.1.0`.

## 6. How the components work together

### 6.1 One project identity

The project registry is the anchor. Every current and proposed capability
attaches to a workspace ID:

```
                 ┌─────────────────────────────┐
                 │ Project registry            │
                 │ workspace ID · root · stack │
                 └──────────────┬──────────────┘
                                │
      ┌───────────────┬─────────┼─────────┬────────────────┐
      │               │         │         │                │
 Diagnostics       Git      Activity   Runtime         Future adapters
 (available)    (available) (available) (planned)   (API · DB · logs · security)
```

The core normalizes and stores the current metadata, computes summaries, and
emits events. Presentation clients subscribe to the same event stream. Future
capability adapters should follow the same pattern: collect scoped local data,
attach it to the project, and publish changes through the core rather than
inventing a second state layer.

### 6.2 The current flow

1. The desktop or daemon starts the core, opens Sled, binds the local endpoint,
   and writes `runtime.json`.
2. The VS Code extension reads the handshake, connects, and authenticates.
3. The extension registers the workspace and publishes diagnostics, git state,
   and activity.
4. The core normalizes and updates in-memory state, persists affected records,
   and emits a `CoreEvent`.
5. The Tauri bridge forwards the event to the webview on `developaa://event`.
6. The React UI refreshes the dashboard or project view.

This is the only implemented capability flow. The read-only source viewer is a
separate desktop path, described next.

### 6.3 The source-viewer path

The source viewer is not part of the connector protocol. It is a desktop-only,
on-demand path:

```
User opens a source reference
        │
        ▼
React view invokes read_project_source
        │
        ▼
Tauri command validates:
  registered project root · path containment · deny list
  size limit · UTF-8 · binary check
        │
        ▼
One file's text is returned to the webview
        │
        ▼
Monaco displays it read-only
```

The contents are not sent to the extension, not written to Sled, and not
uploaded. The command is intended to be the only desktop command that touches
the filesystem. See [security/privacy.md](../security/privacy.md) for the full
policy.

### 6.4 Future capability flows

Future adapters would follow the same local pattern, but each introduces a new
trust boundary:

- an environment adapter reads runtime versions and project configuration;
- an API inspector stores request collections and sends explicit requests;
- a database inspector holds connection profiles and runs explicit queries;
- a log adapter tails local sources and holds a bounded buffer;
- a security adapter inventories dependencies and matches advisories;
- an AI integration assembles explicitly selected context.

None of these adapters exist. They are listed here to show the intended shape,
not to imply that the architecture already supports them.

## 7. Five architecture layers

The layers describe responsibilities, not separate processes. The desktop can
embed several layers in one binary.

| Layer | Responsibility | Current implementation | Planned or proposed |
| --- | --- | --- | --- |
| 1. Experience | What the developer interacts with | Desktop; VS Code connector; headless daemon | CLI; JetBrains/Neovim connectors |
| 2. Local interface | How experiences talk to the engine | JSON-RPC 2.0 over named pipe/Unix socket; four Tauri commands | Plugin API; richer client SDKs |
| 3. Intelligence | Domain state and analysis | Rust core: registry, diagnostics, git, activity, analysis | Broader project graph and history |
| 4. Capability | Scoped adapters for adjacent workflows | None beyond Project Intelligence | Environment, API, database, logs, security, AI |
| 5. Platform | Runtime, storage, paths, packaging | Tokio, Sled, platform directories, Tauri 2 | SQLite evolution; installer/release automation |

### 7.1 Experience layer

The desktop is the reference presentation layer. The VS Code extension is a
collector, not a presentation layer. The CLI is planned. JetBrains and Neovim
connectors are planned. All experiences should share the same project identity
and the same local policy.

### 7.2 Local interface layer

The current interface is newline-delimited JSON-RPC 2.0 over a local transport:

- Windows named pipe `\\.\pipe\developaa`;
- Unix domain socket in the runtime directory, with user-only permissions;
- an `initialize` handshake with a per-run token;
- no TCP listener.

The desktop webview has a separate, small Tauri command surface:

- `get_dashboard`
- `get_project`
- `get_runtime_status`
- `read_project_source` (scoped, read-only source viewer)

The first three are read-only queries. The fourth is a read-only file read with
containment checks. It is not exposed over JSON-RPC to IDE connectors. There is
no HTTP service and no remote API.

A plugin API is planned but not implemented. It would sit behind the Plugin Host
described in section 11, with its own versioned capability and trust model; it is
not part of the current JSON-RPC or Tauri command surface.

### 7.3 Intelligence layer

The Rust core owns:

- the project registry and manifest-based language/framework detection;
- diagnostic normalization, deduplication, and size limits;
- git status collection and parsing;
- editor activity;
- analysis summaries, health scoring, and dashboard aggregation;
- the event stream and persistence orchestration.

Analysis stays in Rust so every experience sees the same result. React presents
results; it does not reimplement health scoring.

### 7.4 Capability layer

This is the planned expansion layer. Each capability should be a scoped adapter
with:

- a clear data contract;
- an explicit local storage policy;
- a permission boundary;
- a way to attach data to a workspace;
- an event or query surface for the desktop and CLI.

No capability adapters beyond the current Project Intelligence modules exist.
The layer is a design direction, not a current subsystem.

### 7.5 Platform layer

The platform layer provides:

- the Tokio async runtime;
- Sled persistence today;
- platform-specific data and runtime paths;
- the runtime handshake and transport isolation;
- Tauri 2 packaging.

SQLite is a planned storage evolution. It is not a current dependency, and no
migration has been implemented. The platform layer is also where future
installers, update mechanisms, and signing would live; none of that is complete
today.

## 8. IDE integration strategy

### 8.1 Thin connectors

Connectors should stay thin, stateless, and push-based:

- use native IDE APIs for diagnostics, workspace state, and git metadata;
- authenticate to the local core;
- publish bounded metadata;
- reconnect with backoff;
- expose per-signal controls;
- never read source contents.

This keeps the analysis logic in one place and makes a new connector a protocol
adapter rather than a new product.

### 8.2 Connector status

| IDE | Status | Notes |
| --- | --- | --- |
| VS Code | Available | Metadata collector; no source contents |
| JetBrains | Planned | Would require a native plugin; no code exists |
| Neovim | Planned | Would require a Lua plugin or equivalent; no code exists |

JetBrains and Neovim are not "coming soon" in a release sense. They are planned
integrations with no implementation in the repository.

### 8.3 Source handling

The extension never reads source contents. The desktop may read a single local
file on demand for its read-only viewer. These are separate paths:

- **Connector path:** metadata only, over authenticated JSON-RPC.
- **Desktop viewer path:** one file, local, on demand, inside a registered root,
  through a Tauri command, never persisted or uploaded.

A new connector must not infer that the desktop viewer gives it permission to
read source. The viewer is a desktop capability, not a protocol capability.

### 8.4 Trust and workspace support

The VS Code extension declares limited support for untrusted workspaces and only
activates where workspace trust is granted, because it reads project metadata and
git state. Future connectors should make the same trust decision explicit.

### 8.5 What the strategy avoids

- Forking the IDE or shipping a custom editor.
- Replacing language servers or native diagnostics.
- Reading source buffers for "better analysis" without an explicit boundary.
- Requiring a cloud account to connect an editor.

## 9. Desktop UX structure

### 9.1 Current shell

The desktop uses a VS Code-like information architecture rather than a generic
marketing dashboard:

- title bar and window controls;
- activity bar for primary sections;
- workspace explorer and project navigation;
- editor-style tabs with back/forward history;
- main content area for dashboard, projects, project detail, diagnostics, git,
  extensions, and settings;
- resizable bottom panel;
- status bar with runtime and collection state;
- command palette;
- light and dark themes;
- consistent empty, loading, and error states.

The UI is built with React 19, Tailwind CSS v4, shadcn/ui-style components,
Radix primitives, and `lucide-react`. Fonts, icons, and Monaco are bundled with
the frontend; no CDN is required at runtime.

### 9.2 Read-only source viewer

The viewer is available in the desktop and is intentionally not an editor:

- a source reference opens a read-only Monaco tab;
- the file is read on demand through the scoped Tauri command;
- Monaco has no save path;
- sensitive, dependency, and build files are denied;
- files outside a registered project root are denied;
- contents are not persisted or uploaded.

The viewer exists to connect a diagnostic or project file path to the relevant
local source without turning Developaa into an IDE.

### 9.3 Planned capability surfaces

These are proposed and do not exist in the current navigation:

- Environment panel: runtimes, toolchains, environment profiles, service state.
- API workspace: collections, environments, request/response inspection.
- Database workspace: connections, schemas, queries.
- Logs and services: local log streams and service health.
- Security and dependencies: inventory, advisories, triage.
- AI assistant panel: explicit context selection and provider configuration.

The current navigation also includes an Extensions view. It is a UI concept only:
the catalog is local and illustrative, with no install, download, or execution
path. It previews the marketplace and Developer Center described in section 11.

All planned surfaces should reuse the shell, project identity, and status
vocabulary rather than becoming separate apps with separate navigation.

### 9.4 Interaction principles

- Keyboard-first: command palette and shortcuts for common navigation.
- Project context always visible: the current workspace should be unambiguous.
- Progressive disclosure: summary first, evidence on demand.
- Explainable states: health and findings should say what produced them.
- No silent network: any request, feed, or model call must be visible.
- No dead ends: empty and error states should explain the next action.

## 10. Proposed frontend and backend stack

### 10.1 Current frontend

| Concern | Choice | Status |
| --- | --- | --- |
| UI runtime | React 19 + TypeScript | Current |
| Build | Vite 5 | Current |
| Styling | Tailwind CSS v4 via `@tailwindcss/vite` | Current |
| Components | shadcn/ui-style components checked into the repo; Radix primitives | Current |
| Icons | `lucide-react` | Current |
| Fonts | `@fontsource` Inter and JetBrains Mono | Current |
| Source viewer | Monaco Editor, read-only, locally bundled, lazy-loaded | Current |
| Desktop shell | Tauri 2 | Current |
| State | React context and reducers | Current |

The UI does not load fonts, icons, or Monaco from a CDN. The desktop is intended
to render correctly offline. `npm install` and the first Rust build may require
package/crate registry access; runtime presentation does not.

`shadcn/ui` is used as a component pattern, not as a hosted runtime dependency.
Components are checked into the repository and composed with Radix primitives.
Only the primitives actually needed by the current UI are present.

### 10.2 Current backend

| Concern | Choice | Status |
| --- | --- | --- |
| Language | Rust 2021 workspace | Current |
| Async runtime | Tokio | Current |
| Serialization | serde / serde_json | Current |
| IPC | JSON-RPC 2.0 over named pipe/Unix socket | Current |
| Storage | Sled | Current |
| Desktop bridge | Tauri 2 commands and events | Current |
| Connectors | VS Code extension | Current |

The core is a library, not a service with an HTTP API. The desktop embeds it;
the daemon runs it headlessly. Both use the same storage and are mutually
exclusive because Sled holds an exclusive lock.

### 10.3 Planned backend evolution

- SQLite as a storage evolution, with a migration path from Sled. This is
  planned, not implemented.
- Capability crates for environment, API, database, logs, security, and AI
  integration. None exist today.
- A Plugin Host with versioned capability contracts and a WASM-first sandbox.
  Planned; no host, loader, sandbox, or SDK exists.
- Expanded metrics/history models. Planned; no historical trend store exists.

### 10.4 Why this stack

- Rust keeps collection, normalization, analysis, and persistence in one
  predictable local engine.
- Tauri keeps the desktop small and uses the platform webview while allowing a
  narrow command surface.
- React and Tailwind support a dense, keyboard-friendly developer UI.
- Bundled assets keep the app offline-safe and avoid supply-chain surprises from
  runtime CDNs.
- JSON-RPC over local transports avoids opening a network port and keeps
  connector implementations simple.

These are engineering choices, not performance claims. No benchmark numbers are
provided.

## 11. Extensions and plugin platform

### 11.1 Status

There is no plugin system today. There is no manifest parser, plugin host, WASM
sandbox, permission prompt, signing pipeline, registry, marketplace, SDK, or
public extension API. The desktop includes an Extensions view that presents an
illustrative catalog. It does not install or execute anything, and its listings
are concepts rather than published packages.

The platform below is the intended direction. It is **planned** unless a
specific decision is labeled **proposed**. Nothing in this section describes
shipped behavior.

### 11.2 Integrations, development extensions, and plugins

Developaa distinguishes two kinds of extensibility:

- **Integrations** connect an existing external tool or service to the workspace
  context. They adapt the tool; they do not replace it.
- **Plugins** add functionality the core does not ship: new views, analysis,
  automation, protocols, or workflow surfaces. Development extensions are
  plugins with a language, framework, or platform focus.

Both use the same manifest, permission, signing, and lifecycle model. The
distinction is for users and marketplace reviewers; it is not a second runtime.

The product groups extensions into three categories:

| Category | Purpose | Examples |
| --- | --- | --- |
| **Tool integrations** | Bring external services into project context | Docker, GitHub, Supabase, PostgreSQL, Redis, Kubernetes |
| **Development extensions** | Add language, framework, and platform intelligence | Laravel, Flutter, React, Django, Rust, .NET |
| **Custom functionality plugins** | Introduce new tools and workflow surfaces | API testing, complexity analysis, deployment, database migrations, log visualization, AI workflow |

Not every capability area should become a hard-coded core module. Stable,
versioned capability contracts let the ecosystem add depth while the core keeps
ownership of project identity, storage, permissions, and lifecycle.

### 11.3 Marketplace experience

The planned extension marketplace includes:

- **Discover** — searchable listings by category, publisher, capability, and
  compatibility.
- **Installed** — enabled state, granted permissions, version, update channel,
  and uninstall controls.
- **Updates** — compatible updates, permission changes that require re-approval,
  and pinned or deferred updates.
- **My Extensions** — packages the developer publishes, with version history and
  review state.
- **Categories** — tool integrations, development extensions, and custom
  functionality plugins.
- **Developer Center** — SDK, manifest, CLI, validation, and publishing
  documentation.

Every listing should show at least:

- name, publisher, summary, and category;
- version and Developaa API compatibility;
- declared permissions, with high-risk permissions emphasized;
- source repository and license;
- publisher and package verification state;
- reviews and ratings once a reviewed marketplace exists.

The current desktop view uses this structure as a concept preview. It has no
live registry, no download path, and no working install action. The view is
labeled as a planned direction in the UI.

### 11.4 SDK, manifest, and CLI

The planned developer surface is:

- official SDK: `@developaa/sdk`;
- entry point: `definePlugin`;
- a manifest file with identity, publisher, version, API version, runtime,
  permissions, and contributions;
- CLI commands: `developaa plugin init|create|dev|validate|build|publish`.

Illustrative manifest shape; fields are proposed and not final:

```json
{
  "id": "com.example.docker-monitor",
  "name": "Docker Monitor",
  "version": "1.0.0",
  "publisher": "example",
  "apiVersion": "1",
  "runtime": "wasm",
  "permissions": ["docker.read", "docker.logs"],
  "contributes": {
    "views": [{ "id": "docker", "title": "Docker" }]
  }
}
```

Rules for the developer surface:

- Plugins depend on public, versioned capabilities, never on internal Rust or
  React implementation details.
- A plugin declares the API compatibility range it supports; the host refuses
  incompatible packages with an actionable error.
- `validate` checks the manifest, permission declarations, compatibility, and
  contribution conflicts before build or publish.
- `build` produces a signed, integrity-checked package.
- `publish` submits to the marketplace review pipeline rather than pushing
  directly to users.
- SDK samples and the manifest specification are part of the public product
  surface, not an internal afterthought.

None of these commands, packages, or schemas exists today.

### 11.5 Plugin Host and security model

All plugin capabilities go through a **Plugin Host**. Plugins do not receive raw
Tauri commands, arbitrary filesystem paths, credentials, or the local IPC token.

The proposed isolation and governance model is:

- **WASM/Wasmtime by default.** Plugins run in a capability-scoped sandbox with
  no ambient filesystem, process, or network access.
- **Trusted native plugins in a separate process.** Native code is an explicit
  exception, reviewed and isolated outside the desktop process.
- **Capability mediation.** The host exposes versioned capabilities; every call
  is permission-checked and attributable to a plugin.
- **Permission approval.** Permissions are granted explicitly at install time
  and re-approved when an update adds or widens them.
- **Signing and integrity.** Publisher signatures and package integrity are
  verified before load; updates use the same path.
- **Version compatibility.** The host enforces declared API ranges before a
  plugin is loaded.
- **Resource limits.** CPU, memory, wall-clock, and output limits apply per
  plugin.
- **Audit logs.** Installs, permission grants, capability calls, failures, and
  updates are recorded locally.
- **Lifecycle controls.** Enable, disable, uninstall, pin, and roll back remain
  available to the developer.
- **Marketplace review.** Listings pass automated validation and human review
  before publication.

The plugin host must not inherit the desktop's scoped source-viewer access. Any
future source-reading capability would be a separate, explicit permission with
its own containment and deny-list boundary.

This is a security architecture, not a security claim. No sandbox, signature
check, permission prompt, or audit log has been built or tested.

### 11.6 Architecture decisions

These decisions define the direction:

- The plugin host is the only extension path; there is no side channel around
  permissions.
- Integrations and plugins share one manifest and one lifecycle.
- Capability contracts are versioned and documented before the SDK becomes
  public.
- WASM is the default runtime; native execution is a reviewed exception.
- Permissions are least-privilege, visible, and re-approved on change.
- Signing and marketplace review precede public distribution.
- Local-first behavior is the default; network access requires a permission.
- The desktop can disable all extensions and remain fully functional.

They are not implemented, scheduled, or security-tested.

### 11.7 Staged roadmap

| Stage | Scope | Status |
| --- | --- | --- |
| 1. Internal plugin architecture and two internal plugins | Host boundary, capability contracts, permissions, and WASM loader, proven with two first-party plugins | Planned |
| 2. Official SDK | Manifest specification, `@developaa/sdk`, `developaa plugin` CLI, samples, and author documentation | Planned |
| 3. Local installation | Signed local packages, approval flow, enable/disable, audit log, and rollback | Planned |
| 4. Public marketplace | Discovery, reviews, publisher verification, compatibility checks, and update channels | Planned |
| 5. Community ecosystem | Third-party publishers and optional paid plugins | Proposed |

Sequencing rules:

- The domain model, IPC protocol, and storage policy must be stable first.
- Internal plugins should exercise every capability and permission before third
  parties receive the SDK.
- The marketplace opens only after signing, sandboxing, and audit behavior are
  validated.
- Paid plugins are optional and are not a current commitment.

The desktop Extensions view previews stages 1–4 as a design concept. It does not
advance the status of any stage.

## 12. Security and privacy principles

### 12.1 Boundaries

| Boundary | Rule | Status |
| --- | --- | --- |
| IDE collection | Metadata only; no source contents, terminals, environment files, or credentials | Current |
| Local IPC | Authenticated JSON-RPC over a named pipe or Unix socket; no TCP | Current |
| Desktop commands | Read-only dashboard/project/runtime queries plus scoped `read_project_source` | Current |
| Source viewer | Registered roots only; containment and deny list; size/UTF-8/binary checks; no persistence or upload | Current |
| Data at rest | Sled, unencrypted; rely on OS full-disk encryption | Current |
| Network | No cloud component or upload path in the current slice | Current |
| Plugins | No system; the planned host mediates versioned capabilities with explicit permissions and isolation | Planned; none implemented |
| AI | No integration; future context must be explicitly selected | Planned |

### 12.2 Source viewer policy

The read-only viewer is the only desktop path that reads source contents. Its
contract is:

- read one file on demand, not a tree or a background index;
- only inside a project root registered with the core;
- reject traversal and symlink/reparse-point escapes;
- deny `.env*`, key/credential files, `.git`, `node_modules`, and
  dependency/build output directories;
- enforce size, UTF-8, and binary checks;
- return the text to the webview for display only;
- never persist, analyze, or upload the contents;
- never expose the command to IDE connectors over JSON-RPC.

This is a file-access boundary, not a sandbox. A compromised webview or a
same-user process is outside the current threat model.

### 12.3 Honest limitations

- Sled data is not encrypted at rest.
- The local token protects against casual local access, not a compromised
  same-user process.
- Diagnostic messages can contain code fragments chosen by tooling.
- The desktop is not hardened against a malicious plugin because no plugin
  system exists. The proposed WASM/native isolation model is neither implemented
  nor tested.
- No cloud, telemetry, or remote account path exists in the current slice.

See [security/privacy.md](../security/privacy.md) for the full policy.

## 13. CLI experience

### 13.1 Status

There is no CLI binary today. `developaa-daemon` is a headless engine process,
not a command-line client. The following is a proposed experience, not a
description of shipped commands.

### 13.2 Goals

- Make local project intelligence available in a terminal.
- Support scripts and automation with stable JSON output and exit codes.
- Reuse the same local API and privacy policy as the desktop.
- Avoid requiring a desktop window for read-only queries.
- Never introduce a separate file-reading or upload path.

### 13.3 Illustrative command shapes

None of these commands exist. They illustrate the intended surface only:

```text
developaa status                     # connection, core, and workspace summary
developaa projects                   # registered projects
developaa project <id>               # project snapshot
developaa diagnostics [--severity]   # normalized diagnostics
developaa git                        # branch and change summary
developaa daemon status              # local core status
```

A real CLI design would need to settle naming, output schemas, exit codes,
configuration precedence, and whether it connects to a running core or can start
one. Those decisions are not made.

### 13.4 Boundaries

- The CLI should not read raw source files for analysis.
- It should not bypass the local authentication handshake.
- It should not upload workspace data.
- It should not become a second implementation of health scoring or
  normalization.
- It should share the same project identity and status vocabulary as the
  desktop.

## 14. Distribution and open-source strategy

### 14.1 Current state

- License: MIT. This document does not propose a license change.
- Source is built from the repository with Cargo and npm.
- The desktop can be built with Tauri; the VS Code extension can be compiled and
  packaged with `vsce`.
- No release pipeline, marketplace publication, auto-update service, or signed
  installer process is claimed.

### 14.2 Proposed direction

- Keep the core and desktop open source under the current license.
- Publish reproducible local builds and clear setup instructions.
- Add signed installers and release automation when the foundation is stable.
- Support package-manager distribution where practical.
- Keep optional network-backed features explicit and independently disableable.
- Treat documentation and protocol schemas as part of the public product
  surface.
- Define plugin governance before accepting third-party plugins.

No dates or release channels are promised. The project is early, and the roadmap
may change.

### 14.3 Data ownership

Developaa should make it easy to understand where local data lives and how to
remove it. The current data directory and Sled store are documented. Workspace
removal deletes that workspace's records. Uninstalling the app does not
automatically remove the data directory.

## 15. Proposed repository structure

The current repository is shown first. Proposed directories are listed
separately and do not exist yet.

### 15.1 Current

```text
apps/
  desktop/                  # Tauri 2 shell + React/TypeScript UI
crates/
  developaa-analysis/       # health scoring, summaries
  developaa-common/         # paths, version helpers
  developaa-core/           # state, snapshots, dashboard, events
  developaa-daemon/         # headless engine binary
  developaa-diagnostics/    # normalization, deduplication, limits
  developaa-git/            # git status collector/parser
  developaa-ipc/            # transport and JSON-RPC server
  developaa-projects/       # workspace registry, language detection
  developaa-protocol/       # domain types, RPC envelope, methods
  developaa-storage/        # Sled persistence
extensions/
  vscode/                   # metadata collector
docs/
  architecture/
  development/
  product/
  protocol/
  security/
schemas/                    # runtime handshake and event schemas
tests/                      # IPC smoke test
```

### 15.2 Proposed additions

These are directions, not existing directories. Names may change.

```text
apps/
  cli/                      # proposed task-oriented CLI
crates/
  developaa-capabilities/   # proposed capability adapter framework
  developaa-environments/   # proposed runtime/environment discovery
  developaa-api/            # proposed API inspector
  developaa-databases/      # proposed database inspector
  developaa-services/       # proposed logs/service monitoring
  developaa-security/       # proposed dependency/security intelligence
  developaa-plugins/        # proposed plugin host, sandbox, permissions
packages/
  sdk/                      # proposed @developaa/sdk
extensions/
  jetbrains/                # proposed JetBrains connector
  neovim/                   # proposed Neovim connector
plugins/                    # proposed internal and sample plugins
```

A capability should not be added as a crate until its data contract, storage
policy, and privacy boundary are documented. The absence of these directories is
intentional.

## 16. Phased roadmap

The roadmap is a sequence, not a schedule. There are no dates. Only Phase 1 is
implemented; Phase 2 is in progress.

| Phase | Focus | Status | Exit condition |
| --- | --- | --- | --- |
| 1. Local vertical slice | VS Code metadata → authenticated IPC → Rust analysis → Sled → desktop dashboard | Implemented | A workspace can register, publish diagnostics/git/activity, and render live, persisted project intelligence |
| 2. Foundation hardening | Harden the read-only source viewer, improve packaging and tests, align docs | In progress | The source boundary stays enforced, packaging is repeatable, and the documented build/test path works |
| 3. Environment and access | CLI, environment/runtime manager, more IDE connectors, Plugin Host groundwork | Planned | A developer can inspect runtimes and project state from terminal and additional IDEs without a new data path |
| 4. Data and service workflows | API inspector, database inspector, logs and service monitoring | Planned | API, database, and log context attach to the same project identity with explicit local boundaries |
| 5. Intelligence and ecosystem | Security/dependency intelligence, AI assistant integration, extension marketplace | Proposed | Findings and AI context are explainable, scoped, and optional; third-party extensions have a trust model |

The extension platform has its own five-stage sequence: internal architecture and
two internal plugins, official SDK, local installation, public marketplace, and
community ecosystem. That sequence in [11.7](#117-staged-roadmap) is nested under
phases 3–5 here. It does not move the project beyond the current phase.

Sequencing rationale:

- Stabilize the domain model and local protocol before adding capability
  adapters.
- Harden file and network boundaries before adding features that need them.
- Ship one real workflow before claiming a platform.
- Keep every new capability attachable to the existing project registry.

## 17. v0.1 acceptance criteria

The `0.1.0` slice is judged against these criteria. This is a checklist for the
release scope, not a claim that every build or environment has passed it.

### 17.1 Core and IPC

- [ ] The Rust workspace builds and tests with `cargo build --workspace` and
  `cargo test --workspace`.
- [ ] The core binds a named pipe or Unix domain socket, writes `runtime.json`,
  and rejects connections without a valid `initialize` token.
- [ ] The VS Code extension registers a workspace and publishes diagnostics, git
  state, and activity.
- [ ] The dashboard and project views update from live core events.
- [ ] Projects and snapshots survive a desktop restart through Sled.
- [ ] The daemon and desktop cannot open the same Sled database concurrently.
- [ ] The IPC smoke test `node tests/ipc-smoke.mjs` passes in a clean local
  environment.

### 17.2 Desktop

- [ ] The desktop embeds the core and IPC server in Tauri.
- [x] Outside Tauri, the UI is a data-free shell; inside Tauri it does not mask
  a core failure with fabricated project data.
- [ ] The UI uses React 19, TypeScript, Tailwind CSS v4, shadcn/ui-style
  components, Radix primitives, and `lucide-react`.
- [ ] Inter and JetBrains Mono are bundled through `@fontsource`; no CDN is
  required at runtime.
- [ ] `npm run build` type-checks with `tsc --noEmit` and produces a Vite build.
- [ ] The desktop command surface is limited to `get_dashboard`, `get_project`,
  `get_runtime_status`, and `read_project_source`.

### 17.3 Source viewer

- [ ] The viewer is read-only and has no save path.
- [ ] A file can be read only inside a project root registered with the core.
- [ ] Path traversal and symlink/reparse-point escapes are rejected.
- [ ] `.env*`, key/credential files, `.git`, `node_modules`, and dependency/build
  output directories are denied.
- [ ] Size, UTF-8, and binary checks are enforced.
- [ ] Contents are not persisted in Sled, logged, sent to the extension, or
  uploaded.
- [ ] The viewer does not add a JSON-RPC method or expose the file to IDE
  connectors.

### 17.4 Privacy and documentation

- [ ] The VS Code extension reads metadata only and never sends source contents,
  diffs, terminal history, environment files, secrets, or credentials.
- [ ] There is no cloud component, telemetry endpoint, or upload path.
- [ ] Sled is documented as the current store; SQLite is documented only as a
  planned evolution.
- [ ] Planned capabilities are labeled planned or proposed and are not presented
  as shipped.
- [ ] The repository remains under the MIT license.

### 17.5 Known exclusions at v0.1

- No CLI binary.
- No plugin system or public extension API.
- No environment/runtime manager or process manager.
- No API inspector, database inspector, or database drivers.
- No logs/service monitoring.
- No security engine, scanner, or advisory feed.
- No AI assistant integration.
- No JetBrains or Neovim connector.
- No SQLite storage.
- No encryption at rest and no sandbox claim.
- No packaged release pipeline or marketplace publication.

## 18. Differentiation

The honest differentiation today is narrow: Developaa aggregates IDE metadata
locally and presents explainable project health without a cloud account. The
broader differentiation is a bet on integration, not a shipped advantage.

| Category | Typical approach | Developaa's intended difference | Reality today |
| --- | --- | --- | --- |
| IDE built-ins | Rich features inside one editor | Cross-project, cross-tool local context | Only metadata from VS Code, not other IDEs |
| Cloud developer portals | Centralized dashboards and environment management | Local-first, no account, no source upload | No cloud features and no remote collaboration |
| API clients | Dedicated request workspaces | Requests attached to the same project context as diagnostics and runtime | No API inspector |
| Database clients | Dedicated schema/query tools | Schema and data context beside the project | No database inspector |
| Environment managers | Runtime version switching | Runtime context connected to project health and services | No runtime manager |
| Security scanners | Reports and advisory feeds | Findings triaged against the active project and change set | No security engine |
| AI assistants | Chat with manually supplied context | Explicitly selected local context across project workflows | No AI integration |
| Local dashboards | Status aggregation | Explainable, metadata-only engine with a documented source-read boundary | A narrow vertical slice |

Developaa should not claim to replace these categories. The value is in the
shared local context and the consistency of the privacy boundary.

## 19. Long-term vision

### 19.1 Three horizons

1. **Local project intelligence (current).** Make the state of a workspace
   understandable in one local view: diagnostics, git, activity, health.
2. **Local developer environment (planned).** Add runtimes, services, APIs,
   databases, logs, and dependency context to the same project identity.
3. **Extensible local platform (planned).** Let permissioned integrations,
   plugins, and AI capabilities participate without breaking the local-first and
   privacy guarantees. The host, SDK, and marketplace are not implemented.

### 19.2 What success looks like

- A developer can answer "what is broken in this workspace?" without opening
  five unrelated tools.
- Project context is consistent across the desktop, CLI, and IDE connectors.
- Source code stays local unless the developer explicitly chooses otherwise.
- Every capability has a visible data boundary and a way to disable it.
- Adding a workflow does not require a new cloud account or a second copy of the
  project model.
- The app remains useful offline for its local capabilities.

### 19.3 Non-goals

- Replacing the IDE or its language tooling.
- Building a cloud IDE or a hosted source-code service.
- Training or shipping a proprietary AI model.
- Replacing every specialized API, database, or security tool.
- Promising a plugin sandbox before one exists.
- Collecting telemetry or source contents to improve the product by default.

## 20. Key product decisions

| Decision | Choice | Status | Rationale |
| --- | --- | --- | --- |
| Product shape | Local-first desktop environment with IDE and CLI clients | Accepted | Keeps the core workflows local and shareable across experiences |
| Connector data | Metadata only | Accepted | Minimizes privacy risk and keeps connectors thin |
| Source viewing | Desktop-only, read-only, on-demand, scoped | Current | Connects diagnostics to source without a general file-reading API |
| Core shape | Rust library with thin presentation clients | Accepted | One analysis implementation for every experience |
| Local IPC | JSON-RPC 2.0 over named pipe/Unix socket | Accepted | Simple, typed, no network listener |
| Storage now | Sled | Accepted | Current persistence with an exclusive local lock |
| Storage later | SQLite evolution | Planned | Potential query and migration benefits; not implemented |
| Desktop UI | React 19, TypeScript, Tailwind v4, shadcn/ui-style components, Radix, lucide, Monaco | Current | Dense, keyboard-friendly UI with bundled assets |
| IDE order | VS Code first; JetBrains and Neovim later | Accepted; later work planned | Fastest path to a real collector |
| CLI | Task-oriented CLI after the foundation | Planned | Terminal and automation access without a second engine |
| Extensibility | Integrations, development extensions, and plugins on one platform | Planned | One marketplace and trust model instead of hard-coding every capability |
| Plugin Host | Host-mediated, versioned capabilities; WASM first, native by exception | Planned; isolation choices proposed | A stable SDK without exposing internal Rust or React details |
| Marketplace | Signed packages, permission approval, reviews, and update channels | Planned; none implemented | Distribution requires a trust and review pipeline before third-party code |
| Plugin timeline | Internal architecture and two plugins first, then SDK and marketplace | Planned; paid plugins optional later | Do not freeze an unstable API or open a registry before the sandbox is proven |
| AI | Provider-agnostic, explicit context | Proposed | Keeps the privacy boundary visible |
| License | MIT | Current | Existing project licensing; not changed by this document |

### 20.1 Open questions

- What is the exact SQLite migration path and compatibility window?
- Which WASM/Wasmtime limits and native-plugin review criteria are practical for
  a local desktop app?
- What are the final source-viewer size and deny-list limits?
- Does security advisory data require an opt-in network feed, and how is that
  consent represented?
- Which packaging and signing pipeline should be supported first?
- Should team collaboration ever be added, and if so, what remains local?
- How should AI providers be configured without turning the desktop into a
  credential store?

These questions are unresolved. The documentation should be updated when a
decision is made rather than implying that one already exists.

## 21. Related documents

- [Architecture overview](../architecture/overview.md)
- [Extension platform architecture](../architecture/plugins.md)
- [Local IPC protocol](../protocol/ipc.md)
- [Security and privacy](../security/privacy.md)
- [Getting started](../development/getting-started.md)
- [Root README](../../README.md)
