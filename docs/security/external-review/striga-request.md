# Striga open-source audit request

[Striga](https://striga.ai/open-source) offers free audits to qualifying
open-source projects. Acceptance is discretionary. This is the request text to
send through <https://striga.ai/contact/open-source> or the contact address on
that page.

## Status

- Prepared: 2026-12-14
- Submitted: no
- Blocker: the request needs the maintainer's name, email, and confirmation that
  the project may be discussed with the vendor.

## Request text

```text
Subject: Free open-source audit request — Developaa (MIT, local-first developer desktop app)

Hello Striga team,

I maintain Developaa, an MIT-licensed, local-first desktop workspace for
software developers. I am requesting consideration for your open-source
maintainer programme.

Project: Developaa 0.1.0
Repository: https://github.com/ACT91/Developaa
License: MIT
Release: https://github.com/ACT91/Developaa/releases/tag/v0.1.0-preview.1
Review packet:
https://github.com/ACT91/Developaa/blob/main/docs/security/external-review/README.md
Threat model:
https://github.com/ACT91/Developaa/blob/main/docs/security/external-review/threat-model.md

Developaa is a Tauri 2 desktop application with a Rust engine, a local JSON-RPC
IPC server, a VS Code connector, HTTP and PostgreSQL inspectors, a source
viewer, and a local WebAssembly plugin host. It is local-first: there is no
account system, no telemetry endpoint, and no upload path for workspace data.
The highest-risk areas are the webview-to-Rust command boundary, file
containment and export writes, project-script launch, the HTTP/PostgreSQL
inspectors, local IPC authentication, and plugin capability isolation.

I have completed an internal review and published the controls and accepted
risks at:
https://github.com/ACT91/Developaa/blob/main/docs/security/review.md

The project is unfunded, so I am looking for a free or sponsored review rather
than a paid engagement. I can provide a written scope, build instructions,
disposable test projects, and a coordinated-disclosure contact. I am happy to
credit the reviewer and publish a summary if that is acceptable.

Could you confirm whether Developaa fits the programme and what the next step
would be?

Thank you,
NAME
ROLE
EMAIL
GITHUB: https://github.com/ACT91
```

## What to attach or link

- the reviewer packet;
- the threat model and attack-surface inventory;
- the internal review record;
- the published preview and its `SHA256SUMS`;
- the code-signing policy, if supply-chain review is in scope.

## If accepted

1. Agree on scope and a private channel before sharing any non-public detail.
2. Give the reviewer the build/test commands from the packet.
3. Record the engagement in [the review record](../review.md), including the
   reviewer, date, scope, and report location.
4. Triage every finding; fix or explicitly accept it.
5. Ask for retesting and publish a summary with consent.
