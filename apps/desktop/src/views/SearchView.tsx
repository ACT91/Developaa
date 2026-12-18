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
  X,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import type { PaletteCommand } from "../components/CommandPalette";
import { EmptyState } from "../components/EmptyState";
import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { SeverityBadge } from "../components/SeverityBadge";
import { StatStrip } from "../components/StatStrip";
import { formatTime, relativeTime } from "../lib/format";
import type {
  IndexedPort,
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
            Cross-project search
          </h1>
          <p className="mt-0.5 max-w-3xl text-[11px] leading-relaxed text-muted-foreground">
            Find project metadata, diagnostics, declared and resolved
            dependencies, listening ports, and actions in one place. Source
            files are not indexed.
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
          <button
            type="button"
            className="inline-flex h-7 items-center gap-1.5 rounded-[4px] border border-line bg-surface px-2 text-[10.5px] text-muted-foreground hover:bg-raised hover:text-foreground disabled:opacity-50"
            disabled={loading || !live}
            onClick={loadIndex}
          >
            <RefreshCw
              size={12}
              className={loading ? "animate-spin" : undefined}
            />
            {loading ? "Building index…" : "Refresh index"}
          </button>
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
        <ul
          className="mb-3 space-y-1 rounded-lg border border-warning/25 bg-warning/5 px-3 py-2 text-[10.5px] text-warning"
          aria-label="Index limitations"
        >
          {warnings.map((warning, index) => (
            <li key={`${warning}-${index}`}>{warning}</li>
          ))}
        </ul>
      ) : null}

      {error ? (
        <div
          role="alert"
          className="mb-3 flex flex-wrap items-center gap-2 rounded border border-destructive/30 bg-destructive/5 p-3 text-[11px] text-destructive"
        >
          <span className="min-w-0 flex-1">{error}</span>
          {index ? (
            <span className="text-[10px] text-muted-foreground">
              Showing the last successful index.
            </span>
          ) : null}
        </div>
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
        <label className="command-center flex h-8 min-w-[240px] flex-1 items-center gap-2 rounded-md border border-line bg-surface px-2.5 text-muted-foreground focus-within:border-line-strong">
          <Search size={13} aria-hidden="true" className="shrink-0" />
          <input
            type="search"
            value={query}
            onChange={(event) => onQuery(event.target.value)}
            placeholder="Filter projects, diagnostics, dependencies, ports, and actions…"
            aria-label="Filter cross-project index"
            autoFocus
            className="h-full min-w-0 flex-1 border-0 bg-transparent text-[11px] text-foreground outline-none placeholder:text-faint"
          />
          {query ? (
            <button
              type="button"
              className="command-clear grid size-4 shrink-0 place-items-center rounded-[3px] text-muted-foreground hover:bg-raised hover:text-foreground"
              onClick={() => onQuery("")}
              aria-label="Clear index filter"
            >
              <X size={11} />
            </button>
          ) : (
            <kbd className="shrink-0 rounded-[3px] border border-line bg-raised px-1.5 py-px font-mono text-[9px] text-faint">
              Ctrl K
            </kbd>
          )}
        </label>
      </div>

      <div className="toolbar mb-3 flex min-h-[26px] flex-wrap items-center gap-2">
        <div
          className="filter-tabs inline-flex flex-wrap items-center gap-px rounded-[4px] border border-line bg-raised p-px"
          role="group"
          aria-label="Filter results by category"
        >
          {CATEGORIES.map((item) => (
            <button
              key={item.value}
              type="button"
              aria-pressed={category === item.value}
              className={cn(
                "filter-tab inline-flex h-[23px] items-center gap-1.5 rounded-[2px] px-2.5 text-[11px] whitespace-nowrap text-muted-foreground transition-colors hover:bg-overlay hover:text-foreground",
                category === item.value &&
                  "active bg-primary text-primary-foreground"
              )}
              onClick={() => setCategory(item.value)}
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
            </button>
          ))}
        </div>

        <span className="toolbar-meta ml-auto text-[11px] whitespace-nowrap text-faint">
          {index
            ? `${totalMatches} ${totalMatches === 1 ? "match" : "matches"}`
            : loading
              ? "Building index…"
              : "No index"}
        </span>
      </div>

      {loading && !index ? (
        <Panel>
          <LoadingState label="Building the local cross-project index…" />
        </Panel>
      ) : !index ? (
        <Panel>
          <EmptyState
            icon={Search}
            title="Index unavailable"
            description={
              live
                ? "Use Refresh index to try again."
                : "Cross-project search runs in the desktop application using local project data."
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
              <button
                type="button"
                className="inline-flex h-7 items-center gap-1.5 rounded border border-line bg-raised px-2.5 text-[10.5px] text-foreground hover:bg-overlay disabled:opacity-50"
                onClick={() => void addProject()}
                disabled={!live}
              >
                <FolderPlus size={12} />
                Add project
              </button>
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
                          <button
                            type="button"
                            className="flex w-full items-start gap-2.5 px-3 py-2 text-left transition-colors hover:bg-raised/60"
                            onClick={() => onOpenProject(project.id)}
                          >
                            <FolderTree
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
                                    <GitBranch size={9} />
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
                                {project.rootPath} · health{" "}
                                {project.healthScore} · {project.errors} errors
                                · {project.warnings} warnings · seen{" "}
                                {relativeTime(project.lastSeenAt)}
                              </span>
                            </span>
                          </button>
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
                          <button
                            type="button"
                            className="flex w-full items-start gap-2.5 px-3 py-2 text-left transition-colors hover:bg-raised/60"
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
                          </button>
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
                          <button
                            type="button"
                            className="flex w-full items-start gap-2.5 px-3 py-2 text-left transition-colors hover:bg-raised/60"
                            onClick={() =>
                              onOpenProject(dependency.workspaceId)
                            }
                            title={`Open ${dependency.projectName}`}
                          >
                            <Boxes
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
                          </button>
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
                          <button
                            type="button"
                            className="flex w-full items-start gap-2.5 px-3 py-2 text-left transition-colors hover:bg-raised/60"
                            onClick={() =>
                              onOpenProject(dependency.workspaceId)
                            }
                            title={`Open ${dependency.projectName}`}
                          >
                            <Boxes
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
                          </button>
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
                          <Globe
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
                            <button
                              type="button"
                              className="shrink-0 rounded-[3px] border border-line bg-surface px-2 py-1 text-[10px] text-muted-foreground transition-colors hover:bg-raised hover:text-foreground"
                              onClick={() => onOpenProject(workspaceId)}
                            >
                              Open project
                            </button>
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
                          <button
                            type="button"
                            className="flex w-full items-center gap-2.5 px-3 py-2 text-left transition-colors hover:bg-raised/60"
                            onClick={action.run}
                          >
                            <Command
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
                          </button>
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
