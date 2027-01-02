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
import { Button } from "./ui/button";
import { Spinner } from "./ui/spinner";
import { ScrollArea } from "./ui/scroll-area";
import { Separator } from "./ui/separator";
import { Tooltip, TooltipContent, TooltipTrigger } from "./ui/tooltip";

interface WorkspaceSidebarProps {
  view: View;
  dashboard: DashboardSnapshot | null;
  refreshing: boolean;
  onRefresh: () => void;
  onSelectView: (view: View) => void;
}

type SectionKey = "projects" | "bridges" | "git";

const sectionHead =
  "context-section-head flex h-7 w-full items-center justify-start gap-1.5 rounded-[3px] px-2 text-left text-[10px] font-semibold tracking-[0.08em] text-muted-foreground uppercase transition-colors hover:bg-raised/70 hover:text-foreground";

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
        <h2 className="truncate text-[10px] font-semibold tracking-[0.1em] text-muted-foreground uppercase">
          Workspace Context
        </h2>
        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="ghost"
              size="icon-sm"
              onClick={onRefresh}
              disabled={refreshing}
              aria-label="Scan workspace"
            >
              {refreshing ? (
                <Spinner className="size-[13px]" aria-hidden="true" />
              ) : (
                <RefreshCw size={13} aria-hidden="true" />
              )}
            </Button>
          </TooltipTrigger>
          <TooltipContent>Scan workspace</TooltipContent>
        </Tooltip>
      </header>

      <ScrollArea className="context-scroll flex-1">
        <div className="px-1 py-1.5">
          {/* Projects section */}
          <section className="context-section">
            <Button
              type="button"
              variant="ghost"
              size="sm"
              className={sectionHead}
              aria-expanded={!collapsed.projects}
              onClick={() => toggleSection("projects")}
            >
              {collapsed.projects ? (
                <ChevronRight size={12} aria-hidden="true" className="shrink-0 text-faint" />
              ) : (
                <ChevronDown size={12} aria-hidden="true" className="shrink-0 text-faint" />
              )}
              <span>Projects</span>
              <span className="context-section-meta ml-auto text-[10px] font-normal text-faint tabular-nums">
                {dashboard?.totalProjects ?? 0}
              </span>
            </Button>

            {collapsed.projects ? null : visibleProjects.length === 0 ? (
              <p className="context-empty px-3 py-2 text-[10.5px] leading-relaxed text-faint">
                No projects yet. Add a local folder from Projects.
              </p>
            ) : (
              <div className="context-project-list mt-0.5">
                {visibleProjects.map((project) => {
                  const selected = view.name === "project" && view.id === project.id;
                  const contextual =
                    selected || (view.name !== "project" && recent?.id === project.id);
                  const projectChanges = gitChangeCount(project.git);
                  return (
                    <Tooltip key={project.id}>
                      <TooltipTrigger asChild>
                        <Button
                          type="button"
                          variant="ghost"
                          size="sm"
                          className={cn(
                            "context-project relative flex h-7 w-full items-center justify-between gap-2 rounded-[3px] py-0 pr-2 pl-4 text-left text-[11px] font-normal text-muted-foreground transition-colors hover:bg-raised/70 hover:text-foreground",
                            contextual && "active bg-raised/80 text-foreground"
                          )}
                          onClick={() => onSelectView({ name: "project", id: project.id })}
                          aria-current={selected ? "page" : undefined}
                        >
                          <span className="context-project-main flex min-w-0 items-center gap-1.5">
                            <span className="contents">
                              {contextual ? (
                                <FolderOpen size={13} aria-hidden="true" className="shrink-0 text-info" />
                              ) : (
                                <Folder size={13} aria-hidden="true" className="shrink-0 text-faint" />
                              )}
                            </span>
                            <span className="context-project-name truncate">{project.name}</span>
                          </span>
                          <span className="context-project-meta max-w-[92px] shrink-0 truncate font-mono text-[9px] text-faint">
                            {project.git?.isRepository
                              ? `${project.git.branch ?? "detached"}${projectChanges > 0 ? "*" : ""}`
                              : "no git"}
                          </span>
                        </Button>
                      </TooltipTrigger>
                      <TooltipContent side="right">
                        {project.rootPath} — {project.framework ?? project.language}
                      </TooltipContent>
                    </Tooltip>
                  );
                })}
                {hiddenProjects > 0 ? (
                  <Button
                    variant="ghost"
                    size="sm"
                    className="context-more w-full justify-start rounded-[4px] px-3 py-1 text-left text-[10px] text-info"
                    onClick={() => onSelectView({ name: "projects" })}
                  >
                    +{hiddenProjects} more workspaces
                  </Button>
                ) : null}
              </div>
            )}
          </section>

          <Separator className="my-2" />

          {/* IDE Bridges section */}
          <section className="context-section">
            <Button
              type="button"
              variant="ghost"
              size="sm"
              className={sectionHead}
              aria-expanded={!collapsed.bridges}
              onClick={() => toggleSection("bridges")}
            >
              {collapsed.bridges ? (
                <ChevronRight size={12} aria-hidden="true" className="shrink-0 text-faint" />
              ) : (
                <ChevronDown size={12} aria-hidden="true" className="shrink-0 text-faint" />
              )}
              <span>IDE Bridges</span>
              <span
                className={cn(
                  "context-section-meta ml-auto text-[10px] font-normal tabular-nums",
                  activeBridges > 0 ? "text-success" : "text-faint"
                )}
              >
                {activeBridges > 0
                  ? `${activeBridges} active`
                  : `${bridges.length} known`}
              </span>
            </Button>

            {collapsed.bridges ? null : bridges.length === 0 ? (
              <p className="context-empty px-3 py-2 text-[10.5px] text-faint">
                Waiting for an IDE connection.
              </p>
            ) : (
              <ul className="context-ide-list mt-0.5">
                {bridges.map((bridge) => (
                  <Tooltip key={bridge.name}>
                    <TooltipTrigger asChild>
                      <li className="context-ide flex h-7 items-center gap-2 px-3 text-[11px] text-muted-foreground">
                        <span className="context-ide-main flex min-w-0 items-center gap-2">
                          <span
                            className={cn(
                              "context-dot size-1.5 shrink-0 rounded-full",
                              bridge.live ? "bg-success" : "bg-line-strong"
                            )}
                            aria-hidden="true"
                          />
                          <span className="context-ide-name truncate">{bridge.name}</span>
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
                    </TooltipTrigger>
                    <TooltipContent side="right">
                      {bridge.name} {bridge.version} · {bridge.projectCount} workspace
                      {bridge.projectCount === 1 ? "" : "s"} · seen {relativeTime(bridge.lastSeenAt)}
                    </TooltipContent>
                  </Tooltip>
                ))}
              </ul>
            )}
          </section>

          <Separator className="my-2" />

          {/* Git section */}
          <section className="context-section context-git">
            <Button
              type="button"
              variant="ghost"
              size="sm"
              className={sectionHead}
              aria-expanded={!collapsed.git}
              onClick={() => toggleSection("git")}
            >
              {collapsed.git ? (
                <ChevronRight size={12} aria-hidden="true" className="shrink-0 text-faint" />
              ) : (
                <ChevronDown size={12} aria-hidden="true" className="shrink-0 text-faint" />
              )}
              <span>Git Activity</span>
              {git ? (
                <span className="context-section-meta ml-auto text-[10px] font-normal text-faint tabular-nums">
                  {changes} {changes === 1 ? "change" : "changes"}
                </span>
              ) : (
                <span className="context-section-meta ml-auto text-[10px] text-faint">—</span>
              )}
            </Button>

            {collapsed.git ? null : !git ? (
              <p className="context-empty px-3 py-2 text-[10.5px] leading-relaxed text-faint">
                No repository state reported for these workspaces.
              </p>
            ) : (
              <>
                <div className="context-git-summary flex flex-wrap items-center gap-x-2 gap-y-1 px-3 py-1.5 text-[10.5px] text-muted-foreground">
                  <Tooltip>
                    <TooltipTrigger asChild>
                      <span className="flex min-w-0 max-w-[150px] items-center gap-1 text-info cursor-default" title={git.upstream}>
                        <GitBranch size={10} aria-hidden="true" className="shrink-0" />
                        <span className="truncate">{branch}</span>
                      </span>
                    </TooltipTrigger>
                    <TooltipContent>{git.upstream ?? branch}</TooltipContent>
                  </Tooltip>
                  <span className="font-mono text-[9px] text-faint">
                    ↑{git.ahead} ↓{git.behind}
                  </span>
                  <Button
                    variant="link"
                    size="sm"
                    className="context-git-open ml-auto max-w-[92px] h-auto truncate p-0 text-[10.5px] text-info"
                    onClick={() =>
                      repository && onSelectView({ name: "project", id: repository.id })
                    }
                  >
                    {repository?.name}
                  </Button>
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
                        <span className="size-1 shrink-0 rounded-full bg-warning" aria-hidden="true" />
                        <span className="truncate">{shortPath(file, 2)}</span>
                      </li>
                    ))}
                  </ul>
                )}
                {git.changedFiles.length > 4 ? (
                  <Button
                    variant="ghost"
                    size="sm"
                    className="context-more w-full justify-start rounded-[4px] px-3 py-1 text-left text-[10px] text-info"
                    onClick={() =>
                      repository && onSelectView({ name: "project", id: repository.id })
                    }
                  >
                    +{git.changedFiles.length - 4} more changed paths
                  </Button>
                ) : null}
              </>
            )}
          </section>
        </div>
      </ScrollArea>
    </aside>
  );
}
