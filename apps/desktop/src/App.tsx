import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import { X } from "lucide-react";
import { Button } from "./components/ui/button";
import { Alert } from "./components/ui/alert";
import { Toaster } from "./components/ui/sonner";

import { ActivityBar, type ActivityTarget } from "./components/ActivityBar";
import { BottomPanel } from "./components/BottomPanel";
import {
  CommandPalette,
  type PaletteCommand,
} from "./components/CommandPalette";
import { EditorTabs } from "./components/EditorTabs";
import { ResizeHandle } from "./components/ResizeHandle";
import { StatusBar } from "./components/StatusBar";
import { TitleBar } from "./components/TitleBar";
import { WorkspaceSidebar } from "./components/WorkspaceSidebar";
import {
  EXPLORER_WIDTH_DEFAULT,
  EXPLORER_WIDTH_MAX,
  EXPLORER_WIDTH_MIN,
  PANEL_HEIGHT_DEFAULT,
  PANEL_HEIGHT_MIN,
  panelHeightMax,
  useResize,
} from "./lib/layout";
import {
  hasDismissedOnboarding,
  markOnboardingDismissed,
} from "./lib/onboarding";
import {
  applyTheme,
  getInitialTheme,
  pairedTheme,
  themeDefinition,
  themeScheme,
  type Theme,
} from "./lib/theme";
import type { View } from "./lib/types";
import { cn } from "./lib/utils";
import { viewKey, viewTitle } from "./lib/views";
import { totalGitChanges } from "./lib/workspace";
import { useDevelopaa } from "./state/DevelopaaProvider";
import { ApiView } from "./views/ApiView";
import { DashboardView } from "./views/DashboardView";
import { DatabaseView } from "./views/DatabaseView";
import { DiagnosticsView } from "./views/DiagnosticsView";
import { EnvironmentView } from "./views/EnvironmentView";
import { ExtensionsView } from "./views/ExtensionsView";
import { GitView } from "./views/GitView";
import { OnboardingView } from "./views/OnboardingView";
import { ProjectView } from "./views/ProjectView";
import { ProjectsView } from "./views/ProjectsView";
import { SearchView } from "./views/SearchView";
import { SecurityView } from "./views/SecurityView";
import { ServicesView } from "./views/ServicesView";
import { SettingsView } from "./views/SettingsView";

const HOME_VIEW: View = { name: "dashboard" };

interface NavigationState {
  tabs: View[];
  current: View;
  history: View[];
  index: number;
}

type NavigationAction =
  | { type: "push"; view: View }
  | { type: "back" }
  | { type: "forward" }
  | { type: "close"; view: View }
  | { type: "removeProject"; id: string };

const INITIAL_NAVIGATION: NavigationState = {
  tabs: [HOME_VIEW],
  current: HOME_VIEW,
  history: [HOME_VIEW],
  index: 0,
};

function ensureTab(tabs: View[], view: View): View[] {
  return tabs.some((tab) => viewKey(tab) === viewKey(view))
    ? tabs
    : [...tabs, view];
}

