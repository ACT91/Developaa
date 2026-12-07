import {
  AlertCircle,
  AlertTriangle,
  ArrowLeft,
  Check,
  Clock3,
  Copy,
  FileCode2,
  Files,
  Gauge,
  GitBranch,
  GitCommitHorizontal,
  SlidersHorizontal,
  Zap,
} from "lucide-react";
import { useEffect, useMemo, useState, type CSSProperties } from "react";

import { EmptyState } from "../components/EmptyState";
import { ErrorState } from "../components/ErrorState";
import { HealthRing } from "../components/HealthRing";
import { IssuesTable } from "../components/IssuesTable";
import { LoadingState } from "../components/LoadingState";
import { SeverityBadge } from "../components/SeverityBadge";
import {
  healthTone,
  initials,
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
      .filter((diagnostic) => severity === "all" || diagnostic.severity === severity)
      .filter(
        (diagnostic) =>
          !normalized ||
          [diagnostic.message, diagnostic.file, diagnostic.code, diagnostic.source]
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
        <button type="button" className="back-button" onClick={onBack}>
          <ArrowLeft size={15} />
          Back to projects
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
      <button type="button" className="back-button" onClick={onBack}>
        <ArrowLeft size={15} />
        All projects
      </button>

      <header className="project-hero">
        <div className="project-hero-left">
          <div
            className="project-monogram large"
            style={
              {
                "--lang-color": languageColor(project.language),
              } as CSSProperties
            }
          >
            {initials(project.name)}
          </div>
          <div className="project-hero-copy">
            <div className="project-title-line">
              <h1>{project.name}</h1>
              <span className="language-pill">
                <span
                  className="language-dot"
                  style={{ background: languageColor(project.language) }}
                />
                {project.language}
              </span>
              {project.framework ? (
                <span className="framework-pill">{project.framework}</span>
              ) : null}
            </div>
            <div className="project-path-line">
              <FileCode2 size={14} />
              <span title={project.rootPath}>{project.rootPath}</span>
              <button
                type="button"
                className="copy-button"
                onClick={() => void copyPath()}
                aria-label="Copy project path"
                title="Copy project path"
              >
                {copied ? <Check size={13} /> : <Copy size={13} />}
              </button>
            </div>
            <div className="project-meta-line">
              <span>
                <span className="status-dot live" />
                Connected via {project.ide.name}
              </span>
              <span>
                <Clock3 size={13} />
                Active {relativeTime(project.lastSeenAt)}
              </span>
              {project.packageManager ? (
                <span>
                  <GitCommitHorizontal size={13} />
                  {project.packageManager}
                </span>
              ) : null}
            </div>
          </div>
        </div>

        <div className="project-hero-right">
          <HealthRing
            score={analysis.healthScore}
            size={118}
            stroke={7}
            label="health"
          />
          <div className="project-health-copy">
            <span className={`health-label health-${tone}`}>
              {tone === "good"
                ? "Healthy"
                : tone === "fair"
                  ? "Needs attention"
                  : "At risk"}
            </span>
            <span className="muted small">
              {analysis.errors + analysis.warnings} issues need triage
            </span>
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
          <span>{analysis.totalDiagnostics}</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "git"}
          className={`tab${tab === "git" ? " active" : ""}`}
          onClick={() => setTab("git")}
        >
          Git state
          <span>{changes}</span>
        </button>
      </div>

      {tab === "overview" ? (
        <div className="project-stack">
          <section className="mini-stat-grid">
            <div className="mini-stat">
              <span className="mini-stat-icon error">
                <AlertCircle size={16} />
              </span>
              <span>Errors</span>
              <strong>{analysis.errors}</strong>
              <small>Blocking diagnostics</small>
            </div>
            <div className="mini-stat">
              <span className="mini-stat-icon warning">
                <AlertTriangle size={16} />
              </span>
              <span>Warnings</span>
              <strong>{analysis.warnings}</strong>
              <small>Potential problems</small>
            </div>
            <div className="mini-stat">
              <span className="mini-stat-icon accent">
                <Files size={16} />
              </span>
              <span>Affected files</span>
              <strong>{analysis.affectedFiles}</strong>
              <small>{analysis.totalDiagnostics} total findings</small>
            </div>
            <div className="mini-stat">
              <span className="mini-stat-icon neutral">
                <GitBranch size={16} />
              </span>
              <span>Working tree</span>
              <strong>{changes}</strong>
              <small>{git?.branch ?? "No repository"}</small>
            </div>
          </section>

          <div className="project-detail-grid">
            <section className="panel">
              <div className="panel-head">
                <div>
                  <span className="panel-kicker">Concentration</span>
                  <h2>Files needing attention</h2>
                </div>
                <Files size={16} className="panel-icon" />
              </div>
              {analysis.topFiles.length === 0 ? (
                <p className="muted small">No files currently have findings.</p>
              ) : (
                <div className="rank-list">
                  {analysis.topFiles.map((file) => (
                    <div className="rank-row" key={file.file}>
                      <div className="rank-copy">
                        <span title={file.file}>{shortPath(file.file, 4)}</span>
                        <strong>{file.count}</strong>
                      </div>
                      <div className="rank-track">
                        <span style={{ width: `${(file.count / maxFileCount) * 100}%` }} />
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </section>

            <section className="panel">
              <div className="panel-head">
                <div>
                  <span className="panel-kicker">Rules</span>
                  <h2>Recurring findings</h2>
                </div>
                <Zap size={16} className="panel-icon" />
              </div>
              {analysis.topRules.length === 0 ? (
                <p className="muted small">No repeated rules in this project.</p>
              ) : (
                <div className="rule-list">
                  {analysis.topRules.map((rule) => (
                    <div className="rule-row" key={rule.rule}>
                      <code>{rule.rule}</code>
                      <div className="rule-meter">
                        <span
                          style={{ width: `${(rule.count / maxRuleCount) * 100}%` }}
                        />
                      </div>
                      <strong>{rule.count}</strong>
                    </div>
                  ))}
                </div>
              )}
            </section>

            <section className="panel">
              <div className="panel-head">
                <div>
                  <span className="panel-kicker">Repository</span>
                  <h2>Git state</h2>
                </div>
                <GitBranch size={16} className="panel-icon" />
              </div>
              {git?.isRepository ? (
                <>
                  <div className="git-inline-head">
                    <div>
                      <code>{git.branch ?? "detached HEAD"}</code>
                      <span>{git.upstream ?? "No upstream"}</span>
                    </div>
                    <span className="git-sync-mini">
                      ↑{git.ahead} ↓{git.behind}
                    </span>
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
                  <div className="changed-file-list">
                    {git.changedFiles.slice(0, 5).map((file) => (
                      <span key={file} title={file}>
                        <GitCommitHorizontal size={12} />
                        {shortPath(file, 3)}
                      </span>
                    ))}
                    {git.changedFiles.length > 5 ? (
                      <span className="muted">
                        +{git.changedFiles.length - 5} more
                      </span>
                    ) : null}
                  </div>
                </>
              ) : (
                <p className="muted small">
                  This folder is not a git repository. Initialize one or open a
                  git-backed workspace.
                </p>
              )}
            </section>

            <section className="panel">
              <div className="panel-head">
                <div>
                  <span className="panel-kicker">Context</span>
                  <h2>Editor activity</h2>
                </div>
                <Clock3 size={16} className="panel-icon" />
              </div>
              {activity?.activeFile ? (
                <div className="activity-card">
                  <span className="active-dot" />
                  <div>
                    <strong>{shortPath(activity.activeFile, 4)}</strong>
                    <span>
                      {activity.languageId ?? "unknown language"} · updated{" "}
                      {relativeTime(activity.updatedAt)}
                    </span>
                  </div>
                </div>
              ) : (
                <p className="muted small">
                  No active editor has been reported yet. Open a file in the
                  connected IDE.
                </p>
              )}
              <div className="meta-list">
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
            </section>
          </div>

          <section className={`score-panel tone-${tone}`}>
            <div className="score-icon">
              <Gauge size={20} />
            </div>
            <div className="score-copy">
              <h2>How the health score is calculated</h2>
              <p>
                Start at 100. Errors cost 6 points, warnings 1.5, information
                0.25, and hints 0.05. The score is a triage aid — not a substitute
                for tests or review.
              </p>
            </div>
            <div className="score-formula">
              <span>
                <strong>{analysis.errors}</strong> × 6
              </span>
              <span>
                <strong>{analysis.warnings}</strong> × 1.5
              </span>
              <span>
                <strong>{analysis.information}</strong> × 0.25
              </span>
              <span className="formula-total">
                = <strong>{analysis.healthScore}</strong>
              </span>
            </div>
            <button
              type="button"
              className="button secondary"
              onClick={() => onNavigate({ name: "diagnostics" })}
            >
              Open global queue
              <SlidersHorizontal size={14} />
            </button>
          </section>
        </div>
      ) : null}

      {tab === "diagnostics" ? (
        <div className="project-stack">
          <div className="toolbar">
            <div className="filter-chips" role="group" aria-label="Filter by severity">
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
                    className={`filter-chip${severity === item.value ? " active" : ""}`}
                    onClick={() => setSeverity(item.value)}
                  >
                    {item.label}
                    <span>{count}</span>
                  </button>
                );
              })}
            </div>
            <span className="toolbar-note">
              {query ? `Filtered by “${query}” · ` : ""}
              {issues.length} shown
            </span>
          </div>

          {issues.length === 0 ? (
            <EmptyState
              icon={FileCode2}
              title="No diagnostics match these filters"
              description="Try a different severity or clear the global search."
            />
          ) : (
            <IssuesTable
              issues={issues}
              showProject={false}
              emptyTitle="No diagnostics"
              emptyDescription="This project is clean."
            />
          )}
        </div>
      ) : null}

      {tab === "git" ? (
        <div className="project-stack">
          {git?.isRepository ? (
            <>
              <section className="git-detail-hero">
                <div>
                  <span className="panel-kicker">Current branch</span>
                  <h2>
                    <GitBranch size={18} />
                    {git.branch ?? "detached HEAD"}
                  </h2>
                  <span className="git-upstream">
                    {git.upstream ?? "No upstream configured"}
                  </span>
                </div>
                <div className="git-detail-sync">
                  <div>
                    <span>Ahead</span>
                    <strong>{git.ahead}</strong>
                  </div>
                  <div>
                    <span>Behind</span>
                    <strong>{git.behind}</strong>
                  </div>
                  <div>
                    <span>Changed</span>
                    <strong>{changes}</strong>
                  </div>
                </div>
              </section>

              <div className="project-detail-grid">
                <section className="panel">
                  <div className="panel-head">
                    <div>
                      <span className="panel-kicker">Working tree</span>
                      <h2>Change breakdown</h2>
                    </div>
                  </div>
                  <div className="git-breakdown">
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
                  <p className="muted small">
                    Collected {relativeTime(git.collectedAt)} from the
                    workspace's git binary.
                  </p>
                </section>

                <section className="panel">
                  <div className="panel-head">
                    <div>
                      <span className="panel-kicker">Files</span>
                      <h2>Changed paths</h2>
                    </div>
                  </div>
                  {git.changedFiles.length === 0 ? (
                    <p className="muted small">The working tree is clean.</p>
                  ) : (
                    <div className="changed-file-list stack">
                      {git.changedFiles.map((file) => (
                        <span key={file} title={file}>
                          <GitCommitHorizontal size={12} />
                          {file}
                        </span>
                      ))}
                    </div>
                  )}
                </section>
              </div>
            </>
          ) : (
            <EmptyState
              icon={GitBranch}
              title="Not a git repository"
              description="Developaa reads repository state with your installed git binary. This workspace does not appear to be a repository."
            />
          )}
        </div>
      ) : null}

      <div className="project-footer-note">
        <SeverityBadge severity="information" compact />
        <span>
          Source contents are never sent by the IDE connector. Only diagnostics,
          git state, and file paths are shared with the local core.
        </span>
      </div>
    </div>
  );
}
