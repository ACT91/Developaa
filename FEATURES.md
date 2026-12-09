# Developaa

Developaa is a local-first developer workspace intelligence tool. The desktop
application embeds the Rust engine, keeps project data on the developer’s
machine, and connects IDE collectors through authenticated local IPC.

## Shipped features

- Project registry with persistence across restarts.
- VS Code workspace integration for project metadata, editor activity,
  diagnostics, and Git state.
- Diagnostic normalization, deduplication, severity filtering, issue triage,
  and per-project health scoring.
- Git branch, upstream, ahead/behind, staged, modified, untracked, deleted,
  renamed, and changed-file visibility.
- Dashboard and project views with live updates from the local engine.
- Environment inspection for installed Git, Node.js, npm, Python, Rust, and
  Docker versions, project manifests, and npm scripts.
- Project service runner for starting and stopping declared npm scripts, with
  process IDs, start times, and live stdout/stderr captured in memory for the
  current session. Arbitrary commands, containers, and persisted log history
  are not supported.
- PostgreSQL inspector for schema discovery and read-only SELECT, WITH, and
  EXPLAIN queries, with bounded results and timeouts.
- Local project security scan for likely credential assignments, private key
  blocks, and disabled TLS verification. Results identify file locations and
  rules without displaying credential values.
- HTTP API inspector for GET, POST, PUT, PATCH, DELETE, and HEAD requests,
  custom headers and bodies, response status/headers/body, and timing.
- Read-only Monaco source preview scoped to registered project roots, with
  traversal, symlink escape, secret-file, binary, encoding, and size checks.
- Extensions and integrations view reporting live IDE connector state,
  available built-in capabilities, and the planned plugin platform status
  without fabricated listings or install actions.
- Authenticated JSON-RPC 2.0 over a named pipe on Windows or Unix socket on
  Unix-like systems.
- Headless daemon mode for running the local engine without the desktop window.
- Bundled desktop assets and production Tauri packaging without CDN runtime
  dependencies.

## Runtime policy

The desktop application is the production runtime. Browser mode is a UI shell
for layout work and never invents project or runtime data. If the local engine
is unavailable, the application shows an actionable connection error.

All source analysis and persistence are local. Source preview is read-only and
is never sent through the IDE connector protocol or persisted by the desktop
shell.

## Start the tool

```bash
cd apps/desktop
npm install
npm run tauri:dev
```

Open a project in VS Code with the Developaa extension installed. The extension
registers the workspace and publishes live context to the local engine.
