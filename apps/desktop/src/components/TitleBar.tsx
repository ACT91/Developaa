import {
  ArrowLeft,
  ArrowRight,
  Moon,
  PanelBottom,
  PanelLeft,
  RefreshCw,
  Search,
  Sun,
  X,
} from "lucide-react";
import { useEffect, useRef } from "react";

import { relativeTime } from "../lib/format";
import type { Theme } from "../lib/theme";
import type { DashboardSnapshot, View } from "../lib/types";
import { cn } from "../lib/utils";
import { TopNav } from "./TopNav";

interface TitleBarProps {
  query: string;
  onQuery: (value: string) => void;
  view: View;
  dashboard: DashboardSnapshot | null;
  onNavigate: (view: View) => void;
  canGoBack: boolean;
  canGoForward: boolean;
  onBack: () => void;
  onForward: () => void;
  live: boolean;
  lastUpdated: string | null;
  refreshing: boolean;
  onRefresh: () => void;
  theme: Theme;
  onToggleTheme: () => void;
  onOpenPalette: () => void;
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  panelOpen: boolean;
  onTogglePanel: () => void;
}

const iconButton =
  "titlebar-icon grid size-6 place-items-center rounded-[4px] text-muted-foreground transition-colors hover:bg-raised hover:text-foreground disabled:pointer-events-none disabled:opacity-40";

export function TitleBar({
  query,
  onQuery,
  view,
  dashboard,
  onNavigate,
  canGoBack,
  canGoForward,
  onBack,
  onForward,
  live,
  lastUpdated,
  refreshing,
  onRefresh,
  theme,
  onToggleTheme,
  onOpenPalette,
  sidebarOpen,
  onToggleSidebar,
  panelOpen,
  onTogglePanel,
}: TitleBarProps) {
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const modifier = event.metaKey || event.ctrlKey;
      if (modifier && event.shiftKey && event.key.toLowerCase() === "f") {
        event.preventDefault();
        onNavigate({ name: "search" });
        inputRef.current?.focus();
        inputRef.current?.select();
        return;
      }
      if (modifier && event.key.toLowerCase() === "k") {
        event.preventDefault();
        inputRef.current?.focus();
        inputRef.current?.select();
      }
      if (
        event.key === "Escape" &&
        document.activeElement === inputRef.current
      ) {
        inputRef.current?.blur();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onNavigate]);

  const placeholder =
    view.name === "search"
      ? "Filter indexed projects, diagnostics, dependencies, ports…"
      : "Search projects, diagnostics, rules…";

  return (
    <header className="titlebar grid h-[42px] shrink-0 grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-3 bg-background pr-2 pl-2 select-none">
      <div className="titlebar-left flex min-w-0 items-center gap-2">
        <button
          type="button"
          className="brand-mark grid size-6 shrink-0 place-items-center rounded-[5px] bg-primary text-[11px] font-semibold text-primary-foreground"
          onClick={() => onNavigate({ name: "dashboard" })}
          aria-label="Developaa home"
          title="Developaa"
        >
          D
        </button>
        <TopNav
          view={view}
          dashboard={dashboard}
          theme={theme}
          refreshing={refreshing}
          onNavigate={onNavigate}
          onRefresh={onRefresh}
          onToggleTheme={onToggleTheme}
          onOpenPalette={onOpenPalette}
        />
      </div>

      <div className="titlebar-center grid min-w-0 grid-cols-[52px_minmax(0,1fr)_52px] items-center gap-1.5">
        <div className="flex items-center gap-1">
          <button
            type="button"
            className={cn(iconButton, "history-button")}
            onClick={onBack}
            disabled={!canGoBack}
            aria-label="Go back"
            title="Go back"
          >
            <ArrowLeft size={14} />
          </button>
          <button
            type="button"
            className={cn(iconButton, "history-button")}
            onClick={onForward}
            disabled={!canGoForward}
            aria-label="Go forward"
            title="Go forward"
          >
            <ArrowRight size={14} />
          </button>
        </div>

        <label className="command-center flex h-7 min-w-0 items-center gap-2 rounded-md border border-line bg-surface px-2 text-muted-foreground focus-within:border-line-strong">
          <Search size={13} aria-hidden="true" className="shrink-0" />
          <input
            ref={inputRef}
            type="search"
            value={query}
            onChange={(event) => onQuery(event.target.value)}
            placeholder={placeholder}
            aria-label="Search the active view"
            className="h-full min-w-0 flex-1 border-0 bg-transparent text-[11px] text-foreground outline-none placeholder:text-faint"
          />
          {query ? (
            <button
              type="button"
              className="command-clear grid size-4 shrink-0 place-items-center rounded-[3px] text-muted-foreground hover:bg-raised hover:text-foreground"
              onClick={() => onQuery("")}
              aria-label="Clear search"
            >
              <X size={11} />
            </button>
          ) : (
            <kbd className="shrink-0 rounded-[3px] border border-line bg-raised px-1.5 py-px font-mono text-[9px] text-faint">
              Ctrl K
            </kbd>
          )}
        </label>
        <span aria-hidden="true" />
      </div>

      <div className="titlebar-actions flex items-center gap-1">
        <span
          className={cn(
            "engine-pill inline-flex h-5 items-center gap-1.5 rounded-full border px-2 text-[9.5px] font-medium whitespace-nowrap",
            live
              ? "live border-success/30 bg-success/10 text-success"
              : "border-warning/30 bg-warning/10 text-warning"
          )}
          title={
            live
              ? "Connected to the embedded local engine"
              : "The desktop application is required to connect to the local engine"
          }
        >
          <span className="engine-dot size-1.5 rounded-full bg-current" />
          <span className="engine-label max-[1024px]:hidden">
            {live ? "Local Engine" : "Desktop Required"}
          </span>
        </span>

        <button
          type="button"
          className={iconButton}
          onClick={onRefresh}
          disabled={refreshing}
          aria-label="Refresh analysis"
          title={
            lastUpdated
              ? `Updated ${relativeTime(lastUpdated)} — refresh analysis`
              : "Refresh analysis"
          }
        >
          <RefreshCw
            size={13}
            className={refreshing ? "animate-spin" : undefined}
          />
        </button>

        <button
          type="button"
          className={cn(iconButton, "theme-toggle")}
          onClick={onToggleTheme}
          aria-label={`Switch to ${theme === "dark" ? "light" : "dark"} theme`}
          title={`Switch to ${theme === "dark" ? "light" : "dark"} theme`}
        >
          {theme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
        </button>

        <span
          className="titlebar-divider mx-0.5 h-4 w-px bg-line-strong"
          aria-hidden="true"
        />

        <button
          type="button"
          className={cn(
            iconButton,
            "sidebar-toggle",
            sidebarOpen && "active bg-accent text-info"
          )}
          onClick={onToggleSidebar}
          aria-label="Toggle workspace context"
          aria-pressed={sidebarOpen}
          title="Toggle Workspace Context (Ctrl+B)"
        >
          <PanelLeft size={14} />
        </button>

        <button
          type="button"
          className={cn(iconButton, panelOpen && "active bg-accent text-info")}
          onClick={onTogglePanel}
          aria-label="Toggle logs panel"
          aria-pressed={panelOpen}
          title="Toggle Logs Panel (Ctrl+J)"
        >
          <PanelBottom size={14} />
        </button>
      </div>
    </header>
  );
}
