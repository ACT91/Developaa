"use strict";
var __createBinding = (this && this.__createBinding) || (Object.create ? (function(o, m, k, k2) {
    if (k2 === undefined) k2 = k;
    var desc = Object.getOwnPropertyDescriptor(m, k);
    if (!desc || ("get" in desc ? !m.__esModule : desc.writable || desc.configurable)) {
      desc = { enumerable: true, get: function() { return m[k]; } };
    }
    Object.defineProperty(o, k2, desc);
}) : (function(o, m, k, k2) {
    if (k2 === undefined) k2 = k;
    o[k2] = m[k];
}));
var __setModuleDefault = (this && this.__setModuleDefault) || (Object.create ? (function(o, v) {
    Object.defineProperty(o, "default", { enumerable: true, value: v });
}) : function(o, v) {
    o["default"] = v;
});
var __importStar = (this && this.__importStar) || (function () {
    var ownKeys = function(o) {
        ownKeys = Object.getOwnPropertyNames || function (o) {
            var ar = [];
            for (var k in o) if (Object.prototype.hasOwnProperty.call(o, k)) ar[ar.length] = k;
            return ar;
        };
        return ownKeys(o);
    };
    return function (mod) {
        if (mod && mod.__esModule) return mod;
        var result = {};
        if (mod != null) for (var k = ownKeys(mod), i = 0; i < k.length; i++) if (k[i] !== "default") __createBinding(result, mod, k[i]);
        __setModuleDefault(result, mod);
        return result;
    };
})();
Object.defineProperty(exports, "__esModule", { value: true });
exports.activate = activate;
exports.deactivate = deactivate;
const vscode = __importStar(require("vscode"));
const client_1 = require("./client");
const activity_1 = require("./collectors/activity");
const diagnostics_1 = require("./collectors/diagnostics");
const git_1 = require("./collectors/git");
const workspace_1 = require("./collectors/workspace");
const runtime_1 = require("./runtime");
const util_1 = require("./util");
let output;
let statusBar;
let client;
let syncQueue = Promise.resolve();
let currentWorkspace;
let registeredWorkspaceId;
let connectionStatus = {
    state: "waiting",
    detail: "Not started",
};
function activate(context) {
    output = vscode.window.createOutputChannel("Developaa");
    context.subscriptions.push(output);
    statusBar = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 90);
    statusBar.name = "Developaa";
    statusBar.command = "developaa.showStatus";
    statusBar.show();
    context.subscriptions.push(statusBar);
    log("Activating Developaa collector 0.1.0");
    log(`Runtime handshake: ${(0, runtime_1.runtimeFile)()}`);
    log("Privacy: source contents, terminal output, and env files are never sent.");
    client = new client_1.DevelopaaClient(log, (status) => {
        connectionStatus = status;
        renderStatus();
        if (status.state === "connected") {
            enqueue(registerAndPublish);
        }
    });
    context.subscriptions.push({
        dispose: () => client.stop(),
    });
    const scheduleDiagnostics = (0, util_1.debounce)(() => {
        enqueue(publishDiagnostics);
    }, 700);
    const scheduleGit = (0, util_1.debounce)(() => {
        enqueue(publishGit);
    }, 1_500);
    const scheduleActivity = (0, util_1.debounce)(() => {
        void publishActivity();
    }, 350);
    context.subscriptions.push(vscode.commands.registerCommand("developaa.reconnect", () => {
        log("Reconnect requested");
        client.reconnect();
    }), vscode.commands.registerCommand("developaa.showStatus", () => {
        showStatus();
    }), vscode.commands.registerCommand("developaa.openRuntimeFolder", () => {
        openRuntimeFolder();
    }), vscode.languages.onDidChangeDiagnostics(() => {
        scheduleDiagnostics();
    }), vscode.workspace.onDidSaveTextDocument(() => {
        scheduleDiagnostics();
        scheduleGit();
    }), vscode.window.onDidChangeActiveTextEditor(() => {
        scheduleActivity();
    }), vscode.workspace.onDidChangeWorkspaceFolders(() => {
        enqueue(registerAndPublish);
    }), vscode.workspace.onDidCreateFiles(() => {
        scheduleGit();
    }), vscode.workspace.onDidDeleteFiles(() => {
        scheduleGit();
    }), vscode.workspace.onDidRenameFiles(() => {
        scheduleGit();
    }), vscode.workspace.onDidChangeConfiguration((event) => {
        if (event.affectsConfiguration("developaa")) {
            handleConfigurationChange();
        }
    }));
    if (isEnabled()) {
        if (configuration().get("autoConnect", true)) {
            client.start();
        }
        else {
            connectionStatus = {
                state: "waiting",
                detail: "Auto-connect is disabled",
            };
            renderStatus();
        }
    }
    else {
        connectionStatus = { state: "disabled", detail: "Disabled in settings" };
        renderStatus();
    }
}
function deactivate() {
    client?.stop();
}
function configuration() {
    return vscode.workspace.getConfiguration("developaa");
}
function isEnabled() {
    return configuration().get("enabled", true);
}
function handleConfigurationChange() {
    if (!isEnabled()) {
        client.stop();
        connectionStatus = { state: "disabled", detail: "Disabled in settings" };
        renderStatus();
        return;
    }
    if (configuration().get("autoConnect", true)) {
        client.reconnect();
    }
}
function enqueue(task) {
    syncQueue = syncQueue
        .then(() => {
        if (!client.isConnected || !isEnabled()) {
            return;
        }
        return task();
    })
        .catch((error) => {
        log(`Sync failed: ${(0, util_1.errorMessage)(error)}`);
    });
}
async function registerAndPublish() {
    if (!client.isConnected) {
        return;
    }
    const workspace = (0, workspace_1.primaryWorkspace)();
    if (!workspace) {
        currentWorkspace = undefined;
        log("No workspace folder is open");
        return;
    }
    currentWorkspace = workspace;
    if (registeredWorkspaceId && registeredWorkspaceId !== workspace.id) {
        try {
            await client.request("workspace/unregister", {
                workspaceId: registeredWorkspaceId,
            });
            log(`Unregistered previous workspace ${registeredWorkspaceId}`);
        }
        catch (error) {
            log(`Could not unregister previous workspace: ${(0, util_1.errorMessage)(error)}`);
        }
    }
    const registered = await client.request("workspace/register", {
        workspaceId: workspace.id,
        path: workspace.root,
        ide: {
            name: "Visual Studio Code",
            version: vscode.version,
        },
        language: workspace.language,
        framework: workspace.framework,
    });
    registeredWorkspaceId = workspace.id;
    log(`Registered ${registered.name} (${registered.language}) as ${workspace.id}`);
    await Promise.all([publishDiagnostics(), publishGit()]);
    await publishActivity();
}
async function publishDiagnostics() {
    if (!client.isConnected ||
        !currentWorkspace ||
        !configuration().get("captureDiagnostics", true)) {
        return;
    }
    const configured = configuration().get("maxDiagnostics", 2_000);
    const maxDiagnostics = Math.min(5_000, Math.max(100, configured));
    const diagnostics = (0, diagnostics_1.collectDiagnostics)(currentWorkspace.root, maxDiagnostics);
    await client.request("diagnostics/publish", {
        workspaceId: currentWorkspace.id,
        diagnostics,
    });
    const errors = diagnostics.filter((item) => item.severity === "error").length;
    const warnings = diagnostics.filter((item) => item.severity === "warning").length;
    log(`Published ${diagnostics.length} diagnostics (${errors} errors, ${warnings} warnings)`);
}
async function publishGit() {
    if (!client.isConnected ||
        !currentWorkspace ||
        !configuration().get("captureGit", true)) {
        return;
    }
    const status = await (0, git_1.collectGitStatus)(currentWorkspace.root);
    await client.request("git/publish", {
        workspaceId: currentWorkspace.id,
        status,
    });
    log(status.isRepository
        ? `Published git status for ${status.branch ?? "detached HEAD"}`
        : "Published non-repository git status");
}
async function publishActivity() {
    if (!client.isConnected ||
        !currentWorkspace ||
        !configuration().get("captureActivity", true)) {
        return;
    }
    client.notify("activity/publish", {
        workspaceId: currentWorkspace.id,
        activity: (0, activity_1.collectActivity)(currentWorkspace.root),
    });
}
function renderStatus() {
    if (!isEnabled()) {
        statusBar.text = "$(circle-slash) Developaa";
        statusBar.tooltip = "Developaa is disabled in settings";
        return;
    }
    switch (connectionStatus.state) {
        case "connected":
            statusBar.text = "$(pass-filled) Developaa";
            break;
        case "connecting":
            statusBar.text = "$(sync~spin) Developaa";
            break;
        case "error":
            statusBar.text = "$(warning) Developaa";
            break;
        case "disabled":
            statusBar.text = "$(circle-slash) Developaa";
            break;
        default:
            statusBar.text = "$(plug) Developaa";
            break;
    }
    const workspace = currentWorkspace
        ? ` • ${currentWorkspace.folder.name}`
        : "";
    statusBar.tooltip = `${connectionStatus.detail}${workspace}\nClick for details`;
}
async function showStatus() {
    const workspace = currentWorkspace;
    const lines = [
        `Status: ${connectionStatus.detail}`,
        `Endpoint: ${connectionStatus.endpoint ?? client.endpoint ?? "not connected"}`,
        `Runtime file: ${client.runtimeFilePath}`,
        `Protocol: 1.0`,
        workspace
            ? `Workspace: ${workspace.folder.name} (${workspace.language ?? "unknown"})`
            : "Workspace: none open",
        "",
        "Developaa only sends metadata, diagnostics, git state, and the active file path.",
        "Source contents, terminal output, and env files are never transmitted.",
    ];
    const selection = await vscode.window.showInformationMessage(lines.join("\n"), { modal: true }, "Reconnect", "Open Runtime Folder", "Show Log");
    if (selection === "Reconnect") {
        client.reconnect();
    }
    else if (selection === "Open Runtime Folder") {
        await openRuntimeFolder();
    }
    else if (selection === "Show Log") {
        output.show();
    }
}
async function openRuntimeFolder() {
    const directory = (0, runtime_1.runtimeDirectory)();
    try {
        await vscode.commands.executeCommand("revealFileInOS", vscode.Uri.file(directory));
    }
    catch {
        await vscode.env.openExternal(vscode.Uri.file(directory));
    }
}
function log(line) {
    const timestamp = new Date().toLocaleTimeString();
    output.appendLine(`[${timestamp}] ${line}`);
}
//# sourceMappingURL=extension.js.map