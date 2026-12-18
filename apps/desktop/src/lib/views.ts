import type { DashboardSnapshot, View } from "./types";

export function viewKey(view: View): string {
  return view.name === "project" ? `project:${view.id}` : view.name;
}

export function viewTitle(
  view: View,
  dashboard?: DashboardSnapshot | null
): string {
  if (view.name === "project") {
    return (
      dashboard?.projects.find((project) => project.id === view.id)?.name ??
      "Project"
    );
  }
  switch (view.name) {
    case "projects":
      return "Projects";
    case "search":
      return "Search";
    case "environment":
      return "Environment";
    case "services":
      return "Services";
    case "diagnostics":
      return "Diagnostics";
    case "git":
      return "Git Activity";
    case "api":
      return "API Inspector";
    case "database":
      return "Database Inspector";
    case "security":
      return "Security";
    case "extensions":
      return "Extensions & Integrations";
    case "settings":
      return "Settings";
    case "onboarding":
      return "Welcome";
    default:
      return "Overview";
  }
}

export function activityForView(
  view: View
):
  | "dashboard"
  | "projects"
  | "search"
  | "environment"
  | "services"
  | "diagnostics"
  | "git"
  | "api"
  | "database"
  | "security"
  | "extensions"
  | "settings" {
  if (view.name === "project") {
    return "projects";
  }
  if (view.name === "onboarding") {
    return "dashboard";
  }
  return view.name;
}