function navigationReducer(
  state: NavigationState,
  action: NavigationAction
): NavigationState {
  switch (action.type) {
    case "push": {
      const tabs = ensureTab(state.tabs, action.view);
      if (viewKey(state.current) === viewKey(action.view)) {
        return {
          ...state,
          tabs: tabs.map((tab) =>
            viewKey(tab) === viewKey(action.view) ? action.view : tab
          ),
          current: action.view,
        };
      }
      const history = [
        ...state.history.slice(0, state.index + 1),
        action.view,
      ].slice(-50);
      return {
        tabs,
        current: action.view,
        history,
        index: history.length - 1,
      };
    }
    case "back": {
      if (state.index <= 0) {
        return state;
      }
      const index = state.index - 1;
      const current = state.history[index];
      return {
        ...state,
        index,
        current,
        tabs: ensureTab(state.tabs, current),
      };
    }
    case "forward": {
      if (state.index >= state.history.length - 1) {
        return state;
      }
      const index = state.index + 1;
      const current = state.history[index];
      return {
        ...state,
        index,
        current,
        tabs: ensureTab(state.tabs, current),
      };
    }
    case "close": {
      if (action.view.name === "dashboard") {
        return state;
      }
      const key = viewKey(action.view);
      const tabIndex = state.tabs.findIndex((tab) => viewKey(tab) === key);
      if (tabIndex === -1) {
        return state;
      }
      const tabs = state.tabs.filter((tab) => viewKey(tab) !== key);
      if (viewKey(state.current) !== key) {
        return { ...state, tabs };
      }
      const current = tabs[Math.max(0, tabIndex - 1)] ?? HOME_VIEW;
      const history = [...state.history];
      history[state.index] = current;
      return { ...state, tabs, current, history };
    }
    case "removeProject": {
      const matches = (tab: View) =>
        tab.name === "project" && tab.id === action.id;
      const tabIndex = state.tabs.findIndex(matches);
      if (tabIndex === -1) {
        return state;
      }
      const tabs = state.tabs.filter((tab) => !matches(tab));
      const current = matches(state.current)
        ? tabs[Math.max(0, tabIndex - 1)] ?? HOME_VIEW
        : state.current;
      const history = state.history.map((entry) =>
        matches(entry) ? current : entry
      );
      return { ...state, tabs, current, history };
    }
    default:
      return state;
  }
}

