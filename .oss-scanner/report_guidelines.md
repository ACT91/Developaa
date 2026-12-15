# How we would like reports written

## Layout and length

Keep each report to roughly one page. Use these sections, in this order:

1. Summary
2. Severity and confidence
3. Affected version and code (`file:line`)
4. Attacker starting position and prerequisites
5. Reproduction
6. Impact
7. Suggested fix

## What every report should state

- The exact command, IPC method, plugin API, HTTP/PostgreSQL path, or release
  workflow that reaches the faulty code.
- Whether the attacker needs local user access, a malicious project, a
  compromised webview, a malicious network peer, or a malicious plugin.
- Whether the finding is confirmed by a reproducer or is speculative.
- Which trust boundary is crossed. Developaa is local-first; same-user access is
  the documented trust boundary and is not, by itself, a vulnerability.
- Any secrets, source contents, database rows, or HTTP bodies that reach logs,
  exports, or error messages.

## Style

- Plain text or simple Markdown. One root cause per report.
- Start the title with the affected component, for example
  `export_plugin_audit: ...`.
- Do not publish the report or open a public issue. Send it to the project's
  primary contact.
- Mark model-generated reasoning as such; do not present an unverified guess as
  a confirmed exploit.
