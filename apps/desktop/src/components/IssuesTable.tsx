import { ChevronRight } from "lucide-react";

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
        icon={ChevronRight}
        title={emptyTitle}
        description={emptyDescription}
      />
    );
  }

  return (
    <div className="table-wrap">
      <table className="issues-table">
        <thead>
          <tr>
            <th>Severity</th>
            <th>Issue</th>
            <th>Rule</th>
            {showProject ? <th>Project</th> : null}
            <th aria-label="Open" />
          </tr>
        </thead>
        <tbody>
          {issues.map((issue, index) => {
            const diagnostic = issue.diagnostic;
            const clickable = Boolean(onOpenProject);
            return (
              <tr
                key={`${issue.workspaceId}-${diagnostic.file}-${diagnostic.line}-${diagnostic.column}-${index}`}
                className={clickable ? "issue-row clickable" : "issue-row"}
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
                role={clickable ? "button" : undefined}
              >
                <td>
                  <SeverityBadge severity={diagnostic.severity} compact />
                </td>
                <td>
                  <div className="issue-message">{diagnostic.message}</div>
                  <div className="issue-location">
                    <span title={diagnostic.file}>
                      {shortPath(diagnostic.file, 3)}
                    </span>
                    <span className="issue-line">
                      {diagnostic.line}:{diagnostic.column}
                    </span>
                    {diagnostic.source ? (
                      <span className="issue-source">{diagnostic.source}</span>
                    ) : null}
                  </div>
                </td>
                <td>
                  {diagnostic.code ? (
                    <code className="rule-chip">{diagnostic.code}</code>
                  ) : (
                    <span className="muted">—</span>
                  )}
                </td>
                {showProject ? (
                  <td>
                    <span className="project-chip">{issue.projectName}</span>
                  </td>
                ) : null}
                <td className="row-chevron">
                  {clickable ? <ChevronRight size={15} /> : null}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
