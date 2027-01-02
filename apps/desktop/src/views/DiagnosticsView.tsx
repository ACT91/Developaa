import { ListChecks } from "lucide-react";
import { useEffect, useMemo, useState } from "react";

import { EmptyState } from "../components/EmptyState";
import { ErrorState } from "../components/ErrorState";
import { IssuesTable } from "../components/IssuesTable";
import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { Alert, AlertDescription } from "../components/ui/alert";
import { Button } from "../components/ui/button";
import { Label } from "../components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../components/ui/select";
import { ToggleGroup, ToggleGroupItem } from "../components/ui/toggle-group";
import {
  countDiagnosticCoverage,
  diagnosticsEmptyState,
} from "../lib/coverage";
import { openProjectInEditor } from "../lib/editor";
import type { DiagnosticsFilter } from "../lib/filters";
import type { PriorityIssue, ProjectSnapshot, Severity } from "../lib/types";
import { useDevelopaa } from "../state/DevelopaaProvider";

interface DiagnosticsViewProps {
  query: string;
  onOpenProject: (id: string) => void;
}

type SeverityFilter = "all" | Severity;

const SEVERITIES: { value: SeverityFilter; label: string }[] = [
  { value: "all", label: "All" },
  { value: "error", label: "Errors" },
  { value: "warning", label: "Warnings" },
  { value: "information", label: "Info" },
  { value: "hint", label: "Hints" },
];

