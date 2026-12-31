import assert from "node:assert/strict";
import { cp, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const binary = path.join(root, "target/debug", process.platform === "win32" ? "developaa.exe" : "developaa");
const temporary = await mkdtemp(path.join(os.tmpdir(), "developaa-plugin-e2e-"));
const store = path.join(temporary, "plugins");
const data = path.join(temporary, "data");

function run(args) {
  return execFileSync(binary, ["--plugin-store", store, "--data-dir", data, ...args], {
    cwd: root,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  });
}

function runCaptured(args) {
  return spawnSync(binary, ["--plugin-store", store, "--data-dir", data, ...args], {
    cwd: root,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  });
}

const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function waitForRuntime(file, timeoutMs, getLog) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      return JSON.parse(await readFile(file, "utf8"));
    } catch {
      await delay(100);
    }
  }
  throw new Error(`Timed out waiting for ${file}\nEngine output:\n${getLog()}`);
}

async function connectWithRetry(endpoint, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  let lastError;
  while (Date.now() < deadline) {
    try {
      return await new Promise((resolve, reject) => {
        const socket = net.createConnection(endpoint);
        socket.once("connect", () => {
          socket.removeListener("error", reject);
          resolve(socket);
        });
        socket.once("error", (error) => {
          socket.destroy();
          reject(error);
        });
      });
    } catch (error) {
      lastError = error;
      await delay(100);
    }
  }
  throw new Error(
    `Could not connect to ${endpoint}: ${lastError?.message ?? "unknown error"}`,
  );
}

