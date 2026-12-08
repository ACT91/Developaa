import { Check, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

import { ActivityBar, type ActivityTarget } from "./components/ActivityBar";
import { BottomPanel } from "./components/BottomPanel";
import { Breadcrumbs } from "./components/Breadcrumbs";
import {
  CommandPalette,
  type PaletteCommand,
} from "./components/CommandPalette";
import { EditorTabs } from "./components/EditorTabs";
import { ExplorerSidebar } from "./components/ExplorerSidebar";
import { StatusBar } from "./components/StatusBar";
import { TitleBar } from "./components/TitleBar";
import { applyTheme, getInitialTheme, type Theme } from "./lib/theme";
import type { View } from "./lib/types";
import { viewKey, viewTitle } from "./lib/views";
import { useDevelopaa } from "./state/DevelopaaProvider";
import { DashboardView } from "./views/DashboardView";
import { DiagnosticsView } from "./views/DiagnosticsView";
import { GitView } from "./views/GitView";
import { ProjectView } from "./views/ProjectView";
import { ProjectsView } from "./views/ProjectsView";
import { SettingsView } from "./views/SettingsView";

const HOME_VIEW: View = { name: "dashboard" };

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

  const [tabs, setTabs] = useState<View[]>([HOME_VIEW]);
  const [view, setView] = useState<View>(HOME_VIEW);
  const [query, setQuery] = useState("");
  const [theme, setTheme] = useState<Theme>(() => getInitialTheme());
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [panelOpen, setPanelOpen] = useState(
    () => window.innerWidth >= 1200
  );
  const [paletteOpen, setPaletteOpen] = useState(false);
  const contentRef = useRef<HTMLElement>(null);

  const live = api?.live ?? false;
  const title = viewTitle(view, dashboard);

  const navigate = useCallback((next: View) => {
    setTabs((current) =>
      current.some((tab) => viewKey(tab) === viewKey(next))
        ? current
        : [...current, next]
    );
    setView(next);
    if (next.name !== "project") {
      setQuery("");
    }
  }, []);

  const openProject = useCallback(
    (id: string) => {
      navigate({ name: "project", id });
    },
    [navigate]
  );

  const closePalette = useCallback(() => setPaletteOpen(false), []);

  const closeTab = useCallback(
    (target: View) => {
      if (target.name === "dashboard") {
        return;
      }
      const key = viewKey(target);
      const index = tabs.findIndex((tab) => viewKey(tab) === key);
      if (index === -1) {
        return;
      }
      const remaining = tabs.filter((tab) => viewKey(tab) !== key);
      setTabs(remaining);
      if (viewKey(view) === key) {
        setView(remaining[Math.max(0, index - 1)] ?? HOME_VIEW);
      }
    },
    [tabs, view]
  );

  const toggleTheme = useCallback(() => {
    setTheme((current) => (current === "dark" ? "light" : "dark"));
  }, []);

  const handleActivity = (target: ActivityTarget) => {
    const next: View = { name: target };
    if (viewKey(view) === viewKey(next) && sidebarOpen) {
      setSidebarOpen(false);
      return;
    }
    setSidebarOpen(true);
    navigate(next);
  };

  useEffect(() => {
    contentRef.current?.scrollTo({ top: 0 });
  }, [view]);

  useEffect(() => {
    document.title = `${title} — Developaa`;
  }, [title]);

  useEffect(() => {
    applyTheme(theme);
    void import("@tauri-apps/api/window")
      .then(({ getCurrentWindow }) => {
        if ("__TAURI_INTERNALS__" in window) {
          void getCurrentWindow().setTheme(theme).catch(() => undefined);
        }
      })
      .catch(() => undefined);
  }, [theme]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const modifier = event.ctrlKey || event.metaKey;
      if (!modifier) {
        return;
      }
      const key = event.key.toLowerCase();
      if (event.shiftKey && key === "p") {
        event.preventDefault();
        setPaletteOpen(true);
        return;
      }
      if (!event.shiftKey && key === "p") {
        event.preventDefault();
        setPaletteOpen(true);
        return;
      }
      if (key === "b") {
        event.preventDefault();
        setSidebarOpen((open) => !open);
        return;
      }
      if (key === "j") {
        event.preventDefault();
        setPanelOpen((open) => !open);
        return;
      }
      if (key === "w" && view.name !== "dashboard") {
        event.preventDefault();
        closeTab(view);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [closeTab, view]);

  const commands: PaletteCommand[] = [
    {
      id: "go.overview",
      label: "Go to Overview",
      detail: "Navigation",
      run: () => navigate(HOME_VIEW),
    },
    {
      id: "go.projects",
      label: "Go to Projects",
      detail: "Navigation",
      run: () => navigate({ name: "projects" }),
    },
    {
      id: "go.diagnostics",
      label: "Go to Diagnostics",
      detail: "Navigation",
      run: () => navigate({ name: "diagnostics" }),
    },
    {
      id: "go.git",
      label: "Go to Git Activity",
      detail: "Navigation",
      run: () => navigate({ name: "git" }),
    },
    {
      id: "go.settings",
      label: "Go to Settings",
      detail: "Navigation",
      run: () => navigate({ name: "settings" }),
    },
    {
      id: "view.theme",
      label: `Switch to ${theme === "dark" ? "Light" : "Dark"} Theme`,
      detail: "Appearance",
      keywords: "color mode dark light",
      run: toggleTheme,
    },
    {
      id: "view.refresh",
      label: "Refresh Analysis",
      detail: "Developaa",
      keywords: "reload rescan",
      run: refresh,
    },
    {
      id: "view.sidebar",
      label: `${sidebarOpen ? "Hide" : "Show"} Primary Side Bar`,
      detail: "View",
      run: () => setSidebarOpen((open) => !open),
    },
    {
      id: "view.panel",
      label: `${panelOpen ? "Hide" : "Show"} Panel`,
      detail: "View",
      run: () => setPanelOpen((open) => !open),
    },
    ...(dashboard?.projects ?? []).map<PaletteCommand>((project) => ({
      id: `project.${project.id}`,
      label: `Open Project: ${project.name}`,
      detail: project.framework ?? project.language,
      keywords: project.rootPath,
      run: () => navigate({ name: "project", id: project.id }),
    })),
  ];

  if (view.name !== "dashboard") {
    commands.splice(5, 0, {
      id: "tab.close",
      label: "Close Active Editor",
      detail: title,
      keywords: "tab close",
      run: () => closeTab(view),
    });
  }

  return (
    <div className={`app-shell${sidebarOpen ? "" : " sidebar-hidden"}`}>
      <TitleBar
        query={query}
        onQuery={setQuery}
        live={live}
        endpoint={runtime?.endpoint}
        lastUpdated={lastUpdated}
        refreshing={refreshing}
        onRefresh={refresh}
        onOpenPalette={() => setPaletteOpen(true)}
        theme={theme}
        onToggleTheme={toggleTheme}
      />

      <div className="workbench">
        <ActivityBar
          view={view}
          live={live}
          errorCount={dashboard?.totalErrors ?? 0}
          onSelect={handleActivity}
        />

        {sidebarOpen ? (
          <ExplorerSidebar
            tabs={tabs}
            view={view}
            dashboard={dashboard}
            live={live}
            onSelectView={navigate}
            onCloseTab={closeTab}
          />
        ) : null}

        <div className="editor-shell">
          <EditorTabs
            tabs={tabs}
            view={view}
            dashboard={dashboard}
            onSelect={navigate}
            onClose={closeTab}
            sidebarOpen={sidebarOpen}
            onToggleSidebar={() => setSidebarOpen((open) => !open)}
            panelOpen={panelOpen}
            onTogglePanel={() => setPanelOpen((open) => !open)}
          />
          <Breadcrumbs
            view={view}
            dashboard={dashboard}
            onNavigate={navigate}
          />

          {error ? (
            <div className="banner" role="alert">
              <span>{error}</span>
              <button type="button" className="link-button" onClick={refresh}>
                Retry
              </button>
            </div>
          ) : null}

          <main className="editor-content" ref={contentRef}>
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
            {view.name === "settings" ? (
              <SettingsView theme={theme} onThemeChange={setTheme} />
            ) : null}
          </main>

          {panelOpen ? (
            <BottomPanel
              dashboard={dashboard}
              runtime={runtime}
              lastUpdated={lastUpdated}
              onClose={() => setPanelOpen(false)}
              onOpenProject={openProject}
              onOpenDiagnostics={() => navigate({ name: "diagnostics" })}
            />
          ) : null}
        </div>
      </div>

      <StatusBar
        live={live}
        endpoint={runtime?.endpoint}
        lastUpdated={lastUpdated}
        errorCount={dashboard?.totalErrors ?? 0}
        warningCount={dashboard?.totalWarnings ?? 0}
        theme={theme}
        panelOpen={panelOpen}
        onTogglePanel={() => setPanelOpen((open) => !open)}
        onToggleTheme={toggleTheme}
        onOpenDiagnostics={() => navigate({ name: "diagnostics" })}
      />

      <CommandPalette
        open={paletteOpen}
        commands={commands}
        onClose={closePalette}
      />

      {notice ? (
        <div className="toast" role="status">
          <span className="toast-icon">
            <Check size={12} />
          </span>
          <span>{notice}</span>
          <button
            type="button"
            className="toast-close"
            onClick={dismissNotice}
            aria-label="Dismiss notification"
          >
            <X size={11} />
          </button>
        </div>
      ) : null}
    </div>
  );
}
