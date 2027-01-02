import {
  CheckCircle2,
  CircleSlash,
  FolderTree,
  RefreshCw,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";

import { EmptyState } from "../components/EmptyState";
import { ErrorState } from "../components/ErrorState";
import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { RequirementsPanel } from "../components/RequirementsPanel";
import { StatStrip } from "../components/StatStrip";
import { Alert, AlertDescription } from "../components/ui/alert";
import { Button } from "../components/ui/button";
import { Spinner } from "../components/ui/spinner";
import { Label } from "../components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../components/ui/select";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "../components/ui/table";
import { relativeTime } from "../lib/format";
import type { View } from "../lib/types";
import { recentProject } from "../lib/workspace";
import { useDevelopaa } from "../state/DevelopaaProvider";
import { useWorkspaceTools } from "../state/WorkspaceToolsProvider";

interface EnvironmentViewProps {
  onNavigate: (view: View) => void;
}

export function EnvironmentView({ onNavigate }: EnvironmentViewProps) {
  const { dashboard, api, loading, error, refresh, addProject } = useDevelopaa();
  const {
    environments,
    loadEnvironment,
    ports,
    portsLoading,
    portsError,
    refreshPorts,
  } = useWorkspaceTools();
  const projects = dashboard?.projects ?? [];
  const [selectedId, setSelectedId] = useState<string | null>(null);

  const selected = useMemo(
    () =>
      projects.find((project) => project.id === selectedId) ??
      recentProject(projects) ??
      projects[0],
    [projects, selectedId]
  );

  useEffect(() => {
    if (selected) {
      void loadEnvironment(selected.id);
    }
  }, [selected, loadEnvironment]);

  if (!dashboard) {
    return (
      <div className="page p-3">
        {error ? (
          <ErrorState
            title="Could not load workspaces"
            message={error}
            onRetry={refresh}
          />
        ) : loading ? (
          <LoadingState label="Loading development environment…" />
        ) : (
          <ErrorState
            title="Workspaces unavailable"
            message="No workspace data is available from the local runtime."
            onRetry={refresh}
          />
        )}
      </div>
    );
  }

  if (projects.length === 0) {
    return (
      <div className="page mx-auto w-full max-w-[1400px] p-3">
        <EmptyState
          variant="page"
          icon={FolderTree}
          title="No workspaces registered"
          description={
            api?.live
              ? "Register a workspace to inspect its toolchains, manifests, and tasks."
              : "The desktop runtime is required to register a workspace."
          }
          action={
            api?.live ? (
              <Button size="sm" onClick={() => void addProject()}>
                Add project
              </Button>
            ) : undefined
          }
        />
      </div>
    );
  }

  const entry = selected ? environments[selected.id] : undefined;
  const environment = entry?.data ?? null;
  const tools = environment?.tools ?? [];
  const available = tools.filter((tool) => tool.available).length;
  const tasks = environment?.tasks ?? [];
  const manifests = environment?.manifests ?? [];
  const projectNames = useMemo(
    () => new Map(projects.map((project) => [project.id, project.name])),
    [projects]
  );
  const managedPorts = ports.filter((port) => port.workspaceId).length;

  return (
    <div className="page mx-auto flex w-full max-w-[1500px] flex-col gap-3 px-[18px] pt-[14px] pb-[22px]">
      <header className="flex flex-wrap items-end justify-between gap-3">
        <div className="min-w-0">
          <h1 className="text-[15px] font-semibold tracking-tight">
            Development environment
          </h1>
          <p className="mt-0.5 text-[11px] text-muted-foreground">
            Toolchains, manifests, and tasks for one workspace. Inspection runs
            locally.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <Label htmlFor="environment-project" className="text-[10px] text-muted-foreground">
            Workspace
          </Label>
          <Select value={selected?.id ?? ""} onValueChange={setSelectedId}>
            <SelectTrigger id="environment-project" className="h-7 w-[220px] text-[11px]">
              <SelectValue placeholder="Select workspace" />
            </SelectTrigger>
            <SelectContent>
              {projects.map((project) => (
                <SelectItem key={project.id} value={project.id}>
                  {project.name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          <Button
            variant="outline"
            size="sm"
            disabled={!selected || entry?.loading || !api?.live}
            title={!api?.live ? "Requires the desktop runtime" : undefined}
            onClick={() => {
              if (selected) void loadEnvironment(selected.id, true);
              void refreshPorts();
            }}
          >
            {entry?.loading ? (
              <Spinner className="size-3" aria-hidden="true" />
            ) : (
              <RefreshCw size={12} aria-hidden="true" />
            )}
            Re-probe
          </Button>
        </div>
      </header>

      <StatStrip
        band
        items={[
          {
            label: "Workspace",
            value: selected?.framework ?? selected?.language ?? "Unknown",
            detail: selected?.language,
            detailTone: "accent",
          },
          {
            label: "Toolchains",
            value: tools.length > 0 ? `${available}/${tools.length}` : "—",
            tone: tools.length === 0 ? "default" : available > 0 ? "success" : "warning",
            detail:
              tools.length === 0
                ? "not probed"
                : available === tools.length
                  ? "ready"
                  : "partial",
          },
          {
            label: "Runnable tasks",
            value: tasks.length,
            detail: tasks.length === 0 ? "none discovered" : "ready to start",
          },
          {
            label: "Manifests",
            value: manifests.length,
            detail: manifests.length === 0 ? "none found" : "at project root",
          },
        ]}
      />

      {entry?.error && environment ? (
        <Alert variant="destructive" className="flex flex-wrap items-center gap-3">
          <AlertDescription className="min-w-0 flex-1">
            {entry.error}
          </AlertDescription>
          <Button
            variant="outline"
            size="sm"
            onClick={() => {
              if (selected) void loadEnvironment(selected.id, true);
            }}
          >
            Retry probe
          </Button>
        </Alert>
      ) : null}

      <div className="grid grid-cols-[minmax(0,1.55fr)_minmax(280px,0.8fr)] gap-3 max-[1000px]:grid-cols-1">
        <div className="flex min-w-0 flex-col gap-3">
          <RequirementsPanel
            requirements={environment?.requirements ?? []}
            loading={entry?.loading}
            error={entry?.error ?? null}
            onRetry={() => {
              if (selected) void loadEnvironment(selected.id, true);
            }}
          />
          <Panel
            title="Runtime and toolchain"
            meta={
              entry?.checkedAt
                ? `Probed ${relativeTime(entry.checkedAt)}`
                : "Waiting for probe"
            }
            flush
          >
            {entry?.loading && !environment ? (
              <div className="p-4">
                <LoadingState label="Probing local toolchains…" />
              </div>
            ) : entry?.error && !environment ? (
              <p className="p-4 text-[11px] text-muted-foreground">
                The toolchain probe failed; see the error above. Locally
                installed tools are not changed.
              </p>
            ) : tools.length === 0 ? (
              <p className="p-4 text-[11px] text-muted-foreground">
                No toolchain probe has completed for this workspace.
              </p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>Tool</TableHead>
                    <TableHead>Status</TableHead>
                    <TableHead>Version</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {tools.map((tool) => (
                    <TableRow key={tool.name}>
                      <TableCell className="font-medium">{tool.name}</TableCell>
                      <TableCell>
                        <span
                          className={
                            tool.available
                              ? "inline-flex items-center gap-1.5 text-success"
                              : "inline-flex items-center gap-1.5 text-faint"
                          }
                        >
                          {tool.available ? (
                            <CheckCircle2 size={12} aria-hidden="true" />
                          ) : (
                            <CircleSlash size={12} aria-hidden="true" />
                          )}
                          {tool.available ? "Available" : "Not on PATH"}
                        </span>
                      </TableCell>
                      <TableCell className="max-w-[420px] truncate font-mono text-[10px] text-muted-foreground">
                        {tool.version ?? "—"}
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </Panel>

          <Panel
            title="Runnable tasks"
            meta={`${tasks.length} discovered`}
            action={
              <Button variant="link" size="sm" className="p-0 h-auto text-[10px] text-info" onClick={() => onNavigate({ name: "services" })}>
                Open service manager
              </Button>
            }
            flush
          >
            {tasks.length === 0 ? (
              <p className="p-4 text-[11px] text-muted-foreground">
                No runnable tasks found in package.json, Cargo.toml, go.mod,
                Makefile, or composer.json at the project root.
              </p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>Task</TableHead>
                    <TableHead>Source</TableHead>
                    <TableHead>Command</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {tasks.map((task) => (
                    <TableRow key={task.id}>
                      <TableCell className="font-medium">{task.label}</TableCell>
                      <TableCell className="font-mono text-[10px] text-muted-foreground">
                        {task.source}
                      </TableCell>
                      <TableCell className="max-w-[520px] truncate font-mono text-[10px] text-muted-foreground">
                        {task.command}
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </Panel>
        </div>

        <div className="flex min-w-0 flex-col gap-3">
          <Panel title="Workspace" flush>
            <dl className="divide-y divide-line text-[11px]">
              <Fact label="Project" value={selected?.name ?? "—"} />
              <Fact
                label="Root"
                value={selected?.rootPath ?? "—"}
                mono
                title={selected?.rootPath}
              />
              <Fact
                label="Language"
                value={selected?.language ?? "—"}
              />
              <Fact
                label="Framework"
                value={selected?.framework ?? "Not declared"}
              />
              <Fact
                label="IDE connector"
                value={`${selected?.ide.name ?? "—"} ${selected?.ide.version ?? ""}`.trim()}
              />
              <Fact
                label="Last seen"
                value={relativeTime(selected?.lastSeenAt)}
              />
            </dl>
          </Panel>

          <Panel title="Project manifests" meta={`${manifests.length}`} flush>
            {manifests.length === 0 ? (
              <p className="p-4 text-[11px] text-muted-foreground">
                No recognised manifest files were found at the project root.
              </p>
            ) : (
              <ul className="divide-y divide-line">
                {manifests.map((manifest) => (
                  <li
                    key={manifest}
                    className="flex items-center gap-2 px-3 py-2 font-mono text-[10.5px]"
                  >
                    <span aria-hidden="true" className="size-1 rounded-full bg-info" />
                    {manifest}
                  </li>
                ))}
              </ul>
            )}
          </Panel>

          <Panel title="Inspection boundary" flush>
            <p className="p-3 text-[10.5px] text-muted-foreground">
              Probes tool versions and reads manifest metadata. Environment
              files, credentials, and source contents are not read.
            </p>
          </Panel>
        </div>
      </div>

      <Panel
        title="Listening TCP ports"
        meta={
          ports.length > 0
            ? `${ports.length} listeners · ${managedPorts} matched`
            : "Local machine"
        }
        action={
          <Button
            variant="ghost"
            size="sm"
            disabled={portsLoading || !api?.live}
            title={!api?.live ? "Requires the desktop runtime" : undefined}
            onClick={() => void refreshPorts()}
          >
            {portsLoading ? (
              <Spinner className="size-[11px]" aria-hidden="true" />
            ) : (
              <RefreshCw size={11} aria-hidden="true" />
            )}
            Re-scan
          </Button>
        }
        flush
      >
        {!api?.live ? (
          <p className="p-4 text-[11px] text-muted-foreground">
            Listening-port inspection requires the desktop runtime.
          </p>
        ) : portsError ? (
          <div className="flex flex-wrap items-center gap-3 p-3">
            <Alert variant="destructive" className="min-w-0 flex-1">
              <AlertDescription>{portsError}</AlertDescription>
            </Alert>
            <Button variant="outline" size="sm" onClick={() => void refreshPorts()}>
              Retry
            </Button>
          </div>
        ) : portsLoading && ports.length === 0 ? (
          <div className="p-4">
            <LoadingState label="Reading local TCP listeners…" />
          </div>
        ) : ports.length === 0 ? (
          <p className="p-4 text-[11px] text-muted-foreground">
            No listening TCP ports were reported by the local collector.
          </p>
        ) : (
          <div className="max-h-[340px] overflow-auto">
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>Port</TableHead>
                  <TableHead>Address</TableHead>
                  <TableHead>Process</TableHead>
                  <TableHead>PID</TableHead>
                  <TableHead>Managed workspace</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {ports.map((port) => (
                  <TableRow
                    key={`${port.address}:${port.port}:${port.pid ?? "unknown"}`}
                  >
                    <TableCell className="font-mono font-medium tabular-nums">
                      {port.port}
                    </TableCell>
                    <TableCell className="font-mono text-[10px] text-muted-foreground">
                      {port.address}
                    </TableCell>
                    <TableCell className="font-mono text-[10px]">
                      {port.process ?? "unknown"}
                    </TableCell>
                    <TableCell className="font-mono text-[10px] text-faint tabular-nums">
                      {port.pid ?? "—"}
                    </TableCell>
                    <TableCell>
                      {port.workspaceId ? (
                        <Button
                          variant="link"
                          size="sm"
                          className="h-auto min-w-0 p-0 text-[10.5px] text-info"
                          onClick={() => onNavigate({ name: "project", id: port.workspaceId! })}
                          title={port.script ?? undefined}
                        >
                          <span className="min-w-0 truncate">
                            {projectNames.get(port.workspaceId) ?? port.workspaceId}
                          </span>
                          {port.script ? (
                            <span className="shrink-0 font-mono text-[9px] text-faint">{port.script}</span>
                          ) : null}
                        </Button>
                      ) : (
                        <span className="text-[10px] text-faint">Not from a managed process</span>
                      )}
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>
        )}
        <p className="border-t border-line p-3 text-[10px] text-faint">
          Listeners come from the local OS. A workspace is shown only when the
          PID matches a process started by Developaa this session; child
          processes may have a different PID.
        </p>
      </Panel>
    </div>
  );
}

function Fact({
  label,
  value,
  mono = false,
  title,
}: {
  label: string;
  value: string;
  mono?: boolean;
  title?: string;
}) {
  return (
    <div className="flex items-start justify-between gap-3 px-3 py-2">
      <dt className="shrink-0 text-muted-foreground">{label}</dt>
      <dd
        className={`min-w-0 truncate text-right ${mono ? "font-mono text-[10px]" : ""}`}
        title={title ?? value}
      >
        {value}
      </dd>
    </div>
  );
}
