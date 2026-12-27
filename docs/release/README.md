# Release engineering

This document describes how Developaa is versioned, packaged, signed, and
verified. It also records the current release status and supported platforms.

**Current status (2026-12-14):** the version is `0.1.0`. The unsigned
[`v0.1.0-preview.1`](https://github.com/ACT91/Developaa/releases/tag/v0.1.0-preview.1)
Windows/Linux preview is published, but no signed release has been published and
no paid Windows or Apple signing credentials are configured. The unsigned
package builds and clean-install smoke jobs pass in hosted CI on Windows, macOS,
and Linux (run
[49257883415](https://github.com/ACT91/Developaa/actions/runs/49257883415)).
Stable tags are configured to create a draft release that must be verified and
published manually once signing credentials are available. The free SignPath
Foundation program declined Windows signing on 2026-12-14 for insufficient
public visibility and invited a reapplication; the record is in
[signpath-application.md](signpath-application.md). macOS signing and
notarization require the paid Apple Developer Program and are deferred. The
manual preview workflow can prepare later Windows/Linux previews while those
credentials are unavailable.

## Supported platforms

| Platform | Artifact | Status | Requirements and limits |
| --- | --- | --- | --- |
| Windows 10/11 x86_64 | MSI and NSIS `.exe` | MSI install-smoke tested in hosted CI; NSIS built; unsigned preview published | Microsoft WebView2 Runtime. The installers are configured to install it when missing. SignPath Foundation signing was declined on 2026-12-14 for insufficient public visibility; the application record is in [signpath-application.md](signpath-application.md). |
| macOS 11+ Apple Silicon | DMG containing the `.app` | Built and install-smoke tested in hosted CI; unsigned and excluded from the published preview | Built on the `macos-latest` arm64 runner. Trusted distribution requires the paid Apple Developer Program; no Intel or universal artifact is produced yet. |
| Linux x86_64 | Debian `.deb` | Built and install-smoke tested in hosted CI; unsigned preview published | Built on Ubuntu 24.04. Requires WebKitGTK 4.1 and the package dependencies declared by the DEB, so Ubuntu 24.04+ or a distribution with an equivalent glibc baseline. Integrity comes from `SHA256SUMS` and GitHub attestations. No RPM, AppImage, or ARM64 artifact is produced yet. |

The desktop build bundles a deterministic VS Code-family connector package
(`developaa-vscode-<version>.vsix` plus a `connector.json` descriptor) under
the `connector` Tauri resource, generated from `extensions/vscode` and its
compiled output. In onboarding and Extensions, the desktop detects supported
VS Code-family CLIs (`code`, `code-insiders`, `cursor`, `codium`, `windsurf`,
and `code-oss`), checks whether the extension is installed, and installs the
bundled VSIX with a fixed argument list and no shell. If no supported CLI is
detected, the UI shows the actual bundled VSIX path and manual **Install from
VSIX...** instructions; if the resource is missing, it says so instead of
pointing at a nonexistent file. The Extensions and project views report the
connected editor, extension version, workspace path, last diagnostic
publication, and a **Reconnect editor** action when coverage is stale.
JetBrains and Neovim remain build-from-source connectors with no in-app
installer.

This flow is implemented in source and covered by desktop unit tests, VSIX
packaging tests, and a headless browser UI smoke test with mocked Tauri IPC,
and was exercised through the real desktop UI on a fresh data directory on
Windows with a real VS Code CLI/extension (app install, live connected clean
100/100, stale after closing VS Code, and no-CLI manual-install guidance).
Clean-machine Tauri verification with a real VS Code install and a fresh
preview build are still pending; the published `v0.1.0-preview.1` installers
predate bundled connector packaging and do not include an in-app installer.
Until an editor connector publishes diagnostics, projects show `not_collected`
coverage and no health score.

Hosted clean-install jobs install the real package, launch the installed
application, authenticate over the local IPC endpoint, register and remove a
temporary project, and uninstall or delete the installed application. The MSI,
DMG, and DEB jobs passed in run 49257883415 on Windows, macOS, and Linux. These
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
(cd extensions/vscode && npm ci)
cd apps/desktop
npm ci
npm run tauri:build -- --ci --bundles msi,nsis   # Windows
npm run tauri:build -- --ci --bundles dmg       # macOS
npm run tauri:build -- --ci --bundles deb       # Linux
```

The extension dependencies must be installed before the desktop build because
the desktop build compiles and packages the bundled VSIX with the extension's
local TypeScript compiler. The packager fails clearly if it is missing.

Unsigned local builds are for validation only. Supported release artifacts must
come from the `Signed release` workflow so that signing, checksums, and
provenance are applied consistently. Unsigned previews are clearly labeled and
are not a substitute for a signed release.

## Unsigned preview releases

The first unsigned preview,
[`v0.1.0-preview.1`](https://github.com/ACT91/Developaa/releases/tag/v0.1.0-preview.1),
was published on 2026-12-14 from commit `e47236d`. It contains the Windows
MSI/NSIS and Linux DEB installers, `SHA256SUMS`, and GitHub attestations.

While signing credentials are unavailable, the manual `Unsigned preview release`
workflow can prepare later Windows/Linux drafts:

```sh
gh workflow run "Unsigned preview release" --ref main -f tag=v0.1.0-preview.2
```

It builds the MSI/NSIS and DEB packages, writes `SHA256SUMS`, attests the
artifacts, and creates a **draft** prerelease. It must be dispatched from
`main`, and it does not include macOS. Review the draft and its artifacts before
publishing. Windows shows an "Unknown publisher" or SmartScreen warning because
the preview is unsigned. Prerelease tags such as `v0.1.0-preview.1` do not
trigger the signed-release workflow. If the draft is wrong, delete the draft and
its tag before re-running.

## Signed release workflow

The workflow in `.github/workflows/release.yml` runs on stable `v*` tags and
ignores prerelease tags such as `v0.1.0-rc.1`.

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
   creates a **draft** release with generated release notes. Verify the draft
   artifacts before publishing it manually.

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

### Free OSS signing (Windows)

[SignPath Foundation](https://signpath.org/) provides free OV-level Authenticode
signing to qualifying OSI-licensed open-source projects. The certificate is
issued to SignPath Foundation, so users see **SignPath Foundation** as the
publisher rather than Developaa.

Requirements include a public, actively maintained repository, an existing
release in the form to be signed, a published code signing policy, multi-factor
authentication, and manual approval of every signing request. Integration is
through SignPath.io and is not configured until the project is accepted.

- Application: <https://signpath.org/apply>
- Policy: [code-signing-policy.md](code-signing-policy.md)
- Eligibility assessment and ready-to-send text:
  [signpath-application.md](signpath-application.md)
- Current status: applied 2026-12-14 and declined the same day for insufficient
  public visibility. SignPath encouraged reapplication once the project has
  broader recognition. The unsigned preview stays unsigned; a paid subscription
  is out of budget. The terms' "no hacking tools" clause remains an open
  question for a reapplication.

[Certum's Open Source Code Signing](https://shop.certum.eu/open-source-code-signing-on-simplysign.html)
is a low-cost fallback (from €49/year at the time of writing) if the free
program is unavailable or the SignPath Foundation publisher name is unsuitable.

### Paid signing (macOS)

Trusted macOS distribution requires an Apple Developer Program membership
(US$99/year), a Developer ID Application certificate, and notarization. No Mac
hardware is required to create or use these credentials, but the membership fee
cannot be avoided. Until it is configured, macOS packages remain unsigned and
are not published as supported installers.

The workflow has not been run with paid signing secrets. Do not call the release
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
   signature check is missing, and it creates a **draft** release.
8. Download the draft artifacts on a clean machine. Verify `SHA256SUMS`, the
   GitHub attestation, the Windows Authenticode signature, and the macOS
   signature and notarization ticket. Install, launch, register a project,
   remove it, and uninstall. On a clean machine with VS Code, also open
   Developaa's Extensions view, install the bundled connector in one click, and
   confirm live diagnostics arrive without a terminal before calling the
   connector workflow verified.
9. Publish the verified draft with its checksum and installation notes. If an
   artifact is wrong, keep the release as a draft or mark it as a pre-release
   and publish a corrected version; see [Rollback](#rollback).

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
- When Windows signing credentials are configured, binaries and installers are
  Authenticode-signed and timestamped. Unsigned previews are labeled as such.
- When Apple credentials are configured, macOS bundles are Developer ID-signed
  and notarized. Current unsigned previews do not include macOS.
- Linux packages are not distribution-signed; verify the SHA-256 digest and the
  GitHub attestation, which binds the artifact to the workflow, commit, and
  repository.
- Rust dependencies are checked by RustSec, and npm dependencies by `npm audit`
  in CI. SQLx 0.9.1 desktop features exclude `mysql-rsa`, so the desktop
  lockfile contains no `rsa` crate, and bundled `libsqlite3-sys` is 0.40.0
  within SQLx's `<0.41.0` constraint; `.cargo/audit.toml` currently has no
  advisory ignore entries.

## Known release gaps

- Windows signing was declined by the free SignPath Foundation program on
  2026-12-14 for insufficient public visibility; no signed Windows release has
  been produced, and reapplication is welcome as adoption grows.
- The only public release is the unsigned Windows/Linux `v0.1.0-preview.1`
  preview.
- macOS signing and notarization require the paid Apple Developer Program and
  are deferred.
- No stable tag has been released through the signed-release workflow.
- No Intel or universal macOS build is produced.
- No Linux RPM, AppImage, or ARM64 build is produced.
- There is no auto-updater, update channel, or rollback client.
- The bundled VS Code-family VSIX and in-app install flow are implemented in
  source builds with unit, packaging, mocked-IPC UI smoke tests, and a
  fresh-data-directory real desktop UI check on Windows against a real VS Code
  CLI/extension; clean-machine verification with a real editor and a fresh
  preview build are still pending. The published `v0.1.0-preview.1` installers
  predate this flow. JetBrains and Neovim connectors require source builds and
  have no in-app installer; the UI states this instead of offering dead
  buttons.
- There is no automated cross-version installer upgrade test.
- The macOS release job validates the app signature and notarization ticket, but
  the final DMG should also be checked with `spctl` and Gatekeeper on a clean
  machine before publishing.

These gaps block declaring M2 complete and publishing a signed developer
preview. They are documented rather than hidden.
