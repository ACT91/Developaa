/**
 * Browser UI smoke test for connector installation and status surfaces.
 *
 * Serves the built desktop frontend, injects a mocked Tauri IPC bridge, and
 * drives the real React UI in a headless Chromium-based browser. Covers:
 * - onboarding not-installed -> install -> installed transition
 * - installed editor, live connection, workspace metadata, and project view
 * - failed install shown honestly without flipping to installed
 * - stale coverage shown with reconnect actions in Extensions and Project view
 * - no supported editor CLI: manual VSIX path and reveal/open actions
 * - missing bundled VSIX: honest missing-package state with disabled actions
 *
 * Run `npm run build` in apps/desktop first, then `node tests/connector-ui-smoke.mjs`.
 */
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  ".."
);
const distDirectory = path.join(repoRoot, "apps", "desktop", "dist");
const indexFile = path.join(distDirectory, "index.html");

const NOW = "2026-12-27T12:00:00.000Z";
const ROOT_PATH = "C:\\work\\demo-project";
const CLI_PATH =
  "C:\\Users\\Test\\AppData\\Local\\Programs\\Microsoft VS Code\\bin\\code.cmd";
const BUNDLED_FOLDER = "C:\\Program Files\\Developaa\\connector";
const BUNDLED_VSIX = `${BUNDLED_FOLDER}\\developaa-vscode-0.1.0.vsix`;
const RECONNECT_MESSAGE =
  "Opened C:\\work\\demo-project in Visual Studio Code. Diagnostics refresh when the Developaa extension connects and publishes.";
const INSTALL_MESSAGE =
  "Installed Developaa 0.1.0 in Visual Studio Code. Open a project in Visual Studio Code to publish diagnostics.";
const INSTALL_ERROR =
  "Visual Studio Code could not install the Developaa extension (exit 7): simulated install failure";

const BUNDLED_AVAILABLE = {
  available: true,
  path: BUNDLED_VSIX,
  folder: BUNDLED_FOLDER,
  fileName: "developaa-vscode-0.1.0.vsix",
  version: "0.1.0",
  extensionId: "developaa.developaa-vscode",
};
const BUNDLED_MISSING = {
  available: false,
  path: null,
  folder: null,
  fileName: null,
  version: null,
  extensionId: null,
};
const EDITOR_INSTALLED = {
  id: "vscode",
  name: "Visual Studio Code",
  cli: CLI_PATH,
  installed: true,
  installedVersion: "0.1.0",
  probeError: null,
};
const EDITOR_NOT_INSTALLED = {
  ...EDITOR_INSTALLED,
  installed: false,
  installedVersion: null,
};
const LIVE_CONNECTION = {
  clientName: "Visual Studio Code",
  extensionVersion: "0.1.0",
};

function connectorStatus(bundled, editors, liveConnections = []) {
  return { bundled, editors, liveConnections };
}

const CONNECTED_COVERAGE = {
  state: "connected",
  lastPublishedAt: "2026-12-27T11:45:00.000Z",
  source: "Visual Studio Code",
  extensionVersion: "0.1.0",
};
const STALE_COVERAGE = {
  state: "stale",
  lastPublishedAt: "2026-12-26T09:15:00.000Z",
  source: "Visual Studio Code",
  extensionVersion: "0.1.0",
};
const NOT_COLLECTED_COVERAGE = { state: "not_collected" };

function analysis(healthScore) {
  return {
    totalDiagnostics: 0,
    errors: 0,
    warnings: 0,
    information: 0,
    hints: 0,
    affectedFiles: 0,
    ...(healthScore === undefined ? {} : { healthScore }),
    topFiles: [],
    topRules: [],
    generatedAt: NOW,
  };
}

const PROJECT_INFO = {
  id: "workspace-1",
  name: "demo-project",
  rootPath: ROOT_PATH,
  language: "TypeScript",
  framework: "Vite",
  ide: { name: "Visual Studio Code", version: "1.96.0" },
  available: true,
  registeredAt: NOW,
  lastSeenAt: NOW,
};
const ACTIVITY = {
  activeFile: "src/App.tsx",
  languageId: "typescript",
  updatedAt: NOW,
};

