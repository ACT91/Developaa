import {
  ArrowLeft,
  Check,
  Clock3,
  Copy,
  FileCode2,
  GitBranch,
  ShieldCheck,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";

import { EmptyState } from "../components/EmptyState";
import { ErrorState } from "../components/ErrorState";
import { IssuesTable } from "../components/IssuesTable";
import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { StatStrip } from "../components/StatStrip";
import {
  healthTone,
  languageColor,
  relativeTime,
  shortPath,
} from "../lib/format";
import type {
  PriorityIssue,
  ProjectSnapshot,
  Severity,
  View,
} from "../lib/types";
import { useDevelopaa } from "../state/DevelopaaProvider";

interface ProjectViewProps {
  projectId: string;
  query: string;
  onBack: () => void;
  onNavigate: (view: View) => void;
}

type Tab = "overview" | "diagnostics" | "git";
type SeverityFilter = "all" | Severity;

const SEVERITIES: { value: SeverityFilter; label: string }[] = [
  { value: "all", label: "All" },
  { value: "error", label: "Errors" },
  { value: "warning", label: "Warnings" },
  { value: "information", label: "Info" },
  { value: "hint", label: "Hints" },
];

export function ProjectView({
  projectId,
  query,
  onBack,
  onNavigate,
}: ProjectViewProps) {
  const { api, revision, refresh } = useDevelopaa();
  const [snapshot, setSnapshot] = useState<ProjectSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [tab, setTab] = useState<Tab>("overview");
  const [severity, setSeverity] = useState<SeverityFilter>("all");
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    setTab("overview");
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
        <button type="button" className="back-link" onClick={onBack}>
          <ArrowLeft size={12} />
          Projects
        </button>
        <ErrorState message={error} onRetry={refresh} />
      </div>
    );
  }

  if (!snapshot) {
    return null;
  }

  const { project, analysis, git, activity } = snapshot;
  const tone = healthTone(analysis.healthScore);
  const changes = git
    ? git.staged + git.modified + git.untracked + git.deleted + git.renamed
    : 0;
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

  return (
    <div className="page project-page">
      <button type="button" className="back-link" onClick={onBack}>
        <ArrowLeft size={12} />
        Projects
      </button>

      <header className="project-head">
        <div className="project-head-main">
          <div className="project-title-row">
            <h1>{project.name}</h1>
            <span className="tag">
              <span
                className="language-dot"
                style={{ background: languageColor(project.language) }}
              />
              {project.language}
            </span>
            {project.framework ? (
              <span className="tag">{project.framework}</span>
            ) : null}
          </div>

          <div className="project-path-row">
            <FileCode2 size={12} />
            <code title={project.rootPath}>{project.rootPath}</code>
            <button
              type="button"
              className="copy-button"
              onClick={() => void copyPath()}
              aria-label="Copy project path"
              title="Copy project path"
            >
              {copied ? <Check size={11} /> : <Copy size={11} />}
            </button>
          </div>

          <div className="project-meta-row">
            <span>
              <span className="status-dot live" />
              {project.ide.name}
            </span>
            <span>
              <Clock3 size={11} />
              Seen {relativeTime(project.lastSeenAt)}
            </span>
            {project.packageManager ? (
              <span>{project.packageManager}</span>
            ) : null}
          </div>
        </div>

        <div className="project-head-stats">
          <div className="head-stat">
            <span>Health</span>
            <strong className={`tone-${tone}`}>{analysis.healthScore}</strong>
          </div>
          <div className="head-stat">
            <span>Errors</span>
            <strong className={analysis.errors > 0 ? "text-error" : ""}>
              {analysis.errors}
            </strong>
          </div>
          <div className="head-stat">
            <span>Warnings</span>
            <strong className={analysis.warnings > 0 ? "text-warning" : ""}>
              {analysis.warnings}
            </strong>
          </div>
        </div>
      </header>

      <div className="tabs" role="tablist" aria-label="Project views">
        <button
          type="button"
          role="tab"
          aria-selected={tab === "overview"}
          className={`tab${tab === "overview" ? " active" : ""}`}
          onClick={() => setTab("overview")}
        >
          Overview
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "diagnostics"}
          className={`tab${tab === "diagnostics" ? " active" : ""}`}
          onClick={() => setTab("diagnostics")}
        >
          Diagnostics
          <span className="tab-count">{analysis.totalDiagnostics}</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "git"}
          className={`tab${tab === "git" ? " active" : ""}`}
          onClick={() => setTab("git")}
        >
          Git state
          <span className="tab-count">{changes}</span>
        </button>
      </div>

      {tab === "overview" ? (
        <div className="tab-body">
          <StatStrip
            items={[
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
                hint: `${analysis.totalDiagnostics} findings`,
              },
              {
                label: "Working tree",
                value: git?.isRepository ? changes : "—",
                hint: git?.branch ?? "no repository",
              },
            ]}
          />

          <div className="detail-grid">
            <Panel
              title="Files needing attention"
              meta={`${analysis.topFiles.length}`}
              flush
            >
              {analysis.topFiles.length === 0 ? (
                <div className="table-empty">No file-level findings.</div>
              ) : (
                <div className="table-wrap">
                  <table className="data-table rank-table">
                    <thead>
                      <tr>
                        <th scope="col">File</th>
                        <th scope="col" className="num">
                          Findings
                        </th>
                        <th scope="col" className="rank-bar-col" />
                      </tr>
                    </thead>
                    <tbody>
                      {analysis.topFiles.map((file) => (
                        <tr key={file.file}>
                          <td>
                            <span className="path-cell" title={file.file}>
                              {shortPath(file.file, 4)}
                            </span>
                          </td>
                          <td className="num">{file.count}</td>
                          <td className="rank-bar-col">
                            <span className="rank-bar">
                              <span
                                style={{
                                  width: `${(file.count / maxFileCount) * 100}%`,
                                }}
                              />
                            </span>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </Panel>

            <Panel
              title="Recurring rules"
              meta={`${analysis.topRules.length}`}
              flush
            >
              {analysis.topRules.length === 0 ? (
                <div className="table-empty">
                  No repeated rules in this project.
                </div>
              ) : (
                <div className="table-wrap">
                  <table className="data-table rank-table">
                    <thead>
                      <tr>
                        <th scope="col">Rule</th>
                        <th scope="col" className="num">
                          Count
                        </th>
                        <th scope="col" className="rank-bar-col" />
                      </tr>
                    </thead>
                    <tbody>
                      {analysis.topRules.map((rule) => (
                        <tr key={rule.rule}>
                          <td>
                            <code className="rule-code">{rule.rule}</code>
                          </td>
                          <td className="num">{rule.count}</td>
                          <td className="rank-bar-col">
                            <span className="rank-bar">
                              <span
                                style={{
                                  width: `${(rule.count / maxRuleCount) * 100}%`,
                                }}
                              />
                            </span>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </Panel>

            <Panel title="Git state">
              {git?.isRepository ? (
                <>
                  <div className="git-inline">
                    <div>
                      <code>{git.branch ?? "detached HEAD"}</code>
                      <span>{git.upstream ?? "No upstream configured"}</span>
                    </div>
                    <div className="git-sync">
                      <span>↑ {git.ahead}</span>
                      <span>↓ {git.behind}</span>
                    </div>
                  </div>
                  <div className="git-count-grid">
                    <div>
                      <span>Staged</span>
                      <strong>{git.staged}</strong>
                    </div>
                    <div>
                      <span>Modified</span>
                      <strong>{git.modified}</strong>
                    </div>
                    <div>
                      <span>Untracked</span>
                      <strong>{git.untracked}</strong>
                    </div>
                    <div>
                      <span>Deleted</span>
                      <strong>{git.deleted}</strong>
                    </div>
                  </div>
                  {git.changedFiles.length > 0 ? (
                    <div className="changed-list">
                      {git.changedFiles.slice(0, 4).map((file) => (
                        <div className="changed-row" key={file} title={file}>
                          {shortPath(file, 3)}
                        </div>
                      ))}
                      {git.changedFiles.length > 4 ? (
                        <div className="changed-more">
                          +{git.changedFiles.length - 4} more
                        </div>
                      ) : null}
                    </div>
                  ) : null}
                </>
              ) : (
                <p className="panel-note">
                  This folder is not a git repository. Initialize one or open a
                  git-backed workspace.
                </p>
              )}
            </Panel>

            <Panel title="Editor activity">
              {activity?.activeFile ? (
                <div className="editor-current">
                  <span className="editor-dot" />
                  <div>
                    <strong title={activity.activeFile}>
                      {shortPath(activity.activeFile, 4)}
                    </strong>
                    <span>
                      {activity.languageId ?? "unknown language"} ·{" "}
                      {relativeTime(activity.updatedAt)}
                    </span>
                  </div>
                </div>
              ) : (
                <p className="panel-note">
                  No active editor has been reported yet. Open a file in the
                  connected IDE.
                </p>
              )}
              <div className="definition-list">
                <div>
                  <span>IDE</span>
                  <strong>
                    {project.ide.name} {project.ide.version}
                  </strong>
                </div>
                <div>
                  <span>Registered</span>
                  <strong>{relativeTime(project.registeredAt)}</strong>
                </div>
                <div>
                  <span>Last analysis</span>
                  <strong>{relativeTime(snapshot.updatedAt)}</strong>
                </div>
              </div>
            </Panel>
          </div>

          <div className="score-note">
            <div>
              <strong>Health score</strong>
              <span>
                100 − errors×6 − warnings×1.5 − info×0.25 − hints×0.05, clamped
                to 0–100.
              </span>
              <code>
                100 − {analysis.errors}×6 − {analysis.warnings}×1.5 −{" "}
                {analysis.information}×0.25 − {analysis.hints}×0.05 ={" "}
                {analysis.healthScore}
              </code>
            </div>
            <button
              type="button"
              className="link-button"
              onClick={() => onNavigate({ name: "diagnostics" })}
            >
              Open global queue
            </button>
          </div>
        </div>
      ) : null}

      {tab === "diagnostics" ? (
        <div className="tab-body">
          <div className="toolbar">
            <div
              className="filter-tabs"
              role="group"
              aria-label="Filter by severity"
            >
              {SEVERITIES.map((item) => {
                const count =
                  item.value === "all"
                    ? snapshot.diagnostics.length
                    : snapshot.diagnostics.filter(
                        (diagnostic) =>
                          diagnostic.severity === item.value
                      ).length;
                return (
                  <button
                    key={item.value}
                    type="button"
                    className={`filter-tab${
                      severity === item.value ? " active" : ""
                    }`}
                    onClick={() => setSeverity(item.value)}
                  >
                    {item.label}
                    <span>{count}</span>
                  </button>
                );
              })}
            </div>
            <span className="toolbar-meta">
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
        <div className="tab-body">
          {git?.isRepository ? (
            <>
              <div className="git-branch-bar">
                <div>
                  <span className="field-label">Current branch</span>
                  <strong>
                    <GitBranch size={12} />
                    {git.branch ?? "detached HEAD"}
                  </strong>
                  <span className="branch-upstream">
                    {git.upstream ?? "No upstream configured"}
                  </span>
                </div>
                <div className="git-sync-large">
                  <span>
                    Ahead <strong>{git.ahead}</strong>
                  </span>
                  <span>
                    Behind <strong>{git.behind}</strong>
                  </span>
                  <span>
                    Changed <strong>{changes}</strong>
                  </span>
                </div>
              </div>

              <div className="detail-grid">
                <Panel title="Change breakdown">
                  <div className="git-count-grid five">
                    <div>
                      <span>Staged</span>
                      <strong>{git.staged}</strong>
                    </div>
                    <div>
                      <span>Modified</span>
                      <strong>{git.modified}</strong>
                    </div>
                    <div>
                      <span>Untracked</span>
                      <strong>{git.untracked}</strong>
                    </div>
                    <div>
                      <span>Deleted</span>
                      <strong>{git.deleted}</strong>
                    </div>
                    <div>
                      <span>Renamed</span>
                      <strong>{git.renamed}</strong>
                    </div>
                  </div>
                  <p className="panel-note">
                    Collected {relativeTime(git.collectedAt)} from the
                    workspace's git binary.
                  </p>
                </Panel>

                <Panel
                  title="Changed paths"
                  meta={`${git.changedFiles.length}`}
                  flush
                >
                  {git.changedFiles.length === 0 ? (
                    <div className="table-empty">
                      The working tree is clean.
                    </div>
                  ) : (
                    <div className="table-wrap">
                      <table className="data-table">
                        <thead>
                          <tr>
                            <th scope="col">File</th>
                          </tr>
                        </thead>
                        <tbody>
                          {git.changedFiles.map((file) => (
                            <tr key={file}>
                              <td>
                                <span className="path-cell" title={file}>
                                  {file}
                                </span>
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}
                </Panel>
              </div>
            </>
          ) : (
            <Panel>
              <EmptyState
                icon={GitBranch}
                title="Not a git repository"
                description="Developaa reads repository state with your installed git binary. This workspace does not appear to be a repository."
              />
            </Panel>
          )}
        </div>
      ) : null}

      <div className="privacy-line">
        <ShieldCheck size={11} />
        Source contents are never sent by the IDE connector. Only diagnostics,
        git state, file paths, and timestamps are shared with the local core.
      </div>
    </div>
  );
}
