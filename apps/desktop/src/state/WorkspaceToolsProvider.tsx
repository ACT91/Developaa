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

import type {
  EnvironmentSnapshot,
  ListeningPort,
  ManagedService,
  ServiceEvent,
  ServiceExit,
  ServiceLogLine,
} from "../lib/types";
import { useDevelopaa } from "./DevelopaaProvider";

interface EnvironmentEntry {
  data: EnvironmentSnapshot | null;
  loading: boolean;
  error: string | null;
  checkedAt: string | null;
}

interface WorkspaceToolsValue {
  environments: Record<string, EnvironmentEntry>;
  loadEnvironment: (workspaceId: string, force?: boolean) => Promise<void>;
  services: ManagedService[];
  serviceExits: ServiceExit[];
  logs: ServiceLogLine[];
  servicesLoading: boolean;
  servicesError: string | null;
  startService: (workspaceId: string, script: string) => Promise<number>;
  restartService: (pid: number) => Promise<number>;
  stopService: (pid: number) => Promise<void>;
  dismissOrphanedService: (pid: number) => Promise<void>;
  clearLogs: (workspaceId?: string) => void;
  clearServiceExits: (workspaceId?: string) => void;
  refreshServices: () => Promise<void>;
  ports: ListeningPort[];
  portsLoading: boolean;
  portsError: string | null;
  refreshPorts: () => Promise<void>;
}

const WorkspaceToolsContext = createContext<WorkspaceToolsValue | null>(null);

const MAX_LOG_LINES = 4_000;
const MAX_SERVICE_EXITS = 20;

function upsertService(
  current: ManagedService[],
  service: ManagedService
): ManagedService[] {
  const next = current.filter((item) => item.pid !== service.pid);
  next.push(service);
  return next.sort((left, right) => left.pid - right.pid);
}

