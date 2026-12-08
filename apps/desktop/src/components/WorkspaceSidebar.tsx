import {
  ChevronDown,
  ChevronRight,
  Folder,
  FolderOpen,
  RefreshCw,
} from "lucide-react";
import { useMemo, useState } from "react";

import { relativeTime, shortPath } from "../lib/format";
import type { DashboardSnapshot, View } from "../lib/types";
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
    <aside className="explorer" aria-label="Workspace context">
      <header className="context-head">
        <h1>Workspace Context</h1>
        <button
          type="button"
          className="context-icon"
          onClick={onRefresh}
          disabled={refreshing}
          aria-label="Scan workspace"
          title="Scan workspace"
        >
          <RefreshCw size={13} className={refreshing ? "spin" : undefined} />
        </button>
      </header>

      <div className="context-scroll">
        <section className="context-section">
          <button
            type="button"
            className="context-section-head"
            aria-expanded={!collapsed.projects}
            onClick={() => toggleSection("projects")}
          >
            {collapsed.projects ? (
              <ChevronRight size={12} aria-hidden="true" />
            ) : (
              <ChevronDown size={12} aria-hidden="true" />
            )}
            <span>Projects</span>
            <span className="context-section-meta">
              {dashboard?.totalProjects ?? 0}
            </span>
          </button>

          {collapsed.projects ? null : visibleProjects.length === 0 ? (
            <p className="context-empty">
              No workspaces yet. Open a folder with the Developaa extension.
            </p>
          ) : (
            <div className="context-project-list">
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
                    className={`context-project${contextual ? " active" : ""}`}
                    onClick={() =>
                      onSelectView({ name: "project", id: project.id })
                    }
                    title={`${project.rootPath} — ${project.framework ?? project.language}`}
                  >
                    <span className="context-project-main">
                      {contextual ? (
                        <FolderOpen size={13} aria-hidden="true" />
                      ) : (
                        <Folder size={13} aria-hidden="true" />
                      )}
                      <span className="context-project-name">
                        {project.name}
                      </span>
                    </span>
                    <span className="context-project-meta">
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
                  className="context-more"
                  onClick={() => onSelectView({ name: "projects" })}
                >
                  +{hiddenProjects} more workspaces
                </button>
              ) : null}
            </div>
          )}
        </section>

        <section className="context-section">
          <button
            type="button"
            className="context-section-head"
            aria-expanded={!collapsed.bridges}
            onClick={() => toggleSection("bridges")}
          >
            {collapsed.bridges ? (
              <ChevronRight size={12} aria-hidden="true" />
            ) : (
              <ChevronDown size={12} aria-hidden="true" />
            )}
            <span>IDE Bridges</span>
            <span
              className={`context-section-meta${
                activeBridges > 0 ? " tone-success" : ""
              }`}
            >
              {activeBridges > 0
                ? `${activeBridges} active`
                : `${bridges.length} known`}
            </span>
          </button>

          {collapsed.bridges ? null : bridges.length === 0 ? (
            <p className="context-empty">Waiting for an IDE connection.</p>
          ) : (
            <ul className="context-ide-list">
              {bridges.map((bridge) => (
                <li
                  key={bridge.name}
                  className="context-ide"
                  title={`${bridge.name} ${bridge.version} · ${
                    bridge.projectCount
                  } workspace${bridge.projectCount === 1 ? "" : "s"} · seen ${relativeTime(
                    bridge.lastSeenAt
                  )}`}
                >
                  <span className="context-ide-main">
                    <span
                      className={`context-dot ${bridge.live ? "live" : "idle"}`}
                      aria-hidden="true"
                    />
                    <span className="context-ide-name">{bridge.name}</span>
                  </span>
                  <code className="context-ide-file">
                    {bridge.activeFile ? fileName(bridge.activeFile) : "Standby"}
                  </code>
                </li>
              ))}
            </ul>
          )}
        </section>

        <section className="context-section context-git">
          <button
            type="button"
            className="context-section-head"
            aria-expanded={!collapsed.git}
            onClick={() => toggleSection("git")}
          >
            {collapsed.git ? (
              <ChevronRight size={12} aria-hidden="true" />
            ) : (
              <ChevronDown size={12} aria-hidden="true" />
            )}
            <span>Git Activity</span>
            {git ? (
              <span className="context-branch" title={git.upstream}>
                {branch}
              </span>
            ) : (
              <span className="context-section-meta">—</span>
            )}
          </button>

          {collapsed.git ? null : !git ? (
            <p className="context-empty">
              No repository state reported for these workspaces.
            </p>
          ) : (
            <>
              <div className="context-git-summary">
                <span>
                  <strong>{changes}</strong> changes
                </span>
                <span>
                  ↑{git.ahead} ↓{git.behind}
                </span>
                <button
                  type="button"
                  className="context-git-open"
                  onClick={() =>
                    repository &&
                    onSelectView({ name: "project", id: repository.id })
                  }
                >
                  {repository?.name}
                </button>
              </div>
              {git.changedFiles.length === 0 ? (
                <p className="context-empty">Working tree is clean.</p>
              ) : (
                <ul className="context-git-list">
                  {git.changedFiles.slice(0, 4).map((file) => (
                    <li key={file} title={file}>
                      <span className="context-git-dot" aria-hidden="true" />
                      <span>{shortPath(file, 2)}</span>
                    </li>
                  ))}
                </ul>
              )}
              {git.changedFiles.length > 4 ? (
                <button
                  type="button"
                  className="context-more"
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
