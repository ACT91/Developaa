import {
  AlertTriangle,
  ArrowUpCircle,
  Check,
  Clock3,
  Copy,
  Download,
  Eye,
  FileCode2,
  GitBranch,
  HardDrive,
  Layers3,
  RefreshCw,
  ShieldAlert,
  Trash2,
} from "lucide-react";
import { lazy, Suspense, useEffect, useMemo, useState } from "react";

import { EmptyState } from "../components/EmptyState";
import { ErrorState } from "../components/ErrorState";
import { IssuesTable } from "../components/IssuesTable";
import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { StatStrip } from "../components/StatStrip";
import { Button } from "../components/ui/button";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "../components/ui/table";
import {
  formatTime,
  healthTone,
  languageColor,
  relativeTime,
  shortPath,
} from "../lib/format";
import {
  requirementLabel,
  requirementTone,
} from "../lib/environment";
import {
  changedFileBadges,
  changedFileDetails,
  changedFileTitle,
} from "../lib/git";
import type {
  AdvisoryDetail,
  AdvisoryPackage,
  AdvisoryReport,
  Dependency,
  DependencyInventory,
  DependencyKind,
  InstalledReport,
  InstalledStatus,
  LockedDependency,
  OutdatedFailureKind,
  OutdatedReport,
  OutdatedStatus,
  PriorityIssue,
  ProjectSnapshot,
  Severity,
} from "../lib/types";
import { cn } from "../lib/utils";
import { useDevelopaa } from "../state/DevelopaaProvider";

interface ProjectViewProps {
  projectId: string;
  query: string;
  onRemoved?: (id: string) => void;
}

type Tab = "overview" | "environment" | "dependencies" | "services" | "security" | "diagnostics" | "git";
type SeverityFilter = "all" | Severity;

const SEVERITIES: { value: SeverityFilter; label: string }[] = [
  { value: "all", label: "All" },
  { value: "error", label: "Errors" },
  { value: "warning", label: "Warnings" },
  { value: "information", label: "Info" },
  { value: "hint", label: "Hints" },
];

const panelNote =
  "panel-note text-[11px] leading-relaxed text-muted-foreground";

const SourcePreview = lazy(() =>
  import("../components/SourcePreview").then((module) => ({
    default: module.SourcePreview,
  }))
);

function ProjectServices({ projectId, scripts }: { projectId: string; scripts: { name: string; command: string }[] }) {
  const { api } = useDevelopaa();
  const [running, setRunning] = useState<{ pid: number; script: string }[]>([]);
  const [output, setOutput] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (!api) return;
    let cancelled = false;
    const sync = async () => {
      try {
        const active = await api.listManagedServices();
        if (!cancelled) {
          setRunning(
            active
              .filter((service) => service.workspaceId === projectId)
              .map((service) => ({ pid: service.pid, script: service.script }))
          );
        }
      } catch { }
    };
    void sync();
    const timer = window.setInterval(() => void sync(), 2_000);
    return () => { cancelled = true; window.clearInterval(timer); };
  }, [api, projectId]);
  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    let unlisten: (() => void) | undefined;
    void import("@tauri-apps/api/event").then(({ listen }) => listen<{ type: string; pid: number; workspaceId?: string; script?: string; stream?: string; line?: string }>("developaa://service", ({ payload }) => {
      if (payload.type === "started" && payload.workspaceId === projectId) setRunning((items) => items.some((item) => item.pid === payload.pid) ? items : [...items, { pid: payload.pid, script: payload.script ?? "script" }]);
      if (payload.type === "exited") setRunning((items) => items.filter((item) => item.pid !== payload.pid));
      if (payload.type === "output") setOutput((items) => [...items.slice(-499), `[${payload.pid} ${payload.stream}] ${payload.line ?? ""}`]);
    }).then((stop) => { unlisten = stop; }));
    return () => unlisten?.();
  }, [projectId]);
  const start = async (script: string) => {
    try { setError(null); await api?.startScript(projectId, script); }
    catch (caught) { setError(caught instanceof Error ? caught.message : String(caught)); }
  };
  const stop = async (pid: number) => {
    try { await api?.stopScript(pid); setRunning((items) => items.filter((item) => item.pid !== pid)); }
    catch (caught) { setError(caught instanceof Error ? caught.message : String(caught)); }
  };
  const restart = async (pid: number) => {
    try {
      setError(null);
      const newPid = await api?.restartScript(pid);
      if (newPid === undefined) return;
      setRunning((items) => {
        const previous = items.find((item) => item.pid === pid);
        const rest = items.filter((item) => item.pid !== pid && item.pid !== newPid);
        return previous ? [...rest, { ...previous, pid: newPid }] : rest;
      });
    } catch (caught) { setError(caught instanceof Error ? caught.message : String(caught)); }
  };
  return <div className="flex flex-col gap-3">
    <Panel title="Project scripts" meta="Starts selected package.json scripts" flush>
      {scripts.length ? <div className="divide-y divide-line">{scripts.map((script) => <div key={script.name} className="flex items-center gap-3 px-3 py-2"><span className="min-w-20 text-[11px] font-medium">{script.name}</span><code className="min-w-0 flex-1 truncate font-mono text-[10px] text-muted-foreground">{script.command}</code><button className="rounded bg-primary px-2.5 py-1 text-[10px] text-primary-foreground" onClick={() => void start(script.name)}>Start</button></div>)}</div> : <p className="p-4 text-[11px] text-muted-foreground">No npm scripts found. Service launch currently uses scripts defined in package.json.</p>}
    </Panel>
    {error ? <div role="alert" className="text-[11px] text-destructive">{error}</div> : null}
    <Panel title="Managed processes" meta={`${running.length} running`} flush>
      {running.length ? running.map(({ pid, script }) => <div key={pid} className="flex items-center gap-3 border-b border-line px-3 py-2 text-[11px]"><span className="text-success">●</span><span>{script}</span><code className="text-muted-foreground">PID {pid}</code><button className="ml-auto rounded border border-line px-2 py-1 text-[10px]" onClick={() => void restart(pid)}>Restart</button><button className="rounded border border-line px-2 py-1 text-[10px]" onClick={() => void stop(pid)}>Stop</button></div>) : <p className="p-4 text-[11px] text-muted-foreground">No processes started from this project.</p>}
    </Panel>
    <Panel title="Process output" meta={`${output.length} lines`} flush><pre className="max-h-72 overflow-auto p-3 font-mono text-[10px] leading-relaxed text-muted-foreground">{output.join("\n") || "Process output appears here when a script starts."}</pre></Panel>
  </div>;
}

