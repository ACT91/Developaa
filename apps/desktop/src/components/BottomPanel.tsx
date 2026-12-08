import {
  CheckCircle2,
  ChevronDown,
  ExternalLink,
  Server,
  Terminal,
} from "lucide-react";
import { useMemo, useState } from "react";
import type { CSSProperties } from "react";

import { formatTime, relativeTime, shortPath } from "../lib/format";
import type {
  DashboardSnapshot,
  PriorityIssue,
  RuntimeStatus,
} from "../lib/types";
import { SeverityBadge } from "./SeverityBadge";

type PanelTab = "logs" | "problems" | "engine";

interface BottomPanelProps {
  dashboard: DashboardSnapshot | null;
  runtime: RuntimeStatus | null;
  lastUpdated: string | null;
  height: number;
  onClose: () => void;
  onOpenProject: (id: string) => void;
  onOpenDiagnostics: () => void;
}

interface LogLine {
  time: string;
  tag: string;
  status: string;
  message: string;
  tone: "success" | "warning" | "info";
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
  height,
  onClose,
  onOpenProject,
  onOpenDiagnostics,
}: BottomPanelProps) {
  const [tab, setTab] = useState<PanelTab>("logs");

  const totals = useMemo(() => {
    return {
      findings:
        (dashboard?.totalErrors ?? 0) + (dashboard?.totalWarnings ?? 0),
      projects: dashboard?.totalProjects ?? 0,
    };
  }, [dashboard]);

  const issues = dashboard?.priorityIssues ?? [];

  const logs = useMemo<LogLine[]>(() => {
    const lines: LogLine[] = [];
    if (runtime) {
      lines.push({
        time: formatTime(runtime.startedAt),
        tag: "core",
        status: "started",
        message: `Developaa ${runtime.serverVersion} · protocol ${runtime.protocolVersion}`,
        tone: "info",
      });
    }
    if (dashboard) {
      lines.push({
        time: formatTime(dashboard.generatedAt),
        tag: "scan",
        status: "complete",
        message: `${totals.projects} workspaces · ${
          dashboard.totalErrors
        } errors · ${dashboard.totalWarnings} warnings · health ${
          dashboard.averageHealth
        }`,
        tone:
          dashboard.totalErrors > 0
            ? "warning"
            : dashboard.totalWarnings > 0
              ? "info"
              : "success",
      });
    }
    if (runtime) {
      lines.push({
        time: formatTime(runtime.startedAt),
        tag: "bridge",
        status: runtime.activeConnections ? "connected" : "waiting",
        message: `${runtime.activeConnections ?? 0} IDE ${
          runtime.activeConnections === 1 ? "connection" : "connections"
        } · ${runtime.endpoint}`,
        tone: runtime.activeConnections ? "success" : "info",
      });
      lines.push({
        time: formatTime(runtime.startedAt),
        tag: "storage",
        status: "local",
        message: runtime.dataDir,
        tone: "info",
      });
    }
    if (lastUpdated) {
      lines.push({
        time: formatTime(lastUpdated),
        tag: "sync",
        status: "updated",
        message: `${totals.findings} actionable findings across ${totals.projects} workspaces`,
        tone: totals.findings > 0 ? "warning" : "success",
      });
    }
    lines.push({
      time: formatTime(lastUpdated ?? runtime?.startedAt ?? ""),
      tag: "privacy",
      status: "enforced",
      message:
        "No source contents, terminal history, .env files, secrets, or credentials collected.",
      tone: "success",
    });
    return lines;
  }, [dashboard, lastUpdated, runtime, totals]);

  return (
    <section
      className="bottom-panel"
      aria-label="Logs panel"
      style={
        {
          height,
          flexBasis: height,
        } as CSSProperties
      }
    >
      <header className="bottom-panel-head">
        <div className="panel-tab-list" role="tablist" aria-label="Panel view">
          <button
            type="button"
            role="tab"
            aria-selected={tab === "logs"}
            className={`panel-folder-tab${tab === "logs" ? " active" : ""}`}
            onClick={() => setTab("logs")}
          >
            Logs
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "problems"}
            className={`panel-folder-tab${tab === "problems" ? " active" : ""}`}
            onClick={() => setTab("problems")}
          >
            Problems
            <span className="panel-tab-count">{totals.findings}</span>
          </button>
          <span className="panel-tab-sep" aria-hidden="true" />
          <button
            type="button"
            role="tab"
            aria-selected={tab === "engine"}
            className={`panel-folder-tab${tab === "engine" ? " active" : ""}`}
            onClick={() => setTab("engine")}
          >
            Engine
          </button>
        </div>

        <div className="bottom-panel-actions">
          <span
            className="panel-runtime"
            title={runtime?.endpoint ?? "Waiting for the local core"}
          >
            <Terminal size={12} aria-hidden="true" />
            {runtime?.simulated ? "demo-runtime" : "developaa-core"}
          </span>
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
        {tab === "logs" ? (
          <div className="log-view" role="log" aria-label="Engine log">
            {logs.map((line, index) => (
              <div
                className="log-line"
                key={`${line.tag}-${index}-${line.message}`}
              >
                <span className="log-time">{line.time}</span>
                <span className="log-tag">[{line.tag}]</span>
                <span className={`log-status tone-${line.tone}`}>
                  {line.status}
                </span>
                <span className="log-message">{line.message}</span>
              </div>
            ))}
          </div>
        ) : null}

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

        {tab === "engine" ? (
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
