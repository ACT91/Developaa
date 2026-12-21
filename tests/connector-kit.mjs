/**
 * Reusable local connector conformance kit.
 *
 * A connector author can use this module to start a temporary headless engine
 * and prove that a connector implementation (or the wire protocol directly)
 * satisfies the documented Developaa protocol 1.0 contract:
 *
 * - explicit protocol negotiation (requested version and ordered fallback);
 * - capability discovery (required flags, supported methods, rate limit);
 * - structured JSON-RPC errors with stable `kind`/`retryable` data;
 * - bounded per-connection rate limits and recovery after `retryAfterMs`;
 * - frame limits and slow/backpressured connection handling;
 * - metadata-only workspace registration, publication, reads, and removal.
 *
 * Everything runs against a local named pipe or Unix socket and a temporary
 * directory. The kit makes no network requests and never logs the runtime
 * token.
 */
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import net from "node:net";
import os from "node:os";
import path from "node:path";

export const PROTOCOL_VERSION = "1.0";
export const SUPPORTED_PROTOCOL_VERSIONS = ["1.0"];
export const MAX_FRAME_BYTES = 8 * 1024 * 1024;
export const REQUIRED_CONNECTOR_METHODS = [
  "workspace/register",
  "workspace/unregister",
  "diagnostics/publish",
  "git/publish",
  "activity/publish",
];

export const ERROR_CODES = {
  PARSE_ERROR: -32700,
  INVALID_REQUEST: -32600,
  METHOD_NOT_FOUND: -32601,
  INVALID_PARAMS: -32602,
  INTERNAL_ERROR: -32603,
  UNAUTHORIZED: -32001,
  UNSUPPORTED_VERSION: -32002,
  NOT_FOUND: -32004,
  NOT_INITIALIZED: -32005,
  RATE_LIMITED: -32006,
};

export const ERROR_KINDS = {
  PARSE_ERROR: "parse_error",
  INVALID_REQUEST: "invalid_request",
  METHOD_NOT_FOUND: "method_not_found",
  INVALID_PARAMS: "invalid_params",
  INTERNAL_ERROR: "internal_error",
  UNAUTHORIZED: "unauthorized",
  UNSUPPORTED_VERSION: "unsupported_version",
  NOT_FOUND: "not_found",
  NOT_INITIALIZED: "not_initialized",
  RATE_LIMITED: "rate_limited",
  HANDSHAKE_TIMEOUT: "handshake_timeout",
};

export const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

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

export async function connectSocket(endpoint, timeoutMs = 10_000) {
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

export class ConnectorRpcError extends Error {
  constructor(payload) {
    super(`${payload.code}: ${payload.message}`);
    this.name = "ConnectorRpcError";
    this.code = payload.code;
    this.rpcMessage = payload.message;
    this.data = payload.data;
    this.kind = payload.data?.kind;
    this.retryable = payload.data?.retryable;
    this.retryAfterMs = payload.data?.retryAfterMs;
  }
}

/**
 * Newline-delimited JSON-RPC client that preserves structured error data,
 * supports notifications, and exposes the raw close event for limit checks.
 */
export function createRawClient(socket) {
  let buffer = "";
  let nextId = 1;
  let closed = false;
  const pending = new Map();
  const notifications = new Map();
  let resolveClose;
  const closePromise = new Promise((resolve) => {
    resolveClose = resolve;
  });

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
        if (message.error) {
          continue;
        }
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
      waiter.resolve(message);
    }
  });

  socket.on("error", () => undefined);
  socket.on("close", () => {
    if (closed) {
      return;
    }
    closed = true;
    for (const waiter of pending.values()) {
      clearTimeout(waiter.timer);
      waiter.reject(new Error("IPC connection closed"));
    }
    pending.clear();
    resolveClose();
  });

  return {
    socket,
    get closed() {
      return closed;
    },
    request(method, params = {}, timeoutMs = 10_000) {
      return new Promise((resolve, reject) => {
        if (closed) {
          reject(new Error("IPC connection closed"));
          return;
        }
        const id = nextId++;
        const timer = setTimeout(() => {
          pending.delete(id);
          reject(new Error(`Timed out waiting for ${method}`));
        }, timeoutMs);
        pending.set(id, {
          timer,
          resolve: (message) => {
            if (message.error) {
              reject(new ConnectorRpcError(message.error));
            } else {
              resolve(message.result);
            }
          },
          reject,
        });
        socket.write(
          `${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`
        );
      });
    },
    notify(method, params = {}) {
      if (closed) {
        return;
      }
      socket.write(`${JSON.stringify({ jsonrpc: "2.0", method, params })}\n`);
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
    waitForClose(timeoutMs = 5_000) {
      if (closed) {
        return Promise.resolve();
      }
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
          reject(new Error("Timed out waiting for the connection to close"));
        }, timeoutMs);
        closePromise.then(() => {
          clearTimeout(timer);
          resolve();
        });
      });
    },
    writeRaw(data) {
      socket.write(data);
    },
    close() {
      if (!closed) {
        socket.destroy();
      }
    },
  };
}

