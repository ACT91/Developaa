import * as vscode from "vscode";

import {
  ConnectionStatus,
  describeCapabilities,
  DevelopaaClient,
} from "./client";
import { collectActivity } from "./collectors/activity";
import { collectDiagnostics } from "./collectors/diagnostics";
import { collectGitStatus } from "./collectors/git";
import { primaryWorkspace, WorkspaceContext } from "./collectors/workspace";
import { runtimeDirectory, runtimeFile } from "./runtime";
import { PROTOCOL_VERSION } from "./types";
import { debounce, errorMessage } from "./util";

let output: vscode.OutputChannel;
let statusBar: vscode.StatusBarItem;
let client: DevelopaaClient;
let syncQueue: Promise<void> = Promise.resolve();
let currentWorkspace: WorkspaceContext | undefined;
let registeredWorkspaceId: string | undefined;
let connectionStatus: ConnectionStatus = {
  state: "waiting",
  detail: "Not started",
};

export function activate(context: vscode.ExtensionContext): void {
  output = vscode.window.createOutputChannel("Developaa");
  context.subscriptions.push(output);

  statusBar = vscode.window.createStatusBarItem(
    vscode.StatusBarAlignment.Left,
    90
  );
  statusBar.name = "Developaa";
  statusBar.command = "developaa.showStatus";
  statusBar.show();
  context.subscriptions.push(statusBar);

  const connectorVersion = extensionVersion(context);
  const editorName = vscode.env.appName || "Visual Studio Code";
  log(`Activating Developaa collector ${connectorVersion}`);
  log(`Runtime handshake: ${runtimeFile()}`);
  log("Privacy: source contents, terminal output, and env files are never sent.");

  client = new DevelopaaClient(
    log,
    (status) => {
      connectionStatus = status;
      renderStatus();
      if (status.state === "connected") {
        enqueue(registerAndPublish);
      }
    },
    {
      runtimeFile: () => runtimeFile(),
      clientName: editorName,
      clientVersion: connectorVersion,
    }
  );
  context.subscriptions.push({
    dispose: () => client.stop(),
  });

  const scheduleDiagnostics = debounce(() => {
    enqueue(publishDiagnostics);
  }, 700);
  const scheduleGit = debounce(() => {
    enqueue(publishGit);
  }, 1_500);
  const scheduleActivity = debounce(() => {
    void publishActivity();
  }, 350);

  context.subscriptions.push(
    vscode.commands.registerCommand("developaa.reconnect", () => {
      log("Reconnect requested");
      client.reconnect();
    }),
    vscode.commands.registerCommand("developaa.showStatus", () => {
      showStatus();
    }),
    vscode.commands.registerCommand("developaa.openRuntimeFolder", () => {
      openRuntimeFolder();
    }),
    vscode.languages.onDidChangeDiagnostics(() => {
      scheduleDiagnostics();
    }),
    vscode.workspace.onDidSaveTextDocument(() => {
      scheduleDiagnostics();
      scheduleGit();
    }),
    vscode.window.onDidChangeActiveTextEditor(() => {
      scheduleActivity();
    }),
    vscode.workspace.onDidChangeWorkspaceFolders(() => {
      enqueue(registerAndPublish);
    }),
    vscode.workspace.onDidCreateFiles(() => {
      scheduleGit();
    }),
    vscode.workspace.onDidDeleteFiles(() => {
      scheduleGit();
    }),
    vscode.workspace.onDidRenameFiles(() => {
      scheduleGit();
    }),
    vscode.workspace.onDidChangeConfiguration((event) => {
      if (event.affectsConfiguration("developaa")) {
        handleConfigurationChange();
      }
    })
  );

  if (isEnabled()) {
    if (configuration().get<boolean>("autoConnect", true)) {
      client.start();
    } else {
      connectionStatus = {
        state: "waiting",
        detail: "Auto-connect is disabled",
      };
      renderStatus();
    }
  } else {
    connectionStatus = { state: "disabled", detail: "Disabled in settings" };
    renderStatus();
  }
}

export function deactivate(): void {
  client?.stop();
}

function configuration(): vscode.WorkspaceConfiguration {
  return vscode.workspace.getConfiguration("developaa");
}

function editorName(): string {
  return vscode.env.appName || "Visual Studio Code";
}

function extensionVersion(context: vscode.ExtensionContext): string {
  const value = context.extension?.packageJSON?.version;
  return typeof value === "string" && value.trim().length > 0
    ? value.trim()
    : "unknown";
}

function isEnabled(): boolean {
  return configuration().get<boolean>("enabled", true);
}

function handleConfigurationChange(): void {
  if (!isEnabled()) {
    client.stop();
    connectionStatus = { state: "disabled", detail: "Disabled in settings" };
    renderStatus();
    return;
  }

  if (configuration().get<boolean>("autoConnect", true)) {
    client.reconnect();
  }
}

