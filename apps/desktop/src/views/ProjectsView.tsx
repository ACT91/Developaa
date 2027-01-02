import { FolderKanban, FolderPlus } from "lucide-react";
import { useMemo, useState } from "react";

import { EmptyState } from "../components/EmptyState";
import { ErrorState } from "../components/ErrorState";
import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { ProjectTable } from "../components/ProjectTable";
import { Button } from "../components/ui/button";
import { ToggleGroup, ToggleGroupItem } from "../components/ui/toggle-group";
import { cn } from "../lib/utils";
import { useDevelopaa } from "../state/DevelopaaProvider";

interface ProjectsViewProps {
  query: string;
  onOpenProject: (id: string) => void;
}

export function ProjectsView({ query, onOpenProject }: ProjectsViewProps) {
  const { dashboard, addProject, api, loading, error, refresh } = useDevelopaa();
  const [language, setLanguage] = useState("all");
  const normalizedQuery = query.trim().toLowerCase();

  const languages = useMemo(() => {
    if (!dashboard) return [];
    return Array.from(
      new Set(dashboard.projects.map((project) => project.language))
    ).sort((l, r) => l.localeCompare(r));
  }, [dashboard]);

  const projects = useMemo(() => {
    if (!dashboard) return [];
    return dashboard.projects.filter((project) => {
      const matchesLanguage = language === "all" || project.language === language;
      const matchesQuery =
        !normalizedQuery ||
        [project.name, project.rootPath, project.language, project.framework]
          .filter(Boolean)
          .some((value) => value!.toLowerCase().includes(normalizedQuery));
      return matchesLanguage && matchesQuery;
    });
  }, [dashboard, language, normalizedQuery]);

  if (!dashboard) {
    return (
      <div className="page p-3">
        <h1 className="sr-only">Projects</h1>
        {error ? (
          <ErrorState
            title="Could not load projects"
            message={error}
            onRetry={refresh}
          />
        ) : loading ? (
          <LoadingState label="Loading projects…" />
        ) : (
          <ErrorState
            title="Projects unavailable"
            message="No workspace data is available from the local runtime."
            onRetry={refresh}
          />
        )}
      </div>
    );
  }

  return (
    <div className="page page-fill mx-auto flex min-h-full w-full max-w-[1800px] flex-col px-[18px] pt-[14px] pb-[22px]">
      <h1 className="sr-only">Projects</h1>
      <div className="toolbar mb-3 flex min-h-[26px] flex-wrap items-center gap-2">
        <Button
          variant="secondary"
          size="default"
          onClick={() => void addProject()}
          disabled={!api?.live}
          title={!api?.live ? "Requires the desktop runtime" : undefined}
        >
          <FolderPlus size={13} aria-hidden="true" />
          Add project
        </Button>
        {!api?.live ? (
          <span className="text-[10px] text-faint">
            Adding projects requires the desktop runtime.
          </span>
        ) : null}

        <ToggleGroup
          type="single"
          value={language}
          onValueChange={(value) => {
            if (value) setLanguage(value);
          }}
          aria-label="Filter by language"
          className="filter-tabs inline-flex items-center gap-px rounded-[4px] border border-line bg-raised p-px"
        >
          <ToggleGroupItem
            value="all"
            aria-pressed={language === "all"}
            className={cn(
              "filter-tab inline-flex h-6 items-center gap-1.5 rounded-[2px] px-2.5 text-[11px] font-normal whitespace-nowrap text-muted-foreground hover:bg-overlay hover:text-foreground data-[state=on]:bg-primary data-[state=on]:text-primary-foreground"
            )}
          >
            All languages
            <span
              className={cn(
                "text-[10px] tabular-nums text-faint",
                language === "all" && "text-primary-foreground/80"
              )}
            >
              {dashboard?.projects.length ?? 0}
            </span>
          </ToggleGroupItem>
          {languages.map((item) => {
            const count =
              dashboard?.projects.filter((p) => p.language === item).length ?? 0;
            return (
              <ToggleGroupItem
                key={item}
                value={item}
                aria-pressed={language === item}
                className="filter-tab inline-flex h-6 items-center gap-1.5 rounded-[2px] px-2.5 text-[11px] font-normal whitespace-nowrap text-muted-foreground hover:bg-overlay hover:text-foreground data-[state=on]:bg-primary data-[state=on]:text-primary-foreground"
              >
                {item}
                <span
                  className={cn(
                    "text-[10px] tabular-nums text-faint",
                    language === item && "text-primary-foreground/80"
                  )}
                >
                  {count}
                </span>
              </ToggleGroupItem>
            );
          })}
        </ToggleGroup>

        <span className="toolbar-meta ml-auto text-[11px] whitespace-nowrap text-faint">
          {normalizedQuery ? `Filtered by "${query}" · ` : ""}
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
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => void addProject()}
                  disabled={!api?.live}
                  title={!api?.live ? "Requires the desktop runtime" : undefined}
                >
                  <FolderPlus size={12} aria-hidden="true" />
                  Add project
                </Button>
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
