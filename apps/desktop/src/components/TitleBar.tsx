import {
  Command,
  Moon,
  RefreshCw,
  Search,
  Sun,
  X,
} from "lucide-react";
import { useEffect, useRef } from "react";

import { relativeTime } from "../lib/format";
import type { Theme } from "../lib/theme";
import { Logo } from "./Logo";

interface TitleBarProps {
  query: string;
  onQuery: (value: string) => void;
  live: boolean;
  endpoint?: string;
  lastUpdated: string | null;
  refreshing: boolean;
  onRefresh: () => void;
  onOpenPalette: () => void;
  theme: Theme;
  onToggleTheme: () => void;
}

export function TitleBar({
  query,
  onQuery,
  live,
  endpoint,
  lastUpdated,
  refreshing,
  onRefresh,
  onOpenPalette,
  theme,
  onToggleTheme,
}: TitleBarProps) {
  const inputRef = useRef<HTMLInputElement>(null);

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
        <Logo />
        <span className="titlebar-local">LOCAL</span>
      </div>

      <div className="titlebar-center">
        <label className="command-center">
          <Search size={13} aria-hidden="true" />
          <input
            ref={inputRef}
            type="search"
            value={query}
            onChange={(event) => onQuery(event.target.value)}
            placeholder="Search projects, files, rules…"
            aria-label="Search projects, files, and rules"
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

        <button
          type="button"
          className="titlebar-icon palette-trigger"
          onClick={onOpenPalette}
          title="Command palette (Ctrl+Shift+P)"
          aria-label="Open command palette"
        >
          <Command size={14} />
        </button>
      </div>

      <div className="titlebar-actions">
        <span
          className={`titlebar-connection${live ? " live" : " demo"}`}
          title={
            live
              ? `Connected to the local core${endpoint ? ` at ${endpoint}` : ""}`
              : "Preview mode is using demo data"
          }
        >
          <span className={`status-dot ${live ? "live" : "demo"}`} />
          {live ? "Core" : "Demo"}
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
      </div>
    </header>
  );
}
