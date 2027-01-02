/**
 * End-to-end test for the read-only task-oriented CLI.
 *
 * 1. Builds and starts the headless engine with a temporary data directory
 *    and a private endpoint.
 * 2. Registers a temporary project and publishes diagnostics/git state over
 *    the authenticated local IPC socket.
 * 3. Runs `developaa` commands against the runtime handshake file and checks
 *    human and JSON output plus stable exit codes.
 * 4. Verifies API/database/services views (empty headless state), failures for
 *    a missing runtime file, a stale token, unknown workspace selectors,
 *    `open` on an unavailable project folder, and unsupported `--json` usage
 *    with plugin commands.
 *
 * Run with: node tests/cli-e2e.mjs
 */
import assert from "node:assert/strict";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  ".."
);
const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function log(step) {
  console.log(`\u2192 ${step}`);
}

async function waitForRuntime(file, timeoutMs, getLog) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      return JSON.parse(await readFile(file, "utf8"));
    } catch {
      await delay(100);
    }
  }
  throw new Error(
    `Timed out waiting for ${file}\nEngine output:\n${getLog()}`
  );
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
    `Could not connect to ${endpoint}: ${lastError?.message ?? "unknown error"}`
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
      if (!line) {
        continue;
      }
      let message;
      try {
        message = JSON.parse(line);
      } catch {
        continue;
      }
      if (message.id === undefined || message.id === null) {
        continue;
      }
      const waiter = pending.get(message.id);
      if (!waiter) {
        continue;
      }
      pending.delete(message.id);
      clearTimeout(waiter.timer);
      if (message.error) {
        waiter.reject(
          new Error(`${message.error.code}: ${message.error.message}`)
        );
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
        socket.write(
          `${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`
        );
      });
    },
    close() {
      for (const waiter of pending.values()) {
        clearTimeout(waiter.timer);
        waiter.reject(new Error("IPC client closed"));
      }
      pending.clear();
      socket.destroy();
    },
  };
}

const tempDir = await mkdtemp(path.join(os.tmpdir(), "developaa-cli-e2e-"));
const dataDir = path.join(tempDir, "engine-data");
const projectDir = path.join(tempDir, "demo-app");
const runtimeFile = path.join(tempDir, "runtime.json");
const endpoint =
  process.platform === "win32"
    ? `\\\\.\\pipe\\developaa-cli-e2e-${process.pid}-${Date.now()}`
    : path.join(tempDir, "developaa.sock");

const cliBinary = path.join(
  repoRoot,
  "target",
  "debug",
  process.platform === "win32" ? "developaa.exe" : "developaa"
);
const daemonBinary = path.join(
  repoRoot,
  "target",
  "debug",
  process.platform === "win32" ? "developaa-daemon.exe" : "developaa-daemon"
);

const baseEnv = { ...process.env };
delete baseEnv.DEVELOPAA_RUNTIME_FILE;

function runCli(args) {
  return spawnSync(cliBinary, args, {
    cwd: repoRoot,
    encoding: "utf8",
    env: baseEnv,
    windowsHide: true,
  });
}

function runJsonCli(args) {
  const result = runCli([...args, "--json"]);
  assert.equal(
    result.status,
    0,
    `developaa ${args.join(" ")} failed with exit ${result.status}: ${result.stderr}`
  );
  assert.equal(result.stderr, "");
  return JSON.parse(result.stdout);
}

let daemon;
let daemonLog = "";
let ipcClient;

