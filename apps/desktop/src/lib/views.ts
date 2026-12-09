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
    case "diagnostics":
      return "Diagnostics";
    case "git":
      return "Git Activity";
    case "api":
      return "API Inspector";
    case "database":
      return "Database Inspector";
    case "extensions":
      return "Extensions";
    case "settings":
      return "Settings";
    default:
      return "Overview";
  }
}

export function activityForView(
  view: View
):
  | "dashboard"
  | "projects"
  | "diagnostics"
  | "git"
  | "api"
  | "database"
  | "extensions"
  | "settings" {
  return view.name === "project" ? "projects" : view.name;
}
