import {
  Activity,
  CircleStop,
  Play,
  RefreshCw,
  RotateCcw,
  Terminal,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";

import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { StatStrip } from "../components/StatStrip";
import { relativeTime } from "../lib/format";
import type { View } from "../lib/types";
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

  const projects = dashboard?.projects ?? [];
  const normalized = query.trim().toLowerCase();
  const projectNames = useMemo(
    () => new Map(projects.map((project) => [project.id, project.name])),
    [projects]
  );

  useEffect(() => {
    for (const project of projects) {
      void loadEnvironment(project.id);
    }
  }, [projects, loadEnvironment]);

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
            processes, and read their session-only output.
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

      <Panel
        title="Process output"
        meta={`${visibleLogs.length} lines · captured this session`}
        action={
          <div className="flex items-center gap-2">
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
          </div>
        }
        flush
      >
        <div
          className="h-[260px] overflow-auto bg-[#111417] p-3 font-mono text-[10.5px] leading-[1.7] text-[#c9d1d9]"
          role="log"
          aria-label="Service process output"
        >
          {visibleLogs.length === 0 ? (
            <p className="text-[#7d8590]">
              Process output appears here after a managed script starts.
              Developaa captures stdout and stderr while the desktop
              application is open; output is not persisted to disk.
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
                    line.stream === "stderr" ? "text-[#f48771]" : "text-[#4fc1ff]"
                  )}
                >
                  [{line.pid}]
                </span>
                <span className="min-w-0">{line.line}</span>
              </div>
            ))
          )}
        </div>
      </Panel>
    </div>
  );
}
