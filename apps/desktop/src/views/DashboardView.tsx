import {
  ChevronRight,
  CircleAlert,
  ExternalLink,
  Info,
  Lightbulb,
  LockKeyhole,
  TriangleAlert,
} from "lucide-react";
import { useMemo } from "react";

import { ErrorState } from "../components/ErrorState";
import { LoadingState } from "../components/LoadingState";
import { StatStrip } from "../components/StatStrip";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Progress } from "../components/ui/progress";
import { openProjectInEditor } from "../lib/editor";
import { healthTone, relativeTime, shortPath } from "../lib/format";
import {
  countDiagnosticCoverage,
  coverageLabel,
  coverageSentence,
  dashboardDiagnosticsEmptyCopy,
} from "../lib/coverage";
import type { PriorityIssue, Severity, View } from "../lib/types";
import { cn } from "../lib/utils";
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
      className={cn(
        "dashboard-severity mt-0.5 shrink-0",
        severity === "error"
          ? "text-destructive"
          : severity === "warning"
            ? "text-warning"
            : severity === "information"
              ? "text-info"
              : "text-faint"
      )}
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

  const openIssueInEditor = (issue: PriorityIssue) => {
    const project = dashboard?.projects.find(
      (item) => item.id === issue.workspaceId
    );
    if (!api || !project) {
      return;
    }
    void openProjectInEditor({
      api,
      projectId: project.id,
      rootPath: project.rootPath,
      path: issue.diagnostic.file,
      line: issue.diagnostic.line,
      column: issue.diagnostic.column,
    });
  };

  if (loading && !dashboard) {
    return (
      <div className="page p-3">
        <LoadingState label="Scanning your local workspaces…" />
      </div>
    );
  }

  if (error && !dashboard) {
    return (
      <div className="page p-3">
        <ErrorState message={error} onRetry={refresh} />
      </div>
    );
  }

  if (!dashboard) {
    return (
      <div className="page p-3">
        <ErrorState
          title="Overview unavailable"
          message={
            error ??
            "No workspace data is available from the local runtime. Refresh to try again."
          }
          onRetry={refresh}
        />
      </div>
    );
  }

  const live = api?.live ?? false;
  const projects = filteredProjects;
  const dirtyRepos = dirtyProjectCount(dashboard.projects);
  const changes = totalGitChanges(dashboard.projects);
  const bridges = collectIdeBridges(dashboard.projects);
  const recent = recentProject(dashboard.projects);
  const coverage = countDiagnosticCoverage(dashboard.projects);
  const averageHealth = dashboard.averageHealth;
  const tone =
    averageHealth !== undefined ? healthTone(averageHealth) : undefined;
  const health = averageHealth !== undefined ? healthLabel(averageHealth) : null;
  const healthCoverageDetail =
    coverage.total === 0
      ? "No workspaces"
      : coverage.current === 0
        ? coverage.stale > 0
          ? "Stored diagnostics are stale"
          : "No diagnostics collected"
        : `${coverage.current} of ${coverage.total} with current diagnostics`;
  const maxSignal = signals[0]?.[1] ?? 1;
  const diagnosticsCount = dashboard.totalErrors + dashboard.totalWarnings;
  const diagnosticsTone =
    dashboard.totalErrors > 0
      ? "error"
      : coverage.current === 0
        ? "default"
        : "success";
  const diagnosticsDetail =
    coverage.current === 0
      ? coverage.stale > 0
        ? "Stale stored diagnostics"
        : "Not collected yet"
      : `${dashboard.totalWarnings} ${
          dashboard.totalWarnings === 1 ? "warning" : "warnings"
        }`;

  return (
    <div className="dashboard-view mx-auto w-full max-w-[1800px] p-3">
      <h1 className="sr-only">Project Overview</h1>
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
            tone: diagnosticsTone,
            detail: diagnosticsDetail,
            detailTone:
              coverage.current > 0 && dashboard.totalWarnings > 0
                ? "warning"
                : "default",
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
            value:
              averageHealth !== undefined
                ? `${averageHealth}/100`
                : "Not scored",
            tone:
              tone === undefined
                ? "default"
                : tone === "good"
                  ? "success"
                  : tone === "fair"
                    ? "warning"
                    : "error",
            detail:
              health !== null
                ? `${health} · ${healthCoverageDetail}`
                : healthCoverageDetail,
            detailTone:
              tone === undefined
                ? "default"
                : tone === "good"
                  ? "success"
                  : tone === "fair"
                    ? "warning"
                    : "error",
          },
        ]}
      />

      <div className="dashboard-grid grid grid-cols-[minmax(0,7fr)_minmax(0,5fr)] items-start gap-3 max-[1120px]:grid-cols-1">
        <section
          className="dashboard-column dashboard-left flex min-w-0 flex-col gap-3"
          aria-label="Diagnostics and recurring rules"
        >
          <div className="dashboard-section dashboard-diagnostics overflow-hidden rounded-lg border border-line bg-surface">
            <header className="dashboard-section-head flex h-9 items-center justify-between gap-2 border-b border-line bg-raised/60 px-3">
              <div className="dashboard-section-title flex min-w-0 items-center gap-1.5 text-[11.5px] font-medium">
                <span>Diagnostics</span>
                <Badge
                  variant="secondary"
                  className="dashboard-head-count h-auto rounded-[3px] bg-overlay px-1 py-0 text-[9.5px] font-medium text-muted-foreground tabular-nums"
                >
                  {normalizedQuery ? filteredIssues.length : diagnosticsCount}
                </Badge>
              </div>
              <div className="dashboard-section-tools flex shrink-0 items-center gap-2">
                <span className="dashboard-section-meta flex items-center gap-1.5 text-[10px] text-muted-foreground">
                  <span
                    className={cn(
                      "status-dot size-1.5 rounded-full",
                      live ? "live bg-success" : "bg-warning"
                    )}
                  />
                  {normalizedQuery
                    ? "Filtered results"
                    : live
                      ? "From IDE bridges"
                      : "Desktop runtime required"}
                </span>
                <Button
                  variant="link"
                  size="sm"
                  className="h-5 gap-0.5 px-1 text-[10px] text-info"
                  onClick={() => onNavigate({ name: "diagnostics" })}
                >
                  View all
                  <span className="contents">
                    <ChevronRight aria-hidden="true" size={12} />
                  </span>
                </Button>
              </div>
            </header>

            {filteredIssues.length === 0 ? (
              <div className="dashboard-empty flex flex-wrap items-center gap-2 px-3 py-3 text-[11px] text-muted-foreground">
                <TriangleAlert
                  size={15}
                  aria-hidden="true"
                  className={cn(
                    "shrink-0",
                    coverage.current > 0 ? "text-warning" : "text-faint"
                  )}
                />
                <span className="min-w-0 flex-1">
                  {normalizedQuery
                    ? "No diagnostics match your search."
                    : dashboardDiagnosticsEmptyCopy(dashboard.projects)}
                </span>
                {!normalizedQuery && coverage.total === 0 ? (
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => onNavigate({ name: "projects" })}
                  >
                    Add project
                  </Button>
                ) : !normalizedQuery &&
                  coverage.current === 0 &&
                  coverage.total > 0 ? (
                  <Button variant="outline" size="sm" onClick={refresh}>
                    Collect diagnostics
                  </Button>
                ) : null}
              </div>
            ) : (
              <ul className="dashboard-diagnostics-list divide-y divide-line">
                {filteredIssues.slice(0, 5).map((issue, index) => (
                  <li
                    key={`${issue.workspaceId}-${issue.diagnostic.file}-${issue.diagnostic.line}-${index}`}
                    className="flex items-start gap-0.5 pr-2"
                  >
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      className="dashboard-diagnostic flex h-auto min-w-0 flex-1 items-start justify-start gap-2 rounded-none px-3 py-2 text-left text-[11px] font-normal whitespace-normal transition-colors hover:bg-raised/60"
                      onClick={() => onOpenProject(issue.workspaceId)}
                      title={`Open ${issue.projectName}`}
                    >
                      <SeverityIcon severity={issue.diagnostic.severity} />
                      <span className="dashboard-diagnostic-copy min-w-0 flex-1">
                        <span className="dashboard-diagnostic-message block truncate text-[11.5px] text-foreground">
                          {issue.diagnostic.message}
                        </span>
                        <span
                          className="dashboard-diagnostic-path mt-0.5 flex min-w-0 items-center gap-1.5 font-mono text-[10px] text-muted-foreground"
                          title={issue.diagnostic.file}
                        >
                          <span className="truncate">
                            {shortPath(issue.diagnostic.file, 3)}:
                            {issue.diagnostic.line}:{issue.diagnostic.column}
                          </span>
                          <span className="dashboard-diagnostic-project shrink-0 rounded-[2px] bg-raised px-1 font-sans text-[9px] text-faint">
                            {issue.projectName}
                          </span>
                        </span>
                      </span>
                      <code className="dashboard-diagnostic-code mt-0.5 ml-auto max-w-[150px] shrink-0 truncate font-mono text-[9.5px] text-faint">
                        {issue.diagnostic.code ??
                          issue.diagnostic.source ??
                          "diagnostic"}
                      </code>
                    </Button>
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-xs"
                      className="mt-2 size-6 shrink-0 text-faint hover:text-foreground"
                      aria-label={`Open ${issue.diagnostic.file}:${issue.diagnostic.line}:${issue.diagnostic.column} in editor`}
                      title="Open in editor"
                      disabled={!api}
                      onClick={() => openIssueInEditor(issue)}
                    >
                      <ExternalLink aria-hidden="true" size={12} />
                    </Button>
                  </li>
                ))}
              </ul>
            )}
          </div>

          <div className="dashboard-section dashboard-signals overflow-hidden rounded-lg border border-line bg-surface">
            <header className="dashboard-section-head flex h-9 items-center justify-between gap-2 border-b border-line bg-raised/60 px-3">
              <div className="dashboard-section-title flex min-w-0 items-center gap-1.5 text-[11.5px] font-medium">
                <span>Recurring Rules</span>
                <Badge
                  variant="secondary"
                  className="dashboard-head-count h-auto rounded-[3px] bg-overlay px-1 py-0 text-[9.5px] font-medium text-muted-foreground tabular-nums"
                >
                  {signals.length}
                </Badge>
              </div>
              <div className="dashboard-section-tools flex shrink-0 items-center gap-2">
                <Button
                  variant="link"
                  size="sm"
                  className="h-5 gap-0.5 px-1 text-[10px] text-info"
                  onClick={() => onNavigate({ name: "diagnostics" })}
                >
                  Inspect
                  <span className="contents">
                    <ChevronRight aria-hidden="true" size={12} />
                  </span>
                </Button>
              </div>
            </header>

            {signals.length === 0 ? (
              <div className="dashboard-empty flex items-center gap-2 px-3 py-3 text-[11px] text-muted-foreground">
                <Info size={15} aria-hidden="true" className="shrink-0 text-info" />
                <span>
                  {normalizedQuery
                    ? "No recurring rules match your search."
                    : "Repeated rules appear when diagnostics share a code or source."}
                </span>
              </div>
            ) : (
              <div className="dashboard-rules divide-y divide-line">
                {signals.map(([rule, count]) => (
                  <div className="dashboard-rule px-3 py-2" key={rule}>
                    <div className="dashboard-rule-head flex items-center justify-between gap-3">
                      <code
                        className="truncate font-mono text-[10.5px] text-muted-foreground"
                        title={rule}
                      >
                        {rule}
                      </code>
                      <span className="shrink-0 text-[9.5px] text-faint tabular-nums">
                        {count}
                      </span>
                    </div>
                    <Progress
                      value={(count / maxSignal) * 100}
                      className="dashboard-rule-track mt-1.5 h-[2px] rounded-full bg-line"
                      indicatorClassName="bg-primary"
                    />
                  </div>
                ))}
              </div>
            )}
          </div>
        </section>

        <section
          className="dashboard-column dashboard-right flex min-w-0 flex-col gap-3"
          aria-label="Workspace projects, editors, and engine"
        >
          <div className="dashboard-section dashboard-projects overflow-hidden rounded-lg border border-line bg-surface">
            <header className="dashboard-section-head flex h-9 items-center justify-between gap-2 border-b border-line bg-raised/60 px-3">
              <div className="dashboard-section-title flex min-w-0 items-center gap-1.5 text-[11.5px] font-medium">
                <span>Projects</span>
                <Badge
                  variant="secondary"
                  className="dashboard-head-count h-auto rounded-[3px] bg-overlay px-1 py-0 text-[9.5px] font-medium text-muted-foreground tabular-nums"
                >
                  {normalizedQuery ? projects.length : dashboard.totalProjects}
                </Badge>
              </div>
              <div className="dashboard-section-tools flex shrink-0 items-center gap-2">
                <Button
                  variant="link"
                  size="sm"
                  className="h-5 gap-0.5 px-1 text-[10px] text-info"
                  onClick={() => onNavigate({ name: "projects" })}
                >
                  Open all
                  <span className="contents">
                    <ChevronRight aria-hidden="true" size={12} />
                  </span>
                </Button>
              </div>
            </header>

            {projects.length === 0 ? (
              <div className="dashboard-empty flex flex-wrap items-center gap-2 px-3 py-3 text-[11px] text-muted-foreground">
                <Info size={15} aria-hidden="true" className="shrink-0 text-info" />
                <span className="min-w-0 flex-1">
                  {normalizedQuery
                    ? "No projects match your search."
                    : "No projects registered yet. Add a local folder from Projects to start."}
                </span>
                {!normalizedQuery ? (
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => onNavigate({ name: "projects" })}
                  >
                    Open Projects
                  </Button>
                ) : null}
              </div>
            ) : (
              <ul className="dashboard-project-list divide-y divide-line">
                {projects.slice(0, 4).map((project) => {
                  const projectChanges = gitChangeCount(project.git);
                  const score = project.analysis.healthScore;
                  const projectTone =
                    score !== undefined ? healthTone(score) : undefined;
                  return (
                    <li key={project.id}>
                      <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        className={cn(
                          "dashboard-project flex h-auto w-full items-center justify-between gap-3 rounded-none px-3 py-2 text-left text-[11px] font-normal whitespace-normal transition-colors hover:bg-raised/60",
                          recent?.id === project.id && "recent bg-raised/60"
                        )}
                        onClick={() => onOpenProject(project.id)}
                        title={project.rootPath}
                      >
                        <span className="dashboard-project-copy flex min-w-0 flex-col">
                          <span className="dashboard-project-name truncate text-[11.5px] font-medium text-foreground">
                            {project.name}
                          </span>
                          <code className="dashboard-project-path truncate font-mono text-[10px] text-faint">
                            {shortPath(project.rootPath, 3)}
                          </code>
                        </span>
                        <span className="dashboard-project-side flex shrink-0 flex-col items-end">
                          <span className="dashboard-project-branch max-w-[130px] truncate font-mono text-[9.5px] text-faint">
                            {project.git?.isRepository
                              ? `${project.git.branch ?? "detached"}${
                                  projectChanges > 0 ? "*" : ""
                                }`
                              : "no git"}
                          </span>
                          <span
                            className={cn(
                              "dashboard-project-health text-[9.5px] font-medium tabular-nums",
                              projectTone === "good"
                                ? "tone-good text-success"
                                : projectTone === "fair"
                                  ? "tone-fair text-warning"
                                  : projectTone === "poor"
                                    ? "tone-poor text-destructive"
                                    : "tone-none text-faint"
                            )}
                          >
                            {score !== undefined
                              ? score
                              : coverageLabel(project.diagnosticCoverage)}
                            <span className="sr-only">
                              {`. ${coverageSentence(project.diagnosticCoverage)}`}
                            </span>
                          </span>
                        </span>
                      </Button>
                    </li>
                  );
                })}
              </ul>
            )}
          </div>

          <div className="dashboard-section dashboard-editors overflow-hidden rounded-lg border border-line bg-surface">
            <header className="dashboard-section-head flex h-9 items-center justify-between gap-2 border-b border-line bg-raised/60 px-3">
              <div className="dashboard-section-title flex min-w-0 items-center gap-1.5 text-[11.5px] font-medium">
                <span>Active Editors</span>
                <Badge
                  variant="secondary"
                  className="dashboard-head-count h-auto rounded-[3px] bg-overlay px-1 py-0 text-[9.5px] font-medium text-muted-foreground tabular-nums"
                >
                  {activeEditors.length}
                </Badge>
              </div>
            </header>

            {activeEditors.length === 0 ? (
              <div className="dashboard-empty flex items-center gap-2 px-3 py-3 text-[11px] text-muted-foreground">
                <Info size={15} aria-hidden="true" className="shrink-0 text-info" />
                <span>No active editor context right now.</span>
              </div>
            ) : (
              <ul className="dashboard-editor-list divide-y divide-line">
                {activeEditors.map((project) => (
                  <li key={project.id}>
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      className="dashboard-editor flex h-auto w-full items-center justify-start gap-2 rounded-none px-3 py-2 text-left text-[11px] font-normal whitespace-normal transition-colors hover:bg-raised/60"
                      onClick={() => onOpenProject(project.id)}
                    >
                      <span
                        className="dashboard-editor-dot size-1.5 shrink-0 rounded-full bg-success"
                        aria-hidden="true"
                      />
                      <span className="dashboard-editor-copy min-w-0 flex-1">
                        <span className="dashboard-editor-name flex items-center gap-1.5 truncate text-[11.5px] text-foreground">
                          {project.name}
                          <span className="dashboard-editor-ide shrink-0 text-[9px] text-faint">
                            {project.ide.name}
                          </span>
                        </span>
                        <code
                          className="dashboard-editor-file block truncate font-mono text-[10px] text-muted-foreground"
                          title={project.activity?.activeFile}
                        >
                          {shortPath(project.activity?.activeFile ?? "", 3)}
                        </code>
                      </span>
                      <span className="dashboard-editor-time shrink-0 text-[9.5px] whitespace-nowrap text-faint">
                        {relativeTime(project.activity?.updatedAt)}
                      </span>
                    </Button>
                  </li>
                ))}
              </ul>
            )}
          </div>

          <div className="dashboard-section dashboard-engine overflow-hidden rounded-lg border border-line bg-surface">
            <header className="dashboard-section-head flex h-9 items-center justify-between gap-2 border-b border-line bg-raised/60 px-3">
              <div className="dashboard-section-title flex min-w-0 items-center gap-1.5 text-[11.5px] font-medium">
                <span>Local Engine</span>
              </div>
              <span
                className={cn(
                  "dashboard-engine-state inline-flex items-center gap-1 text-[10px]",
                  live ? "live text-success" : "text-warning"
                )}
              >
                <span
                  aria-hidden="true"
                  className={cn(
                    "status-dot size-1.5 rounded-full",
                    live ? "live bg-success" : "bg-warning"
                  )}
                />
                {live ? "Connected" : "Desktop runtime required"}
              </span>
            </header>

            <div className="dashboard-engine-grid grid grid-cols-[88px_minmax(0,1fr)] gap-x-3 gap-y-1 px-3 py-2 text-[10.5px]">
              <span className="text-muted-foreground">Protocol</span>
              <code className="truncate font-mono text-foreground">
                {runtime?.protocolVersion ?? "waiting"}
              </code>
              <span className="text-muted-foreground">Core</span>
              <code className="truncate font-mono text-foreground">
                {runtime?.serverVersion ?? "not connected"}
              </code>
              <span className="text-muted-foreground">IDE links</span>
              <code className="truncate font-mono text-foreground">
                {runtime?.activeConnections ?? 0} active · {bridges.length}{" "}
                known
              </code>
              <span className="text-muted-foreground">Last sync</span>
              <code className="truncate font-mono text-foreground">
                {relativeTime(lastUpdated)}
              </code>
            </div>
            <p className="dashboard-privacy flex items-start gap-1.5 border-t border-line px-3 py-2 text-[10px] leading-relaxed text-muted-foreground">
              <LockKeyhole
                size={12}
                aria-hidden="true"
                className="mt-0.5 shrink-0 text-success"
              />
              Diagnostics, git metadata, and locally opened source previews
              stay on this machine.
            </p>
          </div>
        </section>
      </div>
    </div>
  );
}
