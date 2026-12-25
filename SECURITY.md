# Security policy

Developaa is a local-first desktop application. It has no account system, no
telemetry endpoint, and no background upload path. Explicit developer-initiated
actions (HTTP requests, database queries, registry latest-release checks, and the
confirmed OSV.dev advisory lookup) send only what their documentation describes.
The security model
and accepted residual risks are documented in
[docs/security/review.md](docs/security/review.md) and
[docs/security/privacy.md](docs/security/privacy.md).

## Supported versions

| Version | Supported | Notes |
| --- | --- | --- |
| `0.1.x` preview | Best effort | Unsigned Windows/Linux preview; no macOS package is published |
| Older previews | No | Upgrade to the latest preview |

No signed stable release exists yet. `v0.1.0-preview.1` is an unsigned
prerelease, and Microsoft Windows will show an "Unknown publisher" or
SmartScreen warning when it is installed.

## Report a vulnerability

**Do not open a public issue for a suspected vulnerability.**

Use GitHub private vulnerability reporting:

<https://github.com/ACT91/Developaa/security/advisories/new>

Please include:

- the affected version or commit and the operating system;
- reproduction steps or a minimal proof of concept;
- the expected and observed behavior;
- the impact and the attacker's prerequisites;
- whether the issue requires a malicious project, a malicious plugin, a
  compromised webview, a same-user process, or a remote service;
- any suggested fix or mitigation.

If private reporting is unavailable, open a minimal public issue asking for a
private channel. Do not include exploit details in that issue.

## Scope

In scope:

- local IPC authentication, framing, and transport permissions;
- Tauri command validation, CSP, and webview capabilities;
- source-viewer path containment and sensitive-file handling;
- HTTP inspector and read-only PostgreSQL, MySQL, and SQLite database
  inspectors;
- the OSV.dev advisory lookup, the npm/crates.io/PyPI/Packagist latest-release
  lookup, and their package-identity data boundaries;
- the explicit local npm installed-state metadata check, including its
  path-containment and size limits;
- project-script launch and managed-service lifecycle;
- application-log and plugin-audit export;
- plugin package validation, capability grants, WASM host limits, and
  same-user worker-process containment;
- release workflow, checksums, and build provenance;
- dependency and supply-chain issues that affect shipped components.

Out of scope:

- attacks that require the attacker to already control the user's operating
  system account; that account is the documented trust boundary;
- a compromised webview that only exercises commands the UI can already invoke,
  unless it crosses an additional documented boundary;
- the intentional ability to send HTTP requests to localhost or private
  networks;
- running project scripts, which execute project-defined code with the
  developer's privileges;
- social engineering, physical access, and local denial of service that does
  not cross a documented boundary;
- third-party dependency issues that are already public and have no
  Developaa-specific impact. Report those upstream, but tell us if a shipped
  version is affected.

## Response expectations

Developaa is maintained by one person without dedicated security funding. The
targets below are best effort, not a commercial service-level agreement:

- acknowledge a complete report within 5 business days;
- provide initial triage within 10 business days;
- coordinate disclosure after a fix or mitigation is available.

There is no bug bounty. Credit is offered unless you prefer to remain anonymous.

## Independent review status

The current review record is a maintainer self-review. It is **not** an
independent audit or penetration test. An external review is being pursued, and
the reviewer packet is in
[docs/security/external-review/README.md](docs/security/external-review/README.md).
Until an independent report is completed and its findings are triaged, do not
treat the preview as security-certified.

## Good-faith research

We support good-faith security research that stays within the scope above,
uses the researcher's own projects and test data, avoids privacy violations and
data destruction, and reports privately with reasonable time to fix. We will not
treat such research as abuse. This statement describes intent; it is not a legal
agreement or a waiver of any rights.
