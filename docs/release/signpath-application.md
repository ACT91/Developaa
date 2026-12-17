# SignPath Foundation application

[SignPath Foundation](https://signpath.org/) provides free Authenticode signing
to qualifying open-source Windows projects. The certificate is issued to SignPath
Foundation, so the publisher shown to users is **SignPath Foundation**, not
Developaa.

## Status

- Submitted: 2026-12-14
- Decision: **declined** on 2026-12-14 by SignPath Foundation (Phillip Deng,
  OSS support)
- Reason: the project does not yet show enough public trust and visibility
- Next step: reapply once the project has broader recognition; Windows
  installers stay unsigned until then
- Paid SignPath subscription: available, but out of budget

SignPath's decision:

> The Foundation program is designed for projects that have already established
> a certain level of public trust and visibility, so when evaluating
> applications we look for external signals such as community adoption (GitHub
> stars, forks, contributors), external articles, independent references or
> discussions (Reddit, Stack Overflow, YouTube, etc.) or institutional backing,
> and evidence of sustained activity and engagement.
>
> At the moment your project doesn't yet show enough of these signals for us to
> issue a Foundation certificate in our name.

SignPath encouraged reapplication once the project gains broader recognition.

## Why the application was declined

The public signals at the time were thin:

- repository created 2026-12-08;
- 0 stars, 0 forks, 1 watcher;
- 1 contributor;
- OpenSSF criticality score 0.08;
- no package dependents;
- the first preview was published 2026-12-13;
- no independent articles, reviews, or community discussion.

The Anthropic OSS Scanner triage reached the same reading on 2026-12-15
("under 6 months old", "little sign that others use it"). The rejection is about
visibility, not code quality or licensing.

## Open question for a reapplication

The Foundation terms exclude:

> security diagnosis tools that actively scan for and highlight exploitable
> vulnerabilities, e.g. by identifying unprotected network ports, missing
> password protection etc.

Developaa includes two features a reviewer could place in that category:

- **Listening-port inspection.** It reads the operating system's TCP listeners
  and shows address, port, process name, and PID. It is read-only, local-only,
  and does not capture traffic, scan remote hosts, or infer conflicts.
- **Pattern-based security scan.** It reads bounded project files in the
  registered workspace and reports likely secrets and disabled TLS verification
  so the developer can fix them. It does not probe systems or exploit anything.

SignPath did not cite this clause in the decision, so it is unresolved rather
than a confirmed blocker. Before reapplying, ask whether these read-only
developer diagnostics fall inside the exclusion. A wrong assumption here could
lead to a revoked certificate, not just a rejection.

[The code signing policy](code-signing-policy.md#security-features) explains why
these are developer diagnostics rather than exploitation tools.

## Conditions already met

- MIT license, no dual licensing, no proprietary components.
- Public repository and public CI build scripts.
- An existing release in the form to be signed: the unsigned
  `v0.1.0-preview.1` Windows MSI and NSIS installers.
- Active maintenance and documented functionality.
- [Code signing policy](code-signing-policy.md) using the required wording, with
  roles, MFA, build provenance, privacy policy, and uninstallation.
- Manual approval before any signing request.
- GitHub Actions builds with locked dependencies, `SHA256SUMS`, and artifact
  attestations.

## Reapplication readiness

Apply again at <https://signpath.org/apply> once there is evidence outside the
repository that people use and evaluate the project:

- independent articles, reviews, videos, or community discussions;
- stars, forks, contributors, and dependent projects;
- sustained release and issue activity;
- ideally an independent security review, which also serves the M2 gate.

Before submitting, send the clarification email below and update this record
with the answer. Do not apply while assuming the diagnostics are out of scope.

## Application fields

Ready to reuse for a reapplication:

| Field | Value |
| --- | --- |
| Repository | <https://github.com/ACT91/Developaa> |
| Homepage | <https://github.com/ACT91/Developaa> |
| Download / release page | <https://github.com/ACT91/Developaa/releases> |
| License | MIT |
| Build system | GitHub Actions |
| Artifacts | Windows x86_64 MSI and NSIS installers |
| Code signing policy | <https://github.com/ACT91/Developaa/blob/main/docs/release/code-signing-policy.md> |
| Privacy policy | <https://github.com/ACT91/Developaa/blob/main/docs/security/privacy.md> |
| Contact | `mwactac@gmail.com` |
| Project description | Developaa is a local-first desktop workspace for software developers: project registration, service management, local port and dependency inspection, HTTP and PostgreSQL/MySQL/SQLite database inspectors, a source viewer, a bounded security scan, and a local WebAssembly plugin host. It has no accounts, telemetry, or upload path for workspace data. Windows installers are built by public GitHub Actions workflows from tagged commits. |

## Clarification email

Send from `mwactac@gmail.com` to <support@signpath.io> before reapplying:

```text
Subject: Reapplication question: developer diagnostics and the "no hacking
tools" clause

Hello SignPath team,

I applied for the Foundation program in December 2026 and was encouraged to
reapply once Developaa (https://github.com/ACT91/Developaa) has broader
recognition. Before I do, I want to check one point in the terms.

Developaa includes a read-only diagnostics view that lists the user's own
listening TCP ports (address, port, process name, PID) and a pattern-based scan
of the user's own project files for committed secrets and disabled TLS
verification. Neither feature scans remote hosts, captures traffic, probes
services, or exploits anything; both only report what is already present on the
developer's machine so the developer can fix it.

The terms exclude "security diagnosis tools that actively scan for and highlight
exploitable vulnerabilities, e.g. by identifying unprotected network ports". Do
these read-only developer diagnostics fall inside that exclusion, or may the
project apply for a Foundation certificate?

Thank you,
Stanley Gersom
Maintainer
mwactac@gmail.com
```

## Alternatives

- **Paid SignPath subscription:** available, but out of budget.
- **Certum Open Source Code Signing:** low-cost, but out of budget.
- **Unsigned Windows preview:** current state; integrity comes from
  `SHA256SUMS` and GitHub artifact attestations, and users see an unsigned
  installer warning.
- **macOS:** requires the paid Apple Developer Program and remains deferred.

The project stays on the unsigned Windows preview until a free or sponsored
signing route is available. Record any new application and its outcome here and
in [the security review](../security/review.md).
