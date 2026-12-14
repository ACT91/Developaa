# Code signing policy

Free code signing provided by SignPath.io, certificate by SignPath Foundation.

Developaa is an MIT-licensed, local-first desktop application. Windows release
artifacts are built by GitHub Actions from the public repository and are
submitted to SignPath.io for signing only after a maintainer approves the
release. Until the project is accepted into the SignPath Foundation program,
Windows packages are unsigned.

## Signed scope

- **Signed by SignPath Foundation:** Windows x86_64 MSI and NSIS installers
  produced from a stable `v*` tag by the signed-release workflow.
- **Not signed by SignPath:** Linux DEB packages (integrity comes from
  `SHA256SUMS` and GitHub artifact attestations) and upstream dependency
  binaries included in the installers.
- **macOS:** not signed or notarized. Trusted macOS distribution requires a paid
  Apple Developer Program membership; no supported macOS installer is published
  until those credentials are configured.

## Security features

Developaa's security view and local port list are read-only diagnostics for the
user's own registered projects. They do not exploit vulnerabilities, bypass
security controls, scan remote systems, or capture network traffic. The security
scan reports likely secrets and disabled TLS verification in project files so
the developer can fix them.

## Roles

The project currently has a single maintainer.

- **Authors and committers:** [@ACT91](https://github.com/ACT91)
- **Reviewers:** [@ACT91](https://github.com/ACT91). Changes are reviewed before
  they are merged.
- **Approvers:** [@ACT91](https://github.com/ACT91). Every signing request is
  approved manually after CI produces the release artifacts.

Multi-factor authentication is required for GitHub and SignPath access.

## Build and release process

- Public source and build scripts:
  <https://github.com/ACT91/Developaa>
- Builds run in public GitHub Actions workflows with locked Rust and npm
  dependencies.
- Stable release tags trigger the `Signed release` workflow. Every artifact is
  built from the tagged commit.
- Signing is a separate manual approval step after the installers are built and
  verified.
- Every release publishes `SHA256SUMS` and a GitHub artifact attestation that
  binds the artifacts to the repository, workflow, and commit.

## Privacy and uninstallation

- Privacy policy: [docs/security/privacy.md](../security/privacy.md)
- Developaa does not upload source contents, workspace data, or telemetry. Logs
  are exported only after the developer reviews a sanitized preview.
- Windows installers register an uninstaller in **Apps & features**. Project data
  under the platform data directory is left in place unless the user removes it;
  uninstalling the application never deletes project folders.

## Contact

Report a signing or release concern through
<https://github.com/ACT91/Developaa/issues>.
