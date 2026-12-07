import {
  ArrowDown,
  ArrowUp,
  ChevronRight,
  GitBranch,
  GitCommitHorizontal,
  GitCompareArrows,
  Minus,
  Plus,
} from "lucide-react";
import { useMemo } from "react";

import { EmptyState } from "../components/EmptyState";
import { PageHeader } from "../components/PageHeader";
import { relativeTime, shortPath } from "../lib/format";
import { useDevelopaa } from "../state/DevelopaaProvider";

interface GitViewProps {
  query: string;
  onOpenProject: (id: string) => void;
}

export function GitView({ query, onOpenProject }: GitViewProps) {
  const { dashboard } = useDevelopaa();
  const normalizedQuery = query.trim().toLowerCase();

  const projects = useMemo(() => {
    if (!dashboard) {
      return [];
    }
    return dashboard.projects.filter((project) => {
      const git = project.git;
      const haystack = [
        project.name,
        project.rootPath,
        git?.branch,
        git?.upstream,
      ]
        .filter(Boolean)
        .join(" ")
        .toLowerCase();
      return !normalizedQuery || haystack.includes(normalizedQuery);
    });
  }, [dashboard, normalizedQuery]);

  const totals = useMemo(() => {
    const repositories = projects.filter((project) => project.git?.isRepository);
    return {
      repos: repositories.length,
      dirty: repositories.filter((project) => {
        const git = project.git!;
        return (
          git.staged + git.modified + git.untracked + git.deleted + git.renamed >
          0
        );
      }).length,
      ahead: repositories.reduce(
        (sum, project) => sum + (project.git?.ahead ?? 0),
        0
      ),
      behind: repositories.reduce(
        (sum, project) => sum + (project.git?.behind ?? 0),
        0
      ),
    };
  }, [projects]);

  return (
    <div className="page">
      <PageHeader
        eyebrow="Repository state"
        title="Git activity"
        description="Branch, upstream, and change counts collected locally from each workspace. Developaa reads git state with your installed git binary."
        actions={
          <div className="header-stat">
            <GitBranch size={15} />
            <strong>{totals.dirty}</strong>
            <span>dirty repositories</span>
          </div>
        }
      />

      <div className="git-summary">
        <div>
          <GitBranch size={16} />
          <span>Repositories</span>
          <strong>{totals.repos}</strong>
        </div>
        <div>
          <GitCompareArrows size={16} />
          <span>Dirty</span>
          <strong>{totals.dirty}</strong>
        </div>
        <div>
          <ArrowUp size={16} />
          <span>Ahead</span>
          <strong>{totals.ahead}</strong>
        </div>
        <div>
          <ArrowDown size={16} />
          <span>Behind</span>
          <strong>{totals.behind}</strong>
        </div>
      </div>

      {projects.length === 0 ? (
        <EmptyState
          icon={GitBranch}
          title="No repositories match your search"
          description="Connect a git-backed workspace through the VS Code extension to see branch activity here."
        />
      ) : (
        <div className="git-grid">
          {projects.map((project) => {
            const git = project.git;
            const changes = git
              ? git.staged + git.modified + git.untracked + git.deleted + git.renamed
              : 0;
            return (
              <button
                key={project.id}
                type="button"
                className="git-card"
                onClick={() => onOpenProject(project.id)}
              >
                <div className="git-card-head">
                  <div>
                    <span className="mini-label">{project.name}</span>
                    <h2>
                      <GitBranch size={16} />
                      {git?.isRepository ? git.branch ?? "detached HEAD" : "No repository"}
                    </h2>
                    {git?.upstream ? (
                      <span className="git-upstream">{git.upstream}</span>
                    ) : (
                      <span className="git-upstream muted">
                        {git?.isRepository ? "No upstream configured" : project.rootPath}
                      </span>
                    )}
                  </div>
                  <span className="git-change-pill">
                    {changes} {changes === 1 ? "change" : "changes"}
                  </span>
                </div>

                <div className="git-sync-row">
                  <span className={git && git.ahead > 0 ? "sync ahead" : "sync"}>
                    <ArrowUp size={13} />
                    {git?.ahead ?? 0} ahead
                  </span>
                  <span className={git && git.behind > 0 ? "sync behind" : "sync"}>
                    <ArrowDown size={13} />
                    {git?.behind ?? 0} behind
                  </span>
                  <span className="sync">
                    <Minus size={13} />
                    {git?.staged ?? 0} staged
                  </span>
                  <span className="sync">
                    <Plus size={13} />
                    {git?.untracked ?? 0} untracked
                  </span>
                </div>

                {git?.changedFiles.length ? (
                  <div className="git-files">
                    {git.changedFiles.slice(0, 4).map((file) => (
                      <span key={file} title={file}>
                        <GitCommitHorizontal size={12} />
                        {shortPath(file, 2)}
                      </span>
                    ))}
                    {git.changedFiles.length > 4 ? (
                      <span className="muted">
                        +{git.changedFiles.length - 4} more
                      </span>
                    ) : null}
                  </div>
                ) : (
                  <p className="muted small">Working tree is clean.</p>
                )}

                <div className="git-card-footer">
                  <span>Updated {relativeTime(git?.collectedAt)}</span>
                  <span className="link-like">
                    Open project
                    <ChevronRight size={14} />
                  </span>
                </div>
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