function enqueue(task: () => Promise<void>): void {
  syncQueue = syncQueue
    .then(() => {
      if (!client.isConnected || !isEnabled()) {
        return;
      }
      return task();
    })
    .catch((error) => {
      log(`Sync failed: ${errorMessage(error)}`);
    });
}

async function registerAndPublish(): Promise<void> {
  if (!client.isConnected) {
    return;
  }

  const workspace = primaryWorkspace();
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
    } catch (error) {
      log(`Could not unregister previous workspace: ${errorMessage(error)}`);
    }
    registeredWorkspaceId = undefined;
  }

  const registered = await client.request<{ id: string; name: string; language: string }>(
    "workspace/register",
    {
      workspaceId: workspace.id,
      path: workspace.root,
      ide: {
        name: editorName(),
        version: vscode.version,
      },
      language: workspace.language,
      framework: workspace.framework,
    }
  );

  registeredWorkspaceId = registered.id;
  log(
    `Registered ${registered.name} (${registered.language}) as ${registered.id}`
  );

  await Promise.all([publishDiagnostics(), publishGit()]);
  await publishActivity();
}

async function publishDiagnostics(): Promise<void> {
  if (
    !client.isConnected ||
    !currentWorkspace ||
    !registeredWorkspaceId ||
    !configuration().get<boolean>("captureDiagnostics", true)
  ) {
    return;
  }

  const configured = configuration().get<number>("maxDiagnostics", 2_000);
  const maxDiagnostics = Math.min(5_000, Math.max(100, configured));
  const diagnostics = collectDiagnostics(
    currentWorkspace.root,
    maxDiagnostics
  );

  await client.request("diagnostics/publish", {
    workspaceId: registeredWorkspaceId,
    diagnostics,
  });

  const errors = diagnostics.filter((item) => item.severity === "error").length;
  const warnings = diagnostics.filter(
    (item) => item.severity === "warning"
  ).length;
  log(
    `Published ${diagnostics.length} diagnostics (${errors} errors, ${warnings} warnings)`
  );
}

async function publishGit(): Promise<void> {
  if (
    !client.isConnected ||
    !currentWorkspace ||
    !registeredWorkspaceId ||
    !configuration().get<boolean>("captureGit", true)
  ) {
    return;
  }

  const status = await collectGitStatus(currentWorkspace.root);
  await client.request("git/publish", {
    workspaceId: registeredWorkspaceId,
    status,
  });
  log(
    status.isRepository
      ? `Published git status for ${status.branch ?? "detached HEAD"}`
      : "Published non-repository git status"
  );
}

async function publishActivity(): Promise<void> {
  if (
    !client.isConnected ||
    !currentWorkspace ||
    !registeredWorkspaceId ||
    !configuration().get<boolean>("captureActivity", true)
  ) {
    return;
  }

  client.notify("activity/publish", {
    workspaceId: registeredWorkspaceId,
    activity: collectActivity(currentWorkspace.root),
  });
}

function renderStatus(): void {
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

async function showStatus(): Promise<void> {
  const workspace = currentWorkspace;
  const capabilities = client.serverCapabilities;
  const lines = [
    `Status: ${connectionStatus.detail}`,
    `Endpoint: ${connectionStatus.endpoint ?? client.endpoint ?? "not connected"}`,
    `Runtime file: ${client.runtimeFilePath}`,
    `Server: ${client.connectedServerVersion ?? "unknown"}`,
    `Protocol: ${
      client.negotiatedProtocol ?? "not negotiated"
    } (connector ${PROTOCOL_VERSION})`,
    `Capabilities: ${
      capabilities ? describeCapabilities(capabilities) : "not negotiated"
    }`,
    workspace
      ? `Workspace: ${workspace.folder.name} (${workspace.language ?? "unknown"})`
      : "Workspace: none open",
    "",
    "Developaa only sends metadata, diagnostics, git state, and the active file path.",
    "Source contents, terminal output, and env files are never transmitted.",
  ];

  const selection = await vscode.window.showInformationMessage(
    lines.join("\n"),
    { modal: true },
    "Reconnect",
    "Open Runtime Folder",
    "Show Log"
  );

  if (selection === "Reconnect") {
    client.reconnect();
  } else if (selection === "Open Runtime Folder") {
    await openRuntimeFolder();
  } else if (selection === "Show Log") {
    output.show();
  }
}

async function openRuntimeFolder(): Promise<void> {
  const directory = runtimeDirectory();
  try {
    await vscode.commands.executeCommand(
      "revealFileInOS",
      vscode.Uri.file(directory)
    );
  } catch {
    await vscode.env.openExternal(vscode.Uri.file(directory));
  }
}

function log(line: string): void {
  const timestamp = new Date().toLocaleTimeString();
  output.appendLine(`[${timestamp}] ${line}`);
}
