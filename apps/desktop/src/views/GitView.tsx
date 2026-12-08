import { GitBranch } from "lucide-react";
import { useMemo } from "react";

import { EmptyState } from "../components/EmptyState";
import { Panel } from "../components/Panel";
import { StatStrip } from "../components/StatStrip";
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
      if (!project.git?.isRepository) {
        return false;
      }
      const git = project.git;
      const haystack = [
        project.name,
        project.rootPath,
        git.branch,
        git.upstream,
      ]
        .filter(Boolean)
        .join(" ")
        .toLowerCase();
      return !normalizedQuery || haystack.includes(normalizedQuery);
    });
  }, [dashboard, normalizedQuery]);

  const totals = useMemo(() => {
    const repositories = projects;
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
    <div className="page page-fill">
      <StatStrip
        items={[
          { label: "Repositories", value: totals.repos },
          {
            label: "Dirty",
            value: totals.dirty,
            tone: totals.dirty > 0 ? "warning" : "default",
          },
          { label: "Commits ahead", value: totals.ahead, tone: "accent" },
          { label: "Commits behind", value: totals.behind },
        ]}
      />

      <Panel
        title="Repositories"
        meta={`${projects.length} tracked`}
        flush
      >
        {projects.length === 0 ? (
          <EmptyState
            icon={GitBranch}
            title={
              normalizedQuery
                ? "No repositories match your search"
                : "No git repositories"
            }
            description={
              normalizedQuery
                ? "Try clearing the search to see every tracked repository."
                : "Connect a git-backed workspace through the VS Code extension to see branch activity here."
            }
          />
        ) : (
          <div className="table-wrap">
            <table className="data-table git-table">
              <thead>
                <tr>
                  <th scope="col">Project</th>
                  <th scope="col">Branch</th>
                  <th scope="col" className="num">
                    Ahead
                  </th>
                  <th scope="col" className="num">
                    Behind
                  </th>
                  <th scope="col" className="num">
                    Staged
                  </th>
                  <th scope="col" className="num">
                    Modified
                  </th>
                  <th scope="col" className="num">
                    Untracked
                  </th>
                  <th scope="col" className="num">
                    Deleted
                  </th>
                  <th scope="col" className="num">
                    Changes
                  </th>
                  <th scope="col" className="num">
                    Updated
                  </th>
                </tr>
              </thead>
              <tbody>
                {projects.map((project) => {
                  const git = project.git!;
                  const changes =
                    git.staged +
                    git.modified +
                    git.untracked +
                    git.deleted +
                    git.renamed;
                  return (
                    <tr
                      key={project.id}
                      className="row-clickable"
                      tabIndex={0}
                      onClick={() => onOpenProject(project.id)}
                      onKeyDown={(event) => {
                        if (event.key === "Enter" || event.key === " ") {
                          event.preventDefault();
                          onOpenProject(project.id);
                        }
                      }}
                    >
                      <td>
                        <div className="project-name">{project.name}</div>
                        <div
                          className="project-path"
                          title={project.rootPath}
                        >
                          {shortPath(project.rootPath, 2)}
                        </div>
                      </td>
                      <td>
                        <div className="branch-cell">
                          {git.branch ?? "detached HEAD"}
                        </div>
                        <div className="branch-upstream">
                          {git.upstream ?? "no upstream"}
                        </div>
                      </td>
                      <td
                        className={`num${git.ahead > 0 ? " text-success" : " muted"}`}
                      >
                        {git.ahead}
                      </td>
                      <td
                        className={`num${git.behind > 0 ? " text-warning" : " muted"}`}
                      >
                        {git.behind}
                      </td>
                      <td className="num">{git.staged}</td>
                      <td
                        className={`num${git.modified > 0 ? " text-warning" : ""}`}
                      >
                        {git.modified}
                      </td>
                      <td
                        className={`num${git.untracked > 0 ? " text-warning" : ""}`}
                      >
                        {git.untracked}
                      </td>
                      <td
                        className={`num${git.deleted > 0 ? " text-error" : ""}`}
                      >
                        {git.deleted}
                      </td>
                      <td className={`num${changes > 0 ? " text-warning" : ""}`}>
                        {changes}
                      </td>
                      <td className="num time-cell">
                        {relativeTime(git.collectedAt)}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </Panel>
    </div>
  );
}