function projectSummary(coverage, healthScore) {
  return {
    ...PROJECT_INFO,
    analysis: analysis(healthScore),
    diagnosticCoverage: coverage,
    activity: ACTIVITY,
    lastSeenAt: NOW,
    updatedAt: NOW,
  };
}

function projectSnapshot(coverage, healthScore) {
  return {
    project: PROJECT_INFO,
    diagnostics: [],
    activity: ACTIVITY,
    analysis: analysis(healthScore),
    diagnosticCoverage: coverage,
    updatedAt: NOW,
  };
}

function dashboardFor(coverage, healthScore) {
  const projects = coverage
    ? [projectSummary(coverage, healthScore)]
    : [];
  return {
    projects,
    totalProjects: projects.length,
    totalErrors: 0,
    totalWarnings: 0,
    ...(healthScore === undefined ? {} : { averageHealth: healthScore }),
    diagnosticsCoveredProjects: healthScore === undefined ? 0 : 1,
    priorityIssues: [],
    generatedAt: NOW,
  };
}

function runtimeStatus(activeConnections) {
  return {
    endpoint: "\\\\.\\pipe\\developaa-ui-smoke",
    serverVersion: "0.1.0",
    protocolVersion: "1.0",
    startedAt: NOW,
    dataDir: "C:\\Users\\Test\\AppData\\Local\\Developaa",
    connected: true,
    activeConnections,
  };
}

const INSTALLED_STATUS = connectorStatus(
  BUNDLED_AVAILABLE,
  [EDITOR_INSTALLED],
  [LIVE_CONNECTION]
);
const INSTALLED_IDLE_STATUS = connectorStatus(
  BUNDLED_AVAILABLE,
  [EDITOR_INSTALLED],
  []
);

const scenarios = {
  "onboarding-install": {
    dashboard: dashboardFor(null, undefined),
    project: projectSnapshot(NOT_COLLECTED_COVERAGE, undefined),
    runtime: runtimeStatus(0),
    status: connectorStatus(BUNDLED_AVAILABLE, [EDITOR_NOT_INSTALLED]),
    installResult: {
      editorId: "vscode",
      editorName: "Visual Studio Code",
      version: "0.1.0",
      message: INSTALL_MESSAGE,
      status: INSTALLED_IDLE_STATUS,
    },
  },
  installed: {
    dashboard: dashboardFor(CONNECTED_COVERAGE, 100),
    project: projectSnapshot(CONNECTED_COVERAGE, 100),
    runtime: runtimeStatus(1),
    status: INSTALLED_STATUS,
  },
  "install-failed": {
    dashboard: dashboardFor(NOT_COLLECTED_COVERAGE, undefined),
    project: projectSnapshot(NOT_COLLECTED_COVERAGE, undefined),
    runtime: runtimeStatus(0),
    status: connectorStatus(BUNDLED_AVAILABLE, [EDITOR_NOT_INSTALLED]),
    installError: INSTALL_ERROR,
  },
  "stale-reconnect": {
    dashboard: dashboardFor(STALE_COVERAGE, undefined),
    project: projectSnapshot(STALE_COVERAGE, undefined),
    runtime: runtimeStatus(0),
    status: INSTALLED_IDLE_STATUS,
  },
  "no-editor": {
    dashboard: dashboardFor(NOT_COLLECTED_COVERAGE, undefined),
    project: projectSnapshot(NOT_COLLECTED_COVERAGE, undefined),
    runtime: runtimeStatus(0),
    status: connectorStatus(BUNDLED_AVAILABLE, []),
  },
  "missing-bundle": {
    dashboard: dashboardFor(NOT_COLLECTED_COVERAGE, undefined),
    project: projectSnapshot(NOT_COLLECTED_COVERAGE, undefined),
    runtime: runtimeStatus(0),
    status: connectorStatus(BUNDLED_MISSING, [EDITOR_NOT_INSTALLED]),
  },
};

