# Developaa

Developaa is a local-first developer workspace for inspecting project state and
using common development tools from one desktop application. It uses a Rust
engine, a Tauri 2 desktop shell, and an authenticated VS Code connector.

It operates on real local projects. There are no sample workspaces, fabricated
results, accounts, telemetry endpoints, or background uploads.

## Start the desktop

Requirements: Rust 1.92+, Node.js 20+, npm 10+, and the platform prerequisites
for Tauri.

```sh
cd apps/desktop
npm ci
npm run tauri:dev
```

Build the VS Code connector from `extensions/vscode`, then open a project in
VS Code to publish local workspace metadata to Developaa.

## Headless engine

```sh
cargo run -p developaa-daemon
```

The desktop and daemon share a local storage directory. Run only one at a time.

## Plugin development

The repository includes a Rust guest SDK, a plugin template, a local plugin CLI,
the Wasmtime host, and two internal WASM plugins.

```sh
cargo run -p developaa-daemon --bin developaa -- plugin --help
node scripts/build-internal-plugins.mjs
node tests/plugin-cli-e2e.mjs
```

Packages can be installed locally and granted specific host capabilities. Plugin
packages are currently unsigned; public publisher verification, registry
distribution, and marketplace features are not available.

## Feature guide and project status

See [FEATURES.md](FEATURES.md) for the current feature set, usage boundaries,
build commands, and remaining release gates. The ordered engineering plan is in
[Roadmap.md](Roadmap.md).

## License

MIT