export function DiagnosticsView({
  query,
  onOpenProject,
}: DiagnosticsViewProps) {
  const {
    api,
    dashboard,
    revision,
    loading: dashboardLoading,
    error: dashboardError,
    refresh,
    addProject,
  } = useDevelopaa();
  const [snapshots, setSnapshots] = useState<ProjectSnapshot[]>([]);
  const [loading, setLoading] = useState(true);
  const [severity, setSeverity] = useState<SeverityFilter>("all");
  const [projectFilter, setProjectFilter] = useState("all");
  const [error, setError] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);

  useEffect(() => {
    if (!dashboard) {
      return;
    }
    if (!api) {
      setLoading(false);
      setError("The desktop runtime is required to load diagnostics.");
      return;
    }
    let cancelled = false;
    setLoading(true);
    setError(null);

    void Promise.allSettled(
      dashboard.projects.map((project) => api.getProject(project.id))
    ).then((results) => {
      if (cancelled) {
        return;
      }
      const loaded: ProjectSnapshot[] = [];
      for (const result of results) {
        if (result.status === "fulfilled") {
          loaded.push(result.value);
        }
      }
      setSnapshots(loaded);
      setError(
        loaded.length === dashboard.projects.length
          ? null
          : "Some project diagnostics could not be loaded."
      );
      setLoading(false);
    });

    return () => {
      cancelled = true;
    };
  }, [api, dashboard, revision, reloadKey]);

  const issues = useMemo<PriorityIssue[]>(() => {
    const normalized = query.trim().toLowerCase();
    return snapshots
      .flatMap((snapshot) =>
        snapshot.diagnostics.map((diagnostic) => ({
          workspaceId: snapshot.project.id,
          projectName: snapshot.project.name,
          diagnostic,
        }))
      )
      .filter(
        (issue) => severity === "all" || issue.diagnostic.severity === severity
      )
      .filter(
        (issue) =>
          projectFilter === "all" || issue.workspaceId === projectFilter
      )
      .filter(
        (issue) =>
          !normalized ||
          [
            issue.projectName,
            issue.diagnostic.message,
            issue.diagnostic.file,
            issue.diagnostic.code,
            issue.diagnostic.source,
          ]
            .filter(Boolean)
            .some((value) => value!.toLowerCase().includes(normalized))
      )
      .sort((left, right) => {
        const rank = { error: 0, warning: 1, information: 2, hint: 3 };
        return (
          rank[left.diagnostic.severity] - rank[right.diagnostic.severity] ||
          left.projectName.localeCompare(right.projectName) ||
          left.diagnostic.file.localeCompare(right.diagnostic.file) ||
          left.diagnostic.line - right.diagnostic.line
        );
      });
  }, [snapshots, severity, projectFilter, query]);

  const counts = useMemo(() => {
    const result: DiagnosticsFilter = {
      total: 0,
      error: 0,
      warning: 0,
      information: 0,
      hint: 0,
    };
    for (const snapshot of snapshots) {
      for (const diagnostic of snapshot.diagnostics) {
        result.total += 1;
        result[diagnostic.severity] += 1;
      }
    }
    return result;
  }, [snapshots]);

  const coverage = useMemo(() => countDiagnosticCoverage(snapshots), [snapshots]);
  const hasFilters =
    severity !== "all" || projectFilter !== "all" || query.trim().length > 0;
  const emptyCopy = diagnosticsEmptyState(snapshots);

  const openIssueInEditor = (issue: PriorityIssue) => {
    if (!api) {
      return;
    }
    const snapshot = snapshots.find(
      (item) => item.project.id === issue.workspaceId
    );
    if (!snapshot) {
      return;
    }
    void openProjectInEditor({
      api,
      projectId: snapshot.project.id,
      rootPath: snapshot.project.rootPath,
      path: issue.diagnostic.file,
      line: issue.diagnostic.line,
      column: issue.diagnostic.column,
    });
  };

  if (!dashboard) {
    return (
      <div className="page p-3">
        <h1 className="sr-only">Diagnostics</h1>
        {dashboardError ? (
          <ErrorState
            title="Could not load diagnostics"
            message={dashboardError}
            onRetry={refresh}
          />
        ) : dashboardLoading ? (
          <LoadingState label="Loading diagnostics…" />
        ) : (
          <ErrorState
            title="Diagnostics unavailable"
            message="No workspace data is available from the local runtime."
            onRetry={refresh}
          />
        )}
      </div>
    );
  }

  return (
    <div className="page page-fill mx-auto flex min-h-full w-full max-w-[1800px] flex-col px-[18px] pt-[14px] pb-[22px]">
      <h1 className="sr-only">Diagnostics</h1>
      <div className="toolbar mb-3 flex min-h-[26px] flex-wrap items-center gap-2">
        <ToggleGroup
          type="single"
          value={severity}
          onValueChange={(v) => v && setSeverity(v as SeverityFilter)}
          aria-label="Filter by severity"
          className="gap-px rounded-[4px] border border-line bg-raised p-px"
        >
          {SEVERITIES.map((item) => (
            <ToggleGroupItem
              key={item.value}
              value={item.value}
              aria-pressed={severity === item.value}
              className="h-6 gap-1.5 rounded-[2px] px-2.5 text-[11px] data-[state=on]:bg-primary data-[state=on]:text-primary-foreground"
            >
              {item.label}
              <span className="text-[10px] tabular-nums opacity-70">
                {item.value === "all" ? counts.total : counts[item.value]}
              </span>
            </ToggleGroupItem>
          ))}
        </ToggleGroup>

        <div className="flex items-center gap-1.5">
          <Label htmlFor="project-filter" className="text-[10px] text-muted-foreground">
            Project
          </Label>
          <Select value={projectFilter} onValueChange={setProjectFilter}>
            <SelectTrigger id="project-filter" className="h-[26px] w-[180px] text-[11px]">
              <SelectValue placeholder="All projects" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="all">All projects</SelectItem>
              {dashboard?.projects.map((project) => (
                <SelectItem key={project.id} value={project.id}>
                  {project.name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>

        <span className="toolbar-meta ml-auto text-[11px] whitespace-nowrap text-faint">
          {issues.length} shown
        </span>
      </div>

      {error ? (
        <Alert variant="warning" className="mb-2 flex flex-wrap items-center gap-3">
          <AlertDescription className="min-w-0 flex-1">
            {error}
          </AlertDescription>
          {api?.live ? (
            <Button
              variant="outline"
              size="sm"
              onClick={() => setReloadKey((value) => value + 1)}
            >
              Retry
            </Button>
          ) : null}
        </Alert>
      ) : null}

      {!loading && snapshots.length > 0 && coverage.current < coverage.total ? (
        <Alert variant="warning" className="mb-2">
          <AlertDescription>
            {coverage.current === 0
              ? coverage.stale > 0
                ? "Stored diagnostics are stale. No editor connector is currently reporting diagnostics."
                : "No diagnostics have been collected yet. Connect an editor connector to publish diagnostics."
              : `${coverage.current} of ${coverage.total} projects have current diagnostics. The remaining projects are stale or have not been collected.`}
          </AlertDescription>
        </Alert>
      ) : null}

      {loading ? (
        <Panel>
          <LoadingState label="Loading diagnostics from each workspace…" />
        </Panel>
      ) : issues.length === 0 ? (
        <Panel>
          <EmptyState
            icon={ListChecks}
            title={hasFilters ? "No diagnostics match these filters" : emptyCopy.title}
            description={
              hasFilters
                ? "Try another severity, project, or search term."
                : emptyCopy.description
            }
            action={
              hasFilters ? (
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => {
                    setSeverity("all");
                    setProjectFilter("all");
                  }}
                >
                  Clear filters
                </Button>
              ) : dashboard.projects.length === 0 ? (
                <Button
                  size="sm"
                  onClick={() => void addProject()}
                  disabled={!api?.live}
                  title={!api?.live ? "Requires the desktop runtime" : undefined}
                >
                  Add project
                </Button>
              ) : (
                <Button variant="outline" size="sm" onClick={refresh}>
                  Refresh analysis
                </Button>
              )
            }
          />
        </Panel>
      ) : (
        <Panel flush>
          <IssuesTable
            issues={issues}
            onOpenProject={onOpenProject}
            onOpenInEditor={openIssueInEditor}
          />
        </Panel>
      )}
    </div>
  );
}