function mockDocumentScript(allScenarios) {
  return `(() => {
  const scenarios = ${JSON.stringify(allScenarios)};
  const scenarioName = new URLSearchParams(location.search).get("scenario") || "onboarding-install";
  const scenario = scenarios[scenarioName] || scenarios["onboarding-install"];
  const clone = (value) => JSON.parse(JSON.stringify(value));
  let currentStatus = clone(scenario.status);
  const callbacks = new Map();
  let nextCallback = 1;
  const log = [];
  window.__TAURI_MOCK__ = { log };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener() {},
  };
  window.__TAURI_INTERNALS__ = {
    metadata: {
      currentWindow: { label: "main" },
      currentWebview: { windowLabel: "main", label: "main" },
    },
    transformCallback(callback, once = false) {
      const id = nextCallback++;
      callbacks.set(id, { callback, once });
      return id;
    },
    unregisterCallback(id) {
      callbacks.delete(id);
    },
    runCallback(id, data) {
      const entry = callbacks.get(id);
      if (!entry) return;
      if (entry.once) callbacks.delete(id);
      entry.callback(data);
    },
    convertFileSrc(filePath, protocol = "asset") {
      return protocol + "://localhost/" + encodeURIComponent(filePath);
    },
    callbacks,
    async invoke(command, args = {}) {
      log.push({ cmd: command, args: clone(args ?? {}) });
      switch (command) {
        case "get_dashboard":
          return clone(scenario.dashboard);
        case "get_runtime_status":
          return clone(scenario.runtime);
        case "get_connector_status":
          return clone(currentStatus);
        case "get_project":
          return clone(scenario.project);
        case "inspect_environment":
          return { tools: [], requirements: [], scripts: [], manifests: [] };
        case "list_installed_plugins":
        case "list_plugin_audit":
        case "list_publisher_trust":
          return [];
        case "install_connector_extension": {
          if (scenario.installError) {
            throw new Error(scenario.installError);
          }
          currentStatus = clone(scenario.installResult.status);
          return clone(scenario.installResult);
        }
        case "reconnect_connector":
          return {
            editorId: "vscode",
            editorName: "Visual Studio Code",
            workspaceRoot: scenario.project.project.rootPath,
            message: ${JSON.stringify(RECONNECT_MESSAGE)},
          };
        case "open_connector_location":
          return null;
        case "plugin:event|listen":
          return 1;
        case "plugin:event|unlisten":
        case "plugin:window|set_theme":
          return null;
        default:
          return null;
      }
    },
  };
})();`;
}

const MIME_TYPES = {
  ".css": "text/css; charset=utf-8",
  ".html": "text/html; charset=utf-8",
  ".ico": "image/x-icon",
  ".js": "text/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".map": "application/json; charset=utf-8",
  ".png": "image/png",
  ".svg": "image/svg+xml",
  ".ttf": "font/ttf",
  ".woff": "font/woff",
  ".woff2": "font/woff2",
};

const sleep = (milliseconds) =>
  new Promise((resolve) => setTimeout(resolve, milliseconds));

function normalizeText(value) {
  return String(value ?? "").replace(/\s+/g, " ").trim();
}

function assertIncludes(text, expected, label = "UI text") {
  const normalized = normalizeText(text);
  assert.ok(
    normalized.includes(normalizeText(expected)),
    `${label} should include ${JSON.stringify(expected)}\n--- actual ---\n${normalized}`
  );
}

function assertExcludes(text, expected, label = "UI text") {
  const normalized = normalizeText(text);
  assert.equal(
    normalized.includes(normalizeText(expected)),
    false,
    `${label} must not include ${JSON.stringify(expected)}\n--- actual ---\n${normalized}`
  );
}