export function WorkspaceToolsProvider({ children }: { children: ReactNode }) {
  const { api } = useDevelopaa();
  const [environments, setEnvironments] = useState<
    Record<string, EnvironmentEntry>
  >({});
  const [services, setServices] = useState<ManagedService[]>([]);
  const [serviceExits, setServiceExits] = useState<ServiceExit[]>([]);
  const [logs, setLogs] = useState<ServiceLogLine[]>([]);
  const [servicesLoading, setServicesLoading] = useState(false);
  const [servicesError, setServicesError] = useState<string | null>(null);
  const [ports, setPorts] = useState<ListeningPort[]>([]);
  const [portsLoading, setPortsLoading] = useState(false);
  const [portsError, setPortsError] = useState<string | null>(null);
  const environmentsRef = useRef(environments);
  const inflight = useRef(new Set<string>());

  useEffect(() => {
    environmentsRef.current = environments;
  }, [environments]);

  const loadEnvironment = useCallback(
    async (workspaceId: string, force = false) => {
      if (!api) {
        return;
      }
      if (
        inflight.current.has(workspaceId) ||
        (!force && environmentsRef.current[workspaceId]?.data)
      ) {
        return;
      }
      inflight.current.add(workspaceId);
      setEnvironments((current) => ({
        ...current,
        [workspaceId]: {
          data: current[workspaceId]?.data ?? null,
          loading: true,
          error: null,
          checkedAt: current[workspaceId]?.checkedAt ?? null,
        },
      }));
      try {
        const data = await api.inspectEnvironment(workspaceId);
        setEnvironments((current) => ({
          ...current,
          [workspaceId]: {
            data,
            loading: false,
            error: null,
            checkedAt: new Date().toISOString(),
          },
        }));
      } catch (caught) {
        setEnvironments((current) => ({
          ...current,
          [workspaceId]: {
            data: current[workspaceId]?.data ?? null,
            loading: false,
            error: caught instanceof Error ? caught.message : String(caught),
            checkedAt: current[workspaceId]?.checkedAt ?? null,
          },
        }));
      } finally {
        inflight.current.delete(workspaceId);
      }
    },
    [api]
  );

  const refreshServices = useCallback(async () => {
    if (!api) {
      return;
    }
    setServicesLoading(true);
    try {
      const active = await api.listManagedServices();
      setServices(active);
      setServicesError(null);
    } catch (caught) {
      setServicesError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setServicesLoading(false);
    }
  }, [api]);

  const refreshPorts = useCallback(async () => {
    if (!api?.live) {
      return;
    }
    setPortsLoading(true);
    try {
      setPorts(await api.listListeningPorts());
      setPortsError(null);
    } catch (caught) {
      setPortsError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setPortsLoading(false);
    }
  }, [api]);

  useEffect(() => {
    if (!api) {
      return;
    }
    void refreshServices();
    const timer = window.setInterval(() => {
      void refreshServices();
    }, 3_000);
    return () => window.clearInterval(timer);
  }, [api, refreshServices]);

  useEffect(() => {
    if (!api?.live) {
      return;
    }
    void refreshPorts();
    const timer = window.setInterval(() => {
      void refreshPorts();
    }, 8_000);
    return () => window.clearInterval(timer);
  }, [api, refreshPorts]);

  useEffect(() => {
    if (!api?.live || !("__TAURI_INTERNALS__" in window)) {
      return;
    }
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void import("@tauri-apps/api/event")
      .then(({ listen }) =>
        listen<ServiceEvent>("developaa://service", ({ payload }) => {
          if (payload.type === "started") {
            setServices((current) =>
              upsertService(current, {
                pid: payload.pid,
                workspaceId: payload.workspaceId,
                script: payload.script,
                startedAt: payload.startedAt,
                state: "running",
              })
            );
            return;
          }
          if (payload.type === "exited") {
            setServices((current) =>
              current.filter((item) => item.pid !== payload.pid)
            );
            const exit: ServiceExit = {
              pid: payload.pid,
              workspaceId: payload.workspaceId,
              script: payload.script,
              startedAt: payload.startedAt,
              finishedAt: payload.finishedAt,
              success: payload.success,
              code: payload.code,
              signal: payload.signal,
            };
            setServiceExits((current) =>
              [exit, ...current].slice(0, MAX_SERVICE_EXITS)
            );
            void refreshPorts();
            return;
          }
          setLogs((current) => {
            const next = [
              ...current,
              {
                pid: payload.pid,
                workspaceId: payload.workspaceId,
                script: payload.script,
                stream: payload.stream,
                line: payload.line,
                at: new Date().toISOString(),
              },
            ];
            return next.length > MAX_LOG_LINES
              ? next.slice(next.length - MAX_LOG_LINES)
              : next;
          });
        })
      )
      .then((stop) => {
        if (disposed) {
          stop();
        } else {
          unlisten = stop;
        }
      })
      .catch(() => undefined);
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [api, refreshPorts]);

  const startService = useCallback(
    async (workspaceId: string, script: string) => {
      if (!api) {
        throw new Error("The desktop runtime is required to start services.");
      }
      const pid = await api.startScript(workspaceId, script);
      setServices((current) =>
        upsertService(current, {
          pid,
          workspaceId,
          script,
          startedAt: new Date().toISOString(),
          state: "running",
        })
      );
      void refreshPorts();
      return pid;
    },
    [api, refreshPorts]
  );

  const restartService = useCallback(
    async (pid: number) => {
      if (!api) {
        throw new Error("The desktop runtime is required to restart services.");
      }
      const newPid = await api.restartScript(pid);
      setServices((current) => {
        const previous = current.find((item) => item.pid === pid);
        if (!previous) {
          return current;
        }
        return upsertService(
          current.filter((item) => item.pid !== pid && item.pid !== newPid),
          {
            ...previous,
            pid: newPid,
            startedAt: new Date().toISOString(),
            state: "running",
          }
        );
      });
      void refreshPorts();
      return newPid;
    },
    [api, refreshPorts]
  );

  const stopService = useCallback(
    async (pid: number) => {
      if (!api) {
        throw new Error("The desktop runtime is required to stop services.");
      }
      await api.stopScript(pid);
      setServices((current) => current.filter((item) => item.pid !== pid));
      void refreshPorts();
    },
    [api, refreshPorts]
  );

  const dismissOrphanedService = useCallback(
    async (pid: number) => {
      if (!api) {
        throw new Error("The desktop runtime is required to manage services.");
      }
      await api.dismissOrphanedService(pid);
      setServices((current) => current.filter((item) => item.pid !== pid));
    },
    [api]
  );

  const clearLogs = useCallback((workspaceId?: string) => {
    setLogs((current) =>
      workspaceId
        ? current.filter((line) => line.workspaceId !== workspaceId)
        : []
    );
  }, []);

  const clearServiceExits = useCallback((workspaceId?: string) => {
    setServiceExits((current) =>
      workspaceId
        ? current.filter((exit) => exit.workspaceId !== workspaceId)
        : []
    );
  }, []);

  const value = useMemo<WorkspaceToolsValue>(
    () => ({
      environments,
      loadEnvironment,
      services,
      serviceExits,
      logs,
      servicesLoading,
      servicesError,
      startService,
      restartService,
      stopService,
      dismissOrphanedService,
      clearLogs,
      clearServiceExits,
      refreshServices,
      ports,
      portsLoading,
      portsError,
      refreshPorts,
    }),
    [
      environments,
      loadEnvironment,
      services,
      serviceExits,
      logs,
      servicesLoading,
      servicesError,
      startService,
      restartService,
      stopService,
      dismissOrphanedService,
      clearLogs,
      clearServiceExits,
      refreshServices,
      ports,
      portsLoading,
      portsError,
      refreshPorts,
    ]
  );

  return (
    <WorkspaceToolsContext.Provider value={value}>
      {children}
    </WorkspaceToolsContext.Provider>
  );
}

export function useWorkspaceTools(): WorkspaceToolsValue {
  const value = useContext(WorkspaceToolsContext);
  if (!value) {
    throw new Error(
      "useWorkspaceTools must be used within WorkspaceToolsProvider"
    );
  }
  return value;
}
