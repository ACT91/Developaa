import { ExternalLink } from "lucide-react";

import { shortPath } from "../lib/format";
import type { PriorityIssue } from "../lib/types";
import { cn } from "../lib/utils";
import { EmptyState } from "./EmptyState";
import { SeverityBadge } from "./SeverityBadge";
import { Button } from "./ui/button";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "./ui/table";

interface IssuesTableProps {
  issues: PriorityIssue[];
  showProject?: boolean;
  onOpenProject?: (id: string) => void;
  onOpenInEditor?: (issue: PriorityIssue) => void;
  emptyTitle?: string;
  emptyDescription?: string;
}

export function IssuesTable({
  issues,
  showProject = true,
  onOpenProject,
  onOpenInEditor,
  emptyTitle = "No diagnostics to show",
  emptyDescription = "No issues match the current filters.",
}: IssuesTableProps) {
  if (issues.length === 0) {
    return (
      <EmptyState title={emptyTitle} description={emptyDescription} />
    );
  }

  return (
    <div className="table-wrap w-full overflow-x-auto">
      <Table className="data-table issues-table text-[11.5px]">
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead scope="col" className="w-[92px]">
              Severity
            </TableHead>
            <TableHead scope="col" className="w-[210px]">
              Location
            </TableHead>
            <TableHead scope="col">Message</TableHead>
            <TableHead
              scope="col"
              className="w-[150px] max-[1000px]:hidden"
            >
              Rule
            </TableHead>
            {showProject ? (
              <TableHead
                scope="col"
                className="w-[130px] max-[860px]:hidden"
              >
                Project
              </TableHead>
            ) : null}
            {onOpenInEditor ? (
              <TableHead scope="col" className="w-[54px] text-right">
                <span className="sr-only">Open in editor</span>
              </TableHead>
            ) : null}
          </TableRow>
        </TableHeader>
        <TableBody>
          {issues.map((issue, index) => {
            const diagnostic = issue.diagnostic;
            const clickable = Boolean(onOpenProject);
            return (
              <TableRow
                key={`${issue.workspaceId}-${diagnostic.file}-${diagnostic.line}-${diagnostic.column}-${index}`}
                role={clickable ? "button" : undefined}
                aria-label={
                  clickable
                    ? `Open ${issue.projectName}: ${diagnostic.message}`
                    : undefined
                }
                className={cn(
                  clickable &&
                    "row-clickable cursor-pointer focus-visible:outline-1 focus-visible:outline-solid focus-visible:-outline-offset-1 focus-visible:outline-ring"
                )}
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
                <TableCell>
                  <SeverityBadge severity={diagnostic.severity} />
                </TableCell>
                <TableCell>
                  <span
                    className="location-cell block max-w-[220px] truncate font-mono text-[10.5px] text-muted-foreground"
                    title={diagnostic.file}
                  >
                    {shortPath(diagnostic.file, 2)}
                    <span className="location-pos text-faint">
                      :{diagnostic.line}:{diagnostic.column}
                    </span>
                  </span>
                </TableCell>
                <TableCell>
                  <span
                    className="issue-message block max-w-[640px] truncate"
                    title={diagnostic.message}
                  >
                    {diagnostic.message}
                  </span>
                </TableCell>
                <TableCell className="max-[1000px]:hidden">
                  {diagnostic.code ? (
                    <code className="rule-code font-mono text-[10px] text-info">
                      {diagnostic.code}
                    </code>
                  ) : diagnostic.source ? (
                    <span className="rule-code muted font-mono text-[10px] text-faint">
                      {diagnostic.source}
                    </span>
                  ) : (
                    <span className="muted text-faint">—</span>
                  )}
                </TableCell>
                {showProject ? (
                  <TableCell className="max-[860px]:hidden">
                    <span className="project-link text-[10px] text-muted-foreground">
                      {issue.projectName}
                    </span>
                  </TableCell>
                ) : null}
                {onOpenInEditor ? (
                  <TableCell className="text-right">
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-xs"
                      className="size-7 text-faint hover:text-foreground"
                      aria-label={`Open ${diagnostic.file}:${diagnostic.line}:${diagnostic.column} in editor`}
                      title="Open in editor at this line"
                      onClick={(event) => {
                        event.stopPropagation();
                        onOpenInEditor(issue);
                      }}
                      onKeyDown={(event) => {
                        if (event.key === "Enter" || event.key === " ") {
                          event.stopPropagation();
                        }
                      }}
                    >
                      <ExternalLink size={12} aria-hidden="true" />
                    </Button>
                  </TableCell>
                ) : null}
              </TableRow>
            );
          })}
        </TableBody>
      </Table>
    </div>
  );
}
