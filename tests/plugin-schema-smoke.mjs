import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const manifest = JSON.parse(await readFile(path.join(root, "schemas/plugins/manifest-v1.schema.json"), "utf8"));
const capability = JSON.parse(await readFile(path.join(root, "schemas/plugins/capability-v1.schema.json"), "utf8"));

assert.equal(manifest.properties.manifestVersion.const, "1");
assert.equal(manifest.properties.apiVersion.const, "1");
assert.equal(manifest.properties.runtime.const, "wasm32-wasip2");
assert.deepEqual(manifest.properties.capabilities.items, { $ref: "capability-v1.schema.json#/$defs/capabilityRequest" });
assert.ok(capability.$defs.capabilityRequest.properties.id.enum.includes("workspace.projects.read"));
assert.ok(!capability.$defs.capabilityRequest.properties.id.enum.includes("process.exec"));
console.log("Plugin schema smoke check passed");
