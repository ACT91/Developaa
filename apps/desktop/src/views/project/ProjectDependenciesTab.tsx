import {
  ArrowUpCircle,
  Download,
  HardDrive,
  Layers3,
  RefreshCw,
  ShieldAlert,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";

import { useConfirmDialog } from "@/components/ConfirmDialogProvider";
import { EmptyState } from "@/components/EmptyState";
import { LoadingState } from "@/components/LoadingState";
import { Panel } from "@/components/Panel";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Card, CardContent } from "@/components/ui/card";
import { Spinner } from "@/components/ui/spinner";
import { Button } from "@/components/ui/button";
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { formatTime } from "@/lib/format";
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
} from "@/lib/types";
import { cn } from "@/lib/utils";
import { useDevelopaa } from "@/state/DevelopaaProvider";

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

export function ProjectDependenciesTab({
  projectId,
  query,
}: {
  projectId: string;
  query: string;
}) {
  const { api, revision } = useDevelopaa();
  const { alert } = useConfirmDialog();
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
      setLoading(false);
      setError("The desktop runtime is required to read dependencies.");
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
      await alert({
        title: "SBOM exported",
        description: `Exported ${count} resolved ${
          count === 1 ? "component" : "components"
        } to a CycloneDX 1.5 SBOM.`,
      });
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
        <div className="flex flex-wrap items-center gap-3 p-4">
          <Alert variant="destructive" className="min-w-0 flex-1">
            <AlertDescription>{error}</AlertDescription>
          </Alert>
          <Button
            variant="outline"
            size="sm"
            onClick={() => setAttempt((value) => value + 1)}
          >
            Retry
          </Button>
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
  const actionUnavailable: string[] = [];
  if (!api?.live) {
    actionUnavailable.push(
      "Installed-state, latest-version, advisory checks, and SBOM export require the desktop runtime."
    );
  } else if (!inventory?.locked.length) {
    actionUnavailable.push(
      "Installed-state, latest-version, advisory checks, and SBOM export need resolved versions from a supported root-level lockfile."
    );
  } else {
    if (!inventory.locked.some((entry) => entry.direct)) {
      actionUnavailable.push(
        "Check latest needs at least one direct resolved package."
      );
    }
    if (!hasDirectNpmResolved) {
      actionUnavailable.push(
        "Check installed needs direct npm packages resolved by a root-level npm lockfile (local-only)."
      );
    }
  }

  return (
    <div className="tab-body flex flex-col gap-3">
      {inventory ? (
        <Panel
          title="Inventory coverage"
          meta={inventory.coverage.rootOnly ? "Project root only" : "Workspace"}
          flush
        >
          <div className="grid gap-px bg-line sm:grid-cols-3">
            <CoverageCell
              label="Checked at root"
              items={inventory.coverage.checkedEcosystems}
              empty="No supported root manifests found"
            />
            <CoverageCell
              label="Skipped ecosystems"
              items={inventory.coverage.skippedEcosystems}
              empty="None detected at root"
              warning
            />
            <CoverageCell
              label="Skipped scopes"
              items={inventory.coverage.skippedScopes}
              empty="No workspace markers detected"
              warning
            />
          </div>
          <p className="border-t border-line px-3 py-2 text-[10px] leading-relaxed text-muted-foreground">
            {inventory.coverage.rootOnly
              ? "Only manifest and lockfile files directly in the project root are read; monorepo packages are not scanned. "
              : ""}
            Install and upgrade actions are not supported: Developaa reports
            declarations and lockfiles and never changes dependency files.
          </p>
        </Panel>
      ) : null}
      <Panel
        title="Declared dependencies"
        meta={`${all.length} direct`}
        action={
          <Button
            variant="ghost"
            size="sm"
            className="h-6 gap-1 px-2 text-[10px] text-muted-foreground"
            disabled={loading}
            onClick={() => setAttempt((value) => value + 1)}
          >
            {loading ? (
              <Spinner className="size-[11px]" aria-hidden="true" />
            ) : (
              <RefreshCw size={11} aria-hidden="true" />
            )}
            Re-read manifests
          </Button>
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
          <EmptyState
            icon={Layers3}
            title={
              all.length === 0
                ? "No direct dependencies were declared in a supported manifest at the project root."
                : "No dependency matches the current filter."
            }
            description="Supported manifests: package.json, Cargo.toml, pyproject.toml, requirements.txt, Pipfile, go.mod, and composer.json."
          />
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
                    <TableCell className="max-w-[130px] truncate font-mono text-[10px] text-muted-foreground">
                      {resolvedLabel(dependency) ?? (
                        <span className="text-faint">
                          —<span className="sr-only">No resolved version from a supported root-level lockfile</span>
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
            <Button
              variant="ghost"
              size="sm"
              className="h-6 gap-1 px-2 text-[10px] text-muted-foreground"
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
              <HardDrive size={11} aria-hidden="true" />
              {checkingInstalled ? "Checking installed…" : "Check installed"}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              className="h-6 gap-1 px-2 text-[10px] text-muted-foreground"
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
              <ArrowUpCircle size={11} aria-hidden="true" />
              {checkingOutdated ? "Checking latest…" : "Check latest"}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              className="h-6 gap-1 px-2 text-[10px] text-muted-foreground"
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
              <ShieldAlert size={11} aria-hidden="true" />
              {checkingAdvisories ? "Checking…" : "Check advisories"}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              className="h-6 gap-1 px-2 text-[10px] text-muted-foreground"
              disabled={
                checkingInstalled || exporting || !api?.live || !inventory?.locked.length
              }
              onClick={() => void exportSbom()}
              title="Export resolved packages as a CycloneDX 1.5 JSON file"
            >
              <Download size={11} aria-hidden="true" />
              {exporting ? "Exporting…" : "Export SBOM"}
            </Button>
          </div>
        }
        flush
      >
        {actionUnavailable.length > 0 ? (
          <p className="border-b border-line px-3 py-1.5 text-[10px] leading-relaxed text-faint">
            {actionUnavailable.join(" ")}
          </p>
        ) : null}
        {exportError ? (
          <div className="flex items-center gap-2 border-b border-line px-3 py-1.5">
            <Alert
              variant="destructive"
              className="min-w-0 flex-1 rounded-none border-0 bg-transparent p-0"
            >
              <AlertDescription className="text-[10px]">
                {exportError}
              </AlertDescription>
            </Alert>
            <Button variant="outline" size="sm" onClick={() => setExportError(null)}>
              Dismiss
            </Button>
          </div>
        ) : null}
        {installedError ? (
          <div className="flex items-center gap-2 border-b border-line px-3 py-1.5">
            <Alert
              variant="destructive"
              className="min-w-0 flex-1 rounded-none border-0 bg-transparent p-0"
            >
              <AlertDescription className="text-[10px]">
                {installedError}
              </AlertDescription>
            </Alert>
            <Button
              variant="outline"
              size="sm"
              disabled={checkingInstalled || !api?.live}
              onClick={() => void checkInstalled()}
            >
              Retry
            </Button>
          </div>
        ) : null}
        {outdatedError ? (
          <div className="flex items-center gap-2 border-b border-line px-3 py-1.5">
            <Alert
              variant="destructive"
              className="min-w-0 flex-1 rounded-none border-0 bg-transparent p-0"
            >
              <AlertDescription className="text-[10px]">
                {outdatedError}
              </AlertDescription>
            </Alert>
            <Button
              variant="outline"
              size="sm"
              onClick={() => setOutdatedConsent(true)}
              disabled={checkingOutdated || !api?.live}
            >
              Retry
            </Button>
          </div>
        ) : null}
        {advisoryError ? (
          <div className="flex items-center gap-2 border-b border-line px-3 py-1.5">
            <Alert
              variant="destructive"
              className="min-w-0 flex-1 rounded-none border-0 bg-transparent p-0"
            >
              <AlertDescription className="text-[10px]">
                {advisoryError}
              </AlertDescription>
            </Alert>
            <Button
              variant="outline"
              size="sm"
              onClick={() => setAdvisoryConsent(true)}
              disabled={checkingAdvisories || !api?.live}
            >
              Retry
            </Button>
          </div>
        ) : null}
        {outdatedConsent ? (
          <Card
            className="gap-0 rounded-none border-x-0 border-t-0 border-b border-line bg-raised/40 py-0 text-card-foreground shadow-none"
            aria-label="Latest-version check confirmation"
          >
            <CardContent className="px-3 py-2.5">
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
                <Button
                  variant="secondary"
                  size="sm"
                  className="h-7 px-2.5 text-[10px]"
                  onClick={() => void checkUpdates()}
                >
                  Check registries
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  className="h-7 px-2.5 text-[10px]"
                  onClick={() => setOutdatedConsent(false)}
                >
                  Cancel
                </Button>
              </div>
            </CardContent>
          </Card>
        ) : null}
        {advisoryConsent ? (
          <Card
            className="gap-0 rounded-none border-x-0 border-t-0 border-b border-line bg-raised/40 py-0 text-card-foreground shadow-none"
            aria-label="Advisory check confirmation"
          >
            <CardContent className="px-3 py-2.5">
              <p className="text-[10.5px] leading-relaxed text-muted-foreground">
                Send the names, versions, and ecosystems of registry-identified
                packages to{" "}
                <code className="font-mono text-foreground">api.osv.dev</code> for
                an advisory lookup? No project name, path, lockfile contents, or
                SBOM is sent, and results stay in this session.
              </p>
              <div className="mt-2 flex flex-wrap items-center gap-2">
                <Button
                  variant="secondary"
                  size="sm"
                  className="h-7 px-2.5 text-[10px]"
                  onClick={() => void checkAdvisories()}
                >
                  Send to OSV.dev
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  className="h-7 px-2.5 text-[10px]"
                  onClick={() => setAdvisoryConsent(false)}
                >
                  Cancel
                </Button>
              </div>
            </CardContent>
          </Card>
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
          <EmptyState
            icon={Layers3}
            title={
              inventory?.locked.length
                ? "No resolved package matches the current filter."
                : "No resolved versions were found in package-lock.json, pnpm-lock.yaml, yarn.lock, Cargo.lock, poetry.lock, Pipfile.lock, or composer.lock at the project root."
            }
            description="Files with a note above were empty, could not be parsed, or are not supported (go.sum records checksums rather than a resolved snapshot)."
          />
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
                    >
                      <TableCell className="font-mono text-[10.5px] font-medium">
                        {entry.name}
                        {entry.resolved ? (
                          <span className="sr-only"> ({entry.resolved})</span>
                        ) : null}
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
                          <span className="text-faint">
                            —<span className="sr-only">No installed version was read from node_modules metadata</span>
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
            <Collapsible className="border-b border-line px-3 py-2 text-[10px]">
              <CollapsibleTrigger asChild>
                <Button
                  variant="ghost"
                  size="sm"
                  className="h-auto w-full justify-start p-0 text-[10px] font-normal text-warning hover:bg-transparent hover:text-warning"
                >
                  Show failed or unfinished lookups
                </Button>
              </CollapsibleTrigger>
              <CollapsibleContent>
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
              </CollapsibleContent>
            </Collapsible>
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
          It does not install or upgrade packages, read installed packages, or
          query registries on load.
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

function CoverageCell({
  label,
  items,
  empty,
  warning = false,
}: {
  label: string;
  items: string[];
  empty: string;
  warning?: boolean;
}) {
  return (
    <div className="bg-surface px-3 py-2.5">
      <div className="text-[9px] font-semibold tracking-[0.06em] text-faint uppercase">
        {label}
      </div>
      {items.length === 0 ? (
        <p className="mt-1 text-[10px] text-faint">{empty}</p>
      ) : (
        <ul className="mt-1.5 flex flex-wrap gap-1">
          {items.map((item) => (
            <li
              key={item}
              className={cn(
                "inline-flex rounded-[3px] border px-1.5 py-0.5 text-[9.5px]",
                warning
                  ? "border-warning/30 bg-warning/10 text-warning"
                  : "border-line bg-raised text-muted-foreground"
              )}
            >
              {item}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
