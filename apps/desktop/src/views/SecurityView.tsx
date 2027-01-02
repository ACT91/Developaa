import {
  CircleAlert,
  CircleCheck,
  FileWarning,
  LockKeyhole,
  ScanSearch,
  ShieldCheck,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";

import { EmptyState } from "../components/EmptyState";
import { ErrorState } from "../components/ErrorState";
import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { StatStrip } from "../components/StatStrip";
import { Button } from "../components/ui/button";
import { cn } from "../lib/utils";
import { relativeTime } from "../lib/format";
import type {
  SecurityScanReport,
  SecuritySourceStatus,
} from "../lib/types";
import { recentProject } from "../lib/workspace";
import { useDevelopaa } from "../state/DevelopaaProvider";

interface ScanState {
  result?: SecurityScanReport;
  scannedAt?: string;
  scanning: boolean;
  error?: string;
}

interface SecurityViewProps {
  query: string;
  onOpenProject: (id: string) => void;
}

const SEVERITY_TONE: Record<string, string> = {
  critical: "border-destructive/40 bg-destructive/10 text-destructive",
  high: "border-destructive/30 bg-destructive/5 text-destructive",
  medium: "border-warning/30 bg-warning/10 text-warning",
  low: "border-info/30 bg-info/10 text-info",
};

const SOURCE_STATUS_TONE: Record<SecuritySourceStatus, string> = {
  ran: "text-success",
  disabled: "text-muted-foreground",
  "not-granted": "text-muted-foreground",
  failed: "text-destructive",
  skipped: "text-warning",
};

const SOURCE_STATUS_LABEL: Record<SecuritySourceStatus, string> = {
  ran: "ran",
  disabled: "disabled",
  "not-granted": "not granted",
  failed: "failed",
  skipped: "skipped",
};

function hasCoverageGap(report: SecurityScanReport) {
  return (
    report.truncated ||
    report.sources.some(
      (source) => source.status === "failed" || source.status === "skipped"
    )
  );
}

export function SecurityView({ query, onOpenProject }: SecurityViewProps) {
  const { dashboard, api, loading, error, refresh, addProject } =
    useDevelopaa();
  const [scans, setScans] = useState<Record<string, ScanState>>({});
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [scanAllBusy, setScanAllBusy] = useState(false);

  const projects = dashboard?.projects ?? [];
  const normalized = query.trim().toLowerCase();
  const selected = useMemo(
    () =>
      projects.find((project) => project.id === selectedId) ??
      recentProject(projects) ??
      projects[0],
    [projects, selectedId]
  );

  const visibleProjects = normalized
    ? projects.filter((project) =>
        [project.name, project.rootPath, project.language, project.framework]
          .filter(Boolean)
          .some((value) => value!.toLowerCase().includes(normalized))
      )
    : projects;

  const summary = useMemo(() => {
    const results = Object.values(scans)
      .map((scan) => scan.result)
      .filter((value): value is SecurityScanReport => Boolean(value));
    const findings = results.flatMap((result) => result.findings);
    return {
      scanned: results.length,
      findings: findings.length,
      critical: findings.filter((finding) => finding.severity === "critical")
        .length,
      high: findings.filter((finding) => finding.severity === "high").length,
      clean: results.filter(
        (result) => result.findings.length === 0 && !hasCoverageGap(result)
      ).length,
      partial: results.filter(hasCoverageGap).length,
    };
  }, [scans]);

  useEffect(() => {
    setSelectedId((current) => current ?? projects[0]?.id ?? null);
  }, [projects]);

  const scanProject = async (projectId: string) => {
    if (!api) {
      return;
    }
    setScans((current) => ({
      ...current,
      [projectId]: {
        ...current[projectId],
        scanning: true,
        error: undefined,
      },
    }));
    try {
      const result = await api.scanProjectSecurity(projectId);
      setScans((current) => ({
        ...current,
        [projectId]: {
          result,
          scannedAt: new Date().toISOString(),
          scanning: false,
        },
      }));
    } catch (caught) {
      setScans((current) => ({
        ...current,
        [projectId]: {
          ...current[projectId],
          scanning: false,
          error: caught instanceof Error ? caught.message : String(caught),
        },
      }));
    }
  };

  const scanAll = async () => {
    setScanAllBusy(true);
    try {
      for (const project of projects) {
        await scanProject(project.id);
      }
    } finally {
      setScanAllBusy(false);
    }
  };

  if (!dashboard) {
    return (
      <div className="page p-3">
        <h1 className="sr-only">Security inspection</h1>
        {error ? (
          <ErrorState
            title="Could not load security workspace state"
            message={error}
            onRetry={refresh}
          />
        ) : loading ? (
          <LoadingState label="Loading workspace security state…" />
        ) : (
          <ErrorState
            title="Security workspace state unavailable"
            message="No workspace data is available from the local runtime."
            onRetry={refresh}
          />
        )}
      </div>
    );
  }

  if (projects.length === 0) {
    return (
      <div className="page mx-auto w-full max-w-[1400px] p-3">
        <h1 className="sr-only">Security inspection</h1>
        <EmptyState
          variant="page"
          icon={ShieldCheck}
          title="No workspaces to scan"
          description={
            api?.live
              ? "Register a workspace to scan its local files."
              : "The desktop runtime is required to register and scan a workspace."
          }
          action={
            api?.live ? (
              <Button size="sm" onClick={() => void addProject()}>
                Add project
              </Button>
            ) : undefined
          }
        />
      </div>
    );
  }

  const selectedScan = selected ? scans[selected.id] : undefined;
  const report = selectedScan?.result;
  const findings = report?.findings ?? [];
  const selectedPartial = report ? hasCoverageGap(report) : false;
  const sources = report?.sources ?? [];
  const rules = report?.rules ?? [];

  return (
    <div className="page mx-auto flex w-full max-w-[1600px] flex-col gap-3 px-[18px] pt-[14px] pb-[22px]">
      <header className="flex flex-wrap items-end justify-between gap-3">
        <div className="min-w-0">
          <h1 className="text-[15px] font-semibold tracking-tight">
            Security inspection
          </h1>
          <p className="mt-0.5 text-[11px] text-muted-foreground">
            Scans bounded local files with built-in rules and installed security
            extensions. Built-in secret matches are never displayed.
          </p>
        </div>
        <div className="flex flex-col items-end gap-1">
          <Button
            size="sm"
            disabled={scanAllBusy || !api?.live}
            title={!api?.live ? "Requires the desktop runtime" : undefined}
            onClick={() => void scanAll()}
          >
            <ScanSearch
              size={12}
              aria-hidden="true"
              className={scanAllBusy ? "animate-pulse" : undefined}
            />
            {scanAllBusy ? "Scanning workspaces…" : "Scan all workspaces"}
          </Button>
          {!api?.live ? (
            <span className="text-[10px] text-faint">
              Scanning requires the desktop runtime.
            </span>
          ) : null}
        </div>
      </header>
      <span className="sr-only" role="status" aria-live="polite">
        {scanAllBusy
          ? "Scanning all workspaces."
          : selectedScan?.scanning
            ? "Scanning selected workspace."
            : selectedScan?.error
              ? `Scan failed: ${selectedScan.error}`
              : report
                ? `Scan complete: ${findings.length} findings.`
                : ""}
      </span>

      <StatStrip
        band
        items={[
          {
            label: "Workspaces scanned",
            value: `${summary.scanned}/${projects.length}`,
            tone: summary.scanned === projects.length ? "success" : "default",
            detail: summary.scanned === projects.length ? "complete" : "partial",
          },
          {
            label: "Critical",
            value: summary.critical,
            tone: summary.critical > 0 ? "error" : "success",
            detail: summary.critical > 0 ? "review now" : "none",
          },
          {
            label: "High severity",
            value: summary.high,
            tone: summary.high > 0 ? "warning" : "success",
            detail: summary.high > 0 ? "review" : "none",
          },
          {
            label: "Clean workspaces",
            value: summary.clean,
            tone: summary.clean > 0 ? "success" : "default",
            detail:
              summary.partial > 0
                ? `${summary.partial} partial`
                : `${summary.findings} findings`,
          },
        ]}
      />

      <div className="grid grid-cols-[minmax(300px,0.8fr)_minmax(0,1.6fr)] gap-3 max-[1040px]:grid-cols-1">
        <Panel title="Workspaces" meta={`${projects.length} registered`} flush>
          <ul className="divide-y divide-line">
            {visibleProjects.map((project) => {
              const scan = scans[project.id];
              const result = scan?.result;
              const count = result?.findings.length;
              const partial = result ? hasCoverageGap(result) : false;
              const active = selected?.id === project.id;
              return (
                <li key={project.id}>
                  <Button
                    variant="ghost"
                    aria-pressed={active}
                    className={cn(
                      "flex w-full h-auto items-start gap-2.5 px-3 py-2.5 justify-start text-left",
                      active && "bg-raised/80"
                    )}
                    onClick={() => setSelectedId(project.id)}
                  >
                    <span
                      aria-hidden="true"
                      className={cn(
                        "mt-1 size-1.5 shrink-0 rounded-full",
                        scan?.scanning
                          ? "animate-pulse bg-info"
                          : count === undefined
                            ? "bg-line-strong"
                            : count === 0 && !partial
                              ? "bg-success"
                              : count === 0 && partial
                                ? "bg-warning"
                                : "bg-destructive"
                      )}
                    />
                    <span className="min-w-0 flex-1">
                      <span className="flex items-center gap-2">
                        <span className="min-w-0 truncate text-[11px] font-medium">
                          {project.name}
                        </span>
                        <span className="ml-auto shrink-0 text-[9.5px] text-faint">
                          {scan?.scanning
                            ? "scanning"
                            : count === undefined
                              ? "not scanned"
                              : count === 0
                                ? partial
                                  ? "partial"
                                  : "clean"
                                : `${count} ${count === 1 ? "finding" : "findings"}`}
                        </span>
                      </span>
                      <span className="mt-0.5 flex items-center gap-1.5 text-[9.5px] text-faint">
                        <span className="min-w-0 truncate">
                          {project.framework ?? project.language}
                        </span>
                        {result && scan?.scannedAt ? (
                          <>
                            <span>·</span>
                            <span>{relativeTime(scan.scannedAt)}</span>
                          </>
                        ) : null}
                      </span>
                      {scan?.error ? (
                        <span className="mt-1 block text-[9.5px] text-destructive">
                          {scan.error}
                        </span>
                      ) : null}
                    </span>
                  </Button>
                </li>
              );
            })}
          </ul>
          {visibleProjects.length === 0 ? (
            <p className="p-4 text-[11px] text-muted-foreground">
              No workspace matches the current search.
            </p>
          ) : null}
        </Panel>

        <div className="flex min-w-0 flex-col gap-3">
          <Panel
            title={selected ? selected.name : "Findings"}
            meta={
              report
                ? `${findings.length} findings · ${report.scannedFiles} files${
                    report.truncated ? " · truncated" : ""
                  }`
                : "Not scanned"
            }
            action={
              selected ? (
                <div className="flex items-center gap-2">
                  <Button
                    variant="link"
                    size="sm"
                    className="h-auto p-0 text-[10px] text-info"
                    onClick={() => onOpenProject(selected.id)}
                  >
                    Open project
                  </Button>
                  <Button
                    variant="outline"
                    size="sm"
                    className="h-6"
                    disabled={selectedScan?.scanning || !api?.live}
                    title={!api?.live ? "Requires the desktop runtime" : undefined}
                    onClick={() => void scanProject(selected.id)}
                  >
                    <ScanSearch size={11} aria-hidden="true" />
                    {selectedScan?.scanning ? "Scanning…" : "Scan"}
                  </Button>
                </div>
              ) : null
            }
            flush
          >
            {!selected ? (
              <p className="p-4 text-[11px] text-muted-foreground">
                Select a workspace to inspect its scan results.
              </p>
            ) : selectedScan?.scanning && !report ? (
              <div className="p-4">
                <LoadingState label="Scanning project files locally…" />
              </div>
            ) : !report ? (
              <EmptyState
                icon={ShieldCheck}
                title="Not scanned in this session"
                description={
                  api?.live
                    ? "Run a scan to check local files with the built-in scanner and enabled security extensions."
                    : "The desktop runtime is required to scan local files."
                }
                action={
                  api?.live ? (
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={selectedScan?.scanning}
                      onClick={() => void scanProject(selected.id)}
                    >
                      Scan workspace
                    </Button>
                  ) : undefined
                }
              />
            ) : findings.length === 0 ? (
              <EmptyState
                icon={selectedPartial ? CircleAlert : CircleCheck}
                title={selectedPartial ? "No findings reported" : "No findings"}
                description={
                  selectedPartial
                    ? "A source failed, was skipped, or scan limits were reached."
                    : "The scanned files matched no active rules."
                }
              />
            ) : (
              <ul className="divide-y divide-line">
                {findings.map((finding) => (
                  <li
                    key={finding.fingerprint}
                    className="flex items-start gap-2.5 px-3 py-2.5"
                  >
                    <FileWarning
                      size={14}
                      strokeWidth={1.7}
                      aria-hidden="true"
                      className="mt-0.5 shrink-0 text-warning"
                    />
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span
                          className={cn(
                            "rounded-[3px] border px-1.5 py-px text-[9px] font-medium uppercase",
                            SEVERITY_TONE[finding.severity] ??
                              "border-line bg-raised text-muted-foreground"
                          )}
                        >
                          {finding.severity}
                        </span>
                        <span className="text-[11px] font-medium">
                          {finding.title}
                        </span>
                        <span className="text-[10.5px] text-muted-foreground">
                          {finding.message}
                        </span>
                      </div>
                      <div className="mt-1 flex min-w-0 flex-wrap items-center gap-2 text-[9.5px] text-faint">
                        <code className="font-mono">
                          {finding.file}:{finding.line}:{finding.column}
                        </code>
                        <span>·</span>
                        <span className="font-mono">{finding.rule}</span>
                        <span>·</span>
                        <span>{finding.source}</span>
                      </div>
                      {finding.evidence ? (
                        <code className="mt-1 block whitespace-pre-wrap break-all rounded border border-line bg-raised px-1.5 py-1 font-mono text-[9.5px] text-muted-foreground">
                          {finding.evidence}
                        </code>
                      ) : null}
                      {finding.remediation ? (
                        <p className="mt-1 text-[10px] text-muted-foreground">
                          {finding.remediation}
                        </p>
                      ) : null}
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </Panel>

          {report ? (
            <Panel
              title="Scan sources"
              meta={`${sources.filter((source) => source.status === "ran").length}/${sources.length} ran`}
              flush
            >
              <ul className="divide-y divide-line">
                {sources.map((source) => (
                  <li
                    key={source.id}
                    className="flex items-start gap-2 px-3 py-2 text-[10.5px]"
                  >
                    <span
                      className={cn(
                        "mt-0.5 shrink-0 font-medium",
                        SOURCE_STATUS_TONE[source.status]
                      )}
                    >
                      {SOURCE_STATUS_LABEL[source.status]}
                    </span>
                    <span className="min-w-0 flex-1">
                      <span className="font-medium">{source.name}</span>
                      {source.version ? (
                        <span className="ml-1 font-mono text-[9.5px] text-faint">
                          {source.version}
                        </span>
                      ) : null}
                      <span className="ml-1.5 font-mono text-[9.5px] text-faint">
                        {source.id}
                      </span>
                      {source.message ? (
                        <span className="mt-0.5 block text-[9.5px] text-muted-foreground">
                          {source.message}
                        </span>
                      ) : null}
                    </span>
                    <span className="shrink-0 text-[9.5px] text-faint">
                      {source.findings} {source.findings === 1 ? "finding" : "findings"}
                      {source.truncated ? " · truncated" : ""}
                    </span>
                  </li>
                ))}
              </ul>
            </Panel>
          ) : null}

          <Panel
            title="Rules applied"
            meta={report ? `${rules.length} rules` : "Run a scan"}
            flush
          >
            {report && rules.length > 0 ? (
              <ul className="divide-y divide-line">
                {rules.map((rule) => (
                  <li
                    key={`${rule.source}:${rule.id}`}
                    className="flex items-center gap-2 px-3 py-2 text-[10.5px]"
                  >
                    <CircleAlert
                      size={12}
                      aria-hidden="true"
                      className={cn(
                        "shrink-0",
                        rule.severity === "critical" || rule.severity === "high"
                          ? "text-destructive"
                          : rule.severity === "medium"
                            ? "text-warning"
                            : "text-info"
                      )}
                    />
                    <span className="min-w-0 flex-1">
                      <span className="block truncate">{rule.title}</span>
                      <span className="mt-0.5 block font-mono text-[9px] text-faint">
                        {rule.id} · {rule.sourceName} · {rule.category}
                      </span>
                      {rule.description ? (
                        <span className="mt-0.5 block text-[9.5px] leading-relaxed text-muted-foreground">
                          {rule.description}
                        </span>
                      ) : null}
                    </span>
                    <span className="shrink-0 text-[9px] uppercase text-faint">
                      {rule.severity}
                    </span>
                  </li>
                ))}
              </ul>
            ) : (
              <p className="p-4 text-[11px] text-muted-foreground">
                Applied rules are listed after a scan.
              </p>
            )}
            <div className="flex items-start gap-1.5 border-t border-line px-3 py-2 text-[10px] text-muted-foreground">
              <LockKeyhole size={12} aria-hidden="true" className="mt-0.5 shrink-0" />
              <span>
                Scans run locally. Built-in secret matches are never displayed
                and results stay session-only.
              </span>
            </div>
          </Panel>
        </div>
      </div>
    </div>
  );
}