try {
  log("Preparing a temporary project fixture");
  await mkdir(projectDir, { recursive: true });
  await mkdir(path.join(projectDir, "node_modules", "react"), {
    recursive: true,
  });
  await writeFile(
    path.join(projectDir, "package.json"),
    JSON.stringify({
      name: "demo-app",
      version: "1.0.0",
      scripts: { dev: "vite" },
      engines: { node: ">=14" },
      dependencies: { react: "18.0.0" },
    })
  );
  await writeFile(
    path.join(projectDir, "package-lock.json"),
    JSON.stringify({
      name: "demo-app",
      version: "1.0.0",
      lockfileVersion: 3,
      requires: true,
      packages: {
        "": {
          name: "demo-app",
          version: "1.0.0",
          dependencies: { react: "18.0.0" },
        },
        "node_modules/react": {
          version: "18.0.0",
          resolved: "https://registry.npmjs.org/react/-/react-18.0.0.tgz",
        },
      },
    })
  );
  await writeFile(
    path.join(projectDir, "node_modules", "react", "package.json"),
    JSON.stringify({ name: "react", version: "18.0.0" })
  );
  await writeFile(
    path.join(projectDir, "pnpm-lock.yaml"),
    "lockfileVersion: '9.0'\npackages:\n  pnpm-transitive@1.2.3:\n    resolution: {integrity: sha512-abc}\n"
  );
  await writeFile(
    path.join(projectDir, "yarn.lock"),
    'yarn-transitive@^2.0.0:\n  version "2.0.1"\n  resolved "https://registry.yarnpkg.com/yarn-transitive/-/yarn-transitive-2.0.1.tgz"\n'
  );
  await writeFile(
    path.join(projectDir, "pyproject.toml"),
    `[project]
name = "demo-python"
dependencies = ["Requests>=2.0", "Flask-SQLAlchemy==3.1.1"]
`
  );
  await writeFile(
    path.join(projectDir, "poetry.lock"),
    `[[package]]
name = "requests"
version = "2.31.0"

[[package]]
name = "typing_extensions"
version = "4.12.2"

[[package]]
name = "flask-sqlalchemy"
version = "3.1.1"
`
  );
  await writeFile(
    path.join(projectDir, "Pipfile.lock"),
    JSON.stringify({
      _meta: {
        sources: [{ name: "pypi", url: "https://pypi.org/simple" }],
      },
      default: {
        requests: { version: "==2.31.0" },
      },
      develop: {
        pytest: { version: "==8.3.4" },
      },
    })
  );
  await writeFile(
    path.join(projectDir, "composer.json"),
    JSON.stringify({
      require: { "monolog/monolog": "^3.0" },
    })
  );
  await writeFile(
    path.join(projectDir, "composer.lock"),
    JSON.stringify({
      packages: [
        {
          name: "monolog/monolog",
          version: "3.14.0",
          "notification-url": "https://packagist.org/downloads/",
        },
        {
          name: "local/pkg",
          version: "dev-main",
          dist: { type: "path", url: "packages/local" },
        },
      ],
    })
  );
  await writeFile(
    path.join(projectDir, "go.sum"),
    "example.com/mod v1.0.0 h1:abc\n"
  );
  await mkdir(path.join(projectDir, "src"), { recursive: true });
  await writeFile(
    path.join(projectDir, "src", "security-fixture.ts"),
    'export const password = "supersecretvalue";\nconst tls = { verify=false };\n'
  );

  log("Building developaa-daemon and developaa");
  execFileSync("cargo", ["build", "-p", "developaa-daemon", "--locked"], {
    cwd: repoRoot,
    stdio: "inherit",
  });

  log("Starting headless engine");
  daemon = spawn(
    daemonBinary,
    [
      "--data-dir",
      dataDir,
      "--runtime-file",
      runtimeFile,
      "--endpoint",
      endpoint,
    ],
    {
      cwd: repoRoot,
      stdio: ["ignore", "pipe", "pipe"],
      windowsHide: true,
    }
  );
  daemon.stdout.on("data", (chunk) => {
    daemonLog += chunk;
  });
  daemon.stderr.on("data", (chunk) => {
    daemonLog += chunk;
  });

  const runtime = await waitForRuntime(
    runtimeFile,
    30_000,
    () => daemonLog
  );
  assert.equal(runtime.protocolVersion, "1.0");

  log("Registering the fixture project over authenticated IPC");
  const socket = await connectWithRetry(endpoint, 10_000);
  ipcClient = createRequestClient(socket);
  await ipcClient.request("initialize", {
    token: runtime.token,
    protocolVersion: "1.0",
    client: { name: "developaa-cli-e2e", version: "0.1.0", kind: "cli" },
  });
  const project = await ipcClient.request("workspace/register", {
    workspaceId: "legacy-cli-id",
    path: projectDir,
    ide: { name: "CLI E2E", version: "1.0.0" },
    language: "TypeScript",
    framework: "React",
  });
  const workspaceId = project.id;
  assert.match(workspaceId, /^ws-[a-f0-9]{20}$/);
  assert.equal(project.name, "demo-app");

  log("Checking uncollected CLI diagnostics state");
  const uncollectedDiagnostics = runCli([
    "diagnostics",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(
    uncollectedDiagnostics.status,
    0,
    uncollectedDiagnostics.stderr
  );
  assert.match(
    uncollectedDiagnostics.stdout,
    /No diagnostics collected yet\./
  );
  const uncollectedProjects = runCli([
    "projects",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(uncollectedProjects.status, 0, uncollectedProjects.stderr);
  assert.match(
    uncollectedProjects.stdout,
    /no health score \(not collected\)/
  );
  assert.match(
    uncollectedProjects.stdout,
    /no diagnostics collected/
  );

  await ipcClient.request("diagnostics/publish", {
    workspaceId,
    diagnostics: [
      {
        file: "src/app.tsx",
        severity: "error",
        code: "TS2322",
        source: "typescript",
        message: "Type 'string' is not assignable to type 'number'.",
        line: 10,
        column: 5,
      },
      {
        file: "src/app.tsx",
        severity: "warning",
        code: "react-hooks/exhaustive-deps",
        source: "eslint",
        message: "Missing dependency in useEffect.",
        line: 20,
        column: 3,
      },
    ],
  });
  await ipcClient.request("git/publish", {
    workspaceId,
    status: {
      isRepository: true,
      branch: "main",
      upstream: "origin/main",
      ahead: 1,
      behind: 0,
      staged: 0,
      modified: 1,
      untracked: 0,
      deleted: 0,
      renamed: 0,
      changedFiles: ["src/app.tsx"],
      collectedAt: new Date().toISOString(),
    },
  });
  ipcClient.close();
  ipcClient = undefined;

  log("Checking status");
  const status = runJsonCli(["status", "--runtime-file", runtimeFile]);
  assert.equal(status.engine.protocolVersion, "1.0");
  assert.equal(status.engine.serverVersion, "0.1.0");
  assert.equal(status.engine.endpoint, runtime.endpoint);
  assert.equal(status.engine.pid, runtime.pid);
  assert.equal(status.summary.totalProjects, 1);
  assert.equal(status.summary.availableProjects, 1);
  assert.equal(status.summary.totalErrors, 1);
  assert.equal(status.summary.totalWarnings, 1);
  const statusText = runCli(["status", "--runtime-file", runtimeFile]);
  assert.equal(statusText.status, 0, statusText.stderr);
  assert.match(statusText.stdout, /Engine: connected/);
  assert.match(statusText.stdout, /Projects: 1 \(1 available, 0 unavailable\)/);
  assert.ok(
    !statusText.stdout.includes(runtime.token),
    "CLI output must never include the runtime token"
  );

  log("Checking projects and project");
  const projects = runJsonCli([
    "projects",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(projects.length, 1);
  assert.equal(projects[0].id, workspaceId);
  assert.equal(projects[0].name, "demo-app");
  const projectsText = runCli(["projects", "--runtime-file", runtimeFile]);
  assert.equal(projectsText.status, 0, projectsText.stderr);
  assert.ok(projectsText.stdout.includes(workspaceId));
  assert.ok(projectsText.stdout.includes("demo-app"));

  const byName = runJsonCli([
    "project",
    "demo-app",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(byName.project.id, workspaceId);
  assert.equal(byName.diagnostics.length, 2);
  assert.equal(byName.git.branch, "main");
  const byPath = runJsonCli([
    "project",
    projectDir,
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(byPath.project.id, workspaceId);
  const projectText = runCli([
    "project",
    workspaceId,
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(projectText.status, 0, projectText.stderr);
  assert.match(projectText.stdout, /Git: branch main/);

  log("Checking diagnostics and severity filters");
  const diagnostics = runJsonCli([
    "diagnostics",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(diagnostics.length, 2);
  assert.equal(diagnostics[0].severity, "error");
  assert.equal(diagnostics[0].code, "TS2322");
  assert.equal(diagnostics[0].projectName, "demo-app");
  const errorsOnly = runJsonCli([
    "diagnostics",
    "demo-app",
    "--severity",
    "error",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(errorsOnly.length, 1);
  assert.equal(errorsOnly[0].code, "TS2322");
  const hintsOnly = runCli([
    "diagnostics",
    "--severity",
    "hint",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(hintsOnly.status, 0, hintsOnly.stderr);
  assert.match(hintsOnly.stdout, /No diagnostics match this filter\./);

  log("Checking dependencies and local installed state");
  const dependencies = runJsonCli([
    "dependencies",
    "demo-app",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(dependencies.workspaceId, workspaceId);
  assert.equal(dependencies.projectName, "demo-app");
  assert.ok(
    dependencies.inventory.dependencies.some(
      (item) =>
        item.name === "react" &&
        item.requirement === "18.0.0" &&
        item.kind === "runtime"
    )
  );
  assert.ok(
    dependencies.inventory.locked.some(
      (item) =>
        item.name === "react" &&
        item.version === "18.0.0" &&
        item.direct === true
    )
  );
  assert.ok(
    dependencies.inventory.locked.some(
      (item) =>
        item.name === "pnpm-transitive" &&
        item.version === "1.2.3" &&
        item.direct === false &&
        item.source === "pnpm-lock.yaml"
    )
  );
  assert.ok(
    dependencies.inventory.locked.some(
      (item) =>
        item.name === "yarn-transitive" &&
        item.version === "2.0.1" &&
        item.direct === false &&
        item.source === "yarn.lock"
    )
  );
  assert.ok(
    dependencies.inventory.locked.some(
      (item) =>
        item.name === "requests" &&
        item.version === "2.31.0" &&
        item.direct === true &&
        item.source === "poetry.lock"
    )
  );
  assert.ok(
    dependencies.inventory.locked.some(
      (item) =>
        item.name === "typing-extensions" &&
        item.version === "4.12.2" &&
        item.direct === false &&
        item.source === "poetry.lock"
    )
  );
  assert.ok(
    dependencies.inventory.locked.some(
      (item) =>
        item.name === "requests" &&
        item.version === "2.31.0" &&
        item.direct === true &&
        item.source === "Pipfile.lock"
    )
  );
  assert.ok(
    dependencies.inventory.locked.some(
      (item) =>
        item.name === "monolog/monolog" &&
        item.version === "3.14.0" &&
        item.direct === true &&
        item.resolved === "https://packagist.org/downloads/" &&
        item.source === "composer.lock"
    )
  );
  assert.ok(
    dependencies.inventory.locked.some(
      (item) =>
        item.name === "local/pkg" &&
        item.local === true &&
        item.direct === false &&
        item.source === "composer.lock"
    )
  );
  assert.ok(
    dependencies.inventory.lockfiles.some(
      (item) =>
        item.path === "go.sum" &&
        item.packages === 0 &&
        typeof item.note === "string"
    )
  );
  assert.equal(dependencies.inventory.coverage.rootOnly, true);
  assert.deepEqual(dependencies.inventory.coverage.checkedEcosystems, [
    "npm",
    "python",
    "composer",
  ]);
  assert.deepEqual(dependencies.inventory.coverage.skippedEcosystems, []);
  assert.deepEqual(dependencies.inventory.coverage.skippedScopes, [
    "Nested manifests below the project root",
  ]);
  assert.equal(dependencies.installed, undefined);

  const installed = runJsonCli([
    "dependencies",
    "demo-app",
    "--installed",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(installed.installed.checkedPackages, 1);
  assert.equal(installed.installed.skippedPackages, 4);
  assert.equal(installed.installed.truncated, false);
  assert.equal(installed.installed.packages.length, 1);
  assert.deepEqual(
    {
      name: installed.installed.packages[0].name,
      resolvedVersion: installed.installed.packages[0].resolvedVersion,
      installedVersion: installed.installed.packages[0].installedVersion,
      status: installed.installed.packages[0].status,
    },
    {
      name: "react",
      resolvedVersion: "18.0.0",
      installedVersion: "18.0.0",
      status: "match",
    }
  );
  const dependenciesText = runCli([
    "dependencies",
    "demo-app",
    "--installed",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(dependenciesText.status, 0, dependenciesText.stderr);
  assert.match(
    dependenciesText.stdout,
    /Installed state \(local npm metadata only; Cargo, Python, and Composer installed state and declared-range compatibility are not checked\):/
  );
  assert.match(
    dependenciesText.stdout,
    /poetry\.lock \(python, 3 packages\)/
  );
  assert.match(dependenciesText.stdout, /composer\.lock \(composer, 2 packages\)/);
  assert.match(dependenciesText.stdout, /go\.sum \(other, 0 packages\) — go\.sum records checksums/);
  assert.match(dependenciesText.stdout, /match\s+react 18\.0\.0 \(installed 18\.0\.0\)/);
  assert.match(dependenciesText.stdout, /Checked 1 package\(s\), skipped 4 direct entry\/entries/);
  assert.match(
    dependenciesText.stdout,
    /Coverage: root only; checked ecosystems: npm, python, composer; skipped ecosystems: none; skipped scopes: Nested manifests below the project root/
  );

  log("Checking listening ports");
  const portFixture = net.createServer();
  await new Promise((resolve, reject) => {
    portFixture.once("error", reject);
    portFixture.listen(0, "127.0.0.1", resolve);
  });
  const fixturePort = portFixture.address().port;
  try {
    const ports = runJsonCli(["ports", "--runtime-file", runtimeFile]);
    assert.ok(Array.isArray(ports));
    for (const port of ports) {
      assert.equal(typeof port.address, "string");
      assert.equal(typeof port.port, "number");
    }
    assert.ok(
      ports.some((port) => port.port === fixturePort),
      `ports/list did not report the live loopback listener on port ${fixturePort}`
    );
    const portsText = runCli(["ports", "--runtime-file", runtimeFile]);
    assert.equal(portsText.status, 0, portsText.stderr);
  } finally {
    await new Promise((resolve) => portFixture.close(resolve));
  }

  log("Checking environment inspection");
  const environment = runJsonCli([
    "environment",
    "demo-app",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.ok(environment.manifests.includes("package.json"));
  assert.ok(
    environment.scripts.some(
      (script) => script.name === "dev" && script.command === "vite"
    )
  );
  const nodeTool = environment.tools.find((tool) => tool.name === "Node.js");
  assert.ok(nodeTool?.available, "Node.js probe must be available");
  const nodeRequirement = environment.requirements.find(
    (requirement) => requirement.tool === "Node.js"
  );
  assert.ok(nodeRequirement, "Node.js requirement must be detected");
  assert.equal(nodeRequirement.expected, ">=14");
  assert.equal(nodeRequirement.source, "package.json engines.node");
  assert.equal(nodeRequirement.status, "satisfied");
  assert.equal(nodeRequirement.guidance, "");
  assert.equal(nodeRequirement.installHint, "");
  assert.equal(
    nodeRequirement.versionManager,
    "nvm, fnm, Volta, or your platform package manager"
  );
  const environmentText = runCli([
    "environment",
    "demo-app",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(environmentText.status, 0, environmentText.stderr);
  assert.match(environmentText.stdout, /Requirements:/);
  assert.match(environmentText.stdout, /Scripts:/);
  assert.match(environmentText.stdout, /dev: vite/);

  log("Checking API, database, and services views");
  const apiView = runJsonCli([
    "api",
    "demo-app",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(apiView.workspaceId, workspaceId);
  assert.equal(apiView.projectName, "demo-app");
  assert.deepEqual(apiView.collections, []);
  assert.deepEqual(apiView.environments, []);
  assert.deepEqual(apiView.history, []);
  const apiText = runCli(["api", "demo-app", "--runtime-file", runtimeFile]);
  assert.equal(apiText.status, 0, apiText.stderr);
  assert.match(apiText.stdout, /Collections: none/);
  assert.match(apiText.stdout, /Environments: none/);
  assert.match(apiText.stdout, /Request history: none/);
  assert.ok(!apiText.stdout.includes(runtime.token));

  const databaseView = runJsonCli([
    "database",
    "demo-app",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(databaseView.workspaceId, workspaceId);
  assert.equal(databaseView.projectName, "demo-app");
  assert.deepEqual(databaseView.profiles, []);
  assert.deepEqual(databaseView.history, []);
  const databaseText = runCli([
    "database",
    "demo-app",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(databaseText.status, 0, databaseText.stderr);
  assert.match(databaseText.stdout, /Profiles: none/);
  assert.match(databaseText.stdout, /Query history: none/);
  assert.ok(!databaseText.stdout.includes(runtime.token));

  const servicesView = runJsonCli(["services", "--runtime-file", runtimeFile]);
  assert.deepEqual(servicesView, []);
  const servicesText = runCli(["services", "--runtime-file", runtimeFile]);
  assert.equal(servicesText.status, 0, servicesText.stderr);
  assert.match(servicesText.stdout, /No managed services reported\./);
  assert.ok(!servicesText.stdout.includes(runtime.token));

  log("Checking doctor");
  const doctor = runJsonCli(["doctor", "--runtime-file", runtimeFile]);
  const checkNames = doctor.checks.map((check) => check.name);
  for (const name of [
    "engine",
    "runtime",
    "protocol",
    "projects",
    "tools",
    "ports",
  ]) {
    assert.ok(checkNames.includes(name), `doctor is missing the ${name} check`);
  }
  assert.ok(
    !doctor.checks.some((check) => check.status === "failed"),
    `doctor reported a failed check: ${JSON.stringify(doctor.checks)}`
  );
  assert.ok(["ok", "warning"].includes(doctor.status));
  const doctorText = runCli(["doctor", "--runtime-file", runtimeFile]);
  assert.equal(doctorText.status, 0, doctorText.stderr);
  assert.match(doctorText.stdout, /Overall: (ok|warning)/);

  log("Checking security scan");
  const securityJson = runJsonCli([
    "security",
    "scan",
    "demo-app",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(securityJson.workspaceId, workspaceId);
  assert.equal(securityJson.truncated, false);
  assert.equal(securityJson.scannedFiles, 11);
  assert.equal(securityJson.limits.maxFiles, 5000);
  assert.equal(securityJson.limits.maxFileBytes, 1048576);
  assert.equal(securityJson.limits.maxFindings, 500);
  assert.equal(securityJson.limits.maxDepth, 12);
  const builtinSource = securityJson.sources.find((source) => source.id === "builtin");
  assert.equal(builtinSource.name, "Built-in scanner");
  assert.equal(builtinSource.kind, "builtin");
  assert.equal(builtinSource.status, "ran");
  assert.equal(builtinSource.truncated, false);
  assert.equal(builtinSource.findings, securityJson.findings.length);
  assert.equal(securityJson.sources.length, 1);
  assert.deepEqual(
    securityJson.rules.map((rule) => rule.id),
    [
      "private-key",
      "aws-key-marker",
      "credential-assignment",
      "weak-transport-config",
    ]
  );
  assert.ok(
    securityJson.rules.every((rule) => rule.source === "builtin")
  );
  assert.ok(
    securityJson.findings.some(
      (finding) =>
        finding.rule === "credential-assignment" &&
        finding.file === "src/security-fixture.ts" &&
        finding.line === 1 &&
        finding.severity === "high" &&
        finding.source === "builtin" &&
        finding.remediation.length > 0 &&
        finding.title === "Hard-coded credential assignment"
    ),
    JSON.stringify(securityJson.findings)
  );
  assert.ok(
    securityJson.findings.some(
      (finding) =>
        finding.rule === "weak-transport-config" &&
        finding.file === "src/security-fixture.ts" &&
        finding.line === 2 &&
        finding.severity === "medium"
    ),
    JSON.stringify(securityJson.findings)
  );
  assert.ok(!JSON.stringify(securityJson).includes(runtime.token));
  const securityText = runCli([
    "security",
    "scan",
    "demo-app",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(securityText.status, 0, securityText.stderr);
  assert.match(securityText.stdout, /Security scan: demo-app \(ws-/);
  assert.match(securityText.stdout, /Scanned 11 file\(s\); 2 finding\(s\)/);
  assert.match(securityText.stdout, /Coverage: complete/);
  assert.match(securityText.stdout, /builtin: ran - 2 finding\(s\)/);
  assert.match(
    securityText.stdout,
    /\[high\] Hard-coded credential assignment \(credential-assignment\) src\/security-fixture\.ts:1:1/
  );
  assert.match(securityText.stdout, /\[medium\] Disabled TLS verification \(weak-transport-config\)/);
  assert.match(
    securityText.stdout,
    /  remediation: Move credentials to environment variables or a secret manager/
  );
  assert.match(securityText.stdout, /  source: builtin/);
  assert.ok(!securityText.stdout.includes(runtime.token));
  const securityById = runJsonCli([
    "security",
    "scan",
    workspaceId,
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(securityById.workspaceId, workspaceId);
  const securityByPath = runJsonCli([
    "security",
    "scan",
    projectDir,
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(securityByPath.workspaceId, workspaceId);
  const securityMissing = runCli([
    "security",
    "scan",
    "does-not-exist",
    "--runtime-file",
    runtimeFile,
    "--json",
  ]);
  assert.equal(securityMissing.status, 3);
  assert.match(securityMissing.stderr, /no registered project matches/);

  log("Checking missing runtime handshake and stale token failures");
  const missingRuntime = runCli([
    "status",
    "--runtime-file",
    path.join(tempDir, "missing-runtime.json"),
    "--json",
  ]);
  assert.equal(missingRuntime.status, 4);
  assert.match(missingRuntime.stderr, /could not read runtime handshake/);
  assert.ok(!missingRuntime.stderr.includes(runtime.token));

  const staleRuntimeFile = path.join(tempDir, "stale-runtime.json");
  await writeFile(
    staleRuntimeFile,
    JSON.stringify({ ...runtime, token: "wrong-token" })
  );
  const staleToken = runCli([
    "status",
    "--runtime-file",
    staleRuntimeFile,
    "--json",
  ]);
  assert.equal(staleToken.status, 4);
  assert.match(staleToken.stderr, /rejected the runtime token/);
  assert.ok(!staleToken.stderr.includes("wrong-token"));

  log("Checking workspace selector and usage exit codes");
  for (const command of ["project", "api", "database", "open"]) {
    const missingProject = runCli([
      command,
      "does-not-exist",
      "--runtime-file",
      runtimeFile,
      "--json",
    ]);
    assert.equal(
      missingProject.status,
      3,
      `developaa ${command} missing selector exited ${missingProject.status}`
    );
    assert.match(missingProject.stderr, /no registered project matches/);
  }

  log("Checking open failure when the registered folder is unavailable");
  const vanishedDir = path.join(tempDir, "vanished-app");
  await mkdir(vanishedDir, { recursive: true });
  const lateSocket = await connectWithRetry(endpoint, 10_000);
  const lateClient = createRequestClient(lateSocket);
  try {
    await lateClient.request("initialize", {
      token: runtime.token,
      protocolVersion: "1.0",
      client: { name: "developaa-cli-e2e", version: "0.1.0", kind: "cli" },
    });
    const vanished = await lateClient.request("workspace/register", {
      workspaceId: "vanished-cli-id",
      path: vanishedDir,
    });
    assert.equal(vanished.name, "vanished-app");
  } finally {
    lateClient.close();
  }
  await rm(vanishedDir, { recursive: true, force: true });
  const openUnavailable = runCli([
    "open",
    "vanished-app",
    "--runtime-file",
    runtimeFile,
  ]);
  assert.equal(openUnavailable.status, 1);
  assert.match(openUnavailable.stderr, /is unavailable; restore the folder/);
  assert.ok(!openUnavailable.stderr.includes(runtime.token));

  const pluginJson = runCli([
    "--json",
    "--plugin-store",
    path.join(tempDir, "plugins"),
    "--data-dir",
    path.join(tempDir, "cli-data"),
    "plugin",
    "list",
  ]);
  assert.equal(pluginJson.status, 2);
  assert.match(
    pluginJson.stderr,
    /--json is not supported for plugin commands/
  );

  const badArgument = runCli(["status", "--not-a-real-flag"]);
  assert.equal(badArgument.status, 2);

  log("Checking security scan Core fallback when the engine is stopped");
  if (daemon) {
    daemon.kill();
    await Promise.race([
      new Promise((resolve) => daemon.once("exit", resolve)),
      delay(3_000),
    ]);
    daemon = undefined;
  }
  const offlineSecurity = runCli([
    "--data-dir",
    dataDir,
    "security",
    "scan",
    "demo-app",
    "--runtime-file",
    path.join(tempDir, "missing-runtime.json"),
    "--json",
  ]);
  assert.equal(offlineSecurity.status, 0, offlineSecurity.stderr);
  const offlineReport = JSON.parse(offlineSecurity.stdout);
  assert.equal(offlineReport.workspaceId, workspaceId);
  assert.equal(offlineReport.truncated, false);
  assert.ok(
    offlineReport.findings.some(
      (finding) =>
        finding.rule === "credential-assignment" &&
        finding.file === "src/security-fixture.ts"
    )
  );
  assert.ok(!offlineSecurity.stdout.includes(runtime.token));

  console.log("\n\u2713 CLI end-to-end test passed");
} finally {
  ipcClient?.close();
  if (daemon) {
    daemon.kill();
    await Promise.race([
      new Promise((resolve) => daemon.once("exit", resolve)),
      delay(3_000),
    ]);
  }
  await rm(tempDir, { recursive: true, force: true });
}
