# Extension platform architecture

> **Status:** Planned direction. There is no plugin host, manifest parser,
> sandbox, permission prompt, signing pipeline, SDK, registry, or marketplace.
> No package can be installed or executed today. The desktop Extensions view
> reports live connector and built-in capability status plus this platform's
> design stage; it contains no simulated listings or install controls.

This document defines the intended architecture for Developaa extensions:
integrations, development extensions, and custom functionality plugins. It
separates the extension model from the current core so the core can stay stable
while the ecosystem grows.

Related documents:

- [Product and technical vision](../product/vision.md), section 11
- [Architecture overview](overview.md)
- [Security and privacy](../security/privacy.md)

## 1. Vocabulary

### Integrations

An **integration** connects an existing external tool or service to the
workspace context. It adapts the tool; it does not replace it. Integrations are
expected to be the lowest-risk and most common extension type.

Examples: Docker, GitHub, Supabase, PostgreSQL, Redis, Kubernetes.

### Development extensions

A **development extension** is a plugin focused on a language, framework, or
platform. It contributes project intelligence the core does not ship.

Examples: Laravel, Flutter, React, Django, Rust, .NET.

### Custom functionality plugins

A **custom plugin** introduces new functionality, views, analysis, or workflow
surfaces. It may combine several capabilities and usually carries the broadest
permission set.

Examples: API testing, complexity analysis, deployment, database migrations,
log visualization, AI workflow.

### Why the distinction matters

The distinction is for users, reviewers, and marketplace presentation. It is not
a second runtime. All three categories use the same manifest, permission,
signing, and lifecycle model. A plugin must not receive more trust because it is
labeled an "integration."

## 2. Current implementation state

| Area | Status | Notes |
| --- | --- | --- |
| Extensions and integrations view | Current UI | `apps/desktop/src/views/ExtensionsView.tsx` reports live IDE connectors, built-in capabilities, and planned platform status |
| Simulated catalog or install flow | Not present | The application does not fabricate listings or accept plugin packages |
| Manifest specification | Proposed | Example fields in this document are not final |
| Official SDK (`@developaa/sdk`) | Planned | No package exists |
| `developaa plugin` CLI | Proposed | No CLI binary exists |
| Plugin Host | Planned | No loader, capability router, or lifecycle implementation |
| WASM/Wasmtime sandbox | Proposed | No runtime integration |
| Native plugin process | Proposed | No supervisor or IPC |
| Signing and integrity | Planned | No key management or verification |
| Marketplace backend | Planned | No registry, review pipeline, or download service |
| Reviews and publisher verification | Planned | No account or publisher identity system |
| Paid plugins | Optional, later | Not designed and not committed |

The desktop view is deliberately honest: it shows the live connector state and
labels the plugin host, SDK, marketplace, and third-party execution as not
implemented. It must not be wired to a simulated install flow.

## 3. Extension package

A future package is expected to contain:

- `plugin.json` — the manifest;
- a WASM module by default;
- optional contribution assets (icons, templates, static views);
- a license and source reference;
- a signature and package digest.

The exact archive format, manifest schema, and WASM ABI are not final. They must
be specified and validated before the SDK is published.

### 3.1 Illustrative manifest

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

Proposed fields:

| Field | Purpose |
| --- | --- |
| `id` | Globally unique, reverse-DNS package identity |
| `name` | Display name |
| `version` | Plugin semantic version |
| `publisher` | Publisher identity used for signing and verification |
| `apiVersion` | Major Developaa capability API the plugin targets |
| `runtime` | `wasm` by default; native is an explicit exception |
| `permissions` | Declared capability permissions |
| `contributes` | Views, commands, settings, or analysis contributions |

The final manifest should also carry a description, categories, compatibility
range, entry point, license, source URL, icon, and update channel policy. Those
fields are not settled.

### 3.2 Versioning rules

- The plugin version and the capability API version are separate.
- `apiVersion` is a major version. Breaking capability changes require a new
  major version.
- Capabilities have their own semantic versions and deprecation windows.
- The host refuses incompatible packages with an actionable error rather than
  loading them in a degraded state.
- Plugins must not import internal Rust crates, Tauri commands, React
  components, or private IPC methods.
- Capability contracts are public, typed, documented, and tested.

## 4. Plugin Host

The Plugin Host is the only path between extension code and Developaa. It is a
planned core component, not a desktop shortcut.