async function startStaticServer() {
  const server = http.createServer(async (request, response) => {
    try {
      const url = new URL(request.url ?? "/", "http://127.0.0.1");
      const pathname =
        url.pathname === "/" ? "/index.html" : decodeURIComponent(url.pathname);
      const filePath = path.resolve(
        distDirectory,
        `.${pathname.startsWith("/") ? pathname : `/${pathname}`}`
      );
      if (
        filePath !== distDirectory &&
        !filePath.startsWith(`${distDirectory}${path.sep}`)
      ) {
        response.writeHead(403);
        response.end("forbidden");
        return;
      }
      const data = await readFile(filePath);
      response.writeHead(200, {
        "content-type":
          MIME_TYPES[path.extname(filePath).toLowerCase()] ??
          "application/octet-stream",
        "cache-control": "no-store",
      });
      response.end(data);
    } catch {
      response.writeHead(404);
      response.end("not found");
    }
  });
  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", resolve);
  });
  const address = server.address();
  assert.ok(address && typeof address === "object");
  return {
    server,
    origin: `http://127.0.0.1:${address.port}`,
  };
}

async function getFreePort() {
  const probe = net.createServer();
  await new Promise((resolve, reject) => {
    probe.once("error", reject);
    probe.listen(0, "127.0.0.1", resolve);
  });
  const address = probe.address();
  assert.ok(address && typeof address === "object");
  const port = address.port;
  await new Promise((resolve) => probe.close(resolve));
  return port;
}

function findBrowser() {
  const candidates = [
    process.env.DEVELOPAA_BROWSER_PATH,
    process.env.CHROME_PATH,
    process.env.EDGE_PATH,
  ];
  if (process.platform === "win32") {
    candidates.push(
      "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
      "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
      "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
      "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
      process.env.LOCALAPPDATA
        ? path.join(
            process.env.LOCALAPPDATA,
            "Google",
            "Chrome",
            "Application",
            "chrome.exe"
          )
        : undefined
    );
  } else if (process.platform === "darwin") {
    candidates.push(
      "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
      "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
      "/Applications/Chromium.app/Contents/MacOS/Chromium"
    );
  } else {
    candidates.push(
      "/usr/bin/google-chrome",
      "/usr/bin/google-chrome-stable",
      "/usr/bin/chromium",
      "/usr/bin/chromium-browser",
      "/usr/bin/microsoft-edge",
      "/snap/bin/chromium"
    );
  }
  return candidates.find(
    (candidate) =>
      typeof candidate === "string" &&
      candidate.length > 0 &&
      existsSync(candidate)
  );
}

function connectCdp(webSocketUrl) {
  return new Promise((resolve, reject) => {
    const socket = new WebSocket(webSocketUrl);
    const pending = new Map();
    const listeners = new Map();
    let nextId = 0;
    let opened = false;
    socket.addEventListener("open", () => {
      opened = true;
      resolve({
        send(method, params = {}) {
          const id = ++nextId;
          return new Promise((resolveCommand, rejectCommand) => {
            pending.set(id, {
              resolve: resolveCommand,
              reject: rejectCommand,
            });
            try {
              socket.send(JSON.stringify({ id, method, params }));
            } catch (error) {
              pending.delete(id);
              rejectCommand(error);
            }
          });
        },
        on(method, handler) {
          if (!listeners.has(method)) {
            listeners.set(method, new Set());
          }
          listeners.get(method).add(handler);
        },
        close() {
          try {
            socket.close();
          } catch {
            // Closing an already closed socket is harmless in cleanup.
          }
        },
      });
    });
    socket.addEventListener("error", () => {
      if (!opened) {
        reject(new Error("Could not connect to the browser CDP endpoint"));
      }
    });
    socket.addEventListener("close", () => {
      if (!opened) {
        reject(new Error("Browser CDP endpoint closed before connecting"));
      }
    });
    socket.addEventListener("message", (event) => {
      let message;
      try {
        message = JSON.parse(String(event.data));
      } catch {
        return;
      }
      if (message.id !== undefined) {
        const waiter = pending.get(message.id);
        if (!waiter) return;
        pending.delete(message.id);
        if (message.error) {
          waiter.reject(
            new Error(`${message.error.message} (${message.error.code})`)
          );
        } else {
          waiter.resolve(message.result ?? {});
        }
        return;
      }
      if (message.method) {
        for (const handler of listeners.get(message.method) ?? []) {
          handler(message.params ?? {});
        }
      }
    });
  });
}

