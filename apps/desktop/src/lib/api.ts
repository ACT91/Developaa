import type {
  AdvisoryReport,
  AppInfo,
  ApiCollection,
  ApiEnvironment,
  ApiExportSummary,
  ApiImportResult,
  ApiRequestSpec,
  ApiSecretStatus,
  ApiSendResult,
  ApiWorkspaceState,
  ContainerAction,
  ContainerActionResult,
  ContainerInfo,
  ConnectorInstallResult,
  ConnectorReconnectResult,
  ConnectorStatus,
  CoreEventPayload,
  DashboardSnapshot,
  DependencyInventory,
  EnvironmentSnapshot,
  InstalledReport,
  HttpHealthResult,
  ListeningPort,
  GitFileDiff,
  OpenLocationOutcome,
  OutdatedReport,
  SecurityScanReport,
  DatabaseCancelOutcome,
  DatabaseConnectionProfile,
  DatabaseExportSummary,
  DatabaseQueryOutcome,
  DatabaseQueryResult,
  DatabaseSchemaSnapshot,
  DatabaseSecretStatus,
  DatabaseWorkspaceState,
  ManagedService,
  InstalledPlugin,
  PersistedServiceLogLine,
  PluginAuditEvent,
  PluginPackagePreview,
  ProjectSnapshot,
  PublisherTrustSummary,
  RuntimeStatus,
  ServiceLogSettings,
  SourceFile,
  UpdateCheckOutcome,
  UpdateDownloadOutcome,
  UpdateProgress,
  UpdateStatusSnapshot,
  WorkspaceIndex,
} from "./types";

export const EVENT_NAME = "developaa://event";
export const UPDATE_PROGRESS_EVENT = "developaa://update-progress";

export interface LogExportPreview {
  snapshotId: string;
  fileName: string;
  sourceSizeBytes: number;
  includedSizeBytes: number;
  modifiedAtUnixSeconds: number;
  includedLines: number;
  omittedLines: number;
  redactedValues: number;
  content: string;
}

