/**
 * Neovim connector conformance checks.
 *
 * Runs the real Lua connector (`extensions/neovim`) in headless Neovim against
 * the temporary headless engine and local fault-injection servers. Exercises
 * metadata collectors, workspace ID parity, protocol handshake, capability
 * validation, structured errors, rate-limit retries, frame limits, heartbeat
 * reconnects, service publication, and clean deactivation.
 */
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

import {
  ERROR_CODES,
  ERROR_KINDS,
  MAX_FRAME_BYTES,
  PROTOCOL_VERSION,
  REQUIRED_CONNECTOR_METHODS,
  delay,
  sendJson,
  startFakeEngine,
  waitFor,
} from "./connector-kit.mjs";

const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  ".."
);
const extensionRoot = path.join(repoRoot, "extensions", "neovim");
const testsRoot = path.join(extensionRoot, "tests");

function displayPath(value) {
  let result = value;
  if (process.platform === "win32") {
    const unc = result.match(/^\\\\\?\\UNC\\(.*)$/);
    if (unc) {
      result = `\\\\${unc[1]}`;
    } else {
      const plain = result.match(/^\\\\\?\\(.*)$/);
      if (plain) {
        result = plain[1];
      }
    }
    result = result.replace(/\//g, "\\");
    while (result.length > 3 && result.endsWith("\\")) {
      result = result.slice(0, -1);
    }
  } else {
    while (result.length > 1 && result.endsWith("/")) {
      result = result.slice(0, -1);
    }
  }
  return result;
}

function workspaceIdFor(value) {
  const normalized = displayPath(value);
  const key = process.platform === "win32" ? normalized.toLowerCase() : normalized;
  return `ws-${createHash("sha1").update(key, "utf8").digest("hex").slice(0, 20)}`;
}

function failWithProcess(label, result, extra = "") {
  const output = [
    `${label} failed with exit code ${result.status ?? "unknown"}`,
    result.error ? `spawn error: ${result.error.message}` : undefined,
    result.stdout ? `stdout:\n${result.stdout}` : undefined,
    result.stderr ? `stderr:\n${result.stderr}` : undefined,
    extra || undefined,
  ]
    .filter(Boolean)
    .join("\n");
  throw new Error(output);
}

function initializeResult(overrides = {}) {
  const capabilities = {
    diagnostics: true,
    git: true,
    activity: true,
    analysis: true,
    liveUpdates: true,
    supportedMethods: [...REQUIRED_CONNECTOR_METHODS, "ping"],
    rateLimit: { burst: 80, requestsPerSecond: 40 },
    ...(overrides.capabilities ?? {}),
  };
  return {
    protocolVersion: PROTOCOL_VERSION,
    serverVersion: "0.1.0",
    connectionId: "fake-neovim-connection",
    capabilities,
  };
}

export async function runNeovimConnectorChecks(
  engine,
  { log = console.log, nvim } = {}
) {
  const nvimBinary = nvim || process.env.DEVELOPAA_NVIM || "nvim";
  const version = spawnSync(nvimBinary, ["--version"], {
    encoding: "utf8",
    windowsHide: true,
  });
  if (version.error || version.status !== 0) {
    throw new Error(
      `Neovim 0.10+ is required to run the Neovim connector checks. Set DEVELOPAA_NVIM or put nvim on PATH. ${
        version.error?.message ?? version.stderr ?? ""
      }`
    );
  }
  log(
    `Neovim connector: ${version.stdout.split(/\r?\n/)[0] ?? "Neovim"}`
  );

  function runNeovim(scriptName, args = [], env = {}, timeout = 20_000) {
    return new Promise((resolve) => {
      const child = spawn(
        nvimBinary,
        [
          "--headless",
          "-u",
          "NONE",
          "-l",
          path.join(testsRoot, scriptName),
          ...args,
        ],
        {
          cwd: repoRoot,
          env: { ...process.env, ...env },
          windowsHide: true,
        }
      );
      let stdout = "";
      let stderr = "";
      let settled = false;
      const finish = (result) => {
        if (settled) {
          return;
        }
        settled = true;
        clearTimeout(timer);
        resolve({ stdout, stderr, ...result });
      };
      child.stdout.setEncoding("utf8");
      child.stderr.setEncoding("utf8");
      child.stdout.on("data", (chunk) => {
        stdout += chunk;
      });
      child.stderr.on("data", (chunk) => {
        stderr += chunk;
      });
      child.on("error", (error) => {
        finish({ status: null, error });
      });
      child.on("close", (code, signal) => {
        finish({ status: code, signal });
      });
      const timer = setTimeout(() => {
        child.kill();
        finish({
          status: null,
          error: new Error(`Timed out after ${timeout} ms`),
        });
      }, timeout);
    });
  }

  log("Neovim connector: collector metadata, workspace ID parity, and caps");
  {
    const tempDir = await mkdtemp(
      path.join(os.tmpdir(), "developaa-neovim-collectors-")
    );
    try {
      const projectDir = path.join(tempDir, "demo-app");
      await mkdir(path.join(projectDir, "src"), { recursive: true });
      await writeFile(
        path.join(projectDir, "package.json"),
        JSON.stringify({
          dependencies: { react: "18.0.0" },
          devDependencies: { typescript: "5.4.5" },
        })
      );
      await writeFile(
        path.join(projectDir, "src", "app.ts"),
        "const value = 1;\n"
      );
      const outsideFile = path.join(tempDir, "outside.ts");
      await writeFile(outsideFile, "const outside = 1;\n");
      const expectedWorkspaceId = workspaceIdFor(projectDir);
      const result = await runNeovim("collectors.lua", [], {
        DEVELOPAA_TEST_ROOT: projectDir,
        DEVELOPAA_EXPECTED_WSID: expectedWorkspaceId,
        DEVELOPAA_OUTSIDE_FILE: outsideFile,
      });
      if (result.status !== 0) {
        failWithProcess("Neovim collectors test", result);
      }
    } finally {
      await rm(tempDir, { recursive: true, force: true });
    }
  }

  log(
    "Neovim connector: handshake, capability discovery, workflow, and structured errors"
  );
  {
    const result = await runNeovim("client_engine.lua", [
      engine.runtimeFile,
      engine.projectDir,
      engine.runtime.serverVersion,
    ]);
    if (result.status !== 0) {
      failWithProcess("Neovim engine conformance test", result);
    }
  }

  log("Neovim connector: service registration, metadata-only publication, and deactivation");
  {
    const expectedWorkspaceId = workspaceIdFor(engine.projectDir);
    const fake = await startFakeEngine(({ socket, message }) => {
      if (message.method === "initialize") {
        sendJson(socket, {
          jsonrpc: "2.0",
          id: message.id,
          result: initializeResult(),
        });
        return;
      }
      if (message.method === "ping") {
        sendJson(socket, {
          jsonrpc: "2.0",
          id: message.id,
          result: { version: "0.1.0", uptime_seconds: 1 },
        });
        return;
      }
      if (message.id !== undefined && message.id !== null) {
        let result = {};
        if (message.method === "workspace/register") {
          result = {
            id: message.params?.workspaceId ?? expectedWorkspaceId,
            name: path.basename(message.params?.path ?? "demo-app"),
            path: message.params?.path,
            language: message.params?.language,
            framework: message.params?.framework,
          };
        }
        sendJson(socket, { jsonrpc: "2.0", id: message.id, result });
      }
    });
    try {
      const projectDir = path.join(fake.tempDir, "demo-app");
      await mkdir(path.join(projectDir, "src"), { recursive: true });
      await writeFile(
        path.join(projectDir, "package.json"),
        JSON.stringify({
          dependencies: { react: "18.0.0" },
          devDependencies: { typescript: "5.4.5" },
        })
      );
      await writeFile(
        path.join(projectDir, "src", "app.ts"),
        "const secretSourceContents = 'never-transmit-this';\n"
      );
      const expectedId = workspaceIdFor(projectDir);
      const resultFile = path.join(fake.tempDir, "service-result.json");
      const result = await runNeovim(
        "service.lua",
        [fake.runtimeFile, projectDir, resultFile, expectedId],
        {},
        15_000
      );
      if (result.status !== 0) {
        failWithProcess("Neovim service test", result);
      }
      const outcome = JSON.parse(await readFile(resultFile, "utf8"));
      assert.equal(outcome.ok, true);
      assert.equal(outcome.connected.connected, true);
      assert.equal(outcome.connected.workspace.id, expectedId);
      assert.equal(outcome.stopped.state, "disabled");
      assert.equal(outcome.stopped.connected, false);
      const serializedOutcome = JSON.stringify(outcome);
      assert.ok(
        !serializedOutcome.includes(fake.runtime.token),
        "runtime token must not appear in service status or logs"
      );

      const messages = fake.received.map((item) => item.message);
      const initialize = messages.find((item) => item.method === "initialize");
      assert.ok(initialize, "initialize was sent");
      assert.equal(initialize.params.protocolVersion, PROTOCOL_VERSION);
      assert.deepEqual(initialize.params.supportedProtocolVersions, [
        PROTOCOL_VERSION,
      ]);
      assert.equal(initialize.params.client.name, "Neovim");
      assert.equal(initialize.params.client.kind, "ide");

      const register = messages.find(
        (item) => item.method === "workspace/register"
      );
      assert.ok(register, "workspace/register was sent");
      assert.equal(register.params.workspaceId, expectedId);
      assert.equal(register.params.path, displayPath(projectDir));
      assert.equal(register.params.language, "TypeScript");
      assert.equal(register.params.framework, "React");
      assert.equal(register.params.ide.name, "Neovim");

      const diagnostics = messages.find(
        (item) => item.method === "diagnostics/publish"
      );
      assert.ok(diagnostics, "diagnostics/publish was sent");
      assert.equal(diagnostics.params.workspaceId, expectedId);
      assert.equal(diagnostics.params.diagnostics.length, 1);
      assert.equal(diagnostics.params.diagnostics[0].file, "src/app.ts");
      assert.equal(diagnostics.params.diagnostics[0].severity, "error");
      assert.equal(diagnostics.params.diagnostics[0].message, "Type mismatch in service test");
      assert.equal(diagnostics.params.diagnostics[0].line, 1);
      assert.equal(diagnostics.params.diagnostics[0].column, 1);
      assert.equal(diagnostics.params.diagnostics[0].code, "TS2322");
      assert.equal(diagnostics.params.diagnostics[0].source, "typescript");

      const git = messages.find((item) => item.method === "git/publish");
      assert.ok(git, "git/publish was sent");
      assert.equal(git.params.workspaceId, expectedId);
      assert.equal(git.params.status.isRepository, false);
      assert.deepEqual(git.params.status.changedFiles, []);
      assert.equal(typeof git.params.status.collectedAt, "string");

      const activity = messages.find(
        (item) => item.method === "activity/publish"
      );
      assert.ok(activity, "activity/publish was sent");
      assert.equal(activity.params.workspaceId, expectedId);
      assert.equal(activity.params.activity.activeFile, "src/app.ts");
      assert.equal(activity.params.activity.languageId, "typescript");
      assert.equal(typeof activity.params.activity.updatedAt, "string");

      const serializedMessages = JSON.stringify(messages);
      assert.ok(
        !serializedMessages.includes("secretSourceContents") &&
          !serializedMessages.includes("never-transmit-this"),
        "source contents must never be sent"
      );
      await waitFor(
        () => fake.connections === 1,
        500,
        "single connection before deactivation"
      );
      await delay(200);
      assert.equal(fake.connections, 1, "stopped connector must not reconnect");
    } finally {
      await fake.close();
    }
  }

  log("Neovim connector: rate-limited requests retry with bounded backoff");
  {
    let pings = 0;
    const fake = await startFakeEngine(({ socket, message }) => {
      if (message.method === "initialize") {
        sendJson(socket, {
          jsonrpc: "2.0",
          id: message.id,
          result: initializeResult(),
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
    try {
      const resultFile = path.join(path.dirname(fake.runtimeFile), "fault.json");
      const result = await runNeovim("client_fault.lua", [
        "rate_limit_retry",
        fake.runtimeFile,
        resultFile,
      ]);
      if (result.status !== 0) {
        failWithProcess("Neovim rate-limit retry test", result);
      }
      const outcome = JSON.parse(await readFile(resultFile, "utf8"));
      assert.equal(pings, 2);
      assert.ok(
        outcome.logs.some((line) =>
          line.includes("Rate limited on ping; retrying in 25 ms (retry 1/2)")
        )
      );
    } finally {
      await fake.close();
    }
  }

  log("Neovim connector: rate-limit retries stop after two retries");
  {
    let pings = 0;
    const fake = await startFakeEngine(({ socket, message }) => {
      if (message.method === "initialize") {
        sendJson(socket, {
          jsonrpc: "2.0",
          id: message.id,
          result: initializeResult(),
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
    try {
      const resultFile = path.join(path.dirname(fake.runtimeFile), "fault.json");
      const result = await runNeovim("client_fault.lua", [
        "rate_limit_cap",
        fake.runtimeFile,
        resultFile,
      ]);
      if (result.status !== 0) {
        failWithProcess("Neovim rate-limit cap test", result);
      }
      const outcome = JSON.parse(await readFile(resultFile, "utf8"));
      assert.equal(pings, 3);
      assert.equal(
        outcome.logs.filter((line) => line.includes("Rate limited on ping")).length,
        2
      );
      assert.ok(outcome.logs.some((line) => line.includes("(retry 2/2)")));
    } finally {
      await fake.close();
    }
  }

  log("Neovim connector: version mismatch is actionable and reconnects");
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
    try {
      const resultFile = path.join(path.dirname(fake.runtimeFile), "fault.json");
      const result = await runNeovim("client_fault.lua", [
        "version_mismatch",
        fake.runtimeFile,
        resultFile,
      ]);
      if (result.status !== 0) {
        failWithProcess("Neovim version mismatch test", result);
      }
      const outcome = JSON.parse(await readFile(resultFile, "utf8"));
      assert.ok(outcome.detail.includes("incompatible protocol version"));
      assert.ok(outcome.detail.includes("engine supports 2.0"));
      assert.ok(outcome.detail.includes("connector supports 1.0"));
      await waitFor(
        () => fake.connections >= 2,
        1_000,
        "reconnect after version rejection"
      );
    } finally {
      await fake.close();
    }
  }

  log("Neovim connector: handshake timeout closes the socket and reconnects");
  {
    const fake = await startFakeEngine(() => undefined);
    try {
      const resultFile = path.join(path.dirname(fake.runtimeFile), "fault.json");
      const result = await runNeovim("client_fault.lua", [
        "handshake_timeout",
        fake.runtimeFile,
        resultFile,
      ]);
      if (result.status !== 0) {
        failWithProcess("Neovim handshake timeout test", result);
      }
      const outcome = JSON.parse(await readFile(resultFile, "utf8"));
      assert.equal(outcome.detail, "Handshake timed out");
      assert.ok(outcome.logs.includes("Developaa handshake timed out"));
      await waitFor(
        () => fake.connections >= 2,
        1_000,
        "reconnect after handshake timeout"
      );
    } finally {
      await fake.close();
    }
  }

  log("Neovim connector: missing capabilities are rejected clearly");
  {
    const fake = await startFakeEngine(({ socket, message }) => {
      if (message.method === "initialize") {
        sendJson(socket, {
          jsonrpc: "2.0",
          id: message.id,
          result: initializeResult({
            capabilities: { git: false, supportedMethods: [] },
          }),
        });
      }
    });
    try {
      const resultFile = path.join(path.dirname(fake.runtimeFile), "fault.json");
      const result = await runNeovim("client_fault.lua", [
        "capabilities_missing",
        fake.runtimeFile,
        resultFile,
      ]);
      if (result.status !== 0) {
        failWithProcess("Neovim capability rejection test", result);
      }
      const outcome = JSON.parse(await readFile(resultFile, "utf8"));
      assert.ok(
        outcome.detail.includes("does not advertise required capabilities: git")
      );
    } finally {
      await fake.close();
    }
  }

  log("Neovim connector: heartbeat timeout reconnects");
  {
    const fake = await startFakeEngine(({ socket, message }) => {
      if (message.method === "initialize") {
        sendJson(socket, {
          jsonrpc: "2.0",
          id: message.id,
          result: initializeResult(),
        });
      }
    });
    try {
      const resultFile = path.join(path.dirname(fake.runtimeFile), "fault.json");
      const result = await runNeovim("client_fault.lua", [
        "heartbeat_timeout",
        fake.runtimeFile,
        resultFile,
      ]);
      if (result.status !== 0) {
        failWithProcess("Neovim heartbeat timeout test", result);
      }
      const outcome = JSON.parse(await readFile(resultFile, "utf8"));
      assert.ok(outcome.detail.includes("Heartbeat failed"));
      await waitFor(
        () => fake.connections >= 2,
        1_000,
        "reconnect after heartbeat failure"
      );
    } finally {
      await fake.close();
    }
  }

  log("Neovim connector: outgoing frames over 8 MiB are rejected");
  {
    const fake = await startFakeEngine(({ socket, message }) => {
      if (message.method === "initialize") {
        sendJson(socket, {
          jsonrpc: "2.0",
          id: message.id,
          result: initializeResult(),
        });
      }
    });
    try {
      const resultFile = path.join(path.dirname(fake.runtimeFile), "fault.json");
      const result = await runNeovim("client_fault.lua", [
        "oversized_outgoing",
        fake.runtimeFile,
        resultFile,
      ]);
      if (result.status !== 0) {
        failWithProcess("Neovim oversized outgoing test", result);
      }
      const outcome = JSON.parse(await readFile(resultFile, "utf8"));
      assert.ok(
        outcome.detail.includes("Outgoing frame exceeded the frame limit")
      );
    } finally {
      await fake.close();
    }
  }

  log("Neovim connector: incoming frames over 8 MiB close the connection");
  {
    const fake = await startFakeEngine(({ socket, message }) => {
      if (message.method === "initialize") {
        sendJson(socket, {
          jsonrpc: "2.0",
          id: message.id,
          result: initializeResult(),
        });
        socket.write("x".repeat(MAX_FRAME_BYTES + 8));
      }
    });
    try {
      const resultFile = path.join(path.dirname(fake.runtimeFile), "fault.json");
      const result = await runNeovim("client_fault.lua", [
        "oversized_inbound",
        fake.runtimeFile,
        resultFile,
      ]);
      if (result.status !== 0) {
        failWithProcess("Neovim oversized inbound test", result);
      }
      const outcome = JSON.parse(await readFile(resultFile, "utf8"));
      assert.ok(outcome.detail.includes("Server frame exceeded the frame limit"));
    } finally {
      await fake.close();
    }
  }

  log("Neovim connector: deactivation leaves no timers or reconnect loop");
  {
    const fake = await startFakeEngine(({ socket, message }) => {
      if (message.method === "initialize") {
        sendJson(socket, {
          jsonrpc: "2.0",
          id: message.id,
          result: initializeResult(),
        });
      }
    });
    try {
      const resultFile = path.join(path.dirname(fake.runtimeFile), "fault.json");
      const result = await runNeovim("client_fault.lua", [
        "deactivation",
        fake.runtimeFile,
        resultFile,
      ]);
      if (result.status !== 0) {
        failWithProcess("Neovim deactivation test", result);
      }
      const outcome = JSON.parse(await readFile(resultFile, "utf8"));
      assert.ok(outcome.statuses.some((status) => status.state === "disabled"));
      await delay(150);
      assert.equal(fake.connections, 1, "stopped client must not reconnect");
    } finally {
      await fake.close();
    }
  }
}
