import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const manifest = JSON.parse(await readFile(path.join(root, "schemas/plugins/manifest-v1.schema.json"), "utf8"));
const capability = JSON.parse(await readFile(path.join(root, "schemas/plugins/capability-v1.schema.json"), "utf8"));
const signature = JSON.parse(await readFile(path.join(root, "schemas/plugins/signature-v1.schema.json"), "utf8"));
const publisherTrust = JSON.parse(await readFile(path.join(root, "schemas/plugins/publisher-trust-v1.schema.json"), "utf8"));

assert.equal(manifest.properties.manifestVersion.const, "1");
assert.equal(manifest.properties.apiVersion.const, "1");
assert.equal(manifest.properties.runtime.const, "wasm32-wasip2");
assert.ok(!manifest.required.includes("publisherId"));
assert.equal(manifest.properties.publisherId.pattern, manifest.properties.id.pattern);
assert.equal(manifest.properties.publisherId.maxLength, 160);
assert.match(manifest.properties.publisherId.description, /explicitly configured local publisher trust store/);
assert.deepEqual(manifest.properties.capabilities.items, { $ref: "capability-v1.schema.json#/$defs/capabilityRequest" });
assert.ok(capability.$defs.capabilityRequest.properties.id.enum.includes("workspace.projects.read"));
assert.ok(!capability.$defs.capabilityRequest.properties.id.enum.includes("process.exec"));
for (const capabilityId of [
  "security.scan.context",
  "security.files.list",
  "security.file.read",
  "security.findings.report",
]) {
  assert.ok(
    capability.$defs.capabilityRequest.properties.id.enum.includes(capabilityId),
    `capability enum includes ${capabilityId}`
  );
}
assert.deepEqual(manifest.properties.security.required, ["rules"]);
assert.equal(manifest.properties.security.additionalProperties, false);
assert.equal(manifest.properties.security.properties.rules.minItems, 1);
assert.equal(manifest.properties.security.properties.rules.maxItems, 64);
assert.deepEqual(manifest.properties.security.properties.rules.items, {
  $ref: "capability-v1.schema.json#/$defs/securityRuleDefinition",
});
const securityRule = capability.$defs.securityRuleDefinition;
assert.equal(securityRule.additionalProperties, false);
assert.deepEqual(securityRule.required, [
  "id",
  "title",
  "category",
  "severity",
  "description",
  "remediation",
]);
assert.deepEqual(securityRule.properties.category.enum, [
  "secret",
  "injection",
  "transport",
  "authentication",
  "configuration",
]);
assert.deepEqual(securityRule.properties.severity.enum, [
  "critical",
  "high",
  "medium",
  "low",
]);
assert.deepEqual(capability.$defs.securityRuleId.not.enum, [
  "private-key",
  "aws-key-marker",
  "credential-assignment",
  "weak-transport-config",
]);
assert.equal(capability.$defs.scanPath.maxLength, 512);
assert.deepEqual(capability.$defs.securityFileReadPayload.required, ["path"]);
assert.equal(capability.$defs.securityFileReadPayload.additionalProperties, false);
assert.equal(capability.$defs.securityFindingsReportPayload.properties.findings.maxItems, 500);
assert.equal(capability.$defs.securityFindingsReportResponse.properties.accepted.maximum, 500);
assert.deepEqual(capability.$defs.emptyHostCallPayload, {
  description:
    "Request payload for parameterless host-callable capabilities. The host requires an empty JSON object and rejects unexpected fields.",
  type: "object",
  additionalProperties: false,
  maxProperties: 0,
});
assert.deepEqual(capability.$defs.notificationCreatePayload.required, ["title", "message"]);
assert.equal(capability.$defs.notificationCreatePayload.additionalProperties, false);
assert.equal(capability.$defs.notificationCreatePayload.properties.title.pattern, "\\S");
assert.equal(capability.$defs.notificationCreatePayload.properties.message.maxLength, 500);
const hostCallPayloads = capability.$defs.hostCallPayloads;
assert.equal(hostCallPayloads.additionalProperties, false);
assert.deepEqual(Object.keys(hostCallPayloads.properties).sort(), [
  "diagnostics.read",
  "git.status.read",
  "notifications.create",
  "security.file.read",
  "security.files.list",
  "security.findings.report",
  "security.scan.context",
  "workspace.projects.read",
]);
for (const capabilityId of ["workspace.projects.read", "diagnostics.read", "git.status.read"]) {
  assert.deepEqual(hostCallPayloads.properties[capabilityId], {
    $ref: "#/$defs/emptyHostCallPayload",
  });
}
assert.deepEqual(hostCallPayloads.properties["notifications.create"], {
  $ref: "#/$defs/notificationCreatePayload",
});
for (const capabilityId of ["security.scan.context", "security.files.list"]) {
  assert.deepEqual(hostCallPayloads.properties[capabilityId], {
    $ref: "#/$defs/emptyHostCallPayload",
  });
}
assert.deepEqual(hostCallPayloads.properties["security.file.read"], {
  $ref: "#/$defs/securityFileReadPayload",
});
assert.deepEqual(hostCallPayloads.properties["security.findings.report"], {
  $ref: "#/$defs/securityFindingsReportPayload",
});
assert.ok(!("ui.panel" in hostCallPayloads.properties));
assert.ok(!("ui.command" in hostCallPayloads.properties));
const hostCallResponses = capability.$defs.hostCallResponses;
assert.equal(hostCallResponses.additionalProperties, false);
assert.deepEqual(Object.keys(hostCallResponses.properties).sort(), [
  "diagnostics.read",
  "git.status.read",
  "notifications.create",
  "security.file.read",
  "security.files.list",
  "security.findings.report",
  "security.scan.context",
  "workspace.projects.read",
]);
assert.deepEqual(hostCallResponses.properties["workspace.projects.read"], {
  $ref: "#/$defs/workspaceProjectsReadResponse",
});
assert.deepEqual(hostCallResponses.properties["diagnostics.read"], {
  $ref: "#/$defs/diagnosticsReadResponse",
});
assert.deepEqual(hostCallResponses.properties["git.status.read"], {
  $ref: "#/$defs/gitStatusReadResponse",
});
assert.deepEqual(hostCallResponses.properties["notifications.create"], {
  $ref: "#/$defs/notificationCreateResponse",
});
assert.ok(!("ui.panel" in hostCallResponses.properties));
assert.ok(!("ui.command" in hostCallResponses.properties));
assert.deepEqual(capability.$defs.projectMetadata.required, ["id", "name"]);
assert.equal(capability.$defs.projectMetadata.additionalProperties, false);
assert.deepEqual(capability.$defs.workspaceProjectsReadResponse.items, {
  $ref: "#/$defs/projectMetadata",
});
assert.equal(
  capability.$defs.diagnosticsReadResponse.items.properties.diagnostic.properties.severity.enum.includes(
    "warning"
  ),
  true
);
const gitResponseSchema = capability.$defs.gitStatusReadResponse.items.properties.git;
const gitResponseProperties = gitResponseSchema.properties;
assert.ok(!("changedFileDetails" in gitResponseProperties));
assert.ok(!("recentCommits" in gitResponseProperties));
for (const field of [
  "isRepository",
  "ahead",
  "behind",
  "staged",
  "modified",
  "untracked",
  "deleted",
  "renamed",
  "changedFiles",
  "collectedAt",
]) {
  assert.ok(gitResponseSchema.required.includes(field), `git response requires ${field}`);
}
assert.ok(!gitResponseSchema.required.includes("branch"));
assert.ok(!gitResponseSchema.required.includes("upstream"));
const diagnosticSchema =
  capability.$defs.diagnosticsReadResponse.items.properties.diagnostic;