export interface ApiClient {
  readonly live: boolean;
  getDashboard(): Promise<DashboardSnapshot>;
  registerProject(path: string): Promise<ProjectSnapshot>;
  removeProject(id: string): Promise<void>;
  refreshProject(id: string): Promise<ProjectSnapshot>;
  getProject(id: string): Promise<ProjectSnapshot>;
  inspectDependencies(id: string): Promise<DependencyInventory>;
  checkDependencyInstalledState(id: string): Promise<InstalledReport>;
  exportDependencySbom(id: string, destination: string): Promise<number>;
  checkDependencyAdvisories(id: string): Promise<AdvisoryReport>;
  checkDependencyUpdates(id: string): Promise<OutdatedReport>;
  inspectEnvironment(id: string): Promise<EnvironmentSnapshot>;
  listListeningPorts(): Promise<ListeningPort[]>;
  buildWorkspaceIndex(): Promise<WorkspaceIndex>;
  listContainers(): Promise<ContainerInfo[]>;
  controlContainer(action: ContainerAction, containerId: string): Promise<ContainerActionResult>;
  probeServiceHttp(url: string): Promise<HttpHealthResult>;
  getApiWorkspace(workspaceId: string): Promise<ApiWorkspaceState>;
  saveApiWorkspace(workspaceId: string, collections: ApiCollection[], environments: ApiEnvironment[]): Promise<ApiWorkspaceState>;
  sendApiRequest(workspaceId: string, environmentId: string | null, request: ApiRequestSpec, requestName?: string): Promise<ApiSendResult>;
  setApiSecret(workspaceId: string, environmentId: string, name: string, value: string): Promise<void>;
  clearApiSecret(workspaceId: string, environmentId: string, name: string): Promise<void>;
  getApiSecretStatus(workspaceId: string): Promise<ApiSecretStatus[]>;
  clearApiHistory(workspaceId: string): Promise<ApiWorkspaceState>;
  importApiWorkspace(workspaceId: string, path: string): Promise<ApiImportResult>;
  exportApiWorkspace(workspaceId: string, destination: string): Promise<ApiExportSummary>;
  startScript(workspaceId: string, script: string): Promise<number>;
  restartScript(pid: number): Promise<number>;
  stopScript(pid: number): Promise<void>;
  dismissOrphanedService(pid: number): Promise<void>;
  openServiceUrl(address: string, port: number): Promise<void>;
  listManagedServices(): Promise<ManagedService[]>;
  getServiceLogSettings(): Promise<ServiceLogSettings>;
  setServiceLogPersistence(enabled: boolean): Promise<ServiceLogSettings>;
  listPersistedServiceLogs(workspaceId?: string): Promise<PersistedServiceLogLine[]>;
  clearPersistedServiceLogs(workspaceId?: string): Promise<void>;
  scanProjectSecurity(workspaceId: string): Promise<SecurityScanReport>;
  getDatabaseWorkspace(workspaceId: string): Promise<DatabaseWorkspaceState>;
  saveDatabaseWorkspace(workspaceId: string, profiles: DatabaseConnectionProfile[]): Promise<DatabaseWorkspaceState>;
  setDatabaseSecret(workspaceId: string, profileId: string, value: string): Promise<void>;
  clearDatabaseSecret(workspaceId: string, profileId: string): Promise<void>;
  getDatabaseSecretStatus(workspaceId: string): Promise<DatabaseSecretStatus[]>;
  clearDatabaseHistory(workspaceId: string): Promise<DatabaseWorkspaceState>;
  inspectDatabaseSchema(workspaceId: string, profileId: string): Promise<DatabaseSchemaSnapshot>;
  runDatabaseQuery(workspaceId: string, profileId: string, query: string): Promise<DatabaseQueryOutcome>;
  cancelDatabaseQuery(workspaceId: string, profileId: string): Promise<DatabaseCancelOutcome>;
  exportDatabaseResult(destination: string, format: string, result: DatabaseQueryResult): Promise<DatabaseExportSummary>;
  previewLogs(): Promise<LogExportPreview>;
  exportLogs(destination: string, snapshotId: string): Promise<void>;
  discardLogExportPreview(snapshotId: string): Promise<void>;
  inspectPluginPackage(path: string): Promise<PluginPackagePreview>;
  listInstalledPlugins(): Promise<InstalledPlugin[]>;
  listPublisherTrust(): Promise<PublisherTrustSummary[]>;
  installPluginPackage(path: string, grantedCapabilities: string[]): Promise<InstalledPlugin>;
  uninstallPlugin(id: string, version: string): Promise<void>;
  setPluginEnabled(id: string, version: string, enabled: boolean): Promise<void>;
  rollbackPlugin(id: string, version: string): Promise<void>;
  listPluginAudit(limit?: number): Promise<PluginAuditEvent[]>;
  exportPluginAudit(destination: string): Promise<number>;
  runPlugin(id: string, version: string): Promise<string>;
  getRuntimeStatus(): Promise<RuntimeStatus>;
  getConnectorStatus(): Promise<ConnectorStatus>;
  installConnectorExtension(editorId?: string): Promise<ConnectorInstallResult>;
  openConnectorLocation(kind: "package" | "folder"): Promise<void>;
  openDataDirectory(): Promise<void>;
  openLogsDirectory(): Promise<void>;
  reconnectConnector(
    workspaceId: string,
    editorId?: string,
    preferredEditorName?: string
  ): Promise<ConnectorReconnectResult>;
  getAppInfo(): Promise<AppInfo>;
  getUpdateState(): Promise<UpdateStatusSnapshot>;
  checkForUpdates(): Promise<UpdateCheckOutcome>;
  downloadUpdate(): Promise<UpdateDownloadOutcome>;
  revealDownloadedUpdate(): Promise<void>;
  openReleaseLink(url: string): Promise<void>;
  readSource(projectId: string, path: string): Promise<SourceFile>;
  readGitDiff(projectId: string, path: string): Promise<GitFileDiff>;
  openInEditor(
    projectId: string,
    path: string,
    line?: number,
    column?: number,
    preferredEditorName?: string
  ): Promise<OpenLocationOutcome>;
  subscribe(handler: (event: CoreEventPayload) => void): () => void;
  subscribeUpdateProgress(handler: (progress: UpdateProgress) => void): () => void;
  dispose(): void;
}

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

