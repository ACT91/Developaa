import { FolderKanban, Plus } from "lucide-react";
import { useMemo, useState } from "react";

import { EmptyState } from "../components/EmptyState";
import { PageHeader } from "../components/PageHeader";
import { ProjectCard } from "../components/ProjectCard";
import { useDevelopaa } from "../state/DevelopaaProvider";

interface ProjectsViewProps {
  query: string;
  onOpenProject: (id: string) => void;
}

export function ProjectsView({ query, onOpenProject }: ProjectsViewProps) {
  const { dashboard } = useDevelopaa();
  const [language, setLanguage] = useState("all");
  const normalizedQuery = query.trim().toLowerCase();

  const languages = useMemo(() => {
    if (!dashboard) {
      return [];
    }
    return Array.from(
      new Set(dashboard.projects.map((project) => project.language))
    ).sort((left, right) => left.localeCompare(right));
  }, [dashboard]);

  const projects = useMemo(() => {
    if (!dashboard) {
      return [];
    }
    return dashboard.projects.filter((project) => {
      const matchesLanguage =
        language === "all" || project.language === language;
      const matchesQuery =
        !normalizedQuery ||
        [project.name, project.rootPath, project.language, project.framework]
          .filter(Boolean)
          .some((value) => value!.toLowerCase().includes(normalizedQuery));
      return matchesLanguage && matchesQuery;
    });
  }, [dashboard, language, normalizedQuery]);

  return (
    <div className="page">
      <PageHeader
        eyebrow="Connected workspaces"
        title="Projects"
        description="Every workspace the local core knows about, with its current health, diagnostics, and git state."
        actions={
          <div className="header-stat">
            <FolderKanban size={15} />
            <strong>{dashboard?.totalProjects ?? 0}</strong>
            <span>connected</span>
          </div>
        }
      />

      <div className="toolbar">
        <div className="filter-chips" role="group" aria-label="Filter by language">
          <button
            type="button"
            className={`filter-chip${language === "all" ? " active" : ""}`}
            onClick={() => setLanguage("all")}
          >
            All languages
            <span>{dashboard?.projects.length ?? 0}</span>
          </button>
          {languages.map((item) => {
            const count =
              dashboard?.projects.filter((project) => project.language === item)
                .length ?? 0;
            return (
              <button
                key={item}
                type="button"
                className={`filter-chip${language === item ? " active" : ""}`}
                onClick={() => setLanguage(item)}
              >
                {item}
                <span>{count}</span>
              </button>
            );
          })}
        </div>
        <span className="toolbar-note">
          {normalizedQuery ? `Filtered by “${query}” · ` : ""}
          {projects.length} of {dashboard?.totalProjects ?? 0} shown
        </span>
      </div>

      {projects.length === 0 ? (
        <EmptyState
          icon={FolderKanban}
          title={normalizedQuery ? "No projects match your search" : "No projects yet"}
          description={
            normalizedQuery
              ? "Try clearing the search or selecting another language."
              : "Open a project in VS Code with the Developaa extension installed. The local core will register it automatically."
          }
          action={
            <button type="button" className="button secondary" disabled>
              <Plus size={14} />
              Waiting for an IDE connector
            </button>
          }
        />
      ) : (
        <div className="project-grid wide">
          {projects.map((project) => (
            <ProjectCard
              key={project.id}
              project={project}
              onOpen={onOpenProject}
            />
          ))}
        </div>
      )}
    </div>
  );
}