```text
signed extension package
  ├─ manifest
  ├─ WASM module (default) or native binary (exception)
  └─ contribution assets
            │
            ▼
┌─────────────────────────────────────────────┐
│ Plugin Host (planned)                       │
│  manifest validation · compatibility        │
│  signature + integrity verification         │
│  permission broker · capability router      │
│  WASM runtime · native supervisor           │
│  resource limits · audit log · lifecycle    │
└──────────────────┬──────────────────────────┘
                   │ versioned capability calls only
                   ▼
┌─────────────────────────────────────────────┐
│ Core capabilities                           │
│ project registry · diagnostics · git        │
│ analysis · storage · future adapters        │
└─────────────────────────────────────────────┘
```

Host responsibilities:

- parse and validate the manifest before any code is loaded;
- verify the publisher signature and package integrity;
- check API and host compatibility;
- present requested permissions for explicit approval;
- run WASM plugins in the configured sandbox;
- supervise native plugins in a separate process;
- enforce CPU, memory, wall-clock, output, and storage limits;
- route capability calls and reject undeclared permissions;
- record audit events locally;
- manage install, enable, disable, update, rollback, and uninstall;
- isolate plugin failures from the desktop and core.

The host must not expose raw Tauri commands, the local IPC token, arbitrary
filesystem handles, database connections, or credentials.

## 5. Runtime isolation

### 5.1 WASM by default

WASM is the intended default because it provides a capability-scoped execution
boundary without granting ambient OS access. The provisional choice is
Wasmtime. The exact module/component model, host ABI, and WASI subset are not
final.

Default WASM plugins should have:

- no ambient filesystem access;
- no process spawning;
- no network access;
- no access to environment variables or credentials;
- only the capabilities granted through host calls;
- deterministic resource limits and cancellation.

### 5.2 Native by exception

Some workflows may require native code. Native plugins are an explicit,
reviewed exception:

- installed only with a distinct warning and permission review;
- run in a separate process, never loaded into the desktop process;
- supervised and terminated on violation or timeout;
- denied the desktop's command surface and IPC token;
- subject to the same manifest, signing, permission, and audit rules.

An OS-level sandbox for native plugins is desirable but not settled. The current
documentation must not imply that native isolation exists.

### 5.3 Permission model

Permissions are declared in the manifest, approved at install time, and checked
on every capability call. The final permission taxonomy is not fixed. The
intended shape is:

| Permission family | Examples | Risk |
| --- | --- | --- |
| Project metadata | registered project identity, language, git summary | Low to medium |
| Project manifests | read package manifests and configuration | Medium |
| Source read | inspect opted-in project source | High; never inherited from the desktop viewer |
| Process | run a local tool or command | High |
| Network | connect to an external service | Medium to high |
| Credentials | use a stored token or connection secret | High |
| Domain resources | Docker, database, cluster, or service operations | Low to high depending on read vs mutate |

Rules:

- High-risk permissions are always shown explicitly in the UI.
- A plugin update that adds or widens permissions requires approval again.
- Mutation permissions are separate from read permissions.
- A plugin cannot call the desktop's scoped `read_project_source` command.
- Any future source-reading capability needs its own containment, deny list,
  size limits, and user consent.
- Credential storage and injection are unresolved. A plugin should not receive
  raw long-lived secrets by default.

## 6. Signing, trust, and audit

The distribution path is planned around:

- publisher identity and signing keys;
- a signature over the package and manifest;
- integrity verification before load;
- key rotation and revocation handling;
- marketplace validation and human review;
- local audit records for install, permission grant, capability call, failure,
  update, disable, and uninstall;
- user-visible permission and audit state;
- immediate disable and uninstall without editing files by hand.

Open security decisions:

- the signing format and key distribution model;
- whether the marketplace is the only trusted registry or local packages can be
  side-loaded with a distinct warning;
- the native plugin review criteria;
- resource and storage quotas;
- audit-log retention and export;
- how vulnerability reports and plugin suspension propagate to installed users.

## 7. Marketplace

### 7.1 Sections

| Section | Purpose |
| --- | --- |
| Discover | Search, categories, featured listings, compatibility filtering |
| Installed | Enabled state, permissions, version, update channel, uninstall |
| Updates | Compatible updates, permission changes, pin/defer controls |
| My Extensions | Publisher's packages, versions, review state, listing health |
| Categories | Tool integrations, development extensions, custom plugins |
| Developer Center | SDK, manifest, CLI, validation, review, and publishing docs |

### 7.2 Listing metadata

A public listing should show:

- name, publisher, summary, description, and category;
- version and compatible Developaa versions;
- declared permissions with risk labels;
- source repository and license;
- publisher and package verification state;
- reviews and rating;
- install count and last-updated time once a registry exists;
- support and security-reporting links.

The marketplace requires a network service. The desktop must remain fully usable
offline with no marketplace account. Marketplace access is an explicit,
separate capability.

### 7.3 Review pipeline

Proposed states:

```text
draft → submitted → automated validation → human review → verified
                                              ↘ rejected
verified → suspended or delisted on policy or security grounds
```

Automated validation covers manifest shape, compatibility, permission
declarations, contribution conflicts, signing, and basic resource limits. Human
review covers permission justification, publisher identity, and policy
compliance.

Paid plugins are optional later. Pricing, payouts, refunds, and licensing are
not designed and are not a current commitment.

## 8. Lifecycle

Planned lifecycle operations:

1. **Install** — verify signature and compatibility, show permissions, require
   approval, then place the package in a local store.
2. **Enable** — start the plugin under its runtime and granted permissions.
3. **Disable** — stop execution and remove contributions without deleting data.
4. **Update** — verify signature and compatibility, re-approve widened
   permissions, retain the previous version for rollback.
5. **Rollback** — restore a previous signed version if an update fails.
6. **Uninstall** — stop the plugin, remove contributions, and offer to remove
   plugin-owned local data.

The desktop should expose all lifecycle controls in the Extensions view. A
broken or crashed plugin must not take down the desktop or core.

Per-workspace enablement is proposed but not settled. If added, it must be part
of the host contract rather than a UI-only state.

## 9. SDK and CLI

### 9.1 SDK

Planned package: `@developaa/sdk`.

Illustrative entry point:

```ts
import { definePlugin } from "@developaa/sdk";

export default definePlugin({
  id: "com.example.docker-monitor",
  activate(context) {
    // Capability calls go through the host context.
  },
});
```

The SDK should provide typed capability clients, manifest helpers, contribution
registration, and local development utilities. It must not expose internal core
types or let a plugin bypass the host.

### 9.2 CLI

Proposed commands:

```text
developaa plugin init       # scaffold a plugin workspace
developaa plugin create     # create from a template
developaa plugin dev        # run against a local host
developaa plugin validate   # check manifest, permissions, compatibility
developaa plugin build      # produce a signed package
developaa plugin publish    # submit to marketplace review
```

These commands do not exist. The final command names, flags, templates, and
output format are not settled.

## 10. Privacy and local-first constraints

- Plugin execution is local by default.
- Network access requires an explicit network permission and a visible state.
- The marketplace is optional and requires a network connection; local
  extensions and the core must work offline.
- The plugin host does not receive the desktop source-viewer path or its file
  contents.
- Audit logs and plugin state stay in the local data directory.
- A plugin must not read credentials or environment variables without a
  dedicated capability.
- A plugin failure must not exfiltrate another plugin's data through shared
  state; isolation boundaries are part of the host design.
- No telemetry is implied by the marketplace. Any future telemetry must be
  explicit and documented.

## 11. Staged roadmap

| Stage | Scope | Status |
| --- | --- | --- |
| 1. Internal plugin architecture and two internal plugins | Host boundary, capability contracts, permissions, WASM loader, two first-party plugins | Planned |
| 2. Official SDK | Manifest specification, `@developaa/sdk`, `developaa plugin` CLI, samples, author docs | Planned |
| 3. Local installation | Signed local packages, approval flow, enable/disable, audit log, rollback | Planned |
| 4. Public marketplace | Discovery, reviews, publisher verification, compatibility, update channels | Planned |
| 5. Community ecosystem | Third-party publishers and optional paid plugins | Proposed |

Stage gates:

- The domain model, IPC protocol, and storage policy must be stable first.
- Internal plugins exercise every capability before third parties get the SDK.
- Signing, sandboxing, and audit behavior are validated before the marketplace
  opens.
- A public registry never becomes mandatory for local development.

## 12. Non-goals

- Compatibility with the full VS Code extension API.
- Automatically executing arbitrary npm packages or native binaries.
- Granting plugins unrestricted filesystem, process, or network access.
- Letting plugins reuse the desktop source-viewer command.
- Requiring a marketplace account or network connection for offline use.
- Promising a sandbox, signature verification, or review process before they
  exist.

## 13. Open questions

- What is the final manifest schema and package archive format?
- Which WASM component/module model and host ABI should be used?
- Which capabilities are stable enough for `apiVersion: 1`?
- What is the final permission taxonomy and risk classification?
- How are credentials stored, scoped, and injected without exposing secrets?
- What are the native plugin review and OS sandbox requirements?
- How are signing keys distributed, rotated, and revoked?
- What are the resource and storage quotas per plugin?
- Should local side-loading be allowed with a distinct warning?
- Which update channels exist, and how are permission changes surfaced?
- How are reviews moderated and security reports handled?
- Are paid plugins in scope? If so, what licensing and payout model applies?

These questions are unresolved. The documentation should be updated when a
decision is made, not before.
