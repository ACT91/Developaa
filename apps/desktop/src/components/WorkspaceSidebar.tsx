import {
  ChevronDown,
  ChevronRight,
  Folder,
  FolderOpen,
  GitBranch,
  RefreshCw,
} from "lucide-react";
import { useMemo, useState } from "react";

import { relativeTime, shortPath } from "../lib/format";
import type { DashboardSnapshot, View } from "../lib/types";
import { cn } from "../lib/utils";
import {
  collectIdeBridges,
  fileName,
  focusProject,
  gitChangeCount,
  recentProject,
} from "../lib/workspace";

interface WorkspaceSidebarProps {
  view: View;
  dashboard: DashboardSnapshot | null;
  refreshing: boolean;
  onRefresh: () => void;
  onSelectView: (view: View) => void;
}

type SectionKey = "projects" | "bridges" | "git";

const sectionHead =
  "context-section-head flex h-7 w-full items-center gap-1.5 rounded-[3px] px-2 text-left text-[10px] font-semibold tracking-[0.08em] text-muted-foreground uppercase transition-colors hover:bg-raised/70 hover:text-foreground";

export function WorkspaceSidebar({
  view,
  dashboard,
  refreshing,
  onRefresh,
  onSelectView,
}: WorkspaceSidebarProps) {
  const [collapsed, setCollapsed] = useState<Record<SectionKey, boolean>>({
    projects: false,
    bridges: false,
    git: false,
  });
  const projects = dashboard?.projects ?? [];
  const recent = recentProject(projects);
  const bridges = useMemo(() => collectIdeBridges(projects), [projects]);
  const activeBridges = bridges.filter((bridge) => bridge.live).length;
  const repository = focusProject(projects, view);
  const git = repository?.git?.isRepository ? repository.git : undefined;
  const branch = git?.branch ?? "No repository";
  const changes = gitChangeCount(git);
  const visibleProjects = projects.slice(0, 8);
  const hiddenProjects = projects.length - visibleProjects.length;

  const toggleSection = (section: SectionKey) => {
    setCollapsed((current) => ({
      ...current,
      [section]: !current[section],
    }));
  };

  return (
    <aside
      className="explorer flex h-full min-h-0 w-full flex-col overflow-hidden rounded-lg border border-line bg-surface"
      aria-label="Workspace context"
    >
      <header className="context-head flex h-9 shrink-0 items-center justify-between border-b border-line bg-raised/20 pr-2 pl-3">
        <h1 className="truncate text-[10px] font-semibold tracking-[0.1em] text-muted-foreground uppercase">
          Workspace Context
        </h1>
        <button
          type="button"
          className="context-icon grid size-5 place-items-center rounded-[4px] text-muted-foreground hover:bg-raised hover:text-foreground disabled:opacity-50"
          onClick={onRefresh}
          disabled={refreshing}
          aria-label="Scan workspace"
          title="Scan workspace"
        >
          <RefreshCw
            size={13}
            className={refreshing ? "animate-spin" : undefined}
          />
        </button>
      </header>

      <div className="context-scroll min-h-0 flex-1 overflow-y-auto px-1 py-1.5">
        <section className="context-section">
          <button
            type="button"
            className={sectionHead}
            aria-expanded={!collapsed.projects}
            onClick={() => toggleSection("projects")}
          >
            {collapsed.projects ? (
              <ChevronRight
                size={12}
                aria-hidden="true"
                className="shrink-0 text-faint"
              />
            ) : (
              <ChevronDown
                size={12}
                aria-hidden="true"
                className="shrink-0 text-faint"
              />
            )}
            <span>Projects</span>
            <span className="context-section-meta ml-auto text-[10px] font-normal text-faint tabular-nums">
              {dashboard?.totalProjects ?? 0}
            </span>
          </button>

          {collapsed.projects ? null : visibleProjects.length === 0 ? (
            <p className="context-empty px-3 py-2 text-[10.5px] leading-relaxed text-faint">
              No workspaces yet. Open a folder with the Developaa extension.
            </p>
          ) : (
            <div className="context-project-list mt-0.5">
              {visibleProjects.map((project) => {
                const selected =
                  view.name === "project" && view.id === project.id;
                const contextual =
                  selected ||
                  (view.name !== "project" && recent?.id === project.id);
                const projectChanges = gitChangeCount(project.git);
                return (
                  <button
                    key={project.id}
                    type="button"
                    className={cn(
                      "context-project relative flex h-7 w-full items-center justify-between gap-2 rounded-[3px] py-0 pr-2 pl-4 text-left text-[11px] text-muted-foreground transition-colors hover:bg-raised/70 hover:text-foreground",
                      contextual && "active bg-raised/80 text-foreground"
                    )}
                    onClick={() =>
                      onSelectView({ name: "project", id: project.id })
                    }
                    aria-current={selected ? "page" : undefined}
                    title={`${project.rootPath} — ${project.framework ?? project.language}`}
                  >
                    <span className="context-project-main flex min-w-0 items-center gap-1.5">
                      {contextual ? (
                        <FolderOpen
                          size={13}
                          aria-hidden="true"
                          className="shrink-0 text-info"
                        />
                      ) : (
                        <Folder
                          size={13}
                          aria-hidden="true"
                          className="shrink-0 text-faint"
                        />
                      )}
                      <span className="context-project-name truncate">
                        {project.name}
                      </span>
                    </span>
                    <span className="context-project-meta max-w-[92px] shrink-0 truncate font-mono text-[9px] text-faint">
                      {project.git?.isRepository
                        ? `${project.git.branch ?? "detached"}${
                            projectChanges > 0 ? "*" : ""
                          }`
                        : "no git"}
                    </span>
                  </button>
                );
              })}
              {hiddenProjects > 0 ? (
                <button
                  type="button"
                  className="context-more w-full rounded-[4px] px-3 py-1 text-left text-[10px] text-info hover:bg-raised hover:underline"
                  onClick={() => onSelectView({ name: "projects" })}
                >
                  +{hiddenProjects} more workspaces
                </button>
              ) : null}
            </div>
          )}
        </section>

        <section className="context-section mt-2">
          <button
            type="button"
            className={sectionHead}
            aria-expanded={!collapsed.bridges}
            onClick={() => toggleSection("bridges")}
          >
            {collapsed.bridges ? (
              <ChevronRight
                size={12}
                aria-hidden="true"
                className="shrink-0 text-faint"
              />
            ) : (
              <ChevronDown
                size={12}
                aria-hidden="true"
                className="shrink-0 text-faint"
              />
            )}
            <span>IDE Bridges</span>
            <span
              className={cn(
                "context-section-meta ml-auto text-[10px] font-normal text-faint tabular-nums",
                activeBridges > 0 && "tone-success text-success"
              )}
            >
              {activeBridges > 0
                ? `${activeBridges} active`
                : `${bridges.length} known`}
            </span>
          </button>

          {collapsed.bridges ? null : bridges.length === 0 ? (
            <p className="context-empty px-3 py-2 text-[10.5px] text-faint">
              Waiting for an IDE connection.
            </p>
          ) : (
            <ul className="context-ide-list mt-0.5">
              {bridges.map((bridge) => (
                <li
                  key={bridge.name}
                  className="context-ide flex h-7 items-center gap-2 px-3 text-[11px] text-muted-foreground"
                  title={`${bridge.name} ${bridge.version} · ${
                    bridge.projectCount
                  } workspace${bridge.projectCount === 1 ? "" : "s"} · seen ${relativeTime(
                    bridge.lastSeenAt
                  )}`}
                >
                  <span className="context-ide-main flex min-w-0 items-center gap-2">
                    <span
                      className={cn(
                        "context-dot size-1.5 shrink-0 rounded-full",
                        bridge.live ? "live bg-success" : "idle bg-line-strong"
                      )}
                      aria-hidden="true"
                    />
                    <span className="context-ide-name truncate">
                      {bridge.name}
                    </span>
                  </span>
                  <code
                    className={cn(
                      "context-ide-file ml-auto max-w-[116px] truncate font-mono text-[9.5px] text-faint",
                      bridge.live && "text-muted-foreground"
                    )}
                  >
                    {bridge.activeFile ? fileName(bridge.activeFile) : "Standby"}
                  </code>
                </li>
              ))}
            </ul>
          )}
        </section>

        <section className="context-section context-git mt-2">
          <button
            type="button"
            className={sectionHead}
            aria-expanded={!collapsed.git}
            onClick={() => toggleSection("git")}
          >
            {collapsed.git ? (
              <ChevronRight
                size={12}
                aria-hidden="true"
                className="shrink-0 text-faint"
              />
            ) : (
              <ChevronDown
                size={12}
                aria-hidden="true"
                className="shrink-0 text-faint"
              />
            )}
            <span>Git Activity</span>
            {git ? (
              <span className="context-section-meta ml-auto text-[10px] font-normal text-faint tabular-nums">
                {changes} {changes === 1 ? "change" : "changes"}
              </span>
            ) : (
              <span className="context-section-meta ml-auto text-[10px] text-faint">
                —
              </span>
            )}
          </button>

          {collapsed.git ? null : !git ? (
            <p className="context-empty px-3 py-2 text-[10.5px] leading-relaxed text-faint">
              No repository state reported for these workspaces.
            </p>
          ) : (
            <>
              <div className="context-git-summary flex flex-wrap items-center gap-x-2 gap-y-1 px-3 py-1.5 text-[10.5px] text-muted-foreground">
                <span
                  className="flex min-w-0 max-w-[150px] items-center gap-1 text-info"
                  title={git.upstream}
                >
                  <GitBranch size={10} className="shrink-0" />
                  <span className="truncate">{branch}</span>
                </span>
                <span className="font-mono text-[9px] text-faint">
                  ↑{git.ahead} ↓{git.behind}
                </span>
                <button
                  type="button"
                  className="context-git-open ml-auto max-w-[92px] truncate text-info hover:underline"
                  onClick={() =>
                    repository &&
                    onSelectView({ name: "project", id: repository.id })
                  }
                >
                  {repository?.name}
                </button>
              </div>
              {git.changedFiles.length === 0 ? (
                <p className="context-empty px-3 py-1.5 text-[10.5px] text-faint">
                  Working tree is clean.
                </p>
              ) : (
                <ul className="context-git-list">
                  {git.changedFiles.slice(0, 4).map((file) => (
                    <li
                      key={file}
                      className="flex items-center gap-1.5 px-3 py-0.5 font-mono text-[10px] text-muted-foreground"
                      title={file}
                    >
                      <span
                        className="context-git-dot size-1 shrink-0 rounded-full bg-warning"
                        aria-hidden="true"
                      />
                      <span className="truncate">{shortPath(file, 2)}</span>
                    </li>
                  ))}
                </ul>
              )}
              {git.changedFiles.length > 4 ? (
                <button
                  type="button"
                  className="context-more w-full rounded-[4px] px-3 py-1 text-left text-[10px] text-info hover:bg-raised hover:underline"
                  onClick={() =>
                    repository &&
                    onSelectView({ name: "project", id: repository.id })
                  }
                >
                  +{git.changedFiles.length - 4} more changed paths
                </button>
              ) : null}
            </>
          )}
        </section>
      </div>
    </aside>
  );
}
