# Auto-update design

**Status:** partial. The preview desktop app contains a manual update check and
checksum-verified download flow (Settings > App updates). It performs no
background update checks and never installs or executes an update. Signed
in-app installation, launch, health checks, rollback, and the signed manifest
described below are not implemented. Until the delivery prerequisites are met,
users install downloaded preview installers manually.

## Implemented preview flow (manual)

The current source implements a narrow manual preview flow:

- **Manual check only.** Clicking **Check for updates** in Settings performs one
  HTTPS GET to the fixed GitHub release list
  (`https://api.github.com/repos/ACT91/Developaa/releases?per_page=20`) with a
  `Developaa/<version>` user agent. The app does not check on startup, on a
  timer, or in the background. If a newer published release exists for the
  current platform, it additionally fetches that release's `SHA256SUMS` asset.
  The check contacts no other host and sends no account, device, installation,
  or usage identifier.
- **Platform scope.** In-app checks and downloads select Windows x86_64 NSIS
  (`-setup.exe`, preferred over `.msi`) or Linux x86_64 `.deb` assets. macOS
  and other platforms are reported as unsupported instead of being offered an
  installer.
- **Explicit download and checksum verification.** Clicking **Download update**
  fetches only the selected installer asset, streamed to a `.part` file under
  `<data dir>/updates/<tag>/`, capped at 512 MB and checked against the size
  declared in release metadata. The final file is renamed into place only when
  the streamed byte count matches and the SHA-256 digest matches the entry in
  the release's `SHA256SUMS` asset. A mismatched download is deleted and the
  check fails closed.
- **No automatic install or execution.** A verified download is shown with its
  path, size, digest, `Preview - unsigned` label, and manual installation
  instructions. **Show downloaded file** reveals it in the OS file manager.
  Nothing is executed, installed, or restarted by the app. Downloads can be
  deleted manually from `<data dir>/updates/`.
- **Failure handling.** Network, HTTP, size, checksum, missing-asset, and
  malformed-metadata errors are shown in Settings and leave the current
  installation untouched. Results and downloaded files are not tracked with
  telemetry.

**Trust limitation.** The release list and `SHA256SUMS` are read from GitHub
without a signed manifest or pinned release key, and preview installers are
unsigned. The digest check detects transfer corruption or a mismatch between
the asset and the same release's `SHA256SUMS`; it does not establish independent
authenticity in the sense of the trust model below. The flow is therefore
labeled `Preview - unsigned` and requires manual installation. It is not the
signed, pinned, atomic updater described in the rest of this document.

## Signed auto-update requirements

These constraints apply to a future signed in-app updater. The preview manual
flow above does not satisfy them yet.

## Goals

- Let a developer receive security and reliability fixes without reinstalling.
- Keep every update opt-in, signature-verified, and recoverable.
- Preserve the local-first promise: no account, no telemetry, no silent data
  collection, and a fully usable application while offline.
- Never trade a working installation for an update that cannot start.

## Non-goals

- Measuring adoption, retention, or update success through telemetry.
- Silent installation, silent channel changes, or forced updates.
- Updating plugins through the desktop updater. Plugin updates remain a separate
  signed lifecycle with their own permission approval.
- Supporting downgrades across a storage schema increase.

## Trust model

An update is trusted only when all of the following hold:

1. The update metadata is fetched over HTTPS from a configured first-party
   endpoint.
2. The metadata is signed by a release key whose public key is pinned in the
   installed application.
3. The downloaded artifact matches the SHA-256 digest in the signed metadata.
4. The artifact carries the platform code signature (Authenticode on Windows,
   Developer ID plus notarization on macOS) and the operating system accepts it.
5. The artifact version is newer than the installed version, unless the user
   explicitly chooses a recovery build.
6. The artifact's supported schema range can open the current data directory, or
   the user has approved a migration with a verified backup.

TLS alone is not sufficient. A compromised CDN or account must not be able to
serve an executable that the application will run. Signing keys are separate
from TLS keys, stored offline or in a hardware-backed release environment, and
rotated through a signed key-transition record. A compromised key requires a
new release signed by the previous key or a manual reinstall, and a published
security advisory.

## Metadata

A signed manifest contains, at minimum:

- schema version of the manifest itself;
- application version and release channel;
- per-platform artifact URL, size, SHA-256 digest, and platform signature
  metadata;
- minimum supported storage schema and maximum schema the update can migrate;
- minimum application version that may update directly;
- publication timestamp and an expiry;
- release notes URL and a short human-readable summary;
- rollout percentage for staged delivery.

Artifact URLs must resolve to the configured release host. Redirects to other
hosts, `file:` URLs, and user-supplied update endpoints are rejected. The client
caps metadata and artifact sizes and applies download timeouts. Manifest
signature verification happens before any field is trusted, including the
artifact URL.

