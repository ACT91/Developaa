import {
  CheckCircle2,
  ChevronDown,
  ExternalLink,
  Server,
  Terminal,
  XCircle,
} from "lucide-react";
import { useMemo, useState } from "react";

import { relativeTime, shortPath } from "../lib/format";
import type {
  DashboardSnapshot,
  PriorityIssue,
  RuntimeStatus,
  Severity,
} from "../lib/types";
import { SeverityBadge } from "./SeverityBadge";

type PanelTab = "problems" | "output" | "core";

interface BottomPanelProps {
  dashboard: DashboardSnapshot | null;
  runtime: RuntimeStatus | null;
  lastUpdated: string | null;
  onClose: () => void;
  onOpenProject: (id: string) => void;
  onOpenDiagnostics: () => void;
}

function IssueRow({
  issue,
  onOpen,
}: {
  issue: PriorityIssue;
  onOpen: () => void;
}) {
  return (
    <button type="button" className="problem-row" onClick={onOpen}>
      <SeverityBadge severity={issue.diagnostic.severity} />
      <span className="problem-message" title={issue.diagnostic.message}>
        {issue.diagnostic.message}
      </span>
      <code className="problem-location" title={issue.diagnostic.file}>
        {shortPath(issue.diagnostic.file, 3)}:{issue.diagnostic.line}:
        {issue.diagnostic.column}
      </code>
      <span className="problem-project">{issue.projectName}</span>
    </button>
  );
}

export function BottomPanel({
  dashboard,
  runtime,
  lastUpdated,
  onClose,
  onOpenProject,
  onOpenDiagnostics,
}: BottomPanelProps) {
  const [tab, setTab] = useState<PanelTab>("problems");

  const totals = useMemo(() => {
    const counts: Record<Severity, number> = {
      error: 0,
      warning: 0,
      information: 0,
      hint: 0,
    };
    let total = 0;
    for (const project of dashboard?.projects ?? []) {
      total += project.analysis.totalDiagnostics;
      counts.error += project.analysis.errors;
      counts.warning += project.analysis.warnings;
      counts.information += project.analysis.information;
      counts.hint += project.analysis.hints;
    }
    return { counts, total };
  }, [dashboard]);

  const issues = dashboard?.priorityIssues ?? [];

  const output = useMemo(() => {
    const lines = [
      `[core] Developaa ${runtime?.serverVersion ?? "dev"} · protocol ${
        runtime?.protocolVersion ?? "unknown"
      }`,
      `[core] endpoint ${runtime?.endpoint ?? "not connected"}`,
      `[core] storage  ${runtime?.dataDir ?? "resolved by the local core"}`,
      `[scan] ${dashboard?.totalProjects ?? 0} workspaces · ${
        dashboard?.totalErrors ?? 0
      } errors · ${dashboard?.totalWarnings ?? 0} warnings · health ${
        dashboard?.averageHealth ?? 100
      }`,
      `[scan] ${totals.total} findings across ${
        dashboard?.projects.length ?? 0
      } projects`,
      `[sync] last refresh ${relativeTime(lastUpdated)}`,
      `[core] ${runtime?.connected ? "connected" : "demo data"} · local only`,
    ];
    return lines.join("\n");
  }, [
    dashboard,
    lastUpdated,
    runtime,
    totals.total,
  ]);

  return (
    <section className="bottom-panel" aria-label="Panel">
      <header className="bottom-panel-head">
        <div className="bottom-panel-tabs" role="tablist" aria-label="Panel view">
          <button
            type="button"
            role="tab"
            aria-selected={tab === "problems"}
            className={`bottom-panel-tab${tab === "problems" ? " active" : ""}`}
            onClick={() => setTab("problems")}
          >
            Problems
            <span className="panel-tab-count">{totals.total}</span>
            <span className="panel-tab-errors">
              <XCircle size={11} />
              {totals.counts.error}
            </span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "output"}
            className={`bottom-panel-tab${tab === "output" ? " active" : ""}`}
            onClick={() => setTab("output")}
          >
            Output
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "core"}
            className={`bottom-panel-tab${tab === "core" ? " active" : ""}`}
            onClick={() => setTab("core")}
          >
            Core
          </button>
        </div>

        <div className="bottom-panel-actions">
          <button
            type="button"
            className="panel-action"
            onClick={onOpenDiagnostics}
            title="Open diagnostics"
            aria-label="Open diagnostics"
          >
            <ExternalLink size={13} />
          </button>
          <button
            type="button"
            className="panel-action"
            onClick={onClose}
            title="Close panel"
            aria-label="Close panel"
          >
            <ChevronDown size={14} />
          </button>
        </div>
      </header>

      <div className="bottom-panel-body">
        {tab === "problems" ? (
          issues.length === 0 ? (
            <div className="panel-empty">
              <CheckCircle2 size={15} />
              <span>No problems detected in the connected workspaces.</span>
            </div>
          ) : (
            <div className="problem-list">
              {issues.slice(0, 8).map((issue, index) => (
                <IssueRow
                  key={`${issue.workspaceId}-${issue.diagnostic.file}-${issue.diagnostic.line}-${index}`}
                  issue={issue}
                  onOpen={() => onOpenProject(issue.workspaceId)}
                />
              ))}
            </div>
          )
        ) : null}

        {tab === "output" ? (
          <pre className="output-log">{output}</pre>
        ) : null}

        {tab === "core" ? (
          <div className="core-panel">
            <div className="core-panel-title">
              <Server size={13} />
              Local analysis core
            </div>
            <div className="core-grid">
              <span>Endpoint</span>
              <code>{runtime?.endpoint ?? "waiting for the local core"}</code>
              <span>Protocol</span>
              <code>
                {runtime?.protocolVersion ?? "—"} · core{" "}
                {runtime?.serverVersion ?? "—"}
              </code>
              <span>IDE connectors</span>
              <code>{runtime?.activeConnections ?? 0} active</code>
              <span>Data directory</span>
              <code title={runtime?.dataDir}>{runtime?.dataDir ?? "—"}</code>
              <span>Started</span>
              <code>{relativeTime(runtime?.startedAt)}</code>
            </div>
            <div className="core-note">
              <Terminal size={12} />
              Analysis runs on this machine. Source contents, terminal history,
              .env files, secrets, and credentials are never collected.
            </div>
          </div>
        ) : null}
      </div>
    </section>
  );
}
