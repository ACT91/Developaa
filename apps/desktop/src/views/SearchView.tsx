import {
  Boxes,
  Bug,
  Command,
  FolderPlus,
  FolderTree,
  GitBranch,
  Globe,
  RefreshCw,
  Search,
  TriangleAlert,
  X,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import type { PaletteCommand } from "../components/CommandPalette";
import { EmptyState } from "../components/EmptyState";
import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { SeverityBadge } from "../components/SeverityBadge";
import { StatStrip } from "../components/StatStrip";
import { Alert, AlertDescription } from "../components/ui/alert";
import { Button } from "../components/ui/button";
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "../components/ui/input-group";
import { Kbd } from "../components/ui/kbd";
import { Spinner } from "../components/ui/spinner";
import { ToggleGroup, ToggleGroupItem } from "../components/ui/toggle-group";
import { coverageLabel, coverageSentence } from "../lib/coverage";
import { formatTime, relativeTime } from "../lib/format";
import type {
  IndexedPort,
  IndexedProject,
  WorkspaceIndex,
} from "../lib/types";
import { cn } from "../lib/utils";
import { useDevelopaa } from "../state/DevelopaaProvider";

interface SearchViewProps {
  query: string;
  onQuery: (value: string) => void;
  onOpenProject: (id: string) => void;
  actions: PaletteCommand[];
}

type Category =
  | "all"
  | "projects"
  | "diagnostics"
  | "dependencies"
  | "ports"
  | "actions";

const CATEGORIES: { value: Category; label: string }[] = [
  { value: "all", label: "All" },
  { value: "projects", label: "Projects" },
  { value: "diagnostics", label: "Diagnostics" },
  { value: "dependencies", label: "Dependencies" },
  { value: "ports", label: "Ports" },
  { value: "actions", label: "Actions" },
];

const RESULT_LIMIT = 40;

function searchTokens(query: string): string[] {
  return query.trim().toLowerCase().split(/\s+/).filter(Boolean);
}

function matchesQuery(
  tokens: string[],
  values: (string | number | boolean | undefined | null)[]
): boolean {
  if (tokens.length === 0) {
    return true;
  }
  const haystack = values
    .filter(
      (value) =>
        value !== undefined &&
        value !== null &&
        value !== false &&
        value !== ""
    )
    .map(String)
    .join(" ")
    .toLowerCase();
  return tokens.every((token) => haystack.includes(token));
}

function formatEndpoint(port: IndexedPort): string {
  const address =
    port.address.includes(":") && !port.address.startsWith("[")
      ? `[${port.address}]`
      : port.address;
  return `${address}:${port.port}`;
}

function projectDiagnosticsLabel(project: IndexedProject): string {
  const coverage = coverageLabel(project.diagnosticCoverage).toLowerCase();
  if (project.healthScore !== undefined) {
    return `health ${project.healthScore} · ${project.errors} errors · ${project.warnings} warnings`;
  }
  if (project.diagnosticCoverage.state === "not_collected") {
    return `diagnostics ${coverage}`;
  }
  return `diagnostics ${coverage} · ${project.errors} stored errors · ${project.warnings} stored warnings`;
}

function resultMeta(matched: number, available: number, narrowed: boolean) {
  return narrowed
    ? `${matched} matched · ${available} in index`
    : `${available} in index`;
}

function LimitNote({ shown, total }: { shown: number; total: number }) {
  if (total <= shown) {
    return null;
  }
  return (
    <p className="border-t border-line px-3 py-2 text-[10px] text-faint">
      Showing the first {shown} of {total} matches. Refine the search to narrow
      results.
    </p>
  );
}

function indexWarnings(index: WorkspaceIndex): string[] {
  const warnings: string[] = [];
  const plural = (count: number, singular: string) =>
    `${count} ${count === 1 ? singular : `${singular}s`}`;

  if (index.unavailableProjects > 0) {
    warnings.push(
      `${plural(index.unavailableProjects, "project")} ${
        index.unavailableProjects === 1 ? "is" : "are"
      } currently unavailable; last known metadata is included when present.`
    );
  }
  if (index.snapshotFailures > 0) {
    warnings.push(
      `${plural(index.snapshotFailures, "project snapshot")} could not be read; diagnostics for ${
        index.snapshotFailures === 1 ? "that project are" : "those projects are"
      } omitted.`
    );
  }
  if (index.truncated.projects) {
    const omitted = index.totalProjects - index.projects.length;
    warnings.push(
      `${plural(omitted, "project")} omitted by the index size limit.`
    );
  }
  if (index.truncated.diagnostics) {
    const omitted = index.totalDiagnostics - index.diagnostics.length;
    warnings.push(
      `${plural(omitted, "diagnostic")} omitted by the index size limit.`
    );
  }
  if (index.truncated.dependencyInventories) {
    warnings.push(
      "One or more dependency inventories reached parsing safety limits; declared or resolved entries may be incomplete."
    );
  }
  if (index.truncated.declaredDependencies) {
    const omitted =
      index.totalDeclaredDependencies - index.declaredDependencies.length;
    if (omitted > 0) {
      warnings.push(
        `${plural(omitted, "declared dependency")} omitted by the index size limit.`
      );
    }
  }
  if (index.truncated.resolvedDependencies) {
    const omitted =
      index.totalResolvedDependencies - index.resolvedDependencies.length;
    if (omitted > 0) {
      warnings.push(
        `${plural(omitted, "resolved dependency entry")} omitted by the index size limit.`
      );
    }
  }
  if (index.dependencyProjectsSkipped > 0) {
    warnings.push(
      `Dependency inspection is capped per refresh; ${plural(
        index.dependencyProjectsSkipped,
        "available project"
      )} skipped.`
    );
  }
  if (index.dependencyFailures > 0) {
    warnings.push(
      `${plural(index.dependencyFailures, "dependency inventory")} could not be read.`
    );
  }
  if (index.truncated.ports) {
    const omitted = index.totalPorts - index.ports.length;
    warnings.push(
      `${plural(omitted, "listening port")} omitted by the index size limit.`
    );
  }
  if (index.portsError) {
    warnings.push(`Listening ports unavailable: ${index.portsError}`);
  }
  return warnings;
}

export function SearchView({
  query,
  onQuery,
  onOpenProject,
  actions,
}: SearchViewProps) {
  const { api, revision, addProject } = useDevelopaa();
  const [index, setIndex] = useState<WorkspaceIndex | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [category, setCategory] = useState<Category>("all");
  const requestRef = useRef(0);

  const loadIndex = useCallback(() => {
    if (!api) {
      return;
    }
    const request = requestRef.current + 1;
    requestRef.current = request;
    setLoading(true);
    setError(null);
    void api
      .buildWorkspaceIndex()
      .then((next) => {
        if (requestRef.current === request) {
          setIndex(next);
        }
      })
      .catch((caught) => {
        if (requestRef.current === request) {
          setError(caught instanceof Error ? caught.message : String(caught));
        }
      })
      .finally(() => {
        if (requestRef.current === request) {
          setLoading(false);
        }
      });
  }, [api]);

  useEffect(() => {
    if (!api) {
      setLoading(false);
      return;
    }
    loadIndex();
    return () => {
      requestRef.current += 1;
    };
  }, [api, revision, loadIndex]);

  const live = api?.live === true;
  const tokens = useMemo(() => searchTokens(query), [query]);
  const narrowed = tokens.length > 0;

  const filteredProjects = useMemo(
    () =>
      (index?.projects ?? []).filter((project) =>
        matchesQuery(tokens, [
          project.id,
          project.name,
          project.rootPath,
          project.language,
          project.framework,
          project.ideName,
          project.ideVersion,
          project.branch,
          project.available ? "available" : "unavailable",
        ])
      ),
    [index, tokens]
  );

  const filteredDiagnostics = useMemo(
    () =>
      (index?.diagnostics ?? []).filter((diagnostic) =>
        matchesQuery(tokens, [
          diagnostic.workspaceId,
          diagnostic.projectName,
          diagnostic.file,
          diagnostic.message,
          diagnostic.code,
          diagnostic.source,
          diagnostic.severity,
        ])
      ),
    [index, tokens]
  );

  const filteredDeclared = useMemo(
    () =>
      (index?.declaredDependencies ?? []).filter((dependency) =>
        matchesQuery(tokens, [
          dependency.workspaceId,
          dependency.projectName,
          dependency.name,
          dependency.requirement,
          dependency.kind,
          dependency.manifest,
        ])
      ),
    [index, tokens]
  );

  const filteredResolved = useMemo(
    () =>
      (index?.resolvedDependencies ?? []).filter((dependency) =>
        matchesQuery(tokens, [
          dependency.workspaceId,
          dependency.projectName,
          dependency.name,
          dependency.version,
          dependency.source,
          dependency.resolved,
          dependency.scope,
          dependency.direct ? "direct" : "transitive",
          dependency.local ? "local" : "registry",
        ])
      ),
    [index, tokens]
  );

  const filteredPorts = useMemo(
    () =>
      (index?.ports ?? []).filter((port) =>
        matchesQuery(tokens, [
          port.address,
          port.port,
          port.pid,
          port.process,
          port.workspaceId,
          port.projectName,
          port.script,
          port.workspaceId ? "attributed" : "unattributed",
        ])
      ),
    [index, tokens]
  );

  const searchableActions = useMemo(
    // Project entries already surface in the Projects section.
    () => actions.filter((action) => !action.id.startsWith("project.")),
    [actions]
  );

  const filteredActions = useMemo(
    () =>
      searchableActions.filter((action) =>
        matchesQuery(tokens, [action.label, action.detail, action.keywords])
      ),
    [searchableActions, tokens]
  );

  const dependencyCount = filteredDeclared.length + filteredResolved.length;
  const totalMatches =
    filteredProjects.length +
    filteredDiagnostics.length +
    dependencyCount +
    filteredPorts.length +
    filteredActions.length;

  const categoryCounts: Record<Category, number> = {
    all: totalMatches,
    projects: filteredProjects.length,
    diagnostics: filteredDiagnostics.length,
    dependencies: dependencyCount,
    ports: filteredPorts.length,
    actions: filteredActions.length,
  };

  const warnings = useMemo(
    () => (index ? indexWarnings(index) : []),
    [index]
  );

  const showProjects = category === "all" || category === "projects";
  const showDiagnostics = category === "all" || category === "diagnostics";
  const showDependencies = category === "all" || category === "dependencies";
  const showPorts = category === "all" || category === "ports";
  const showActions = category === "all" || category === "actions";

  return (
    <div className="page page-fill mx-auto flex min-h-full w-full max-w-[1800px] flex-col px-[18px] pt-[14px] pb-[22px]">
      <header className="mb-3 flex flex-wrap items-end justify-between gap-3">
        <div className="min-w-0">
          <h1 className="text-[15px] font-semibold tracking-tight">
            Workspace metadata search
          </h1>
          <p className="mt-0.5 max-w-3xl text-[11px] leading-relaxed text-muted-foreground">
            Search project metadata, diagnostics, declared and resolved
            dependencies, listening ports, and actions in one place. Source
            files are not indexed; this is not full-text source search.
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {index ? (
            <span
              className="text-[10px] whitespace-nowrap text-faint"
              title={`Index generated ${index.generatedAt}`}
            >
              Indexed {relativeTime(index.generatedAt)} ·{" "}
              {formatTime(index.generatedAt)}
            </span>
          ) : null}
          <Button
            variant="secondary"
            size="default"
            disabled={loading || !live}
            title={!live ? "Requires the desktop runtime" : undefined}
            onClick={loadIndex}
          >
            {loading ? (
              <Spinner className="size-3" aria-hidden="true" />
            ) : (
              <RefreshCw size={12} aria-hidden="true" />
            )}
            {loading ? "Building index…" : "Refresh index"}
          </Button>
        </div>
      </header>

      <div className="mb-3 rounded-lg border border-line bg-raised/50 px-3 py-2 text-[10.5px] leading-relaxed text-muted-foreground">
        <span className="font-medium text-foreground">
          Local-only snapshot.
        </span>{" "}
        Built on demand from the local engine, rebuilt when the engine reports
        workspace changes, and never uploaded or persisted. Declared
        dependencies come from supported manifests; resolved entries come from
        supported root lockfiles and do not mean a package is installed.
      </div>

      {warnings.length > 0 ? (
        <Alert variant="warning" className="mb-3">
          <TriangleAlert aria-hidden="true" size={13} className="shrink-0" />
          <AlertDescription>
            <ul
              className="space-y-1 text-[10.5px]"
              aria-label="Index limitations"
            >
              {warnings.map((warning, index) => (
                <li key={`${warning}-${index}`}>{warning}</li>
              ))}
            </ul>
          </AlertDescription>
        </Alert>
      ) : null}

      {error ? (
        <Alert variant="destructive" className="mb-3">
          <AlertDescription className="flex flex-wrap items-center gap-2 text-[11px]">
            <span className="min-w-0 flex-1">{error}</span>
            {index ? (
              <span className="text-[10px] text-muted-foreground">
                Showing the last successful index.
              </span>
            ) : null}
            <Button
              variant="outline"
              size="sm"
              disabled={loading || !live}
              onClick={loadIndex}
            >
              Retry
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}

      <StatStrip
        band
        items={[
          {
            label: "Projects",
            value: index ? index.totalProjects : "—",
            detail: index ? `${index.unavailableProjects} unavailable` : undefined,
            tone:
              index && index.unavailableProjects > 0 ? "warning" : "default",
          },
          {
            label: "Diagnostics",
            value: index ? index.totalDiagnostics : "—",
            detail:
              index && index.snapshotFailures > 0
                ? `${index.snapshotFailures} snapshot failures`
                : undefined,
            tone:
              index && index.snapshotFailures > 0 ? "warning" : "default",
          },
          {
            label: "Dependencies",
            value: index ? index.totalDeclaredDependencies : "—",
            detail: index
              ? `${index.totalResolvedDependencies} resolved`
              : undefined,
          },
          {
            label: "Listening ports",
            value: index ? index.totalPorts : "—",
            detail: index?.portsError ? "unavailable" : "local TCP",
            tone: index?.portsError ? "warning" : "default",
          },
        ]}
      />

      <div className="toolbar mb-2 flex min-h-[26px] flex-wrap items-center gap-2">
        <InputGroup className="command-center h-8 min-w-[240px] flex-1 rounded-md border-line bg-surface text-muted-foreground focus-within:border-ring has-[[data-slot=input-group-control]:focus-visible]:border-ring">
          <InputGroupAddon className="py-0 pr-0 pl-2.5 text-muted-foreground">
            <Search size={13} aria-hidden="true" className="shrink-0" />
          </InputGroupAddon>
          <InputGroupInput
            type="search"
            value={query}
            onChange={(event) => onQuery(event.target.value)}
            placeholder="Filter projects, diagnostics, dependencies, ports, and actions…"
            aria-label="Filter metadata index"
            autoFocus
            className="h-full min-w-0 flex-1 px-0 text-[11px] text-foreground placeholder:text-faint"
          />
          <InputGroupAddon
            align="inline-end"
            className="py-0 pr-1.5 has-[>button]:mr-0 has-[>kbd]:mr-0"
          >
            {query ? (
              <Button
                variant="ghost"
                size="icon-sm"
                className="command-clear size-6 shrink-0 text-muted-foreground"
                onClick={() => onQuery("")}
                aria-label="Clear index filter"
              >
                <X aria-hidden="true" size={11} />
              </Button>
            ) : (
              <Kbd className="h-4 min-w-0 shrink-0 rounded-[3px] border border-line bg-raised px-1.5 py-px font-mono text-[9px] text-faint">
                Ctrl K
              </Kbd>
            )}
          </InputGroupAddon>
        </InputGroup>
      </div>

      <div className="toolbar mb-3 flex min-h-[26px] flex-wrap items-center gap-2">
        <ToggleGroup
          type="single"
          value={category}
          onValueChange={(value) => {
            if (value) setCategory(value as Category);
          }}
          aria-label="Filter results by category"
          className="filter-tabs inline-flex flex-wrap items-center gap-px rounded-[4px] border border-line bg-raised p-px"
        >
          {CATEGORIES.map((item) => (
            <ToggleGroupItem
              key={item.value}
              value={item.value}
              aria-pressed={category === item.value}
              className="filter-tab inline-flex h-6 items-center gap-1.5 rounded-[2px] px-2.5 text-[11px] font-normal whitespace-nowrap text-muted-foreground hover:bg-overlay hover:text-foreground data-[state=on]:bg-primary data-[state=on]:text-primary-foreground"
            >
              {item.label}
              <span
                className={cn(
                  "text-[10px] tabular-nums text-faint",
                  category === item.value && "text-primary-foreground/80"
                )}
              >
                {categoryCounts[item.value]}
              </span>
            </ToggleGroupItem>
          ))}
        </ToggleGroup>

        <span
          className="toolbar-meta ml-auto text-[11px] whitespace-nowrap text-faint"
          role="status"
          aria-live="polite"
        >
          {index
            ? `${totalMatches} ${totalMatches === 1 ? "match" : "matches"}`
            : loading
              ? "Building index…"
              : "No index"}
        </span>
      </div>

      {loading && !index ? (
        <Panel>
          <LoadingState label="Building the local metadata index…" />
        </Panel>
      ) : !index ? (
        <Panel>
          <EmptyState
            icon={Search}
            title="Index unavailable"
            description={
              live
                ? "Use Refresh index to try again."
                : "Metadata search runs in the desktop application using local project data. Source files are not indexed."
            }
            action={
              live ? (
                <Button
                  variant="outline"
                  size="sm"
                  disabled={loading}
                  onClick={loadIndex}
                >
                  Refresh index
                </Button>
              ) : undefined
            }
          />
        </Panel>
      ) : index.totalProjects === 0 && !narrowed && category !== "actions" ? (
        <Panel>
          <EmptyState
            icon={FolderPlus}
            title="No projects to index"
            description="Add a local project folder to search its metadata, diagnostics, dependencies, and services. Source file contents are not indexed; Developaa reads project data in place and does not modify project files."
            action={
              <Button
                variant="secondary"
                size="sm"
                onClick={() => void addProject()}
                disabled={!live}
                title={!live ? "Requires the desktop runtime" : undefined}
              >
                <FolderPlus size={12} aria-hidden="true" />
                Add project
              </Button>
            }
          />
        </Panel>
      ) : category === "all" && totalMatches === 0 ? (
        <Panel>
          <EmptyState
            icon={Search}
            title={narrowed ? "No indexed matches" : "Nothing indexed yet"}
            description={
              narrowed
                ? "Try another project name, diagnostic message, package, port, or action. Source file contents are not indexed; open a project to search or read its source locally."
                : "Use Refresh index to rebuild it, or open a project to inspect its diagnostics and dependencies."
            }
            action={
              !narrowed && live ? (
                <Button
                  variant="outline"
                  size="sm"
                  disabled={loading}
                  onClick={loadIndex}
                >
                  Refresh index
                </Button>
              ) : undefined
            }
          />
        </Panel>
      ) : (
        <div className="flex flex-col gap-3">
          {showProjects &&
          (category === "projects" || filteredProjects.length > 0) ? (
            <Panel
              title="Projects"
              meta={resultMeta(
                filteredProjects.length,
                index.projects.length,
                narrowed
              )}
              flush
            >
              {filteredProjects.length === 0 ? (
                <EmptyState
                  icon={FolderTree}
                  title="No projects match"
                  description="Try a project name, path, language, framework, branch, or IDE name."
                />
              ) : (
                <>
                  <ul className="divide-y divide-line">
                    {filteredProjects
                      .slice(0, RESULT_LIMIT)
                      .map((project) => (
                        <li key={project.id}>
                          <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="flex h-auto w-full items-start justify-start gap-2.5 rounded-none px-3 py-2 text-left text-[11px] font-normal whitespace-normal transition-colors hover:bg-raised/60"
                            onClick={() => onOpenProject(project.id)}
                          >
                            <FolderTree aria-hidden="true"
                              size={12}
                              className="mt-0.5 shrink-0 text-faint"
                            />
                            <span className="min-w-0 flex-1">
                              <span className="flex flex-wrap items-center gap-1.5">
                                <span className="truncate text-[11.5px] font-medium text-foreground">
                                  {project.name}
                                </span>
                                {!project.available ? (
                                  <span className="rounded-[3px] border border-warning/30 bg-warning/10 px-1.5 py-px text-[9px] text-warning">
                                    Unavailable
                                  </span>
                                ) : null}
                                {project.branch ? (
                                  <span className="inline-flex items-center gap-1 rounded-[3px] border border-line bg-raised px-1.5 py-px font-mono text-[9.5px] text-muted-foreground">
                                    <GitBranch aria-hidden="true" size={9} />
                                    {project.branch}
                                  </span>
                                ) : null}
                              </span>
                              <span className="mt-0.5 block truncate text-[10px] text-muted-foreground">
                                {project.framework
                                  ? `${project.framework} · `
                                  : ""}
                                {project.language} · {project.ideName}{" "}
                                {project.ideVersion}
                              </span>
                              <span className="mt-0.5 block truncate text-[10px] text-faint">
                                {project.rootPath} ·{" "}
                                {projectDiagnosticsLabel(project)} · seen{" "}
                                {relativeTime(project.lastSeenAt)}
                                <span className="sr-only">
                                  {`. ${coverageSentence(project.diagnosticCoverage)}`}
                                </span>
                              </span>
                            </span>
                          </Button>
                        </li>
                      ))}
                  </ul>
                  <LimitNote
                    shown={Math.min(filteredProjects.length, RESULT_LIMIT)}
                    total={filteredProjects.length}
                  />
                </>
              )}
            </Panel>
          ) : null}

          {showDiagnostics &&
          (category === "diagnostics" || filteredDiagnostics.length > 0) ? (
            <Panel
              title="Diagnostics"
              meta={resultMeta(
                filteredDiagnostics.length,
                index.diagnostics.length,
                narrowed
              )}
              flush
            >
              {filteredDiagnostics.length === 0 ? (
                <EmptyState
                  icon={Bug}
                  title="No diagnostics match"
                  description="Try a message, file path, rule code, source, severity, or project name."
                />
              ) : (
                <>
                  <ul className="divide-y divide-line">
                    {filteredDiagnostics
                      .slice(0, RESULT_LIMIT)
                      .map((diagnostic, itemIndex) => (
                        <li
                          key={`${diagnostic.workspaceId}:${diagnostic.file}:${diagnostic.line}:${diagnostic.column}:${itemIndex}`}
                        >
                          <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="flex h-auto w-full items-start justify-start gap-2.5 rounded-none px-3 py-2 text-left text-[11px] font-normal whitespace-normal transition-colors hover:bg-raised/60"
                            onClick={() =>
                              onOpenProject(diagnostic.workspaceId)
                            }
                          >
                            <span className="mt-0.5 shrink-0">
                              <SeverityBadge severity={diagnostic.severity} />
                            </span>
                            <span className="min-w-0 flex-1">
                              <span className="block truncate text-[11.5px] font-medium text-foreground">
                                {diagnostic.message}
                              </span>
                              <span className="mt-0.5 block truncate text-[10px] text-muted-foreground">
                                {diagnostic.projectName} · {diagnostic.file}:
                                {diagnostic.line}:{diagnostic.column}
                                {diagnostic.code
                                  ? ` · ${diagnostic.code}`
                                  : ""}
                                {diagnostic.source
                                  ? ` · ${diagnostic.source}`
                                  : ""}
                              </span>
                            </span>
                          </Button>
                        </li>
                      ))}
                  </ul>
                  <LimitNote
                    shown={Math.min(
                      filteredDiagnostics.length,
                      RESULT_LIMIT
                    )}
                    total={filteredDiagnostics.length}
                  />
                </>
              )}
            </Panel>
          ) : null}

          {showDependencies &&
          (category === "dependencies" || dependencyCount > 0) ? (
            <Panel
              title="Dependencies"
              meta={resultMeta(
                dependencyCount,
                index.declaredDependencies.length +
                  index.resolvedDependencies.length,
                narrowed
              )}
              flush
            >
              <div className="flex items-center justify-between gap-3 border-b border-line bg-raised/30 px-3 py-1.5">
                <span className="text-[10px] font-medium tracking-wide text-muted-foreground uppercase">
                  Declared
                </span>
                <span className="text-[10px] tabular-nums text-faint">
                  {filteredDeclared.length} of{" "}
                  {index.declaredDependencies.length}
                </span>
              </div>
              {filteredDeclared.length === 0 ? (
                <p className="px-3 py-2 text-[10.5px] text-muted-foreground">
                  No declared dependencies match this search.
                </p>
              ) : (
                <>
                  <ul className="divide-y divide-line">
                    {filteredDeclared
                      .slice(0, RESULT_LIMIT)
                      .map((dependency, itemIndex) => (
                        <li
                          key={`${dependency.workspaceId}:${dependency.manifest}:${dependency.name}:${itemIndex}`}
                        >
                          <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="flex h-auto w-full items-start justify-start gap-2.5 rounded-none px-3 py-2 text-left text-[11px] font-normal whitespace-normal transition-colors hover:bg-raised/60"
                            onClick={() =>
                              onOpenProject(dependency.workspaceId)
                            }
                            title={`Open ${dependency.projectName}`}
                          >
                            <Boxes aria-hidden="true"
                              size={12}
                              className="mt-0.5 shrink-0 text-faint"
                            />
                            <span className="min-w-0 flex-1">
                              <span className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5">
                                <span className="truncate text-[11.5px] font-medium text-foreground">
                                  {dependency.name}
                                </span>
                                <span className="font-mono text-[10.5px] text-info">
                                  {dependency.requirement}
                                </span>
                                <span className="rounded-[3px] border border-line bg-raised px-1.5 py-px text-[9px] text-muted-foreground">
                                  {dependency.kind}
                                </span>
                              </span>
                              <span className="mt-0.5 block truncate text-[10px] text-muted-foreground">
                                {dependency.projectName} ·{" "}
                                {dependency.manifest}
                              </span>
                            </span>
                          </Button>
                        </li>
                      ))}
                  </ul>
                  <LimitNote
                    shown={Math.min(filteredDeclared.length, RESULT_LIMIT)}
                    total={filteredDeclared.length}
                  />
                </>
              )}

              <div className="flex items-center justify-between gap-3 border-t border-b border-line bg-raised/30 px-3 py-1.5">
                <span className="text-[10px] font-medium tracking-wide text-muted-foreground uppercase">
                  Resolved
                </span>
                <span className="text-[10px] tabular-nums text-faint">
                  {filteredResolved.length} of{" "}
                  {index.resolvedDependencies.length}
                </span>
              </div>
              {filteredResolved.length === 0 ? (
                <p className="px-3 py-2 text-[10.5px] text-muted-foreground">
                  No resolved lockfile entries match this search.
                </p>
              ) : (
                <>
                  <ul className="divide-y divide-line">
                    {filteredResolved
                      .slice(0, RESULT_LIMIT)
                      .map((dependency, itemIndex) => (
                        <li
                          key={`${dependency.workspaceId}:${dependency.source}:${dependency.name}:${dependency.version}:${itemIndex}`}
                        >
                          <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="flex h-auto w-full items-start justify-start gap-2.5 rounded-none px-3 py-2 text-left text-[11px] font-normal whitespace-normal transition-colors hover:bg-raised/60"
                            onClick={() =>
                              onOpenProject(dependency.workspaceId)
                            }
                            title={`Open ${dependency.projectName}`}
                          >
                            <Boxes aria-hidden="true"
                              size={12}
                              className="mt-0.5 shrink-0 text-faint"
                            />
                            <span className="min-w-0 flex-1">
                              <span className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5">
                                <span className="truncate text-[11.5px] font-medium text-foreground">
                                  {dependency.name}
                                </span>
                                <span className="font-mono text-[10.5px] text-info">
                                  {dependency.version}
                                </span>
                                <span className="rounded-[3px] border border-line bg-raised px-1.5 py-px text-[9px] text-muted-foreground">
                                  {dependency.direct
                                    ? "direct"
                                    : "transitive"}
                                </span>
                                {dependency.local ? (
                                  <span className="rounded-[3px] border border-warning/30 bg-warning/10 px-1.5 py-px text-[9px] text-warning">
                                    local
                                  </span>
                                ) : null}
                                {dependency.scope ? (
                                  <span className="rounded-[3px] border border-line bg-raised px-1.5 py-px text-[9px] text-muted-foreground">
                                    {dependency.scope}
                                  </span>
                                ) : null}
                              </span>
                              <span
                                className="mt-0.5 block truncate text-[10px] text-muted-foreground"
                                title={dependency.resolved}
                              >
                                {dependency.projectName} ·{" "}
                                {dependency.source}
                                {dependency.resolved
                                  ? ` · ${dependency.resolved}`
                                  : ""}
                              </span>
                            </span>
                          </Button>
                        </li>
                      ))}
                  </ul>
                  <LimitNote
                    shown={Math.min(filteredResolved.length, RESULT_LIMIT)}
                    total={filteredResolved.length}
                  />
                </>
              )}
            </Panel>
          ) : null}

          {showPorts &&
          (category === "ports" || filteredPorts.length > 0) ? (
            <Panel
              title="Listening ports"
              meta={resultMeta(
                filteredPorts.length,
                index.ports.length,
                narrowed
              )}
              flush
            >
              {filteredPorts.length === 0 ? (
                <EmptyState
                  icon={Globe}
                  title="No listening ports match"
                  description={
                    index.portsError
                      ? index.portsError
                      : "Try a port number, address, process name, PID, project, or script."
                  }
                />
              ) : (
                <>
                  <ul className="divide-y divide-line">
                    {filteredPorts.slice(0, RESULT_LIMIT).map((port, itemIndex) => {
                      const workspaceId = port.workspaceId;
                      return (
                        <li
                          key={`${port.address}:${port.port}:${port.pid ?? "none"}:${itemIndex}`}
                          className="flex items-center gap-2.5 px-3 py-2"
                        >
                          <Globe aria-hidden="true"
                            size={12}
                            className="shrink-0 text-faint"
                          />
                          <span className="min-w-0 flex-1">
                            <span className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5">
                              <span className="font-mono text-[11px] text-info">
                                {formatEndpoint(port)}
                              </span>
                              {port.process ? (
                                <span className="text-[11.5px] font-medium text-foreground">
                                  {port.process}
                                </span>
                              ) : (
                                <span className="text-[11px] text-muted-foreground">
                                  unknown process
                                </span>
                              )}
                              {port.pid !== undefined ? (
                                <span className="font-mono text-[10px] text-muted-foreground">
                                  PID {port.pid}
                                </span>
                              ) : null}
                            </span>
                            <span className="mt-0.5 block truncate text-[10px] text-muted-foreground">
                              {workspaceId
                                ? `${port.projectName ?? workspaceId}${
                                    port.script
                                      ? ` · ${port.script}`
                                      : ""
                                  }`
                                : "Unattributed listener (no exact managed-service PID match)"}
                            </span>
                          </span>
                          {workspaceId ? (
                            <Button
                              type="button"
                              variant="outline"
                              size="xs"
                              className="shrink-0 rounded-[3px] px-2 py-1 text-[10px] font-normal text-muted-foreground hover:bg-raised hover:text-foreground"
                              onClick={() => onOpenProject(workspaceId)}
                            >
                              Open project
                            </Button>
                          ) : null}
                        </li>
                      );
                    })}
                  </ul>
                  <LimitNote
                    shown={Math.min(filteredPorts.length, RESULT_LIMIT)}
                    total={filteredPorts.length}
                  />
                </>
              )}
            </Panel>
          ) : null}

          {showActions &&
          (category === "actions" || filteredActions.length > 0) ? (
            <Panel
              title="Actions"
              meta={resultMeta(
                filteredActions.length,
                searchableActions.length,
                narrowed
              )}
              flush
            >
              {filteredActions.length === 0 ? (
                <EmptyState
                  icon={Command}
                  title="No actions match"
                  description="Try a view name, command label, or keyword such as theme, refresh, or settings."
                />
              ) : (
                <>
                  <ul className="divide-y divide-line">
                    {filteredActions
                      .slice(0, RESULT_LIMIT)
                      .map((action) => (
                        <li key={action.id}>
                          <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="flex h-auto w-full items-center justify-start gap-2.5 rounded-none px-3 py-2 text-left text-[11px] font-normal whitespace-normal transition-colors hover:bg-raised/60"
                            onClick={action.run}
                          >
                            <Command aria-hidden="true"
                              size={12}
                              className="shrink-0 text-faint"
                            />
                            <span className="min-w-0 flex-1">
                              <span className="block truncate text-[11.5px] font-medium text-foreground">
                                {action.label}
                              </span>
                              {action.detail ? (
                                <span className="mt-0.5 block truncate text-[10px] text-muted-foreground">
                                  {action.detail}
                                </span>
                              ) : null}
                            </span>
                            <span className="shrink-0 text-[9.5px] text-faint">
                              Run
                            </span>
                          </Button>
                        </li>
                      ))}
                  </ul>
                  <LimitNote
                    shown={Math.min(filteredActions.length, RESULT_LIMIT)}
                    total={filteredActions.length}
                  />
                </>
              )}
            </Panel>
          ) : null}
        </div>
      )}
    </div>
  );
}
