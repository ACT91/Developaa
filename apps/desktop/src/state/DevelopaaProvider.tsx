import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";

import { createApi, type ApiClient } from "../lib/api";
import type {
  CoreEventPayload,
  DashboardSnapshot,
  RuntimeStatus,
} from "../lib/types";

interface DevelopaaContextValue {
  api: ApiClient | null;
  dashboard: DashboardSnapshot | null;
  runtime: RuntimeStatus | null;
  loading: boolean;
  refreshing: boolean;
  error: string | null;
  revision: number;
  lastUpdated: string | null;
  notice: string | null;
  dismissNotice: () => void;
  refresh: () => void;
  addProject: () => Promise<boolean>;
  removeProject: (id: string) => Promise<void>;
}

const DevelopaaContext = createContext<DevelopaaContextValue | null>(null);

export function DevelopaaProvider({ children }: { children: ReactNode }) {
  const [api, setApi] = useState<ApiClient | null>(null);
  const [dashboard, setDashboard] = useState<DashboardSnapshot | null>(null);
  const [runtime, setRuntime] = useState<RuntimeStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);
  const [lastUpdated, setLastUpdated] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const noticeTimer = useRef<number | undefined>(undefined);

  useEffect(() => {
    let cancelled = false;
    void createApi().then((client) => {
      if (!cancelled) {
        setApi(client);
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
    setNotice(message);
    if (noticeTimer.current !== undefined) {
      window.clearTimeout(noticeTimer.current);
    }
    noticeTimer.current = window.setTimeout(() => {
      setNotice(null);
      noticeTimer.current = undefined;
    }, 4_500);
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

  useEffect(() => {
    return () => {
      if (noticeTimer.current !== undefined) {
        window.clearTimeout(noticeTimer.current);
      }
    };
  }, []);

  const refresh = useCallback(() => {
    void load(true);
  }, [load]);

  const addProject = useCallback(async (): Promise<boolean> => {
    if (!api) return false;
    const { open } = await import("@tauri-apps/plugin-dialog");
    const selected = await open({ directory: true, multiple: false, title: "Select project directory" });
    if (typeof selected !== "string") return false;
    await api.registerProject(selected);
    announce("Project added to Developaa");
    await load(false);
    return true;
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

  const dismissNotice = useCallback(() => {
    setNotice(null);
    if (noticeTimer.current !== undefined) {
      window.clearTimeout(noticeTimer.current);
      noticeTimer.current = undefined;
    }
  }, []);

  const value = useMemo<DevelopaaContextValue>(
    () => ({
      api,
      dashboard,
      runtime,
      loading,
      refreshing,
      error,
      revision,
      lastUpdated,
      notice,
      dismissNotice,
      refresh,
      addProject,
      removeProject,
    }),
    [
      api,
      dashboard,
      runtime,
      loading,
      refreshing,
      error,
      revision,
      lastUpdated,
      notice,
      dismissNotice,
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
