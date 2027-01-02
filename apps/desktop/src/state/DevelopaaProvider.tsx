import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";

import { toast } from "sonner";

import { createApi, type ApiClient } from "../lib/api";
import type {
  AppInfo,
  CoreEventPayload,
  DashboardSnapshot,
  RuntimeStatus,
} from "../lib/types";

interface DevelopaaContextValue {
  api: ApiClient | null;
  dashboard: DashboardSnapshot | null;
  runtime: RuntimeStatus | null;
  appInfo: AppInfo | null;
  loading: boolean;
  refreshing: boolean;
  error: string | null;
  revision: number;
  lastUpdated: string | null;
  refresh: () => void;
  addProject: () => Promise<boolean>;
  removeProject: (id: string) => Promise<void>;
}

const DevelopaaContext = createContext<DevelopaaContextValue | null>(null);

export function DevelopaaProvider({ children }: { children: ReactNode }) {
  const [api, setApi] = useState<ApiClient | null>(null);
  const [dashboard, setDashboard] = useState<DashboardSnapshot | null>(null);
  const [runtime, setRuntime] = useState<RuntimeStatus | null>(null);
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);
  const [lastUpdated, setLastUpdated] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    void createApi()
      .then((client) => {
        if (!cancelled) {
          setApi(client);
        }
      })
      .catch((caught) => {
        if (!cancelled) {
          setError(caught instanceof Error ? caught.message : String(caught));
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    return () => {
      api?.dispose();
    };
  }, [api]);

  const announce = useCallback((message: string) => {
    toast.success(message);
  }, []);

  const load = useCallback(
    async (showSpinner: boolean) => {
      if (!api) {
        return;
      }
      if (showSpinner) {
        setRefreshing(true);
      }
      try {
        const nextDashboard = await api.getDashboard();
        setDashboard(nextDashboard);
        setLastUpdated(new Date().toISOString());
        setError(null);
        try {
          setRuntime(await api.getRuntimeStatus());
        } catch {
          // Runtime metadata is supplementary; the dashboard still works.
        }
        try {
          setAppInfo(await api.getAppInfo());
        } catch {
          // App metadata is unavailable outside the desktop runtime.
        }
        setRevision((value) => value + 1);
      } catch (caught) {
        setError(caught instanceof Error ? caught.message : String(caught));
      } finally {
        setLoading(false);
        setRefreshing(false);
      }
    },
    [api]
  );

  useEffect(() => {
    if (!api) {
      return;
    }
    void load(false);
  }, [api, load]);

  useEffect(() => {
    if (!api) {
      return;
    }
    return api.subscribe((event: CoreEventPayload) => {
      if (event.type === "pluginNotification") {
        announce(
          `Plugin ${event.payload.pluginId}: ${event.payload.title}: ${event.payload.message}`
        );
      } else if (event.type === "projectUpdated") {
        announce(`${event.payload.project.name} was re-analyzed`);
      } else if (event.type === "projectsChanged") {
        announce("Project registry changed");
      } else {
        announce("A project was removed");
      }
      if (event.type !== "pluginNotification") void load(false);
    });
  }, [api, load, announce]);

  const refresh = useCallback(() => {
    void load(true);
  }, [load]);

  const addProject = useCallback(async (): Promise<boolean> => {
    if (!api) {
      setError("The desktop runtime is required to register a project.");
      return false;
    }
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const selected = await open({
        directory: true,
        multiple: false,
        title: "Select project directory",
      });
      if (typeof selected !== "string") return false;
      await api.registerProject(selected);
      announce("Project added to Developaa");
      await load(false);
      return true;
    } catch (caught) {
      const message = caught instanceof Error ? caught.message : String(caught);
      setError(message);
      toast.error(message);
      return false;
    }
  }, [api, announce, load]);

  const removeProject = useCallback(
    async (id: string) => {
      if (!api) {
        throw new Error("The desktop runtime is required to remove a project.");
      }
      await api.removeProject(id);
      announce("Project removed from Developaa");
      await load(false);
    },
    [api, announce, load]
  );

  const value = useMemo<DevelopaaContextValue>(
    () => ({
      api,
      dashboard,
      runtime,
      appInfo,
      loading,
      refreshing,
      error,
      revision,
      lastUpdated,
      refresh,
      addProject,
      removeProject,
    }),
    [
      api,
      dashboard,
      runtime,
      appInfo,
      loading,
      refreshing,
      error,
      revision,
      lastUpdated,
      refresh,
      addProject,
      removeProject,
    ]
  );

  return (
    <DevelopaaContext.Provider value={value}>
      {children}
    </DevelopaaContext.Provider>
  );
}

export function useDevelopaa(): DevelopaaContextValue {
  const value = useContext(DevelopaaContext);
  if (!value) {
    throw new Error("useDevelopaa must be used within DevelopaaProvider");
  }
  return value;
}
