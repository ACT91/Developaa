# Anthropic OSS Scanner enrollment

[Anthropic OSS Scanner](https://github.com/anthropics/oss-scanner) is a free,
opt-in service that builds a public repository in an isolated VM and emails
model-generated vulnerability reports to the project's primary contact. Reports
are not reviewed by a human before they are sent. It is useful external
automation, but it **does not** satisfy Developaa's independent human review
gate.

## Status

- Prepared: 2026-12-14
- Submitted: no
- `primary_contact`: `mwactac@gmail.com` (confirmed by the maintainer on
  2026-12-15; already public in the repository's commit history)
- Blocker: none before opening the pull request; the CLA still has to be signed
  after the pull request is opened.

## What the scanner needs

1. A public repository with an OSI-approved license. Developaa is MIT.
2. A project directory in a pull request to `anthropics/oss-scanner`:
   `projects/developaa/`.
3. A `project.yaml` with a public `primary_contact` address.
4. A build recipe. Developaa keeps it at
   [`.oss-scanner/Dockerfile`](../../../.oss-scanner/Dockerfile); the project
   entry points at that path.
5. A threat model. Developaa keeps it at
   [docs/security/external-review/threat-model.md](threat-model.md); the project
   entry points at that path.
6. Optional but recommended: report and patch guidelines in
   `.oss-scanner/report_guidelines.md` and `.oss-scanner/patch_guidelines.md`.
   Both are plain text and must stay under 16 KiB.
7. A signed Contributor License Agreement. The scanner repository's bot posts
   instructions on the first pull request.
8. Optional: private vulnerability reporting and `oss-scanner` as a trusted
   reporter, if GitHub advisory output is enabled.

## Project entry

Create `projects/developaa/project.yaml` in the scanner repository:

```yaml
repo: https://github.com/ACT91/Developaa#main
primary_contact: mwactac@gmail.com
homepage: https://github.com/ACT91/Developaa
dockerfile: .oss-scanner/Dockerfile
threat_model: docs/security/external-review/threat-model.md
report_guidelines: .oss-scanner/report_guidelines.md
patch_guidelines: .oss-scanner/patch_guidelines.md

output_format:
  email:
    min_severity: low
  github_security_advisory:
    min_severity: none
```

`primary_contact` is public. Use an address you are willing to publish. A
dedicated alias such as `security@your-domain` is better than a personal
mailbox. Do not use a GitHub `users.noreply.github.com` address unless you have
confirmed it receives external mail.

The GitHub advisory channel is disabled in this enrollment because it also
requires `oss-scanner` to be added as a trusted reporter in the repository's
private vulnerability reporting settings, which is a GitHub UI setting rather
than a REST API operation. Email delivery works without that channel. After the
trusted reporter is configured, raise `github_security_advisory.min_severity`
to `high` in the scanner entry.

## Validation before opening the pull request

In a clone of `anthropics/oss-scanner` with Docker available:

```sh
python tools/validate.py
tools/check developaa
```

`tools/check` builds the Dockerfile and runs the tests in the resulting image.
This validates the enrollment before review. The Developaa repository cannot run
this locally without Docker; the GitHub-hosted runner used by CI does have
Docker if a dry-run workflow is needed.

## Pull request checklist

- [ ] `projects/developaa/project.yaml` is the only added project directory.
- [ ] `primary_contact` is public and monitored.
- [ ] `repo` points at `https://github.com/ACT91/Developaa#main`.
- [ ] `dockerfile` points at `.oss-scanner/Dockerfile`.
- [ ] `threat_model` points at the reviewer threat model.
- [ ] `python tools/validate.py` passes.
- [ ] `tools/check developaa` builds and tests successfully.
- [ ] The CLA bot's instruction has been followed.
- [ ] If GitHub advisories are enabled, `oss-scanner` is a trusted reporter.

## Handling reports

- Treat every report as a lead, not a confirmed vulnerability.
- Reproduce it against the current `main` before changing code.
- Record confirmed findings in [the review record](../review.md).
- Do not publish model-generated findings without verification; they may be
  false positives or may include details that are not yet fixed.
- Re-run the scanner after fixes when possible.

## Privacy and scope

The repository is public, so the scanner sees only public source. The audit VM
has no Internet access after the build. Reports are emailed to the contact
address and, if enabled, sent as GitHub security advisories. The service's terms
are at <https://red.anthropic.com/oss-scanner/terms>.
