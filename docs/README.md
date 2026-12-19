# Developaa project references

The root [README](../README.md) covers setup. The single feature guide is
[FEATURES.md](../FEATURES.md); it describes current behavior, limits, and
release gates.

| Reference | Purpose |
| --- | --- |
| [Roadmap](../Roadmap.md) | Ordered engineering milestones and Developer Preview gate |
| [Architecture overview](architecture/overview.md) | Runtime, data flow, persistence, and process model |
| [Plugin architecture](architecture/plugins.md) | Local plugin host and marketplace design status |
| [Plugin decisions](architecture/plugin-adrs.md) | V1 implementation decisions and remaining security gates |
| [Plugin developer guide](plugins/README.md) | Scaffold, build, sign, install, test, and reference documentation for plugin authors |
| [Plugin manifest schema](../schemas/plugins/manifest-v1.schema.json) | Manifest validation contract |
| [Plugin capability schema](../schemas/plugins/capability-v1.schema.json) | Capability and UI contribution definitions |
| [Local IPC protocol](protocol/ipc.md) | Authenticated transport, methods, events, and limits |
| [Connector development guide](protocol/connectors.md) | Connector contract, conformance checklist, and local conformance kit |
| [Security and privacy](security/privacy.md) | Local data flow and actual security boundaries |
| [Security review](security/review.md) | M2 security review record, findings, and accepted risks |
| [Release engineering](release/README.md) | Supported platforms, versioning, signing, release checklist, and upgrades |
| [Auto-update design](release/auto-update.md) | Opt-in, signed, recoverable update design (not implemented) |
| [Changelog](../CHANGELOG.md) | User-visible changes and unreleased status |
| [Getting started](development/getting-started.md) | Build, run, and troubleshooting |
