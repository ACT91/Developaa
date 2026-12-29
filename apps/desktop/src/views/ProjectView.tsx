import {
  AlertTriangle,
  Check,
  Clock3,
  Copy,
  ExternalLink,
  Eye,
  FileCode2,
  GitBranch,
  RefreshCw,
  Trash2,
} from "lucide-react";
import { lazy, Suspense, useEffect, useMemo, useState } from "react";

import { useConfirmDialog } from "../components/ConfirmDialogProvider";
import { EmptyState } from "../components/EmptyState";
import { ErrorState } from "../components/ErrorState";
import { IssuesTable } from "../components/IssuesTable";
import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { StatStrip } from "../components/StatStrip";
import { Alert, AlertDescription } from "../components/ui/alert";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Progress } from "../components/ui/progress";
import { Spinner } from "../components/ui/spinner";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../components/ui/tabs";
import { ToggleGroup, ToggleGroupItem } from "../components/ui/toggle-group";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "../components/ui/table";
import {
  healthTone,
  languageColor,
  relativeTime,
  shortPath,
} from "../lib/format";
import {
  coverageLabel,
  coverageSentence,
  projectDiagnosticsEmptyState,
} from "../lib/coverage";
import {
  coverageEditorLabel,
  coverageExtensionVersion,
  coverageNeedsReconnect,
} from "../lib/connector";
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
  PriorityIssue,
  ProjectSnapshot,
  Severity,
} from "../lib/types";
import { openProjectInEditor } from "../lib/editor";
import { cn } from "../lib/utils";
import { useDevelopaa } from "../state/DevelopaaProvider";
import { useWorkspaceTools } from "../state/WorkspaceToolsProvider";
import { ProjectDependenciesTab } from "./project/ProjectDependenciesTab";
import { ProjectSecurityTab } from "./project/ProjectSecurityTab";
import { ProjectServicesTab } from "./project/ProjectServicesTab";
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

function emptyFindingsCopy(hasData: boolean): string {
  return hasData
    ? "No file-level findings."
    : "No diagnostics collected yet.";
}

const tabTriggerClass =
  "tab -mb-px h-8 flex-none rounded-none border-0 border-b-2 border-transparent bg-transparent px-3 py-0 text-[11.5px] font-medium text-muted-foreground shadow-none transition-colors after:hidden hover:bg-transparent hover:text-foreground data-[state=active]:border-primary data-[state=active]:bg-transparent data-[state=active]:text-foreground data-[state=active]:shadow-none";