class BrowserApi implements ApiClient {
  readonly live = false;

  async getDashboard(): Promise<DashboardSnapshot> {
    throw new Error(
      "The Developaa desktop runtime is required. Start the Tauri application to connect to the local engine."
    );
  }

  async getProject(_id: string): Promise<ProjectSnapshot> {
    throw new Error(
      "The Developaa desktop runtime is required to load project data."
    );
  }

  async inspectEnvironment(_id: string): Promise<EnvironmentSnapshot> {
    throw new Error("Environment inspection is available in the desktop application.");
  }

  async getApiWorkspace(): Promise<ApiWorkspaceState> { throw new Error("API Inspector requires the desktop application."); }
  async saveApiWorkspace(): Promise<ApiWorkspaceState> { throw new Error("API Inspector requires the desktop application."); }
  async sendApiRequest(): Promise<ApiSendResult> { throw new Error("API Inspector requires the desktop application."); }
  async setApiSecret(): Promise<void> { throw new Error("API Inspector requires the desktop application."); }
  async clearApiSecret(): Promise<void> { throw new Error("API Inspector requires the desktop application."); }
  async getApiSecretStatus(): Promise<ApiSecretStatus[]> { throw new Error("API Inspector requires the desktop application."); }
  async clearApiHistory(): Promise<ApiWorkspaceState> { throw new Error("API Inspector requires the desktop application."); }
  async importApiWorkspace(): Promise<ApiImportResult> { throw new Error("API Inspector requires the desktop application."); }
  async exportApiWorkspace(): Promise<ApiExportSummary> { throw new Error("API Inspector requires the desktop application."); }
  async startScript(): Promise<number> { throw new Error("Service management requires the desktop application."); }
  async restartScript(): Promise<number> { throw new Error("Service management requires the desktop application."); }
  async stopScript(): Promise<void> { throw new Error("Service management requires the desktop application."); }
  async dismissOrphanedService(): Promise<void> { throw new Error("Service management requires the desktop application."); }
  async openServiceUrl(): Promise<void> { throw new Error("Opening local service URLs requires the desktop application."); }
  async listManagedServices(): Promise<ManagedService[]> { return []; }
  async getServiceLogSettings(): Promise<ServiceLogSettings> {
    return {
      enabled: false,
      maxLinesPerWorkspace: 500,
      maxBytesPerWorkspace: 256 * 1024,
      maxLineBytes: 8 * 1024,
    };
  }
  async setServiceLogPersistence(): Promise<ServiceLogSettings> { throw new Error("Persisted service logs require the desktop application."); }
  async listPersistedServiceLogs(): Promise<PersistedServiceLogLine[]> { return []; }
  async clearPersistedServiceLogs(): Promise<void> { throw new Error("Persisted service logs require the desktop application."); }
  async scanProjectSecurity(): Promise<SecurityScanReport> { throw new Error("Security scanning requires the desktop application."); }
  async getDatabaseWorkspace(): Promise<DatabaseWorkspaceState> { throw new Error("Database inspection requires the desktop application."); }
  async saveDatabaseWorkspace(): Promise<DatabaseWorkspaceState> { throw new Error("Database inspection requires the desktop application."); }
  async setDatabaseSecret(): Promise<void> { throw new Error("Database inspection requires the desktop application."); }
  async clearDatabaseSecret(): Promise<void> { throw new Error("Database inspection requires the desktop application."); }
  async getDatabaseSecretStatus(): Promise<DatabaseSecretStatus[]> { throw new Error("Database inspection requires the desktop application."); }
  async clearDatabaseHistory(): Promise<DatabaseWorkspaceState> { throw new Error("Database inspection requires the desktop application."); }
  async inspectDatabaseSchema(): Promise<DatabaseSchemaSnapshot> { throw new Error("Database inspection requires the desktop application."); }
  async runDatabaseQuery(): Promise<DatabaseQueryOutcome> { throw new Error("Database inspection requires the desktop application."); }
  async cancelDatabaseQuery(): Promise<DatabaseCancelOutcome> { throw new Error("Database inspection requires the desktop application."); }
  async exportDatabaseResult(): Promise<DatabaseExportSummary> { throw new Error("Database result export requires the desktop application."); }
  async previewLogs(): Promise<LogExportPreview> { throw new Error("Log export requires the desktop application."); }
  async exportLogs(): Promise<void> { throw new Error("Log export requires the desktop application."); }
  async discardLogExportPreview(): Promise<void> { throw new Error("Log export requires the desktop application."); }
  async inspectPluginPackage(): Promise<PluginPackagePreview> { throw new Error("Plugin management requires the desktop application."); }
  async listInstalledPlugins(): Promise<InstalledPlugin[]> { return []; }
  async listPublisherTrust(): Promise<PublisherTrustSummary[]> { return []; }
  async installPluginPackage(): Promise<InstalledPlugin> { throw new Error("Plugin management requires the desktop application."); }
  async uninstallPlugin(): Promise<void> { throw new Error("Plugin management requires the desktop application."); }
  async setPluginEnabled(): Promise<void> { throw new Error("Plugin management requires the desktop application."); }
  async rollbackPlugin(): Promise<void> { throw new Error("Plugin management requires the desktop application."); }
  async listPluginAudit(): Promise<PluginAuditEvent[]> { return []; }
  async exportPluginAudit(): Promise<number> { throw new Error("Plugin audit export requires the desktop application."); }
  async runPlugin(): Promise<string> { throw new Error("Plugin execution requires the desktop application."); }

