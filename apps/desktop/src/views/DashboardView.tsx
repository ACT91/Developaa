import {
  Activity,
  AlertCircle,
  AlertTriangle,
  ArrowRight,
  ChevronRight,
  Cpu,
  FolderKanban,
  Gauge,
  GitBranch,
  Sparkles,
  Zap,
} from "lucide-react";
import { useMemo } from "react";

import { ErrorState } from "../components/ErrorState";
import { HealthRing } from "../components/HealthRing";
import { IssuesTable } from "../components/IssuesTable";
import { LoadingState } from "../components/LoadingState";
import { ProjectCard } from "../components/ProjectCard";
import { StatCard } from "../components/StatCard";
import { healthTone, relativeTime } from "../lib/format";
import type { View } from "../lib/types";
import { useDevelopaa } from "../state/DevelopaaProvider";

interface DashboardViewProps {
  query: string;
  onNavigate: (view: View) => void;
  onOpenProject: (id: string) => void;
}

export function DashboardView({
  query,
  onNavigate,
  onOpenProject,
}: DashboardViewProps) {
  const { dashboard, loading, error, refresh, lastUpdated } = useDevelopaa();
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

  const filteredIssues = useMemo(() => {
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
      .slice(0, 6);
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
        .slice(0, 4),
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

  const totalAffected = dashboard.projects.reduce(
    (sum, project) => sum + project.analysis.affectedFiles,
    0
  );
  const totalDiagnostics = dashboard.projects.reduce(
    (sum, project) => sum + project.analysis.totalDiagnostics,
    0
  );
  const dirtyRepos = dashboard.projects.filter((project) => {
    const git = project.git;
    return (
      git?.isRepository &&
      git.staged + git.modified + git.untracked + git.deleted + git.renamed > 0
    );
  }).length;
  const tone = healthTone(dashboard.averageHealth);

  return (
    <div className="page dashboard-page">
      <header className="hero">
        <div className="hero-copy">
          <span className="eyebrow">
            <Sparkles size={13} />
            Local developer intelligence
          </span>
          <h1>
            Everything your IDE
            <br />
            <span className="gradient-text">can&apos;t see</span> on its own.
          </h1>
          <p>
            Diagnostics, git state, and project health from every workspace —
            fused by a local Rust engine and kept on this device.
          </p>
          <div className="hero-meta">
            <span>
              <span className={`status-dot ${dashboard ? "live" : "demo"}`} />
              {dashboard.totalProjects} projects connected
            </span>
            <span>
              <Cpu size={13} />
              Analyzed {relativeTime(lastUpdated)}
            </span>
            <span>
              <GitBranch size={13} />
              {dirtyRepos} dirty {dirtyRepos === 1 ? "repository" : "repositories"}
            </span>
          </div>
        </div>

        <div className="hero-orbit" aria-hidden="true">
          <div className="orbit-ring orbit-ring-1" />
          <div className="orbit-ring orbit-ring-2" />
          <div className="orbit-core">
            <span>{dashboard.averageHealth}</span>
            <small>health</small>
          </div>
          <span className="orbit-node node-a" />
          <span className="orbit-node node-b" />
          <span className="orbit-node node-c" />
        </div>
      </header>

      <section className="stat-grid" aria-label="Workspace summary">
        <StatCard
          label="Projects"
          value={dashboard.totalProjects}
          hint={`${activeEditors.length} active in the last hour`}
          icon={FolderKanban}
          tone="accent"
          spark={[36, 48, 42, 64, 58, 76, 70]}
        />
        <StatCard
          label="Open errors"
          value={dashboard.totalErrors}
          hint={
            dashboard.totalErrors === 0
              ? "No blocking diagnostics"
              : "Across all connected workspaces"
          }
          icon={AlertCircle}
          tone={dashboard.totalErrors > 0 ? "error" : "success"}
          spark={[22, 36, 28, 44, 32, 26, 18]}
        />
        <StatCard
          label="Warnings"
          value={dashboard.totalWarnings}
          hint={`${totalDiagnostics} total diagnostics`}
          icon={AlertTriangle}
          tone={dashboard.totalWarnings > 0 ? "warning" : "success"}
          spark={[30, 38, 34, 52, 46, 40, 34]}
        />
        <StatCard
          label="Environment health"
          value={dashboard.averageHealth}
          hint={`${totalAffected} files need attention`}
          icon={Gauge}
          tone={tone === "good" ? "success" : tone === "fair" ? "warning" : "error"}
          spark={[58, 62, 60, 68, 72, 76, 82]}
        />
      </section>

      <div className="dashboard-grid">
        <section className="panel projects-panel">
          <div className="panel-head">
            <div>
              <span className="panel-kicker">Workspaces</span>
              <h2>
                Projects
                <span className="count-pill">{filteredProjects.length}</span>
              </h2>
            </div>
            <button
              type="button"
              className="link-button"
              onClick={() => onNavigate({ name: "projects" })}
            >
              View all
              <ChevronRight size={14} />
            </button>
          </div>

          {filteredProjects.length === 0 ? (
            <div className="panel-empty">
              <FolderKanban size={20} />
              <strong>No projects match “{query}”</strong>
              <span>Try a different search or open a workspace in your IDE.</span>
            </div>
          ) : (
            <div className="project-grid">
              {filteredProjects.slice(0, 4).map((project) => (
                <ProjectCard
                  key={project.id}
                  project={project}
                  onOpen={onOpenProject}
                />
              ))}
            </div>
          )}
        </section>

        <aside className="panel health-panel">
          <div className="panel-head compact">
            <div>
              <span className="panel-kicker">Signals</span>
              <h2>Environment health</h2>
            </div>
            <Activity size={16} className="panel-icon" />
          </div>

          <div className="health-focus">
            <HealthRing
              score={dashboard.averageHealth}
              size={156}
              stroke={7}
              label="score"
            />
            <div className="health-copy">
              <span className={`health-label health-${tone}`}>
                {tone === "good"
                  ? "Healthy"
                  : tone === "fair"
                    ? "Needs attention"
                    : "At risk"}
              </span>
              <p>
                {tone === "good"
                  ? "Your workspace is in good shape. Keep an eye on warnings before they become errors."
                  : tone === "fair"
                    ? "A few issues are pulling the score down. The priority queue highlights where to start."
                    : "Several errors are blocking project health. Resolve the top issues first."}
              </p>
            </div>
          </div>

          <div className="health-breakdown">
            <div>
              <span>Errors</span>
              <strong className="text-error">{dashboard.totalErrors}</strong>
            </div>
            <div>
              <span>Warnings</span>
              <strong className="text-warning">{dashboard.totalWarnings}</strong>
            </div>
            <div>
              <span>Affected files</span>
              <strong>{totalAffected}</strong>
            </div>
          </div>

          <button
            type="button"
            className="button secondary full"
            onClick={() => onNavigate({ name: "diagnostics" })}
          >
            Review diagnostics
            <ArrowRight size={14} />
          </button>
        </aside>

        <section className="panel issues-panel">
          <div className="panel-head">
            <div>
              <span className="panel-kicker">Triage</span>
              <h2>
                Priority queue
                <span className="count-pill">{filteredIssues.length}</span>
              </h2>
            </div>
            <button
              type="button"
              className="link-button"
              onClick={() => onNavigate({ name: "diagnostics" })}
            >
              All diagnostics
              <ChevronRight size={14} />
            </button>
          </div>
          <IssuesTable
            issues={filteredIssues.slice(0, 6)}
            onOpenProject={onOpenProject}
            emptyTitle={
              normalizedQuery ? "No matching issues" : "Nothing needs attention"
            }
            emptyDescription={
              normalizedQuery
                ? "No diagnostics match your search."
                : "Your connected workspaces are clean."
            }
          />
        </section>

        <aside className="panel signals-panel">
          <div className="panel-head compact">
            <div>
              <span className="panel-kicker">Patterns</span>
              <h2>Recurring signals</h2>
            </div>
            <Zap size={16} className="panel-icon" />
          </div>

          <div className="signal-list">
            {signals.length === 0 ? (
              <p className="muted small">
                No repeated rules yet. Signals appear when multiple diagnostics
                share a rule or source.
              </p>
            ) : (
              signals.map(([rule, count]) => {
                const max = signals[0][1] || 1;
                return (
                  <div className="signal-row" key={rule}>
                    <div className="signal-label">
                      <code>{rule}</code>
                      <span>{count}</span>
                    </div>
                    <div className="signal-track">
                      <span style={{ width: `${(count / max) * 100}%` }} />
                    </div>
                  </div>
                );
              })
            )}
          </div>

          <div className="signal-separator" />

          <div className="active-list">
            <span className="mini-label">Active editors</span>
            {activeEditors.length === 0 ? (
              <p className="muted small">No active editor context right now.</p>
            ) : (
              activeEditors.map((project) => (
                <button
                  key={project.id}
                  type="button"
                  className="active-row"
                  onClick={() => onOpenProject(project.id)}
                >
                  <span className="active-dot" />
                  <span className="active-copy">
                    <strong>{project.name}</strong>
                    <span>{project.activity?.activeFile}</span>
                  </span>
                  <span className="active-time">
                    {relativeTime(project.activity?.updatedAt)}
                  </span>
                </button>
              ))
            )}
          </div>
        </aside>
      </div>
    </div>
  );
}
