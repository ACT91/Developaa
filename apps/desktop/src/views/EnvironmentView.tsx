import {
  CheckCircle2,
  CircleSlash,
  FolderTree,
  RefreshCw,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";

import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { StatStrip } from "../components/StatStrip";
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

const selectClass =
  "h-7 max-w-[320px] min-w-0 rounded-[4px] border border-line bg-surface px-2 text-[11px] text-foreground outline-none focus:border-line-strong";

export function EnvironmentView({ onNavigate }: EnvironmentViewProps) {
  const { dashboard, api } = useDevelopaa();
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
        <LoadingState label="Loading development environment…" />
      </div>
    );
  }

  if (projects.length === 0) {
    return (
      <div className="page mx-auto w-full max-w-[1400px] p-3">
        <div className="rounded-lg border border-line bg-surface px-4 py-10 text-center">
          <FolderTree
            size={22}
            strokeWidth={1.5}
            className="mx-auto text-faint"
          />
          <h2 className="mt-2 text-[13px] font-medium">No workspaces registered</h2>
          <p className="mx-auto mt-1 max-w-[440px] text-[11px] leading-relaxed text-muted-foreground">
            Open a project with a Developaa IDE connector. Environment
            inspection reads manifests and probes local toolchains for each
            registered workspace.
          </p>
        </div>
      </div>
    );
  }

  const entry = selected ? environments[selected.id] : undefined;
  const environment = entry?.data ?? null;
  const tools = environment?.tools ?? [];
  const available = tools.filter((tool) => tool.available).length;
  const scripts = environment?.scripts ?? [];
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
            Toolchains, manifests, and runnable scripts for a registered
            workspace. Inspection runs on this machine.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <label
            className="text-[10px] text-muted-foreground"
            htmlFor="environment-project"
          >
            Workspace
          </label>
          <select
            id="environment-project"
            className={selectClass}
            value={selected?.id ?? ""}
            onChange={(event) => setSelectedId(event.target.value)}
          >
            {projects.map((project) => (
              <option key={project.id} value={project.id}>
                {project.name}
              </option>
            ))}
          </select>
          <button
            type="button"
            className="inline-flex h-7 items-center gap-1.5 rounded-[4px] border border-line bg-surface px-2 text-[10.5px] text-muted-foreground hover:bg-raised hover:text-foreground disabled:opacity-50"
            disabled={!selected || entry?.loading}
            onClick={() => {
              if (selected) {
                void loadEnvironment(selected.id, true);
              }
              void refreshPorts();
            }}
          >
            <RefreshCw
              size={12}
              className={entry?.loading ? "animate-spin" : undefined}
            />
            Re-probe
          </button>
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
            label: "Package scripts",
            value: scripts.length,
            detail: scripts.length === 0 ? "none declared" : "runnable",
          },
          {
            label: "Manifests",
            value: manifests.length,
            detail: manifests.length === 0 ? "none found" : "at project root",
          },
        ]}
      />

      {entry?.error ? (
        <div
          role="alert"
          className="rounded border border-destructive/30 bg-destructive/5 p-3 text-[11px] text-destructive"
        >
          {entry.error}
        </div>
      ) : null}

      <div className="grid grid-cols-[minmax(0,1.55fr)_minmax(280px,0.8fr)] gap-3 max-[1000px]:grid-cols-1">
        <div className="flex min-w-0 flex-col gap-3">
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
                            <CheckCircle2 size={12} />
                          ) : (
                            <CircleSlash size={12} />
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
            title="Package scripts"
            meta={`${scripts.length} declared`}
            action={
              <button
                type="button"
                className="text-[10px] text-info hover:underline"
                onClick={() => onNavigate({ name: "services" })}
              >
                Open service manager
              </button>
            }
            flush
          >
            {scripts.length === 0 ? (
              <p className="p-4 text-[11px] text-muted-foreground">
                No package.json scripts were found. Service launch currently
                uses scripts declared by the project.
              </p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>Script</TableHead>
                    <TableHead>Command</TableHead>
                    <TableHead>Managed</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {scripts.map((script) => (
                    <TableRow key={script.name}>
                      <TableCell className="font-medium">{script.name}</TableCell>
                      <TableCell className="max-w-[520px] truncate font-mono text-[10px] text-muted-foreground">
                        {script.command}
                      </TableCell>
                      <TableCell className="text-muted-foreground">
                        npm run script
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
                    <span className="size-1 rounded-full bg-info" />
                    {manifest}
                  </li>
                ))}
              </ul>
            )}
          </Panel>

          <Panel title="Inspection boundary" flush>
            <p className="p-3 text-[10.5px] leading-relaxed text-muted-foreground">
              Developaa probes installed executables with their version flags
              and reads manifest metadata from the registered project root. It
              does not read environment files, credentials, or source contents
              during environment inspection.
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
          <button
            type="button"
            className="inline-flex items-center gap-1 text-[10px] text-muted-foreground hover:text-foreground disabled:opacity-50"
            disabled={portsLoading || !api?.live}
            onClick={() => void refreshPorts()}
          >
            <RefreshCw
              size={11}
              className={portsLoading ? "animate-spin" : undefined}
            />
            Re-scan
          </button>
        }
        flush
      >
        {!api?.live ? (
          <p className="p-4 text-[11px] text-muted-foreground">
            Listening-port inspection requires the desktop runtime.
          </p>
        ) : portsError ? (
          <p role="alert" className="p-4 text-[11px] text-destructive">
            {portsError}
          </p>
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
                        <button
                          type="button"
                          className="inline-flex min-w-0 items-center gap-1.5 text-[10.5px] text-info hover:underline"
                          onClick={() =>
                            onNavigate({
                              name: "project",
                              id: port.workspaceId!,
                            })
                          }
                          title={port.script ?? undefined}
                        >
                          <span className="min-w-0 truncate">
                            {projectNames.get(port.workspaceId) ??
                              port.workspaceId}
                          </span>
                          {port.script ? (
                            <span className="shrink-0 font-mono text-[9px] text-faint">
                              {port.script}
                            </span>
                          ) : null}
                        </button>
                      ) : (
                        <span className="text-[10px] text-faint">
                          Not from a managed process
                        </span>
                      )}
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>
        )}
        <p className="border-t border-line p-3 text-[10px] leading-relaxed text-faint">
          Listeners are read from the local operating system. A workspace is
          shown only when the listening process ID matches a process started by
          Developaa in this session; child processes launched by a script may
          have a different PID.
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
