import assert from "node:assert/strict";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { execFileSync } from "node:child_process";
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
  run(["plugin", "new", "dev.example.scaffold-test", "Scaffold Test", scaffold, "--publisher", "CI"]);
  const scaffoldBuild = run(["plugin", "build", scaffold]);
  assert.ok(scaffoldBuild.includes("Built"), scaffoldBuild);
  const scaffoldPackage = path.join(scaffold, "dist", "dev-example-scaffold-test-0.1.0.dap");
  assert.ok(run(["plugin", "validate", scaffoldPackage]).includes("dev.example.scaffold-test"));

  const key = path.join(temporary, "developer.key");
  assert.ok(run(["plugin", "keygen", key]).includes("Key ID:"));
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
  await writeFile(sourceManifestPath, `${JSON.stringify(sourceManifest, null, 2)}\n`);
  const updatePackage = path.join(scaffold, "dist", "dev-example-scaffold-test-0.2.0.dap");
  run(["plugin", "pack", path.join(scaffold, "package"), updatePackage]);
  assert.throws(
    () => run(["plugin", "update", updatePackage, "--yes"]),
    (error) => String(error.stderr).includes("updates require a signed package"),
  );
  assert.throws(
    () => run(["plugin", "install", updatePackage, "--yes"]),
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

  const audit = run(["plugin", "audit", "--limit", "40"]);
  assert.ok(audit.includes("install"));
  assert.ok(audit.includes("dev.example.scaffold-test"));
  assert.ok(audit.includes("run"));
  assert.ok(audit.includes("update"));
  assert.ok(audit.includes("rollback"));
  const auditExport = path.join(temporary, "plugin-audit.jsonl");
  assert.ok(run(["plugin", "audit", "--export", auditExport]).includes("Exported"));
  const exported = await readFile(auditExport, "utf8");
  assert.ok(exported.trim().split(/\r?\n/).length >= 2);

  run(["plugin", "uninstall", "dev.example.scaffold-test", "0.1.0", "--yes"]);
  run(["plugin", "uninstall", "dev.example.scaffold-test", "0.2.0", "--yes"]);
  run(["plugin", "uninstall", "dev.developaa.workspace-overview", "0.1.0", "--yes"]);
  run(["plugin", "uninstall", "dev.developaa.git-hygiene", "0.1.0", "--yes"]);
  assert.match(run(["plugin", "list"]), /No plugins installed\./);
  assert.ok(run(["plugin", "audit", "--limit", "10"]).includes("uninstall"));
  console.log("Plugin CLI end-to-end smoke passed");
} finally {
  await rm(temporary, { recursive: true, force: true });
}
