import { ListChecks, SlidersHorizontal } from "lucide-react";
import { useEffect, useMemo, useState } from "react";

import { EmptyState } from "../components/EmptyState";
import { IssuesTable } from "../components/IssuesTable";
import { LoadingState } from "../components/LoadingState";
import { PageHeader } from "../components/PageHeader";
import type { DiagnosticsFilter } from "../lib/filters";
import type {
  PriorityIssue,
  ProjectSnapshot,
  Severity,
} from "../lib/types";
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
      .filter((issue) => severity === "all" || issue.diagnostic.severity === severity)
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
    <div className="page">
      <PageHeader
        eyebrow="Across every connected workspace"
        title="Diagnostics"
        description="A single queue of language-server, linter, and compiler findings. Nothing is uploaded — analysis happens on your machine."
        actions={
          <div className="header-stat">
            <ListChecks size={15} />
            <strong>{counts.error + counts.warning}</strong>
            <span>need triage</span>
          </div>
        }
      />

      <div className="toolbar diagnostics-toolbar">
        <div className="filter-chips" role="group" aria-label="Filter by severity">
          {SEVERITIES.map((item) => (
            <button
              key={item.value}
              type="button"
              className={`filter-chip${severity === item.value ? " active" : ""}`}
              onClick={() => setSeverity(item.value)}
            >
              {item.label}
              <span>
                {item.value === "all" ? counts.total : counts[item.value]}
              </span>
            </button>
          ))}
        </div>

        <label className="select-field">
          <SlidersHorizontal size={14} />
          <select
            value={projectFilter}
            onChange={(event) => setProjectFilter(event.target.value)}
            aria-label="Filter by project"
          >
            <option value="all">All projects</option>
            {dashboard?.projects.map((project) => (
              <option key={project.id} value={project.id}>
                {project.name}
              </option>
            ))}
          </select>
        </label>
      </div>

      {error ? <p className="inline-note warning-note">{error}</p> : null}

      {loading ? (
        <LoadingState label="Collecting diagnostics from each workspace…" />
      ) : issues.length === 0 ? (
        <EmptyState
          icon={ListChecks}
          title="No diagnostics match these filters"
          description="Try another severity, project, or search term. A clean queue means your connected workspaces are healthy."
        />
      ) : (
        <IssuesTable
          issues={issues}
          onOpenProject={onOpenProject}
          emptyTitle="No diagnostics"
          emptyDescription="Everything is clean."
        />
      )}
    </div>
  );
}
