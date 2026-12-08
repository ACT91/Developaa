import { ChevronRight } from "lucide-react";
import { useMemo } from "react";

import { ErrorState } from "../components/ErrorState";
import { IssuesTable } from "../components/IssuesTable";
import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { ProjectTable } from "../components/ProjectTable";
import { StatStrip } from "../components/StatStrip";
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
  const { dashboard, loading, error, refresh } = useDevelopaa();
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
      .slice(0, 4);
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
  const stripTone =
    tone === "good" ? "success" : tone === "fair" ? "warning" : "error";
  const healthLabel =
    tone === "good" ? "Healthy" : tone === "fair" ? "Needs attention" : "At risk";
  const maxSignal = signals[0]?.[1] ?? 1;

  return (
    <div className="page">
      <StatStrip
        items={[
          {
            label: "Projects",
            value: dashboard.totalProjects,
            hint: `${activeEditors.length} active`,
          },
          {
            label: "Errors",
            value: dashboard.totalErrors,
            tone: dashboard.totalErrors > 0 ? "error" : "default",
            hint: `${totalDiagnostics} findings`,
          },
          {
            label: "Warnings",
            value: dashboard.totalWarnings,
            tone: dashboard.totalWarnings > 0 ? "warning" : "default",
            hint: `${totalAffected} files affected`,
          },
          {
            label: "Working trees",
            value: `${dirtyRepos}/${dashboard.totalProjects}`,
            hint: "with local changes",
          },
          {
            label: "Health",
            value: dashboard.averageHealth,
            tone: stripTone,
            meter: dashboard.averageHealth,
            hint: healthLabel,
          },
        ]}
      />

      <div className="dashboard-workspace">
        <div className="dashboard-main">
          <Panel
            title="Priority queue"
            meta={`${filteredIssues.length} findings`}
            action={
              <button
                type="button"
                className="link-button"
                onClick={() => onNavigate({ name: "diagnostics" })}
              >
                All diagnostics
                <ChevronRight size={12} />
              </button>
            }
            flush
          >
            <IssuesTable
              issues={filteredIssues.slice(0, 8)}
              onOpenProject={onOpenProject}
              emptyTitle={
                normalizedQuery
                  ? "No matching issues"
                  : "Nothing needs attention"
              }
              emptyDescription={
                normalizedQuery
                  ? "No diagnostics match your search."
                  : "Your connected workspaces are clean."
              }
            />
          </Panel>

          <Panel
            title="Projects"
            meta={`${filteredProjects.length}`}
            action={
              <button
                type="button"
                className="link-button"
                onClick={() => onNavigate({ name: "projects" })}
              >
                View all
                <ChevronRight size={12} />
              </button>
            }
            flush
          >
            <ProjectTable
              projects={filteredProjects.slice(0, 6)}
              onOpen={onOpenProject}
              compact
            />
          </Panel>
        </div>

        <div className="dashboard-rail">
          <Panel title="Environment health">
            <div className="health-summary">
              <strong className={`health-score tone-${tone}`}>
                {dashboard.averageHealth}
              </strong>
              <div className="health-summary-copy">
                <span>{healthLabel}</span>
                <span className="muted">
                  {totalAffected} files need attention
                </span>
              </div>
            </div>
            <div className={`health-meter tone-${tone}`}>
              <span style={{ width: `${dashboard.averageHealth}%` }} />
            </div>
            <div className="health-grid">
              <div>
                <span>Errors</span>
                <strong className="text-error">{dashboard.totalErrors}</strong>
              </div>
              <div>
                <span>Warnings</span>
                <strong className="text-warning">
                  {dashboard.totalWarnings}
                </strong>
              </div>
              <div>
                <span>Findings</span>
                <strong>{totalDiagnostics}</strong>
              </div>
              <div>
                <span>Dirty repos</span>
                <strong>{dirtyRepos}</strong>
              </div>
            </div>
          </Panel>

          <Panel title="Recurring signals">
            {signals.length === 0 ? (
              <p className="panel-note">
                No repeated rules yet. Signals appear when diagnostics share a
                rule or source.
              </p>
            ) : (
              <div className="signal-list">
                {signals.map(([rule, count]) => (
                  <div className="signal-row" key={rule}>
                    <div className="signal-head">
                      <code>{rule}</code>
                      <span>{count}</span>
                    </div>
                    <div className="signal-track">
                      <span style={{ width: `${(count / maxSignal) * 100}%` }} />
                    </div>
                  </div>
                ))}
              </div>
            )}
          </Panel>

          <Panel title="Active editors">
            {activeEditors.length === 0 ? (
              <p className="panel-note">No active editor context right now.</p>
            ) : (
              <div className="editor-list">
                {activeEditors.map((project) => (
                  <button
                    key={project.id}
                    type="button"
                    className="editor-row"
                    onClick={() => onOpenProject(project.id)}
                  >
                    <span className="editor-dot" />
                    <span className="editor-copy">
                      <strong>{project.name}</strong>
                      <span>{project.activity?.activeFile}</span>
                    </span>
                    <span className="editor-time">
                      {relativeTime(project.activity?.updatedAt)}
                    </span>
                  </button>
                ))}
              </div>
            )}
          </Panel>
        </div>
      </div>
    </div>
  );
}
