import type { GitStatus, ProjectSummary, View } from "./types";

/** Number of staged, modified, untracked, deleted, and renamed paths. */
export function gitChangeCount(git?: GitStatus): number {
  if (!git?.isRepository) {
    return 0;
  }
  return (
    git.staged + git.modified + git.untracked + git.deleted + git.renamed
  );
}

export function totalGitChanges(projects: ProjectSummary[]): number {
  return projects.reduce(
    (sum, project) => sum + gitChangeCount(project.git),
    0
  );
}

export function dirtyProjectCount(projects: ProjectSummary[]): number {
  return projects.filter((project) => gitChangeCount(project.git) > 0).length;
}

function lastActivityAt(project: ProjectSummary): number {
  const value = project.activity?.updatedAt ?? project.lastSeenAt;
  const timestamp = new Date(value).getTime();
  return Number.isNaN(timestamp) ? 0 : timestamp;
}

export function recentProject(
  projects: ProjectSummary[]
): ProjectSummary | undefined {
  return [...projects].sort(
    (left, right) => lastActivityAt(right) - lastActivityAt(left)
  )[0];
}

export function isRecentlyActive(
  project: ProjectSummary,
  windowMinutes = 15
): boolean {
  return Date.now() - lastActivityAt(project) <= windowMinutes * 60_000;
}

/** The repository whose branch best represents the current view. */
export function focusProject(
  projects: ProjectSummary[],
  view: View
): ProjectSummary | undefined {
  if (view.name === "project") {
    const current = projects.find((project) => project.id === view.id);
    if (current) {
      return current;
    }
  }

  const repositories = projects.filter((project) => project.git?.isRepository);
  return recentProject(repositories.length > 0 ? repositories : projects);
}

export interface IdeBridge {
  name: string;
  version: string;
  activeFile?: string;
  lastSeenAt: string;
  live: boolean;
  projectCount: number;
}

/**
 * Collapse the per-project IDE metadata into one row per connector. A bridge
 * is shown as live only when one of its projects reported activity recently.
 */
export function collectIdeBridges(projects: ProjectSummary[]): IdeBridge[] {
  const groups = new Map<string, ProjectSummary[]>();
  for (const project of projects) {
    const name = project.ide?.name?.trim() || "IDE";
    const group = groups.get(name);
    if (group) {
      group.push(project);
    } else {
      groups.set(name, [project]);
    }
  }

  return Array.from(groups.entries())
    .map(([name, group]) => {
      const latest = recentProject(group) ?? group[0];
      return {
        name,
        version: latest.ide.version,
        activeFile: latest.activity?.activeFile,
        lastSeenAt: latest.activity?.updatedAt ?? latest.lastSeenAt,
        live: isRecentlyActive(latest),
        projectCount: group.length,
      };
    })
    .sort((left, right) => {
      if (left.live !== right.live) {
        return left.live ? -1 : 1;
      }
      const leftTime = new Date(left.lastSeenAt).getTime() || 0;
      const rightTime = new Date(right.lastSeenAt).getTime() || 0;
      return rightTime - leftTime;
    });
}

export function fileName(path?: string | null): string {
  if (!path) {
    return "";
  }
  const parts = path.replace(/\\/g, "/").split("/").filter(Boolean);
  return parts[parts.length - 1] ?? path;
}
