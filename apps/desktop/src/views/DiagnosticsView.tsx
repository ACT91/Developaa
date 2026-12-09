import { ListChecks, SlidersHorizontal } from "lucide-react";
import { useEffect, useMemo, useState } from "react";

import { EmptyState } from "../components/EmptyState";
import { IssuesTable } from "../components/IssuesTable";
import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import type { DiagnosticsFilter } from "../lib/filters";
import type { PriorityIssue, ProjectSnapshot, Severity } from "../lib/types";
import { cn } from "../lib/utils";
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
  const { api, dashboard, revision } = useDevelopaa();
  const [snapshots, setSnapshots] = useState<ProjectSnapshot[]>([]);
  const [loading, setLoading] = useState(true);
  const [severity, setSeverity] = useState<SeverityFilter>("all");
  const [projectFilter, setProjectFilter] = useState("all");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!api || !dashboard) {
      return;
    }
    let cancelled = false;
    setLoading(true);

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
  }, [api, dashboard, revision]);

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

  return (
    <div className="page page-fill mx-auto flex min-h-full w-full max-w-[1800px] flex-col px-[18px] pt-[14px] pb-[22px]">
      <div className="toolbar mb-3 flex min-h-[26px] flex-wrap items-center gap-2">
        <div
          className="filter-tabs inline-flex items-center gap-px rounded-[4px] border border-line bg-raised p-px"
          role="group"
          aria-label="Filter by severity"
        >
          {SEVERITIES.map((item) => (
            <button
              key={item.value}
              type="button"
              className={cn(
                "filter-tab inline-flex h-[23px] items-center gap-1.5 rounded-[2px] px-2.5 text-[11px] whitespace-nowrap text-muted-foreground transition-colors hover:bg-overlay hover:text-foreground",
                severity === item.value &&
                  "active bg-primary text-primary-foreground"
              )}
              onClick={() => setSeverity(item.value)}
            >
              {item.label}
              <span
                className={cn(
                  "text-[10px] tabular-nums text-faint",
                  severity === item.value && "text-primary-foreground/80"
                )}
              >
                {item.value === "all" ? counts.total : counts[item.value]}
              </span>
            </button>
          ))}
        </div>

        <label className="select-field inline-flex h-[26px] items-center gap-1.5 rounded-[4px] border border-line bg-surface px-2 text-muted-foreground">
          <SlidersHorizontal size={12} />
          <select
            value={projectFilter}
            onChange={(event) => setProjectFilter(event.target.value)}
            aria-label="Filter by project"
            className="max-w-[180px] cursor-pointer border-0 bg-transparent text-[11px] text-foreground outline-none"
          >
            <option value="all">All projects</option>
            {dashboard?.projects.map((project) => (
              <option key={project.id} value={project.id}>
                {project.name}
              </option>
            ))}
          </select>
        </label>

        <span className="toolbar-meta ml-auto text-[11px] whitespace-nowrap text-faint">
          {issues.length} shown
        </span>
      </div>

      {error ? (
        <p className="inline-note mb-2 rounded-[4px] border border-warning/25 bg-warning/5 px-2.5 py-1.5 text-[10.5px] text-warning">
          {error}
        </p>
      ) : null}

      {loading ? (
        <Panel>
          <LoadingState label="Collecting diagnostics from each workspace…" />
        </Panel>
      ) : issues.length === 0 ? (
        <Panel>
          <EmptyState
            icon={ListChecks}
            title="No diagnostics match these filters"
            description="Try another severity, project, or search term. A clean queue means your connected workspaces are healthy."
          />
        </Panel>
      ) : (
        <Panel flush>
          <IssuesTable issues={issues} onOpenProject={onOpenProject} />
        </Panel>
      )}
    </div>
  );
}
