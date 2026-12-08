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
import type { View } from "../lib/types";
import { activityForView } from "../lib/views";

type Activity = "dashboard" | "projects" | "diagnostics" | "git" | "settings";

interface TitleBarProps {
  query: string;
  onQuery: (value: string) => void;
  view: View;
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
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  panelOpen: boolean;
  onTogglePanel: () => void;
}

const NAV_ITEMS: { target: Activity; view: View; label: string }[] = [
  { target: "dashboard", view: { name: "dashboard" }, label: "Overview" },
  { target: "projects", view: { name: "projects" }, label: "Projects" },
  { target: "diagnostics", view: { name: "diagnostics" }, label: "Diagnostics" },
  { target: "git", view: { name: "git" }, label: "Git" },
];

export function TitleBar({
  query,
  onQuery,
  view,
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
  sidebarOpen,
  onToggleSidebar,
  panelOpen,
  onTogglePanel,
}: TitleBarProps) {
  const inputRef = useRef<HTMLInputElement>(null);
  const active = activityForView(view);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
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
  }, []);

  return (
    <header className="titlebar">
      <div className="titlebar-left">
        <button
          type="button"
          className="brand-mark"
          onClick={() => onNavigate({ name: "dashboard" })}
          aria-label="Developaa home"
          title="Developaa"
        >
          D
        </button>
        <nav className="top-nav" aria-label="Developaa">
          {NAV_ITEMS.map((item) => (
            <button
              key={item.target}
              type="button"
              className={`top-nav-item${active === item.target ? " active" : ""}`}
              aria-current={active === item.target ? "page" : undefined}
              onClick={() => onNavigate(item.view)}
            >
              {item.label}
            </button>
          ))}
        </nav>
      </div>

      <div className="titlebar-center">
        <button
          type="button"
          className="history-button"
          onClick={onBack}
          disabled={!canGoBack}
          aria-label="Go back"
          title="Go back"
        >
          <ArrowLeft size={14} />
        </button>
        <button
          type="button"
          className="history-button"
          onClick={onForward}
          disabled={!canGoForward}
          aria-label="Go forward"
          title="Go forward"
        >
          <ArrowRight size={14} />
        </button>

        <label className="command-center">
          <Search size={13} aria-hidden="true" />
          <input
            ref={inputRef}
            type="search"
            value={query}
            onChange={(event) => onQuery(event.target.value)}
            placeholder="Search projects, diagnostics, rules…"
            aria-label="Search projects, diagnostics, and rules"
          />
          {query ? (
            <button
              type="button"
              className="command-clear"
              onClick={() => onQuery("")}
              aria-label="Clear search"
            >
              <X size={11} />
            </button>
          ) : (
            <kbd>Ctrl K</kbd>
          )}
        </label>
      </div>

      <div className="titlebar-actions">
        <span
          className={`engine-pill${live ? " live" : " demo"}`}
          title={
            live
              ? "Connected to the embedded local engine"
              : "Browser demo — launch the desktop app for live data"
          }
        >
          <span className="engine-dot" />
          <span className="engine-label">
            {live ? "Local Engine" : "Demo Mode"}
          </span>
        </span>

        <button
          type="button"
          className="titlebar-icon"
          onClick={onRefresh}
          disabled={refreshing}
          aria-label="Refresh analysis"
          title={
            lastUpdated
              ? `Updated ${relativeTime(lastUpdated)} — refresh analysis`
              : "Refresh analysis"
          }
        >
          <RefreshCw size={13} className={refreshing ? "spin" : undefined} />
        </button>

        <button
          type="button"
          className="titlebar-icon theme-toggle"
          onClick={onToggleTheme}
          aria-label={`Switch to ${theme === "dark" ? "light" : "dark"} theme`}
          title={`Switch to ${theme === "dark" ? "light" : "dark"} theme`}
        >
          {theme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
        </button>

        <span className="titlebar-divider" aria-hidden="true" />

        <button
          type="button"
          className={`titlebar-icon sidebar-toggle${sidebarOpen ? " active" : ""}`}
          onClick={onToggleSidebar}
          aria-label="Toggle workspace context"
          aria-pressed={sidebarOpen}
          title="Toggle Workspace Context (Ctrl+B)"
        >
          <PanelLeft size={14} />
        </button>

        <button
          type="button"
          className={`titlebar-icon${panelOpen ? " active" : ""}`}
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