export default function App() {
  const {
    dashboard,
    api,
    runtime,
    lastUpdated,
    refreshing,
    refresh,
    error,
  } = useDevelopaa();

  const [nav, dispatch] = useReducer(navigationReducer, INITIAL_NAVIGATION);
  const [query, setQuery] = useState("");
  const [theme, setTheme] = useState<Theme>(() => getInitialTheme());
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [panelOpen, setPanelOpen] = useState(
    () => window.innerWidth >= 1200
  );
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [dismissedError, setDismissedError] = useState<string | null>(null);
  const [onboardingDismissed, setOnboardingDismissed] = useState(() =>
    hasDismissedOnboarding()
  );
  const firstRunChecked = useRef(false);
  const contentRef = useRef<HTMLElement>(null);

  const explorer = useResize({
    storageKey: "developaa.layout.explorer",
    initial: EXPLORER_WIDTH_DEFAULT,
    min: EXPLORER_WIDTH_MIN,
    max: EXPLORER_WIDTH_MAX,
    axis: "x",
  });
  const panel = useResize({
    storageKey: "developaa.layout.panel",
    initial: PANEL_HEIGHT_DEFAULT,
    min: PANEL_HEIGHT_MIN,
    max: panelHeightMax,
    axis: "y",
    invert: true,
  });

  const { tabs, current: view, history, index } = nav;
  const canGoBack = index > 0;
  const canGoForward = index < history.length - 1;
  const live = api?.live ?? false;
  const title = viewTitle(view, dashboard);
  const changeCount = totalGitChanges(dashboard?.projects ?? []);

  const navigate = useCallback((next: View) => {
    dispatch({ type: "push", view: next });
  }, []);

  const back = useCallback(() => dispatch({ type: "back" }), []);
  const forward = useCallback(() => dispatch({ type: "forward" }), []);

  const openProject = useCallback(
    (id: string) => {
      navigate({ name: "project", id });
    },
    [navigate]
  );

  const closePalette = useCallback(() => setPaletteOpen(false), []);

  const skipOnboarding = useCallback(() => {
    markOnboardingDismissed();
    setOnboardingDismissed(true);
    dispatch({ type: "close", view: { name: "onboarding" } });
  }, []);

  const closeTab = useCallback(
    (target: View) => {
      if (target.name === "dashboard") {
        return;
      }
      if (target.name === "onboarding") {
        markOnboardingDismissed();
        setOnboardingDismissed(true);
      }
      dispatch({ type: "close", view: target });
    },
    []
  );

  const handleProjectRemoved = useCallback((id: string) => {
    dispatch({ type: "removeProject", id });
  }, []);

  const toggleTheme = useCallback(() => {
    setTheme((current) => pairedTheme(current));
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
    if (firstRunChecked.current || !dashboard) {
      return;
    }
    firstRunChecked.current = true;
    if (!onboardingDismissed && dashboard.totalProjects === 0) {
      dispatch({ type: "push", view: { name: "onboarding" } });
    }
  }, [dashboard, onboardingDismissed]);

  useEffect(() => {
    applyTheme(theme);
    void import("@tauri-apps/api/window")
      .then(({ getCurrentWindow }) => {
        if ("__TAURI_INTERNALS__" in window) {
          void getCurrentWindow().setTheme(themeScheme(theme)).catch(() => undefined);
        }
      })
      .catch(() => undefined);
  }, [theme]);

  useEffect(() => {
    const isEditable = (target: EventTarget | null) => {
      if (!(target instanceof HTMLElement)) return false;
      if (
        target.tagName === "INPUT" ||
        target.tagName === "TEXTAREA" ||
        target.tagName === "SELECT" ||
        target.isContentEditable
      ) {
        return true;
      }
      return target.closest('[contenteditable="true"], [role="textbox"]') !== null;
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing) {
        return;
      }
      if (isEditable(event.target)) {
        return;
      }
      if (event.altKey && event.key === "ArrowLeft") {
        event.preventDefault();
        back();
        return;
      }
      if (event.altKey && event.key === "ArrowRight") {
        event.preventDefault();
        forward();
        return;
      }

      const modifier = event.ctrlKey || event.metaKey;
      if (!modifier) {
        return;
      }
      const key = event.key.toLowerCase();
      if (key === "p") {
        event.preventDefault();
        setPaletteOpen(true);
        return;
      }
      if (document.querySelector('[role="dialog"], [role="alertdialog"]')) {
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
  }, [back, closeTab, forward, view]);

  const commands: PaletteCommand[] = [
    {
      id: "go.overview",
      label: "Go to Project Overview",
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
      id: "go.search",
      label: "Open Metadata Search",
      detail: "Search",
      keywords:
        "find workspace metadata diagnostics dependencies packages ports actions index",
      run: () => navigate({ name: "search" }),
    },
    {
      id: "go.environment",
      label: "Inspect Development Environment",
      detail: "Tools",
      keywords: "runtime toolchain manifests scripts",
      run: () => navigate({ name: "environment" }),
    },
    {
      id: "go.services",
      label: "Open Services & Logs",
      detail: "Tools",
      keywords: "process output scripts run stop",
      run: () => navigate({ name: "services" }),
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
    { id: "go.api", label: "Open API Inspector", detail: "Tools", run: () => navigate({ name: "api" }) },
    { id: "go.database", label: "Open Database Inspector", detail: "Tools", run: () => navigate({ name: "database" }) },
    {
      id: "go.security",
      label: "Open Security Inspection",
      detail: "Tools",
      keywords: "scan credentials secrets tls",
      run: () => navigate({ name: "security" }),
    },
    {
      id: "go.extensions",
      label: "Open Extensions & Integrations",
      detail: "Navigation",
      keywords: "plugins connectors capabilities platform",
      run: () => navigate({ name: "extensions" }),
    },
    {
      id: "go.settings",
      label: "Go to Settings",
      detail: "Navigation",
      run: () => navigate({ name: "settings" }),
    },
    {
      id: "go.welcome",
      label: "Open Welcome Guide",
      detail: "Help",
      keywords: "onboarding first run setup connector local-first",
      run: () => navigate({ name: "onboarding" }),
    },
    {
      id: "view.theme",
      label: `Switch to ${themeDefinition(pairedTheme(theme)).label} Theme`,
      detail: "Appearance",
      keywords:
        "color mode dark light solarized catppuccin daylight graphite appearance",
      run: toggleTheme,
    },
    {
      id: "view.refresh",
      label: "Refresh Analysis",
      detail: "Developaa",
      keywords: "reload rescan run diagnostics",
      run: refresh,
    },
    {
      id: "view.sidebar",
      label: `${sidebarOpen ? "Hide" : "Show"} Workspace Context`,
      detail: "View",
      run: () => setSidebarOpen((open) => !open),
    },
    {
      id: "view.panel",
      label: `${panelOpen ? "Hide" : "Show"} Logs Panel`,
      detail: "View",
      run: () => setPanelOpen((open) => !open),
    },
    ...(canGoBack
      ? [
          {
            id: "nav.back",
            label: "Go Back",
            detail: "History",
            keywords: "previous",
            run: back,
          },
        ]
      : []),
    ...(canGoForward
      ? [
          {
            id: "nav.forward",
            label: "Go Forward",
            detail: "History",
            keywords: "next",
            run: forward,
          },
        ]
      : []),
    ...(view.name !== "dashboard"
      ? [
          {
            id: "tab.close",
            label: "Close Active Editor",
            detail: title,
            keywords: "tab close",
            run: () => closeTab(view),
          },
        ]
      : []),
    ...(dashboard?.projects ?? []).map<PaletteCommand>((project) => ({
      id: `project.${project.id}`,
      label: `Open Project: ${project.name}`,
      detail: project.framework ?? project.language,
      keywords: project.rootPath,
      run: () => navigate({ name: "project", id: project.id }),
    })),
  ];

  return (
    <div
      className={cn(
        "app-shell grid h-screen min-h-0 grid-rows-[42px_minmax(0,1fr)_26px] overflow-hidden bg-background text-foreground",
        !sidebarOpen && "sidebar-hidden"
      )}
    >
      <TitleBar
        query={query}
        onQuery={setQuery}
        view={view}
        dashboard={dashboard}
        onNavigate={navigate}
        canGoBack={canGoBack}
        canGoForward={canGoForward}
        onBack={back}
        onForward={forward}
        live={live}
        lastUpdated={lastUpdated}
        refreshing={refreshing}
        onRefresh={refresh}
        theme={theme}
        onToggleTheme={toggleTheme}
        onOpenPalette={() => setPaletteOpen(true)}
        sidebarOpen={sidebarOpen}
        onToggleSidebar={() => setSidebarOpen((open) => !open)}
        panelOpen={panelOpen}
        onTogglePanel={() => setPanelOpen((open) => !open)}
      />

      <div className="workbench flex min-h-0 gap-1.5 overflow-hidden px-1.5 pb-1.5">
        <ActivityBar
          view={view}
          live={live}
          errorCount={dashboard?.totalErrors ?? 0}
          warningCount={dashboard?.totalWarnings ?? 0}
          changeCount={changeCount}
          onSelect={handleActivity}
        />

        {sidebarOpen ? (
          <div
            className="explorer-pane relative mt-1.5 flex min-h-0 min-w-0"
            style={{ width: explorer.size }}
          >
            <WorkspaceSidebar
              view={view}
              dashboard={dashboard}
              refreshing={refreshing}
              onRefresh={refresh}
              onSelectView={navigate}
            />
            <ResizeHandle
              orientation="vertical"
              value={explorer.size}
              min={EXPLORER_WIDTH_MIN}
              max={EXPLORER_WIDTH_MAX}
              label="Resize workspace context"
              onPointerDown={explorer.startResize}
              onStep={explorer.step}
            />
          </div>
        ) : null}

        <div className="editor-shell mt-1.5 flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-lg border border-line bg-surface">
          <div className="editor-card flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-surface">
            <EditorTabs
              tabs={tabs}
              view={view}
              dashboard={dashboard}
              refreshing={refreshing}
              onSelect={navigate}
              onClose={closeTab}
              onRunDiagnostics={refresh}
            />

            {error && error !== dismissedError ? (
              <Alert
                variant="destructive"
                role="alert"
                className="banner flex items-center gap-3 rounded-none border-x-0 border-t-0 border-b border-destructive/25 bg-destructive/5 px-3 py-1.5 text-[11px]"
              >
                <span className="min-w-0 flex-1 truncate">{error}</span>
                <Button
                  variant="link"
                  size="sm"
                  className="shrink-0 h-auto p-0 text-[11px] text-info"
                  onClick={refresh}
                >
                  Retry
                </Button>
                <Button
                  variant="ghost"
                  size="icon"
                  className="size-5 shrink-0 text-muted-foreground"
                  aria-label="Dismiss error"
                  onClick={() => setDismissedError(error)}
                >
                  <X size={12} aria-hidden="true" />
                </Button>
              </Alert>
            ) : null}

            <main
              className="editor-content min-h-0 flex-1 overflow-auto bg-surface"
              ref={contentRef}
            >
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
              {view.name === "search" ? (
                <SearchView
                  query={query}
                  onQuery={setQuery}
                  onOpenProject={openProject}
                  actions={commands}
                />
              ) : null}
              {view.name === "project" ? (
                <ProjectView
                  projectId={view.id}
                  query={query}
                  onRemoved={handleProjectRemoved}
                />
              ) : null}
              {view.name === "environment" ? (
                <EnvironmentView onNavigate={navigate} />
              ) : null}
              {view.name === "services" ? (
                <ServicesView
                  query={query}
                  onNavigate={navigate}
                  onOpenProject={openProject}
                />
              ) : null}
              {view.name === "diagnostics" ? (
                <DiagnosticsView query={query} onOpenProject={openProject} />
              ) : null}
              {view.name === "git" ? (
                <GitView query={query} onOpenProject={openProject} />
              ) : null}
              {view.name === "api" ? <ApiView /> : null}
              {view.name === "database" ? <DatabaseView /> : null}
              {view.name === "security" ? (
                <SecurityView query={query} onOpenProject={openProject} />
              ) : null}
              {view.name === "extensions" ? (
                <ExtensionsView
                  query={query}
                  onNavigate={navigate}
                  onOpenProject={openProject}
                />
              ) : null}
              {view.name === "settings" ? (
                <SettingsView theme={theme} onThemeChange={setTheme} />
              ) : null}
              {view.name === "onboarding" ? (
                <OnboardingView
                  onNavigate={navigate}
                  onDismiss={skipOnboarding}
                />
              ) : null}
            </main>
          </div>

          {panelOpen ? (
            <>
              <ResizeHandle
                orientation="horizontal"
                value={panel.size}
                min={PANEL_HEIGHT_MIN}
                max={panel.max}
                label="Resize logs panel"
                onPointerDown={panel.startResize}
                onStep={panel.step}
              />
              <BottomPanel
                dashboard={dashboard}
                runtime={runtime}
                lastUpdated={lastUpdated}
                height={panel.size}
                onClose={() => setPanelOpen(false)}
                onOpenProject={openProject}
                onOpenDiagnostics={() => navigate({ name: "diagnostics" })}
              />
            </>
          ) : null}
        </div>
      </div>

      <StatusBar
        dashboard={dashboard}
        runtime={runtime}
        view={view}
        live={live}
        lastUpdated={lastUpdated}
        onOpenGit={() => navigate({ name: "git" })}
        onOpenDiagnostics={() => navigate({ name: "diagnostics" })}
        onOpenServices={() => navigate({ name: "services" })}
        onOpenSettings={() => navigate({ name: "settings" })}
      />

      <CommandPalette
        open={paletteOpen}
        commands={commands}
        onClose={closePalette}
      />

      <Toaster
        theme={themeScheme(theme)}
        position="bottom-right"
        toastOptions={{
          classNames: {
            toast:
              "toast rounded-md border border-line-strong bg-overlay px-3 py-2 text-[11px] text-foreground shadow-lg",
            description: "text-muted-foreground",
            closeButton:
              "border-line bg-overlay text-muted-foreground hover:text-foreground",
          },
        }}
      />
    </div>
  );
}