  async registerProject(_path: string): Promise<ProjectSnapshot> {
    throw new Error("Project registration is available in the desktop application.");
  }

  async removeProject(_id: string): Promise<void> {
    throw new Error("Project removal is available in the desktop application.");
  }

  async refreshProject(_id: string): Promise<ProjectSnapshot> {
    throw new Error("Project refresh is available in the desktop application.");
  }

  async inspectDependencies(_id: string): Promise<DependencyInventory> {
    throw new Error("Dependency inventory is available in the desktop application.");
  }

  async checkDependencyInstalledState(_id: string): Promise<InstalledReport> {
    throw new Error(
      "Installed-state checks are available in the desktop application."
    );
  }

  async exportDependencySbom(
    _id: string,
    _destination: string
  ): Promise<number> {
    throw new Error("SBOM export is available in the desktop application.");
  }

  async checkDependencyAdvisories(_id: string): Promise<AdvisoryReport> {
    throw new Error(
      "Advisory checks are available in the desktop application."
    );
  }

  async checkDependencyUpdates(_id: string): Promise<OutdatedReport> {
    throw new Error(
      "Registry latest-version checks are available in the desktop application."
    );
  }

  async listListeningPorts(): Promise<ListeningPort[]> {
    return [];
  }

  async buildWorkspaceIndex(): Promise<WorkspaceIndex> {
    throw new Error(
      "Metadata search is available in the desktop application."
    );
  }

  async listContainers(): Promise<ContainerInfo[]> {
    return [];
  }

  async controlContainer(): Promise<ContainerActionResult> {
    throw new Error("Container controls require the desktop application.");
  }

  async probeServiceHttp(): Promise<HttpHealthResult> {
    throw new Error("HTTP health probes require the desktop application.");
  }

  async getRuntimeStatus(): Promise<RuntimeStatus> {
    throw new Error(
      "The Developaa desktop runtime is required to inspect runtime status."
    );
  }

  async getConnectorStatus(): Promise<ConnectorStatus> {
    throw new Error(
      "Editor connector status and installation require the desktop application."
    );
  }

  async installConnectorExtension(): Promise<ConnectorInstallResult> {
    throw new Error(
      "Editor connector installation requires the desktop application."
    );
  }

  async openConnectorLocation(): Promise<void> {
    throw new Error(
      "Opening the bundled editor connector requires the desktop application."
    );
  }

