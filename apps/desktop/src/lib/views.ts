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
    case "settings":
      return "Settings";
    default:
      return "Overview";
  }
}

export function activityForView(
  view: View
): "dashboard" | "projects" | "diagnostics" | "git" | "settings" {
  return view.name === "project" ? "projects" : view.name;
}
