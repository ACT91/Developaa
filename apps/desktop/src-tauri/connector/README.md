# Bundled editor connector resources

This directory is copied into the desktop app as the `connector` Tauri
resource. Generated files are not tracked:

- `developaa-vscode-<version>.vsix` — deterministic VS Code-family extension
  package built from `extensions/vscode`.
- `connector.json` — descriptor generated alongside the VSIX so the desktop
  app can report the bundled package version and path honestly.

Generate both before building or running the desktop app:

```sh
node scripts/package-vscode-extension.mjs
```

The desktop `npm run dev` and `npm run build` scripts invoke this packager
automatically. If the generated package is absent, the desktop app reports
that no bundled connector package is present instead of pointing at a missing
file. JetBrains and Neovim connectors remain build-from-source connectors and
are not bundled here.
