import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { closeSync, openSync } from "node:fs";
import {
  mkdtemp,
  mkdir,
  readFile,
  rm,
  writeFile,
} from "node:fs/promises";
import net from "node:net";
import os from "node:os";
import path from "node:path";

const appBinary = process.argv[2];
assert.ok(appBinary, "pass the installed Developaa executable path");

const delay = (milliseconds) =>
  new Promise((resolve) => setTimeout(resolve, milliseconds));
// macOS limits Unix socket paths to roughly 104 bytes. The system temporary
// directory includes a long per-machine prefix, so keep the smoke workspace in
// /tmp on macOS to leave room for the runtime socket path.
const temporaryBase = process.platform === "darwin" ? "/tmp" : os.tmpdir();
const temporaryDirectory = await mkdtemp(
  path.join(temporaryBase, "developaa-installed-smoke-")
);
const runtimeDirectory = path.join(temporaryDirectory, "runtime");
const dataDirectory = path.join(temporaryDirectory, "data");
const projectDirectory = path.join(temporaryDirectory, "fixture-project");
const appLog = path.join(temporaryDirectory, "app.log");

await mkdir(runtimeDirectory, { recursive: true, mode: 0o700 });
await mkdir(projectDirectory, { recursive: true });
await writeFile(
  path.join(projectDirectory, "package.json"),
  JSON.stringify({ name: "developaa-installed-smoke", private: true })
);

const environment = { ...process.env };
let runtimeFile;
if (process.platform === "win32") {
  environment.LOCALAPPDATA = dataDirectory;
  runtimeFile = path.join(dataDirectory, "Developaa", "runtime.json");
} else {
  environment.XDG_DATA_HOME = dataDirectory;
  environment.XDG_RUNTIME_DIR = runtimeDirectory;
  runtimeFile = path.join(runtimeDirectory, "developaa", "runtime.json");
  const socketPath = path.join(runtimeDirectory, "developaa", "developaa.sock");
  assert.ok(
    Buffer.byteLength(socketPath) < 104,
    `The IPC socket path must fit the platform limit: ${socketPath}`
  );
}

const logDescriptor = openSync(appLog, "w");
const application = spawn(appBinary, [], {
  env: environment,
  stdio: ["ignore", logDescriptor, logDescriptor],
  windowsHide: true,
});
closeSync(logDescriptor);

function createRpcClient(socket) {
  let buffer = "";
  let requestId = 0;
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
      const waiter = pending.get(message.id);
      if (!waiter) continue;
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
      waiter.reject(new Error("Developaa IPC connection closed"));
    }
    pending.clear();
  });
  socket.on("error", (error) => {
    for (const waiter of pending.values()) {
      clearTimeout(waiter.timer);
      waiter.reject(error);
    }
    pending.clear();
  });

  return {
    request(method, params = {}) {
      const id = ++requestId;
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
          pending.delete(id);
          reject(new Error(`Timed out waiting for ${method}`));
        }, 10_000);
        pending.set(id, { resolve, reject, timer });
        socket.write(
          `${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`
        );
      });
    },
    close() {
      socket.destroy();
    },
  };
}

async function waitForRuntime(timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (application.exitCode !== null) {
      throw new Error(
        `Installed app exited (${application.exitCode}); see ${appLog}`
      );
    }
    try {
      return JSON.parse(await readFile(runtimeFile, "utf8"));
    } catch {
      await delay(200);
    }
  }
  throw new Error(
    `Installed app did not publish its runtime handshake; see ${appLog}`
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
      await delay(200);
    }
  }
  throw new Error(
    `Could not connect to installed app: ${lastError?.message ?? "unknown error"}`
  );
}

let client;
try {
  console.log("Waiting for the installed app runtime handshake");
  const runtime = await waitForRuntime(45_000);
  assert.equal(runtime.protocolVersion, "1.0");
  assert.ok(runtime.token.length >= 32);

  client = createRpcClient(await connectWithRetry(runtime.endpoint, 10_000));
  const initialized = await client.request("initialize", {
    token: runtime.token,
    protocolVersion: "1.0",
    client: {
      name: "installed-app-smoke",
      version: "0.1.0",
      kind: "cli",
    },
  });
  assert.equal(initialized.protocolVersion, "1.0");

  console.log("Registering and removing a project through the installed app");
  const project = await client.request("workspace/register", {
    workspaceId: "installed-app-smoke",
    path: projectDirectory,
    ide: { name: "Install smoke", version: "0.1.0", kind: "cli" },
    language: "JavaScript",
    framework: "Node.js",
  });
  assert.match(project.id, /^ws-[a-f0-9]{20}$/);
  assert.equal(project.name, "fixture-project");

  await client.request("workspace/unregister", { workspaceId: project.id });
  assert.deepEqual(await client.request("project/list"), []);
  console.log("Installed app launch and project lifecycle passed");
} catch (error) {
  const output = await readFile(appLog, "utf8").catch(() => "");
  if (output.trim()) console.error(`Installed app output:\n${output}`);
  throw error;
} finally {
  client?.close();
  if (application.exitCode === null) {
    application.kill();
    await Promise.race([
      new Promise((resolve) => application.once("exit", resolve)),
      delay(5_000),
    ]);
  }
  await rm(temporaryDirectory, { recursive: true, force: true });
}
