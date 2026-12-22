import { useEffect, useState } from "react";

import { Panel } from "../../components/Panel";
import { Alert, AlertDescription } from "../../components/ui/alert";
import { Button } from "../../components/ui/button";
import { useDevelopaa } from "../../state/DevelopaaProvider";

interface Props {
  projectId: string;
  scripts: { name: string; command: string }[];
}

export function ProjectServicesTab({ projectId, scripts }: Props) {
  const { api } = useDevelopaa();
  const [running, setRunning] = useState<{ pid: number; script: string }[]>([]);
  const [output, setOutput] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!api) return;
    let cancelled = false;
    const sync = async () => {
      try {
        const active = await api.listManagedServices();
        if (!cancelled) {
          setRunning(
            active
              .filter((s) => s.workspaceId === projectId)
              .map((s) => ({ pid: s.pid, script: s.script }))
          );
        }
      } catch {}
    };
    void sync();
    const timer = window.setInterval(() => void sync(), 2_000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [api, projectId]);

  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    let unlisten: (() => void) | undefined;
    void import("@tauri-apps/api/event")
      .then(({ listen }) =>
        listen<{
          type: string;
          pid: number;
          workspaceId?: string;
          script?: string;
          stream?: string;
          line?: string;
        }>("developaa://service", ({ payload }) => {
          if (payload.type === "started" && payload.workspaceId === projectId)
            setRunning((items) =>
              items.some((item) => item.pid === payload.pid)
                ? items
                : [...items, { pid: payload.pid, script: payload.script ?? "script" }]
            );
          if (payload.type === "exited")
            setRunning((items) => items.filter((item) => item.pid !== payload.pid));
          if (payload.type === "output")
            setOutput((items) => [
              ...items.slice(-499),
              `[${payload.pid} ${payload.stream}] ${payload.line ?? ""}`,
            ]);
        })
      )
      .then((stop) => {
        unlisten = stop;
      });
    return () => unlisten?.();
  }, [projectId]);

  const start = async (script: string) => {
    try {
      setError(null);
      await api?.startScript(projectId, script);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  };

  const stop = async (pid: number) => {
    try {
      await api?.stopScript(pid);
      setRunning((items) => items.filter((item) => item.pid !== pid));
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  };

  const restart = async (pid: number) => {
    try {
      setError(null);
      const newPid = await api?.restartScript(pid);
      if (newPid === undefined) return;
      setRunning((items) => {
        const previous = items.find((item) => item.pid === pid);
        const rest = items.filter(
          (item) => item.pid !== pid && item.pid !== newPid
        );
        return previous ? [...rest, { ...previous, pid: newPid }] : rest;
      });
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  };

  return (
    <div className="flex flex-col gap-3">
      <Panel title="Project scripts" meta="Starts selected package.json scripts" flush>
        {scripts.length ? (
          <div className="divide-y divide-line">
            {scripts.map((script) => (
              <div key={script.name} className="flex items-center gap-3 px-3 py-2">
                <span className="min-w-20 text-[11px] font-medium">{script.name}</span>
                <code className="min-w-0 flex-1 truncate font-mono text-[10px] text-muted-foreground">
                  {script.command}
                </code>
                <Button size="sm" onClick={() => void start(script.name)}>
                  Start
                </Button>
              </div>
            ))}
          </div>
        ) : (
          <p className="p-4 text-[11px] text-muted-foreground">
            No npm scripts found. Service launch currently uses scripts defined in package.json.
          </p>
        )}
      </Panel>

      {error ? (
        <Alert variant="destructive">
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      ) : null}

      <Panel title="Managed processes" meta={`${running.length} running`} flush>
        {running.length ? (
          <div className="divide-y divide-line">
            {running.map(({ pid, script }) => (
              <div key={pid} className="flex items-center gap-3 px-3 py-2 text-[11px]">
                <span className="size-1.5 rounded-full bg-success" aria-hidden="true" />
                <span className="font-medium">{script}</span>
                <code className="text-muted-foreground">PID {pid}</code>
                <div className="ml-auto flex items-center gap-1.5">
                  <Button variant="outline" size="sm" onClick={() => void restart(pid)}>
                    Restart
                  </Button>
                  <Button variant="outline" size="sm" onClick={() => void stop(pid)}>
                    Stop
                  </Button>
                </div>
              </div>
            ))}
          </div>
        ) : (
          <p className="p-4 text-[11px] text-muted-foreground">
            No processes started from this project.
          </p>
        )}
      </Panel>

      <Panel title="Process output" meta={`${output.length} lines`} flush>
        <pre className="max-h-72 overflow-auto p-3 font-mono text-[10px] leading-relaxed text-muted-foreground">
          {output.join("\n") || "Process output appears here when a script starts."}
        </pre>
      </Panel>
    </div>
  );
}