export async function expectRpcError(promise, expected) {
  let caught;
  try {
    await promise;
  } catch (error) {
    caught = error;
  }
  assert.ok(caught, "expected an RPC error response");
  assert.ok(
    caught instanceof ConnectorRpcError,
    `expected ConnectorRpcError, got ${caught}`
  );
  assert.equal(
    caught.code,
    expected.code,
    `unexpected error code: ${caught.message}`
  );
  if (expected.kind !== undefined) {
    assert.equal(caught.kind, expected.kind);
  }
  if (expected.retryable !== undefined) {
    assert.equal(caught.retryable, expected.retryable);
  }
  return caught;
}

/**
 * Build and start a temporary headless engine on a private local endpoint.
 */
export async function startHeadlessEngine({
  repoRoot,
  build = true,
  tempPrefix = "developaa-conformance-",
}) {
  const tempDir = await mkdtemp(path.join(os.tmpdir(), tempPrefix));
  const dataDir = path.join(tempDir, "data");
  const projectDir = path.join(tempDir, "demo-app");
  const runtimeFile = path.join(tempDir, "runtime.json");
  const endpoint =
    process.platform === "win32"
      ? `\\\\.\\pipe\\developaa-conformance-${process.pid}-${Date.now()}`
      : path.join(tempDir, "developaa.sock");

  await mkdir(projectDir, { recursive: true });
  await writeFile(
    path.join(projectDir, "package.json"),
    JSON.stringify({ dependencies: { react: "18.0.0" } })
  );

  if (build) {
    execFileSync("cargo", ["build", "-p", "developaa-daemon", "--locked"], {
      cwd: repoRoot,
      stdio: "inherit",
    });
  }

  const binary = path.join(
    repoRoot,
    "target",
    "debug",
    process.platform === "win32" ? "developaa-daemon.exe" : "developaa-daemon"
  );
  let daemonLog = "";
  const daemon = spawn(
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

  try {
    const runtime = await waitForRuntime(runtimeFile, 30_000, () => daemonLog);
    return {
      runtime,
      runtimeFile,
      endpoint,
      projectDir,
      tempDir,
      daemon,
      logText: () => daemonLog,
      async stop() {
        if (daemon.exitCode === null) {
          daemon.kill();
          await Promise.race([
            new Promise((resolve) => daemon.once("exit", resolve)),
            delay(3_000),
          ]);
        }
        await rm(tempDir, { recursive: true, force: true });
      },
    };
  } catch (error) {
    if (daemon.exitCode === null) {
      daemon.kill();
    }
    await rm(tempDir, { recursive: true, force: true });
    throw error;
  }
}

/**
 * Wire-level conformance checks against a running engine. The engine must be
 * a protocol 1.0 Developaa headless engine or desktop IPC server and the
 * temporary `projectDir` must be an existing directory.
 */
export async function runConnectorProtocolChecks(
  engine,
  { log = console.log } = {}
) {
  const { endpoint, runtime, projectDir } = engine;
  const clientInfo = {
    name: "developaa-conformance",
    version: "0.1.0",
    kind: "cli",
  };
  const initializeParams = (overrides = {}) => ({
    token: runtime.token,
    protocolVersion: PROTOCOL_VERSION,
    supportedProtocolVersions: SUPPORTED_PROTOCOL_VERSIONS,
    client: clientInfo,
    ...overrides,
  });

  const main = createRawClient(await connectSocket(endpoint, 10_000));
  try {
    log(
      "Conformance: handshake negotiation, capability discovery, and advertised rate limit"
    );
    const initialized = await main.request(
      "initialize",
      initializeParams()
    );
    assert.equal(initialized.protocolVersion, PROTOCOL_VERSION);
    assert.equal(typeof initialized.serverVersion, "string");
    assert.ok(initialized.serverVersion.length > 0);
    assert.equal(typeof initialized.connectionId, "string");
    assert.ok(initialized.connectionId.length > 0);
    const capabilities = initialized.capabilities;
    assert.equal(capabilities.diagnostics, true);
    assert.equal(capabilities.git, true);
    assert.equal(capabilities.activity, true);
    assert.equal(capabilities.analysis, true);
    assert.equal(capabilities.liveUpdates, true);
    assert.ok(Array.isArray(capabilities.supportedMethods));
    for (const method of [...REQUIRED_CONNECTOR_METHODS, "ping"]) {
      assert.ok(
        capabilities.supportedMethods.includes(method),
        `capabilities.supportedMethods is missing ${method}`
      );
    }
    assert.ok(
      capabilities.rateLimit &&
        Number.isInteger(capabilities.rateLimit.burst) &&
        capabilities.rateLimit.burst >= 1 &&
        Number.isInteger(capabilities.rateLimit.requestsPerSecond) &&
        capabilities.rateLimit.requestsPerSecond >= 1,
      "capabilities.rateLimit must advertise positive integer limits"
    );

    log("Conformance: ordered fallback negotiation");
    {
      const fallback = createRawClient(await connectSocket(endpoint));
      try {
        const result = await fallback.request(
          "initialize",
          initializeParams({
            protocolVersion: "999.0",
            supportedProtocolVersions: ["999.0", "1.0"],
          })
        );
        assert.equal(result.protocolVersion, PROTOCOL_VERSION);
      } finally {
        fallback.close();
      }
    }

    log(
      "Conformance: unsupported protocol version is an actionable structured error"
    );
    {
      const rejected = createRawClient(await connectSocket(endpoint));
      try {
        const error = await expectRpcError(
          rejected.request(
            "initialize",
            initializeParams({
              protocolVersion: "999.0",
              supportedProtocolVersions: ["999.0"],
            })
          ),
          {
            code: ERROR_CODES.UNSUPPORTED_VERSION,
            kind: ERROR_KINDS.UNSUPPORTED_VERSION,
            retryable: false,
          }
        );
        assert.deepEqual(
          error.data.supportedVersions,
          SUPPORTED_PROTOCOL_VERSIONS
        );
        assert.equal(error.data.requestedVersion, "999.0");
        await rejected.waitForClose(5_000);
      } finally {
        rejected.close();
      }
    }

    log("Conformance: invalid runtime token is rejected without echo");
    {
      const rejected = createRawClient(await connectSocket(endpoint));
      try {
        const error = await expectRpcError(
          rejected.request(
            "initialize",
            initializeParams({ token: "incorrect-token" })
          ),
          {
            code: ERROR_CODES.UNAUTHORIZED,
            kind: ERROR_KINDS.UNAUTHORIZED,
            retryable: false,
          }
        );
        assert.ok(!error.message.includes("incorrect-token"));
        await rejected.waitForClose(5_000);
      } finally {
        rejected.close();
      }
    }

    log("Conformance: initialize must be the first request");
    {
      const rejected = createRawClient(await connectSocket(endpoint));
      try {
        await expectRpcError(rejected.request("ping"), {
          code: ERROR_CODES.NOT_INITIALIZED,
          kind: ERROR_KINDS.NOT_INITIALIZED,
          retryable: false,
        });
        await rejected.waitForClose(5_000);
      } finally {
        rejected.close();
      }
    }

    log(
      "Conformance: unknown method, invalid params, and not found errors are structured"
    );
    await expectRpcError(main.request("does/not/exist"), {
      code: ERROR_CODES.METHOD_NOT_FOUND,
      kind: ERROR_KINDS.METHOD_NOT_FOUND,
      retryable: false,
    });
    const invalidParams = await expectRpcError(main.request("project/get", {}), {
      code: ERROR_CODES.INVALID_PARAMS,
      kind: ERROR_KINDS.INVALID_PARAMS,
      retryable: false,
    });
    assert.equal(typeof invalidParams.data.details, "string");
    await expectRpcError(
      main.request("project/get", { workspaceId: "ws-does-not-exist" }),
      {
        code: ERROR_CODES.NOT_FOUND,
        kind: ERROR_KINDS.NOT_FOUND,
        retryable: false,
      }
    );

    log(
      "Conformance: register, publish diagnostics/git/activity, read, and unregister"
    );
    const projectsChanged = main.waitForNotification("projects/changed");
    const project = await main.request("workspace/register", {
      workspaceId: "legacy-conformance-id",
      path: projectDir,
      ide: { name: "Conformance Kit", version: "0.1.0" },
      language: "TypeScript",
      framework: "React",
    });
    assert.match(project.id, /^ws-[a-f0-9]{20}$/);
    assert.equal(project.name, path.basename(projectDir));
    const changed = await projectsChanged;
    assert.equal(changed.projects.length, 1);
    assert.equal(changed.projects[0].id, project.id);
    const workspaceId = project.id;

    const projectUpdated = main.waitForNotification("project/updated");
    const published = await main.request("diagnostics/publish", {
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
          file: "src/util.ts",
          severity: "warning",
          code: "eslint/prefer-const",
          source: "eslint",
          message: "Use const instead of let.",
          line: 1,
          column: 1,
        },
      ],
    });
    assert.equal(published.analysis.errors, 1);
    assert.equal(published.analysis.warnings, 1);
    assert.equal(published.analysis.totalDiagnostics, 2);
    const updated = await projectUpdated;
    assert.equal(updated.snapshot.project.id, workspaceId);
    assert.equal(updated.snapshot.diagnostics.length, 2);

    const gitSnapshot = await main.request("git/publish", {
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
    assert.equal(gitSnapshot.git.branch, "main");

    main.notify("activity/publish", {
      workspaceId,
      activity: {
        activeFile: "src/app.tsx",
        languageId: "typescriptreact",
        updatedAt: new Date().toISOString(),
      },
    });
    const fetched = await main.request("project/get", { workspaceId });
    assert.equal(fetched.diagnostics.length, 2);
    assert.equal(fetched.git.branch, "main");
    assert.equal(fetched.activity.activeFile, "src/app.tsx");
    const projects = await main.request("project/list");
    assert.equal(projects.length, 1);
    assert.equal(projects[0].id, workspaceId);

    await main.request("workspace/unregister", { workspaceId });
    assert.deepEqual(await main.request("project/list"), []);

    log(
      "Conformance: per-connection rate limit returns retryable structured errors and recovers"
    );
    {
      const limited = createRawClient(await connectSocket(endpoint));
      try {
        const init = await limited.request("initialize", initializeParams());
        const { burst, requestsPerSecond } = init.capabilities.rateLimit;
        // Keep the over-budget burst well below the 20-frame close threshold
        // while leaving enough margin that slow CI scheduling cannot refill the
        // bucket before the frames reach the engine.
        const extra = 12;
        const settled = await Promise.allSettled(
          Array.from({ length: burst + extra }, () =>
            limited.request("ping", {}, 10_000)
          )
        );
        const successes = settled.filter((item) => item.status === "fulfilled");
        const errors = settled
          .filter((item) => item.status === "rejected")
          .map((item) => item.reason);
        assert.equal(successes.length + errors.length, burst + extra);
        assert.ok(
          successes.length >= burst,
          `expected at least ${burst} successful pings, got ${successes.length}`
        );
        assert.ok(
          errors.length >= 1,
          "expected at least one rate_limited response"
        );
        let maxRetryAfterMs = 0;
        for (const error of errors) {
          assert.ok(
            error instanceof ConnectorRpcError,
            `unexpected rejection: ${error}`
          );
          assert.equal(error.code, ERROR_CODES.RATE_LIMITED);
          assert.equal(error.kind, ERROR_KINDS.RATE_LIMITED);
          assert.equal(error.retryable, true);
          assert.ok(
            Number.isInteger(error.retryAfterMs) && error.retryAfterMs >= 1,
            `expected positive integer retryAfterMs, got ${error.retryAfterMs}`
          );
          assert.equal(error.data.burst, burst);
          assert.equal(error.data.requestsPerSecond, requestsPerSecond);
          maxRetryAfterMs = Math.max(maxRetryAfterMs, error.retryAfterMs);
        }
        await delay(maxRetryAfterMs + 15);
        const pong = await limited.request("ping");
        assert.equal(pong.version, init.serverVersion);
      } finally {
        limited.close();
      }
    }

    log("Conformance: oversized frames close the connection");
    {
      const oversized = await connectSocket(endpoint, 10_000);
      const closed = new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
          oversized.destroy();
          reject(new Error("Engine did not close the oversized frame"));
        }, 10_000);
        oversized.on("error", () => undefined);
        oversized.once("close", () => {
          clearTimeout(timer);
          resolve();
        });
      });
      oversized.write(Buffer.alloc(MAX_FRAME_BYTES + 1, 0x78));
      await closed;
    }
  } finally {
    main.close();
  }
}

