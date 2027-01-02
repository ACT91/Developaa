import {
  Activity,
  AlertTriangle,
  Box,
  CircleStop,
  ExternalLink,
  Play,
  RefreshCw,
  RotateCcw,
  Terminal,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";

import { useConfirmDialog } from "../components/ConfirmDialogProvider";
import { EmptyState } from "../components/EmptyState";
import { ErrorState } from "../components/ErrorState";
import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { StatStrip } from "../components/StatStrip";
import { Alert, AlertDescription } from "../components/ui/alert";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Spinner } from "../components/ui/spinner";
import { Checkbox } from "../components/ui/checkbox";
import { Input } from "../components/ui/input";
import { Label } from "../components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../components/ui/select";
import { ToggleGroup, ToggleGroupItem } from "../components/ui/toggle-group";
import { relativeTime } from "../lib/format";
import {
  exitDetail,
  portOpenLabel,
  portsForService,
  uniqueServicePorts,
} from "../lib/services";
import type { ServicePort } from "../lib/services";
import type {
  ContainerAction,
  ContainerInfo,
  HttpHealthResult,
  PersistedServiceLogLine,
  ServiceLogSettings,
  View,
} from "../lib/types";
import { cn } from "../lib/utils";
import { useDevelopaa } from "../state/DevelopaaProvider";
import { useWorkspaceTools } from "../state/WorkspaceToolsProvider";

interface ServicesViewProps {
  query: string;
  onNavigate: (view: View) => void;
  onOpenProject: (id: string) => void;
}