async function openScenario({ cdp, origin, name }) {
  const url = `${origin}/?scenario=${encodeURIComponent(name)}`;
  await cdp.send("Page.navigate", { url });
  await waitFor(
    cdp,
    `location.search.includes(${JSON.stringify(`scenario=${name}`)}) && document.readyState === "complete" && Boolean(document.body)`,
    `document for scenario ${name}`
  );
  await sleep(120);
}

async function evaluate(cdp, expression) {
  const response = await cdp.send("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
  });
  if (response.exceptionDetails) {
    const description =
      response.exceptionDetails.exception?.description ??
      response.exceptionDetails.text ??
      "unknown page exception";
    throw new Error(`Page evaluation failed: ${description}`);
  }
  return response.result?.value;
}

async function waitFor(cdp, expression, description, timeoutMs = 20_000) {
  const deadline = Date.now() + timeoutMs;
  let lastError;
  while (Date.now() < deadline) {
    try {
      if (await evaluate(cdp, `Boolean(${expression})`)) {
        return;
      }
    } catch (error) {
      lastError = error;
    }
    await sleep(100);
  }
  throw new Error(
    `Timed out waiting for ${description}${lastError ? `: ${lastError.message}` : ""}`
  );
}

async function bodyText(cdp) {
  const text = await evaluate(
    cdp,
    `(document.body ? document.body.innerText : "").replace(/\\s+/g, " ").trim()`
  );
  return normalizeText(text);
}

async function waitForText(cdp, expected) {
  const normalized = normalizeText(expected);
  await waitFor(
    cdp,
    `(document.body ? document.body.innerText : "").replace(/\\s+/g, " ").trim().includes(${JSON.stringify(normalized)})`,
    `text ${JSON.stringify(expected)}`
  );
}

async function buttonCount(cdp, label) {
  return evaluate(
    cdp,
    `Array.from(document.querySelectorAll("button")).filter((button) => (button.innerText || "").replace(/\\s+/g, " ").trim() === ${JSON.stringify(label)}).length`
  );
}

async function waitForButton(cdp, label) {
  await waitFor(
    cdp,
    `Array.from(document.querySelectorAll("button")).some((button) => (button.innerText || "").replace(/\\s+/g, " ").trim() === ${JSON.stringify(label)})`,
    `button ${JSON.stringify(label)}`
  );
}

async function clickButton(cdp, label) {
  const outcome = await evaluate(
    cdp,
    `(() => {
      const target = ${JSON.stringify(label)};
      const button = Array.from(document.querySelectorAll("button")).find(
        (candidate) => (candidate.innerText || "").replace(/\\s+/g, " ").trim() === target
      );
      if (!button) return "missing";
      if (button.disabled) return "disabled";
      button.click();
      return "clicked";
    })()`
  );
  assert.equal(outcome, "clicked", `click button ${JSON.stringify(label)}`);
}

async function clickExtensions(cdp) {
  const selector = 'button[aria-label="Extensions & Integrations"]';
  await waitFor(
    cdp,
    `Boolean(document.querySelector(${JSON.stringify(selector)}))`,
    "Extensions activity button"
  );
  const clicked = await evaluate(
    cdp,
    `(() => {
      const button = document.querySelector(${JSON.stringify(selector)});
      if (!button) return false;
      button.click();
      return true;
    })()`
  );
  assert.equal(clicked, true, "click Extensions navigation");
}

async function mockLog(cdp) {
  return evaluate(
    cdp,
    "window.__TAURI_MOCK__ ? window.__TAURI_MOCK__.log : []"
  );
}

function callsFor(log, command) {
  return log.filter((entry) => entry.cmd === command);
}

assert.ok(
  existsSync(indexFile),
  `Built desktop frontend is missing at ${indexFile}. Run npm run build in apps/desktop first.`
);

const browserPath = findBrowser();
assert.ok(
  browserPath,
  "No Chromium-based browser found for UI smoke. Set DEVELOPAA_BROWSER_PATH or CHROME_PATH."
);