export function sendJson(socket, value) {
  if (!socket.destroyed) {
    socket.write(`${JSON.stringify(value)}\n`);
  }
}

export async function startFakeEngine(handler) {
  const tempDir = await mkdtemp(path.join(os.tmpdir(), "developaa-fake-"));
  const runtimeFile = path.join(tempDir, "runtime.json");
  const endpoint =
    process.platform === "win32"
      ? `\\\\.\\pipe\\developaa-fake-${process.pid}-${Date.now()}-${Math.random()
          .toString(16)
          .slice(2)}`
      : path.join(tempDir, "developaa.sock");
  const runtime = {
    endpoint,
    token: "fake-runtime-token",
    pid: process.pid,
    protocolVersion: PROTOCOL_VERSION,
    serverVersion: "0.1.0",
    startedAt: new Date().toISOString(),
  };
  await writeFile(runtimeFile, JSON.stringify(runtime));

  let connections = 0;
  const sockets = new Set();
  const handlerMessages = [];
  const server = net.createServer((socket) => {
    connections += 1;
    const connection = connections;
    sockets.add(socket);
    socket.on("error", () => undefined);
    socket.on("close", () => sockets.delete(socket));
    let buffer = "";
    socket.setEncoding("utf8");
    socket.on("data", (chunk) => {
      buffer += chunk;
      if (buffer.length > MAX_FRAME_BYTES * 2) {
        // Do not buffer unbounded client output in fault servers.
        buffer = "";
      }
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
        handlerMessages.push({ connection, message });
        handler({ socket, message, connection });
      }
    });
  });
  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(endpoint, resolve);
  });

  return {
    runtime,
    runtimeFile,
    endpoint,
    tempDir,
    received: handlerMessages,
    get connections() {
      return connections;
    },
    async close() {
      for (const socket of sockets) {
        socket.destroy();
      }
      await new Promise((resolve) => server.close(resolve));
      await rm(tempDir, { recursive: true, force: true });
    },
  };
}