## User experience

- The default is **manual check**: a visible "Check for updates" action. The
  first check requires an explicit user action.
- A developer may opt into automatic checks. Automatic checks only notify; they
  do not download or install without consent. A separate explicit setting may
  allow automatic download, but installation still requires a clear action.
- The update dialog shows the current and target versions, channel, release
  notes, signature verification result, download size, and whether the update
  includes a storage migration.
- If a storage migration is included, the dialog states that a pre-update backup
  will be created and that rolling back after migration may require restoring
  that backup.
- Dismissal is remembered for that version. There are no repeated modal prompts.
- No account, device identifier, installation identifier, or usage event is
  sent. The update host necessarily sees the request's IP address and platform
  user agent; this is disclosed in the privacy documentation and is the only
  network metadata.
- The application works normally if the update host is unreachable. Failures
  are non-blocking and retried only on the next user action or scheduled check,
  with backoff and no background retry storm.

## Channels and staged rollout

- `stable` is the default. `beta` is available only after an explicit channel
  choice and remains selected until changed.
- Channel changes require confirmation and never happen implicitly based on a
  manifest response.
- Staged rollout uses a random bucket generated locally when the application is
  first installed. The bucket is hashed with the target version to decide
  eligibility. It is not transmitted, so it cannot identify a user, and it is
  not used for analytics.
- A release can be paused or withdrawn by changing signed metadata. Clients that
  already downloaded it must re-verify the manifest before install; if the
  release is withdrawn, installation stops.
- Security fixes may use a full rollout, but they still require explicit
  installation consent.

## Installation and rollback

Installation is atomic from the application's perspective:

1. Download to a temporary location owned by the user.
2. Verify digest, manifest signature, and platform signature.
3. Create a pre-update database backup if a migration is involved.
4. Quit managed services and close the database cleanly.
5. Hand installation to the platform mechanism (installer or app replacement).
6. Launch the new version with a health marker.
7. Mark the update successful only after the engine opens, the IPC endpoint
   starts, and the main window becomes responsive.

Recovery rules:

- **Before a schema migration:** the previous version remains installed or is
  retained as a rollback artifact. If the new version fails its health check,
  the previous version is restored automatically and the failure is reported.
- **After a schema migration:** automatic downgrade is unsafe because the
  previous version refuses the newer database. The application keeps the
  pre-update backup and offers a documented recovery path instead of silently
  reverting. A failed migration already restores the pre-migration backup at
  startup.
- A failed download or signature check leaves the current installation
  untouched.
- A rolled-back or failed update never deletes project data.

Platform behavior:

- **Windows:** use the signed MSI/NSIS installer in a quiet mode, then verify the
  installed executable's signature before launch.
- **macOS:** replace the signed, notarized `.app` atomically and let Gatekeeper
  validate it. Do not bypass quarantine or signature checks.
- **Linux:** DEB installations should be updated through the distribution's
  package manager or an explicit package install. A future AppImage build can
  use an in-app updater because it owns its bundle. An in-app updater must not
  silently run `sudo` or modify system packages.

## Data and schema compatibility

The update manifest declares the storage schema range. The client refuses an
update that cannot read the current database. A release that increases the
schema must ship an ordered migration, a pre-migration backup, and a tested
upgrade path from every supported prior version.

Staged rollout is paused when a migration bug is found. Recovery uses the
pre-update backup; users are told exactly where it is and how to restore it
while the application is closed. See
[release engineering](README.md#upgrade-and-data-preservation).

## Security review requirements

Before an updater ships, it must pass a dedicated review covering:

- manifest parsing, signature verification, and key rotation;
- redirect, URL, and download-size handling;
- artifact and platform-signature verification ordering;
- temporary-file permissions and cleanup;
- installer privilege boundaries and command injection;
- rollback and migration failure handling;
- supply-chain compromise of the release workflow;
- offline behavior and failure reporting without telemetry.

The preview manual flow has local loopback-fixture tests for available,
up-to-date, and tampered-artifact cases, URL and path validation tests, mocked
IPC UI tests, and a real desktop UI verification. The signed updater still
needs end-to-end tests with a local signed metadata server, tampered manifests,
expired metadata, withdrawn releases, downgrade attempts, interrupted
downloads, failed health checks, and failed migrations. None of those exist
yet.

## Delivery prerequisites

The updater is blocked until:

- signed Windows and macOS releases have been validated end to end;
- a first-party HTTPS update host and offline signing process exist;
- manifest signing keys, rotation, and revocation are documented and tested;
- the cross-version upgrade and rollback tests exist;
- the privacy documentation lists the update host as the only optional network
  destination;
- the security review above is complete.

Until then, the preview flow above only checks for and downloads a
checksum-verified installer; users install it manually. Any future signed
release is likewise installed manually until the signed updater exists and
passes the prerequisites above.