export function ServicesView({
  query,
  onNavigate,
  onOpenProject,
}: ServicesViewProps) {
  const {
    dashboard,
    api,
    loading,
    error: dashboardError,
    refresh,
  } = useDevelopaa();
  const { confirm } = useConfirmDialog();
  const {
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
    portsError,
    refreshPorts,
  } = useWorkspaceTools();
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [logPid, setLogPid] = useState<"all" | number>("all");
  const [logSource, setLogSource] = useState<"session" | "persisted">("session");
  const [logSettings, setLogSettings] = useState<ServiceLogSettings | null>(
    null
  );
  const [persistedLogs, setPersistedLogs] = useState<
    PersistedServiceLogLine[]
  >([]);
  const [persistedWorkspace, setPersistedWorkspace] = useState<string>("all");
  const [persistedBusy, setPersistedBusy] = useState(false);
  const [persistedError, setPersistedError] = useState<string | null>(null);
  const [containers, setContainers] = useState<ContainerInfo[] | null>(null);
  const [containersBusy, setContainersBusy] = useState(false);
  const [containersError, setContainersError] = useState<string | null>(null);
  const [containerNotice, setContainerNotice] = useState<string | null>(null);
  const [containerActionBusy, setContainerActionBusy] = useState<string | null>(
    null
  );
  const [probeUrl, setProbeUrl] = useState("");
  const [probeBusy, setProbeBusy] = useState(false);
  const [probeError, setProbeError] = useState<string | null>(null);
  const [probeResult, setProbeResult] = useState<HttpHealthResult | null>(null);

  const projects = dashboard?.projects ?? [];
  const normalized = query.trim().toLowerCase();
  const projectNames = useMemo(
    () => new Map(projects.map((project) => [project.id, project.name])),
    [projects]
  );
  const persistedLive = api?.live === true;

  useEffect(() => {
    for (const project of projects) {
      void loadEnvironment(project.id);
    }
  }, [projects, loadEnvironment]);

  const loadPersistedLogs = useCallback(async () => {
    if (!api?.live) {
      return;
    }
    setPersistedBusy(true);
    try {
      setPersistedLogs(await api.listPersistedServiceLogs());
      setPersistedError(null);
    } catch (caught) {
      setPersistedError(
        caught instanceof Error ? caught.message : String(caught)
      );
    } finally {
      setPersistedBusy(false);
    }
  }, [api]);

  useEffect(() => {
    if (!api?.live) {
      return;
    }
    let cancelled = false;
    void api
      .getServiceLogSettings()
      .then((settings) => {
        if (!cancelled) {
          setLogSettings(settings);
        }
      })
      .catch((caught) => {
        if (!cancelled) {
          setPersistedError(
            caught instanceof Error ? caught.message : String(caught)
          );
        }
      });
    void api
      .listPersistedServiceLogs()
      .then((lines) => {
        if (!cancelled) {
          setPersistedLogs(lines);
        }
      })
      .catch((caught) => {
        if (!cancelled) {
          setPersistedError(
            caught instanceof Error ? caught.message : String(caught)
          );
        }
      });
    return () => {
      cancelled = true;
    };
  }, [api]);

  const sessionLogCount = logs.length;
  useEffect(() => {
    if (
      logSource !== "persisted" ||
      !logSettings?.enabled ||
      !persistedLive
    ) {
      return;
    }
    const timer = window.setTimeout(() => {
      void loadPersistedLogs();
    }, 900);
    return () => window.clearTimeout(timer);
  }, [
    logSource,
    logSettings?.enabled,
    sessionLogCount,
    persistedLive,
    loadPersistedLogs,
  ]);

  const togglePersistence = async (enabled: boolean) => {
    if (!api?.live) {
      return;
    }
    setPersistedBusy(true);
    setPersistedError(null);
    try {
      const settings = await api.setServiceLogPersistence(enabled);
      setLogSettings(settings);
      if (enabled) {
        void loadPersistedLogs();
      }
    } catch (caught) {
      setPersistedError(
        caught instanceof Error ? caught.message : String(caught)
      );
    } finally {
      setPersistedBusy(false);
    }
  };

  const clearPersistedLogs = async (workspaceId?: string) => {
    if (!api?.live) {
      return;
    }
    const scope = workspaceId
      ? (projectNames.get(workspaceId) ?? workspaceId)
      : "all workspaces";
    if (
      !(await confirm({
        title: "Delete persisted service logs?",
        description: `Delete persisted service logs for ${scope}? This cannot be undone and does not affect the live session output.`,
        confirmLabel: "Delete logs",
        destructive: true,
      }))
    ) {
      return;
    }
    setPersistedBusy(true);
    setPersistedError(null);
    try {
      await api.clearPersistedServiceLogs(workspaceId);
      await loadPersistedLogs();
    } catch (caught) {
      setPersistedError(
        caught instanceof Error ? caught.message : String(caught)
      );
    } finally {
      setPersistedBusy(false);
    }
  };

  const loadContainers = async () => {
    if (!api?.live) {
      return;
    }
    setContainersBusy(true);
    setContainersError(null);
    try {
      setContainers(await api.listContainers());
    } catch (caught) {
      setContainersError(
        caught instanceof Error ? caught.message : String(caught)
      );
    } finally {
      setContainersBusy(false);
    }
  };

  const probeHealth = async () => {
    if (!api?.live) {
      return;
    }
    const url = probeUrl.trim();
    if (!url) {
      setProbeError("Enter an HTTP or HTTPS health URL.");
      setProbeResult(null);
      return;
    }
    setProbeBusy(true);
    setProbeError(null);
    setProbeResult(null);
    try {
      setProbeResult(await api.probeServiceHttp(url));
    } catch (caught) {
      setProbeError(
        caught instanceof Error ? caught.message : String(caught)
      );
    } finally {
      setProbeBusy(false);
    }
  };

  const runContainerAction = async (
    container: ContainerInfo,
    action: ContainerAction
  ) => {
    if (!api?.live) {
      return;
    }
    const confirmation =
      action === "stop"
        ? `Stop container ${container.name} (${container.id})? Docker will request a graceful stop with a 10-second timeout. This contacts the configured Docker daemon/context, which may be remote, and changes runtime state.`
        : action === "restart"
          ? `Restart container ${container.name} (${container.id})? Docker will stop it with a 10-second timeout and start it again. This contacts the configured Docker daemon/context, which may be remote, and changes runtime state.`
          : `Start container ${container.name} (${container.id})? This contacts the configured Docker daemon/context, which may be remote, and changes runtime state.`;
    if (
      !(await confirm({
        title: `${action === "stop" ? "Stop" : action === "restart" ? "Restart" : "Start"} container?`,
        description: confirmation,
        confirmLabel:
          action === "stop"
            ? "Stop container"
            : action === "restart"
              ? "Restart container"
              : "Start container",
        destructive: action === "stop",
      }))
    ) {
      return;
    }
    const key = `${action}:${container.id}`;
    setContainerActionBusy(key);
    setContainersError(null);
    setContainerNotice(null);
    try {
      const result = await api.controlContainer(action, container.id);
      setContainerNotice(
        `Docker accepted ${result.action} for ${container.name} (${result.containerId}). Refreshing the container snapshot.`
      );
      await loadContainers();
    } catch (caught) {
      setContainersError(
        caught instanceof Error ? caught.message : String(caught)
      );
    } finally {
      setContainerActionBusy(null);
    }
  };

  const visibleContainers = useMemo(() => {
    if (!containers) {
      return [];
    }
    if (!normalized) {
      return containers;
    }
    return containers.filter((container) => {
      const projectName = container.workspaceId
        ? (projectNames.get(container.workspaceId) ?? "")
        : "";
      return [
        container.name,
        container.image,
        container.state,
        container.status,
        container.ports,
        container.composeProject ?? "",
        container.composeService ?? "",
        projectName,
      ]
        .join(" ")
        .toLowerCase()
        .includes(normalized);
    });
  }, [containers, normalized, projectNames]);

  const taskGroups = useMemo(
    () =>
      projects
        .map((project) => {
          const entry = environments[project.id];
          const available = entry?.data?.tasks ?? [];
          const visible = normalized
            ? available.filter((task) =>
                [
                  project.name,
                  project.language,
                  project.framework,
                  task.id,
                  task.label,
                  task.command,
                  task.source,
                  task.runner,
                ]
                  .filter(Boolean)
                  .some((value) => value!.toLowerCase().includes(normalized))
              )
            : available;
          return { project, entry, tasks: visible, total: available.length };
        })
        .filter((group) => group.total > 0 || group.entry?.loading),
    [projects, environments, normalized]
  );

  const taskCount = projects.reduce(
    (sum, project) =>
      sum + (environments[project.id]?.data?.tasks.length ?? 0),
    0
  );
  const failedExits = serviceExits.filter((serviceExit) => !serviceExit.success);
  const latestFailure = failedExits[0];
  const runningProjectCount = new Set(services.map((service) => service.workspaceId))
    .size;
  const visibleLogs =
    logPid === "all" ? logs : logs.filter((line) => line.pid === logPid);
  const visiblePersistedLogs =
    persistedWorkspace === "all"
      ? persistedLogs
      : persistedLogs.filter((line) => line.workspaceId === persistedWorkspace);
  const persistedScopeLabel =
    persistedWorkspace === "all"
      ? "all workspaces"
      : (projectNames.get(persistedWorkspace) ?? persistedWorkspace);
  const processes = normalized
    ? services.filter((service) => {
        const projectName = projectNames.get(service.workspaceId) ?? "";
        return [projectName, service.script, String(service.pid)]
          .join(" ")
          .toLowerCase()
          .includes(normalized);
      })
    : services;
  const orphanedCount = processes.filter(
    (service) => service.state === "orphaned"
  ).length;
  const runningCount = processes.length - orphanedCount;
  const logProcessOptions = useMemo(() => {
    const options = new Map<number, string>();
    for (const service of services) {
      options.set(service.pid, service.script);
    }
    for (const exit of serviceExits) {
      if (!options.has(exit.pid)) {
        options.set(exit.pid, exit.script);
      }
    }
    for (const line of logs) {
      if (!options.has(line.pid)) {
        options.set(line.pid, "process");
      }
    }
    return Array.from(options, ([pid, script]) => ({ pid, script })).sort(
      (left, right) => left.pid - right.pid
    );
  }, [services, serviceExits, logs]);

  const start = async (workspaceId: string, taskId: string) => {
    const key = `${workspaceId}:${taskId}`;
    setBusy(key);
    setError(null);
    try {
      await startService(workspaceId, taskId);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setBusy(null);
    }
  };

  const openPort = async (port: ServicePort) => {
    if (!api?.live) {
      return;
    }
    const key = `port:${port.address}:${port.port}`;
    setBusy(key);
    setError(null);
    try {
      await api.openServiceUrl(port.address, port.port);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setBusy(null);
    }
  };

  const restart = async (pid: number) => {
    setBusy(`pid:${pid}`);
    setError(null);
    try {
      await restartService(pid);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setBusy(null);
    }
  };

  const stop = async (pid: number) => {
    setBusy(`pid:${pid}`);
    setError(null);
    try {
      await stopService(pid);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setBusy(null);
    }
  };

  const dismissOrphan = async (pid: number) => {
    if (
      !(await confirm({
        title: "Dismiss orphaned service?",
        description: `Dismiss tracking for PID ${pid}? This will not terminate any process. Continue only after verifying that no related process is still running.`,
        confirmLabel: "Dismiss tracking",
        destructive: true,
      }))
    ) {
      return;
    }
    setBusy(`pid:${pid}`);
    setError(null);
    try {
      await dismissOrphanedService(pid);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setBusy(null);
    }
  };

  if (!dashboard) {
    return (
      <div className="page p-3">
        <h1 className="sr-only">Services and process output</h1>
        {dashboardError ? (
          <ErrorState
            title="Could not load services"
            message={dashboardError}
            onRetry={refresh}
          />
        ) : loading ? (
          <LoadingState label="Connecting to the local service manager…" />
        ) : (
          <ErrorState
            title="Services unavailable"
            message="No workspace data is available from the local runtime."
            onRetry={refresh}
          />
        )}
      </div>
    );
  }

  return (
    <div className="page mx-auto flex w-full max-w-[1600px] flex-col gap-3 px-[18px] pt-[14px] pb-[22px]">
      <header className="flex flex-wrap items-end justify-between gap-3">
        <div className="min-w-0">
          <h1 className="text-[15px] font-semibold tracking-tight">
            Services and process output
          </h1>
          <p className="mt-0.5 text-[11px] text-muted-foreground">
            Start discovered project tasks with their detected package manager
            or manifest adapter (npm, pnpm, Yarn, Bun, Cargo, Go, Make,
            Composer), monitor or restart managed processes, open attributed
            local listeners, read session or opt-in persisted output, run
            explicit HTTP health probes, and inspect or control containers with
            confirmation.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <Button
            variant="outline"
            size="sm"
            disabled={servicesLoading || !api?.live}
            title={!api?.live ? "Requires the desktop runtime" : undefined}
            onClick={() => { void refreshServices(); void refreshPorts(); }}
          >
            {servicesLoading ? (
              <Spinner className="size-3" />
            ) : (
              <RefreshCw aria-hidden="true" size={12} />
            )}
            Sync processes
          </Button>
          <Button
            variant="outline"
            size="sm"
            onClick={() => onNavigate({ name: "environment" })}
          >
            Reference environment
          </Button>
        </div>
      </header>

      <StatStrip
        band
        items={[
          {
            label: "Running processes",
            value: services.length,
            tone: services.length > 0 ? "success" : "default",
            detail: `${runningProjectCount} ${
              runningProjectCount === 1 ? "workspace" : "workspaces"
            }`,
          },
          {
            label: "Runnable tasks",
            value: taskCount,
            detail: "manifests",
          },
          {
            label: "Managed by",
            value: api?.live ? "Local engine" : "Runtime required",
            tone: api?.live ? "success" : "warning",
            detail: "this session",
          },
          {
            label: "Captured output",
            value: logs.length,
            detail: "lines",
          },
        ]}
      />

      {servicesError || portsError || error ? (
        <div className="flex flex-wrap items-center gap-3">
          <Alert variant="destructive" className="min-w-0 flex-1">
            <AlertDescription>{error ?? servicesError ?? portsError}</AlertDescription>
          </Alert>
          {error ? (
            <Button
              variant="outline"
              size="sm"
              onClick={() => setError(null)}
            >
              Dismiss
            </Button>
          ) : servicesError ? (
            <Button
              variant="outline"
              size="sm"
              disabled={!api?.live}
              onClick={() => void refreshServices()}
            >
              Retry
            </Button>
          ) : (
            <Button
              variant="outline"
              size="sm"
              disabled={!api?.live}
              onClick={() => void refreshPorts()}
            >
              Retry
            </Button>
          )}
        </div>
      ) : null}

      {latestFailure ? (
        <Alert variant="destructive">
          <AlertTriangle aria-hidden="true" size={13} className="shrink-0" />
          <AlertDescription className="flex flex-wrap items-center justify-between gap-2">
            <span>
              <strong className="font-medium">{latestFailure.script}</strong> in{" "}
              {projectNames.get(latestFailure.workspaceId) ??
                latestFailure.workspaceId}{" "}
              {exitDetail(latestFailure)}
              {failedExits.length > 1
                ? ` · ${failedExits.length} task failures this session`
                : " · session log retained below"}
              .
            </span>
            <Button
              variant="outline"
              size="sm"
              className="h-6"
              onClick={() => clearServiceExits()}
            >
              Dismiss failures
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}

      <div className="grid grid-cols-[minmax(320px,0.85fr)_minmax(0,1.4fr)] gap-3 max-[1180px]:grid-cols-1">
        <Panel
          title="Managed processes"
          meta={`${runningCount} running${orphanedCount ? ` · ${orphanedCount} orphaned` : ""}`}
          flush
        >
          {processes.length === 0 ? (
            <EmptyState
              icon={Activity}
              title="No managed process is running for the current filter."
              description="Start a task from the catalog to create one."
            />
          ) : (
            <ul className="divide-y divide-line">
              {processes.map((service) => {
                const orphaned = service.state === "orphaned";
                const outputCount = logs.filter(
                  (line) => line.pid === service.pid
                ).length;
                const servicePorts = uniqueServicePorts(
                  portsForService(ports, service)
                );
                const listening = servicePorts.map((port) => port.port);
                const health = orphaned
                  ? {
                      label: "Health unknown",
                      className:
                        "border-warning/30 bg-warning/10 text-warning",
                      title:
                        "Termination was not confirmed, so process liveness and listener state are unknown.",
                    }
                  : portsError
                    ? {
                        label: "Listener check unavailable",
                        className:
                          "border-warning/30 bg-warning/10 text-warning",
                        title: portsError,
                      }
                    : listening.length > 0
                      ? {
                          label: `Listening on :${listening.join(", :")}`,
                          className:
                            "border-success/30 bg-success/10 text-success",
                          title:
                            "Process is tracked and a local TCP listener owned by this managed process tree was observed in the latest port refresh.",
                        }
                      : {
                          label: "No listener observed",
                          className: "border-line bg-raised text-muted-foreground",
                          title:
                            "Process is alive. No local TCP listener matched this managed process or its descendants in the latest refresh.",
                        };
                return (
                  <li
                    key={service.pid}
                    className="flex items-start gap-3 px-3 py-2.5"
                  >
                    <span
                      aria-hidden="true"
                      className={cn(
                        "mt-1.5 size-1.5 shrink-0 rounded-full",
                        orphaned ? "bg-warning" : "bg-success"
                      )}
                    />
                    <div className="min-w-0 flex-1">
                      <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
                        <span className="max-w-full truncate text-[11px] font-medium">
                          {service.script}
                        </span>
                        <span className="shrink-0 rounded-[3px] border border-line bg-raised px-1.5 py-px font-mono text-[9px] text-muted-foreground">
                          PID {service.pid}
                        </span>
                        {orphaned ? (
                          <span className="shrink-0 rounded-[3px] border border-warning/30 bg-warning/10 px-1.5 py-px font-mono text-[9px] text-warning">
                            ORPHANED
                          </span>
                        ) : null}
                        <span
                          className={cn(
                            "shrink-0 rounded-[3px] border px-1.5 py-px font-mono text-[9px]",
                            health.className
                          )}
                        >
                          {health.label}
                          <span className="sr-only"> — {health.title}</span>
                        </span>
                        {!orphaned
                          ? servicePorts.map((entry) => (
                              <Button
                                key={entry.port}
                                variant="outline"
                                size="sm"
                                className="h-5 gap-1 px-1.5 text-[9.5px]"
                                disabled={
                                  !api?.live ||
                                  busy ===
                                    `port:${entry.address}:${entry.port}`
                                }
                                title={
                                  !api?.live
                                    ? "Requires the desktop runtime"
                                    : `Open ${portOpenLabel(entry)} in the default browser`
                                }
                                onClick={() => void openPort(entry)}
                              >
                                <ExternalLink size={9} aria-hidden="true" />
                                Open :{entry.port}
                              </Button>
                            ))
                          : null}
                      </div>
                      <div className="mt-0.5 flex min-w-0 items-center gap-1.5 text-[10px] text-faint">
                        <Button
                          variant="link"
                          size="sm"
                          className="h-auto p-0 text-[10px] min-w-0 truncate text-faint"
                          onClick={() => onOpenProject(service.workspaceId)}
                        >
                          {projectNames.get(service.workspaceId) ?? service.workspaceId}
                        </Button>
                        <span>·</span>
                        <span>started {relativeTime(service.startedAt)}</span>
                        <span>·</span>
                        <span>{outputCount} lines</span>
                      </div>
                      {orphaned ? (
                        <p className="mt-1 text-[10px] text-warning">
                          Developaa could not confirm process termination. Retry
                          or verify PID {service.pid} in your operating system.
                        </p>
                      ) : null}
                    </div>
                    <div className="flex shrink-0 flex-col gap-1">
                      {!orphaned ? (
                        <Button
                          variant="outline"
                          size="sm"
                          className="h-6"
                          disabled={busy === `pid:${service.pid}` || !api?.live}
                          onClick={() => void restart(service.pid)}
                          title={
                            !api?.live
                              ? "Requires the desktop runtime"
                              : "Stop this process tree and launch the same declared task again."
                          }
                        >
                          <RotateCcw size={11} aria-hidden="true" />
                          Restart
                        </Button>
                      ) : null}
                      <Button
                        variant="outline"
                        size="sm"
                        className="h-6 hover:border-destructive/40 hover:text-destructive"
                        disabled={busy === `pid:${service.pid}`}
                        onClick={() => void stop(service.pid)}
                      >
                        <CircleStop size={11} aria-hidden="true" />
                        {orphaned ? "Retry stop" : "Stop"}
                      </Button>
                      {orphaned ? (
                        <Button
                          variant="outline"
                          size="sm"
                          className="h-6 border-warning/30 text-warning hover:bg-warning/10"
                          disabled={busy === `pid:${service.pid}`}
                          onClick={() => void dismissOrphan(service.pid)}
                        >
                          Dismiss tracking
                        </Button>
                      ) : null}
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
          {serviceExits.length > 0 ? (
            <div className="border-t border-line">
              <div className="flex items-center justify-between bg-raised/40 px-3 py-1.5 text-[9.5px] font-medium tracking-[0.06em] text-faint uppercase">
                <span>Recent exits · this session</span>
                <span className="flex items-center gap-2">
                  {serviceExits.length}
                  <Button
                    variant="ghost"
                    size="sm"
                    className="h-5 px-1.5 text-[9.5px]"
                    onClick={() => clearServiceExits()}
                  >
                    Clear exits
                  </Button>
                </span>
              </div>
              <ul className="divide-y divide-line/70">
                {serviceExits.slice(0, 8).map((exit, index) => {
                  const detail = exitDetail(exit);
                  return (
                    <li
                      key={`${exit.pid}-${exit.finishedAt}-${index}`}
                      className="flex items-center gap-2 px-3 py-1.5 text-[10px]"
                    >
                      <span
                        aria-hidden="true"
                        className={cn(
                          "size-1.5 shrink-0 rounded-full",
                          exit.success ? "bg-success" : "bg-destructive"
                        )}
                      />
                      <span className="min-w-0 truncate font-medium">
                        {exit.script}
                      </span>
                      <span
                        className="min-w-0 shrink truncate text-[9px] text-faint"
                        title={projectNames.get(exit.workspaceId) ?? exit.workspaceId}
                      >
                        {projectNames.get(exit.workspaceId) ?? exit.workspaceId}
                      </span>
                      <span className="shrink-0 font-mono text-[9px] text-faint">
                        PID {exit.pid}
                      </span>
                      <span
                        className={cn(
                          "ml-auto shrink-0 font-mono text-[9px]",
                          exit.success ? "text-success" : "text-destructive"
                        )}
                      >
                        {detail}
                      </span>
                      <span className="shrink-0 text-[9px] text-faint">
                        {relativeTime(exit.finishedAt)}
                      </span>
                    </li>
                  );
                })}
              </ul>
            </div>
          ) : null}
        </Panel>

        <Panel
          title="Runnable tasks"
          meta={`${projects.length} workspaces`}
          flush
        >
          {taskGroups.length === 0 ? (
            <EmptyState
              icon={Terminal}
              title="No project tasks match this view."
              description="Tasks are discovered at each project root from package.json (with the detected npm, pnpm, Yarn, or Bun manager), Cargo.toml, go.mod, Makefile, and composer.json."
              action={
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => onNavigate({ name: "environment" })}
                >
                  Inspect environment
                </Button>
              }
            />
          ) : (
            <div className="divide-y divide-line">
              {taskGroups.map(({ project, entry, tasks: projectTasks, total }) => (
                <section key={project.id}>
                  <Button
                    variant="ghost"
                    className="flex w-full h-auto items-center gap-2 bg-raised/40 px-3 py-1.5 justify-start text-left"
                    onClick={() => onOpenProject(project.id)}
                  >
                    <span className="min-w-0 truncate text-[10.5px] font-medium">{project.name}</span>
                    <span className="shrink-0 text-[9.5px] text-faint">{project.framework ?? project.language}</span>
                    <span className="ml-auto shrink-0 text-[9.5px] text-faint">{total} {total === 1 ? "task" : "tasks"}</span>
                  </Button>
                  {entry?.loading && projectTasks.length === 0 ? (
                    <p className="px-3 py-2 text-[10.5px] text-muted-foreground">
                      Reading project manifests…
                    </p>
                  ) : projectTasks.length === 0 ? (
                    <p className="px-3 py-2 text-[10.5px] text-muted-foreground">
                      No matching tasks.
                    </p>
                  ) : (
                    <ul className="divide-y divide-line/70">
                      {projectTasks.map((task) => {
                        const running = services.some(
                          (service) =>
                            service.workspaceId === project.id &&
                            service.script === task.id
                        );
                        const key = `${project.id}:${task.id}`;
                        return (
                          <li
                            key={task.id}
                            className="flex items-center gap-3 px-3 py-2"
                          >
                            <span
                              className="w-28 shrink-0 truncate font-mono text-[10px] text-foreground"
                              title={task.label}
                            >
                              {task.label}
                            </span>
                            <span className="shrink-0 rounded-[3px] border border-line bg-raised px-1.5 py-px font-mono text-[9px] text-muted-foreground">
                              {task.source}
                            </span>
                            <code
                              className="min-w-0 flex-1 truncate font-mono text-[10px] text-muted-foreground"
                              title={task.command}
                            >
                              {task.command}
                            </code>
                            <Button
                              size="sm"
                              variant={running ? "outline" : "default"}
                              className={cn("h-6 shrink-0", running && "border-success/30 bg-success/10 text-success hover:bg-success/20")}
                              disabled={running || busy === key || !api?.live}
                              onClick={() => void start(project.id, task.id)}
                              title={
                                !api?.live
                                  ? "Requires the desktop runtime"
                                  : running
                                    ? "This task already has a managed process."
                                    : `Start ${task.label}`
                              }
                            >
                              {busy === key ? (
                                <Spinner className="size-3" aria-hidden="true" />
                              ) : running ? (
                                <><span aria-hidden="true" className="size-1 rounded-full bg-success" />Running</>
                              ) : (
                                <><Play size={10} aria-hidden="true" />Start</>
                              )}
                            </Button>
                          </li>
                        );
                      })}
                    </ul>
                  )}
                </section>
              ))}
            </div>
          )}
        </Panel>
      </div>

      <section className="rounded-lg border border-line bg-surface px-3 py-2.5">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="flex min-w-0 flex-1 items-start gap-2">
            <Checkbox
              id="persist-service-logs"
              className="mt-0.5 shrink-0"
              checked={logSettings?.enabled ?? false}
              disabled={!api?.live || persistedBusy || logSettings === null}
              onCheckedChange={(checked) => void togglePersistence(!!checked)}
            />
            <div className="min-w-0">
              <Label htmlFor="persist-service-logs" className="text-[11px] font-medium">
                Persist managed service output locally
              </Label>
              <p className="mt-0.5 max-w-[900px] text-[10px] leading-relaxed text-muted-foreground">
                Off by default. Keeps up to{" "}
                {logSettings?.maxLinesPerWorkspace ?? 500} lines and{" "}
                {Math.round(
                  (logSettings?.maxBytesPerWorkspace ?? 256 * 1024) / 1024
                )}{" "}
                KiB per workspace in local app data, truncates lines at{" "}
                {Math.round((logSettings?.maxLineBytes ?? 8 * 1024) / 1024)}{" "}
                KiB, and redacts credential-like values before writing. Nothing
                is uploaded. Persisted logs are stored unencrypted; turning this
                off stops new writes but does not delete existing logs.
                Removing a project deletes its persisted logs.
              </p>
              {!api?.live ? (
                <p className="mt-1 text-[10px] text-faint">
                  Persisted output requires the desktop runtime.
                </p>
              ) : logSettings === null && !persistedError ? (
                <p className="mt-1 text-[10px] text-faint">
                  Loading the saved logging preference…
                </p>
              ) : null}
            </div>
          </div>
          <div className="flex shrink-0 items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              className="h-6"
              disabled={!api?.live}
              title={!api?.live ? "Requires the desktop runtime" : undefined}
              onClick={() => { setLogSource("persisted"); void loadPersistedLogs(); }}
            >
              View persisted
            </Button>
            <Button
              variant="outline"
              size="sm"
              className="h-6 hover:border-destructive/40 hover:text-destructive"
              disabled={!api?.live || persistedBusy || persistedLogs.length === 0}
              title={!api?.live ? "Requires the desktop runtime" : undefined}
              onClick={() => void clearPersistedLogs()}
            >
              Clear all persisted logs
            </Button>
          </div>
        </div>
        {persistedError ? (
          <Alert variant="destructive" className="mt-2">
            <AlertDescription>{persistedError}</AlertDescription>
          </Alert>
        ) : null}
      </section>

      <Panel
        title="Process output"
        meta={
          logSource === "session"
            ? `${visibleLogs.length} lines · in-memory session`
            : `${visiblePersistedLogs.length} lines · ${persistedScopeLabel} · local disk`
        }
        action={
          <div className="flex items-center gap-2">
            <ToggleGroup
              type="single"
              value={logSource}
              onValueChange={(v) => {
                if (!v) return;
                setLogSource(v as "session" | "persisted");
                if (v === "persisted") void loadPersistedLogs();
              }}
              className="rounded-[4px] border border-line bg-surface p-0.5 gap-0"
            >
              <ToggleGroupItem value="session" aria-pressed={logSource === "session"} className="h-6 rounded-[3px] px-2 text-[10px] data-[state=on]:bg-raised">
                Session
              </ToggleGroupItem>
              <ToggleGroupItem value="persisted" aria-pressed={logSource === "persisted"} className="h-6 rounded-[3px] px-2 text-[10px] data-[state=on]:bg-raised">
                Persisted{logSettings?.enabled ? "" : " (off)"}
              </ToggleGroupItem>
            </ToggleGroup>
            {logSource === "session" ? (
              <>
                <Select
                  value={String(logPid)}
                  onValueChange={(v) => setLogPid(v === "all" ? "all" : Number(v))}
                >
                  <SelectTrigger className="h-6 w-[180px] text-[10px]" aria-label="Filter process output">
                    <SelectValue placeholder="All processes" />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="all">All processes</SelectItem>
                    {logProcessOptions.map(({ pid, script }) => (
                      <SelectItem key={pid} value={String(pid)}>{script} · PID {pid}</SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <Button variant="ghost" size="sm" className="h-6" disabled={logs.length === 0} onClick={() => clearLogs()}>
                  Clear
                </Button>
              </>
            ) : (
              <>
                <Select value={persistedWorkspace} onValueChange={setPersistedWorkspace}>
                  <SelectTrigger className="h-6 w-[180px] text-[10px]" aria-label="Filter persisted output by workspace">
                    <SelectValue placeholder="All workspaces" />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="all">All workspaces</SelectItem>
                    {projects.map((project) => (
                      <SelectItem key={project.id} value={project.id}>{project.name}</SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <Button variant="ghost" size="sm" className="h-6" disabled={persistedBusy || !api?.live} onClick={() => void loadPersistedLogs()}>
                  {persistedBusy ? "Refreshing…" : "Refresh"}
                </Button>
                {persistedWorkspace !== "all" ? (
                  <Button variant="ghost" size="sm" className="h-6 hover:text-destructive" disabled={persistedBusy || visiblePersistedLogs.length === 0} onClick={() => void clearPersistedLogs(persistedWorkspace)}>
                    Clear workspace
                  </Button>
                ) : null}
              </>
            )}
          </div>
        }
        flush
      >
        <div
          className="h-[260px] overflow-auto bg-[#111417] p-3 font-mono text-[10.5px] leading-[1.7] text-[#c9d1d9]"
          role="log"
          aria-label={
            logSource === "session"
              ? "Service process output"
              : "Persisted service output"
          }
        >
          {logSource === "session" ? (
            visibleLogs.length === 0 ? (
              <p className="text-[#7d8590]">
                Process output appears here after a managed script starts.
                Developaa captures stdout and stderr while the desktop
                application is open. This session view stays in memory; when
                local persistence is enabled above, sanitized lines are also
                written to local app data.
              </p>
            ) : (
              visibleLogs.map((line, index) => (
                <div
                  key={`${line.pid}-${line.at}-${index}`}
                  className="flex gap-2 whitespace-pre-wrap"
                >
                  <span className="shrink-0 text-[#6e7681]">
                    {new Date(line.at).toLocaleTimeString(undefined, {
                      hour: "2-digit",
                      minute: "2-digit",
                      second: "2-digit",
                    })}
                  </span>
                  <span
                    className={cn(
                      "shrink-0",
                      line.stream === "stderr"
                        ? "text-[#f48771]"
                        : "text-[#4fc1ff]"
                    )}
                  >
                    [{line.pid}]
                  </span>
                  <span className="min-w-0">{line.line}</span>
                </div>
              ))
            )
          ) : visiblePersistedLogs.length === 0 ? (
            <p className="text-[#7d8590]">
              {logSettings?.enabled
                ? "No persisted service output matches this filter yet. New stdout and stderr lines are written here while persistence is enabled."
                : "Local persistence is off. Enable it above to retain sanitized output across restarts; existing persisted logs remain visible here until cleared."}
            </p>
          ) : (
            visiblePersistedLogs.map((line, index) => (
              <div
                key={`${line.workspaceId}-${line.pid}-${line.at}-${index}`}
                className="flex gap-2 whitespace-pre-wrap"
              >
                <span className="shrink-0 text-[#6e7681]">
                  {new Date(line.at).toLocaleTimeString(undefined, {
                    hour: "2-digit",
                    minute: "2-digit",
                    second: "2-digit",
                  })}
                </span>
                <span className="shrink-0 text-[#d2a8ff]">
                  [{line.script} ·{" "}
                  {projectNames.get(line.workspaceId) ?? line.workspaceId} ·
                  PID {line.pid}]
                </span>
                <span
                  className={cn(
                    "min-w-0",
                    line.stream === "stderr" && "text-[#f48771]"
                  )}
                >
                  {line.line}
                </span>
              </div>
            ))
          )}
        </div>
      </Panel>

      <Panel
        title="HTTP health probe"
        meta="explicit · one request · session-only"
        flush
      >
        <div className="border-b border-line bg-raised/30 px-3 py-2 text-[10px] leading-relaxed text-muted-foreground">
          Sends one explicit HTTP GET to the exact URL below. Redirects are not
          followed, the connection times out after 5 seconds, and at most 64 KiB
          of the response body is read and discarded. Nothing is persisted,
          logged, or probed automatically. The URL must not contain credentials.
        </div>
        <div className="flex flex-wrap items-center gap-2 px-3 py-2.5">
          <Input
            type="url"
            aria-label="HTTP health URL"
            className="h-7 min-w-[260px] flex-1 font-mono text-[10.5px]"
            placeholder="http://127.0.0.1:3000/health"
            value={probeUrl}
            disabled={probeBusy || !api?.live}
            onChange={(event) => setProbeUrl(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") { event.preventDefault(); void probeHealth(); }
            }}
          />
          <Button
            variant="outline"
            size="sm"
            disabled={probeBusy || !api?.live}
            title={!api?.live ? "Requires the desktop runtime" : undefined}
            onClick={() => void probeHealth()}
          >
            <Activity size={11} aria-hidden="true" className={probeBusy ? "animate-pulse" : undefined} />
            {probeBusy ? "Probing…" : "Send GET probe"}
          </Button>
          {!api?.live ? (
            <span className="text-[10px] text-faint">
              Probing requires the desktop runtime.
            </span>
          ) : null}
        </div>
        {probeError ? (
          <Alert variant="destructive" className="mx-3 mb-2 py-2 text-[10.5px]">
            <AlertDescription className="text-[10.5px]">
              {probeError}
            </AlertDescription>
          </Alert>
        ) : null}
        {probeResult ? (
          <Alert
            variant={
              probeResult.healthy
                ? "success"
                : probeResult.status >= 300 && probeResult.status < 400
                  ? "warning"
                  : "destructive"
            }
            className="flex flex-wrap items-center gap-2 rounded-none border-x-0 border-b-0 border-t px-3 py-2 text-[10.5px]"
          >
            <Badge
              variant="outline"
              className={cn(
                "h-auto rounded-[3px] border px-1.5 py-px font-mono text-[9px] font-medium",
                probeResult.healthy
                  ? "border-success/30 bg-success/10 text-success"
                  : probeResult.status >= 300 && probeResult.status < 400
                    ? "border-warning/30 bg-warning/10 text-warning"
                    : "border-destructive/30 bg-destructive/10 text-destructive"
              )}
            >
              {probeResult.healthy
                ? "HEALTHY"
                : probeResult.status >= 300 && probeResult.status < 400
                  ? "REDIRECT NOT FOLLOWED"
                  : "UNHEALTHY"}
            </Badge>
            <span className="font-mono text-foreground">
              HTTP {probeResult.status}
              {probeResult.statusText ? ` ${probeResult.statusText}` : ""}
            </span>
            <span className="text-muted-foreground">
              {probeResult.durationMs} ms
            </span>
            <span className="text-faint">
              checked {relativeTime(probeResult.checkedAt)}
            </span>
          </Alert>
        ) : null}
      </Panel>

      <Panel
        title="Containers"
        meta={
          containers === null
            ? "not inspected"
            : `${visibleContainers.length} shown · session snapshot`
        }
        action={
          <Button
            variant="outline"
            size="sm"
            className="h-6"
            disabled={containersBusy || !api?.live}
            title={!api?.live ? "Requires the desktop runtime" : undefined}
            onClick={() => void loadContainers()}
          >
            {containersBusy ? (
              <Spinner className="size-[11px]" />
            ) : (
              <RefreshCw aria-hidden="true" size={11} />
            )}
            {containers === null ? "Inspect containers" : "Refresh containers"}
          </Button>
        }
        flush
      >
        <div className="border-b border-line bg-raised/30 px-3 py-2 text-[10px] leading-relaxed text-muted-foreground">
          Explicit inspection uses the installed Docker CLI and its configured
          daemon; Developaa never runs containers automatically. Listing queries
          the latest 100 containers. Start, stop, and restart appear only for
          the inspected container and require confirmation; they run fixed
          Docker CLI arguments with no shell, a 20-second wait, no container
          logs, and no Compose launch. Compose attribution requires the compose
          working directory to match a registered project root exactly; other
          containers are shown unassigned. If your Docker context points to a
          remote daemon, these actions contact it.
        </div>
        {containersError ? (
          <div className="flex flex-wrap items-center gap-3 p-3">
            <Alert variant="destructive" className="min-w-0 flex-1">
              <AlertDescription>{containersError}</AlertDescription>
            </Alert>
            <Button
              variant="outline"
              size="sm"
              disabled={containersBusy || !api?.live}
              onClick={() => void loadContainers()}
            >
              Retry
            </Button>
          </div>
        ) : null}
        {containerNotice ? (
          <Alert className="rounded-none border-x-0 border-b-0 border-t border-line bg-transparent px-3 py-2 text-[10.5px]">
            <AlertDescription className="text-[10.5px] text-muted-foreground">
              {containerNotice}
            </AlertDescription>
          </Alert>
        ) : null}
        {containers === null && !containersError ? (
          <EmptyState
            icon={Box}
            title="Containers are not inspected automatically."
            description={
              api?.live
                ? "Run the explicit check to list Docker containers and match Compose working directories to registered projects."
                : "Container inspection requires the desktop runtime."
            }
            action={
              <Button
                variant="outline"
                size="sm"
                disabled={containersBusy || !api?.live}
                onClick={() => void loadContainers()}
              >
                Inspect containers
              </Button>
            }
          />
        ) : containers !== null && visibleContainers.length === 0 ? (
          <EmptyState
            icon={Box}
            title={containers.length === 0 ? "No containers reported." : "No containers match the current filter."}
            description={
              containers.length === 0
                ? "Docker reported no containers for the configured daemon."
                : "Adjust the filter to inspect other containers."
            }
            action={
              <Button
                variant="outline"
                size="sm"
                disabled={containersBusy || !api?.live}
                onClick={() => void loadContainers()}
              >
                Refresh containers
              </Button>
            }
          />
        ) : containers !== null ? (
          <ul className="divide-y divide-line">
            {visibleContainers.map((container) => {
              const workspaceId = container.workspaceId;
              const projectName = workspaceId
                ? projectNames.get(workspaceId)
                : undefined;
              const running = container.state === "running";
              const transitioning =
                container.state === "paused" ||
                container.state === "restarting";
              const canStart = ["created", "exited", "dead"].includes(
                container.state
              );
              const canStop = ["running", "paused", "restarting"].includes(
                container.state
              );
              const canRestart = running;
              const actionsDisabled =
                containerActionBusy !== null || containersBusy || !api?.live;
              return (
                <li
                  key={container.id}
                  className="flex items-start gap-3 px-3 py-2.5"
                >
                  <span
                    aria-hidden="true"
                    className={cn(
                      "mt-1.5 size-1.5 shrink-0 rounded-full",
                      running
                        ? "bg-success"
                        : transitioning
                          ? "bg-warning"
                          : "bg-faint"
                    )}
                  />
                  <div className="min-w-0 flex-1">
                    <div className="flex min-w-0 flex-wrap items-center gap-2">
                      <span className="truncate text-[11px] font-medium">
                        {container.name}
                      </span>
                      <span className="shrink-0 rounded-[3px] border border-line bg-raised px-1.5 py-px font-mono text-[9px] text-muted-foreground">
                        {container.state.toUpperCase()}
                      </span>
                      <span className="min-w-0 truncate font-mono text-[9.5px] text-faint">
                        {container.id}
                      </span>
                    </div>
                    <div className="mt-0.5 flex min-w-0 flex-wrap items-center gap-1.5 text-[10px] text-faint">
                      <span className="truncate font-mono">
                        {container.image}
                      </span>
                      {container.status ? (
                        <>
                          <span>·</span>
                          <span>{container.status}</span>
                        </>
                      ) : null}
                    </div>
                    {container.ports ? (
                      <p
                        className="mt-0.5 truncate font-mono text-[9.5px] text-muted-foreground"
                        title={container.ports}
                      >
                        {container.ports}
                      </p>
                    ) : null}
                    <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[10px] text-faint">
                      {workspaceId && projectName ? (
                        <Button
                          variant="link"
                          size="sm"
                          className="h-auto p-0 text-[10px] truncate text-faint"
                          onClick={() => onOpenProject(workspaceId)}
                        >
                          {projectName}
                        </Button>
                      ) : (
                        <span>Unassigned to a registered project</span>
                      )}
                      {container.composeProject ? (
                        <>
                          <span>·</span>
                          <span>
                            compose {container.composeProject}
                            {container.composeService
                              ? ` / ${container.composeService}`
                              : ""}
                          </span>
                        </>
                      ) : null}
                    </div>
                  </div>
                  {canStart || canStop || canRestart ? (
                    <div className="flex shrink-0 flex-col gap-1">
                      {canStart ? (
                        <Button
                          variant="outline"
                          size="sm"
                          className="h-6 hover:border-success/40 hover:text-success"
                          disabled={actionsDisabled}
                          title={
                            !api?.live
                              ? "Requires the desktop runtime"
                              : "Confirm before starting this container with the Docker CLI."
                          }
                          onClick={() => void runContainerAction(container, "start")}
                        >
                          <Play size={10} aria-hidden="true" />
                          {containerActionBusy === `start:${container.id}` ? "Starting…" : "Start"}
                        </Button>
                      ) : null}
                      {canRestart ? (
                        <Button
                          variant="outline"
                          size="sm"
                          className="h-6"
                          disabled={actionsDisabled}
                          title={
                            !api?.live
                              ? "Requires the desktop runtime"
                              : "Confirm before restarting this container with the Docker CLI."
                          }
                          onClick={() => void runContainerAction(container, "restart")}
                        >
                          <RotateCcw size={10} aria-hidden="true" />
                          {containerActionBusy === `restart:${container.id}` ? "Restarting…" : "Restart"}
                        </Button>
                      ) : null}
                      {canStop ? (
                        <Button
                          variant="outline"
                          size="sm"
                          className="h-6 hover:border-destructive/40 hover:text-destructive"
                          disabled={actionsDisabled}
                          title={
                            !api?.live
                              ? "Requires the desktop runtime"
                              : "Confirm before stopping this container with the Docker CLI."
                          }
                          onClick={() => void runContainerAction(container, "stop")
                          }
                        >
                          <CircleStop size={10} aria-hidden="true" />
                          {containerActionBusy === `stop:${container.id}` ? "Stopping…" : "Stop"}
                        </Button>
                      ) : null}
                    </div>
                  ) : null}
                </li>
              );
            })}
          </ul>
        ) : null}
      </Panel>
    </div>
  );
}
