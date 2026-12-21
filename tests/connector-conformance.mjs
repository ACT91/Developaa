/**
 * Runs the connector protocol conformance suite against a temporary headless
 * engine plus the VS Code connector client.
 *
 * 1. Builds and starts a private headless engine with a temporary data dir.
 * 2. Runs the wire-level protocol checks from `tests/connector-kit.mjs`.
 * 3. Runs the VS Code connector client against the engine and local fault
 *    injection servers for negotiation, rate limits, errors, and reconnects.
 * 4. Stops the engine and removes temporary files.
 *
 * Run with: node tests/connector-conformance.mjs
 */
import assert from "node:assert/strict";
import path from "node:path";
import { fileURLToPath } from "node:url";

import {
  runConnectorProtocolChecks,
  runVscodeConnectorChecks,
  startHeadlessEngine,
} from "./connector-kit.mjs";
import { runNeovimConnectorChecks } from "./neovim-conformance.mjs";
import { runJetbrainsConnectorChecks } from "./jetbrains-conformance.mjs";

const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  ".."
);

const engine = await startHeadlessEngine({ repoRoot, build: true });
try {
  assert.equal(engine.runtime.protocolVersion, "1.0");
  assert.ok(engine.runtime.token.length >= 32);
  await runConnectorProtocolChecks(engine);
  await runVscodeConnectorChecks(engine);
  await runNeovimConnectorChecks(engine);
  await runJetbrainsConnectorChecks(engine);
  console.log("\n\u2713 Connector conformance suite passed");
} finally {
  await engine.stop();
}