export async function waitFor(predicate, timeoutMs, label) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const value = predicate();
    if (value) {
      return value;
    }
    await delay(20);
  }
  throw new Error(`Timed out waiting for ${label}`);
}

/**
 * Checks the real VS Code connector client (`extensions/vscode/out/client.js`)
 * against both the running engine and small local fault-injection servers for
 * handshake, capability, rate-limit retry, heartbeat, and reconnect behavior.
 */
export async function runVscodeConnectorChecks(
  engine,
  { log = console.log } = {}
) {
  const require = createRequire(import.meta.url);
  const { DevelopaaClient, RpcRequestError } = require(
    "../extensions/vscode/out/client.js"
  );
  assert.equal(
    typeof DevelopaaClient,
    "function",
    "Compile extensions/vscode before running the VS Code connector checks"
  );

  log(
    "VS Code connector: handshake, capability discovery, workflow, and structured errors"
  );
  {
    const statuses = [];
    const logs = [];
    const client = new DevelopaaClient(
      (line) => logs.push(line),
      (status) => statuses.push(status),
      {
        runtimeFile: () => engine.runtimeFile,
        handshakeTimeoutMs: 3_000,
        requestTimeoutMs: 5_000,
        pingIntervalMs: 60_000,
        pingTimeoutMs: 2_000,
        retryBaseMs: 100,
        retryMaxMs: 400,
      }
    );
    try {
      client.start();
      await waitFor(
        () => statuses.find((status) => status.state === "connected"),
        5_000,
        "VS Code client connection"
      );
      assert.equal(client.negotiatedProtocol, PROTOCOL_VERSION);
      assert.equal(client.connectedServerVersion, engine.runtime.serverVersion);
      assert.ok(client.connectionId && client.connectionId.length > 0);
      const capabilities = client.serverCapabilities;
      assert.equal(capabilities.diagnostics, true);
      assert.equal(capabilities.git, true);
      assert.equal(capabilities.activity, true);
      for (const method of REQUIRED_CONNECTOR_METHODS) {
        assert.ok(capabilities.supportedMethods.includes(method));
      }
      assert.ok(
        capabilities.rateLimit && capabilities.rateLimit.burst >= 1
      );

      assert.ok(
        logs.some((line) =>
          line.includes("Handshake complete (protocol 1.0, server")
        )
      );
      const pong = await client.request("ping");
      assert.equal(pong.version, engine.runtime.serverVersion);

      const project = await client.request("workspace/register", {
        workspaceId: "legacy-vscode-conformance",
        path: engine.projectDir,
        ide: { name: "VS Code Conformance", version: "0.1.0" },
        language: "TypeScript",
        framework: "React",
      });
      assert.match(project.id, /^ws-[a-f0-9]{20}$/);
      const snapshot = await client.request("diagnostics/publish", {
        workspaceId: project.id,
        diagnostics: [
          {
            file: "src/index.ts",
            severity: "error",
            code: "TS1005",
            source: "typescript",
            message: "Expected ';'.",
            line: 1,
            column: 1,
          },
        ],
      });
      assert.equal(snapshot.analysis.errors, 1);
      const fetched = await client.request("project/get", {
        workspaceId: project.id,
      });
      assert.equal(fetched.diagnostics.length, 1);

      let structured;
      try {
        await client.request("project/get", { workspaceId: "ws-missing" });
      } catch (error) {
        structured = error;
      }
      assert.ok(structured instanceof RpcRequestError);
      assert.equal(structured.code, ERROR_CODES.NOT_FOUND);
      assert.equal(structured.kind, ERROR_KINDS.NOT_FOUND);
      assert.equal(structured.retryable, false);

      let unsupported;
      try {
        await client.request("desktop/source/read", {});
      } catch (error) {
        unsupported = error;
      }
      assert.ok(unsupported instanceof Error);
      assert.match(
        unsupported.message,
        /does not support method: desktop\/source\/read/
      );

      await client.request("workspace/unregister", {
        workspaceId: project.id,
      });
      assert.deepEqual(await client.request("project/list"), []);
    } finally {
      client.stop();
    }
    assert.ok(statuses.some((status) => status.state === "disabled"));
  }

  log(
    "VS Code connector: rate-limited requests retry with bounded backoff"
  );
  {
    let pings = 0;
    const fake = await startFakeEngine(({ socket, message }) => {
      if (message.method === "initialize") {
        sendJson(socket, {
          jsonrpc: "2.0",
          id: message.id,
          result: {
            protocolVersion: PROTOCOL_VERSION,
            serverVersion: "0.1.0",
            connectionId: "fake-rate-limit-connection",
            capabilities: {
              diagnostics: true,
              git: true,
              activity: true,
              analysis: true,
              liveUpdates: true,
              supportedMethods: [...REQUIRED_CONNECTOR_METHODS, "ping"],
              rateLimit: { burst: 80, requestsPerSecond: 40 },
            },
          },
        });
        return;
      }
      if (message.method === "ping") {
        pings += 1;
        if (pings === 1) {
          sendJson(socket, {
            jsonrpc: "2.0",
            id: message.id,
            error: {
              code: ERROR_CODES.RATE_LIMITED,
              message: "rate limit exceeded",
              data: {
                kind: ERROR_KINDS.RATE_LIMITED,
                retryable: true,
                retryAfterMs: 25,
                burst: 80,
                requestsPerSecond: 40,
              },
            },
          });
          return;
        }
        sendJson(socket, {
          jsonrpc: "2.0",
          id: message.id,
          result: { version: "0.1.0", uptime_seconds: 1 },
        });
      }
    });
    const logs = [];
    const statuses = [];
    const client = new DevelopaaClient(
      (line) => logs.push(line),
      (status) => statuses.push(status),
      {
        runtimeFile: () => fake.runtimeFile,
        handshakeTimeoutMs: 1_000,
        requestTimeoutMs: 2_000,
        pingIntervalMs: 60_000,
        pingTimeoutMs: 1_000,
        retryBaseMs: 60,
        retryMaxMs: 120,
      }
    );
    try {
      client.start();
      await waitFor(
        () => statuses.find((status) => status.state === "connected"),
        3_000,
        "VS Code client connection for rate-limit retry"
      );
      const pong = await client.request("ping");
      assert.equal(pong.version, "0.1.0");
      assert.equal(pings, 2);
      assert.ok(
        logs.some((line) =>
          line.includes(
            "Rate limited on ping; retrying in 25 ms (retry 1/2)"
          )
        ),
        `expected a visible rate-limit retry log, got:\n${logs.join("\n")}`
      );
    } finally {
      client.stop();
      await fake.close();
    }
  }

  log("VS Code connector: rate-limit retries stop after two retries");
  {
    let pings = 0;
    const fake = await startFakeEngine(({ socket, message }) => {
      if (message.method === "initialize") {
        sendJson(socket, {
          jsonrpc: "2.0",
          id: message.id,
          result: {
            protocolVersion: PROTOCOL_VERSION,
            serverVersion: "0.1.0",
            connectionId: "fake-rate-limit-cap-connection",
            capabilities: {
              diagnostics: true,
              git: true,
              activity: true,
              analysis: true,
              liveUpdates: true,
              supportedMethods: [...REQUIRED_CONNECTOR_METHODS, "ping"],
              rateLimit: { burst: 80, requestsPerSecond: 40 },
            },
          },
        });
        return;
      }
      if (message.method === "ping") {
        pings += 1;
        sendJson(socket, {
          jsonrpc: "2.0",
          id: message.id,
          error: {
            code: ERROR_CODES.RATE_LIMITED,
            message: "rate limit exceeded",
            data: {
              kind: ERROR_KINDS.RATE_LIMITED,
              retryable: true,
              retryAfterMs: 5,
              burst: 80,
              requestsPerSecond: 40,
            },
          },
        });
      }
    });
    const logs = [];
    const statuses = [];
    const client = new DevelopaaClient(
      (line) => logs.push(line),
      (status) => statuses.push(status),
      {
        runtimeFile: () => fake.runtimeFile,
        handshakeTimeoutMs: 1_000,
        requestTimeoutMs: 2_000,
        pingIntervalMs: 60_000,
        pingTimeoutMs: 1_000,
        retryBaseMs: 60,
        retryMaxMs: 120,
      }
    );
    try {
      client.start();
      await waitFor(
        () => statuses.find((status) => status.state === "connected"),
        3_000,
        "VS Code client connection for rate-limit retry cap"
      );
      let caught;
      try {
        await client.request("ping");
      } catch (error) {
        caught = error;
      }
      assert.ok(caught instanceof RpcRequestError);
      assert.equal(caught.code, ERROR_CODES.RATE_LIMITED);
      assert.equal(caught.kind, ERROR_KINDS.RATE_LIMITED);
      assert.equal(caught.retryable, true);
      assert.equal(caught.retryAfterMs, 5);
      assert.equal(pings, 3);
      assert.equal(
        logs.filter((line) => line.includes("Rate limited on ping")).length,
        2
      );
      assert.ok(
        logs.some((line) => line.includes("(retry 2/2)")),
        "expected the second bounded retry to be logged"
      );
      assert.equal(client.isConnected, true);
    } finally {
      client.stop();
      await fake.close();
    }
  }

  log(
    "VS Code connector: version mismatch is actionable and reconnect is scheduled"
  );
  {
    const fake = await startFakeEngine(({ socket, message }) => {
      if (message.method === "initialize") {
        sendJson(socket, {
          jsonrpc: "2.0",
          id: message.id,
          error: {
            code: ERROR_CODES.UNSUPPORTED_VERSION,
            message: "protocol version mismatch",
            data: {
              kind: ERROR_KINDS.UNSUPPORTED_VERSION,
              retryable: false,
              supportedVersions: ["2.0"],
              requestedVersion: PROTOCOL_VERSION,
            },
          },
        });
      }
    });
    const statuses = [];
    const client = new DevelopaaClient(
      () => undefined,
      (status) => statuses.push(status),
      {
        runtimeFile: () => fake.runtimeFile,
        handshakeTimeoutMs: 1_000,
        pingIntervalMs: 60_000,
        pingTimeoutMs: 1_000,
        retryBaseMs: 60,
        retryMaxMs: 120,
      }
    );
    try {
      client.start();
      const errorStatus = await waitFor(
        () => statuses.find((status) => status.state === "error"),
        3_000,
        "actionable handshake error"
      );
      assert.match(errorStatus.detail, /incompatible protocol version/);
      assert.match(errorStatus.detail, /engine supports 2\.0/);
      assert.match(errorStatus.detail, /connector supports 1\.0/);
      assert.equal(client.isConnected, false);
      await waitFor(
        () => fake.connections >= 2,
        2_000,
        "reconnect after handshake rejection"
      );
    } finally {
      client.stop();
      await fake.close();
    }
  }

  log(
    "VS Code connector: handshake timeout closes the socket and reconnects"
  );
  {
    const fake = await startFakeEngine(() => undefined);
    const statuses = [];
    const logs = [];
    const client = new DevelopaaClient(
      (line) => logs.push(line),
      (status) => statuses.push(status),
      {
        runtimeFile: () => fake.runtimeFile,
        handshakeTimeoutMs: 120,
        pingIntervalMs: 60_000,
        pingTimeoutMs: 1_000,
        retryBaseMs: 50,
        retryMaxMs: 100,
      }
    );
    try {
      client.start();
      await waitFor(
        () =>
          statuses.find(
            (status) =>
              status.state === "error" && /Handshake timed out/.test(status.detail)
          ),
        3_000,
        "handshake timeout status"
      );
      await waitFor(
        () => fake.connections >= 2,
        2_000,
        "reconnect after handshake timeout"
      );
      assert.ok(logs.includes("Developaa handshake timed out"));
    } finally {
      client.stop();
      await fake.close();
    }
  }

  log(
    "VS Code connector: missing required capabilities are rejected with a clear message"
  );
  {
    const fake = await startFakeEngine(({ socket, message }) => {
      if (message.method === "initialize") {
        sendJson(socket, {
          jsonrpc: "2.0",
          id: message.id,
          result: {
            protocolVersion: PROTOCOL_VERSION,
            serverVersion: "0.1.0",
            connectionId: "fake-connection",
            capabilities: {
              diagnostics: true,
              git: false,
              activity: true,
              analysis: false,
              liveUpdates: true,
              supportedMethods: [],
            },
          },
        });
      }
    });
    const statuses = [];
    const client = new DevelopaaClient(
      () => undefined,
      (status) => statuses.push(status),
      {
        runtimeFile: () => fake.runtimeFile,
        handshakeTimeoutMs: 1_000,
        pingIntervalMs: 60_000,
        pingTimeoutMs: 1_000,
        retryBaseMs: 60,
        retryMaxMs: 120,
      }
    );
    try {
      client.start();
      const errorStatus = await waitFor(
        () => statuses.find((status) => status.state === "error"),
        3_000,
        "capability rejection"
      );
      assert.match(
        errorStatus.detail,
        /does not advertise required capabilities: git/
      );
      assert.equal(client.isConnected, false);
    } finally {
      client.stop();
      await fake.close();
    }
  }

  log("VS Code connector: heartbeat timeout reconnects");
  {
    const fake = await startFakeEngine(({ socket, message }) => {
      if (message.method === "initialize") {
        sendJson(socket, {
          jsonrpc: "2.0",
          id: message.id,
          result: {
            protocolVersion: PROTOCOL_VERSION,
            serverVersion: "0.1.0",
            connectionId: "fake-heartbeat-connection",
            capabilities: {
              diagnostics: true,
              git: true,
              activity: true,
              analysis: true,
              liveUpdates: true,
              supportedMethods: [...REQUIRED_CONNECTOR_METHODS, "ping"],
              rateLimit: { burst: 80, requestsPerSecond: 40 },
            },
          },
        });
      }
      // Ping requests are intentionally ignored to simulate a stalled engine.
    });
    const statuses = [];
    const client = new DevelopaaClient(
      () => undefined,
      (status) => statuses.push(status),
      {
        runtimeFile: () => fake.runtimeFile,
        handshakeTimeoutMs: 1_000,
        pingIntervalMs: 70,
        pingTimeoutMs: 70,
        retryBaseMs: 50,
        retryMaxMs: 100,
      }
    );
    try {
      client.start();
      await waitFor(
        () =>
          statuses.some(
            (status) =>
              status.state === "waiting" &&
              /Heartbeat failed/.test(status.detail)
          ),
        3_000,
        "heartbeat failure status"
      );
      await waitFor(
        () => fake.connections >= 2,
        2_000,
        "reconnect after heartbeat failure"
      );
    } finally {
      client.stop();
      await fake.close();
    }
  }
}
