import { GitBranch } from "lucide-react";
import { useMemo } from "react";

import { EmptyState } from "../components/EmptyState";
import { ErrorState } from "../components/ErrorState";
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
import { relativeTime, shortPath } from "../lib/format";
import { cn } from "../lib/utils";
import { useDevelopaa } from "../state/DevelopaaProvider";

interface GitViewProps {
  query: string;
  onOpenProject: (id: string) => void;
}

export function GitView({ query, onOpenProject }: GitViewProps) {
  const { dashboard, loading, error, refresh, addProject, api } =
    useDevelopaa();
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

  if (!dashboard) {
    return (
      <div className="page p-3">
        <h1 className="sr-only">Git Activity</h1>
        {error ? (
          <ErrorState
            title="Could not load git activity"
            message={error}
            onRetry={refresh}
          />
        ) : loading ? (
          <LoadingState label="Loading git activity…" />
        ) : (
          <ErrorState
            title="Git activity unavailable"
            message="No workspace data is available from the local runtime."
            onRetry={refresh}
          />
        )}
      </div>
    );
  }

  return (
    <div className="page page-fill mx-auto flex min-h-full w-full max-w-[1800px] flex-col px-[18px] pt-[14px] pb-[22px]">
      <h1 className="sr-only">Git Activity</h1>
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

      <div className="git-readonly-note mb-3 rounded-lg border border-line bg-raised/50 px-3 py-2 text-[10.5px] leading-relaxed text-muted-foreground">
        <span className="font-medium text-foreground">Inspection only.</span>{" "}
        Open a repository to inspect changed files and their diffs. Staging,
        committing, switching branches, and pushing stay in your IDE or
        terminal.
      </div>

      <Panel title="Repositories" meta={`${projects.length} tracked`} flush>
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
                : "Register a git-backed project to see branch activity here."
            }
            action={
              normalizedQuery ? (
                <Button variant="outline" size="sm" onClick={refresh}>
                  Refresh analysis
                </Button>
              ) : (
                <Button
                  size="sm"
                  onClick={() => void addProject()}
                  disabled={!api?.live}
                  title={!api?.live ? "Requires the desktop runtime" : undefined}
                >
                  Add project
                </Button>
              )
            }
          />
        ) : (
          <div className="table-wrap w-full overflow-x-auto">
            <Table className="data-table git-table text-[11.5px]">
              <TableHeader>
                <TableRow className="hover:bg-transparent">
                  <TableHead scope="col">Project</TableHead>
                  <TableHead scope="col">Branch</TableHead>
                  <TableHead scope="col" className="max-[1450px]:hidden">
                    Latest commit
                  </TableHead>
                  <TableHead scope="col" className="num text-right">
                    Ahead
                  </TableHead>
                  <TableHead scope="col" className="num text-right">
                    Behind
                  </TableHead>
                  <TableHead
                    scope="col"
                    className="num text-right max-[1280px]:hidden"
                  >
                    Staged
                  </TableHead>
                  <TableHead
                    scope="col"
                    className="num text-right max-[1280px]:hidden"
                  >
                    Modified
                  </TableHead>
                  <TableHead
                    scope="col"
                    className="num text-right max-[1280px]:hidden"
                  >
                    Untracked
                  </TableHead>
                  <TableHead
                    scope="col"
                    className="num text-right max-[1280px]:hidden"
                  >
                    Deleted
                  </TableHead>
                  <TableHead scope="col" className="num text-right">
                    Changes
                  </TableHead>
                  <TableHead
                    scope="col"
                    className="num text-right max-[1150px]:hidden"
                  >
                    Updated
                  </TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {projects.map((project) => {
                  const git = project.git!;
                  const changes =
                    git.staged +
                    git.modified +
                    git.untracked +
                    git.deleted +
                    git.renamed;
                  return (
                    <TableRow
                      key={project.id}
                      role="button"
                      aria-label={`Open project ${project.name}`}
                      className="row-clickable cursor-pointer focus-visible:outline-1 focus-visible:outline-solid focus-visible:-outline-offset-1 focus-visible:outline-ring"
                      tabIndex={0}
                      onClick={() => onOpenProject(project.id)}
                      onKeyDown={(event) => {
                        if (event.key === "Enter" || event.key === " ") {
                          event.preventDefault();
                          onOpenProject(project.id);
                        }
                      }}
                    >
                      <TableCell>
                        <div className="project-name text-[11.5px] font-medium text-foreground">
                          {project.name}
                        </div>
                        <div
                          className="project-path truncate font-mono text-[10px] text-faint"
                          title={project.rootPath}
                        >
                          {shortPath(project.rootPath, 2)}
                        </div>
                      </TableCell>
                      <TableCell>
                        <div className="branch-cell max-w-[200px] truncate font-mono text-[10.5px] text-foreground">
                          {git.branch ?? "detached HEAD"}
                        </div>
                        <div className="branch-upstream max-w-[200px] truncate text-[9.5px] text-faint">
                          {git.upstream ?? "no upstream"}
                        </div>
                      </TableCell>
                      <TableCell className="max-[1450px]:hidden">
                        {git.recentCommits[0] ? (
                          <div className="max-w-[280px]">
                            <div
                              className="truncate text-[10.5px] text-muted-foreground"
                              title={git.recentCommits[0].summary}
                            >
                              {git.recentCommits[0].summary || "(no subject)"}
                            </div>
                            <div className="mt-0.5 font-mono text-[9.5px] text-faint">
                              {git.recentCommits[0].shortHash} ·{" "}
                              {relativeTime(
                                git.recentCommits[0].authoredAt
                              )}
                            </div>
                          </div>
                        ) : (
                          <span className="text-[10px] text-faint">
                            No commit history
                          </span>
                        )}
                      </TableCell>
                      <TableCell
                        className={cn(
                          "num text-right tabular-nums",
                          git.ahead > 0
                            ? "text-success"
                            : "muted text-faint"
                        )}
                      >
                        {git.ahead}
                      </TableCell>
                      <TableCell
                        className={cn(
                          "num text-right tabular-nums",
                          git.behind > 0
                            ? "text-warning"
                            : "muted text-faint"
                        )}
                      >
                        {git.behind}
                      </TableCell>
                      <TableCell className="num text-right tabular-nums max-[1280px]:hidden">
                        {git.staged}
                      </TableCell>
                      <TableCell
                        className={cn(
                          "num text-right tabular-nums max-[1280px]:hidden",
                          git.modified > 0 && "text-warning"
                        )}
                      >
                        {git.modified}
                      </TableCell>
                      <TableCell
                        className={cn(
                          "num text-right tabular-nums max-[1280px]:hidden",
                          git.untracked > 0 && "text-warning"
                        )}
                      >
                        {git.untracked}
                      </TableCell>
                      <TableCell
                        className={cn(
                          "num text-right tabular-nums max-[1280px]:hidden",
                          git.deleted > 0 && "text-destructive"
                        )}
                      >
                        {git.deleted}
                      </TableCell>
                      <TableCell
                        className={cn(
                          "num text-right tabular-nums",
                          changes > 0 && "text-warning"
                        )}
                      >
                        {changes}
                      </TableCell>
                      <TableCell className="num time-cell text-right whitespace-nowrap text-muted-foreground max-[1150px]:hidden">
                        {relativeTime(git.collectedAt)}
                      </TableCell>
                    </TableRow>
                  );
                })}
              </TableBody>
            </Table>
          </div>
        )}
      </Panel>
    </div>
  );
}
