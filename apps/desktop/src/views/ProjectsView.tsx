import { FolderKanban, FolderPlus } from "lucide-react";
import { useMemo, useState } from "react";

import { EmptyState } from "../components/EmptyState";
import { Panel } from "../components/Panel";
import { ProjectTable } from "../components/ProjectTable";
import { cn } from "../lib/utils";
import { useDevelopaa } from "../state/DevelopaaProvider";

interface ProjectsViewProps {
  query: string;
  onOpenProject: (id: string) => void;
}

export function ProjectsView({ query, onOpenProject }: ProjectsViewProps) {
  const { dashboard, addProject, api } = useDevelopaa();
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
    <div className="page page-fill mx-auto flex min-h-full w-full max-w-[1800px] flex-col px-[18px] pt-[14px] pb-[22px]">
      <div className="toolbar mb-3 flex min-h-[26px] flex-wrap items-center gap-2">
        <button type="button" className="inline-flex h-7 items-center gap-1.5 rounded border border-line bg-raised px-2.5 text-[11px] text-foreground hover:bg-overlay disabled:opacity-50" onClick={() => void addProject()} disabled={!api?.live}>
          <FolderPlus size={13} /> Add project
        </button>
        <div
          className="filter-tabs inline-flex items-center gap-px rounded-[4px] border border-line bg-raised p-px"
          role="group"
          aria-label="Filter by language"
        >
          <FilterTab
            active={language === "all"}
            onClick={() => setLanguage("all")}
            label="All languages"
            count={dashboard?.projects.length ?? 0}
          />
          {languages.map((item) => {
            const count =
              dashboard?.projects.filter(
                (project) => project.language === item
              ).length ?? 0;
            return (
              <FilterTab
                key={item}
                active={language === item}
                onClick={() => setLanguage(item)}
                label={item}
                count={count}
              />
            );
          })}
        </div>
        <span className="toolbar-meta ml-auto text-[11px] whitespace-nowrap text-faint">
          {normalizedQuery ? `Filtered by “${query}” · ` : ""}
          {projects.length} of {dashboard?.totalProjects ?? 0}
        </span>
      </div>

      <Panel flush className="flex-1">
        {projects.length === 0 ? (
          <EmptyState
            icon={FolderKanban}
            title={
              normalizedQuery
                ? "No projects match your search"
                : "No projects registered"
            }
            description={
              normalizedQuery
                ? "Try clearing the search or selecting another language."
                : "Add a local folder to analyze its manifests, Git state, and diagnostics. Developaa reads it in place and does not modify project files."
            }
            action={
              !normalizedQuery ? (
                <button
                  type="button"
                  className="inline-flex h-7 items-center gap-1.5 rounded border border-line bg-raised px-2.5 text-[10.5px] text-foreground hover:bg-overlay disabled:opacity-50"
                  onClick={() => void addProject()}
                  disabled={!api?.live}
                >
                  <FolderPlus size={12} />
                  Add project
                </button>
              ) : undefined
            }
          />
        ) : (
          <ProjectTable projects={projects} onOpen={onOpenProject} />
        )}
      </Panel>
    </div>
  );
}

function FilterTab({
  active,
  onClick,
  label,
  count,
}: {
  active: boolean;
  onClick: () => void;
  label: string;
  count: number;
}) {
  return (
    <button
      type="button"
      className={cn(
        "filter-tab inline-flex h-[23px] items-center gap-1.5 rounded-[2px] px-2.5 text-[11px] whitespace-nowrap text-muted-foreground transition-colors hover:bg-overlay hover:text-foreground",
        active && "active bg-primary text-primary-foreground"
      )}
      onClick={onClick}
    >
      {label}
      <span
        className={cn(
          "text-[10px] tabular-nums text-faint",
          active && "text-primary-foreground/80"
        )}
      >
        {count}
      </span>
    </button>
  );
}
