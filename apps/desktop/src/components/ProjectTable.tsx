import { healthTone, relativeTime, shortPath } from "../lib/format";
import type { ProjectSummary } from "../lib/types";

interface ProjectTableProps {
  projects: ProjectSummary[];
  onOpen: (id: string) => void;
  compact?: boolean;
}

export function ProjectTable({
  projects,
  onOpen,
  compact = false,
}: ProjectTableProps) {
  if (projects.length === 0) {
    return (
      <div className="table-empty">
        No projects match the current filters.
      </div>
    );
  }

  return (
    <div className="table-wrap">
      <table
        className={`data-table project-table${compact ? " compact" : ""}`}
      >
        <thead>
          <tr>
            <th scope="col">Project</th>
            <th scope="col">Language</th>
            <th scope="col" className="num">
              Health
            </th>
            <th scope="col" className="num">
              Errors
            </th>
            <th scope="col" className="num">
              Warnings
            </th>
            <th scope="col" className="col-branch">
              Branch
            </th>
            <th scope="col" className="num col-changes">
              Changes
            </th>
            <th scope="col" className="num col-updated">
              Seen
            </th>
          </tr>
        </thead>
        <tbody>
          {projects.map((project) => {
            const { analysis, git } = project;
            const changes = git
              ? git.staged +
                git.modified +
                git.untracked +
                git.deleted +
                git.renamed
              : 0;
            const tone = healthTone(analysis.healthScore);
            return (
              <tr
                key={project.id}
                className="row-clickable"
                tabIndex={0}
                onClick={() => onOpen(project.id)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" || event.key === " ") {
                    event.preventDefault();
                    onOpen(project.id);
                  }
                }}
              >
                <td>
                  <div className="project-name">{project.name}</div>
                  <div className="project-path" title={project.rootPath}>
                    {shortPath(project.rootPath, 2)}
                  </div>
                </td>
                <td>
                  <span className="language-cell">
                    {project.framework ?? project.language}
                  </span>
                </td>
                <td className="num">
                  <span className={`health-inline tone-${tone}`}>
                    <span className="health-number">
                      {analysis.healthScore}
                    </span>
                    <span className="health-bar">
                      <span
                        style={{
                          width: `${Math.max(
                            0,
                            Math.min(100, analysis.healthScore)
                          )}%`,
                        }}
                      />
                    </span>
                  </span>
                </td>
                <td
                  className={`num${analysis.errors > 0 ? " text-error" : " muted"}`}
                >
                  {analysis.errors}
                </td>
                <td
                  className={`num${
                    analysis.warnings > 0 ? " text-warning" : " muted"
                  }`}
                >
                  {analysis.warnings}
                </td>
                <td className="col-branch">
                  {git?.isRepository ? (
                    <span className="branch-cell" title={git.branch}>
                      {git.branch ?? "detached"}
                    </span>
                  ) : (
                    <span className="muted">—</span>
                  )}
                </td>
                <td className="num col-changes">
                  {git?.isRepository ? changes : <span className="muted">—</span>}
                </td>
                <td className="num col-updated time-cell">
                  {relativeTime(project.lastSeenAt)}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