assert.deepEqual(diagnosticSchema.required, [
  "file",
  "severity",
  "message",
  "line",
  "column",
]);
assert.equal(capability.$defs.notificationCreateResponse.properties.delivered.const, true);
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
assert.match(signature.description, /does not establish publisher identity/);
assert.equal(publisherTrust.properties.schemaVersion.const, "1");
assert.deepEqual(publisherTrust.required, ["schemaVersion", "publishers"]);
assert.equal(publisherTrust.additionalProperties, false);
assert.equal(publisherTrust.properties.publishers.maxItems, 128);
const trustState = publisherTrust.$defs.publisherTrustState;
assert.deepEqual(trustState.enum, [
  "verified",
  "unverified",
  "untrusted",
  "rotated",
  "revoked",
  "mismatch",
]);
const trustedPublisher = publisherTrust.$defs.trustedPublisher;
assert.equal(trustedPublisher.additionalProperties, false);
assert.deepEqual(trustedPublisher.required, [
  "publisherId",
  "rootKeyId",
  "rootPublicKey",
  "trustedAt",
  "records",
]);
assert.equal(trustedPublisher.properties.records.maxItems, 128);
assert.deepEqual(publisherTrust.$defs.keyRotationRecord.required, [
  "recordType",
  "schemaVersion",
  "publisherId",
  "previousKeyId",
  "previousPublicKey",
  "nextKeyId",
  "nextPublicKey",
  "issuedAt",
  "previousSignature",
  "nextSignature",
]);
assert.equal(publisherTrust.$defs.keyRotationRecord.properties.recordType.const, "keyRotation");
assert.deepEqual(publisherTrust.$defs.keyRevocationRecord.required, [
  "recordType",
  "schemaVersion",
  "publisherId",
  "revokedKeyId",
  "revokedPublicKey",
  "reason",
  "issuedAt",
  "signerKeyId",
  "signerPublicKey",
  "signature",
]);
assert.equal(publisherTrust.$defs.keyRevocationRecord.properties.recordType.const, "keyRevocation");
assert.equal(publisherTrust.$defs.keyRevocationRecord.properties.reason.maxLength, 240);
assert.deepEqual(publisherTrust.$defs.publisherTrustStatus.required, ["state"]);
assert.deepEqual(publisherTrust.$defs.publisherTrustSummary.required, [
  "publisherId",
  "rootKeyId",
  "trustedAt",
  "activeKeyId",
  "recordCount",
  "rotatedKeyIds",
  "revokedKeyIds",
]);
assert.match(publisherTrust.description, /does not represent public publisher identity/);
console.log("Plugin schema smoke check passed");
