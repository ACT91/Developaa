# Schemas

These JSON schemas document wire contracts for tooling and connector authors.
They are not used at runtime; the canonical definitions live in Rust:

| Schema | Canonical Rust type |
| --- | --- |
| `protocol/runtime.schema.json` | `developaa_protocol::runtime::RuntimeInfo` |
| `events/core-event.schema.json` | `developaa_core::CoreEvent` and the types in `developaa_protocol::types` |

When a wire type changes, update both the Rust definition and the matching
schema. Protocol compatibility rules are described in
[docs/protocol/ipc.md](../docs/protocol/ipc.md).
