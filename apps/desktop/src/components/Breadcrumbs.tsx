import { ChevronRight, FileCode2 } from "lucide-react";

import { shortPath } from "../lib/format";
import type { DashboardSnapshot, View } from "../lib/types";
import { viewTitle } from "../lib/views";

interface BreadcrumbsProps {
  view: View;
  dashboard: DashboardSnapshot | null;
  onNavigate: (view: View) => void;
}

export function Breadcrumbs({ view, dashboard, onNavigate }: BreadcrumbsProps) {
  const project =
    view.name === "project"
      ? dashboard?.projects.find((item) => item.id === view.id)
      : undefined;

  return (
    <nav className="breadcrumbs" aria-label="Breadcrumb">
      <button
        type="button"
        className="breadcrumb-link"
        onClick={() => onNavigate({ name: "dashboard" })}
      >
        Developaa
      </button>
      <ChevronRight size={11} className="breadcrumb-sep" aria-hidden="true" />

      {project ? (
        <>
          <button
            type="button"
            className="breadcrumb-link"
            onClick={() => onNavigate({ name: "projects" })}
          >
            Projects
          </button>
          <ChevronRight size={11} className="breadcrumb-sep" aria-hidden="true" />
          <span className="breadcrumb-current">
            <FileCode2 size={12} aria-hidden="true" />
            {project.name}
          </span>
          <ChevronRight size={11} className="breadcrumb-sep" aria-hidden="true" />
          <span className="breadcrumb-path" title={project.rootPath}>
            {shortPath(project.rootPath, 3)}
          </span>
        </>
      ) : (
        <span className="breadcrumb-current">
          {viewTitle(view, dashboard)}
        </span>
      )}
    </nav>
  );
}