const { server, origin } = await startStaticServer();
const browserPort = await getFreePort();
const userDataDirectory = await mkdtemp(
  path.join(os.tmpdir(), "developaa-ui-smoke-browser-")
);
let browserStderr = "";
let browserExited = false;
const browser = spawn(
  browserPath,
  [
    "--headless=new",
    "--disable-gpu",
    "--disable-extensions",
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-sync",
    "--metrics-recording-only",
    "--mute-audio",
    "--no-first-run",
    "--no-default-browser-check",
    "--hide-scrollbars",
    "--window-size=1440,1000",
    "--remote-allow-origins=*",
    `--remote-debugging-port=${browserPort}`,
    `--user-data-dir=${userDataDirectory}`,
    "about:blank",
  ],
  { stdio: ["ignore", "ignore", "pipe"], windowsHide: true }
);
browser.stderr.on("data", (chunk) => {
  browserStderr = `${browserStderr}${chunk}`.slice(-4000);
});
browser.once("exit", () => {
  browserExited = true;
});

let cdp;
const runtimeExceptions = [];
try {
  let target;
  const targetDeadline = Date.now() + 20_000;
  while (Date.now() < targetDeadline) {
    if (browserExited) {
      throw new Error(
        `Browser exited before DevTools was ready: ${browserStderr}`
      );
    }
    try {
      const response = await fetch(
        `http://127.0.0.1:${browserPort}/json/list`
      );
      const targets = await response.json();
      target = targets.find((entry) => entry.type === "page");
      if (target?.webSocketDebuggerUrl) {
        break;
      }
    } catch {
      // DevTools endpoint is not listening yet.
    }
    await sleep(150);
  }
  assert.ok(
    target?.webSocketDebuggerUrl,
    `Browser DevTools target did not become ready: ${browserStderr}`
  );

  cdp = await connectCdp(target.webSocketDebuggerUrl);
  cdp.on("Runtime.exceptionThrown", (params) => {
    runtimeExceptions.push(
      params.exceptionDetails?.exception?.description ??
        params.exceptionDetails?.text ??
        "unknown runtime exception"
    );
  });
  await cdp.send("Page.enable");
  await cdp.send("Runtime.enable");
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width: 1440,
    height: 1000,
    deviceScaleFactor: 1,
    mobile: false,
  });

  // 1. Not installed in onboarding -> install -> installed in the same view.
  await cdp.send("Page.addScriptToEvaluateOnNewDocument", {
    source: mockDocumentScript(scenarios),
  });
  await openScenario({ cdp, origin, name: "onboarding-install" });
  await waitForText(cdp, "Welcome to Developaa");
  await waitForText(cdp, "Connect your editor");
  await waitForButton(cdp, "Install v0.1.0");
  let text = await bodyText(cdp);
  assertIncludes(text, "Bundled VS Code extension v0.1.0");
  assertIncludes(text, "Visual Studio Code");
  assertIncludes(text, "Not installed");
  assertIncludes(
    text,
    "JetBrains and Neovim connectors are build-from-source only and have no in-app installer."
  );
  assertExcludes(text, "not bundled in this preview");
  assertExcludes(text, "still pending");
  assertExcludes(text, "code --install-extension");
  assertExcludes(text, "developaa-vscode-0.1.0.vsix");

  await clickButton(cdp, "Install v0.1.0");
  await waitForText(cdp, "Installed v0.1.0");
  await waitForText(cdp, INSTALL_MESSAGE);
  await waitForButton(cdp, "Reinstall v0.1.0");
  text = await bodyText(cdp);
  assertIncludes(text, "Installed v0.1.0");
  assertExcludes(text, "Not installed");
  let log = await mockLog(cdp);
  let installCalls = callsFor(log, "install_connector_extension");
  assert.ok(installCalls.length >= 1, "install command was invoked");
  assert.deepEqual(installCalls.at(-1).args, { editorId: "vscode" });

  // 2. Installed editor with a live connection and connected project.
  await openScenario({ cdp, origin, name: "installed" });
  await clickExtensions(cdp);
  await waitForText(cdp, "Editor connectors");
  await waitForText(
    cdp,
    "Connected now: Visual Studio Code (extension v0.1.0)"
  );
  await waitForButton(cdp, "Reinstall v0.1.0");
  text = await bodyText(cdp);
  assertIncludes(text, "Bundled VS Code extension v0.1.0");
  assertIncludes(text, BUNDLED_VSIX);
  assertIncludes(text, "Visual Studio Code");
  assertIncludes(text, "Installed v0.1.0");
  assertIncludes(text, "Connected now: Visual Studio Code (extension v0.1.0)");
  assertIncludes(text, "Installation state");
  assertIncludes(text, "1 of 1 editors");
  assertIncludes(text, "demo-project");
  assertIncludes(text, ROOT_PATH);
  assertIncludes(text, "Last publication");
  assertExcludes(text, "No supported VS Code-family editor CLI");
  assertExcludes(text, "No bundled VS Code extension package");

  await clickButton(cdp, "Open project");
  await waitForText(cdp, "Editor activity");
  await waitForText(cdp, "Last diagnostic publication");
  text = await bodyText(cdp);
  assertIncludes(text, "Connected editor");
  assertIncludes(text, "Visual Studio Code");
  assertIncludes(text, "Extension version");
  assertIncludes(text, "v0.1.0");
  assertIncludes(text, "Workspace");
  assertIncludes(text, ROOT_PATH);
  assertIncludes(text, "Connected · Visual Studio Code");
  assert.equal(await buttonCount(cdp, "Reconnect editor"), 0);

  // 3. Install failure is shown honestly and does not mark the editor installed.
  await openScenario({ cdp, origin, name: "install-failed" });
  await clickExtensions(cdp);
  await waitForText(cdp, "Bundled VS Code extension v0.1.0");
  await waitForButton(cdp, "Install v0.1.0");
  text = await bodyText(cdp);
  assertIncludes(text, "Not installed");
  assertExcludes(text, "Installed v0.1.0");
  await clickButton(cdp, "Install v0.1.0");
  await waitForText(cdp, INSTALL_ERROR);
  await waitForText(cdp, "Not installed");
  await waitForButton(cdp, "Install v0.1.0");
  text = await bodyText(cdp);
  assertIncludes(text, "could not install the Developaa extension (exit 7)");
  assertExcludes(text, "Installed v0.1.0");
  assertExcludes(text, "Installed Developaa");
  assert.equal(await buttonCount(cdp, "Reinstall v0.1.0"), 0);
  log = await mockLog(cdp);
  installCalls = callsFor(log, "install_connector_extension");
  assert.ok(installCalls.length >= 1);
  assert.deepEqual(installCalls.at(-1).args, { editorId: "vscode" });

  // 4. Stale coverage after editor disconnect exposes reconnect actions.
  await openScenario({ cdp, origin, name: "stale-reconnect" });
  await clickExtensions(cdp);
  await waitForText(cdp, "Stale");
  await waitForButton(cdp, "Reconnect editor");
  await waitForText(cdp, "Bundled VS Code extension v0.1.0");
  text = await bodyText(cdp);
  assertIncludes(text, "1 of 1 detected editor has the extension installed");
  assertIncludes(text, "demo-project");
  assertIncludes(text, "Last publication");
  assertExcludes(text, "Connected now:");

  await clickButton(cdp, "Reconnect editor");
  await waitForText(cdp, RECONNECT_MESSAGE);
  log = await mockLog(cdp);
  let reconnectCalls = callsFor(log, "reconnect_connector");
  assert.ok(reconnectCalls.length >= 1);
  assert.deepEqual(reconnectCalls.at(-1).args, {
    workspaceId: "workspace-1",
    editorId: null,
    preferredEditorName: "Visual Studio Code",
  });

  await clickButton(cdp, "Open project");
  await waitForText(cdp, "Editor activity");
  await waitForText(
    cdp,
    "Stored diagnostics are stale. Reconnect an editor and reopen this workspace to publish current diagnostics."
  );
  await waitForButton(cdp, "Reconnect editor");
  text = await bodyText(cdp);
  assertIncludes(text, "Stale · Visual Studio Code");
  assertIncludes(text, "Extension version");
  assertIncludes(text, "v0.1.0");
  assertIncludes(text, ROOT_PATH);
  assertIncludes(text, "Last diagnostic publication");
  await clickButton(cdp, "Reconnect editor");
  await waitForText(cdp, RECONNECT_MESSAGE);
  log = await mockLog(cdp);
  reconnectCalls = callsFor(log, "reconnect_connector");
  assert.ok(reconnectCalls.length >= 2);
  assert.deepEqual(reconnectCalls.at(-1).args, {
    workspaceId: "workspace-1",
    editorId: null,
    preferredEditorName: "Visual Studio Code",
  });

  // 5. No editor CLI: accurate manual instructions and reveal/open actions.
  await openScenario({ cdp, origin, name: "no-editor" });
  await clickExtensions(cdp);
  await waitForText(
    cdp,
    "No supported VS Code-family editor CLI was detected"
  );
  await waitForText(cdp, "Manual install:");
  await waitForText(cdp, BUNDLED_VSIX);
  await waitForButton(cdp, "Show bundled package");
  text = await bodyText(cdp);
  assertIncludes(text, "Bundled VS Code extension v0.1.0");
  assertIncludes(text, "Install from VSIX");
  assertIncludes(text, "Open package folder");
  assert.equal(await buttonCount(cdp, "Install v0.1.0"), 0);

  await clickButton(cdp, "Show bundled package");
  await waitForText(
    cdp,
    "Opened the bundled extension package in your file manager."
  );
  log = await mockLog(cdp);
  let openCalls = callsFor(log, "open_connector_location");
  assert.ok(openCalls.length >= 1);
  assert.deepEqual(openCalls.at(-1).args, { kind: "package" });

  await clickButton(cdp, "Open package folder");
  await waitForText(
    cdp,
    "Opened the bundled extension folder in your file manager."
  );
  log = await mockLog(cdp);
  openCalls = callsFor(log, "open_connector_location");
  assert.ok(openCalls.length >= 2);
  assert.deepEqual(openCalls.at(-1).args, { kind: "folder" });

  // 6. Missing bundle: honest missing state, no reveal buttons, disabled install.
  await openScenario({ cdp, origin, name: "missing-bundle" });
  await clickExtensions(cdp);
  await waitForText(cdp, "No bundled VS Code extension package");
  await waitForText(cdp, "Missing");
  text = await bodyText(cdp);
  assertIncludes(text, "node scripts/package-vscode-extension.mjs");
  assertExcludes(text, "Bundled VS Code extension v0.1.0");
  assert.equal(await buttonCount(cdp, "Show bundled package"), 0);
  assert.equal(await buttonCount(cdp, "Open package folder"), 0);
  const installDisabled = await evaluate(
    cdp,
    `(() => {
      const button = Array.from(document.querySelectorAll("button")).find(
        (candidate) => (candidate.innerText || "").replace(/\\s+/g, " ").trim() === "Install extension"
      );
      return button ? button.disabled : null;
    })()`
  );
  assert.equal(installDisabled, true);

  assert.deepEqual(
    runtimeExceptions,
    [],
    `Uncaught runtime exceptions during UI smoke:\n${runtimeExceptions.join("\n")}`
  );
  console.log(
    "\u2713 Connector UI smoke passed (not installed -> installed, installed/live, install failed, stale reconnect, no editor CLI, missing bundle)"
  );
} finally {
  if (cdp) {
    try {
      await cdp.send("Browser.close");
    } catch {
      // Fall back to terminating the browser process below.
    }
    cdp.close();
  }
  if (!browserExited) {
    browser.kill();
    await Promise.race([
      new Promise((resolve) => browser.once("exit", resolve)),
      sleep(3_000),
    ]);
  }
  await new Promise((resolve) => server.close(resolve));
  await rm(userDataDirectory, {
    recursive: true,
    force: true,
    maxRetries: 5,
    retryDelay: 200,
  }).catch(() => undefined);
}
