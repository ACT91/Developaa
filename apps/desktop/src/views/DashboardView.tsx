import {
  ChevronRight,
  CircleAlert,
  Info,
  Lightbulb,
  LockKeyhole,
  TriangleAlert,
} from "lucide-react";
import { useMemo } from "react";

import { ErrorState } from "../components/ErrorState";
import { LoadingState } from "../components/LoadingState";
import { StatStrip } from "../components/StatStrip";
import { healthTone, relativeTime, shortPath } from "../lib/format";
import type { PriorityIssue, Severity, View } from "../lib/types";
import {
  collectIdeBridges,
  dirtyProjectCount,
  gitChangeCount,
  recentProject,
  totalGitChanges,
} from "../lib/workspace";
import { useDevelopaa } from "../state/DevelopaaProvider";

interface DashboardViewProps {
  query: string;
  onNavigate: (view: View) => void;
  onOpenProject: (id: string) => void;
}

function SeverityIcon({ severity }: { severity: Severity }) {
  const Icon =
    severity === "error"
      ? CircleAlert
      : severity === "warning"
        ? TriangleAlert
        : severity === "information"
          ? Info
          : Lightbulb;
  return (
    <Icon
      size={13}
      strokeWidth={1.8}
      className={`dashboard-severity severity-${severity}`}
      aria-hidden="true"
    />
  );
}

function healthLabel(score: number): string {
  const tone = healthTone(score);
  return tone === "good"
    ? "Healthy"
    : tone === "fair"
      ? "Fair"
      : "Needs attention";
}

