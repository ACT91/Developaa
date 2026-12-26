import type {
  DashboardSnapshot,
  DiagnosticCoverage,
  DiagnosticCoverageState,
  ProjectSummary,
} from "./types";

export interface CoverageCarrier {
  diagnosticCoverage?: DiagnosticCoverage | null;
}

export interface EmptyStateCopy {
  title: string;
  description: string;
}

export interface DiagnosticCoverageCounts {
  total: number;
  connected: number;
  collected: number;
  current: number;
  stale: number;
  notCollected: number;
}

export function coverageState(
  coverage?: DiagnosticCoverage | null
): DiagnosticCoverageState {
  return coverage?.state ?? "not_collected";
}

export function isCurrentCoverage(
  state?: DiagnosticCoverageState | null
): boolean {
  return state === "connected" || state === "collected";
}

export function coverageLabel(coverage?: DiagnosticCoverage | null): string {
  switch (coverageState(coverage)) {
    case "connected":
      return "Connected";
    case "collected":
      return "Recent collection";
    case "stale":
      return "Stale";
    default:
      return "Not collected";
  }
}

export function coverageSentence(coverage?: DiagnosticCoverage | null): string {
  const source = coverage?.source?.trim();
  switch (coverageState(coverage)) {
    case "connected":
      return source ? `Connected via ${source}` : "Connected editor";
    case "collected":
      return source ? `Recently collected via ${source}` : "Recently collected";
    case "stale":
      return source ? `Stale diagnostics from ${source}` : "Stale diagnostics";
    default:
      return "No diagnostics collected";
  }
}

export function projectHealthLabel(
  project: Pick<ProjectSummary, "analysis" | "diagnosticCoverage">
): string {
  return project.analysis.healthScore !== undefined
    ? `${project.analysis.healthScore}/100`
    : coverageLabel(project.diagnosticCoverage);
}

export function countDiagnosticCoverage(
  items: CoverageCarrier[]
): DiagnosticCoverageCounts {
  const counts: DiagnosticCoverageCounts = {
    total: items.length,
    connected: 0,
    collected: 0,
    current: 0,
    stale: 0,
    notCollected: 0,
  };
  for (const item of items) {
    switch (coverageState(item.diagnosticCoverage)) {
      case "connected":
        counts.connected += 1;
        counts.current += 1;
        break;
      case "collected":
        counts.collected += 1;
        counts.current += 1;
        break;
      case "stale":
        counts.stale += 1;
        break;
      default:
        counts.notCollected += 1;
    }
  }
  return counts;
}

function workspacesHave(count: number): string {
  return count === 1 ? "1 workspace has" : `${count} workspaces have`;
}

export function dashboardDiagnosticsEmptyCopy(projects: ProjectSummary[]): string {
  const counts = countDiagnosticCoverage(projects);
  if (counts.total === 0) {
    return "No workspaces registered yet. Add a project to get started.";
  }
  if (counts.current === 0) {
    if (counts.stale > 0) {
      return `No current diagnostics. ${workspacesHave(counts.stale)} stale stored results; reconnect an editor to refresh.`;
    }
    return "No diagnostics collected yet. Connect an editor to collect diagnostics for your workspaces.";
  }
  if (counts.current < counts.total) {
    const missing = counts.total - counts.current;
    return `${counts.current} of ${counts.total} workspaces have current diagnostics; ${workspacesHave(missing)} no current diagnostics.`;
  }
  return `All ${counts.total} ${counts.total === 1 ? "workspace has" : "workspaces have"} current diagnostics and no reported errors or warnings.`;
}

export function diagnosticsEmptyState(items: CoverageCarrier[]): EmptyStateCopy {
  const counts = countDiagnosticCoverage(items);
  if (counts.total === 0) {
    return {
      title: "No projects registered",
      description:
        "Add a project, then connect an editor to collect diagnostics. Developaa does not scan source files on its own.",
    };
  }
  if (counts.current === 0) {
    if (counts.stale > 0) {
      return {
        title: "Diagnostics are stale",
        description: `No editor is currently reporting diagnostics. ${workspacesHave(counts.stale)} stale stored results; reconnect an editor to refresh them.`,
      };
    }
    return {
      title: "No diagnostics collected",
      description:
        "Connect an editor to publish diagnostics for your workspaces. Developaa does not scan source files on its own.",
    };
  }
  if (counts.current < counts.total) {
    const missing = counts.total - counts.current;
    return {
      title: "No diagnostics reported",
      description: `${counts.current} of ${counts.total} workspaces have current diagnostics with no reported issues; ${workspacesHave(missing)} no current diagnostics.`,
    };
  }
  return {
    title: "No diagnostics reported",
    description:
      "All workspaces have current diagnostics and no reported issues.",
  };
}

export function projectDiagnosticsEmptyState(
  coverage?: DiagnosticCoverage | null
): EmptyStateCopy {
  switch (coverageState(coverage)) {
    case "connected":
    case "collected":
      return {
        title: "No diagnostics reported",
        description:
          "The current diagnostic source reports no errors, warnings, information, or hints for this project.",
      };
    case "stale":
      return {
        title: "Diagnostics are stale",
        description:
          "No editor is currently reporting diagnostics for this project. Reconnect the editor to refresh stored results.",
      };
    default:
      return {
        title: "Diagnostics not collected",
        description:
          "No editor connector has published diagnostics for this project yet. Connect an editor to collect them.",
      };
  }
}

export function dashboardScanSummary(dashboard: DashboardSnapshot): string {
  const counts = countDiagnosticCoverage(dashboard.projects);
  if (counts.total === 0) {
    return "0 workspaces";
  }
  const workspaceWord = counts.total === 1 ? "workspace" : "workspaces";
  if (dashboard.averageHealth !== undefined) {
    const partial =
      counts.current < counts.total
        ? ` · ${counts.current}/${counts.total} with current diagnostics`
        : "";
    return `${counts.total} ${workspaceWord} · ${dashboard.totalErrors} errors · ${dashboard.totalWarnings} warnings · health ${dashboard.averageHealth}${partial}`;
  }
  if (counts.current === 0) {
    return `${counts.total} ${workspaceWord} · diagnostics ${
      counts.stale > 0 ? "stale" : "not collected"
    } · 0/${counts.total} with current diagnostics`;
  }
  return `${counts.total} ${workspaceWord} · ${dashboard.totalErrors} stored errors · ${dashboard.totalWarnings} stored warnings · ${counts.current}/${counts.total} with current diagnostics`;
}

export function dashboardFindingsSummary(dashboard: DashboardSnapshot): string {
  const counts = countDiagnosticCoverage(dashboard.projects);
  if (counts.total === 0) {
    return "No workspaces registered";
  }
  const workspaceWord = counts.total === 1 ? "workspace" : "workspaces";
  if (counts.current === 0) {
    return counts.stale > 0
      ? `Stored diagnostics are stale for ${counts.stale} of ${counts.total} ${workspaceWord}`
      : `No diagnostics collected yet for ${counts.total} ${workspaceWord}`;
  }
  const findings = dashboard.totalErrors + dashboard.totalWarnings;
  return `${findings} actionable findings across ${counts.total} ${workspaceWord} · ${counts.current}/${counts.total} with current diagnostics`;
}
