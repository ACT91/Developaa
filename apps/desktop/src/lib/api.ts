import type {
  CoreEventPayload,
  DashboardSnapshot,
  EnvironmentSnapshot,
  HttpResponseSnapshot,
  SecurityFinding,
  DatabaseResultSnapshot,
  ManagedService,
  ProjectSnapshot,
  RuntimeStatus,
  SourceFile,
} from "./types";

export const EVENT_NAME = "developaa://event";

export interface ApiClient {
  readonly live: boolean;
  getDashboard(): Promise<DashboardSnapshot>;
  registerProject(path: string): Promise<ProjectSnapshot>;
  getProject(id: string): Promise<ProjectSnapshot>;
  inspectEnvironment(id: string): Promise<EnvironmentSnapshot>;
  sendHttpRequest(request: { method: string; url: string; headers: [string, string][]; body?: string }): Promise<HttpResponseSnapshot>;
  startScript(workspaceId: string, script: string): Promise<number>;
  stopScript(pid: number): Promise<void>;
  listManagedServices(): Promise<ManagedService[]>;
  scanProjectSecurity(workspaceId: string): Promise<SecurityFinding[]>;
  inspectPostgres(connectionUrl: string, query?: string): Promise<DatabaseResultSnapshot>;
  getRuntimeStatus(): Promise<RuntimeStatus>;
  readSource(projectId: string, path: string): Promise<SourceFile>;
  subscribe(handler: (event: CoreEventPayload) => void): () => void;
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

  async sendHttpRequest(): Promise<HttpResponseSnapshot> { throw new Error("API Inspector requires the desktop application."); }
  async startScript(): Promise<number> { throw new Error("Service management requires the desktop application."); }
  async stopScript(): Promise<void> { throw new Error("Service management requires the desktop application."); }
  async listManagedServices(): Promise<ManagedService[]> { return []; }
  async scanProjectSecurity(): Promise<SecurityFinding[]> { throw new Error("Security scanning requires the desktop application."); }
  async inspectPostgres(): Promise<DatabaseResultSnapshot> { throw new Error("Database inspection requires the desktop application."); }

  async registerProject(_path: string): Promise<ProjectSnapshot> {
    throw new Error("Project registration is available in the desktop application.");
  }

  async getRuntimeStatus(): Promise<RuntimeStatus> {
    throw new Error(
      "The Developaa desktop runtime is required to inspect runtime status."
    );
  }

  async readSource(_projectId: string, _path: string): Promise<SourceFile> {
    throw new Error(
      "Source preview is available in the desktop application only."
    );
  }

  subscribe(_handler: (event: CoreEventPayload) => void): () => void {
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
  private disposed = false;

  constructor() {
    void this.attachListener();
  }

  async getDashboard(): Promise<DashboardSnapshot> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<DashboardSnapshot>("get_dashboard");
  }

  async registerProject(path: string): Promise<ProjectSnapshot> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ProjectSnapshot>("register_project", { path });
  }

  async getProject(id: string): Promise<ProjectSnapshot> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ProjectSnapshot>("get_project", { workspaceId: id });
  }

  async inspectEnvironment(id: string): Promise<EnvironmentSnapshot> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<EnvironmentSnapshot>("inspect_environment", { workspaceId: id });
  }

  async sendHttpRequest(request: { method: string; url: string; headers: [string, string][]; body?: string }): Promise<HttpResponseSnapshot> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<HttpResponseSnapshot>("send_http_request", request);
  }

  async startScript(workspaceId: string, script: string): Promise<number> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<number>("start_project_script", { workspaceId, script });
  }

  async stopScript(pid: number): Promise<void> {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("stop_project_script", { pid });
  }

  async listManagedServices(): Promise<ManagedService[]> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ManagedService[]>("list_managed_services");
  }

  async scanProjectSecurity(workspaceId: string): Promise<SecurityFinding[]> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<SecurityFinding[]>("scan_project_security", { workspaceId });
  }

  async inspectPostgres(connectionUrl: string, query?: string): Promise<DatabaseResultSnapshot> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<DatabaseResultSnapshot>("inspect_postgres", { connectionUrl, query: query || null });
  }

  async getRuntimeStatus(): Promise<RuntimeStatus> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<RuntimeStatus>("get_runtime_status");
  }

  async readSource(projectId: string, path: string): Promise<SourceFile> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<SourceFile>("read_project_source", {
      workspaceId: projectId,
      path,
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

  dispose(): void {
    this.disposed = true;
    this.unlisten?.();
    this.unlisten = undefined;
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
}

export async function createApi(): Promise<ApiClient> {
  if (!isTauri()) {
    return new BrowserApi();
  }

  // Inside Tauri we always talk to the embedded core. If the core is down the
  // provider surfaces an error instead of inventing workspace state.
  return new TauriApi();
}
