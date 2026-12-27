import type {
  ConnectorEditorStatus,
  ConnectorStatus,
  DiagnosticCoverage,
  ProjectSummary,
} from "./types";

export function bundledConnectorLabel(
  status?: ConnectorStatus | null
): string {
  if (!status) {
    return "Connector package status unavailable";
  }
  if (!status.bundled.available || !status.bundled.version) {
    return "No bundled VS Code extension package";
  }
  return `Bundled VS Code extension v${status.bundled.version}`;
}

export function installedConnectorCount(status?: ConnectorStatus | null): number {
  return status?.editors.filter((editor) => editor.installed).length ?? 0;
}

export function connectorHeadline(status?: ConnectorStatus | null): string {
  if (!status) {
    return "Connector status unavailable";
  }
  const editorCount = status.editors.length;
  const installed = installedConnectorCount(status);
  if (status.liveConnections.length > 0) {
    return `${status.liveConnections.length} live connector${
      status.liveConnections.length === 1 ? "" : "s"
    }`;
  }
  if (installed > 0) {
    return `${installed} of ${editorCount} detected ${
      editorCount === 1 ? "editor" : "editors"
    } ${installed === 1 ? "has" : "have"} the extension installed`;
  }
  if (editorCount > 0) {
    return `${editorCount} editor${editorCount === 1 ? "" : "s"} detected; extension not installed`;
  }
  return "No supported editor CLI detected";
}

export function chooseConnectorEditor(
  status?: ConnectorStatus | null,
  preferredName?: string
): ConnectorEditorStatus | undefined {
  if (!status || status.editors.length === 0) {
    return undefined;
  }
  const preferred = preferredName?.trim().toLowerCase();
  if (preferred) {
    const match = status.editors.find(
      (editor) => editor.name.trim().toLowerCase() === preferred
    );
    if (match) {
      return match;
    }
  }
  return status.editors.find((editor) => editor.installed) ?? status.editors[0];
}

export function installActionLabel(
  editor: ConnectorEditorStatus,
  bundledVersion?: string | null
): string {
  if (!bundledVersion) {
    return editor.installed ? "Reinstall extension" : "Install extension";
  }
  if (!editor.installed) {
    return `Install v${bundledVersion}`;
  }
  if (editor.installedVersion === bundledVersion) {
    return `Reinstall v${bundledVersion}`;
  }
  return `Replace with v${bundledVersion}`;
}

export function liveConnectionLabels(
  status?: ConnectorStatus | null
): string[] {
  return (
    status?.liveConnections.map(
      (connection) =>
        `${connection.clientName} (extension v${connection.extensionVersion})`
    ) ?? []
  );
}

export function coverageEditorLabel(
  project: Pick<ProjectSummary, "ide">,
  coverage?: DiagnosticCoverage | null
): string {
  const source = coverage?.source?.trim();
  if (source) {
    return source;
  }
  return project.ide?.name?.trim() || "Unknown editor";
}

export function coverageExtensionVersion(
  project: Pick<ProjectSummary, "ide">,
  coverage?: DiagnosticCoverage | null,
  status?: ConnectorStatus | null
): string | undefined {
  const stored = coverage?.extensionVersion?.trim();
  if (stored) {
    return stored;
  }
  if (!status) {
    return undefined;
  }
  const source = coverage?.source?.trim().toLowerCase();
  const editorName = project.ide?.name?.trim().toLowerCase();
  const match = status.liveConnections.find((connection) => {
    const client = connection.clientName.trim().toLowerCase();
    return (
      (Boolean(source) && client === source) ||
      (Boolean(editorName) && client === editorName)
    );
  });
  return match?.extensionVersion.trim() || undefined;
}

export function coverageNeedsReconnect(
  coverage?: DiagnosticCoverage | null
): boolean {
  return coverage?.state === "stale";
}
