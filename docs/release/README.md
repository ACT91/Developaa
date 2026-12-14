# Release engineering

This document describes how Developaa is versioned, packaged, signed, and
verified. It also records the current release status and supported platforms.

**Current status (2026-12-14):** the version is `0.1.0`, no public release has
been published, no repository signing secrets are configured, and the signed tag
workflow has not yet been exercised with production signing credentials. The
unsigned package builds and clean-install smoke jobs pass in hosted CI on
Windows, macOS, and Linux (run
[49211302454](https://github.com/ACT91/Developaa/actions/runs/49211302454)).
The workflow fails closed when signing secrets are missing.

## Supported platforms

| Platform | Artifact | Status | Requirements and limits |
| --- | --- | --- | --- |
| Windows 10/11 x86_64 | MSI and NSIS `.exe` | MSI install-smoke tested in hosted CI; NSIS built | Microsoft WebView2 Runtime. The installers are configured to install it when missing. |
| macOS 11+ Apple Silicon | DMG containing the `.app` | Built and install-smoke tested in hosted CI | Built on the `macos-latest` arm64 runner. No Intel or universal artifact is produced yet. |
| Linux x86_64 | Debian `.deb` | Built and install-smoke tested in hosted CI | Built on Ubuntu 24.04. Requires WebKitGTK 4.1 and the package dependencies declared by the DEB, so Ubuntu 24.04+ or a distribution with an equivalent glibc baseline. No RPM, AppImage, or ARM64 artifact is produced yet. |

The VS Code connector is distributed separately as a `.vsix` built from
`extensions/vscode`. It is not bundled in the desktop installers.

Hosted clean-install jobs install the real package, launch the installed
application, authenticate over the local IPC endpoint, register and remove a
temporary project, and uninstall or delete the installed application. The MSI,
DMG, and DEB jobs passed in run 49211302454 on Windows, macOS, and Linux. These
jobs validate installation and first-run behavior; they are not a substitute
for interactive testing on every supported desktop environment.

## Versioning

Developaa uses semantic versioning for the desktop application, engine,
connector, and plugin tooling. The protocol has its own compatibility version
(`PROTOCOL_VERSION`), currently `1.0`; a desktop and connector may only connect
when the protocol versions are compatible.

One repository version is shared by:

- the Cargo workspace (`Cargo.toml`);
- the desktop Rust package (`apps/desktop/src-tauri/Cargo.toml`);
- the Tauri bundle (`apps/desktop/src-tauri/tauri.conf.json`);
- the desktop frontend and its lockfile;
- the VS Code extension and its lockfile.

`node scripts/verify-release-version.mjs` fails when any of these disagree. The
signed-release workflow also passes the tag without its leading `v` and fails
when the tag does not match the repository version. The SDK crate and internal
plugins currently use the workspace version but are not part of the shipped
desktop installer gate.

## Local package build

Requirements follow the Tauri prerequisites for the target platform, plus the
tool versions in the root README.

```sh
cd apps/desktop
npm ci
npm run tauri:build -- --ci --bundles msi,nsis   # Windows
npm run tauri:build -- --ci --bundles dmg       # macOS
npm run tauri:build -- --ci --bundles deb       # Linux
```

Unsigned local builds are for validation only. Release artifacts must come from
the `Signed release` workflow so that signing, checksums, and provenance are
applied consistently.

## Signed release workflow

The workflow in `.github/workflows/release.yml` runs on tags matching `v*`.

1. `Verify release version` checks the tag against every shipped component.
2. `Windows installer` imports the Authenticode certificate, builds the
   application, signs the executable and installers with SHA-256 and a timestamp
   server, verifies the signatures, and uploads the MSI and NSIS artifacts.
3. `macOS signed and notarized bundle` requires Apple Developer ID and
   notarization credentials, builds the DMG, verifies the code signature, and
   validates the notarization ticket.
4. `Linux Debian package` builds the DEB. The package itself is not GPG-signed;
   integrity comes from `SHA256SUMS` and the GitHub build-provenance
   attestation.
5. `Publish signed release assets` downloads all artifacts, writes
   `SHA256SUMS`, attests the artifacts through GitHub's attestation service, and
   publishes the installers with generated release notes.

Required repository secrets:

| Secret | Purpose |
| --- | --- |
| `WINDOWS_CERTIFICATE_BASE64` | Base64-encoded Authenticode PFX |
| `WINDOWS_CERTIFICATE_PASSWORD` | PFX password |
| `APPLE_CERTIFICATE` | Base64-encoded Developer ID Application certificate |
| `APPLE_CERTIFICATE_PASSWORD` | Certificate password |
| `APPLE_SIGNING_IDENTITY` | Developer ID identity name |
| `APPLE_ID` | Apple account used for notarization |
| `APPLE_PASSWORD` | App-specific password or notarytool credential |
| `APPLE_TEAM_ID` | Apple developer team identifier |

The workflow has not been run with these secrets. Do not call the release
process verified until a tag has produced signed artifacts, the signatures and
notarization ticket have been checked, and the published `SHA256SUMS` and
attestation have been verified from a clean machine.

## Release checklist

1. Update the version in every location listed under
   [Versioning](#versioning), including both npm lockfiles.
2. Move the changelog entries from `Unreleased` into a dated version section and
   confirm the release notes describe user-visible changes.
3. Regenerate `THIRD_PARTY_NOTICES.md` with
   `node scripts/generate-third-party-notices.mjs` after any dependency change.
4. Run `node scripts/verify-release-version.mjs`, the desktop production build,
   and the CI suite on the release commit. `main` requires the `CI required`
   status check.
5. Confirm the repository signing secrets are present and current.
6. Create and push an annotated tag: `git tag -a v0.1.0 -m "Developaa 0.1.0"` and
   `git push origin v0.1.0`.
7. Watch the `Signed release` workflow. It must fail closed if a secret or
   signature check is missing.
8. Download the published artifacts on a clean machine. Verify `SHA256SUMS`,
   the Windows Authenticode signature, and the macOS signature and notarization
   ticket. Install, launch, register a project, remove it, and uninstall.
9. Publish checksum and installation notes with the release. If an artifact is
   wrong, mark the release as a draft or pre-release and publish a corrected
   version; see [Rollback](#rollback).

## Upgrade and data preservation

Installers replace application files; they do not replace the user's data
directory. User data lives under:

| Platform | Data directory |
| --- | --- |
| Windows | `%LOCALAPPDATA%\Developaa` |
| macOS and Linux | `$XDG_DATA_HOME/developaa`, falling back to `$HOME/.local/share/developaa` |

The directory contains the Sled database (`db`), schema marker (`schema.json`),
pre-migration backups (`backups`), logs (`logs`), and installed plugin state
(`plugins`). Uninstalling the application does not promise to delete this
directory. Removing it manually deletes all registered projects and plugin
state, but never deletes the project folders themselves.

Schema migrations run before the engine accepts work. Before upgrading an
existing database, the application copies it to `backups/db-v<version>-<stamp>`.
If a migration fails, the copy is restored and startup fails with an error.
A database written by a newer schema is refused rather than opened with unknown
data.

The storage test `upgrading_from_v1_preserves_project_data` seeds a version-1
database with project, diagnostic, Git, and activity records, upgrades it, and
verifies every record and the backup. The core restart test separately verifies
that registered projects and diagnostics survive a normal close and reopen.
An automated installer-upgrade test that carries a real data directory across
two published package versions is still outstanding.

## Rollback

There is no auto-updater and no automatic rollback in `0.1.0`. To roll back a
release:

- stop distributing the affected version and mark it as a pre-release or
  withdraw its assets;
- publish the previous known-good version with corrected notes;
- do not ask users to downgrade across a schema-version increase, because the
  older application refuses the newer database. Users who need to downgrade
  must restore a pre-upgrade backup from `backups/` while the application is
  closed.

The updater design, including signature verification, channels, staged rollout,
offline behavior, and rollback, is in
[auto-update.md](auto-update.md). It is a design only; no update client is
implemented.

## Integrity and provenance

- All release assets and the `SHA256SUMS` manifest are attached to the GitHub
  release.
- Installers bundle `LICENSE` and the generated `THIRD_PARTY_NOTICES.md` as
  application resources. Regenerate the notices whenever dependencies change.
- Windows binaries and installers are Authenticode-signed and timestamped.
- macOS bundles are Developer ID-signed and notarized.
- Linux packages are not distribution-signed; verify the SHA-256 digest and the
  GitHub attestation, which binds the artifact to the workflow, commit, and
  repository.
- Rust dependencies are checked by RustSec, and npm dependencies by `npm audit`
  in CI. Accepted RustSec exceptions are limited to optional SQLx drivers that
  are not enabled; see `.cargo/audit.toml`.

## Known release gaps

- Production Windows and Apple signing secrets are not configured, and no tag
  has been released through the workflow.
- No Intel or universal macOS build is produced.
- No Linux RPM, AppImage, or ARM64 build is produced.
- There is no auto-updater, update channel, or rollback client.
- There is no automated cross-version installer upgrade test.
- The macOS release job validates the app signature and notarization ticket, but
  the final DMG should also be checked with `spctl` and Gatekeeper on a clean
  machine before publishing.

These gaps are release blockers for the first public developer preview, not
hidden behavior.