  async openDataDirectory(): Promise<void> {
    throw new Error("Opening the data folder requires the desktop application.");
  }

  async openLogsDirectory(): Promise<void> {
    throw new Error("Opening the logs folder requires the desktop application.");
  }

  async reconnectConnector(): Promise<ConnectorReconnectResult> {
    throw new Error(
      "Reconnecting an editor requires the desktop application."
    );
  }

  async getAppInfo(): Promise<AppInfo> {
    throw new Error("App information is available in the desktop application.");
  }

  async getUpdateState(): Promise<UpdateStatusSnapshot> {
    return { latest: null, ready: null };
  }

  async checkForUpdates(): Promise<UpdateCheckOutcome> {
    throw new Error("Update checks require the desktop application.");
  }

  async downloadUpdate(): Promise<UpdateDownloadOutcome> {
    throw new Error("Update downloads require the desktop application.");
  }

  async revealDownloadedUpdate(): Promise<void> {
    throw new Error("Revealing an update download requires the desktop application.");
  }

  async openReleaseLink(): Promise<void> {
    throw new Error("Opening release links requires the desktop application.");
  }

  async readSource(_projectId: string, _path: string): Promise<SourceFile> {
    throw new Error(
      "Source preview is available in the desktop application only."
    );
  }

  async readGitDiff(_projectId: string, _path: string): Promise<GitFileDiff> {
    throw new Error(
      "Git diffs are available in the desktop application only."
    );
  }

  async openInEditor(): Promise<OpenLocationOutcome> {
    throw new Error(
      "Opening locations in your editor is available in the desktop application only."
    );
  }

  subscribe(_handler: (event: CoreEventPayload) => void): () => void {
    return () => undefined;
  }

  subscribeUpdateProgress(_handler: (progress: UpdateProgress) => void): () => void {
    return () => undefined;
  }

  dispose(): void {
    // Browser mode has no runtime resources.
  }
}

class TauriApi implements ApiClient {
  readonly live = true;
  private handler: ((event: CoreEventPayload) => void) | undefined;
  private unlisten: (() => void) | undefined;
  private updateProgressHandler: ((progress: UpdateProgress) => void) | undefined;
  private unlistenUpdateProgress: (() => void) | undefined;
  private disposed = false;

  constructor() {
    void this.attachListener();
    void this.attachUpdateProgressListener();
  }