export function ProjectView({ projectId, query, onRemoved }: ProjectViewProps) {
  const { api, revision, refresh, removeProject } = useDevelopaa();
  const { environments, loadEnvironment } = useWorkspaceTools();
  const { confirm } = useConfirmDialog();
  const [snapshot, setSnapshot] = useState<ProjectSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [tab, setTab] = useState<Tab>("overview");
  const [severity, setSeverity] = useState<SeverityFilter>("all");
  const [copied, setCopied] = useState(false);
  const [preview, setPreview] = useState<{
    path: string;
    mode: "diff" | "source";
  } | null>(null);
  const [reconnecting, setReconnecting] = useState(false);
  const [reconnectNotice, setReconnectNotice] = useState<string | null>(null);
  const [reconnectError, setReconnectError] = useState<string | null>(null);

  useEffect(() => {
    setTab("overview");
    setPreview(null);
    setActionError(null);
    setReconnectNotice(null);
    setReconnectError(null);
    setReconnecting(false);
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
    void loadEnvironment(projectId, true);
  }, [loadEnvironment, projectId, revision]);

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

  const { project, analysis, git, activity, diagnosticCoverage } = snapshot;
  const connectorEditor = coverageEditorLabel(project, diagnosticCoverage);
  const connectorExtensionVersion = coverageExtensionVersion(
    project,
    diagnosticCoverage
  );
  const staleDiagnostics = coverageNeedsReconnect(diagnosticCoverage);
  const healthScore = analysis.healthScore;
  const tone =
    healthScore !== undefined ? healthTone(healthScore) : undefined;
  const stripTone =
    tone === undefined
      ? "default"
      : tone === "good"
        ? "success"
        : tone === "fair"
          ? "warning"
          : "error";
  const diagnosticsHaveData =
    diagnosticCoverage.state !== "not_collected";
  const diagnosticsEmpty = projectDiagnosticsEmptyState(diagnosticCoverage);
  const hasDiagnosticFilters = Boolean(query.trim()) || severity !== "all";
  const changes = git
    ? git.staged + git.modified + git.untracked + git.deleted + git.renamed
    : 0;
  const changedFiles = git ? changedFileDetails(git) : [];
  const environmentEntry = environments[projectId];
  const environment = environmentEntry?.data ?? null;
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

  const openLocationInEditor = (path: string, line?: number, column?: number) => {
    if (!api) {
      return;
    }
    void openProjectInEditor({
      api,
      projectId: project.id,
      rootPath: project.rootPath,
      path,
      line,
      column,
    });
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

  const reconnectEditor = async () => {
    if (!api) {
      setReconnectError(
        "Reconnecting an editor requires the desktop application."
      );
      return;
    }
    setReconnecting(true);
    setReconnectError(null);
    setReconnectNotice(null);
    try {
      const result = await api.reconnectConnector(
        project.id,
        undefined,
        project.ide.name || undefined
      );
      setReconnectNotice(result.message);
    } catch (caught) {
      setReconnectError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setReconnecting(false);
    }
  };

  const remove = async () => {
    if (!api) {
      return;
    }
    const confirmed = await confirm({
      title: `Remove ${project.name}?`,
      description:
        "Project files are not deleted. Managed processes started from this project will be stopped.",
      confirmLabel: "Remove project",
      destructive: true,
    });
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
            <Button
              variant="ghost"
              size="icon-sm"
              onClick={() => void copyPath()}
              aria-label="Copy project path"
              title="Copy project path"
            >
              {copied ? <Check size={11} /> : <Copy size={11} />}
            </Button>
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
              {refreshing ? (
                <Spinner className="size-[11px]" />
              ) : (
                <RefreshCw size={11} />
              )}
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
          <Alert variant="warning" className="mt-3">
            <AlertTriangle size={13} className="shrink-0" />
            <AlertDescription>
              <strong className="font-medium">Project folder unavailable.</strong>{" "}
              Developaa cannot currently reach this path. Reconnect or restore the folder at{" "}
              <code className="font-mono text-[10px]">{project.rootPath}</code>, then reopen this workspace.
              Stored metadata remains visible, but refresh, environment, dependency, source, and service actions need the folder.
              You can still remove the workspace.
            </AlertDescription>
          </Alert>
        ) : null}
        {actionError ? (
          <Alert variant="destructive" className="mt-3">
            <AlertDescription>{actionError}</AlertDescription>
          </Alert>
        ) : null}
      </header>

      <Tabs
        value={tab}
        onValueChange={(value) => setTab(value as Tab)}
        className="gap-0"
      >
        <TabsList
          variant="line"
          aria-label="Project views"
          className="tabs mb-3 h-auto w-full justify-start gap-px rounded-none border-b border-line bg-transparent p-0 group-data-[orientation=horizontal]/tabs:h-auto"
        >
          <TabsTrigger value="environment" className={tabTriggerClass}>
            Environment
          </TabsTrigger>
          <TabsTrigger value="dependencies" className={tabTriggerClass}>
            Dependencies
          </TabsTrigger>
          <TabsTrigger value="services" className={tabTriggerClass}>
            Services
          </TabsTrigger>
          <TabsTrigger value="security" className={tabTriggerClass}>
            Security
          </TabsTrigger>
          <TabsTrigger value="overview" className={tabTriggerClass}>
            Overview
          </TabsTrigger>
          <TabsTrigger value="diagnostics" className={tabTriggerClass}>
            Diagnostics
            <Badge
              variant="secondary"
              className="tab-count h-auto rounded-[3px] bg-overlay px-1 py-0 text-[9px] font-normal text-muted-foreground tabular-nums"
            >
              {diagnosticsHaveData ? analysis.totalDiagnostics : "—"}
            </Badge>
          </TabsTrigger>
          <TabsTrigger value="git" className={tabTriggerClass}>
            Git state
            <Badge
              variant="secondary"
              className="tab-count h-auto rounded-[3px] bg-overlay px-1 py-0 text-[9px] font-normal text-muted-foreground tabular-nums"
            >
              {changes}
            </Badge>
          </TabsTrigger>
        </TabsList>

      {preview ? (
        <div className="mb-3">
          <Suspense
            fallback={
              <div className="flex h-[360px] items-center justify-center rounded-lg border border-line bg-surface">
                <LoadingState label="Loading local preview…" />
              </div>
            }
          >
            <SourcePreview
              projectId={project.id}
              rootPath={project.rootPath}
              path={preview.path}
              changedFile={
                changedFiles.find((file) => file.path === preview.path) ?? null
              }
              initialMode={preview.mode}
              onClose={() => setPreview(null)}
            />
          </Suspense>
        </div>
      ) : null}

      <TabsContent value="overview" className="tab-body flex flex-col gap-3">
          <StatStrip
            items={[
              {
                label: "Health",
                value: healthScore !== undefined ? healthScore : "Not scored",
                tone: stripTone,
                meter: healthScore,
                detail: coverageLabel(diagnosticCoverage),
              },
              {
                label: "Errors",
                value: diagnosticsHaveData ? analysis.errors : "—",
                tone: analysis.errors > 0 ? "error" : "default",
                detail: diagnosticsHaveData ? undefined : "No diagnostics",
              },
              {
                label: "Warnings",
                value: diagnosticsHaveData ? analysis.warnings : "—",
                tone: analysis.warnings > 0 ? "warning" : "default",
              },
              {
                label: "Affected files",
                value: diagnosticsHaveData ? analysis.affectedFiles : "—",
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
                  {emptyFindingsCopy(diagnosticsHaveData)}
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
                            <Progress
                              value={(file.count / maxFileCount) * 100}
                              className="rank-bar h-[3px] rounded-full bg-line-strong/60"
                            />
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
                  {diagnosticsHaveData
                    ? "No repeated rules in this project."
                    : "No diagnostics collected yet."}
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
                            <Progress
                              value={(rule.count / maxRuleCount) * 100}
                              className="rank-bar h-[3px] rounded-full bg-line-strong/60"
                            />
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
                        <div
                          key={file.path}
                          className="changed-row flex items-center gap-0.5"
                          title={changedFileTitle(file)}
                        >
                          <Button
                            variant="ghost"
                            size="sm"
                            className="h-6 min-w-0 flex-1 justify-start gap-1.5 rounded-[3px] px-1.5 text-left font-mono text-[10px] font-normal text-muted-foreground"
                            title={`Open diff for ${file.path}`}
                            onClick={() =>
                              setPreview({ path: file.path, mode: "diff" })
                            }
                          >
                            <FileCode2
                              size={11}
                              className="shrink-0 text-faint"
                            />
                            <span className="min-w-0 flex-1 truncate">
                              {shortPath(file.path, 3)}
                            </span>
                            <Eye size={11} className="shrink-0 text-faint" />
                          </Button>
                          <Button
                            type="button"
                            variant="ghost"
                            size="icon-xs"
                            className="size-6 shrink-0 text-faint hover:text-foreground"
                            onClick={() => openLocationInEditor(file.path)}
                            aria-label={`Open ${file.path} in editor`}
                            title="Open in editor"
                          >
                            <ExternalLink size={11} />
                          </Button>
                        </div>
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
                    onClick={() =>
                      setPreview({ path: activity.activeFile!, mode: "source" })
                    }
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
                  <span className="shrink-0 text-faint">Connected editor</span>
                  <strong
                    className="truncate text-right font-medium"
                    title={`${project.ide.name} ${project.ide.version}`}
                  >
                    {diagnosticsHaveData
                      ? connectorEditor
                      : "Not reported"}
                  </strong>
                </div>
                <div className="flex items-center justify-between gap-3 py-1.5">
                  <span className="text-faint">Extension version</span>
                  <strong
                    className="truncate text-right font-medium"
                    title={
                      connectorExtensionVersion
                        ? `Extension version reported by ${connectorEditor}`
                        : undefined
                    }
                  >
                    {connectorExtensionVersion
                      ? `v${connectorExtensionVersion}`
                      : "Not reported"}
                  </strong>
                </div>
                <div className="flex items-center justify-between gap-3 py-1.5">
                  <span className="shrink-0 text-faint">Workspace</span>
                  <strong
                    className="min-w-0 truncate text-right font-mono text-[9.5px] font-medium"
                    title={project.rootPath}
                  >
                    {project.rootPath}
                  </strong>
                </div>
                <div className="flex items-center justify-between gap-3 py-1.5">
                  <span className="shrink-0 text-faint">
                    Diagnostic coverage
                  </span>
                  <strong
                    className="truncate text-right font-medium"
                    title={coverageSentence(diagnosticCoverage)}
                  >
                    {coverageLabel(diagnosticCoverage)}
                    {connectorEditor ? ` · ${connectorEditor}` : ""}
                  </strong>
                </div>
                <div className="flex items-center justify-between gap-3 py-1.5">
                  <span className="shrink-0 text-faint">
                    Last diagnostic publication
                  </span>
                  <strong className="text-right font-medium">
                    {diagnosticCoverage.lastPublishedAt
                      ? relativeTime(diagnosticCoverage.lastPublishedAt)
                      : "never"}
                  </strong>
                </div>
                <div className="flex items-center justify-between gap-3 py-1.5">
                  <span className="text-faint">Last analysis</span>
                  <strong className="font-medium">
                    {relativeTime(snapshot.updatedAt)}
                  </strong>
                </div>
              </div>
              {staleDiagnostics ? (
                <div className="mt-2 flex flex-wrap items-center justify-between gap-2 rounded border border-warning/30 bg-warning/5 px-2 py-2">
                  <span className="text-[10px] leading-relaxed text-warning">
                    Stored diagnostics are stale. Reconnect an editor and reopen
                    this workspace to publish current diagnostics.
                  </span>
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    onClick={() => void reconnectEditor()}
                    disabled={reconnecting}
                  >
                    {reconnecting ? (
                      <Spinner className="size-3" />
                    ) : (
                      <RefreshCw size={11} />
                    )}
                    {reconnecting ? "Reconnecting..." : "Reconnect editor"}
                  </Button>
                </div>
              ) : null}
              {reconnectError ? (
                <p className="mt-2 text-[10px] leading-relaxed text-destructive">
                  {reconnectError}
                </p>
              ) : null}
              {reconnectNotice ? (
                <p className="mt-2 text-[10px] leading-relaxed text-success">
                  {reconnectNotice}
                </p>
              ) : null}
            </Panel>
          </div>
        </TabsContent>

      <TabsContent value="environment" className="tab-body flex flex-col gap-3">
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
          <Panel title="Project tasks" meta={`${environment?.tasks.length ?? 0} runnable`} flush>
            {environment?.tasks.length ? (
              <div className="divide-y divide-line">
                {environment.tasks.map((task) => (
                  <div key={task.id} className="flex items-center gap-3 px-3 py-2 text-[11px]">
                    <span className="w-32 shrink-0 truncate font-medium" title={task.label}>{task.label}</span>
                    <span className="shrink-0 rounded-[3px] border border-line bg-raised px-1.5 py-px font-mono text-[9px] text-muted-foreground">{task.source}</span>
                    <code className="min-w-0 flex-1 truncate font-mono text-muted-foreground" title={task.command}>{task.command}</code>
                  </div>
                ))}
              </div>
            ) : (
              <div className="px-3 py-4 text-[11px] text-muted-foreground">
                {environmentEntry?.loading
                  ? "Reading project manifests…"
                  : "No runnable tasks detected in package.json, Cargo.toml, go.mod, Makefile, or composer.json."}
              </div>
            )}
          </Panel>
          <Panel title="Project manifests" meta={`${environment?.manifests.length ?? 0}`} flush>
            <div className="flex flex-wrap gap-1.5 p-3">{(environment?.manifests ?? []).map((manifest) => <code key={manifest} className="rounded border border-line bg-raised px-2 py-1 text-[10px]">{manifest}</code>)}</div>
          </Panel>
        </TabsContent>

      <TabsContent value="dependencies">
        <ProjectDependenciesTab projectId={project.id} query={query} />
      </TabsContent>

      <TabsContent value="services">
        <ProjectServicesTab projectId={project.id} />
      </TabsContent>

      <TabsContent value="security">
        <ProjectSecurityTab projectId={project.id} />
      </TabsContent>

      <TabsContent value="diagnostics" className="tab-body flex flex-col gap-3">
          <div className="toolbar flex min-h-[26px] flex-wrap items-center gap-2">
            <ToggleGroup
              type="single"
              value={severity}
              onValueChange={(value) => {
                if (value) setSeverity(value as SeverityFilter);
              }}
              aria-label="Filter by severity"
              className="filter-tabs inline-flex items-center gap-px rounded-[4px] border border-line bg-raised p-px"
            >
              {SEVERITIES.map((item) => {
                const count =
                  item.value === "all"
                    ? snapshot.diagnostics.length
                    : snapshot.diagnostics.filter(
                        (diagnostic) => diagnostic.severity === item.value
                      ).length;
                return (
                  <ToggleGroupItem
                    key={item.value}
                    value={item.value}
                    className="filter-tab h-6 gap-1.5 rounded-[2px] px-2.5 text-[11px] whitespace-nowrap text-muted-foreground hover:bg-overlay hover:text-foreground data-[state=on]:bg-primary data-[state=on]:text-primary-foreground"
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
                  </ToggleGroupItem>
                );
              })}
            </ToggleGroup>
            <span className="toolbar-meta ml-auto text-[11px] whitespace-nowrap text-faint">
              {query ? `Filtered by “${query}” · ` : ""}
              {coverageLabel(diagnosticCoverage)} · {issues.length} shown
            </span>
          </div>

          {issues.length === 0 ? (
            <Panel>
              <EmptyState
                icon={FileCode2}
                title={
                  hasDiagnosticFilters
                    ? "No diagnostics match these filters"
                    : diagnosticsEmpty.title
                }
                description={
                  hasDiagnosticFilters
                    ? "Try a different severity or clear the global search."
                    : diagnosticsEmpty.description
                }
              />
            </Panel>
          ) : (
            <Panel flush>
              <IssuesTable
                issues={issues}
                showProject={false}
                emptyTitle={diagnosticsEmpty.title}
                emptyDescription={diagnosticsEmpty.description}
                onOpenInEditor={(issue) =>
                  openLocationInEditor(
                    issue.diagnostic.file,
                    issue.diagnostic.line,
                    issue.diagnostic.column
                  )
                }
              />
            </Panel>
          )}
        </TabsContent>

      <TabsContent value="git" className="tab-body flex flex-col gap-3">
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
                    Inspection only: Developaa shows diffs and never stages,
                    commits, switches branches, or pushes. Make Git changes in
                    your IDE or terminal.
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
                            <TableHead
                              scope="col"
                              className="w-[64px] text-right"
                            >
                              Editor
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
                              onClick={() =>
                                setPreview({ path: file.path, mode: "diff" })
                              }
                              onKeyDown={(event) => {
                                if (
                                  event.key === "Enter" ||
                                  event.key === " "
                                ) {
                                  event.preventDefault();
                                  setPreview({ path: file.path, mode: "diff" });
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
                                  Diff
                                </span>
                              </TableCell>
                              <TableCell className="text-right">
                                <Button
                                  type="button"
                                  variant="ghost"
                                  size="icon-xs"
                                  className="size-6 text-faint hover:text-foreground"
                                  aria-label={`Open ${file.path} in editor`}
                                  title="Open in editor"
                                  onClick={(event) => {
                                    event.stopPropagation();
                                    openLocationInEditor(file.path);
                                  }}
                                  onKeyDown={(event) => event.stopPropagation()}
                                >
                                  <ExternalLink size={11} />
                                </Button>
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
                  {refreshing ? (
                    <Spinner className="size-[11px]" />
                  ) : (
                    <RefreshCw size={11} />
                  )}
                  Collect now
                </Button>
              </div>
            </Panel>
          )}
        </TabsContent>
      </Tabs>
    </div>
  );
}
