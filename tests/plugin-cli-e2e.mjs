import assert from "node:assert/strict";
import { mkdtemp, rm } from "node:fs/promises";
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

  run(["plugin", "uninstall", "dev.developaa.workspace-overview", "0.1.0", "--yes"]);
  run(["plugin", "uninstall", "dev.developaa.git-hygiene", "0.1.0", "--yes"]);
  assert.match(run(["plugin", "list"]), /No plugins installed\./);
  console.log("Plugin CLI end-to-end smoke passed");
} finally {
  await rm(temporary, { recursive: true, force: true });
}
