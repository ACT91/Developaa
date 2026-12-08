import { shortPath } from "../lib/format";
import type { PriorityIssue } from "../lib/types";
import { EmptyState } from "./EmptyState";
import { SeverityBadge } from "./SeverityBadge";

interface IssuesTableProps {
  issues: PriorityIssue[];
  showProject?: boolean;
  onOpenProject?: (id: string) => void;
  emptyTitle?: string;
  emptyDescription?: string;
}

export function IssuesTable({
  issues,
  showProject = true,
  onOpenProject,
  emptyTitle = "No issues in the queue",
  emptyDescription = "The connected projects are currently clean.",
}: IssuesTableProps) {
  if (issues.length === 0) {
    return (
      <EmptyState
        title={emptyTitle}
        description={emptyDescription}
      />
    );
  }

  return (
    <div className="table-wrap">
      <table className="data-table issues-table">
        <thead>
          <tr>
            <th scope="col">Severity</th>
            <th scope="col">Location</th>
            <th scope="col">Message</th>
            <th scope="col">Rule</th>
            {showProject ? <th scope="col">Project</th> : null}
          </tr>
        </thead>
        <tbody>
          {issues.map((issue, index) => {
            const diagnostic = issue.diagnostic;
            const clickable = Boolean(onOpenProject);
            return (
              <tr
                key={`${issue.workspaceId}-${diagnostic.file}-${diagnostic.line}-${diagnostic.column}-${index}`}
                className={clickable ? "row-clickable" : undefined}
                onClick={
                  clickable
                    ? () => onOpenProject?.(issue.workspaceId)
                    : undefined
                }
                onKeyDown={
                  clickable
                    ? (event) => {
                        if (event.key === "Enter" || event.key === " ") {
                          event.preventDefault();
                          onOpenProject?.(issue.workspaceId);
                        }
                      }
                    : undefined
                }
                tabIndex={clickable ? 0 : undefined}
              >
                <td>
                  <SeverityBadge severity={diagnostic.severity} />
                </td>
                <td>
                  <span className="location-cell" title={diagnostic.file}>
                    {shortPath(diagnostic.file, 2)}
                    <span className="location-pos">
                      :{diagnostic.line}:{diagnostic.column}
                    </span>
                  </span>
                </td>
                <td>
                  <span
                    className="issue-message"
                    title={diagnostic.message}
                  >
                    {diagnostic.message}
                  </span>
                </td>
                <td>
                  {diagnostic.code ? (
                    <code className="rule-code">{diagnostic.code}</code>
                  ) : diagnostic.source ? (
                    <span className="rule-code muted">
                      {diagnostic.source}
                    </span>
                  ) : (
                    <span className="muted">—</span>
                  )}
                </td>
                {showProject ? (
                  <td>
                    <span className="project-link">{issue.projectName}</span>
                  </td>
                ) : null}
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
