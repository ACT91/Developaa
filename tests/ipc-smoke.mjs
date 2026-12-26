/**
 * End-to-end smoke test for the local IPC stack.
 *
 * 1. Builds and starts the headless daemon with a temporary data directory
 *    and a private endpoint.
 * 2. Reads the runtime handshake.
 * 3. Performs the authenticated initialize handshake.
 * 4. Registers a workspace, publishes diagnostics/git/activity, and verifies
 *    project/get and dashboard/get.
 * 5. Cleans up the process and temporary files.
 *
 * Run with: node tests/ipc-smoke.mjs
 */
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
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
const MAX_FRAME_BYTES = 8 * 1024 * 1024;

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
    `Timed out waiting for ${file}\nDaemon output:\n${getLog()}`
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

function createClient(socket) {
  let buffer = "";
  let nextId = 1;
  const pending = new Map();
  const notifications = new Map();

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
        const waiter = notifications.get(message.method)?.shift();
        waiter?.(message.params);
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
    waitForNotification(method, timeoutMs = 5_000) {
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
          reject(new Error(`Timed out waiting for notification ${method}`));
        }, timeoutMs);
        const list = notifications.get(method) ?? [];
        list.push((params) => {
          clearTimeout(timer);
          resolve(params);
        });
        notifications.set(method, list);
      });
    },
    notify(method, params = {}) {
      socket.write(`${JSON.stringify({ jsonrpc: "2.0", method, params })}\n`);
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

const tempDir = await mkdtemp(path.join(os.tmpdir(), "developaa-smoke-"));
const dataDir = path.join(tempDir, "data");
const projectDir = path.join(tempDir, "demo-app");
const runtimeFile = path.join(tempDir, "runtime.json");
const endpoint =
  process.platform === "win32"
    ? `\\\\.\\pipe\\developaa-smoke-${process.pid}-${Date.now()}`
    : path.join(tempDir, "developaa.sock");

let daemon;
let daemonLog = "";
let client;

try {
  log("Preparing a temporary workspace");
  await mkdir(projectDir, { recursive: true });
  await writeFile(
    path.join(projectDir, "package.json"),
    JSON.stringify({
      dependencies: { react: "18.0.0" },
      devDependencies: { typescript: "5.0.0" },
    })
  );

  log("Building developaa-daemon");
  execFileSync("cargo", ["build", "-p", "developaa-daemon", "--locked"], {
    cwd: repoRoot,
    stdio: "inherit",
  });

  const binary = path.join(
    repoRoot,
    "target",
    "debug",
    process.platform === "win32" ? "developaa-daemon.exe" : "developaa-daemon"
  );

  log("Starting headless core");
  daemon = spawn(
    binary,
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
  assert.ok(runtime.token.length >= 32, "runtime token should be strong");
  assert.equal(runtime.pid, daemon.pid);

  log("Rejecting an invalid runtime token");
  const rejectedClient = createClient(await connectWithRetry(endpoint, 10_000));
  await assert.rejects(
    rejectedClient.request("initialize", {
      token: "incorrect-token",
      protocolVersion: "1.0",
      client: { name: "invalid-client", version: "0.1.0", kind: "cli" },
    }),
    (error) => String(error).includes("invalid runtime token"),
  );
  rejectedClient.close();

  log("Rejecting an incompatible protocol version");
  const versionClient = createClient(await connectWithRetry(endpoint, 10_000));
  await assert.rejects(
    versionClient.request("initialize", {
      token: runtime.token,
      protocolVersion: "999.0",
      client: { name: "incompatible-client", version: "0.1.0", kind: "cli" },
    }),
    (error) => String(error).includes("protocol version mismatch"),
  );
  versionClient.close();

  log("Closing connections that exceed the IPC frame limit");
  const oversizedSocket = await connectWithRetry(endpoint, 10_000);
  const oversizedClosed = new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      oversizedSocket.destroy();
      reject(new Error("daemon did not close the oversized IPC frame"));
    }, 10_000);
    oversizedSocket.once("close", () => {
      clearTimeout(timer);
      resolve();
    });
    oversizedSocket.on("error", () => {});
  });
  oversizedSocket.write(Buffer.alloc(MAX_FRAME_BYTES + 1, 0x78));
  await oversizedClosed;

  log("Connecting and authenticating");
  const socket = await connectWithRetry(endpoint, 10_000);
  client = createClient(socket);
  const initialized = await client.request("initialize", {
    token: runtime.token,
    protocolVersion: "1.0",
    client: { name: "developaa-smoke", version: "0.1.0", kind: "cli" },
  });
  assert.equal(initialized.protocolVersion, "1.0");
  assert.equal(initialized.capabilities.diagnostics, true);
  assert.equal(initialized.capabilities.liveUpdates, true);

  const pong = await client.request("ping");
  assert.equal(pong.version, "0.1.0");
  assert.equal(typeof pong.uptime_seconds, "number");

  log("Registering a project");
  const projectsChanged = client.waitForNotification("projects/changed");
  const project = await client.request("workspace/register", {
    workspaceId: "legacy-smoke-id",
    path: projectDir,
    ide: { name: "Smoke Test", version: "1.0.0" },
    language: "TypeScript",
    framework: "React",
  });
  assert.match(project.id, /^ws-[a-f0-9]{20}$/);
  assert.equal(project.name, "demo-app");
  const workspaceId = project.id;
  const changed = await projectsChanged;
  assert.equal(changed.projects.length, 1);
  assert.equal(changed.projects[0].id, workspaceId);
  assert.equal(changed.projects[0].diagnosticCoverage.state, "not_collected");
  assert.equal(changed.projects[0].analysis.healthScore, undefined);

  log("Checking uncollected workspace state");
  const uncollected = await client.request("project/get", { workspaceId });
  assert.equal(uncollected.diagnosticCoverage.state, "not_collected");
  assert.equal(uncollected.analysis.healthScore, undefined);
  const uncollectedDashboard = await client.request("dashboard/get");
  assert.equal(uncollectedDashboard.averageHealth, undefined);
  assert.equal(uncollectedDashboard.diagnosticsCoveredProjects, 0);

  log("Publishing diagnostics");
  const projectUpdated = client.waitForNotification("project/updated");
  const snapshot = await client.request("diagnostics/publish", {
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
      {
        file: "src/util.ts",
        severity: "hint",
        code: "eslint/prefer-const",
        source: "eslint",
        message: "Use const instead of let.",
        line: 1,
        column: 1,
      },
    ],
  });
  assert.equal(snapshot.analysis.errors, 1);
  assert.equal(snapshot.analysis.warnings, 1);
  assert.equal(snapshot.analysis.totalDiagnostics, 3);
  assert.equal(snapshot.analysis.affectedFiles, 2);
  assert.ok(snapshot.analysis.healthScore < 100);
  assert.equal(snapshot.diagnosticCoverage.state, "connected");
  assert.equal(snapshot.diagnosticCoverage.source, "developaa-smoke");
  assert.equal(typeof snapshot.diagnosticCoverage.lastPublishedAt, "string");
  const event = await projectUpdated;
  assert.equal(event.snapshot.project.id, workspaceId);
  assert.equal(event.snapshot.analysis.errors, 1);
  assert.equal(event.snapshot.diagnostics.length, 3);
  assert.equal(event.snapshot.analysis.healthScore, snapshot.analysis.healthScore);

  log("Publishing git state and activity");
  await client.request("git/publish", {
    workspaceId,
    status: {
      isRepository: true,
      branch: "main",
      upstream: "origin/main",
      ahead: 1,
      behind: 0,
      staged: 0,
      modified: 2,
      untracked: 1,
      deleted: 0,
      renamed: 0,
      changedFiles: ["src/app.tsx", "src/util.ts"],
      collectedAt: new Date().toISOString(),
    },
  });
  client.notify("activity/publish", {
    workspaceId,
    activity: {
      activeFile: "src/app.tsx",
      languageId: "typescriptreact",
      updatedAt: new Date().toISOString(),
    },
  });

  const fetched = await client.request("project/get", {
    workspaceId,
  });
  assert.equal(fetched.diagnostics.length, 3);
  assert.equal(fetched.git.branch, "main");
  assert.equal(fetched.activity.activeFile, "src/app.tsx");

  log("Reading the dashboard");
  const dashboard = await client.request("dashboard/get");
  assert.equal(dashboard.totalProjects, 1);
  assert.equal(dashboard.totalErrors, 1);
  assert.equal(dashboard.totalWarnings, 1);
  assert.equal(dashboard.priorityIssues.length, 2);
  assert.equal(dashboard.priorityIssues[0].diagnostic.severity, "error");
  assert.equal(dashboard.priorityIssues[0].projectName, "demo-app");
  assert.ok(dashboard.averageHealth < 100);
  assert.equal(dashboard.diagnosticsCoveredProjects, 1);

  log("Disconnecting the connector and checking stale coverage");
  client.close();
  client = createClient(await connectWithRetry(endpoint, 10_000));
  await client.request("initialize", {
    token: runtime.token,
    protocolVersion: "1.0",
    client: { name: "developaa-smoke-observer", version: "0.1.0", kind: "cli" },
  });
  let staleSnapshot = await client.request("project/get", { workspaceId });
  const staleDeadline = Date.now() + 5_000;
  while (
    staleSnapshot.diagnosticCoverage.state !== "stale" &&
    Date.now() < staleDeadline
  ) {
    await delay(50);
    staleSnapshot = await client.request("project/get", { workspaceId });
  }
  assert.equal(staleSnapshot.diagnosticCoverage.state, "stale");
  assert.equal(staleSnapshot.analysis.healthScore, undefined);
  assert.equal(staleSnapshot.diagnostics.length, 3);
  const staleDashboard = await client.request("dashboard/get");
  assert.equal(staleDashboard.averageHealth, undefined);
  assert.equal(staleDashboard.diagnosticsCoveredProjects, 0);

  log("Publishing clean diagnostics from a connected client");
  const cleanUpdated = client.waitForNotification("project/updated");
  const cleanSnapshot = await client.request("diagnostics/publish", {
    workspaceId,
    diagnostics: [],
  });
  assert.equal(cleanSnapshot.diagnosticCoverage.state, "connected");
  assert.equal(cleanSnapshot.analysis.healthScore, 100);
  assert.equal(cleanSnapshot.diagnostics.length, 0);
  const cleanEvent = await cleanUpdated;
  assert.equal(cleanEvent.snapshot.analysis.healthScore, 100);
  const cleanDashboard = await client.request("dashboard/get");
  assert.equal(cleanDashboard.averageHealth, 100);
  assert.equal(cleanDashboard.diagnosticsCoveredProjects, 1);
  assert.equal(cleanDashboard.totalErrors, 0);
  assert.equal(cleanDashboard.totalWarnings, 0);

  log("Removing the registered workspace");
  await client.request("workspace/unregister", { workspaceId });
  assert.deepEqual(await client.request("project/list"), []);
  const emptyDashboard = await client.request("dashboard/get");
  assert.equal(emptyDashboard.totalProjects, 0);
  assert.equal(emptyDashboard.averageHealth, undefined);
  assert.equal(emptyDashboard.diagnosticsCoveredProjects, 0);

  client.close();
  console.log("\n\u2713 IPC smoke test passed");
} finally {
  client?.close();
  if (daemon) {
    daemon.kill();
    await Promise.race([
      new Promise((resolve) => daemon.once("exit", resolve)),
      delay(3_000),
    ]);
  }
  await rm(tempDir, { recursive: true, force: true });
}
