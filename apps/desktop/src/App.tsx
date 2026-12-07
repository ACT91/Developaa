import { Check, X } from "lucide-react";
import { useMemo, useState } from "react";

import { Sidebar } from "./components/Sidebar";
import { Topbar } from "./components/Topbar";
import type { View } from "./lib/types";
import { useDevelopaa } from "./state/DevelopaaProvider";
import { DashboardView } from "./views/DashboardView";
import { DiagnosticsView } from "./views/DiagnosticsView";
import { GitView } from "./views/GitView";
import { ProjectView } from "./views/ProjectView";
import { ProjectsView } from "./views/ProjectsView";
import { SettingsView } from "./views/SettingsView";

export default function App() {
  const {
    dashboard,
    api,
    runtime,
    lastUpdated,
    refreshing,
    refresh,
    error,
    notice,
    dismissNotice,
  } = useDevelopaa();
  const [view, setView] = useState<View>({ name: "dashboard" });
  const [query, setQuery] = useState("");

  const title = useMemo(() => {
    if (view.name === "project") {
      const project = dashboard?.projects.find((item) => item.id === view.id);
      return project?.name ?? "Project";
    }
    switch (view.name) {
      case "projects":
        return "Projects";
      case "diagnostics":
        return "Diagnostics";
      case "git":
        return "Git activity";
      case "settings":
        return "Settings";
      default:
        return "Overview";
    }
  }, [view, dashboard]);

  const navigate = (next: View) => {
    setView(next);
    if (next.name !== "project") {
      setQuery("");
    }
    window.scrollTo({ top: 0, behavior: "smooth" });
  };

  const openProject = (id: string) => {
    setView({ name: "project", id });
    setQuery("");
    window.scrollTo({ top: 0, behavior: "smooth" });
  };

  return (
    <div className="app-shell">
      <Sidebar
        view={view}
        live={api?.live ?? false}
        projectCount={dashboard?.totalProjects ?? 0}
        averageHealth={dashboard?.averageHealth ?? 100}
        onNavigate={navigate}
      />

      <div className="main-shell">
        <Topbar
          title={title}
          query={query}
          onQuery={setQuery}
          live={api?.live ?? false}
          endpoint={runtime?.endpoint}
          lastUpdated={lastUpdated}
          onRefresh={refresh}
          refreshing={refreshing}
        />

        {error ? (
          <div className="inline-banner" role="alert">
            <span>{error}</span>
            <button type="button" className="link-button" onClick={refresh}>
              Retry
            </button>
          </div>
        ) : null}

        <main className="main-content">
          {view.name === "dashboard" ? (
            <DashboardView
              query={query}
              onNavigate={navigate}
              onOpenProject={openProject}
            />
          ) : null}
          {view.name === "projects" ? (
            <ProjectsView query={query} onOpenProject={openProject} />
          ) : null}
          {view.name === "project" ? (
            <ProjectView
              projectId={view.id}
              query={query}
              onBack={() => navigate({ name: "projects" })}
              onNavigate={navigate}
            />
          ) : null}
          {view.name === "diagnostics" ? (
            <DiagnosticsView query={query} onOpenProject={openProject} />
          ) : null}
          {view.name === "git" ? (
            <GitView query={query} onOpenProject={openProject} />
          ) : null}
          {view.name === "settings" ? <SettingsView /> : null}
        </main>
      </div>

      {notice ? (
        <div className="toast" role="status">
          <span className="toast-icon">
            <Check size={14} />
          </span>
          <span>{notice}</span>
          <button
            type="button"
            className="toast-close"
            onClick={dismissNotice}
            aria-label="Dismiss notification"
          >
            <X size={13} />
          </button>
        </div>
      ) : null}
    </div>
  );
}
