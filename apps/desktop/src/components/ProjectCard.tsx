import {
  AlertCircle,
  AlertTriangle,
  ArrowUpRight,
  GitBranch,
} from "lucide-react";
import type { CSSProperties } from "react";

import { initials, languageColor, relativeTime } from "../lib/format";
import type { ProjectSummary } from "../lib/types";
import { HealthRing } from "./HealthRing";

interface ProjectCardProps {
  project: ProjectSummary;
  onOpen: (id: string) => void;
}

export function ProjectCard({ project, onOpen }: ProjectCardProps) {
  const { analysis, git } = project;
  const changes = git
    ? git.staged +
      git.modified +
      git.untracked +
      git.deleted +
      git.renamed
    : 0;

  return (
    <button
      type="button"
      className="project-card"
      onClick={() => onOpen(project.id)}
      aria-label={`Open ${project.name}`}
    >
      <div className="project-card-top">
        <div
          className="project-monogram"
          style={
            {
              "--lang-color": languageColor(project.language),
            } as CSSProperties
          }
        >
          {initials(project.name)}
        </div>
        <div className="project-identity">
          <h3>{project.name}</h3>
          <span>
            {project.framework ?? project.language}
            {project.framework ? ` · ${project.language}` : ""}
          </span>
        </div>
        <HealthRing score={analysis.healthScore} size={54} stroke={8} label="" />
      </div>

      <div className="project-stats">
        <span className={analysis.errors > 0 ? "count error" : "count muted"}>
          <AlertCircle size={13} />
          {analysis.errors} {analysis.errors === 1 ? "error" : "errors"}
        </span>
        <span
          className={analysis.warnings > 0 ? "count warning" : "count muted"}
        >
          <AlertTriangle size={13} />
          {analysis.warnings}{" "}
          {analysis.warnings === 1 ? "warning" : "warnings"}
        </span>
        <span className="count muted">
          {analysis.affectedFiles} affected
        </span>
      </div>

      <div className="project-card-footer">
        <span className="project-branch" title={git?.branch ?? "No repository"}>
          <GitBranch size={13} />
          {git?.isRepository ? git.branch ?? "detached" : "no repo"}
          {git && git.isRepository && (git.ahead > 0 || git.behind > 0) ? (
            <em>
              {git.ahead > 0 ? `↑${git.ahead}` : ""}
              {git.behind > 0 ? ` ↓${git.behind}` : ""}
            </em>
          ) : null}
        </span>
        <span className="project-changes">
          {changes} {changes === 1 ? "change" : "changes"}
        </span>
        <span className="project-time">
          {relativeTime(project.lastSeenAt)}
        </span>
        <ArrowUpRight size={15} className="project-arrow" />
      </div>
    </button>
  );
}