export function DashboardView({
  query,
  onNavigate,
  onOpenProject,
}: DashboardViewProps) {
  const { api, dashboard, runtime, loading, error, refresh, lastUpdated } =
    useDevelopaa();
  const normalizedQuery = query.trim().toLowerCase();

  const filteredProjects = useMemo(() => {
    if (!dashboard) {
      return [];
    }
    if (!normalizedQuery) {
      return dashboard.projects;
    }
    return dashboard.projects.filter((project) =>
      [project.name, project.rootPath, project.language, project.framework]
        .filter(Boolean)
        .some((value) => value!.toLowerCase().includes(normalizedQuery))
    );
  }, [dashboard, normalizedQuery]);

  const filteredIssues = useMemo<PriorityIssue[]>(() => {
    if (!dashboard) {
      return [];
    }
    const issues = dashboard.priorityIssues ?? [];
    if (!normalizedQuery) {
      return issues;
    }
    return issues.filter((issue) =>
      [
        issue.projectName,
        issue.diagnostic.message,
        issue.diagnostic.file,
        issue.diagnostic.code,
        issue.diagnostic.source,
      ]
        .filter(Boolean)
        .some((value) => value!.toLowerCase().includes(normalizedQuery))
    );
  }, [dashboard, normalizedQuery]);

  const signals = useMemo(() => {
    const counts = new Map<string, number>();
    for (const project of filteredProjects) {
      for (const rule of project.analysis.topRules) {
        counts.set(rule.rule, (counts.get(rule.rule) ?? 0) + rule.count);
      }
    }
    return Array.from(counts.entries())
      .sort((left, right) => right[1] - left[1])
      .slice(0, 5);
  }, [filteredProjects]);

  const activeEditors = useMemo(
    () =>
      filteredProjects
        .filter((project) => project.activity?.activeFile)
        .sort((left, right) =>
          (right.activity?.updatedAt ?? "").localeCompare(
            left.activity?.updatedAt ?? ""
          )
        )
        .slice(0, 3),
    [filteredProjects]
  );

  if (loading && !dashboard) {
    return (
      <div className="page">
        <LoadingState label="Scanning your local workspaces…" />
      </div>
    );
  }

  if (error && !dashboard) {
    return (
      <div className="page">
        <ErrorState message={error} onRetry={refresh} />
      </div>
    );
  }

  if (!dashboard) {
    return null;
  }

  const live = api?.live ?? false;
  const projects = filteredProjects;
  const dirtyRepos = dirtyProjectCount(dashboard.projects);
  const changes = totalGitChanges(dashboard.projects);
  const bridges = collectIdeBridges(dashboard.projects);
  const recent = recentProject(dashboard.projects);
  const tone = healthTone(dashboard.averageHealth);
  const health = healthLabel(dashboard.averageHealth);
  const maxSignal = signals[0]?.[1] ?? 1;
  const diagnosticsCount = dashboard.totalErrors + dashboard.totalWarnings;

  return (
    <div className="dashboard-view">
      <StatStrip
        band
        items={[
          {
            label: "Workspaces",
            value: `${dashboard.totalProjects} tracked`,
            detail: `${bridges.length} IDE ${
              bridges.length === 1 ? "bridge" : "bridges"
            }`,
            detailTone: "accent",
          },
          {
            label: "Diagnostics",
            value: `${dashboard.totalErrors} ${
              dashboard.totalErrors === 1 ? "error" : "errors"
            }`,
            tone: dashboard.totalErrors > 0 ? "error" : "success",
            detail: `${dashboard.totalWarnings} ${
              dashboard.totalWarnings === 1 ? "warning" : "warnings"
            }`,
            detailTone: dashboard.totalWarnings > 0 ? "warning" : "default",
          },
          {
            label: "Working trees",
            value: `${dirtyRepos} dirty`,
            tone: dirtyRepos > 0 ? "warning" : "success",
            detail: `${changes} changed ${
              changes === 1 ? "path" : "paths"
            }`,
            detailTone: changes > 0 ? "warning" : "default",
          },
          {
            label: "Workspace health",
            value: `${dashboard.averageHealth}/100`,
            tone:
              tone === "good" ? "success" : tone === "fair" ? "warning" : "error",
            detail: health,
            detailTone:
              tone === "good" ? "success" : tone === "fair" ? "warning" : "error",
          },
        ]}
      />

      <div className="dashboard-grid">
        <section
          className="dashboard-column dashboard-left"
          aria-label="Diagnostics and recurring rules"
        >
          <div className="dashboard-section dashboard-diagnostics">
            <header className="dashboard-section-head">
              <div className="dashboard-section-title">
                <span>Diagnostics</span>
                <span className="dashboard-head-count">
                  {normalizedQuery ? filteredIssues.length : diagnosticsCount}
                </span>
              </div>
              <div className="dashboard-section-tools">
                <span className="dashboard-section-meta">
                  <span className={`status-dot ${live ? "live" : "demo"}`} />
                  {normalizedQuery
                    ? "Filtered results"
                    : live
                      ? "From IDE bridges"
                      : "Demo data"}
                </span>
                <button
                  type="button"
                  className="link-button"
                  onClick={() => onNavigate({ name: "diagnostics" })}
                >
                  View all
                  <ChevronRight size={12} />
                </button>
              </div>
            </header>

            {filteredIssues.length === 0 ? (
              <div className="dashboard-empty">
                <TriangleAlert size={15} />
                <span>
                  {normalizedQuery
                    ? "No diagnostics match your search."
                    : "No actionable diagnostics. The connected workspaces are clean."}
                </span>
              </div>
            ) : (
              <ul className="dashboard-diagnostics-list">
                {filteredIssues.slice(0, 5).map((issue, index) => (
                  <li key={`${issue.workspaceId}-${issue.diagnostic.file}-${issue.diagnostic.line}-${index}`}>
                    <button
                      type="button"
                      className="dashboard-diagnostic"
                      onClick={() => onOpenProject(issue.workspaceId)}
                      title={`Open ${issue.projectName}`}
                    >
                      <SeverityIcon severity={issue.diagnostic.severity} />
                      <span className="dashboard-diagnostic-copy">
                        <span className="dashboard-diagnostic-message">
                          {issue.diagnostic.message}
                        </span>
                        <span
                          className="dashboard-diagnostic-path"
                          title={issue.diagnostic.file}
                        >
                          {shortPath(issue.diagnostic.file, 3)}:
                          {issue.diagnostic.line}:{issue.diagnostic.column}
                          <span className="dashboard-diagnostic-project">
                            {issue.projectName}
                          </span>
                        </span>
                      </span>
                      <code className="dashboard-diagnostic-code">
                        {issue.diagnostic.code ??
                          issue.diagnostic.source ??
                          "diagnostic"}
                      </code>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>

          <div className="dashboard-section dashboard-signals">
            <header className="dashboard-section-head">
              <div className="dashboard-section-title">
                <span>Recurring Rules</span>
                <span className="dashboard-head-count">{signals.length}</span>
              </div>
              <div className="dashboard-section-tools">
                <button
                  type="button"
                  className="link-button"
                  onClick={() => onNavigate({ name: "diagnostics" })}
                >
                  Inspect
                  <ChevronRight size={12} />
                </button>
              </div>
            </header>

            {signals.length === 0 ? (
              <div className="dashboard-empty">
                <Info size={15} />
                <span>
                  {normalizedQuery
                    ? "No recurring rules match your search."
                    : "Repeated rules appear when diagnostics share a code or source."}
                </span>
              </div>
            ) : (
              <div className="dashboard-rules">
                {signals.map(([rule, count]) => (
                  <div className="dashboard-rule" key={rule}>
                    <div className="dashboard-rule-head">
                      <code title={rule}>{rule}</code>
                      <span>{count}</span>
                    </div>
                    <span className="dashboard-rule-track">
                      <span
                        style={{ width: `${(count / maxSignal) * 100}%` }}
                      />
                    </span>
                  </div>
                ))}
              </div>
            )}
          </div>
        </section>

        <section
          className="dashboard-column dashboard-right"
          aria-label="Workspace projects, editors, and engine"
        >
          <div className="dashboard-section dashboard-projects">
            <header className="dashboard-section-head">
              <div className="dashboard-section-title">
                <span>Projects</span>
                <span className="dashboard-head-count">
                  {normalizedQuery ? projects.length : dashboard.totalProjects}
                </span>
              </div>
              <div className="dashboard-section-tools">
                <button
                  type="button"
                  className="link-button"
                  onClick={() => onNavigate({ name: "projects" })}
                >
                  Open all
                  <ChevronRight size={12} />
                </button>
              </div>
            </header>

            {projects.length === 0 ? (
              <div className="dashboard-empty">
                <Info size={15} />
                <span>
                  {normalizedQuery
                    ? "No projects match your search."
                    : "Open a workspace with the Developaa extension."}
                </span>
              </div>
            ) : (
              <ul className="dashboard-project-list">
                {projects.slice(0, 4).map((project) => {
                  const projectChanges = gitChangeCount(project.git);
                  const projectTone = healthTone(project.analysis.healthScore);
                  return (
                    <li key={project.id}>
                      <button
                        type="button"
                        className={`dashboard-project${
                          recent?.id === project.id ? " recent" : ""
                        }`}
                        onClick={() => onOpenProject(project.id)}
                        title={project.rootPath}
                      >
                        <span className="dashboard-project-copy">
                          <span className="dashboard-project-name">
                            {project.name}
                          </span>
                          <code className="dashboard-project-path">
                            {shortPath(project.rootPath, 3)}
                          </code>
                        </span>
                        <span className="dashboard-project-side">
                          <span className="dashboard-project-branch">
                            {project.git?.isRepository
                              ? `${project.git.branch ?? "detached"}${
                                  projectChanges > 0 ? "*" : ""
                                }`
                              : "no git"}
                          </span>
                          <span
                            className={`dashboard-project-health tone-${projectTone}`}
                          >
                            {project.analysis.healthScore}
                          </span>
                        </span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}
          </div>

          <div className="dashboard-section dashboard-editors">
            <header className="dashboard-section-head">
              <div className="dashboard-section-title">
                <span>Active Editors</span>
                <span className="dashboard-head-count">
                  {activeEditors.length}
                </span>
              </div>
            </header>

            {activeEditors.length === 0 ? (
              <div className="dashboard-empty">
                <Info size={15} />
                <span>No active editor context right now.</span>
              </div>
            ) : (
              <ul className="dashboard-editor-list">
                {activeEditors.map((project) => (
                  <li key={project.id}>
                    <button
                      type="button"
                      className="dashboard-editor"
                      onClick={() => onOpenProject(project.id)}
                    >
                      <span className="dashboard-editor-dot" aria-hidden="true" />
                      <span className="dashboard-editor-copy">
                        <span className="dashboard-editor-name">
                          {project.name}
                          <span className="dashboard-editor-ide">
                            {project.ide.name}
                          </span>
                        </span>
                        <code
                          className="dashboard-editor-file"
                          title={project.activity?.activeFile}
                        >
                          {shortPath(project.activity?.activeFile ?? "", 3)}
                        </code>
                      </span>
                      <span className="dashboard-editor-time">
                        {relativeTime(project.activity?.updatedAt)}
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>

          <div className="dashboard-section dashboard-engine">
            <header className="dashboard-section-head">
              <div className="dashboard-section-title">
                <span>Local Engine</span>
              </div>
              <span
                className={`dashboard-engine-state${live ? " live" : " demo"}`}
              >
                <span className={`status-dot ${live ? "live" : "demo"}`} />
                {live ? "Connected" : "Demo data"}
              </span>
            </header>

            <div className="dashboard-engine-grid">
              <span>Protocol</span>
              <code>{runtime?.protocolVersion ?? "waiting"}</code>
              <span>Core</span>
              <code>{runtime?.serverVersion ?? "not connected"}</code>
              <span>IDE links</span>
              <code>
                {runtime?.activeConnections ?? 0} active · {bridges.length}{" "}
                known
              </code>
              <span>Last sync</span>
              <code>{relativeTime(lastUpdated)}</code>
            </div>
            <p className="dashboard-privacy">
              <LockKeyhole size={12} />
              Diagnostics and repository metadata stay on this machine.
            </p>
          </div>
        </section>
      </div>
    </div>
  );
}
