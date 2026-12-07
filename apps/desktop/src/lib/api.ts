import type {
  CoreEventPayload,
  DashboardSnapshot,
  ProjectSnapshot,
  RuntimeStatus,
} from "./types";
import { demoDashboard, demoProject, demoRuntime, wait } from "./demo";

export const EVENT_NAME = "developaa://event";

export interface ApiClient {
  readonly live: boolean;
  getDashboard(): Promise<DashboardSnapshot>;
  getProject(id: string): Promise<ProjectSnapshot>;
  getRuntimeStatus(): Promise<RuntimeStatus>;
  subscribe(handler: (event: CoreEventPayload) => void): () => void;
  dispose(): void;
}

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

class DemoApi implements ApiClient {
  readonly live = false;

  async getDashboard(): Promise<DashboardSnapshot> {
    await wait();
    return demoDashboard();
  }

  async getProject(id: string): Promise<ProjectSnapshot> {
    await wait(260);
    return demoProject(id);
  }

  async getRuntimeStatus(): Promise<RuntimeStatus> {
    await wait(100);
    return demoRuntime;
  }

  subscribe(_handler: (event: CoreEventPayload) => void): () => void {
    return () => undefined;
  }

  dispose(): void {
    // Nothing to release in demo mode.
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

  async getProject(id: string): Promise<ProjectSnapshot> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ProjectSnapshot>("get_project", { workspaceId: id });
  }

  async getRuntimeStatus(): Promise<RuntimeStatus> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<RuntimeStatus>("get_runtime_status");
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
    return new DemoApi();
  }

  // Inside Tauri we always talk to the embedded core. If the core is down the
  // provider surfaces an error instead of quietly showing demo data.
  return new TauriApi();
}