function ProjectSecurity({ projectId }: { projectId: string }) {
  const { api } = useDevelopaa();
  const [findings, setFindings] = useState<import("../lib/types").SecurityFinding[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const scan = async () => {
    try { setError(null); setFindings(await api!.scanProjectSecurity(projectId)); }
    catch (caught) { setError(caught instanceof Error ? caught.message : String(caught)); }
  };
  return <Panel title="Local security scan" meta={findings ? `${findings.length} findings` : "Manual scan"} flush>
    <div className="flex items-center justify-between gap-4 border-b border-line px-3 py-2"><p className="text-[10px] text-muted-foreground">Checks bounded local text files for likely hard-coded credentials and weak TLS settings. Secret values are never shown.</p><button className="shrink-0 rounded bg-primary px-2.5 py-1.5 text-[10px] text-primary-foreground" onClick={() => void scan()}>Scan project</button></div>
    {error ? <p role="alert" className="p-3 text-[11px] text-destructive">{error}</p> : null}
    {findings?.length ? <div className="divide-y divide-line">{findings.map((finding, index) => <div key={`${finding.file}:${finding.line}:${index}`} className="flex flex-wrap items-center gap-2 px-3 py-2 text-[10px]"><span className="rounded bg-destructive/10 px-1.5 py-0.5 text-destructive uppercase">{finding.severity}</span><span>{finding.message}</span><code className="ml-auto max-w-[45%] truncate text-muted-foreground">{finding.file}:{finding.line}</code></div>)}</div> : findings ? <p className="p-4 text-[11px] text-success">No matching patterns found in the scanned files.</p> : <p className="p-4 text-[11px] text-muted-foreground">Run a scan to check local project files.</p>}
  </Panel>;
}

const DEPENDENCY_KIND_LABEL: Record<DependencyKind, string> = {
  runtime: "Runtime",
  development: "Development",
  build: "Build",
  peer: "Peer",
  optional: "Optional",
};

const DEPENDENCY_KIND_CLASS: Record<DependencyKind, string> = {
  runtime: "border-info/30 bg-info/10 text-info",
  development: "border-warning/30 bg-warning/10 text-warning",
  build: "border-line-strong bg-raised text-muted-foreground",
  peer: "border-success/30 bg-success/10 text-success",
  optional: "border-line bg-surface text-faint",
};

const ADVISORY_SEVERITY_CLASS: Record<string, string> = {
  critical: "border-destructive/40 bg-destructive/10 text-destructive",
  high: "border-destructive/30 bg-destructive/10 text-destructive",
  moderate: "border-warning/30 bg-warning/10 text-warning",
  medium: "border-warning/30 bg-warning/10 text-warning",
  low: "border-info/30 bg-info/10 text-info",
  info: "border-line bg-raised text-muted-foreground",
};

const OUTDATED_STATUS_LABEL: Record<OutdatedStatus, string> = {
  current: "Current",
  updateAvailable: "Update available",
  aheadOfLatest: "Ahead of latest",
  incomparable: "Cannot compare",
};

const OUTDATED_STATUS_CLASS: Record<OutdatedStatus, string> = {
  current: "border-success/30 bg-success/10 text-success",
  updateAvailable: "border-warning/30 bg-warning/10 text-warning",
  aheadOfLatest: "border-info/30 bg-info/10 text-info",
  incomparable: "border-line bg-raised text-muted-foreground",
};

const OUTDATED_FAILURE_LABEL: Record<OutdatedFailureKind, string> = {
  lookupFailed: "lookup failed",
  budgetExceeded: "not attempted within the time budget",
};

const NPM_LOCKFILE_SOURCES = [
  "package-lock.json",
  "pnpm-lock.yaml",
  "yarn.lock",
];

const PYTHON_LOCKFILE_SOURCES = ["poetry.lock", "Pipfile.lock"];
const PYTHON_MANIFESTS = ["pyproject.toml", "requirements.txt", "Pipfile"];

function normalizePypiName(name: string) {
  return name.toLowerCase().replace(/[-_.]+/g, "-");
}

function lockSourcesFor(manifest: string) {
  if (manifest === "package.json") {
    return NPM_LOCKFILE_SOURCES;
  }
  if (manifest === "Cargo.toml") {
    return ["Cargo.lock"];
  }
  if (PYTHON_MANIFESTS.includes(manifest)) {
    return PYTHON_LOCKFILE_SOURCES;
  }
  if (manifest === "composer.json") {
    return ["composer.lock"];
  }
  return [];
}

function lockLookupKey(dependency: Dependency) {
  if (PYTHON_MANIFESTS.includes(dependency.manifest)) {
    return `python:${normalizePypiName(dependency.name)}`;
  }
  if (dependency.manifest === "composer.json") {
    return `composer:${dependency.name.trim().toLowerCase()}`;
  }
  return dependency.name;
}

const INSTALLED_STATUS_LABEL: Record<InstalledStatus, string> = {
  match: "Matches lockfile",
  mismatch: "Version differs",
  missing: "Not found",
  unverified: "Could not verify",
};

const INSTALLED_STATUS_CLASS: Record<InstalledStatus, string> = {
  match: "border-success/30 bg-success/10 text-success",
  mismatch: "border-warning/30 bg-warning/10 text-warning",
  missing: "border-line-strong bg-raised text-muted-foreground",
  unverified: "border-destructive/30 bg-destructive/10 text-destructive",
};

function ProjectDependencies({
  projectId,
  query,
}: {
  projectId: string;
  query: string;
}) {
  const { api, revision } = useDevelopaa();
  const [inventory, setInventory] = useState<DependencyInventory | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);
  const [exporting, setExporting] = useState(false);
  const [advisoryReport, setAdvisoryReport] = useState<AdvisoryReport | null>(null);
  const [advisoryError, setAdvisoryError] = useState<string | null>(null);
  const [checkingAdvisories, setCheckingAdvisories] = useState(false);
  const [advisoryConsent, setAdvisoryConsent] = useState(false);
  const [outdatedReport, setOutdatedReport] = useState<OutdatedReport | null>(
    null
  );
  const [outdatedError, setOutdatedError] = useState<string | null>(null);
  const [checkingOutdated, setCheckingOutdated] = useState(false);
  const [outdatedConsent, setOutdatedConsent] = useState(false);
  const [installedReport, setInstalledReport] = useState<InstalledReport | null>(
    null
  );
  const [installedError, setInstalledError] = useState<string | null>(null);
  const [checkingInstalled, setCheckingInstalled] = useState(false);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    if (!api) {
      return;
    }
    let cancelled = false;
    setLoading(true);
    void api
      .inspectDependencies(projectId)
      .then((value) => {
        if (!cancelled) {
          setInventory(value);
          setError(null);
        }
      })
      .catch((caught) => {
        if (!cancelled) {
          setError(caught instanceof Error ? caught.message : String(caught));
        }
      })
      .finally(() => {
        if (!cancelled) {
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, revision, attempt]);

  useEffect(() => {
    setAdvisoryReport(null);
    setAdvisoryError(null);
    setAdvisoryConsent(false);
    setOutdatedReport(null);
    setOutdatedError(null);
    setOutdatedConsent(false);
    setInstalledReport(null);
    setInstalledError(null);
  }, [attempt, projectId]);

  const normalized = query.trim().toLowerCase();
  const dependencies = useMemo(() => {
    const items = inventory?.dependencies ?? [];
    if (!normalized) {
      return items;
    }
    return items.filter((dependency) =>
      [dependency.name, dependency.requirement, dependency.manifest]
        .join(" ")
        .toLowerCase()
        .includes(normalized)
    );
  }, [inventory, normalized]);

  const lockedByName = useMemo(() => {
    const map = new Map<string, LockedDependency[]>();
    const add = (key: string, item: LockedDependency) => {
      const list = map.get(key) ?? [];
      list.push(item);
      map.set(key, list);
    };
    for (const item of inventory?.locked ?? []) {
      add(item.name, item);
      if (PYTHON_LOCKFILE_SOURCES.includes(item.source)) {
        add(`python:${normalizePypiName(item.name)}`, item);
      }
      if (item.source === "composer.lock") {
        add(`composer:${item.name.trim().toLowerCase()}`, item);
      }
    }
    return map;
  }, [inventory]);

  const resolved = useMemo(() => {
    const items = inventory?.locked ?? [];
    if (!normalized) {
      return items;
    }
    return items.filter((dependency) =>
      [dependency.name, dependency.version, dependency.source]
        .join(" ")
        .toLowerCase()
        .includes(normalized)
    );
  }, [inventory, normalized]);

  const advisoryRows = useMemo(() => {
    const details = new Map(
      (advisoryReport?.details ?? []).map((detail) => [detail.id, detail])
    );
    const rows: { pkg: AdvisoryPackage; id: string; detail?: AdvisoryDetail }[] =
      [];
    for (const pkg of advisoryReport?.packages ?? []) {
      for (const id of pkg.ids) {
        rows.push({ pkg, id, detail: details.get(id) });
      }
    }
    return rows;
  }, [advisoryReport]);

  const outdatedRows = useMemo(() => {
    const items = outdatedReport?.packages ?? [];
    if (!normalized) {
      return items;
    }
    return items.filter((pkg) =>
      [pkg.name, pkg.version, pkg.latestVersion, pkg.ecosystem, pkg.source]
        .join(" ")
        .toLowerCase()
        .includes(normalized)
    );
  }, [outdatedReport, normalized]);

  const installedRows = useMemo(() => {
    const items = installedReport?.packages ?? [];
    if (!normalized) {
      return items;
    }
    return items.filter((pkg) =>
      [
        pkg.name,
        pkg.resolvedVersion,
        pkg.installedVersion ?? "",
        pkg.status,
        pkg.source,
      ]
        .join(" ")
        .toLowerCase()
        .includes(normalized)
    );
  }, [installedReport, normalized]);

  const resolvedFor = (dependency: Dependency) => {
    const sources = lockSourcesFor(dependency.manifest);
    if (sources.length === 0) {
      return null;
    }
    const entries = (lockedByName.get(lockLookupKey(dependency)) ?? []).filter(
      (entry) => sources.includes(entry.source)
    );
    if (entries.length === 0) {
      return null;
    }
    return Array.from(new Set(entries.map((entry) => entry.version)));
  };

  const resolvedLabel = (dependency: Dependency) => {
    const versions = resolvedFor(dependency);
    if (!versions) {
      return null;
    }
    const head = versions.slice(0, 2).join(" · ");
    return versions.length > 2 ? `${head} +${versions.length - 2}` : head;
  };

  const exportSbom = async () => {
    if (!api || !inventory?.locked.length) {
      return;
    }
    setExporting(true);
    setExportError(null);
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const path = await save({
        title: "Export CycloneDX SBOM",
        defaultPath: "developaa-sbom.cdx.json",
        filters: [{ name: "CycloneDX JSON", extensions: ["json"] }],
      });
      if (!path) {
        return;
      }
      const count = await api.exportDependencySbom(projectId, path.toString());
      window.alert(
        `Exported ${count} resolved ${
          count === 1 ? "component" : "components"
        } to a CycloneDX 1.5 SBOM.`
      );
    } catch (caught) {
      setExportError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setExporting(false);
    }
  };

  const checkUpdates = async () => {
    if (!api) {
      return;
    }
    setOutdatedConsent(false);
    setCheckingOutdated(true);
    setOutdatedError(null);
    try {
      const report = await api.checkDependencyUpdates(projectId);
      setOutdatedReport(report);
    } catch (caught) {
      setOutdatedReport(null);
      setOutdatedError(
        caught instanceof Error ? caught.message : String(caught)
      );
    } finally {
      setCheckingOutdated(false);
    }
  };

  const checkAdvisories = async () => {
    if (!api) {
      return;
    }
    setAdvisoryConsent(false);
    setCheckingAdvisories(true);
    setAdvisoryError(null);
    try {
      const report = await api.checkDependencyAdvisories(projectId);
      setAdvisoryReport(report);
    } catch (caught) {
      setAdvisoryReport(null);
      setAdvisoryError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setCheckingAdvisories(false);
    }
  };

  const checkInstalled = async () => {
    if (!api) {
      return;
    }
    setCheckingInstalled(true);
    setInstalledError(null);
    try {
      const report = await api.checkDependencyInstalledState(projectId);
      setInstalledReport(report);
    } catch (caught) {
      setInstalledReport(null);
      setInstalledError(
        caught instanceof Error ? caught.message : String(caught)
      );
    } finally {
      setCheckingInstalled(false);
    }
  };

  if (loading && !inventory) {
    return (
      <Panel>
        <LoadingState label="Reading declared dependencies…" />
      </Panel>
    );
  }

  if (error && !inventory) {
    return (
      <Panel title="Declared dependencies">
        <div className="flex flex-wrap items-center gap-3 p-4 text-[11px]">
          <span className="text-destructive" role="alert">
            {error}
          </span>
          <button
            type="button"
            className="rounded border border-line bg-raised px-2 py-1 text-[10px] text-muted-foreground hover:text-foreground"
            onClick={() => setAttempt((value) => value + 1)}
          >
            Retry
          </button>
        </div>
      </Panel>
    );
  }

  const all = inventory?.dependencies ?? [];
  const counts = all.reduce<Record<DependencyKind, number>>(
    (result, dependency) => {
      result[dependency.kind] += 1;
      return result;
    },
    { runtime: 0, development: 0, build: 0, peer: 0, optional: 0 }
  );
  const outdatedUpdates =
    outdatedReport?.packages.filter((pkg) => pkg.status === "updateAvailable")
      .length ?? 0;
  const installedIssues =
    installedReport?.packages.filter((pkg) => pkg.status !== "match").length ?? 0;
  const hasDirectNpmResolved =
    inventory?.locked.some(
      (entry) => entry.direct && NPM_LOCKFILE_SOURCES.includes(entry.source)
    ) ?? false;

  return (
    <div className="tab-body flex flex-col gap-3">
      <Panel
        title="Declared dependencies"
        meta={`${all.length} direct`}
        action={
          <button
            type="button"
            className="inline-flex items-center gap-1 text-[10px] text-muted-foreground hover:text-foreground disabled:opacity-50"
            disabled={loading}
            onClick={() => setAttempt((value) => value + 1)}
          >
            <RefreshCw size={11} className={loading ? "animate-spin" : undefined} />
            Re-read manifests
          </button>
        }
        flush
      >
        <div className="flex flex-wrap items-center gap-2 border-b border-line px-3 py-2">
          {(["runtime", "development", "build", "peer", "optional"] as const).map(
            (kind) => (
              <span
                key={kind}
                className="inline-flex items-center gap-1.5 rounded-[3px] border border-line bg-surface px-1.5 py-0.5 text-[9.5px] text-muted-foreground"
              >
                {DEPENDENCY_KIND_LABEL[kind]}
                <strong className="text-foreground tabular-nums">
                  {counts[kind]}
                </strong>
              </span>
            )
          )}
          <span className="ml-auto text-[9.5px] text-faint">
            {inventory?.manifests.length
              ? inventory.manifests.join(" · ")
              : "No supported manifest with dependencies"}
          </span>
        </div>

        {dependencies.length === 0 ? (
          <div className="px-4 py-8 text-center">
            <Layers3
              size={20}
              strokeWidth={1.5}
              className="mx-auto text-faint"
            />
            <p className="mt-2 text-[11px] text-muted-foreground">
              {all.length === 0
                ? "No direct dependencies were declared in a supported manifest at the project root."
                : "No dependency matches the current filter."}
            </p>
            <p className="mt-1 text-[10px] text-faint">
              Supported manifests: package.json, Cargo.toml, pyproject.toml,
              requirements.txt, Pipfile, go.mod, and composer.json.
            </p>
          </div>
        ) : (
          <div className="table-wrap w-full overflow-x-auto">
            <Table className="data-table text-[11.5px]">
              <TableHeader>
                <TableRow className="hover:bg-transparent">
                  <TableHead scope="col">Package</TableHead>
                  <TableHead scope="col">Declared requirement</TableHead>
                  <TableHead scope="col" className="w-[130px]">
                    Resolved
                  </TableHead>
                  <TableHead scope="col" className="w-[112px]">
                    Scope
                  </TableHead>
                  <TableHead scope="col" className="w-[150px]">
                    Manifest
                  </TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {dependencies.map((dependency) => (
                  <TableRow
                    key={`${dependency.manifest}:${dependency.kind}:${dependency.name}:${dependency.requirement}`}
                  >
                    <TableCell className="font-mono text-[10.5px] font-medium">
                      {dependency.name}
                    </TableCell>
                    <TableCell className="max-w-[380px] truncate font-mono text-[10px] text-muted-foreground">
                      {dependency.requirement}
                    </TableCell>
                    <TableCell
                      className="max-w-[130px] truncate font-mono text-[10px] text-muted-foreground"
                      title={resolvedFor(dependency)?.join(", ")}
                    >
                      {resolvedLabel(dependency) ?? (
                        <span
                          className="text-faint"
                          title="No resolved version from a supported root-level lockfile"
                        >
                          —
                        </span>
                      )}
                    </TableCell>
                    <TableCell>
                      <span
                        className={cn(
                          "inline-flex rounded-[3px] border px-1.5 py-px text-[9px] font-medium",
                          DEPENDENCY_KIND_CLASS[dependency.kind]
                        )}
                      >
                        {DEPENDENCY_KIND_LABEL[dependency.kind]}
                      </span>
                    </TableCell>
                    <TableCell className="font-mono text-[10px] text-faint">
                      {dependency.manifest}
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>
        )}
      </Panel>

      <Panel
        title="Resolved versions"
        meta={`${inventory?.locked.length ?? 0} locked`}
        action={
          <div className="flex items-center gap-2">
            <button
              type="button"
              className="inline-flex items-center gap-1 text-[10px] text-muted-foreground hover:text-foreground disabled:opacity-50"
              disabled={
                checkingInstalled ||
                checkingOutdated ||
                checkingAdvisories ||
                exporting ||
                !api?.live ||
                !hasDirectNpmResolved
              }
              onClick={() => void checkInstalled()}
              title="Read package.json metadata under node_modules for direct npm packages (local-only, no network)"
            >
              <HardDrive size={11} />
              {checkingInstalled ? "Checking installed…" : "Check installed"}
            </button>
            <button
              type="button"
              className="inline-flex items-center gap-1 text-[10px] text-muted-foreground hover:text-foreground disabled:opacity-50"
              disabled={
                checkingInstalled ||
                checkingOutdated ||
                checkingAdvisories ||
                exporting ||
                !api?.live ||
                !inventory?.locked.some((entry) => entry.direct)
              }
              onClick={() => {
                setOutdatedError(null);
                setOutdatedConsent(true);
              }}
              title="Compare direct resolved versions with registry latest releases after confirmation"
            >
              <ArrowUpCircle size={11} />
              {checkingOutdated ? "Checking latest…" : "Check latest"}
            </button>
            <button
              type="button"
              className="inline-flex items-center gap-1 text-[10px] text-muted-foreground hover:text-foreground disabled:opacity-50"
              disabled={
                checkingInstalled ||
                checkingOutdated ||
                checkingAdvisories ||
                exporting ||
                !api?.live ||
                !inventory?.locked.length
              }
              onClick={() => {
                setAdvisoryError(null);
                setAdvisoryConsent(true);
              }}
              title="Send registry-identified package names and versions to OSV.dev after confirmation"
            >
              <ShieldAlert size={11} />
              {checkingAdvisories ? "Checking…" : "Check advisories"}
            </button>
            <button
              type="button"
              className="inline-flex items-center gap-1 text-[10px] text-muted-foreground hover:text-foreground disabled:opacity-50"
              disabled={
                checkingInstalled || exporting || !api?.live || !inventory?.locked.length
              }
              onClick={() => void exportSbom()}
              title="Export resolved packages as a CycloneDX 1.5 JSON file"
            >
              <Download size={11} />
              {exporting ? "Exporting…" : "Export SBOM"}
            </button>
          </div>
        }
        flush
      >
        {exportError ? (
          <p
            role="alert"
            className="border-b border-line px-3 py-1.5 text-[10px] text-destructive"
          >
            {exportError}
          </p>
        ) : null}
        {installedError ? (
          <p
            role="alert"
            className="border-b border-line px-3 py-1.5 text-[10px] text-destructive"
          >
            {installedError}
          </p>
        ) : null}
        {outdatedError ? (
          <p
            role="alert"
            className="border-b border-line px-3 py-1.5 text-[10px] text-destructive"
          >
            {outdatedError}
          </p>
        ) : null}
        {advisoryError ? (
          <p
            role="alert"
            className="border-b border-line px-3 py-1.5 text-[10px] text-destructive"
          >
            {advisoryError}
          </p>
        ) : null}
        {outdatedConsent ? (
          <div
            role="region"
            aria-label="Latest-version check confirmation"
            className="border-b border-line bg-raised/40 px-3 py-2.5"
          >
            <p className="text-[10.5px] leading-relaxed text-muted-foreground">
              Send the names of up to 100 direct registry-identified packages
              to{" "}
              <code className="font-mono text-foreground">registry.npmjs.org</code>,{" "}
              <code className="font-mono text-foreground">crates.io</code>,{" "}
              <code className="font-mono text-foreground">pypi.org</code>, and{" "}
              <code className="font-mono text-foreground">
                repo.packagist.org
              </code>{" "}
              to compare resolved versions with current latest releases? Entries
              that are local, transitive, unconfirmed, or have a rejected
              package name are skipped. Package versions, project name, path,
              lockfile contents, and SBOM are not sent, and results stay in this
              session.
            </p>
            <div className="mt-2 flex flex-wrap items-center gap-2">
              <button
                type="button"
                className="rounded border border-line-strong bg-raised px-2 py-1 text-[10px] font-medium text-foreground hover:bg-surface"
                onClick={() => void checkUpdates()}
              >
                Check registries
              </button>
              <button
                type="button"
                className="rounded px-2 py-1 text-[10px] text-muted-foreground hover:text-foreground"
                onClick={() => setOutdatedConsent(false)}
              >
                Cancel
              </button>
            </div>
          </div>
        ) : null}
        {advisoryConsent ? (
          <div
            role="region"
            aria-label="Advisory check confirmation"
            className="border-b border-line bg-raised/40 px-3 py-2.5"
          >
            <p className="text-[10.5px] leading-relaxed text-muted-foreground">
              Send the names, versions, and ecosystems of registry-identified
              packages to{" "}
              <code className="font-mono text-foreground">api.osv.dev</code> for
              an advisory lookup? No project name, path, lockfile contents, or
              SBOM is sent, and results stay in this session.
            </p>
            <div className="mt-2 flex flex-wrap items-center gap-2">
              <button
                type="button"
                className="rounded border border-line-strong bg-raised px-2 py-1 text-[10px] font-medium text-foreground hover:bg-surface"
                onClick={() => void checkAdvisories()}
              >
                Send to OSV.dev
              </button>
              <button
                type="button"
                className="rounded px-2 py-1 text-[10px] text-muted-foreground hover:text-foreground"
                onClick={() => setAdvisoryConsent(false)}
              >
                Cancel
              </button>
            </div>
          </div>
        ) : null}
        {inventory?.lockfiles.length ? (
          <div className="flex flex-wrap items-center gap-1.5 border-b border-line px-3 py-2">
            {inventory.lockfiles
              .filter((lockfile) => !lockfile.note)
              .map((lockfile) => (
                <span
                  key={lockfile.path}
                  className="inline-flex items-center gap-1.5 rounded-[3px] border border-line bg-surface px-1.5 py-0.5 text-[9.5px] text-muted-foreground"
                >
                  <code className="font-mono text-foreground">
                    {lockfile.path}
                  </code>
                  <strong className="tabular-nums">{lockfile.packages}</strong>
                  {lockfile.truncated ? (
                    <span className="text-warning">truncated</span>
                  ) : null}
                </span>
              ))}
            {inventory.lockfiles
              .filter((lockfile) => lockfile.note)
              .map((lockfile) => (
                <span
                  key={lockfile.path}
                  className="inline-flex items-center gap-1.5 rounded-[3px] border border-line bg-surface px-1.5 py-0.5 text-[9.5px] text-faint"
                >
                  <code className="font-mono">{lockfile.path}</code>
                  see note
                </span>
              ))}
          </div>
        ) : null}

        {inventory?.lockfiles
          .filter((lockfile) => lockfile.note)
          .map((lockfile) => (
            <p
              key={lockfile.path}
              className="border-b border-line px-3 py-1.5 text-[10px] text-faint"
            >
              <code className="font-mono">{lockfile.path}</code>:{" "}
              {lockfile.note}
            </p>
          ))}

        {resolved.length === 0 ? (
          <div className="px-4 py-6 text-center">
            <p className="text-[11px] text-muted-foreground">
              {inventory?.locked.length
                ? "No resolved package matches the current filter."
                : "No resolved versions were found in package-lock.json, pnpm-lock.yaml, yarn.lock, Cargo.lock, poetry.lock, Pipfile.lock, or composer.lock at the project root."}
            </p>
            <p className="mt-1 text-[10px] text-faint">
              Files with a note above were empty, could not be parsed, or are
              not supported (go.sum records checksums rather than a resolved
              snapshot).
            </p>
          </div>
        ) : (
          <>
            <div className="table-wrap w-full overflow-x-auto">
              <Table className="data-table text-[11.5px]">
                <TableHeader>
                  <TableRow className="hover:bg-transparent">
                    <TableHead scope="col">Package</TableHead>
                    <TableHead scope="col" className="w-[110px]">
                      Version
                    </TableHead>
                    <TableHead scope="col" className="w-[110px]">
                      Relationship
                    </TableHead>
                    <TableHead scope="col" className="w-[150px]">
                      Lockfile
                    </TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {resolved.slice(0, 200).map((entry, index) => (
                    <TableRow
                      key={`${entry.source}:${entry.name}:${entry.version}:${index}`}
                      title={entry.resolved}
                    >
                      <TableCell className="font-mono text-[10.5px] font-medium">
                        {entry.name}
                      </TableCell>
                      <TableCell className="font-mono text-[10px] text-muted-foreground">
                        {entry.version}
                      </TableCell>
                      <TableCell>
                        <div className="flex flex-wrap items-center gap-1">
                          {entry.direct ? (
                            <span className="inline-flex rounded-[3px] border border-success/30 bg-success/10 px-1.5 py-px text-[9px] font-medium text-success">
                              direct
                            </span>
                          ) : null}
                          {entry.local ? (
                            <span className="inline-flex rounded-[3px] border border-line bg-raised px-1.5 py-px text-[9px] font-medium text-muted-foreground">
                              local
                            </span>
                          ) : null}
                          {!entry.direct && !entry.local ? (
                            <span className="inline-flex rounded-[3px] border border-line bg-raised px-1.5 py-px text-[9px] font-medium text-muted-foreground">
                              transitive
                            </span>
                          ) : null}
                        </div>
                      </TableCell>
                      <TableCell className="font-mono text-[10px] text-faint">
                        {entry.source}
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </div>
            {resolved.length > 200 ? (
              <p className="border-t border-line px-3 py-2 text-[10px] text-faint">
                Showing the first 200 of {resolved.length} resolved entries.
              </p>
            ) : null}
          </>
        )}
        <p className="border-t border-line px-3 py-2 text-[10px] text-faint">
          SBOM export writes CycloneDX 1.5 JSON from lockfile-resolved packages.
          The export re-reads the root lockfiles, marks unparsed or truncated
          lockfiles, and includes no license, hash, or advisory data.
          Installed-state checking is a separate local action that reads
          node_modules metadata for direct npm packages only. Latest-release and
          advisory checks are separate, confirmed network actions.
        </p>
      </Panel>

      {installedReport ? (
        <Panel
          title="Installed state"
          meta={
            installedIssues > 0
              ? `${installedIssues} ${
                  installedIssues === 1 ? "entry needs" : "entries need"
                } attention`
              : installedReport.packages.length
                ? "all checked packages match"
                : "no results"
          }
          flush
        >
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-line px-3 py-2 text-[10px] text-faint">
            <span>
              Checked {installedReport.checkedPackages} direct npm package{" "}
              {installedReport.checkedPackages === 1 ? "entry" : "entries"} at{" "}
              {formatTime(installedReport.checkedAt)}
            </span>
            {installedReport.skippedPackages ? (
              <span>
                {installedReport.skippedPackages} direct lockfile{" "}
                {installedReport.skippedPackages === 1 ? "entry" : "entries"}{" "}
                skipped (not registry-identified npm or rejected package name)
              </span>
            ) : null}
          </div>
          {installedReport.truncated ? (
            <p className="border-b border-line px-3 py-1.5 text-[10px] text-warning">
              The check reached a safety limit; some package metadata was not
              verified.
            </p>
          ) : null}
          {installedReport.checkedPackages === 0 ? (
            <p className="px-4 py-6 text-center text-[11px] text-muted-foreground">
              No direct registry-identified npm packages were available to
              check. Only direct npm entries resolved in package-lock.json,
              pnpm-lock.yaml, or yarn.lock are checked; Cargo, Python, Composer,
              transitive, local, git, unconfirmed, and rejected-name entries are
              skipped.
            </p>
          ) : installedRows.length === 0 ? (
            <p className="px-4 py-6 text-center text-[11px] text-muted-foreground">
              No installed-state result matches the current filter.
            </p>
          ) : (
            <div className="table-wrap w-full overflow-x-auto">
              <Table className="data-table text-[11.5px]">
                <TableHeader>
                  <TableRow className="hover:bg-transparent">
                    <TableHead scope="col">Package</TableHead>
                    <TableHead scope="col" className="w-[120px]">
                      Resolved
                    </TableHead>
                    <TableHead scope="col" className="w-[120px]">
                      Installed
                    </TableHead>
                    <TableHead scope="col" className="w-[150px]">
                      Status
                    </TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {installedRows.map((pkg) => (
                    <TableRow
                      key={`${pkg.source}:${pkg.name}:${pkg.resolvedVersion}`}
                    >
                      <TableCell>
                        <div className="font-mono text-[10.5px] font-medium">
                          {pkg.name}
                        </div>
                        <div className="mt-0.5 text-[9px] text-faint">
                          npm · {pkg.source}
                        </div>
                      </TableCell>
                      <TableCell className="font-mono text-[10px] text-muted-foreground">
                        {pkg.resolvedVersion}
                      </TableCell>
                      <TableCell className="font-mono text-[10px] text-muted-foreground">
                        {pkg.installedVersion ?? (
                          <span
                            className="text-faint"
                            title="No installed version was read from node_modules metadata"
                          >
                            —
                          </span>
                        )}
                      </TableCell>
                      <TableCell>
                        <span
                          className={cn(
                            "inline-flex rounded-[3px] border px-1.5 py-px text-[9px] font-medium",
                            INSTALLED_STATUS_CLASS[pkg.status]
                          )}
                        >
                          {INSTALLED_STATUS_LABEL[pkg.status]}
                        </span>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </div>
          )}
          <p className="border-t border-line px-3 py-2 text-[10px] text-faint">
            Reads node_modules/&lt;package&gt;/package.json on explicit action for
            direct registry-identified npm entries in package-lock.json,
            pnpm-lock.yaml, or yarn.lock only. Rejects symlinked or
            reparse-point paths and metadata outside the project root, and
            caps checked packages at 200, each metadata file at 256 KiB, and
            total metadata reads at 4 MiB. It does not check Cargo, Python, or
            Composer packages, transitive packages, declared-range
            compatibility, or advisories, and it does not modify project files
            or use the network.
          </p>
        </Panel>
      ) : null}

      {advisoryReport ? (
        <Panel
          title="Advisories"
          meta={
            advisoryReport.packages.length
              ? `${advisoryReport.packages.length} ${
                  advisoryReport.packages.length === 1
                    ? "package"
                    : "packages"
                } flagged`
              : "none reported"
          }
          flush
        >
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-line px-3 py-2 text-[10px] text-faint">
            <span>
              Checked {advisoryReport.checkedPackages} registry{" "}
              {advisoryReport.checkedPackages === 1 ? "package" : "packages"} on
              OSV.dev at {formatTime(advisoryReport.checkedAt)}
            </span>
            {advisoryReport.skippedPackages ? (
              <span>
                {advisoryReport.skippedPackages} lockfile{" "}
                {advisoryReport.skippedPackages === 1 ? "entry" : "entries"}{" "}
                skipped (local or unconfirmed registry identity)
              </span>
            ) : null}
          </div>
          {advisoryReport.truncated ? (
            <p className="border-b border-line px-3 py-1.5 text-[10px] text-warning">
              The query or results were truncated by a safety limit; some
              packages or advisories may be missing.
            </p>
          ) : null}
          {advisoryReport.checkedPackages === 0 ? (
            <p className="px-4 py-6 text-center text-[11px] text-muted-foreground">
              No registry-identified packages were available to check. Local
              and unconfirmed entries are not sent to OSV.dev.
            </p>
          ) : advisoryReport.packages.length === 0 ? (
            <p className="px-4 py-6 text-center text-[11px] text-muted-foreground">
              OSV.dev returned no advisories for the checked versions. This is
              not a guarantee that the packages are unaffected.
            </p>
          ) : (
            <div className="table-wrap w-full overflow-x-auto">
              <Table className="data-table text-[11.5px]">
                <TableHeader>
                  <TableRow className="hover:bg-transparent">
                    <TableHead scope="col">Package</TableHead>
                    <TableHead scope="col" className="w-[100px]">
                      Version
                    </TableHead>
                    <TableHead scope="col" className="w-[150px]">
                      Advisory
                    </TableHead>
                    <TableHead scope="col" className="w-[90px]">
                      Severity
                    </TableHead>
                    <TableHead scope="col">Summary</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {advisoryRows.slice(0, 100).map(({ pkg, id, detail }) => (
                    <TableRow
                      key={`${pkg.ecosystem}:${pkg.name}:${pkg.version}:${id}`}
                    >
                      <TableCell>
                        <div className="font-mono text-[10.5px] font-medium">
                          {pkg.name}
                        </div>
                        <div className="mt-0.5 text-[9px] text-faint">
                          {pkg.ecosystem} · {pkg.direct ? "direct" : "transitive"}
                        </div>
                      </TableCell>
                      <TableCell className="font-mono text-[10px] text-muted-foreground">
                        {pkg.version}
                      </TableCell>
                      <TableCell className="font-mono text-[10px] text-muted-foreground">
                        <div>{id}</div>
                        {detail?.aliases.length ? (
                          <div className="mt-0.5 font-sans text-[9px] text-faint">
                            {detail.aliases.join(", ")}
                          </div>
                        ) : null}
                      </TableCell>
                      <TableCell>
                        {detail?.severity ? (
                          <span
                            className={cn(
                              "inline-flex rounded-[3px] border px-1.5 py-px text-[9px] font-medium uppercase",
                              ADVISORY_SEVERITY_CLASS[detail.severity] ??
                                ADVISORY_SEVERITY_CLASS.info
                            )}
                          >
                            {detail.severity}
                          </span>
                        ) : (
                          <span className="text-[9px] text-faint">
                            not stated
                          </span>
                        )}
                      </TableCell>
                      <TableCell className="max-w-[420px] text-[10px] leading-relaxed text-muted-foreground">
                        {detail?.summary ?? (
                          <span className="text-faint">Summary unavailable</span>
                        )}
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </div>
          )}
          {advisoryRows.length > 100 ? (
            <p className="border-t border-line px-3 py-2 text-[10px] text-faint">
              Showing the first 100 of {advisoryRows.length} advisory matches.
            </p>
          ) : null}
          {advisoryReport.detailsTruncated ? (
            <p className="border-t border-line px-3 py-1.5 text-[10px] text-warning">
              Some advisory details were not fetched within the safety limits.
            </p>
          ) : null}
          <p className="border-t border-line px-3 py-2 text-[10px] text-faint">
            This lookup matches OSV.dev records by exact resolved version. It
            does not check installed state, reachability, or available fixes.
            An empty result is not a safety guarantee.
          </p>
        </Panel>
      ) : null}

      {outdatedReport ? (
        <Panel
          title="Latest registry versions"
          meta={
            outdatedUpdates > 0
              ? `${outdatedUpdates} ${
                  outdatedUpdates === 1 ? "package has" : "packages have"
                } updates`
              : outdatedReport.packages.length
                ? "no updates found"
                : "no results"
          }
          flush
        >
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-line px-3 py-2 text-[10px] text-faint">
            <span>
              Attempted {outdatedReport.checkedPackages} direct registry{" "}
              {outdatedReport.checkedPackages === 1 ? "lookup" : "lookups"} at{" "}
              {formatTime(outdatedReport.checkedAt)}
            </span>
            {outdatedReport.skippedPackages ? (
              <span>
                {outdatedReport.skippedPackages} direct lockfile{" "}
                {outdatedReport.skippedPackages === 1 ? "entry" : "entries"}{" "}
                skipped (local, unconfirmed, or rejected package name)
              </span>
            ) : null}
            {outdatedReport.failures.length ? (
              <span className="text-warning">
                {outdatedReport.failures.length} package{" "}
                {outdatedReport.failures.length === 1 ? "lookup" : "lookups"}{" "}
                did not return a latest version
              </span>
            ) : null}
          </div>
          {outdatedReport.failures.length ? (
            <details className="border-b border-line px-3 py-2 text-[10px]">
              <summary className="cursor-pointer select-none text-warning">
                Show failed or unfinished lookups
              </summary>
              <ul className="mt-1.5 space-y-1">
                {outdatedReport.failures.map((failure) => (
                  <li
                    key={`${failure.ecosystem}:${failure.name}:${failure.version}:${failure.source}:${failure.kind}`}
                    className="flex flex-wrap items-baseline gap-x-2 text-[9.5px]"
                  >
                    <span className="font-mono text-foreground">
                      {failure.name}@{failure.version}
                    </span>
                    <span className="text-faint">
                      {failure.ecosystem} · {failure.source}
                    </span>
                    <span className="text-warning">
                      {OUTDATED_FAILURE_LABEL[failure.kind]}
                    </span>
                  </li>
                ))}
              </ul>
            </details>
          ) : null}
          {outdatedReport.truncated ? (
            <p className="border-b border-line px-3 py-1.5 text-[10px] text-warning">
              The check reached a safety limit or its time budget; some packages
              may be missing.
            </p>
          ) : null}
          {outdatedReport.checkedPackages === 0 &&
          outdatedReport.failures.length === 0 ? (
            <p className="px-4 py-6 text-center text-[11px] text-muted-foreground">
              No direct registry-identified packages were available to check.
              Local, transitive, unconfirmed, and rejected-name entries are not
              sent to the registries.
            </p>
          ) : outdatedRows.length === 0 ? (
            <p className="px-4 py-6 text-center text-[11px] text-muted-foreground">
              {outdatedReport.packages.length
                ? "No latest-version result matches the current filter."
                : "No latest versions were retrieved. Failed or unfinished lookups are listed above."}
            </p>
          ) : (
            <div className="table-wrap w-full overflow-x-auto">
              <Table className="data-table text-[11.5px]">
                <TableHeader>
                  <TableRow className="hover:bg-transparent">
                    <TableHead scope="col">Package</TableHead>
                    <TableHead scope="col" className="w-[120px]">
                      Resolved
                    </TableHead>
                    <TableHead scope="col" className="w-[120px]">
                      Latest
                    </TableHead>
                    <TableHead scope="col" className="w-[150px]">
                      Status
                    </TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {outdatedRows.map((pkg) => (
                    <TableRow
                      key={`${pkg.ecosystem}:${pkg.name}:${pkg.version}:${pkg.source}`}
                    >
                      <TableCell>
                        <div className="font-mono text-[10.5px] font-medium">
                          {pkg.name}
                        </div>
                        <div className="mt-0.5 text-[9px] text-faint">
                          {pkg.ecosystem} · {pkg.source}
                        </div>
                      </TableCell>
                      <TableCell className="font-mono text-[10px] text-muted-foreground">
                        {pkg.version}
                      </TableCell>
                      <TableCell className="font-mono text-[10px] text-muted-foreground">
                        {pkg.latestVersion}
                      </TableCell>
                      <TableCell>
                        <span
                          className={cn(
                            "inline-flex rounded-[3px] border px-1.5 py-px text-[9px] font-medium",
                            OUTDATED_STATUS_CLASS[pkg.status]
                          )}
                        >
                          {OUTDATED_STATUS_LABEL[pkg.status]}
                        </span>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </div>
          )}
          <p className="border-t border-line px-3 py-2 text-[10px] text-faint">
            Compares lockfile-resolved direct versions with the current registry
            latest release (npm <code className="font-mono">latest</code> tag;
            crates.io highest stable version when reported, otherwise newest
            version; PyPI <code className="font-mono">info.version</code>;
            Packagist highest stable version, falling back to the highest
            pre-release). This check does not check whether the declared
            requirement accepts that release, installed packages, or advisories,
            and it does not change project files.
          </p>
        </Panel>
      ) : null}

      <Panel title="Inventory boundary" flush>
        <p className="p-3 text-[10.5px] leading-relaxed text-muted-foreground">
          This inventory lists direct declarations from supported manifests and
          resolved versions from root-level package-lock.json, pnpm-lock.yaml,
          yarn.lock, Cargo.lock, poetry.lock, Pipfile.lock, and composer.lock.
          It does not read installed packages or query registries on load.
          Installed-state checking is a separate local action that reads
          package.json metadata under node_modules for direct registry-identified
          npm packages in package-lock.json, pnpm-lock.yaml, or yarn.lock only;
          it does not check Cargo, Python, or Composer packages, transitive
          packages, declared-range compatibility, or advisories. Latest-version
          checks and advisory checks run only after confirmation: latest-version
          checks send direct registry-identified package names to
          registry.npmjs.org, crates.io, pypi.org, or repo.packagist.org and
          compare the lockfile-resolved version with the current latest release;
          advisory checks send package names, versions, and ecosystems to
          OSV.dev. Neither network check proves installed state or whether
          declared ranges accept the latest release. Local packages (Cargo
          workspace or path, pnpm directory or link, Yarn workspace, portal,
          link, or file, Poetry directory or file, Pipfile path or file, and
          Composer path) are marked local; custom-registry, git, direct-URL, and
          unconfirmed entries are not treated as public registry identities.
          go.sum is reported without parsing because its checksum entries are
          not a resolved dependency snapshot.
          {inventory?.truncated
            ? " The inventory reached a safety limit; entries may be incomplete."
            : ""}
        </p>
      </Panel>
    </div>
  );
}

export function ProjectView({ projectId, query, onRemoved }: ProjectViewProps) {
  const { api, revision, refresh, removeProject } = useDevelopaa();
  const [environment, setEnvironment] = useState<import("../lib/types").EnvironmentSnapshot | null>(null);
  const [snapshot, setSnapshot] = useState<ProjectSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [tab, setTab] = useState<Tab>("overview");
  const [severity, setSeverity] = useState<SeverityFilter>("all");
  const [copied, setCopied] = useState(false);
  const [previewPath, setPreviewPath] = useState<string | null>(null);

  useEffect(() => {
    setTab("overview");
    setPreviewPath(null);
    setActionError(null);
  }, [projectId]);

  useEffect(() => {
    if (!api) {
      return;
    }
    let cancelled = false;
    setLoading(true);
    void api
      .getProject(projectId)
      .then((value) => {
        if (!cancelled) {
          setSnapshot(value);
          setError(null);
        }
      })
      .catch((caught) => {
        if (!cancelled) {
          setError(caught instanceof Error ? caught.message : String(caught));
        }
      })
      .finally(() => {
        if (!cancelled) {
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, revision]);

  useEffect(() => {
    if (!api) return;
    let cancelled = false;
    void api.inspectEnvironment(projectId).then((value) => { if (!cancelled) setEnvironment(value); }).catch(() => { if (!cancelled) setEnvironment(null); });
    return () => { cancelled = true; };
  }, [api, projectId, revision]);

  const issues = useMemo<PriorityIssue[]>(() => {
    if (!snapshot) {
      return [];
    }
    const normalized = query.trim().toLowerCase();
    return snapshot.diagnostics
      .filter(
        (diagnostic) => severity === "all" || diagnostic.severity === severity
      )
      .filter(
        (diagnostic) =>
          !normalized ||
          [
            diagnostic.message,
            diagnostic.file,
            diagnostic.code,
            diagnostic.source,
          ]
            .filter(Boolean)
            .some((value) => value!.toLowerCase().includes(normalized))
      )
      .map((diagnostic) => ({
        workspaceId: snapshot.project.id,
        projectName: snapshot.project.name,
        diagnostic,
      }));
  }, [snapshot, severity, query]);

  if (loading && !snapshot) {
    return (
      <div className="page">
        <LoadingState label="Loading project intelligence…" />
      </div>
    );
  }

  if (error && !snapshot) {
    return (
      <div className="page">
        <ErrorState message={error} onRetry={refresh} />
      </div>
    );
  }

  if (!snapshot) {
    return null;
  }

  const { project, analysis, git, activity } = snapshot;
  const tone = healthTone(analysis.healthScore);
  const stripTone =
    tone === "good" ? "success" : tone === "fair" ? "warning" : "error";
  const changes = git
    ? git.staged + git.modified + git.untracked + git.deleted + git.renamed
    : 0;
  const changedFiles = git ? changedFileDetails(git) : [];
  const environmentRequirements = environment?.requirements ?? [];
  const metRequirements = environmentRequirements.filter(
    (requirement) => requirement.status === "satisfied"
  ).length;
  const maxFileCount = analysis.topFiles[0]?.count ?? 1;
  const maxRuleCount = analysis.topRules[0]?.count ?? 1;

  const copyPath = async () => {
    try {
      await navigator.clipboard.writeText(project.rootPath);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1_600);
    } catch {
      setCopied(false);
    }
  };

  const collectProject = async () => {
    if (!api) {
      return;
    }
    setRefreshing(true);
    setActionError(null);
    try {
      setSnapshot(await api.refreshProject(project.id));
      refresh();
    } catch (caught) {
      setActionError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setRefreshing(false);
    }
  };

  const remove = async () => {
    if (!api) {
      return;
    }
    const confirmed = window.confirm(
      `Remove ${project.name} from Developaa?\n\nProject files are not deleted. Managed processes started from this project will be stopped.`
    );
    if (!confirmed) {
      return;
    }
    setRemoving(true);
    setActionError(null);
    try {
      await removeProject(project.id);
      onRemoved?.(project.id);
    } catch (caught) {
      setActionError(caught instanceof Error ? caught.message : String(caught));
      setRemoving(false);
    }
  };

  const tabClass = (value: Tab) =>
    cn(
      "tab -mb-px inline-flex h-8 items-center gap-1.5 border-b-2 border-transparent px-3 text-[11.5px] font-medium text-muted-foreground transition-colors hover:text-foreground",
      tab === value && "active border-primary text-foreground"
    );

  return (
    <div className="page project-page mx-auto w-full max-w-[1800px] px-[18px] pt-[14px] pb-[22px]">
      <header className="project-head mb-3 rounded-lg border border-line bg-surface p-4">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="project-head-main min-w-0">
          <div className="project-title-row flex flex-wrap items-center gap-2">
            <h1 className="text-[18px] leading-6 font-semibold tracking-tight">
              {project.name}
            </h1>
            <span className="tag inline-flex items-center gap-1 rounded-[3px] border border-line bg-raised px-1.5 py-px text-[9.5px] text-muted-foreground">
              <span
                className="language-dot size-1.5 rounded-full"
                style={{ background: languageColor(project.language) }}
              />
              {project.language}
            </span>
            {project.framework ? (
              <span className="tag inline-flex items-center rounded-[3px] border border-line bg-raised px-1.5 py-px text-[9.5px] text-muted-foreground">
                {project.framework}
              </span>
            ) : null}
          </div>

          <div className="project-path-row mt-2 flex min-w-0 items-center gap-1.5 text-muted-foreground">
            <FileCode2 size={12} className="shrink-0" />
            <code
              className="min-w-0 truncate font-mono text-[10.5px]"
              title={project.rootPath}
            >
              {project.rootPath}
            </code>
            <button
              type="button"
              className="copy-button grid size-5 shrink-0 place-items-center rounded-[3px] text-faint hover:bg-raised hover:text-foreground"
              onClick={() => void copyPath()}
              aria-label="Copy project path"
              title="Copy project path"
            >
              {copied ? <Check size={11} /> : <Copy size={11} />}
            </button>
          </div>

          <div className="project-meta-row mt-2 flex flex-wrap items-center gap-x-4 gap-y-1 text-[10.5px] text-faint">
            <span className="inline-flex items-center gap-1.5">
              <span className="status-dot live size-1.5 rounded-full bg-success" />
              {project.ide.name}
            </span>
            <span className="inline-flex items-center gap-1.5">
              <Clock3 size={11} />
              Seen {relativeTime(project.lastSeenAt)}
            </span>
            {project.packageManager ? (
              <span>{project.packageManager}</span>
            ) : null}
          </div>
          </div>
          <div className="flex shrink-0 flex-wrap items-center gap-2">
            <Button
              type="button"
              variant="secondary"
              size="xs"
              disabled={refreshing || removing || !project.available}
              onClick={() => void collectProject()}
              title={
                project.available
                  ? "Collect git state and refresh this project"
                  : "Reconnect the project folder before refreshing"
              }
            >
              <RefreshCw
                size={11}
                className={refreshing ? "animate-spin" : undefined}
              />
              Refresh state
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="xs"
              className="text-muted-foreground hover:text-destructive disabled:opacity-50"
              disabled={removing}
              onClick={() => void remove()}
              title="Remove this project from Developaa"
            >
              <Trash2 size={11} />
              {removing ? "Removing…" : "Remove"}
            </Button>
          </div>
        </div>
        {!project.available ? (
          <div
            role="status"
            className="mt-3 flex items-start gap-2 rounded border border-warning/30 bg-warning/5 px-3 py-2 text-[10.5px] leading-relaxed text-warning"
          >
            <AlertTriangle size={13} className="mt-0.5 shrink-0" />
            <span>
              <strong className="font-medium">Project folder unavailable.</strong>{" "}
              Developaa cannot currently reach this path. Reconnect or restore
              the folder at{" "}
              <code className="font-mono text-[10px]">{project.rootPath}</code>,
              then reopen this workspace. Stored metadata remains visible, but
              refresh, environment, dependency, source, and service actions need
              the folder. You can still remove the workspace.
            </span>
          </div>
        ) : null}
        {actionError ? (
          <div
            role="alert"
            className="mt-3 rounded border border-destructive/30 bg-destructive/5 px-3 py-2 text-[10.5px] text-destructive"
          >
            {actionError}
          </div>
        ) : null}
      </header>

      <div
        className="tabs mb-3 flex items-center gap-px border-b border-line"
        role="tablist"
        aria-label="Project views"
      >
        <button
          type="button"
          role="tab"
          aria-selected={tab === "environment"}
          className={tabClass("environment")}
          onClick={() => setTab("environment")}
        >Environment</button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "dependencies"}
          className={tabClass("dependencies")}
          onClick={() => setTab("dependencies")}
        >
          Dependencies
        </button>
        <button type="button" role="tab" aria-selected={tab === "services"} className={tabClass("services")} onClick={() => setTab("services")}>Services</button>
        <button type="button" role="tab" aria-selected={tab === "security"} className={tabClass("security")} onClick={() => setTab("security")}>Security</button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "overview"}
          className={tabClass("overview")}
          onClick={() => setTab("overview")}
        >
          Overview
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "diagnostics"}
          className={tabClass("diagnostics")}
          onClick={() => setTab("diagnostics")}
        >
          Diagnostics
          <span className="tab-count rounded-[3px] bg-overlay px-1 text-[9px] text-muted-foreground tabular-nums">
            {analysis.totalDiagnostics}
          </span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "git"}
          className={tabClass("git")}
          onClick={() => setTab("git")}
        >
          Git state
          <span className="tab-count rounded-[3px] bg-overlay px-1 text-[9px] text-muted-foreground tabular-nums">
            {changes}
          </span>
        </button>
      </div>

      {previewPath ? (
        <div className="mb-3">
          <Suspense
            fallback={
              <div
                className="flex h-[320px] items-center justify-center gap-2 rounded-lg border border-line bg-surface text-[11px] text-muted-foreground"
                role="status"
              >
                <span className="size-3.5 animate-spin rounded-full border-2 border-line-strong border-t-primary" />
                Loading local preview…
              </div>
            }
          >
            <SourcePreview
              projectId={project.id}
              path={previewPath}
              onClose={() => setPreviewPath(null)}
            />
          </Suspense>
        </div>
      ) : null}

      {tab === "overview" ? (
        <div className="tab-body flex flex-col gap-3">
          <StatStrip
            items={[
              {
                label: "Health",
                value: analysis.healthScore,
                tone: stripTone,
                meter: analysis.healthScore,
              },
              {
                label: "Errors",
                value: analysis.errors,
                tone: analysis.errors > 0 ? "error" : "default",
              },
              {
                label: "Warnings",
                value: analysis.warnings,
                tone: analysis.warnings > 0 ? "warning" : "default",
              },
              {
                label: "Affected files",
                value: analysis.affectedFiles,
              },
              {
                label: "Working tree",
                value: git?.isRepository ? changes : "—",
              },
            ]}
          />

          <div className="detail-grid grid grid-cols-2 items-start gap-3 max-[1050px]:grid-cols-1">
            <Panel
              title="Files needing attention"
              meta={`${analysis.topFiles.length}`}
              flush
            >
              {analysis.topFiles.length === 0 ? (
                <div className="table-empty px-3 py-[22px] text-[11.5px] text-faint">
                  No file-level findings.
                </div>
              ) : (
                <div className="table-wrap w-full overflow-x-auto">
                  <Table className="data-table rank-table text-[11.5px]">
                    <TableHeader>
                      <TableRow className="hover:bg-transparent">
                        <TableHead scope="col">File</TableHead>
                        <TableHead scope="col" className="num text-right">
                          Findings
                        </TableHead>
                        <TableHead
                          scope="col"
                          className="rank-bar-col w-[35%]"
                        />
                      </TableRow>
                    </TableHeader>
                    <TableBody>
                      {analysis.topFiles.map((file) => (
                        <TableRow key={file.file}>
                          <TableCell>
                            <span
                              className="path-cell block max-w-[360px] truncate font-mono text-[10.5px]"
                              title={file.file}
                            >
                              {shortPath(file.file, 4)}
                            </span>
                          </TableCell>
                          <TableCell className="num text-right tabular-nums">
                            {file.count}
                          </TableCell>
                          <TableCell className="rank-bar-col">
                            <span className="rank-bar block h-[3px] overflow-hidden rounded-full bg-line-strong/60">
                              <span
                                className="block h-full rounded-full bg-primary"
                                style={{
                                  width: `${(file.count / maxFileCount) * 100}%`,
                                }}
                              />
                            </span>
                          </TableCell>
                        </TableRow>
                      ))}
                    </TableBody>
                  </Table>
                </div>
              )}
            </Panel>

            <Panel
              title="Recurring rules"
              meta={`${analysis.topRules.length}`}
              flush
            >
              {analysis.topRules.length === 0 ? (
                <div className="table-empty px-3 py-[22px] text-[11.5px] text-faint">
                  No repeated rules in this project.
                </div>
              ) : (
                <div className="table-wrap w-full overflow-x-auto">
                  <Table className="data-table rank-table text-[11.5px]">
                    <TableHeader>
                      <TableRow className="hover:bg-transparent">
                        <TableHead scope="col">Rule</TableHead>
                        <TableHead scope="col" className="num text-right">
                          Count
                        </TableHead>
                        <TableHead
                          scope="col"
                          className="rank-bar-col w-[35%]"
                        />
                      </TableRow>
                    </TableHeader>
                    <TableBody>
                      {analysis.topRules.map((rule) => (
                        <TableRow key={rule.rule}>
                          <TableCell>
                            <code className="rule-code font-mono text-[10.5px] text-info">
                              {rule.rule}
                            </code>
                          </TableCell>
                          <TableCell className="num text-right tabular-nums">
                            {rule.count}
                          </TableCell>
                          <TableCell className="rank-bar-col">
                            <span className="rank-bar block h-[3px] overflow-hidden rounded-full bg-line-strong/60">
                              <span
                                className="block h-full rounded-full bg-primary"
                                style={{
                                  width: `${(rule.count / maxRuleCount) * 100}%`,
                                }}
                              />
                            </span>
                          </TableCell>
                        </TableRow>
                      ))}
                    </TableBody>
                  </Table>
                </div>
              )}
            </Panel>

            <Panel title="Git state">
              {git?.isRepository ? (
                <>
                  <div className="git-inline flex items-start justify-between gap-3">
                    <div className="min-w-0">
                      <code className="block truncate font-mono text-[11px] text-foreground">
                        {git.branch ?? "detached HEAD"}
                      </code>
                      <span className="block truncate text-[10px] text-faint">
                        {git.upstream ?? "No upstream configured"}
                      </span>
                    </div>
                    <div className="git-sync flex shrink-0 items-center gap-2 font-mono text-[10px] text-muted-foreground">
                      <span>↑ {git.ahead}</span>
                      <span>↓ {git.behind}</span>
                    </div>
                  </div>
                  <div className="git-count-grid mt-3 grid grid-cols-4 gap-px overflow-hidden rounded-md border border-line bg-line">
                    {[
                      ["Staged", git.staged],
                      ["Modified", git.modified],
                      ["Untracked", git.untracked],
                      ["Deleted", git.deleted],
                    ].map(([label, value]) => (
                      <div
                        className="min-w-0 bg-surface px-2 py-1.5"
                        key={label}
                      >
                        <span className="block text-[9.5px] text-faint">
                          {label}
                        </span>
                        <strong className="block text-[12px] font-semibold tabular-nums">
                          {value}
                        </strong>
                      </div>
                    ))}
                  </div>
                  {changedFiles.length > 0 ? (
                    <div className="changed-list mt-3 flex flex-col gap-0.5">
                      {changedFiles.slice(0, 4).map((file) => (
                        <button
                          type="button"
                          className="changed-row flex h-6 items-center gap-1.5 rounded-[3px] px-1.5 text-left font-mono text-[10px] text-muted-foreground hover:bg-raised hover:text-foreground"
                          key={file.path}
                          title={changedFileTitle(file)}
                          onClick={() => setPreviewPath(file.path)}
                        >
                          <FileCode2 size={11} className="shrink-0 text-faint" />
                          <span className="min-w-0 flex-1 truncate">
                            {shortPath(file.path, 3)}
                          </span>
                          <Eye size={11} className="shrink-0 text-faint" />
                        </button>
                      ))}
                      {changedFiles.length > 4 ? (
                        <div className="changed-more px-1.5 text-[10px] text-faint">
                          +{changedFiles.length - 4} more
                        </div>
                      ) : null}
                    </div>
                  ) : null}
                </>
              ) : (
                <p className={panelNote}>
                  This folder is not a git repository. Initialize one or open a
                  git-backed workspace.
                </p>
              )}
            </Panel>

            <Panel
              title="Editor activity"
              action={
                activity?.activeFile ? (
                  <Button
                    type="button"
                    variant="secondary"
                    size="xs"
                    onClick={() => setPreviewPath(activity.activeFile!)}
                    title="Open a read-only local preview"
                  >
                    <Eye size={11} />
                    Preview
                  </Button>
                ) : undefined
              }
            >
              {activity?.activeFile ? (
                <div className="editor-current flex items-start gap-2">
                  <span className="editor-dot mt-1.5 size-1.5 shrink-0 rounded-full bg-success" />
                  <div className="min-w-0">
                    <strong
                      className="block truncate font-mono text-[10.5px] font-medium"
                      title={activity.activeFile}
                    >
                      {shortPath(activity.activeFile, 4)}
                    </strong>
                    <span className="block text-[10px] text-faint">
                      {activity.languageId ?? "unknown language"} ·{" "}
                      {relativeTime(activity.updatedAt)}
                    </span>
                  </div>
                </div>
              ) : (
                <p className={panelNote}>
                  No active editor has been reported yet. Open a file in the
                  connected IDE.
                </p>
              )}
              <div className="definition-list mt-3 divide-y divide-line border-t border-line text-[10.5px]">
                <div className="flex items-center justify-between gap-3 py-1.5">
                  <span className="text-faint">IDE</span>
                  <strong className="truncate font-medium">
                    {project.ide.name} {project.ide.version}
                  </strong>
                </div>
                <div className="flex items-center justify-between gap-3 py-1.5">
                  <span className="text-faint">Registered</span>
                  <strong className="font-medium">
                    {relativeTime(project.registeredAt)}
                  </strong>
                </div>
                <div className="flex items-center justify-between gap-3 py-1.5">
                  <span className="text-faint">Last analysis</span>
                  <strong className="font-medium">
                    {relativeTime(snapshot.updatedAt)}
                  </strong>
                </div>
              </div>
            </Panel>
          </div>
        </div>
      ) : null}

      {tab === "environment" ? (
        <div className="tab-body flex flex-col gap-3">
          <Panel
            title="Runtime requirements"
            meta={
              environmentRequirements.length === 0
                ? "None declared"
                : `${metRequirements}/${environmentRequirements.length} met`
            }
            flush
          >
            {!environment ? (
              <div className="px-4 py-5 text-[11.5px] text-faint">
                The environment check did not return data.
              </div>
            ) : environmentRequirements.length === 0 ? (
              <div className="px-4 py-5 text-[11.5px] text-faint">
                No version requirements were found in package.json engines,
                packageManager, .nvmrc, .node-version, Cargo.toml rust-version,
                rust-toolchain.toml, pyproject.toml, go.mod, or .tool-versions.
              </div>
            ) : (
              <ul className="divide-y divide-line">
                {environmentRequirements.map((requirement) => (
                  <li
                    key={`${requirement.tool}:${requirement.expected}:${requirement.source}`}
                    className="px-4 py-2.5"
                  >
                    <div className="flex flex-wrap items-center gap-2">
                      <strong className="text-[11.5px] font-medium">
                        {requirement.tool}
                      </strong>
                      <span
                        className={cn(
                          "inline-flex items-center rounded-[3px] border px-1.5 py-0.5 text-[9px] font-medium",
                          requirementTone(requirement.status)
                        )}
                      >
                        {requirementLabel(requirement.status)}
                      </span>
                      <span className="ml-auto font-mono text-[10px] text-muted-foreground">
                        expected {requirement.expected}
                      </span>
                    </div>
                    <div className="mt-1 flex flex-wrap items-baseline gap-x-2 gap-y-0.5 text-[10px] text-faint">
                      <span>
                        {requirement.actual
                          ? `found ${requirement.actual}`
                          : "not found on PATH"}
                      </span>
                      <span aria-hidden="true">·</span>
                      <code className="font-mono">{requirement.source}</code>
                    </div>
                    {requirement.guidance ? (
                      <p className="mt-1 text-[10px] leading-relaxed text-muted-foreground">
                        {requirement.guidance}
                      </p>
                    ) : null}
                  </li>
                ))}
              </ul>
            )}
            <p className="border-t border-line px-4 py-2 text-[10px] text-faint">
              Local probes use the tool versions on PATH; shell or
              version-manager overrides are not activated. Developaa does not
              install, upgrade, or switch tools.
            </p>
          </Panel>
          <Panel
            title="Installed developer tools"
            meta={`${environment?.tools.filter((tool) => tool.available).length ?? 0} detected`}
            flush
          >
            {environment?.tools.length ? (
              <div className="grid grid-cols-2 gap-px bg-line sm:grid-cols-3">
                {environment.tools.map((tool) => (
                  <div key={tool.name} className="bg-surface px-3 py-2.5">
                    <div className="text-[11px] font-medium">{tool.name}</div>
                    <div
                      className={cn(
                        "mt-1 flex items-center gap-1.5 text-[10px]",
                        tool.available
                          ? "text-muted-foreground"
                          : "text-warning"
                      )}
                    >
                      <span
                        className={cn(
                          "size-1.5 shrink-0 rounded-full",
                          tool.available ? "bg-success" : "bg-warning"
                        )}
                        aria-hidden="true"
                      />
                      <span className="truncate">
                        {tool.available ? tool.version : "Not found on PATH"}
                      </span>
                    </div>
                  </div>
                ))}
              </div>
            ) : (
              <div className="px-3 py-4 text-[11px] text-muted-foreground">
                The environment check did not return tool data.
              </div>
            )}
          </Panel>
          <Panel title="Project scripts" meta={`${environment?.scripts.length ?? 0}`} flush>
            {environment?.scripts.length ? <div className="divide-y divide-line">{environment.scripts.map((script) => <div key={script.name} className="flex gap-3 px-3 py-2 text-[11px]"><span className="w-24 shrink-0 font-medium">{script.name}</span><code className="min-w-0 truncate font-mono text-muted-foreground">{script.command}</code></div>)}</div> : <div className="px-3 py-4 text-[11px] text-muted-foreground">No package scripts detected in this project.</div>}
          </Panel>
          <Panel title="Project manifests" meta={`${environment?.manifests.length ?? 0}`} flush>
            <div className="flex flex-wrap gap-1.5 p-3">{(environment?.manifests ?? []).map((manifest) => <code key={manifest} className="rounded border border-line bg-raised px-2 py-1 text-[10px]">{manifest}</code>)}</div>
          </Panel>
        </div>
      ) : null}

      {tab === "dependencies" ? (
        <ProjectDependencies projectId={project.id} query={query} />
      ) : null}

      {tab === "services" ? (
        <ProjectServices projectId={project.id} scripts={environment?.scripts ?? []} />
      ) : null}
      {tab === "security" ? <ProjectSecurity projectId={project.id} /> : null}

      {tab === "diagnostics" ? (
        <div className="tab-body flex flex-col gap-3">
          <div className="toolbar flex min-h-[26px] flex-wrap items-center gap-2">
            <div
              className="filter-tabs inline-flex items-center gap-px rounded-[4px] border border-line bg-raised p-px"
              role="group"
              aria-label="Filter by severity"
            >
              {SEVERITIES.map((item) => {
                const count =
                  item.value === "all"
                    ? snapshot.diagnostics.length
                    : snapshot.diagnostics.filter(
                        (diagnostic) => diagnostic.severity === item.value
                      ).length;
                return (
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
                        severity === item.value &&
                          "text-primary-foreground/80"
                      )}
                    >
                      {count}
                    </span>
                  </button>
                );
              })}
            </div>
            <span className="toolbar-meta ml-auto text-[11px] whitespace-nowrap text-faint">
              {query ? `Filtered by “${query}” · ` : ""}
              {issues.length} shown
            </span>
          </div>

          {issues.length === 0 ? (
            <Panel>
              <EmptyState
                icon={FileCode2}
                title="No diagnostics match these filters"
                description="Try a different severity or clear the global search."
              />
            </Panel>
          ) : (
            <Panel flush>
              <IssuesTable
                issues={issues}
                showProject={false}
                emptyTitle="No diagnostics"
                emptyDescription="This project is clean."
              />
            </Panel>
          )}
        </div>
      ) : null}

      {tab === "git" ? (
        <div className="tab-body flex flex-col gap-3">
          {git?.isRepository ? (
            <>
              <div className="git-branch-bar flex flex-wrap items-center justify-between gap-3 rounded-lg border border-line bg-surface px-4 py-3">
                <div className="min-w-0">
                  <span className="field-label block text-[9.5px] font-medium tracking-wide text-faint uppercase">
                    Current branch
                  </span>
                  <strong className="mt-0.5 flex min-w-0 items-center gap-1.5 text-[12px] font-medium">
                    <GitBranch size={12} className="shrink-0 text-warning" />
                    <span className="truncate">
                      {git.branch ?? "detached HEAD"}
                    </span>
                  </strong>
                  <span className="branch-upstream block truncate text-[10px] text-faint">
                    {git.upstream ?? "No upstream configured"}
                  </span>
                </div>
                <div className="git-sync-large flex shrink-0 items-center gap-4 text-[10px] text-faint">
                  <span>
                    Ahead{" "}
                    <strong className="ml-1 text-[12px] text-foreground tabular-nums">
                      {git.ahead}
                    </strong>
                  </span>
                  <span>
                    Behind{" "}
                    <strong className="ml-1 text-[12px] text-foreground tabular-nums">
                      {git.behind}
                    </strong>
                  </span>
                  <span>
                    Changed{" "}
                    <strong className="ml-1 text-[12px] text-warning tabular-nums">
                      {changes}
                    </strong>
                  </span>
                </div>
              </div>

              <div className="detail-grid grid grid-cols-2 items-start gap-3 max-[1050px]:grid-cols-1">
                <Panel title="Change breakdown">
                  <div className="git-count-grid five grid grid-cols-5 gap-px overflow-hidden rounded-md border border-line bg-line">
                    {[
                      ["Staged", git.staged],
                      ["Modified", git.modified],
                      ["Untracked", git.untracked],
                      ["Deleted", git.deleted],
                      ["Renamed", git.renamed],
                    ].map(([label, value]) => (
                      <div
                        className="min-w-0 bg-surface px-2 py-1.5"
                        key={label}
                      >
                        <span className="block truncate text-[9.5px] text-faint">
                          {label}
                        </span>
                        <strong className="block text-[12px] font-semibold tabular-nums">
                          {value}
                        </strong>
                      </div>
                    ))}
                  </div>
                  <p className={cn(panelNote, "mt-3")}>
                    Collected {relativeTime(git.collectedAt)} from the
                    workspace's git binary.
                  </p>
                  <p className={cn(panelNote, "mt-1")}>
                    Read-only: staging and committing stay in your IDE or
                    terminal.
                  </p>
                </Panel>

                <Panel
                  title="Changed paths"
                  meta={`${changedFiles.length}`}
                  flush
                >
                  {changedFiles.length === 0 ? (
                    <div className="table-empty px-3 py-[22px] text-[11.5px] text-faint">
                      The working tree is clean.
                    </div>
                  ) : (
                    <div className="table-wrap w-full overflow-x-auto">
                      <Table className="data-table text-[11.5px]">
                        <TableHeader>
                          <TableRow className="hover:bg-transparent">
                            <TableHead scope="col">File</TableHead>
                            <TableHead scope="col">State</TableHead>
                            <TableHead
                              scope="col"
                              className="w-[84px] text-right"
                            >
                              Inspect
                            </TableHead>
                          </TableRow>
                        </TableHeader>
                        <TableBody>
                          {changedFiles.map((file) => (
                            <TableRow
                              key={file.path}
                              className="row-clickable cursor-pointer"
                              tabIndex={0}
                              title={changedFileTitle(file)}
                              onClick={() => setPreviewPath(file.path)}
                              onKeyDown={(event) => {
                                if (
                                  event.key === "Enter" ||
                                  event.key === " "
                                ) {
                                  event.preventDefault();
                                  setPreviewPath(file.path);
                                }
                              }}
                            >
                              <TableCell>
                                <span
                                  className="path-cell block max-w-[360px] truncate font-mono text-[10.5px] text-muted-foreground"
                                  title={file.path}
                                >
                                  {file.path}
                                </span>
                              </TableCell>
                              <TableCell>
                                <span className="flex flex-wrap items-center gap-1">
                                  {changedFileBadges(file).map((badge) => (
                                    <span
                                      key={badge.label}
                                      className={cn(
                                        "inline-flex items-center rounded-[3px] border px-1 py-0.5 text-[9px] font-medium",
                                        badge.tone
                                      )}
                                      title={badge.title}
                                    >
                                      {badge.label}
                                    </span>
                                  ))}
                                </span>
                              </TableCell>
                              <TableCell className="text-right">
                                <span className="inline-flex items-center gap-1 text-[9.5px] text-info">
                                  <Eye size={11} />
                                  Preview
                                </span>
                              </TableCell>
                            </TableRow>
                          ))}
                        </TableBody>
                      </Table>
                    </div>
                  )}
                </Panel>
              </div>

              <Panel
                title="Recent commits"
                meta={`${git.recentCommits.length}`}
                flush
              >
                {git.recentCommits.length === 0 ? (
                  <div className="table-empty px-3 py-[22px] text-[11.5px] text-faint">
                    No commit history was collected. An empty repository shows
                    no commits until the first one is created.
                  </div>
                ) : (
                  <ul className="divide-y divide-line">
                    {git.recentCommits.map((commit) => (
                      <li
                        key={commit.hash}
                        className="flex items-start gap-3 px-4 py-2"
                      >
                        <code className="mt-0.5 shrink-0 font-mono text-[10px] text-info">
                          {commit.shortHash}
                        </code>
                        <div className="min-w-0 flex-1">
                          <p
                            className="truncate text-[11px] text-foreground"
                            title={commit.summary}
                          >
                            {commit.summary || "(no subject)"}
                          </p>
                          <p className="mt-0.5 truncate text-[10px] text-faint">
                            {commit.author} · {relativeTime(commit.authoredAt)}
                          </p>
                        </div>
                      </li>
                    ))}
                  </ul>
                )}
              </Panel>
            </>
          ) : git ? (
            <Panel>
              <EmptyState
                icon={GitBranch}
                title="Not a git repository"
                description="Developaa reads repository state with your installed git binary. This workspace does not appear to be a repository."
              />
            </Panel>
          ) : (
            <Panel title="Git state has not been collected">
              <div className="flex flex-wrap items-center gap-3">
                <p className={cn(panelNote, "min-w-0 flex-1")}>
                  Developaa has not collected repository state for this project
                  yet. Collection uses the local git executable and does not
                  contact a remote server.
                </p>
                <Button
                  type="button"
                  variant="secondary"
                  size="sm"
                  disabled={refreshing}
                  onClick={() => void collectProject()}
                >
                  <RefreshCw
                    size={11}
                    className={refreshing ? "animate-spin" : undefined}
                  />
                  Collect now
                </Button>
              </div>
            </Panel>
          )}
        </div>
      ) : null}
    </div>
  );
}
