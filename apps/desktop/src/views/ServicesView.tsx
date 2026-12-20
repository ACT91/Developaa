import {
  Activity,
  Box,
  CircleStop,
  Play,
  RefreshCw,
  RotateCcw,
  Terminal,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";

import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { StatStrip } from "../components/StatStrip";
import { relativeTime } from "../lib/format";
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
  const { dashboard, api } = useDevelopaa();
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
      !window.confirm(
        `Delete persisted service logs for ${scope}? This cannot be undone and does not affect the live session output.`
      )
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
    if (!window.confirm(confirmation)) {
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

  const scripts = useMemo(
    () =>
      projects
        .map((project) => {
          const entry = environments[project.id];
          const available = entry?.data?.scripts ?? [];
          const visible = normalized
            ? available.filter((script) =>
                [project.name, project.language, project.framework, script.name, script.command]
                  .filter(Boolean)
                  .some((value) => value!.toLowerCase().includes(normalized))
              )
            : available;
          return { project, entry, scripts: visible, total: available.length };
        })
        .filter((group) => group.total > 0 || group.entry?.loading),
    [projects, environments, normalized]
  );

  const scriptCount = projects.reduce(
    (sum, project) =>
      sum + (environments[project.id]?.data?.scripts.length ?? 0),
    0
  );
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

  const start = async (workspaceId: string, script: string) => {
    const key = `${workspaceId}:${script}`;
    setBusy(key);
    setError(null);
    try {
      await startService(workspaceId, script);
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
      !window.confirm(
        `Dismiss tracking for PID ${pid}? This will not terminate any process. Continue only after verifying that no related process is still running.`
      )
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
        <LoadingState label="Connecting to the local service manager…" />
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
            Start declared project scripts, monitor or restart managed
            processes, read session or opt-in persisted output, run explicit
            HTTP health probes, and inspect or control containers with
            confirmation.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button
            type="button"
            className="inline-flex h-7 items-center gap-1.5 rounded-[4px] border border-line bg-surface px-2 text-[10.5px] text-muted-foreground hover:bg-raised hover:text-foreground disabled:opacity-50"
            disabled={servicesLoading || !api?.live}
            onClick={() => {
              void refreshServices();
              void refreshPorts();
            }}
          >
            <RefreshCw
              size={12}
              className={servicesLoading ? "animate-spin" : undefined}
            />
            Sync processes
          </button>
          <button
            type="button"
            className="inline-flex h-7 items-center gap-1.5 rounded-[4px] border border-line bg-surface px-2 text-[10.5px] text-muted-foreground hover:bg-raised hover:text-foreground"
            onClick={() => onNavigate({ name: "environment" })}
          >
            Reference environment
          </button>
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
            label: "Declared scripts",
            value: scriptCount,
            detail: "package.json",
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
        <div
          role="alert"
          className="rounded border border-destructive/30 bg-destructive/5 p-3 text-[11px] text-destructive"
        >
          {error ?? servicesError ?? portsError}
        </div>
      ) : null}

      <div className="grid grid-cols-[minmax(320px,0.85fr)_minmax(0,1.4fr)] gap-3 max-[1040px]:grid-cols-1">
        <Panel
          title="Managed processes"
          meta={`${runningCount} running${orphanedCount ? ` · ${orphanedCount} orphaned` : ""}`}
          flush
        >
          {processes.length === 0 ? (
            <div className="px-4 py-8 text-center">
              <Activity
                size={20}
                strokeWidth={1.5}
                className="mx-auto text-faint"
              />
              <p className="mt-2 text-[11px] text-muted-foreground">
                No managed process is running for the current filter.
              </p>
              <p className="mt-1 text-[10px] text-faint">
                Start a script from the catalog to create one.
              </p>
            </div>
          ) : (
            <ul className="divide-y divide-line">
              {processes.map((service) => {
                const orphaned = service.state === "orphaned";
                const outputCount = logs.filter(
                  (line) => line.pid === service.pid
                ).length;
                const listening = ports
                  .filter((port) => port.pid === service.pid)
                  .map((port) => port.port);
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
                            "Process is tracked and an exact-PID local TCP listener was observed in the latest port refresh.",
                        }
                      : {
                          label: "No listener observed",
                          className: "border-line bg-raised text-muted-foreground",
                          title:
                            "Process is alive. No local TCP listener matched this exact PID in the latest refresh; child processes with other PIDs are not attributed.",
                        };
                return (
                  <li
                    key={service.pid}
                    className="flex items-start gap-3 px-3 py-2.5"
                  >
                    <span
                      className={cn(
                        "mt-1.5 size-1.5 shrink-0 rounded-full",
                        orphaned ? "bg-warning" : "bg-success"
                      )}
                    />
                    <div className="min-w-0 flex-1">
                      <div className="flex min-w-0 items-center gap-2">
                        <span className="truncate text-[11px] font-medium">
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
                          title={health.title}
                        >
                          {health.label}
                        </span>
                      </div>
                      <div className="mt-0.5 flex min-w-0 items-center gap-1.5 text-[10px] text-faint">
                        <button
                          type="button"
                          className="min-w-0 truncate hover:text-info hover:underline"
                          onClick={() => onOpenProject(service.workspaceId)}
                        >
                          {projectNames.get(service.workspaceId) ??
                            service.workspaceId}
                        </button>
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
                        <button
                          type="button"
                          className="inline-flex h-6 items-center justify-center gap-1 rounded-[4px] border border-line px-2 text-[10px] text-muted-foreground hover:bg-raised hover:text-foreground disabled:opacity-50"
                          disabled={
                            busy === `pid:${service.pid}` || !api?.live
                          }
                          onClick={() => void restart(service.pid)}
                          title="Stop this process tree and launch the same declared script again."
                        >
                          <RotateCcw size={11} />
                          Restart
                        </button>
                      ) : null}
                      <button
                        type="button"
                        className="inline-flex h-6 items-center justify-center gap-1 rounded-[4px] border border-line px-2 text-[10px] text-muted-foreground hover:border-destructive/40 hover:text-destructive disabled:opacity-50"
                        disabled={busy === `pid:${service.pid}`}
                        onClick={() => void stop(service.pid)}
                      >
                        <CircleStop size={11} />
                        {orphaned ? "Retry stop" : "Stop"}
                      </button>
                      {orphaned ? (
                        <button
                          type="button"
                          className="h-6 rounded-[4px] border border-warning/30 px-2 text-[10px] text-warning hover:bg-warning/10 disabled:opacity-50"
                          disabled={busy === `pid:${service.pid}`}
                          onClick={() => void dismissOrphan(service.pid)}
                        >
                          Dismiss tracking
                        </button>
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
                <span>{serviceExits.length}</span>
              </div>
              <ul className="divide-y divide-line/70">
                {serviceExits.slice(0, 5).map((exit, index) => {
                  const detail = exit.success
                    ? "exited 0"
                    : exit.code !== null
                      ? `exit code ${exit.code}`
                      : exit.signal !== null
                        ? `signal ${exit.signal}`
                        : "failed";
                  return (
                    <li
                      key={`${exit.pid}-${exit.finishedAt}-${index}`}
                      className="flex items-center gap-2 px-3 py-1.5 text-[10px]"
                    >
                      <span
                        className={cn(
                          "size-1.5 shrink-0 rounded-full",
                          exit.success ? "bg-success" : "bg-destructive"
                        )}
                      />
                      <span className="min-w-0 truncate font-medium">
                        {exit.script}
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
          title="Declared scripts"
          meta={`${projects.length} workspaces`}
          flush
        >
          {scripts.length === 0 ? (
            <div className="px-4 py-8 text-center">
              <Terminal
                size={20}
                strokeWidth={1.5}
                className="mx-auto text-faint"
              />
              <p className="mt-2 text-[11px] text-muted-foreground">
                No package scripts match this view.
              </p>
              <p className="mt-1 text-[10px] text-faint">
                Service launch currently supports npm scripts declared in
                package.json.
              </p>
            </div>
          ) : (
            <div className="divide-y divide-line">
              {scripts.map(({ project, entry, scripts: projectScripts, total }) => (
                <section key={project.id}>
                  <button
                    type="button"
                    className="flex w-full items-center gap-2 bg-raised/40 px-3 py-1.5 text-left hover:bg-raised"
                    onClick={() => onOpenProject(project.id)}
                  >
                    <span className="min-w-0 truncate text-[10.5px] font-medium">
                      {project.name}
                    </span>
                    <span className="shrink-0 text-[9.5px] text-faint">
                      {project.framework ?? project.language}
                    </span>
                    <span className="ml-auto shrink-0 text-[9.5px] text-faint">
                      {total} {total === 1 ? "script" : "scripts"}
                    </span>
                  </button>
                  {entry?.loading && projectScripts.length === 0 ? (
                    <p className="px-3 py-2 text-[10.5px] text-muted-foreground">
                      Reading package scripts…
                    </p>
                  ) : projectScripts.length === 0 ? (
                    <p className="px-3 py-2 text-[10.5px] text-muted-foreground">
                      No matching scripts.
                    </p>
                  ) : (
                    <ul className="divide-y divide-line/70">
                      {projectScripts.map((script) => {
                        const running = services.some(
                          (service) =>
                            service.workspaceId === project.id &&
                            service.script === script.name
                        );
                        const key = `${project.id}:${script.name}`;
                        return (
                          <li
                            key={script.name}
                            className="flex items-center gap-3 px-3 py-2"
                          >
                            <span className="w-24 shrink-0 truncate font-mono text-[10px] text-foreground">
                              {script.name}
                            </span>
                            <code
                              className="min-w-0 flex-1 truncate font-mono text-[10px] text-muted-foreground"
                              title={script.command}
                            >
                              {script.command}
                            </code>
                            <button
                              type="button"
                              className={cn(
                                "inline-flex h-6 shrink-0 items-center gap-1 rounded-[4px] px-2 text-[10px] font-medium",
                                running
                                  ? "border border-success/30 bg-success/10 text-success"
                                  : "bg-primary text-primary-foreground hover:opacity-90",
                                busy === key && "opacity-50"
                              )}
                              disabled={running || busy === key || !api?.live}
                              onClick={() => void start(project.id, script.name)}
                              title={
                                running
                                  ? "This script already has a managed process."
                                  : `Start ${script.name}`
                              }
                            >
                              {running ? (
                                <>
                                  <span className="size-1 rounded-full bg-success" />
                                  Running
                                </>
                              ) : (
                                <>
                                  <Play size={10} />
                                  Start
                                </>
                              )}
                            </button>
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
            <input
              id="persist-service-logs"
              type="checkbox"
              className="mt-0.5 size-3.5 shrink-0 accent-[var(--primary)]"
              checked={logSettings?.enabled ?? false}
              disabled={!api?.live || persistedBusy || logSettings === null}
              onChange={(event) =>
                void togglePersistence(event.target.checked)
              }
            />
            <div className="min-w-0">
              <label
                htmlFor="persist-service-logs"
                className="text-[11px] font-medium"
              >
                Persist managed service output locally
              </label>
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
            </div>
          </div>
          <div className="flex shrink-0 items-center gap-2">
            <button
              type="button"
              className="inline-flex h-6 items-center rounded-[4px] border border-line bg-raised px-2 text-[10px] text-muted-foreground hover:bg-overlay hover:text-foreground disabled:opacity-50"
              disabled={!api?.live}
              onClick={() => {
                setLogSource("persisted");
                void loadPersistedLogs();
              }}
            >
              View persisted
            </button>
            <button
              type="button"
              className="inline-flex h-6 items-center rounded-[4px] border border-line px-2 text-[10px] text-muted-foreground hover:border-destructive/40 hover:text-destructive disabled:opacity-50"
              disabled={!api?.live || persistedBusy || persistedLogs.length === 0}
              onClick={() => void clearPersistedLogs()}
            >
              Clear all persisted logs
            </button>
          </div>
        </div>
        {persistedError ? (
          <p role="alert" className="mt-2 text-[10px] text-destructive">
            {persistedError}
          </p>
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
            <div className="flex rounded-[4px] border border-line bg-surface p-0.5">
              <button
                type="button"
                className={cn(
                  "h-5 rounded-[3px] px-2 text-[10px]",
                  logSource === "session"
                    ? "bg-raised text-foreground"
                    : "text-muted-foreground hover:text-foreground"
                )}
                onClick={() => setLogSource("session")}
              >
                Session
              </button>
              <button
                type="button"
                className={cn(
                  "h-5 rounded-[3px] px-2 text-[10px]",
                  logSource === "persisted"
                    ? "bg-raised text-foreground"
                    : "text-muted-foreground hover:text-foreground"
                )}
                onClick={() => {
                  setLogSource("persisted");
                  void loadPersistedLogs();
                }}
              >
                Persisted{logSettings?.enabled ? "" : " (off)"}
              </button>
            </div>
            {logSource === "session" ? (
              <>
                <select
                  aria-label="Filter process output"
                  className="h-6 rounded-[4px] border border-line bg-surface px-1.5 text-[10px] text-foreground outline-none"
                  value={String(logPid)}
                  onChange={(event) =>
                    setLogPid(
                      event.target.value === "all"
                        ? "all"
                        : Number(event.target.value)
                    )
                  }
                >
                  <option value="all">All processes</option>
                  {logProcessOptions.map(({ pid, script }) => (
                    <option key={pid} value={pid}>
                      {script} · PID {pid}
                    </option>
                  ))}
                </select>
                <button
                  type="button"
                  className="text-[10px] text-muted-foreground hover:text-foreground disabled:opacity-50"
                  disabled={logs.length === 0}
                  onClick={clearLogs}
                >
                  Clear
                </button>
              </>
            ) : (
              <>
                <select
                  aria-label="Filter persisted output by workspace"
                  className="h-6 rounded-[4px] border border-line bg-surface px-1.5 text-[10px] text-foreground outline-none"
                  value={persistedWorkspace}
                  onChange={(event) =>
                    setPersistedWorkspace(event.target.value)
                  }
                >
                  <option value="all">All workspaces</option>
                  {projects.map((project) => (
                    <option key={project.id} value={project.id}>
                      {project.name}
                    </option>
                  ))}
                </select>
                <button
                  type="button"
                  className="text-[10px] text-muted-foreground hover:text-foreground disabled:opacity-50"
                  disabled={persistedBusy || !api?.live}
                  onClick={() => void loadPersistedLogs()}
                >
                  {persistedBusy ? "Refreshing…" : "Refresh"}
                </button>
                {persistedWorkspace !== "all" ? (
                  <button
                    type="button"
                    className="text-[10px] text-muted-foreground hover:text-destructive disabled:opacity-50"
                    disabled={persistedBusy || visiblePersistedLogs.length === 0}
                    onClick={() => void clearPersistedLogs(persistedWorkspace)}
                  >
                    Clear workspace
                  </button>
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
          <input
            type="url"
            aria-label="HTTP health URL"
            className="h-7 min-w-[260px] flex-1 rounded-[4px] border border-line bg-surface px-2 font-mono text-[10.5px] text-foreground outline-none placeholder:text-faint focus:border-info/60"
            placeholder="http://127.0.0.1:3000/health"
            value={probeUrl}
            disabled={probeBusy || !api?.live}
            onChange={(event) => setProbeUrl(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                void probeHealth();
              }
            }}
          />
          <button
            type="button"
            className="inline-flex h-7 items-center gap-1.5 rounded-[4px] border border-line bg-surface px-2.5 text-[10.5px] text-muted-foreground hover:bg-raised hover:text-foreground disabled:opacity-50"
            disabled={probeBusy || !api?.live}
            onClick={() => void probeHealth()}
          >
            <Activity
              size={11}
              className={probeBusy ? "animate-pulse" : undefined}
            />
            {probeBusy ? "Probing…" : "Send GET probe"}
          </button>
        </div>
        {probeError ? (
          <p role="alert" className="px-3 pb-2 text-[10.5px] text-destructive">
            {probeError}
          </p>
        ) : null}
        {probeResult ? (
          <div
            role="status"
            className="flex flex-wrap items-center gap-2 border-t border-line px-3 py-2 text-[10.5px]"
          >
            <span
              className={cn(
                "rounded-[3px] border px-1.5 py-px font-mono text-[9px]",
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
            </span>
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
          </div>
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
          <button
            type="button"
            className="inline-flex h-6 items-center gap-1.5 rounded-[4px] border border-line bg-surface px-2 text-[10px] text-muted-foreground hover:bg-raised hover:text-foreground disabled:opacity-50"
            disabled={containersBusy || !api?.live}
            onClick={() => void loadContainers()}
          >
            <RefreshCw
              size={11}
              className={containersBusy ? "animate-spin" : undefined}
            />
            {containers === null ? "Inspect containers" : "Refresh containers"}
          </button>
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
          <p role="alert" className="px-3 py-2 text-[10.5px] text-destructive">
            {containersError}
          </p>
        ) : null}
        {containerNotice ? (
          <p
            role="status"
            className="border-t border-line px-3 py-2 text-[10.5px] text-muted-foreground"
          >
            {containerNotice}
          </p>
        ) : null}
        {containers === null && !containersError ? (
          <div className="px-4 py-7 text-center">
            <Box
              size={20}
              strokeWidth={1.5}
              className="mx-auto text-faint"
            />
            <p className="mt-2 text-[11px] text-muted-foreground">
              Containers are not inspected automatically.
            </p>
            <p className="mt-1 text-[10px] text-faint">
              Run the explicit check to list Docker containers and match
              Compose working directories to registered projects.
            </p>
          </div>
        ) : containers !== null && visibleContainers.length === 0 ? (
          <p className="px-3 py-4 text-[10.5px] text-muted-foreground">
            {containers.length === 0
              ? "Docker reported no containers for the configured daemon."
              : "No containers match the current filter."}
          </p>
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
                        <button
                          type="button"
                          className="truncate hover:text-info hover:underline"
                          onClick={() => onOpenProject(workspaceId)}
                        >
                          {projectName}
                        </button>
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
                        <button
                          type="button"
                          className="inline-flex h-6 items-center justify-center gap-1 rounded-[4px] border border-line px-2 text-[10px] text-muted-foreground hover:border-success/40 hover:text-success disabled:opacity-50"
                          disabled={actionsDisabled}
                          title="Confirm before starting this container with the Docker CLI."
                          onClick={() =>
                            void runContainerAction(container, "start")
                          }
                        >
                          <Play size={10} />
                          {containerActionBusy === `start:${container.id}`
                            ? "Starting…"
                            : "Start"}
                        </button>
                      ) : null}
                      {canRestart ? (
                        <button
                          type="button"
                          className="inline-flex h-6 items-center justify-center gap-1 rounded-[4px] border border-line px-2 text-[10px] text-muted-foreground hover:bg-raised hover:text-foreground disabled:opacity-50"
                          disabled={actionsDisabled}
                          title="Confirm before restarting this container with the Docker CLI."
                          onClick={() =>
                            void runContainerAction(container, "restart")
                          }
                        >
                          <RotateCcw size={10} />
                          {containerActionBusy === `restart:${container.id}`
                            ? "Restarting…"
                            : "Restart"}
                        </button>
                      ) : null}
                      {canStop ? (
                        <button
                          type="button"
                          className="inline-flex h-6 items-center justify-center gap-1 rounded-[4px] border border-line px-2 text-[10px] text-muted-foreground hover:border-destructive/40 hover:text-destructive disabled:opacity-50"
                          disabled={actionsDisabled}
                          title="Confirm before stopping this container with the Docker CLI."
                          onClick={() =>
                            void runContainerAction(container, "stop")
                          }
                        >
                          <CircleStop size={10} />
                          {containerActionBusy === `stop:${container.id}`
                            ? "Stopping…"
                            : "Stop"}
                        </button>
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
