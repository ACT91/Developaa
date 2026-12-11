import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const manifest = JSON.parse(await readFile(path.join(root, "schemas/plugins/manifest-v1.schema.json"), "utf8"));
const capability = JSON.parse(await readFile(path.join(root, "schemas/plugins/capability-v1.schema.json"), "utf8"));
const signature = JSON.parse(await readFile(path.join(root, "schemas/plugins/signature-v1.schema.json"), "utf8"));

assert.equal(manifest.properties.manifestVersion.const, "1");
assert.equal(manifest.properties.apiVersion.const, "1");
assert.equal(manifest.properties.runtime.const, "wasm32-wasip2");
assert.deepEqual(manifest.properties.capabilities.items, { $ref: "capability-v1.schema.json#/$defs/capabilityRequest" });
assert.ok(capability.$defs.capabilityRequest.properties.id.enum.includes("workspace.projects.read"));
assert.ok(!capability.$defs.capabilityRequest.properties.id.enum.includes("process.exec"));
assert.equal(signature.properties.algorithm.const, "ed25519");
assert.equal(signature.properties.keyId.pattern, "^ed25519:[0-9a-f]{16}$");
assert.deepEqual(signature.required, [
  "schemaVersion",
  "algorithm",
  "keyId",
  "publicKey",
  "manifestSha256",
  "signedAt",
  "signature",
]);
console.log("Plugin schema smoke check passed");
