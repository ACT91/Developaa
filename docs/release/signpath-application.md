# SignPath Foundation application

[SignPath Foundation](https://signpath.org/) provides free Authenticode signing
to qualifying open-source Windows projects. The certificate is issued to SignPath
Foundation, so the publisher shown to users is **SignPath Foundation**, not
Developaa.

## Status

- Assessment prepared: 2026-12-15
- Application submitted: no
- Decision: clarify eligibility and build reputation evidence before applying

## Why the application is held

Two conditions in the [Foundation terms](https://signpath.org/terms) are not
clearly met yet.

### 1. Verifiable reputation

The terms say SignPath "cannot sign binaries based on source code that nobody
knows" and requires "a certain verifiable reputation" for executable programs.
Public write-ups of 2026 applications report rejection when the only evidence
was the repository itself; reviewers asked for independent reviews, articles,
community discussion, or other proof that people outside the project use it.

Current public signals are weak:

- repository created 2026-12-08;
- 0 stars, 0 forks, 1 watcher;
- 1 contributor;
- OpenSSF criticality score 0.08;
- no package dependents;
- the first preview was published 2026-12-13.

The Anthropic OSS Scanner triage reached the same conclusion on 2026-12-15
("under 6 months old", "little sign that others use it").

### 2. The "no hacking tools" clause

The terms exclude:

> security diagnosis tools that actively scan for and highlight exploitable
> vulnerabilities, e.g. by identifying unprotected network ports, missing
> password protection etc.

Developaa includes two features that a reviewer could place in that category:

- **Listening-port inspection.** It reads the operating system's TCP listeners
  and shows address, port, process name, and PID. It is read-only, local-only,
  and does not capture traffic, scan remote hosts, or infer conflicts.
- **Pattern-based security scan.** It reads bounded project files in the
  registered workspace and reports likely secrets and disabled TLS verification
  so the developer can fix them. It does not probe systems or exploit anything.

[The code signing policy](code-signing-policy.md#security-features) explains why
these are developer diagnostics rather than exploitation tools. The clause names
port identification explicitly, though, so the project should not apply while
assuming the reviewer will agree. A wrong assumption here could lead to a
revoked certificate, not just a rejection.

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

## Application fields

Ready to paste once the two concerns are resolved:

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
| Project description | Developaa is a local-first desktop workspace for software developers: project registration, service management, local port and dependency inspection, HTTP and PostgreSQL inspectors, a source viewer, a bounded security scan, and a local WebAssembly plugin host. It has no accounts, telemetry, or upload path for workspace data. Windows installers are built by public GitHub Actions workflows from tagged commits. |

## Clarification email

Send from `mwactac@gmail.com` to <support@signpath.io> before applying:

```text
Subject: Eligibility question before applying: developer diagnostics and the
"no hacking tools" clause

Hello SignPath team,

I maintain Developaa, an MIT-licensed, local-first desktop workspace for
software developers (https://github.com/ACT91/Developaa). I am preparing an
application for the Foundation program and want to check one point in the
terms before submitting.

Developaa includes a read-only diagnostics view that lists the user's own
listening TCP ports (address, port, process name, PID) and a pattern-based scan
of the user's own project files for committed secrets and disabled TLS
verification. Neither feature scans remote hosts, captures traffic, probes
services, or exploits anything; both only report what is already present on the
developer's machine so the developer can fix it.

The terms exclude "security diagnosis tools that actively scan for and highlight
exploitable vulnerabilities, e.g. by identifying unprotected network ports". Do
these read-only developer diagnostics fall inside that exclusion, or may the
project still apply for a Foundation certificate?

I also understand the program expects verifiable reputation. The project is new
(the first preview was published in December 2026), so I would appreciate
guidance on whether to apply now or wait until there is independent usage
evidence.

Thank you,
Stanley Gersom
Maintainer
mwactac@gmail.com
```

## If SignPath declines

The project stays on the unsigned Windows preview, with `SHA256SUMS` and GitHub
attestations, until a free or sponsored signing route is found. Paid
Authenticode certificates and the Apple Developer Program remain out of budget.
Record the outcome here and in [the security review](../security/review.md).
