import {
  CheckCircle2,
  ChevronDown,
  ExternalLink,
  Info,
  Server,
  Terminal,
} from "lucide-react";
import { useMemo, useState } from "react";
import type { CSSProperties } from "react";

import {
  countDiagnosticCoverage,
  dashboardDiagnosticsEmptyCopy,
  dashboardFindingsSummary,
  dashboardScanSummary,
} from "../lib/coverage";
import { formatTime, relativeTime, shortPath } from "../lib/format";
import type {
  DashboardSnapshot,
  PriorityIssue,
  RuntimeStatus,
} from "../lib/types";
import { cn } from "../lib/utils";
import { SeverityBadge } from "./SeverityBadge";
import { Button } from "./ui/button";
import { ScrollArea } from "./ui/scroll-area";
import { Separator } from "./ui/separator";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "./ui/tabs";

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
    <Button
      type="button"
      variant="ghost"
      size="sm"
      className="problem-row flex h-7 w-full items-center justify-start gap-2 rounded-none border-b border-line/80 px-3 text-left text-[11px] font-normal transition-colors last:border-0 hover:bg-raised/60"
      onClick={onOpen}
    >
      <SeverityBadge severity={issue.diagnostic.severity} />
      <span
        className="problem-message min-w-0 flex-1 truncate text-foreground"
        title={issue.diagnostic.message}
      >
        {issue.diagnostic.message}
      </span>
      <code
        className="problem-location max-w-[280px] shrink-0 truncate font-mono text-[10px] text-muted-foreground"
        title={issue.diagnostic.file}
      >
        {shortPath(issue.diagnostic.file, 3)}:{issue.diagnostic.line}:
        {issue.diagnostic.column}
      </code>
      <span className="problem-project max-w-[100px] shrink-0 truncate text-[9.5px] text-faint max-[900px]:hidden">
        {issue.projectName}
      </span>
    </Button>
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

  const totals = useMemo(() => ({
    findings: (dashboard?.totalErrors ?? 0) + (dashboard?.totalWarnings ?? 0),
    projects: dashboard?.totalProjects ?? 0,
  }), [dashboard]);

  const issues = dashboard?.priorityIssues ?? [];
  const coverage = useMemo(
    () =>
      dashboard
        ? countDiagnosticCoverage(dashboard.projects)
        : { total: 0, connected: 0, collected: 0, current: 0, stale: 0, notCollected: 0 },
    [dashboard]
  );
  const hasCurrentCoverage = coverage.total > 0 && coverage.current > 0;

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
      const coverage = countDiagnosticCoverage(dashboard.projects);
      lines.push({
        time: formatTime(dashboard.generatedAt),
        tag: "scan",
        status:
          coverage.current === 0
            ? coverage.stale > 0
              ? "stale"
              : "not collected"
            : "complete",
        message: dashboardScanSummary(dashboard),
        tone:
          dashboard.totalErrors > 0
            ? "warning"
            : dashboard.totalWarnings > 0
              ? "info"
              : coverage.current > 0
                ? "success"
                : "info",
      });
    }
    if (runtime) {
      lines.push({
        time: formatTime(runtime.startedAt),
        tag: "bridge",
        status: runtime.activeConnections ? "connected" : "waiting",
        message: `${runtime.activeConnections ?? 0} IDE ${runtime.activeConnections === 1 ? "connection" : "connections"} · ${runtime.endpoint}`,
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
      const coverage = dashboard
        ? countDiagnosticCoverage(dashboard.projects)
        : null;
      lines.push({
        time: formatTime(lastUpdated),
        tag: "sync",
        status: "updated",
        message: dashboard
          ? dashboardFindingsSummary(dashboard)
          : `${totals.findings} actionable findings across ${totals.projects} workspaces`,
        tone:
          totals.findings > 0
            ? "warning"
            : coverage && coverage.current > 0
              ? "success"
              : "info",
      });
    }
    lines.push({
      time: formatTime(lastUpdated ?? runtime?.startedAt ?? ""),
      tag: "privacy",
      status: "enforced",
      message: "Source previews are read locally on demand. Nothing is uploaded or stored.",
      tone: "success",
    });
    return lines;
  }, [dashboard, lastUpdated, runtime, totals]);

  return (
    <section
      className="bottom-panel flex min-h-0 shrink-0 flex-col overflow-hidden bg-surface"
      aria-label="Logs panel"
      style={{ height, flexBasis: height } as CSSProperties}
    >
      <Tabs
        value={tab}
        onValueChange={(v) => setTab(v as PanelTab)}
        className="flex h-full min-h-0 flex-col"
      >
        {/* Panel header with tab list */}
        <header className="bottom-panel-head flex h-9 shrink-0 items-center justify-between gap-3 overflow-visible border-b border-line bg-raised/50 pr-2 pl-0">
          <TabsList className="h-full gap-0.5 rounded-none border-0 bg-transparent p-0">
            <TabsTrigger
              value="logs"
              className="relative -mb-px h-full self-end rounded-t-[5px] rounded-b-none border border-b-0 border-transparent px-2.5 text-[11px] data-[state=active]:border-line data-[state=active]:border-b-surface data-[state=active]:bg-surface"
            >
              Logs
            </TabsTrigger>
            <TabsTrigger
              value="problems"
              className="relative -mb-px h-full self-end rounded-t-[5px] rounded-b-none border border-b-0 border-transparent px-2.5 text-[11px] data-[state=active]:border-line data-[state=active]:border-b-surface data-[state=active]:bg-surface"
            >
              Problems
              <span className="ml-1 rounded-[3px] bg-overlay px-1 text-[9px] tabular-nums">
                {totals.findings}
              </span>
            </TabsTrigger>
            <Separator orientation="vertical" className="mx-1 h-4 self-center" />
            <TabsTrigger
              value="engine"
              className="relative -mb-px h-full self-end rounded-t-[5px] rounded-b-none border border-b-0 border-transparent px-2.5 text-[11px] data-[state=active]:border-line data-[state=active]:border-b-surface data-[state=active]:bg-surface"
            >
              Engine
            </TabsTrigger>
          </TabsList>

          <div className="bottom-panel-actions flex shrink-0 items-center gap-0.5">
            <span
              className="panel-runtime flex items-center gap-1 pr-1 font-mono text-[9.5px] text-faint max-[900px]:hidden"
              title={runtime?.endpoint ?? "Waiting for the local core"}
            >
              <Terminal size={12} aria-hidden="true" />
              developaa-core
            </span>
            <Button
              variant="ghost"
              size="icon-sm"
              className="panel-action"
              onClick={onOpenDiagnostics}
              title="Open diagnostics"
              aria-label="Open diagnostics"
            >
              <ExternalLink aria-hidden="true" size={13} />
            </Button>
            <Button
              variant="ghost"
              size="icon-sm"
              className="panel-action"
              onClick={onClose}
              title="Close panel"
              aria-label="Close panel"
            >
              <ChevronDown aria-hidden="true" size={14} />
            </Button>
          </div>
        </header>

        {/* Log tab */}
        <TabsContent value="logs" className="min-h-0 flex-1 overflow-hidden">
          <ScrollArea className="h-full">
            <div
              className="log-view px-2 py-1.5 font-mono text-[10.5px] leading-[1.7]"
              role="log"
              aria-label="Engine log"
            >
              {logs.map((line, index) => (
                <div
                  className="log-line flex gap-2 break-words whitespace-pre-wrap"
                  key={`${line.tag}-${index}-${line.message}`}
                >
                  <span className="log-time w-[66px] shrink-0 text-faint">{line.time}</span>
                  <span className="log-tag shrink-0 text-info">[{line.tag}]</span>
                  <span
                    className={cn(
                      "log-status w-[62px] shrink-0",
                      line.tone === "success" && "text-success",
                      line.tone === "warning" && "text-warning",
                      line.tone === "info" && "text-muted-foreground"
                    )}
                  >
                    {line.status}
                  </span>
                  <span className="log-message min-w-0 text-foreground/90">{line.message}</span>
                </div>
              ))}
            </div>
          </ScrollArea>
        </TabsContent>

        {/* Problems tab */}
        <TabsContent value="problems" className="min-h-0 flex-1 overflow-hidden">
          <ScrollArea className="h-full">
            {issues.length === 0 ? (
              <div className="panel-empty flex items-center gap-2 px-3 py-3 text-[11px] text-muted-foreground">
                {hasCurrentCoverage ? (
                  <CheckCircle2 aria-hidden="true" size={15} className="shrink-0 text-success" />
                ) : (
                  <Info aria-hidden="true" size={15} className="shrink-0 text-faint" />
                )}
                <span>
                  {dashboard
                    ? dashboardDiagnosticsEmptyCopy(dashboard.projects)
                    : "No problems detected."}
                </span>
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
            )}
          </ScrollArea>
        </TabsContent>

        {/* Engine tab */}
        <TabsContent value="engine" className="min-h-0 flex-1 overflow-hidden">
          <ScrollArea className="h-full">
            <div className="core-panel p-3">
              <div className="core-panel-title flex items-center gap-1.5 text-[11px] font-medium">
                <Server aria-hidden="true" size={13} className="text-info" />
                Local analysis core
              </div>
              <div className="core-grid mt-2 grid grid-cols-[110px_minmax(0,1fr)] gap-x-3 gap-y-1 text-[10.5px]">
                <span className="text-muted-foreground">Endpoint</span>
                <code className="truncate font-mono">
                  {runtime?.endpoint ?? "waiting for the local core"}
                </code>
                <span className="text-muted-foreground">Protocol</span>
                <code className="truncate font-mono">
                  {runtime?.protocolVersion ?? "—"} · core {runtime?.serverVersion ?? "—"}
                </code>
                <span className="text-muted-foreground">IDE connectors</span>
                <code className="font-mono">{runtime?.activeConnections ?? 0} active</code>
                <span className="text-muted-foreground">Data directory</span>
                <code className="truncate font-mono" title={runtime?.dataDir}>
                  {runtime?.dataDir ?? "—"}
                </code>
                <span className="text-muted-foreground">Started</span>
                <code className="font-mono">{relativeTime(runtime?.startedAt)}</code>
              </div>
              <Separator className="mt-2" />
              <div className="core-note mt-2 flex items-start gap-1.5 text-[10px] leading-relaxed text-muted-foreground">
                <Terminal aria-hidden="true" size={12} className="mt-0.5 shrink-0" />
                <span>
                  Analysis and source previews run on this machine. Nothing is uploaded, and only
                  files inside registered project roots can be opened.
                </span>
              </div>
            </div>
          </ScrollArea>
        </TabsContent>
      </Tabs>
    </section>
  );
}
