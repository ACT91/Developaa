import {
  AlertTriangle,
  CircleStop,
  ExternalLink,
  Play,
  RotateCcw,
  Trash2,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";

import { useConfirmDialog } from "../../components/ConfirmDialogProvider";
import { Panel } from "../../components/Panel";
import { Alert, AlertDescription } from "../../components/ui/alert";
import { Button } from "../../components/ui/button";
import { Spinner } from "../../components/ui/spinner";
import {
  exitDetail,
  portOpenLabel,
  portsForService,
  uniqueServicePorts,
} from "../../lib/services";
import type { ServicePort } from "../../lib/services";
import { cn } from "../../lib/utils";
import { useDevelopaa } from "../../state/DevelopaaProvider";
import { useWorkspaceTools } from "../../state/WorkspaceToolsProvider";

interface Props {
  projectId: string;
}

export function ProjectServicesTab({ projectId }: Props) {
  const { api } = useDevelopaa();
  const { confirm } = useConfirmDialog();
  const {
    environments,
    loadEnvironment,
    services,
    serviceExits,
    logs,
    ports,
    portsError,
    startService,
    restartService,
    stopService,
    dismissOrphanedService,
    clearLogs,
    clearServiceExits,
  } = useWorkspaceTools();
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void loadEnvironment(projectId);
  }, [projectId, loadEnvironment]);

  const environmentEntry = environments[projectId];
  const reloadEnvironment = () => {
    if (!api?.live) {
      return;
    }
    void loadEnvironment(projectId, true);
  };
  const tasks = environmentEntry?.data?.tasks ?? [];
  const projectServices = useMemo(
    () => services.filter((service) => service.workspaceId === projectId),
    [services, projectId]
  );
  const projectExits = useMemo(
    () =>
      serviceExits.filter((serviceExit) => serviceExit.workspaceId === projectId),
    [serviceExits, projectId]
  );
  const projectLogs = useMemo(
    () => logs.filter((line) => line.workspaceId === projectId),
    [logs, projectId]
  );
  const failedExits = projectExits.filter(
    (serviceExit) => !serviceExit.success
  );
  const latestFailure = failedExits[0];

  const start = async (taskId: string) => {
    setBusy(`task:${taskId}`);
    setError(null);
    try {
      await startService(projectId, taskId);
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

  const openPort = async (port: ServicePort) => {
    if (!api?.live) {
      return;
    }
    setBusy(`port:${port.port}`);
    setError(null);
    try {
      await api.openServiceUrl(port.address, port.port);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setBusy(null);
    }
  };

  return (
    <div className="flex flex-col gap-3">
      {latestFailure ? (
        <Alert variant="destructive">
          <AlertTriangle aria-hidden="true" size={13} className="shrink-0" />
          <AlertDescription className="flex flex-wrap items-center justify-between gap-2">
            <span>
              <strong className="font-medium">{latestFailure.script}</strong>{" "}
              {exitDetail(latestFailure)}.{" "}
              {failedExits.length > 1
                ? `${failedExits.length} tasks failed this session.`
                : "Output remains in the session log below."}
            </span>
            <Button
              variant="outline"
              size="sm"
              className="h-6"
              onClick={() => clearServiceExits(projectId)}
            >
              Dismiss
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}

      <Panel
        title="Project tasks"
        meta={
          environmentEntry?.loading && tasks.length === 0
            ? "reading manifests…"
            : `${tasks.length} runnable`
        }
        flush
      >
        {tasks.length ? (
          <div className="divide-y divide-line">
            {tasks.map((task) => {
              const running = projectServices.some(
                (service) => service.script === task.id
              );
              const key = `task:${task.id}`;
              return (
                <div
                  key={task.id}
                  className="flex items-center gap-3 px-3 py-2"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="min-w-0 truncate text-[11px] font-medium">
                        {task.label}
                      </span>
                      <span className="shrink-0 rounded-[3px] border border-line bg-raised px-1.5 py-px font-mono text-[9px] text-muted-foreground">
                        {task.source}
                      </span>
                    </div>
                    <code className="mt-0.5 block truncate font-mono text-[10px] text-muted-foreground">
                      {task.command}
                    </code>
                  </div>
                  <Button
                    size="sm"
                    variant={running ? "outline" : "default"}
                    className={cn(
                      "h-6 shrink-0",
                      running &&
                        "border-success/30 bg-success/10 text-success hover:bg-success/20"
                    )}
                    disabled={running || busy === key || !api?.live}
                    onClick={() => void start(task.id)}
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
                      <>
                        <span
                          aria-hidden="true"
                          className="size-1 rounded-full bg-success"
                        />
                        Running
                      </>
                    ) : (
                      <>
                        <Play size={10} aria-hidden="true" />
                        Start
                      </>
                    )}
                  </Button>
                </div>
              );
            })}
          </div>
        ) : environmentEntry?.loading ? (
          <p className="p-4 text-[11px] text-muted-foreground" role="status">
            Reading project manifests…
          </p>
        ) : environmentEntry?.error ? (
          <div className="flex flex-wrap items-center gap-3 p-4">
            <p className="min-w-0 flex-1 text-[11px] text-destructive">
              Could not read project tasks: {environmentEntry.error}
            </p>
            <Button
              variant="outline"
              size="sm"
              disabled={!api?.live}
              title={!api?.live ? "Requires the desktop runtime" : undefined}
              onClick={reloadEnvironment}
            >
              Retry
            </Button>
          </div>
        ) : (
          <p className="p-4 text-[11px] text-muted-foreground">
            {api?.live
              ? "No runnable tasks were found in package.json, Cargo.toml, go.mod, Makefile, or composer.json at this project root."
              : "Task discovery requires the desktop runtime."}
          </p>
        )}
      </Panel>

      {error ? (
        <div className="flex flex-wrap items-center gap-3">
          <Alert variant="destructive" className="min-w-0 flex-1">
            <AlertDescription>{error}</AlertDescription>
          </Alert>
          <Button
            variant="outline"
            size="sm"
            onClick={() => setError(null)}
          >
            Dismiss
          </Button>
        </div>
      ) : null}
      {portsError ? (
        <div className="flex flex-wrap items-center gap-3">
          <Alert variant="warning" className="min-w-0 flex-1">
            <AlertDescription>{portsError}</AlertDescription>
          </Alert>
        </div>
      ) : null}

      <Panel
        title="Managed processes"
        meta={`${projectServices.length} active`}
        flush
      >
        {projectServices.length ? (
          <div className="divide-y divide-line">
            {projectServices.map((service) => {
              const orphaned = service.state === "orphaned";
              const servicePorts = uniqueServicePorts(
                portsForService(ports, service)
              );
              return (
                <div
                  key={service.pid}
                  className="flex items-start gap-3 px-3 py-2 text-[11px]"
                >
                  <span
                    aria-hidden="true"
                    className={cn(
                      "mt-1.5 size-1.5 shrink-0 rounded-full",
                      orphaned ? "bg-warning" : "bg-success"
                    )}
                  />
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="font-medium">{service.script}</span>
                      <code className="text-[10px] text-muted-foreground">
                        PID {service.pid}
                      </code>
                      {orphaned ? (
                        <span className="rounded-[3px] border border-warning/30 bg-warning/10 px-1.5 py-px font-mono text-[9px] text-warning">
                          ORPHANED
                        </span>
                      ) : null}
                      {servicePorts.map((entry) => (
                        <Button
                          key={entry.port}
                          variant="outline"
                          size="sm"
                          className="h-5 gap-1 px-1.5 text-[9.5px]"
                          disabled={!api?.live || busy === `port:${entry.port}`}
                          title={
                            !api?.live
                              ? "Requires the desktop runtime"
                              : `Open ${portOpenLabel(entry)} in the default browser`
                          }
                          onClick={() => void openPort(entry)}
                        >
                          <ExternalLink size={9} aria-hidden="true" />
                          :{entry.port}
                        </Button>
                      ))}
                    </div>
                    {orphaned ? (
                      <p className="mt-1 text-[10px] text-warning">
                        Developaa could not confirm process termination. Retry
                        stop or verify PID {service.pid} in your operating
                        system.
                      </p>
                    ) : null}
                  </div>
                  <div className="flex shrink-0 items-center gap-1.5">
                    {!orphaned ? (
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={busy === `pid:${service.pid}`}
                        onClick={() => void restart(service.pid)}
                      >
                        <RotateCcw size={10} aria-hidden="true" />
                        Restart
                      </Button>
                    ) : null}
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={busy === `pid:${service.pid}`}
                      onClick={() => void stop(service.pid)}
                    >
                      <CircleStop size={10} aria-hidden="true" />
                      {orphaned ? "Retry stop" : "Stop"}
                    </Button>
                    {orphaned ? (
                      <Button
                        variant="outline"
                        size="sm"
                        className="border-warning/30 text-warning hover:bg-warning/10"
                        disabled={busy === `pid:${service.pid}`}
                        onClick={() => void dismissOrphan(service.pid)}
                      >
                        Dismiss
                      </Button>
                    ) : null}
                  </div>
                </div>
              );
            })}
          </div>
        ) : (
          <p className="p-4 text-[11px] text-muted-foreground">
            No processes started from this project. Managed processes stay
            tracked while you switch tabs or views.
          </p>
        )}
        {projectExits.length ? (
          <div className="border-t border-line">
            <div className="flex items-center justify-between bg-raised/40 px-3 py-1.5 text-[9.5px] font-medium tracking-[0.06em] text-faint uppercase">
              <span>Recent exits · this session</span>
              <Button
                variant="ghost"
                size="sm"
                className="h-5 px-1.5 text-[9.5px]"
                onClick={() => clearServiceExits(projectId)}
              >
                Clear exits
              </Button>
            </div>
            <ul className="divide-y divide-line/70">
              {projectExits.slice(0, 5).map((serviceExit, index) => (
                <li
                  key={`${serviceExit.pid}-${serviceExit.finishedAt}-${index}`}
                  className="flex items-center gap-2 px-3 py-1.5 text-[10px]"
                >
                  <span
                    aria-hidden="true"
                    className={cn(
                      "size-1.5 shrink-0 rounded-full",
                      serviceExit.success ? "bg-success" : "bg-destructive"
                    )}
                  />
                  <span className="min-w-0 truncate font-medium">
                    {serviceExit.script}
                  </span>
                  <span className="shrink-0 font-mono text-[9px] text-faint">
                    PID {serviceExit.pid}
                  </span>
                  <span
                    className={cn(
                      "ml-auto shrink-0 font-mono text-[9px]",
                      serviceExit.success
                        ? "text-success"
                        : "text-destructive"
                    )}
                  >
                    {exitDetail(serviceExit)}
                  </span>
                </li>
              ))}
            </ul>
          </div>
        ) : null}
      </Panel>

      <Panel
        title="Process output"
        meta={`${projectLogs.length} lines · kept in session while navigating`}
        action={
          <Button
            variant="ghost"
            size="sm"
            className="h-6"
            disabled={projectLogs.length === 0}
            onClick={() => clearLogs(projectId)}
          >
            <Trash2 size={10} aria-hidden="true" />
            Clear
          </Button>
        }
        flush
      >
        <pre
          className="h-[240px] overflow-auto bg-[#111417] p-3 font-mono text-[10px] leading-relaxed text-[#c9d1d9]"
          aria-label="Project process output"
        >
          {projectLogs.length === 0
            ? "Process output appears here when a task starts. Output stays in memory for this session and survives switching tabs and views; enable local persistence in Services for output retained across app restarts."
            : projectLogs.map((line, index) => (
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
              ))}
        </pre>
      </Panel>
    </div>
  );
}
