import { healthTone, relativeTime, shortPath } from "../lib/format";
import type { ProjectSummary } from "../lib/types";
import { cn } from "../lib/utils";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "./ui/table";

interface ProjectTableProps {
  projects: ProjectSummary[];
  onOpen: (id: string) => void;
  compact?: boolean;
}

const TONE: Record<string, string> = {
  good: "text-success",
  fair: "text-warning",
  poor: "text-destructive",
};

export function ProjectTable({
  projects,
  onOpen,
  compact = false,
}: ProjectTableProps) {
  if (projects.length === 0) {
    return (
      <div className="table-empty px-3 py-[22px] text-[11.5px] text-faint">
        No projects match the current filters.
      </div>
    );
  }

  return (
    <div className="table-wrap w-full overflow-x-auto">
      <Table
        className={cn(
          "data-table project-table text-[11.5px]",
          compact && "compact"
        )}
      >
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead scope="col">Project</TableHead>
            <TableHead scope="col" className="max-[900px]:hidden">
              Language
            </TableHead>
            <TableHead scope="col" className="num text-right">
              Health
            </TableHead>
            <TableHead scope="col" className="num text-right">
              Errors
            </TableHead>
            <TableHead scope="col" className="num text-right">
              Warnings
            </TableHead>
            <TableHead
              scope="col"
              className="col-branch max-[1200px]:hidden"
            >
              Branch
            </TableHead>
            <TableHead
              scope="col"
              className="num col-changes text-right max-[1040px]:hidden"
            >
              Changes
            </TableHead>
            <TableHead
              scope="col"
              className="num col-updated text-right max-[1320px]:hidden"
            >
              Seen
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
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
              <TableRow
                key={project.id}
                className="row-clickable cursor-pointer focus-visible:outline-1 focus-visible:-outline-offset-1 focus-visible:outline-ring"
                tabIndex={0}
                onClick={() => onOpen(project.id)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" || event.key === " ") {
                    event.preventDefault();
                    onOpen(project.id);
                  }
                }}
              >
                <TableCell>
                  <div className="project-name flex flex-wrap items-center gap-1.5 text-[11.5px] font-medium text-foreground">
                    {project.name}
                    {!project.available ? (
                      <span className="rounded-[3px] border border-warning/40 bg-warning/10 px-1 py-px text-[9px] font-normal text-warning">
                        Path unavailable
                      </span>
                    ) : null}
                  </div>
                  <div
                    className="project-path truncate font-mono text-[10px] text-faint"
                    title={project.rootPath}
                  >
                    {shortPath(project.rootPath, 2)}
                  </div>
                </TableCell>
                <TableCell className="max-[900px]:hidden">
                  <span className="language-cell inline-flex items-center rounded-[3px] border border-line bg-raised px-1.5 py-px text-[10px] text-muted-foreground">
                    {project.framework ?? project.language}
                  </span>
                </TableCell>
                <TableCell className="num text-right">
                  {project.available ? (
                    <span
                      className={cn(
                        "health-inline inline-flex items-center justify-end gap-1.5",
                        TONE[tone]
                      )}
                    >
                      <span className="health-number w-6 text-right text-[11px] font-medium tabular-nums">
                        {analysis.healthScore}
                      </span>
                      <span className="health-bar inline-block h-[3px] w-10 overflow-hidden rounded-full bg-line-strong/60">
                        <span
                          className="block h-full rounded-full bg-current"
                          style={{
                            width: `${Math.max(
                              0,
                              Math.min(100, analysis.healthScore)
                            )}%`,
                          }}
                        />
                      </span>
                    </span>
                  ) : (
                    <span className="text-faint">—</span>
                  )}
                </TableCell>
                <TableCell
                  className={cn(
                    "num text-right tabular-nums",
                    analysis.errors > 0 && project.available
                      ? "text-destructive"
                      : "muted text-faint"
                  )}
                >
                  {project.available ? analysis.errors : "—"}
                </TableCell>
                <TableCell
                  className={cn(
                    "num text-right tabular-nums",
                    analysis.warnings > 0 && project.available
                      ? "text-warning"
                      : "muted text-faint"
                  )}
                >
                  {project.available ? analysis.warnings : "—"}
                </TableCell>
                <TableCell className="col-branch max-[1200px]:hidden">
                  {project.available && git?.isRepository ? (
                    <span
                      className="branch-cell max-w-[180px] truncate font-mono text-[10.5px]"
                      title={git.branch}
                    >
                      {git.branch ?? "detached"}
                    </span>
                  ) : (
                    <span className="muted text-faint">—</span>
                  )}
                </TableCell>
                <TableCell className="num col-changes text-right tabular-nums max-[1040px]:hidden">
                  {project.available && git?.isRepository ? (
                    changes
                  ) : (
                    <span className="muted text-faint">—</span>
                  )}
                </TableCell>
                <TableCell className="num col-updated time-cell text-right whitespace-nowrap text-muted-foreground max-[1320px]:hidden">
                  {relativeTime(project.lastSeenAt)}
                </TableCell>
              </TableRow>
            );
          })}
        </TableBody>
      </Table>
    </div>
  );
}
