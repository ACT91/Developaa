import {
  CircleAlert,
  CircleCheck,
  FileWarning,
  LockKeyhole,
  ScanSearch,
  ShieldCheck,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";

import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { StatStrip } from "../components/StatStrip";
import { relativeTime } from "../lib/format";
import type { SecurityFinding } from "../lib/types";
import { cn } from "../lib/utils";
import { recentProject } from "../lib/workspace";
import { useDevelopaa } from "../state/DevelopaaProvider";

interface ScanResult {
  findings: SecurityFinding[];
  scannedAt: string;
}

interface ScanState {
  result?: ScanResult;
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

const RULES = [
  {
    rule: "private-key",
    severity: "critical",
    label: "Private key material",
  },
  {
    rule: "aws-key-marker",
    severity: "high",
    label: "Cloud credential marker",
  },
  {
    rule: "credential-assignment",
    severity: "high",
    label: "Hard-coded credential assignment",
  },
  {
    rule: "weak-transport-config",
    severity: "medium",
    label: "Disabled TLS verification",
  },
];

export function SecurityView({ query, onOpenProject }: SecurityViewProps) {
  const { dashboard, api } = useDevelopaa();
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
      .filter((value): value is ScanResult => Boolean(value));
    const findings = results.flatMap((result) => result.findings);
    return {
      scanned: results.length,
      findings: findings.length,
      critical: findings.filter((finding) => finding.severity === "critical")
        .length,
      high: findings.filter((finding) => finding.severity === "high").length,
      clean: results.filter((result) => result.findings.length === 0).length,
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
      const findings = await api.scanProjectSecurity(projectId);
      setScans((current) => ({
        ...current,
        [projectId]: {
          result: { findings, scannedAt: new Date().toISOString() },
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
        <LoadingState label="Loading workspace security state…" />
      </div>
    );
  }

  if (projects.length === 0) {
    return (
      <div className="page mx-auto w-full max-w-[1400px] p-3">
        <div className="rounded-lg border border-line bg-surface px-4 py-10 text-center">
          <ShieldCheck
            size={22}
            strokeWidth={1.5}
            className="mx-auto text-faint"
          />
          <h2 className="mt-2 text-[13px] font-medium">No workspaces to scan</h2>
          <p className="mx-auto mt-1 max-w-[460px] text-[11px] leading-relaxed text-muted-foreground">
            Security inspection runs against files inside registered project
            roots. Register a workspace through an IDE connector to begin.
          </p>
        </div>
      </div>
    );
  }

  const selectedScan = selected ? scans[selected.id] : undefined;
  const findings = selectedScan?.result?.findings ?? [];

  return (
    <div className="page mx-auto flex w-full max-w-[1600px] flex-col gap-3 px-[18px] pt-[14px] pb-[22px]">
      <header className="flex flex-wrap items-end justify-between gap-3">
        <div className="min-w-0">
          <h1 className="text-[15px] font-semibold tracking-tight">
            Security inspection
          </h1>
          <p className="mt-0.5 text-[11px] text-muted-foreground">
            Bounded local scan for credential material and weak transport
            settings. Findings never include the matched secret value.
          </p>
        </div>
        <button
          type="button"
          className="inline-flex h-7 items-center gap-1.5 rounded-[4px] bg-primary px-2.5 text-[10.5px] font-medium text-primary-foreground hover:opacity-90 disabled:opacity-50"
          disabled={scanAllBusy || !api?.live}
          onClick={() => void scanAll()}
        >
          <ScanSearch
            size={12}
            className={scanAllBusy ? "animate-pulse" : undefined}
          />
          {scanAllBusy ? "Scanning workspaces…" : "Scan all workspaces"}
        </button>
      </header>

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
            detail: `${summary.findings} findings`,
          },
        ]}
      />

      <div className="grid grid-cols-[minmax(300px,0.8fr)_minmax(0,1.6fr)] gap-3 max-[1040px]:grid-cols-1">
        <Panel title="Workspaces" meta={`${projects.length} registered`} flush>
          <ul className="divide-y divide-line">
            {visibleProjects.map((project) => {
              const scan = scans[project.id];
              const count = scan?.result?.findings.length;
              const active = selected?.id === project.id;
              return (
                <li key={project.id}>
                  <button
                    type="button"
                    className={cn(
                      "flex w-full items-start gap-2.5 px-3 py-2.5 text-left transition-colors hover:bg-raised/70",
                      active && "bg-raised/80"
                    )}
                    onClick={() => setSelectedId(project.id)}
                  >
                    <span
                      className={cn(
                        "mt-1 size-1.5 shrink-0 rounded-full",
                        scan?.scanning
                          ? "animate-pulse bg-info"
                          : count === undefined
                            ? "bg-line-strong"
                            : count === 0
                              ? "bg-success"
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
                                ? "clean"
                                : `${count} ${count === 1 ? "finding" : "findings"}`}
                        </span>
                      </span>
                      <span className="mt-0.5 flex items-center gap-1.5 text-[9.5px] text-faint">
                        <span className="min-w-0 truncate">
                          {project.framework ?? project.language}
                        </span>
                        {scan?.result ? (
                          <>
                            <span>·</span>
                            <span>{relativeTime(scan.result.scannedAt)}</span>
                          </>
                        ) : null}
                      </span>
                      {scan?.error ? (
                        <span className="mt-1 block text-[9.5px] text-destructive">
                          {scan.error}
                        </span>
                      ) : null}
                    </span>
                  </button>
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
              selectedScan?.result
                ? `${findings.length} findings · scanned ${relativeTime(
                    selectedScan.result.scannedAt
                  )}`
                : "Manual scan"
            }
            action={
              selected ? (
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    className="text-[10px] text-info hover:underline"
                    onClick={() => onOpenProject(selected.id)}
                  >
                    Open project
                  </button>
                  <button
                    type="button"
                    className="inline-flex h-6 items-center gap-1 rounded-[4px] border border-line px-2 text-[10px] text-muted-foreground hover:bg-raised hover:text-foreground disabled:opacity-50"
                    disabled={selectedScan?.scanning || !api?.live}
                    onClick={() => void scanProject(selected.id)}
                  >
                    <ScanSearch size={11} />
                    {selectedScan?.scanning ? "Scanning…" : "Scan"}
                  </button>
                </div>
              ) : null
            }
            flush
          >
            {!selected ? (
              <p className="p-4 text-[11px] text-muted-foreground">
                Select a workspace to inspect its scan results.
              </p>
            ) : selectedScan?.scanning && !selectedScan.result ? (
              <div className="p-4">
                <LoadingState label="Scanning project files locally…" />
              </div>
            ) : !selectedScan?.result ? (
              <div className="px-4 py-8 text-center">
                <ShieldCheck
                  size={20}
                  strokeWidth={1.5}
                  className="mx-auto text-faint"
                />
                <p className="mt-2 text-[11px] text-muted-foreground">
                  This workspace has not been scanned in the current session.
                </p>
                <p className="mx-auto mt-1 max-w-[440px] text-[10px] leading-relaxed text-faint">
                  The scan reads bounded text files under the registered project
                  root and stops at 500 findings. Dependency advisories are not
                  part of this scanner.
                </p>
              </div>
            ) : findings.length === 0 ? (
              <div className="px-4 py-8 text-center">
                <CircleCheck
                  size={22}
                  strokeWidth={1.5}
                  className="mx-auto text-success"
                />
                <p className="mt-2 text-[11px] font-medium text-success">
                  No matching patterns found
                </p>
                <p className="mt-1 text-[10px] text-muted-foreground">
                  This is a limited local pattern scan, not a full security
                  audit.
                </p>
              </div>
            ) : (
              <ul className="divide-y divide-line">
                {findings.map((finding, index) => (
                  <li
                    key={`${finding.file}:${finding.line}:${index}`}
                    className="flex items-start gap-2.5 px-3 py-2.5"
                  >
                    <FileWarning
                      size={14}
                      strokeWidth={1.7}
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
                        <span className="text-[11px]">{finding.message}</span>
                      </div>
                      <div className="mt-1 flex min-w-0 items-center gap-2 text-[9.5px] text-faint">
                        <code className="truncate font-mono">
                          {finding.file}:{finding.line}
                        </code>
                        <span>·</span>
                        <span className="font-mono">{finding.rule}</span>
                      </div>
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </Panel>

          <Panel title="Rules applied" meta="Pattern based" flush>
            <ul className="divide-y divide-line">
              {RULES.map((rule) => (
                <li
                  key={rule.rule}
                  className="flex items-center gap-2 px-3 py-2 text-[10.5px]"
                >
                  <CircleAlert
                    size={12}
                    className={cn(
                      rule.severity === "critical" || rule.severity === "high"
                        ? "text-destructive"
                        : "text-warning"
                    )}
                  />
                  <span className="min-w-0 flex-1">{rule.label}</span>
                  <code className="font-mono text-[9.5px] text-faint">
                    {rule.rule}
                  </code>
                </li>
              ))}
            </ul>
            <div className="flex items-start gap-1.5 border-t border-line px-3 py-2 text-[10px] leading-relaxed text-muted-foreground">
              <LockKeyhole size={12} className="mt-0.5 shrink-0" />
              <span>
                Scans run locally, never show matched values, and are not
                persisted. Use the project view to open a reported file and
                investigate it directly.
              </span>
            </div>
          </Panel>
        </div>
      </div>
    </div>
  );
}