function createRequestClient(socket) {
  let buffer = "";
  let nextId = 1;
  const pending = new Map();
  socket.setEncoding("utf8");
  socket.on("data", (chunk) => {
    buffer += chunk;
    let newline;
    while ((newline = buffer.indexOf("\n")) !== -1) {
      const line = buffer.slice(0, newline).trim();
      buffer = buffer.slice(newline + 1);
      if (!line) continue;
      let message;
      try {
        message = JSON.parse(line);
      } catch {
        continue;
      }
      if (message.id === undefined || message.id === null) continue;
      const waiter = pending.get(message.id);
      if (!waiter) continue;
      pending.delete(message.id);
      clearTimeout(waiter.timer);
      if (message.error) {
        waiter.reject(new Error(`${message.error.code}: ${message.error.message}`));
      } else {
        waiter.resolve(message.result);
      }
    }
  });
  socket.on("close", () => {
    for (const waiter of pending.values()) {
      clearTimeout(waiter.timer);
      waiter.reject(new Error("IPC connection closed"));
    }
    pending.clear();
  });
  return {
    request(method, params = {}, timeoutMs = 10_000) {
      return new Promise((resolve, reject) => {
        const id = nextId++;
        const timer = setTimeout(() => {
          pending.delete(id);
          reject(new Error(`Timed out waiting for ${method}`));
        }, timeoutMs);
        pending.set(id, { resolve, reject, timer });
        socket.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`);
      });
    },
    close() {
      socket.destroy();
    },
  };
}

async function runSecurityCli(args) {
  return spawnSync(
    binary,
    ["--plugin-store", store, "--data-dir", data, ...args],
    {
      cwd: root,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
    },
  );
}

try {
  assert.match(run(["plugin", "list"]), /No plugins installed\./);

  for (const [id, file, expectedOutput] of [
    ["dev.developaa.workspace-overview", "workspace-overview-0.1.0.dap", "workspace-overview"],
    ["dev.developaa.git-hygiene", "git-hygiene-0.1.0.dap", "git-hygiene"],
  ]) {
    const packagePath = path.join(root, "plugins/internal/dist", file);
    run(["plugin", "validate", packagePath]);
    run(["plugin", "install", packagePath, "--yes"]);
    run(["plugin", "disable", id, "0.1.0"]);
    assert.throws(
      () => run(["plugin", "run", id, "0.1.0"]),
      (error) => String(error.stderr).includes("is disabled"),
    );
    run(["plugin", "enable", id, "0.1.0"]);
    const output = run(["plugin", "run", id, "0.1.0"]);
    assert.ok(output.includes(expectedOutput), `${id} did not run: ${output}`);
  }

  const listing = run(["plugin", "list"]);
  assert.ok(listing.includes("dev.developaa.workspace-overview"));
  assert.ok(listing.includes("workspace.projects.read"));
  assert.ok(listing.includes("dev.developaa.git-hygiene"));

  const scaffold = path.join(temporary, "scaffolded-plugin");
  run([
    "plugin",
    "new",
    "dev.example.scaffold-test",
    "Scaffold Test",
    scaffold,
    "--publisher",
    "CI",
    "--publisher-id",
    "dev.example.scaffold",
  ]);
  const scaffoldBuild = run(["plugin", "build", scaffold]);
  assert.ok(scaffoldBuild.includes("Built"), scaffoldBuild);
  const scaffoldPackage = path.join(scaffold, "dist", "dev-example-scaffold-test-0.1.0.dap");
  assert.ok(run(["plugin", "validate", scaffoldPackage]).includes("dev.example.scaffold-test"));
  const scaffoldManifest = JSON.parse(
    await readFile(path.join(scaffold, "package", "manifest.json"), "utf8"),
  );
  assert.equal(scaffoldManifest.publisherId, "dev.example.scaffold");

  const key = path.join(temporary, "developer.key");
  const keygen = run(["plugin", "keygen", key]);
  assert.ok(keygen.includes("Key ID:"), keygen);
  const keyId = keygen.match(/Key ID: (\S+)/)?.[1];
  assert.ok(keyId, keygen);
  const signedPackage = path.join(scaffold, "dist", "dev-example-scaffold-test-0.1.0-signed.dap");
  assert.ok(
    run(["plugin", "sign", scaffoldPackage, "--key", key, "--output", signedPackage])
      .includes("Signature verifies"),
  );
  assert.ok(run(["plugin", "validate", signedPackage]).includes("Signature: verified"));

  run(["plugin", "install", signedPackage, "--yes"]);
  const scaffoldRun = run(["plugin", "run", "dev.example.scaffold-test"]);
  assert.ok(scaffoldRun.includes("dev.example.scaffold-test"), scaffoldRun);
  const signedListing = run(["plugin", "list"]);
  assert.ok(signedListing.includes("active"));
  assert.ok(signedListing.includes("signed: yes"));

  const sourceManifestPath = path.join(scaffold, "package", "manifest.json");
  const sourceManifest = JSON.parse(await readFile(sourceManifestPath, "utf8"));
  sourceManifest.version = "0.2.0";
  sourceManifest.capabilities.push({
    id: "diagnostics.read",
    version: "1",
    reason: "Summarize diagnostics for the scaffold test.",
  });
  await writeFile(sourceManifestPath, `${JSON.stringify(sourceManifest, null, 2)}\n`);
  const updatePackage = path.join(scaffold, "dist", "dev-example-scaffold-test-0.2.0.dap");
  run(["plugin", "pack", path.join(scaffold, "package"), updatePackage]);
  const repackedUpdate = path.join(scaffold, "dist", "dev-example-scaffold-test-0.2.0-repacked.dap");
  run(["plugin", "pack", path.join(scaffold, "package"), repackedUpdate]);
  assert.deepEqual(await readFile(updatePackage), await readFile(repackedUpdate));
  assert.throws(
    () => run(["plugin", "update", updatePackage, "--yes"]),
    (error) => String(error.stderr).includes("updates require a signed package"),
  );
  assert.throws(
    () => run(["plugin", "install", updatePackage, "--yes"]),
    (error) => String(error.stderr).includes("requires a signed package"),
  );
  assert.throws(
    () => run(["plugin", "trust-signer", updatePackage]),
    (error) => String(error.stderr).includes("requires a signed package"),
  );
  const signedUpdate = path.join(scaffold, "dist", "dev-example-scaffold-test-0.2.0-signed.dap");
  run(["plugin", "sign", updatePackage, "--key", key, "--output", signedUpdate]);
  run(["plugin", "update", signedUpdate, "--yes"]);
  assert.ok(
    run(["plugin", "list"])
      .split(/\r?\n/)
      .some((line) => line.includes("0.2.0") && line.includes("active")),
  );
  assert.throws(
    () => run(["plugin", "update", signedPackage, "--yes"]),
    (error) => String(error.stderr).includes("must be newer than active version"),
  );
  run(["plugin", "rollback", "dev.example.scaffold-test", "--to", "0.1.0"]);
  assert.ok(
    run(["plugin", "list"])
      .split(/\r?\n/)
      .some((line) => line.includes("0.1.0") && line.includes("active")),
  );
  run(["plugin", "rollback", "dev.example.scaffold-test"]);
  assert.ok(
    run(["plugin", "list"])
      .split(/\r?\n/)
      .some((line) => line.includes("0.2.0") && line.includes("active")),
  );
  run(["plugin", "rollback", "dev.example.scaffold-test", "--to", "0.1.0"]);
  assert.ok(run(["plugin", "run", "dev.example.scaffold-test"]).includes("dev.example.scaffold-test"));

  run(["plugin", "rollback", "dev.example.scaffold-test", "--to", "0.2.0"]);
  const activePermissions = path.join(
    store,
    "dev.example.scaffold-test",
    "0.2.0",
    "permissions.json",
  );
  await writeFile(
    activePermissions,
    `${JSON.stringify({ grantedCapabilities: ["workspace.projects.read"] }, null, 2)}\n`,
  );

  async function buildSignedUpdate(version, capabilities, signingKey = key) {
    const manifest = JSON.parse(await readFile(sourceManifestPath, "utf8"));
    manifest.version = version;
    manifest.capabilities = capabilities.map((id) => ({
      id,
      version: "1",
      reason: `E2E grant check for ${id}.`,
    }));
    await writeFile(sourceManifestPath, `${JSON.stringify(manifest, null, 2)}\n`);
    const unsigned = path.join(scaffold, "dist", `dev-example-scaffold-test-${version}.dap`);
    run(["plugin", "pack", path.join(scaffold, "package"), unsigned]);
    const signed = path.join(scaffold, "dist", `dev-example-scaffold-test-${version}-signed.dap`);
    run(["plugin", "sign", unsigned, "--key", signingKey, "--output", signed]);
    return signed;
  }

  function pluginLine(version) {
    return (
      run(["plugin", "list"])
        .split(/\r?\n/)
        .find((line) => line.includes(` ${version} `)) ?? ""
    );
  }

  const preservedUpdate = await buildSignedUpdate("0.3.0", [
    "workspace.projects.read",
    "diagnostics.read",
  ]);
  run(["plugin", "update", preservedUpdate, "--yes"]);
  const preservedLine = pluginLine("0.3.0");
  assert.ok(preservedLine.includes("workspace.projects.read"), preservedLine);
  assert.ok(!preservedLine.includes("diagnostics.read"), preservedLine);

  const widenedUpdate = await buildSignedUpdate("0.4.0", [
    "workspace.projects.read",
    "diagnostics.read",
    "notifications.create",
  ]);
  run(["plugin", "update", widenedUpdate, "--yes"]);
  const widenedLine = pluginLine("0.4.0");
  assert.ok(widenedLine.includes("notifications.create"), widenedLine);
  assert.ok(!widenedLine.includes("diagnostics.read"), widenedLine);

  const replacementKey = path.join(temporary, "replacement.key");
  const replacementKeygen = run(["plugin", "keygen", replacementKey]);
  const replacementKeyId = replacementKeygen.match(/Key ID: (\S+)/)?.[1];
  assert.ok(replacementKeyId, replacementKeygen);
  const rotatedUpdate = await buildSignedUpdate(
    "0.5.0",
    ["workspace.projects.read", "notifications.create"],
    replacementKey,
  );
  assert.throws(
    () => run(["plugin", "update", rotatedUpdate, "--yes"]),
    (error) => {
      const stderr = String(error.stderr);
      return (
        stderr.includes("pinned to signer") &&
        stderr.includes(keyId) &&
        stderr.includes(replacementKeyId)
      );
    },
  );
  assert.ok(!run(["plugin", "list"]).includes("0.5.0"));
  assert.ok(
    run(["plugin", "trust-signer", rotatedUpdate]).includes(
      `Pinned signer ${replacementKeyId}`,
    ),
  );
  run(["plugin", "update", rotatedUpdate, "--yes"]);
  const rotatedLine = pluginLine("0.5.0");
  assert.ok(rotatedLine.includes("active"), rotatedLine);
  assert.ok(rotatedLine.includes("signed: yes"), rotatedLine);

  const audit = run(["plugin", "audit", "--limit", "60"]);
  assert.ok(audit.includes("install"));
  assert.ok(audit.includes("dev.example.scaffold-test"));
  assert.ok(audit.includes("run"));
  assert.ok(audit.includes("update"));
  assert.ok(audit.includes("rollback"));
  assert.ok(audit.includes("trust-signer"));
  const auditExport = path.join(temporary, "plugin-audit.jsonl");
  assert.ok(run(["plugin", "audit", "--export", auditExport]).includes("Exported"));
  const exported = await readFile(auditExport, "utf8");
  assert.ok(exported.trim().split(/\r?\n/).length >= 2);

  function createKey(name) {
    const keyPath = path.join(temporary, name);
    const output = run(["plugin", "keygen", keyPath]);
    const keyId = output.match(/Key ID: (\S+)/)?.[1];
    const publicKey = output.match(/Public key: ([0-9a-f]{64})/)?.[1];
    assert.ok(keyId && publicKey, output);
    return { path: keyPath, keyId, publicKey };
  }

  function runWithTrust(trustStorePath, args) {
    return execFileSync(
      binary,
      [
        "--plugin-store",
        store,
        "--data-dir",
        data,
        "--publisher-trust-store",
        trustStorePath,
        ...args,
      ],
      { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] },
    );
  }

  const publisherId = "dev.example.publisher";
  const publisherRoot = createKey("publisher-root.key");
  const publisherNext = createKey("publisher-next.key");
  assert.notEqual(publisherRoot.keyId, publisherNext.keyId);

  const trustManifestPath = path.join(scaffold, "package", "manifest.json");
  const trustManifestBase = {
    ...JSON.parse(await readFile(trustManifestPath, "utf8")),
    id: "dev.example.trust-test",
    name: "Trust Test",
    publisher: "CI",
    publisherId,
  };

  async function buildTrustPackage(label, version, packagePublisherId, signingKey) {
    const manifest = structuredClone(trustManifestBase);
    manifest.version = version;
    if (packagePublisherId === undefined) {
      delete manifest.publisherId;
    } else {
      manifest.publisherId = packagePublisherId;
    }
    await writeFile(trustManifestPath, `${JSON.stringify(manifest, null, 2)}\n`);
    const unsigned = path.join(scaffold, "dist", `trust-${label}.dap`);
    run(["plugin", "pack", path.join(scaffold, "package"), unsigned]);
    const signed = path.join(scaffold, "dist", `trust-${label}-signed.dap`);
    run(["plugin", "sign", unsigned, "--key", signingKey.path, "--output", signed]);
    return signed;
  }

  function trustLine(version) {
    return (
      run(["plugin", "list"])
        .split(/\r?\n/)
        .find(
          (line) =>
            line.includes("dev.example.trust-test") && line.includes(` ${version} `),
        ) ?? ""
    );
  }

  const trust010 = await buildTrustPackage("0.1.0-p1", "0.1.0", publisherId, publisherRoot);
  assert.match(run(["plugin", "validate", trust010]), /\): unverified/);
  const untrustedInstall = run(["plugin", "install", trust010, "--yes"]);
  assert.match(untrustedInstall, /\): unverified/);
  assert.ok(
    run(["plugin", "run", "dev.example.trust-test", "0.1.0"]).includes(
      '"projectCount"',
    ),
  );
  assert.ok(
    trustLine("0.1.0").includes("publisher trust: unverified"),
    trustLine("0.1.0"),
  );

  const trustRootOutput = run([
    "plugin",
    "publisher-trust",
    "trust-root",
    publisherId,
    "--key-id",
    publisherRoot.keyId,
    "--public-key",
    publisherRoot.publicKey,
  ]);
  assert.ok(
    trustRootOutput.includes(`Trusted publisher ${publisherId} root key ${publisherRoot.keyId}`),
    trustRootOutput,
  );
  assert.ok(
    trustRootOutput.includes("not public or marketplace publisher verification"),
    trustRootOutput,
  );
  const defaultTrustStore = path.join(data, "publisher-trust.json");
  const trustedStore = JSON.parse(await readFile(defaultTrustStore, "utf8"));
  assert.equal(trustedStore.schemaVersion, "1");
  assert.equal(trustedStore.publishers.length, 1);
  assert.equal(trustedStore.publishers[0].publisherId, publisherId);
  assert.equal(trustedStore.publishers[0].rootKeyId, publisherRoot.keyId);
  assert.equal(trustedStore.publishers[0].rootPublicKey, publisherRoot.publicKey);
  assert.deepEqual(trustedStore.publishers[0].records, []);
  assert.match(run(["plugin", "validate", trust010]), /\): verified/);
  assert.ok(
    run(["plugin", "run", "dev.example.trust-test", "0.1.0"]).includes(
      '"projectCount"',
    ),
  );
  assert.ok(trustLine("0.1.0").includes("publisher trust: verified"), trustLine("0.1.0"));
  assert.throws(
    () =>
      run([
        "plugin",
        "publisher-trust",
        "trust-root",
        publisherId,
        "--key-id",
        publisherRoot.keyId,
        "--public-key",
        publisherRoot.publicKey,
      ]),
    (error) =>
      String(error.stderr).includes("already locally trusted") &&
      String(error.stderr).includes("--replace"),
  );
  assert.ok(
    run(["plugin", "publisher-trust", "list"]).includes(
      `${publisherId}  root: ${publisherRoot.keyId}  active: ${publisherRoot.keyId}  records: 0`,
    ),
  );

  const mismatchedPublisher = await buildTrustPackage(
    "0.2.0-mismatch",
    "0.2.0",
    "dev.example.other",
    publisherRoot,
  );
  assert.match(run(["plugin", "validate", mismatchedPublisher]), /\): mismatch/);
  assert.throws(
    () => run(["plugin", "update", mismatchedPublisher, "--yes"]),
    (error) => {
      const stderr = String(error.stderr);
      return (
        stderr.includes("publisher trust check failed") &&
        stderr.includes("belongs to trusted publisher")
      );
    },
  );
  assert.equal(trustLine("0.2.0"), "");

  const untrustedKeyPackage = await buildTrustPackage(
    "0.2.0-p2",
    "0.2.0",
    publisherId,
    publisherNext,
  );
  assert.match(run(["plugin", "validate", untrustedKeyPackage]), /\): untrusted/);
  assert.throws(
    () => run(["plugin", "update", untrustedKeyPackage, "--yes"]),
    (error) => {
      const stderr = String(error.stderr);
      return (
        stderr.includes("publisher trust check failed") &&
        stderr.includes(`signing key ${publisherNext.keyId} is not its current trusted key`)
      );
    },
  );
  assert.equal(trustLine("0.2.0"), "");

  const rotationRecord = path.join(temporary, "publisher-rotation.json");
  const rotationCreate = run([
    "plugin",
    "publisher-trust",
    "rotate",
    publisherId,
    "--previous-key",
    publisherRoot.path,
    "--next-key",
    publisherNext.path,
    "--output",
    rotationRecord,
  ]);
  assert.ok(rotationCreate.includes("dual-signed key rotation record"), rotationCreate);
  const rotationJson = JSON.parse(await readFile(rotationRecord, "utf8"));
  assert.equal(rotationJson.recordType, "keyRotation");
  assert.equal(rotationJson.publisherId, publisherId);
  assert.equal(rotationJson.previousKeyId, publisherRoot.keyId);
  assert.equal(rotationJson.nextKeyId, publisherNext.keyId);
  assert.equal(rotationJson.previousSignature.length, 128);
  assert.equal(rotationJson.nextSignature.length, 128);
  const tamperedRotation = path.join(temporary, "publisher-rotation-tampered.json");
  const tamperedRotationJson = {
    ...rotationJson,
    nextSignature: `${rotationJson.nextSignature[0] === "0" ? "1" : "0"}${rotationJson.nextSignature.slice(1)}`,
  };
  await writeFile(tamperedRotation, `${JSON.stringify(tamperedRotationJson, null, 2)}\n`);
  assert.throws(
    () => run(["plugin", "publisher-trust", "import", tamperedRotation]),
    (error) => String(error.stderr).includes("next rotation signature is invalid"),
  );
  assert.equal(
    JSON.parse(await readFile(defaultTrustStore, "utf8")).publishers[0].records.length,
    0,
  );

  const rotationImport = run(["plugin", "publisher-trust", "import", rotationRecord]);
  assert.ok(
    rotationImport.includes(
      `Imported keyRotation record for publisher ${publisherId}; active key: ${publisherNext.keyId}; stored records: 1`,
    ),
    rotationImport,
  );
  const rotatedTrustList = run(["plugin", "publisher-trust", "list"]);
  assert.ok(
    rotatedTrustList.includes(`active: ${publisherNext.keyId}  records: 1`),
    rotatedTrustList,
  );
  assert.ok(
    rotatedTrustList.includes(`rotated keys: ${publisherRoot.keyId}`),
    rotatedTrustList,
  );
  assert.throws(
    () => run(["plugin", "publisher-trust", "import", rotationRecord]),
    (error) => String(error.stderr).includes("does not continue from the active key"),
  );
  assert.match(run(["plugin", "validate", trust010]), /\): rotated/);
  assert.ok(
    run(["plugin", "run", "dev.example.trust-test", "0.1.0"]).includes(
      '"projectCount"',
    ),
  );

  const trust020 = await buildTrustPackage(
    "0.2.0-p2-rotated",
    "0.2.0",
    publisherId,
    publisherNext,
  );
  assert.match(run(["plugin", "validate", trust020]), /\): verified/);
  assert.throws(
    () => run(["plugin", "update", trust020, "--yes"]),
    (error) => {
      const stderr = String(error.stderr);
      return (
        stderr.includes("pinned to signer") &&
        stderr.includes(publisherRoot.keyId) &&
        stderr.includes(publisherNext.keyId)
      );
    },
  );
  const pinOutput = run(["plugin", "trust-signer", trust020]);
  assert.ok(
    pinOutput.includes(`Pinned signer ${publisherNext.keyId} for dev.example.trust-test`),
    pinOutput,
  );
  assert.ok(pinOutput.includes("not publisher identity verification"), pinOutput);
  run(["plugin", "update", trust020, "--yes"]);
  assert.ok(trustLine("0.2.0").includes("active"), trustLine("0.2.0"));
  assert.ok(trustLine("0.2.0").includes("signed: yes"), trustLine("0.2.0"));
  assert.ok(
    trustLine("0.2.0").includes("publisher trust: verified"),
    trustLine("0.2.0"),
  );
  assert.ok(
    run(["plugin", "run", "dev.example.trust-test", "0.2.0"]).includes(
      '"projectCount"',
    ),
  );

  const rotatedPredecessorPackage = await buildTrustPackage(
    "0.3.0-p1",
    "0.3.0",
    publisherId,
    publisherRoot,
  );
  assert.match(run(["plugin", "validate", rotatedPredecessorPackage]), /\): rotated/);
  assert.throws(
    () => run(["plugin", "update", rotatedPredecessorPackage, "--yes"]),
    (error) => {
      const stderr = String(error.stderr);
      return (
        stderr.includes("publisher trust check failed") &&
        stderr.includes("has been rotated and cannot sign new installs or updates")
      );
    },
  );
  assert.equal(trustLine("0.3.0"), "");

  const revocationRecord = path.join(temporary, "publisher-revocation.json");
  const revocationReason = "test key compromise";
  const revocationCreate = run([
    "plugin",
    "publisher-trust",
    "revoke",
    publisherId,
    "--signer-key",
    publisherNext.path,
    "--revoked-key-id",
    publisherNext.keyId,
    "--revoked-public-key",
    publisherNext.publicKey,
    "--reason",
    revocationReason,
    "--output",
    revocationRecord,
  ]);
  assert.ok(revocationCreate.includes("Wrote signed revocation record"), revocationCreate);
  const revocationJson = JSON.parse(await readFile(revocationRecord, "utf8"));
  assert.equal(revocationJson.recordType, "keyRevocation");
  assert.equal(revocationJson.publisherId, publisherId);
  assert.equal(revocationJson.revokedKeyId, publisherNext.keyId);
  assert.equal(revocationJson.revokedPublicKey, publisherNext.publicKey);
  assert.equal(revocationJson.signerKeyId, publisherNext.keyId);
  assert.equal(revocationJson.reason, revocationReason);
  assert.equal(revocationJson.signature.length, 128);
  const revocationImport = run(["plugin", "publisher-trust", "import", revocationRecord]);
  assert.ok(
    revocationImport.includes(
      `Imported keyRevocation record for publisher ${publisherId}; active key: none; stored records: 2`,
    ),
    revocationImport,
  );
  const revokedTrustList = run(["plugin", "publisher-trust", "list"]);
  assert.ok(revokedTrustList.includes("active: none  records: 2"), revokedTrustList);
  assert.ok(
    revokedTrustList.includes(`revoked keys: ${publisherNext.keyId}`),
    revokedTrustList,
  );
  assert.match(run(["plugin", "validate", trust020]), /\): revoked/);
  assert.throws(
    () => run(["plugin", "run", "dev.example.trust-test", "0.2.0"]),
    (error) => {
      const stderr = String(error.stderr);
      return (
        stderr.includes("publisher trust rejected running plugin") &&
        stderr.includes("is revoked")
      );
    },
  );
  const revokedUpdate = await buildTrustPackage("0.3.0-p2", "0.3.0", publisherId, publisherNext);
  assert.throws(
    () => run(["plugin", "update", revokedUpdate, "--yes"]),
    (error) => {
      const stderr = String(error.stderr);
      return stderr.includes("publisher trust check failed") && stderr.includes("is revoked");
    },
  );
  assert.equal(trustLine("0.3.0"), "");

  const malformedTrustStore = path.join(temporary, "malformed-publisher-trust.json");
  await writeFile(malformedTrustStore, "{ not valid json\n");
  for (const args of [
    ["plugin", "validate", trust020],
    ["plugin", "list"],
    ["plugin", "install", revokedUpdate, "--yes"],
    ["plugin", "publisher-trust", "list"],
  ]) {
    assert.throws(
      () => runWithTrust(malformedTrustStore, args),
      (error) => String(error.stderr).includes("publisher trust store is invalid"),
      `malformed trust store did not fail closed for ${args.join(" ")}`,
    );
  }
  assert.equal(trustLine("0.3.0"), "");

  const removeOutput = run(["plugin", "publisher-trust", "remove", publisherId]);
  assert.ok(
    removeOutput.includes(`Removed local trust for publisher ${publisherId}`),
    removeOutput,
  );
  assert.match(run(["plugin", "validate", trust020]), /\): unverified/);
  assert.ok(
    trustLine("0.2.0").includes("publisher trust: unverified"),
    trustLine("0.2.0"),
  );
  assert.ok(
    run(["plugin", "publisher-trust", "remove", publisherId]).includes(
      "is not locally trusted",
    ),
  );

  const trustAudit = run(["plugin", "audit", "--limit", "200"]);
  for (const action of [
    "trust-publisher-root",
    "create-publisher-rotation",
    "import-publisher-record",
    "create-publisher-revocation",
    "remove-trusted-publisher",
  ]) {
    assert.ok(trustAudit.includes(action), `audit log missing ${action}`);
  }
  assert.ok(trustAudit.includes("publisher trust check failed"));
  assert.ok(trustAudit.includes("is revoked"));

  const notificationManifest = JSON.parse(await readFile(sourceManifestPath, "utf8"));
  notificationManifest.id = "dev.example.scaffold-test";
  notificationManifest.name = "Scaffold Test";
  notificationManifest.publisher = "CI";
  notificationManifest.publisherId = "dev.example.scaffold";
  notificationManifest.version = "0.6.0";
  notificationManifest.capabilities = [
    { id: "workspace.projects.read", version: "1", reason: "Summarize registered projects." },
    {
      id: "notifications.create",
      version: "1",
      reason: "Announce the isolated worker result.",
    },
  ];
  await writeFile(sourceManifestPath, `${JSON.stringify(notificationManifest, null, 2)}\n`);
  const scaffoldSourcePath = path.join(scaffold, "src", "lib.rs");
  const scaffoldSource = await readFile(scaffoldSourcePath, "utf8");
  const notificationSource = scaffoldSource.replace(
    `        match call_json(
            developaa::plugin::host::call,
            "workspace.projects.read",
            &json!({}),
        ) {`,
    `        let _ = call_json(
            developaa::plugin::host::call,
            "notifications.create",
            &json!({
                "title": "Isolated worker",
                "message": "Notification from worker process"
            }),
        );
        match call_json(
            developaa::plugin::host::call,
            "workspace.projects.read",
            &json!({}),
        ) {`,
  );
  assert.notEqual(notificationSource, scaffoldSource);
  await writeFile(scaffoldSourcePath, notificationSource);
  const notificationBuild = run(["plugin", "build", scaffold]);
  assert.ok(notificationBuild.includes("Built"), notificationBuild);
  const notificationPackage = path.join(scaffold, "dist", "dev-example-scaffold-test-0.6.0.dap");
  const notificationSigned = path.join(
    scaffold,
    "dist",
    "dev-example-scaffold-test-0.6.0-signed.dap",
  );
  assert.ok(
    run([
      "plugin",
      "sign",
      notificationPackage,
      "--key",
      replacementKey,
      "--output",
      notificationSigned,
    ]).includes("Signature verifies"),
  );
  run(["plugin", "update", notificationSigned, "--yes"]);
  const notificationPermissions = path.join(
    store,
    "dev.example.scaffold-test",
    "0.6.0",
    "permissions.json",
  );
  await writeFile(
    notificationPermissions,
    `${JSON.stringify(
      {
        grantedCapabilities: ["workspace.projects.read", "notifications.create"],
      },
      null,
      2,
    )}\n`,
  );
  const isolatedRun = runCaptured(["plugin", "run", "dev.example.scaffold-test"]);
  assert.equal(isolatedRun.status, 0, isolatedRun.stderr);
  assert.ok(
    isolatedRun.stderr.includes(
      "[dev.example.scaffold-test] Isolated worker: Notification from worker process",
    ),
    isolatedRun.stderr,
  );
  const isolatedOutput = JSON.parse(isolatedRun.stdout.trim());
  assert.equal(isolatedOutput.plugin, "dev.example.scaffold-test");
  assert.equal(isolatedOutput.projectCount, 0);
  assert.ok(pluginLine("0.6.0").includes("active"), pluginLine("0.6.0"));

  const workerProbe = spawnSync(binary, [], {
    cwd: root,
    encoding: "utf8",
    env: { ...process.env, DEVELOPAA_INTERNAL_PLUGIN_WORKER: "1" },
    input: "",
  });
  assert.equal(workerProbe.status, 0, workerProbe.stderr);
  const workerEvents = workerProbe.stdout.trim().split(/\r?\n/);
  assert.equal(workerEvents.length, 1, workerProbe.stdout);
  const workerEvent = JSON.parse(workerEvents[0]);
  assert.equal(workerEvent.protocolVersion, "1");
  assert.equal(workerEvent.event, "error");
  assert.match(workerEvent.message, /request is empty/i);

  {
    const securityXssId = "dev.developaa.security-xss";
    const securityXssVersion = "0.1.0";
    const securityCapabilities = [
      "security.scan.context",
      "security.files.list",
      "security.file.read",
      "security.findings.report",
    ];
    const daemonBinary = path.join(
      root,
      "target/debug",
      process.platform === "win32" ? "developaa-daemon.exe" : "developaa-daemon",
    );
    const securityProject = path.join(temporary, "security-project");
    await mkdir(path.join(securityProject, "src"), { recursive: true });
    await writeFile(
      path.join(securityProject, "src/App.tsx"),
      `export function Card({ html }: { html: string }) {
  const node = document.createElement("div");
  node.innerHTML = html;
  return <div dangerouslySetInnerHTML={{ __html: html }} />;
}
`,
    );
    await writeFile(
      path.join(securityProject, "config.ts"),
      `export const password = "supersecretvalue";
const tls = { verify=false };
`,
    );
    const securityPackage = path.join(
      root,
      "plugins/internal/dist",
      `security-xss-${securityXssVersion}.dap`,
    );
    run(["plugin", "install", securityPackage, "--yes"]);

    const normalRun = await runSecurityCli(["plugin", "run", securityXssId]);
    assert.equal(normalRun.status, 0, normalRun.stderr);
    assert.match(normalRun.stdout, /only runs inside a security scan/);

    const runtimeFile = path.join(temporary, "security-runtime.json");
    const endpoint =
      process.platform === "win32"
        ? `\\\\.\\pipe\\developaa-plugin-e2e-${process.pid}-${Date.now()}`
        : path.join(temporary, "security-engine.sock");
    let engine = null;
    let engineLog = "";
    try {
      engine = spawn(
        daemonBinary,
        ["--data-dir", data, "--runtime-file", runtimeFile, "--endpoint", endpoint],
        {
          cwd: root,
          stdio: ["ignore", "pipe", "pipe"],
          windowsHide: true,
        },
      );
      engine.stdout.on("data", (chunk) => {
        engineLog += chunk;
      });
      engine.stderr.on("data", (chunk) => {
        engineLog += chunk;
      });
      const runtime = await waitForRuntime(runtimeFile, 30_000, () => engineLog);
      const socket = await connectWithRetry(endpoint, 10_000);
      const client = createRequestClient(socket);
      let securityWorkspaceId;
      try {
        await client.request("initialize", {
          token: runtime.token,
          protocolVersion: "1.0",
          client: { name: "plugin-cli-e2e", version: "0.1.0", kind: "cli" },
        });
        const project = await client.request("workspace/register", {
          workspaceId: "security-e2e",
          path: securityProject,
          ide: { name: "Plugin CLI E2E", version: "1.0.0" },
          language: "TypeScript",
          framework: "React",
        });
        assert.equal(project.name, "security-project");
        securityWorkspaceId = project.id;
        assert.match(securityWorkspaceId, /^ws-[a-f0-9]{20}$/);
      } finally {
        client.close();
      }

      const scanJson = await runSecurityCli([
        "security",
        "scan",
        "security-project",
        "--runtime-file",
        runtimeFile,
        "--json",
      ]);
      assert.equal(scanJson.status, 0, scanJson.stderr);
      const report = JSON.parse(scanJson.stdout);
      assert.equal(report.workspaceId, securityWorkspaceId);
      assert.equal(report.truncated, false);
      assert.equal(report.limits.maxFiles, 5000);
      assert.equal(report.limits.maxFileBytes, 1048576);
      assert.equal(report.limits.maxFindings, 500);
      assert.equal(report.limits.maxDepth, 12);
      assert.ok(report.scannedFiles >= 2);
      const builtinSource = report.sources.find((source) => source.id === "builtin");
      assert.equal(builtinSource.status, "ran");
      assert.equal(builtinSource.truncated, false);
      const xssSource = report.sources.find((source) => source.id === securityXssId);
      assert.equal(xssSource.version, securityXssVersion);
      assert.equal(xssSource.status, "ran");
      assert.equal(xssSource.truncated, false);
      assert.ok(xssSource.findings >= 2, JSON.stringify(xssSource));
      const rules = report.rules.map((rule) => rule.id);
      for (const rule of [
        "private-key",
        "aws-key-marker",
        "credential-assignment",
        "weak-transport-config",
        "xss-dangerous-html-sink",
        "xss-react-dangerous-html",
        "xss-vue-raw-html",
        "xss-angular-bypass-security",
        "xss-jquery-html",
      ]) {
        assert.ok(rules.includes(rule), `missing rule ${rule}: ${rules.join(", ")}`);
      }
      const findingByRule = (rule) =>
        report.findings.find((finding) => finding.rule === rule);
      assert.ok(findingByRule("credential-assignment"));
      assert.equal(findingByRule("weak-transport-config")?.severity, "medium");
      const innerHtml = findingByRule("xss-dangerous-html-sink");
      assert.equal(innerHtml?.file, "src/App.tsx");
      assert.equal(innerHtml?.line, 3);
      assert.equal(innerHtml?.source, securityXssId);
      assert.equal(innerHtml?.severity, "high");
      assert.ok(innerHtml?.evidence.includes("innerHTML"), JSON.stringify(innerHtml));
      assert.ok(innerHtml?.remediation.length > 0);
      assert.equal(findingByRule("xss-react-dangerous-html")?.line, 4);

      const scanText = await runSecurityCli([
        "security",
        "scan",
        "security-project",
        "--runtime-file",
        runtimeFile,
      ]);
      assert.equal(scanText.status, 0, scanText.stderr);
      assert.match(
        scanText.stdout,
        new RegExp(`Security scan: security-project \\(${securityWorkspaceId}\\)`),
      );
      assert.match(scanText.stdout, /Coverage: complete/);
      assert.match(scanText.stdout, /builtin: ran - \d+ finding\(s\)/);
      assert.match(
        scanText.stdout,
        new RegExp(`${securityXssId} ${securityXssVersion}: ran - \\d+ finding\\(s\\)`),
      );
      assert.match(scanText.stdout, /\[high\] .* \(xss-dangerous-html-sink\) src\/App\.tsx:3:/);
      assert.match(scanText.stdout, /  evidence: /);
      assert.match(scanText.stdout, /  remediation: /);
      assert.match(scanText.stdout, /  source: dev\.developaa\.security-xss/);

      run(["plugin", "disable", securityXssId, securityXssVersion]);
      const disabledScan = await runSecurityCli([
        "security",
        "scan",
        "security-project",
        "--runtime-file",
        runtimeFile,
        "--json",
      ]);
      assert.equal(disabledScan.status, 0, disabledScan.stderr);
      const disabledReport = JSON.parse(disabledScan.stdout);
      const disabledSource = disabledReport.sources.find(
        (source) => source.id === securityXssId,
      );
      assert.equal(disabledSource.status, "disabled");
      assert.equal(disabledSource.findings, 0);
      assert.ok(
        disabledReport.findings.every((finding) => finding.source !== securityXssId),
      );
      const disabledText = await runSecurityCli([
        "security",
        "scan",
        "security-project",
        "--runtime-file",
        runtimeFile,
      ]);
      assert.equal(disabledText.status, 0, disabledText.stderr);
      assert.match(disabledText.stdout, /Coverage: complete/);
      assert.match(disabledText.stdout, new RegExp(`${securityXssId} ${securityXssVersion}: disabled`));
      run(["plugin", "enable", securityXssId, securityXssVersion]);

      const installedVersionDir = path.join(store, securityXssId, securityXssVersion);
      const permissionsPath = path.join(installedVersionDir, "permissions.json");
      const originalPermissions = await readFile(permissionsPath, "utf8");
      await writeFile(
        permissionsPath,
        `${JSON.stringify(
          { grantedCapabilities: securityCapabilities.slice(0, 3) },
          null,
          2,
        )}\n`,
      );
      const notGrantedScan = await runSecurityCli([
        "security",
        "scan",
        "security-project",
        "--runtime-file",
        runtimeFile,
        "--json",
      ]);
      assert.equal(notGrantedScan.status, 0, notGrantedScan.stderr);
      const notGrantedReport = JSON.parse(notGrantedScan.stdout);
      const notGrantedSource = notGrantedReport.sources.find(
        (source) => source.id === securityXssId,
      );
      assert.equal(notGrantedSource.status, "not-granted");
      assert.match(notGrantedSource.message, /security\.findings\.report/);
      const notGrantedText = await runSecurityCli([
        "security",
        "scan",
        "security-project",
        "--runtime-file",
        runtimeFile,
      ]);
      assert.equal(notGrantedText.status, 0, notGrantedText.stderr);
      assert.match(notGrantedText.stdout, /Coverage: complete/);
      assert.match(
        notGrantedText.stdout,
        new RegExp(`${securityXssId} ${securityXssVersion}: not-granted`),
      );
      await writeFile(permissionsPath, originalPermissions);

      const inactiveVersionDir = path.join(store, securityXssId, "0.2.0");
      await cp(installedVersionDir, inactiveVersionDir, { recursive: true });
      const inactiveManifestPath = path.join(inactiveVersionDir, "manifest.json");
      const inactiveManifest = JSON.parse(await readFile(inactiveManifestPath, "utf8"));
      inactiveManifest.version = "0.2.0";
      await writeFile(
        inactiveManifestPath,
        `${JSON.stringify(inactiveManifest, null, 2)}\n`,
      );
      const inactiveScan = await runSecurityCli([
        "security",
        "scan",
        "security-project",
        "--runtime-file",
        runtimeFile,
        "--json",
      ]);
      assert.equal(inactiveScan.status, 0, inactiveScan.stderr);
      const inactiveReport = JSON.parse(inactiveScan.stdout);
      const securitySources = inactiveReport.sources.filter(
        (source) => source.id === securityXssId,
      );
      assert.equal(securitySources.length, 1, JSON.stringify(inactiveReport.sources));
      assert.equal(securitySources[0].version, securityXssVersion);
      assert.ok(
        inactiveReport.sources.every((source) => source.status !== "skipped"),
        JSON.stringify(inactiveReport.sources),
      );
      await rm(inactiveVersionDir, { recursive: true, force: true });

      const pluginWasmPath = path.join(installedVersionDir, "plugin.wasm");
      const originalWasm = await readFile(pluginWasmPath);
      await writeFile(pluginWasmPath, Buffer.from("tampered"));
      const failedScan = await runSecurityCli([
        "security",
        "scan",
        "security-project",
        "--runtime-file",
        runtimeFile,
        "--json",
      ]);
      assert.equal(failedScan.status, 0, failedScan.stderr);
      const failedReport = JSON.parse(failedScan.stdout);
      const failedSource = failedReport.sources.find(
        (source) => source.id === securityXssId,
      );
      assert.equal(failedSource.status, "failed");
      assert.match(failedSource.message, /installed package validation failed/);
      assert.equal(failedReport.truncated, false);
      const failedText = await runSecurityCli([
        "security",
        "scan",
        "security-project",
        "--runtime-file",
        runtimeFile,
      ]);
      assert.equal(failedText.status, 0, failedText.stderr);
      assert.match(failedText.stdout, /Coverage: partial \(1 source failed\)/);
      assert.match(failedText.stdout, new RegExp(`${securityXssId} ${securityXssVersion}: failed`));
      await writeFile(pluginWasmPath, originalWasm);

      const missingWorkspace = await runSecurityCli([
        "security",
        "scan",
        "does-not-exist",
        "--runtime-file",
        runtimeFile,
        "--json",
      ]);
      assert.equal(missingWorkspace.status, 3, missingWorkspace.stderr);
      assert.match(missingWorkspace.stderr, /no registered project matches/);

      engine.kill();
      await Promise.race([
        new Promise((resolve) => engine.once("exit", resolve)),
        delay(3_000),
      ]);
      engine = null;

      const offlineScan = await runSecurityCli([
        "security",
        "scan",
        "security-project",
        "--runtime-file",
        path.join(temporary, "missing-runtime.json"),
        "--json",
      ]);
      assert.equal(offlineScan.status, 0, offlineScan.stderr);
      const offlineReport = JSON.parse(offlineScan.stdout);
      assert.equal(offlineReport.workspaceId, securityWorkspaceId);
      const offlineXss = offlineReport.sources.find(
        (source) => source.id === securityXssId,
      );
      assert.equal(offlineXss.status, "ran");
      assert.ok(offlineReport.findings.some((finding) => finding.rule === "xss-dangerous-html-sink"));
    } finally {
      if (engine) {
        engine.kill();
      }
    }
    run(["plugin", "uninstall", securityXssId, securityXssVersion, "--yes"]);
  }

  run(["plugin", "uninstall", "dev.example.trust-test", "0.1.0", "--yes"]);
  run(["plugin", "uninstall", "dev.example.trust-test", "0.2.0", "--yes"]);
  run(["plugin", "uninstall", "dev.example.scaffold-test", "0.1.0", "--yes"]);
  run(["plugin", "uninstall", "dev.example.scaffold-test", "0.2.0", "--yes"]);
  run(["plugin", "uninstall", "dev.example.scaffold-test", "0.3.0", "--yes"]);
  run(["plugin", "uninstall", "dev.example.scaffold-test", "0.4.0", "--yes"]);
  run(["plugin", "uninstall", "dev.example.scaffold-test", "0.5.0", "--yes"]);
  run(["plugin", "uninstall", "dev.example.scaffold-test", "0.6.0", "--yes"]);
  run(["plugin", "uninstall", "dev.developaa.workspace-overview", "0.1.0", "--yes"]);
  run(["plugin", "uninstall", "dev.developaa.git-hygiene", "0.1.0", "--yes"]);
  assert.match(run(["plugin", "list"]), /No plugins installed\./);
  assert.ok(run(["plugin", "audit", "--limit", "10"]).includes("uninstall"));
  console.log("Plugin CLI end-to-end smoke passed");
} finally {
  await rm(temporary, { recursive: true, force: true });
}