  async getDashboard(): Promise<DashboardSnapshot> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<DashboardSnapshot>("get_dashboard");
  }

  async registerProject(path: string): Promise<ProjectSnapshot> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ProjectSnapshot>("register_project", { path });
  }

  async removeProject(id: string): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("remove_project", { workspaceId: id });
  }

  async refreshProject(id: string): Promise<ProjectSnapshot> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ProjectSnapshot>("refresh_project", { workspaceId: id });
  }

  async getProject(id: string): Promise<ProjectSnapshot> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ProjectSnapshot>("get_project", { workspaceId: id });
  }

  async inspectDependencies(id: string): Promise<DependencyInventory> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<DependencyInventory>("inspect_dependencies", {
      workspaceId: id,
    });
  }

  async checkDependencyInstalledState(id: string): Promise<InstalledReport> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<InstalledReport>("check_dependency_installed_state", {
      workspaceId: id,
    });
  }

  async exportDependencySbom(
    id: string,
    destination: string
  ): Promise<number> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<number>("export_dependency_sbom", {
      workspaceId: id,
      destination,
    });
  }

  async checkDependencyAdvisories(id: string): Promise<AdvisoryReport> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<AdvisoryReport>("check_dependency_advisories", {
      workspaceId: id,
    });
  }

  async checkDependencyUpdates(id: string): Promise<OutdatedReport> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<OutdatedReport>("check_dependency_updates", {
      workspaceId: id,
    });
  }

  async inspectEnvironment(id: string): Promise<EnvironmentSnapshot> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<EnvironmentSnapshot>("inspect_environment", { workspaceId: id });
  }

  async listListeningPorts(): Promise<ListeningPort[]> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ListeningPort[]>("list_listening_ports");
  }

  async buildWorkspaceIndex(): Promise<WorkspaceIndex> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<WorkspaceIndex>("build_workspace_index");
  }

  async listContainers(): Promise<ContainerInfo[]> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ContainerInfo[]>("list_containers");
  }

  async controlContainer(
    action: ContainerAction,
    containerId: string
  ): Promise<ContainerActionResult> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ContainerActionResult>("control_container", {
      action,
      containerId,
    });
  }

  async probeServiceHttp(url: string): Promise<HttpHealthResult> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<HttpHealthResult>("probe_service_http", { url });
  }

  async getApiWorkspace(workspaceId: string): Promise<ApiWorkspaceState> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ApiWorkspaceState>("get_api_workspace", { workspaceId });
  }

  async saveApiWorkspace(
    workspaceId: string,
    collections: ApiCollection[],
    environments: ApiEnvironment[]
  ): Promise<ApiWorkspaceState> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ApiWorkspaceState>("save_api_workspace", {
      workspaceId,
      collections,
      environments,
    });
  }

  async sendApiRequest(
    workspaceId: string,
    environmentId: string | null,
    request: ApiRequestSpec,
    requestName?: string
  ): Promise<ApiSendResult> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ApiSendResult>("send_api_request", {
      workspaceId,
      environmentId,
      request,
      requestName: requestName ?? null,
    });
  }

  async setApiSecret(
    workspaceId: string,
    environmentId: string,
    name: string,
    value: string
  ): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("set_api_secret", { workspaceId, environmentId, name, value });
  }

  async clearApiSecret(
    workspaceId: string,
    environmentId: string,
    name: string
  ): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("clear_api_secret", { workspaceId, environmentId, name });
  }

  async getApiSecretStatus(workspaceId: string): Promise<ApiSecretStatus[]> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ApiSecretStatus[]>("get_api_secret_status", { workspaceId });
  }

  async clearApiHistory(workspaceId: string): Promise<ApiWorkspaceState> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ApiWorkspaceState>("clear_api_history", { workspaceId });
  }

  async importApiWorkspace(
    workspaceId: string,
    path: string
  ): Promise<ApiImportResult> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ApiImportResult>("import_api_workspace", { workspaceId, path });
  }

  async exportApiWorkspace(
    workspaceId: string,
    destination: string
  ): Promise<ApiExportSummary> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ApiExportSummary>("export_api_workspace", {
      workspaceId,
      destination,
    });
  }

  async startScript(workspaceId: string, script: string): Promise<number> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<number>("start_project_script", { workspaceId, script });
  }

  async restartScript(pid: number): Promise<number> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<number>("restart_project_script", { pid });
  }

  async stopScript(pid: number): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("stop_project_script", { pid });
  }

  async dismissOrphanedService(pid: number): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("dismiss_orphaned_service", { pid });
  }

  async openServiceUrl(address: string, port: number): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("open_service_url", { address, port });
  }

  async listManagedServices(): Promise<ManagedService[]> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ManagedService[]>("list_managed_services");
  }

  async getServiceLogSettings(): Promise<ServiceLogSettings> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ServiceLogSettings>("get_service_log_settings");
  }

  async setServiceLogPersistence(enabled: boolean): Promise<ServiceLogSettings> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ServiceLogSettings>("set_service_log_persistence", { enabled });
  }

  async listPersistedServiceLogs(
    workspaceId?: string
  ): Promise<PersistedServiceLogLine[]> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<PersistedServiceLogLine[]>("list_persisted_service_logs", {
      workspaceId: workspaceId ?? null,
    });
  }

  async clearPersistedServiceLogs(workspaceId?: string): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("clear_persisted_service_logs", {
      workspaceId: workspaceId ?? null,
    });
  }

  async scanProjectSecurity(workspaceId: string): Promise<SecurityScanReport> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<SecurityScanReport>("scan_project_security", { workspaceId });
  }

  async getDatabaseWorkspace(workspaceId: string): Promise<DatabaseWorkspaceState> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<DatabaseWorkspaceState>("get_database_workspace", { workspaceId });
  }

  async saveDatabaseWorkspace(
    workspaceId: string,
    profiles: DatabaseConnectionProfile[]
  ): Promise<DatabaseWorkspaceState> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<DatabaseWorkspaceState>("save_database_workspace", {
      workspaceId,
      profiles,
    });
  }

  async setDatabaseSecret(
    workspaceId: string,
    profileId: string,
    value: string
  ): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("set_database_secret", { workspaceId, profileId, value });
  }

  async clearDatabaseSecret(
    workspaceId: string,
    profileId: string
  ): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("clear_database_secret", { workspaceId, profileId });
  }

  async getDatabaseSecretStatus(
    workspaceId: string
  ): Promise<DatabaseSecretStatus[]> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<DatabaseSecretStatus[]>("get_database_secret_status", {
      workspaceId,
    });
  }

  async clearDatabaseHistory(
    workspaceId: string
  ): Promise<DatabaseWorkspaceState> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<DatabaseWorkspaceState>("clear_database_history", {
      workspaceId,
    });
  }

  async inspectDatabaseSchema(
    workspaceId: string,
    profileId: string
  ): Promise<DatabaseSchemaSnapshot> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<DatabaseSchemaSnapshot>("inspect_database_schema", {
      workspaceId,
      profileId,
    });
  }

  async runDatabaseQuery(
    workspaceId: string,
    profileId: string,
    query: string
  ): Promise<DatabaseQueryOutcome> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<DatabaseQueryOutcome>("run_database_query", {
      workspaceId,
      profileId,
      query,
    });
  }

  async cancelDatabaseQuery(
    workspaceId: string,
    profileId: string
  ): Promise<DatabaseCancelOutcome> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<DatabaseCancelOutcome>("cancel_database_query", {
      workspaceId,
      profileId,
    });
  }

  async exportDatabaseResult(
    destination: string,
    format: string,
    result: DatabaseQueryResult
  ): Promise<DatabaseExportSummary> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<DatabaseExportSummary>("export_database_result", {
      destination,
      format,
      result,
    });
  }

  async previewLogs(): Promise<LogExportPreview> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<LogExportPreview>("preview_logs");
  }

  async exportLogs(destination: string, snapshotId: string): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("export_logs", { destination, snapshotId });
  }

  async discardLogExportPreview(snapshotId: string): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("discard_log_export_preview", { snapshotId });
  }

  async inspectPluginPackage(path: string): Promise<PluginPackagePreview> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<PluginPackagePreview>("inspect_plugin_package", { path });
  }

  async listInstalledPlugins(): Promise<InstalledPlugin[]> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<InstalledPlugin[]>("list_installed_plugins");
  }

  async listPublisherTrust(): Promise<PublisherTrustSummary[]> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<PublisherTrustSummary[]>("list_publisher_trust");
  }

  async installPluginPackage(path: string, grantedCapabilities: string[]): Promise<InstalledPlugin> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<InstalledPlugin>("install_plugin_package", { path, grantedCapabilities });
  }

  async uninstallPlugin(id: string, version: string): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("uninstall_plugin", { id, version });
  }

  async setPluginEnabled(id: string, version: string, enabled: boolean): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("set_installed_plugin_enabled", { id, version, enabled });
  }

  async rollbackPlugin(id: string, version: string): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("rollback_plugin", { id, version });
  }

  async listPluginAudit(limit = 100): Promise<PluginAuditEvent[]> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<PluginAuditEvent[]>("list_plugin_audit", { limit });
  }

  async exportPluginAudit(destination: string): Promise<number> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<number>("export_plugin_audit", { destination });
  }

  async runPlugin(id: string, version: string): Promise<string> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<string>("run_plugin", { id, version });
  }

  async getRuntimeStatus(): Promise<RuntimeStatus> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<RuntimeStatus>("get_runtime_status");
  }

  async getConnectorStatus(): Promise<ConnectorStatus> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ConnectorStatus>("get_connector_status");
  }

  async installConnectorExtension(
    editorId?: string
  ): Promise<ConnectorInstallResult> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ConnectorInstallResult>("install_connector_extension", {
      editorId: editorId ?? null,
    });
  }

  async openConnectorLocation(kind: "package" | "folder"): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("open_connector_location", { kind });
  }

  async openDataDirectory(): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("open_data_directory");
  }

  async openLogsDirectory(): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("open_logs_directory");
  }

  async reconnectConnector(
    workspaceId: string,
    editorId?: string,
    preferredEditorName?: string
  ): Promise<ConnectorReconnectResult> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ConnectorReconnectResult>("reconnect_connector", {
      workspaceId,
      editorId: editorId ?? null,
      preferredEditorName: preferredEditorName ?? null,
    });
  }

  async getAppInfo(): Promise<AppInfo> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<AppInfo>("get_app_info");
  }

  async getUpdateState(): Promise<UpdateStatusSnapshot> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<UpdateStatusSnapshot>("get_update_state");
  }

  async checkForUpdates(): Promise<UpdateCheckOutcome> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<UpdateCheckOutcome>("check_for_updates");
  }

  async downloadUpdate(): Promise<UpdateDownloadOutcome> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<UpdateDownloadOutcome>("download_update");
  }

  async revealDownloadedUpdate(): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("reveal_downloaded_update");
  }

  async openReleaseLink(url: string): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("open_release_link", { url });
  }

  async readSource(projectId: string, path: string): Promise<SourceFile> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<SourceFile>("read_project_source", {
      workspaceId: projectId,
      path,
    });
  }

  async readGitDiff(projectId: string, path: string): Promise<GitFileDiff> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<GitFileDiff>("read_project_diff", {
      workspaceId: projectId,
      path,
    });
  }

  async openInEditor(
    projectId: string,
    path: string,
    line?: number,
    column?: number,
    preferredEditorName?: string
  ): Promise<OpenLocationOutcome> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<OpenLocationOutcome>("open_project_location", {
      workspaceId: projectId,
      path,
      line: line ?? null,
      column: column ?? null,
      preferredEditorName: preferredEditorName ?? null,
    });
  }

  subscribe(handler: (event: CoreEventPayload) => void): () => void {
    this.handler = handler;
    return () => {
      if (this.handler === handler) {
        this.handler = undefined;
      }
    };
  }

  subscribeUpdateProgress(
    handler: (progress: UpdateProgress) => void
  ): () => void {
    this.updateProgressHandler = handler;
    return () => {
      if (this.updateProgressHandler === handler) {
        this.updateProgressHandler = undefined;
      }
    };
  }

  dispose(): void {
    this.disposed = true;
    this.unlisten?.();
    this.unlisten = undefined;
    this.unlistenUpdateProgress?.();
    this.unlistenUpdateProgress = undefined;
  }

  private async attachListener(): Promise<void> {
    try {
      const { listen } = await import("@tauri-apps/api/event");
      const unlisten = await listen<CoreEventPayload>(EVENT_NAME, (event) => {
        if (!this.disposed) {
          this.handler?.(event.payload);
        }
      });
      if (this.disposed) {
        unlisten();
      } else {
        this.unlisten = unlisten;
      }
    } catch {
      // The command layer still works if live events are unavailable.
    }
  }

  private async attachUpdateProgressListener(): Promise<void> {
    try {
      const { listen } = await import("@tauri-apps/api/event");
      const unlisten = await listen<UpdateProgress>(
        UPDATE_PROGRESS_EVENT,
        (event) => {
          if (!this.disposed) {
            this.updateProgressHandler?.(event.payload);
          }
        }
      );
      if (this.disposed) {
        unlisten();
      } else {
        this.unlistenUpdateProgress = unlisten;
      }
    } catch {
      // Downloads still report their final result if events are unavailable.
    }
  }
}

export async function createApi(): Promise<ApiClient> {
  if (!isTauri()) {
    return new BrowserApi();
  }

  // Inside Tauri we always talk to the embedded core. If the core is down the
  // provider surfaces an error instead of inventing workspace state.
  return new TauriApi();
}
