import { RefreshCw, Search, X } from "lucide-react";
import { useEffect, useRef } from "react";

import { relativeTime } from "../lib/format";

interface TopbarProps {
  title: string;
  query: string;
  onQuery: (value: string) => void;
  live: boolean;
  endpoint?: string;
  lastUpdated: string | null;
  onRefresh: () => void;
  refreshing: boolean;
}

export function Topbar({
  title,
  query,
  onQuery,
  live,
  endpoint,
  lastUpdated,
  onRefresh,
  refreshing,
}: TopbarProps) {
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        inputRef.current?.focus();
        inputRef.current?.select();
      }
      if (event.key === "Escape" && document.activeElement === inputRef.current) {
        inputRef.current?.blur();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  return (
    <header className="topbar">
      <div className="topbar-crumbs">
        <span className="crumb-root">developaa</span>
        <span className="crumb-sep">/</span>
        <span className="crumb-current">{title}</span>
      </div>

      <div className="topbar-actions">
        <label className="search-field">
          <Search size={15} aria-hidden="true" />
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
              className="search-clear"
              onClick={() => onQuery("")}
              aria-label="Clear search"
            >
              <X size={13} />
            </button>
          ) : (
            <kbd>Ctrl K</kbd>
          )}
        </label>

        <div
          className={`connection-badge ${live ? "live" : "demo"}`}
          title={
            live
              ? `Connected to the local Developaa core${endpoint ? ` at ${endpoint}` : ""}`
              : "Preview mode is using demo data. Run the Tauri app to connect to your local core."
          }
        >
          <span className={`status-dot ${live ? "live" : "demo"}`} />
          <span>{live ? "Live core" : "Demo data"}</span>
        </div>

        <button
          type="button"
          className="icon-button refresh-button"
          onClick={onRefresh}
          disabled={refreshing}
          aria-label="Refresh analysis"
          title={
            lastUpdated
              ? `Updated ${relativeTime(lastUpdated)}`
              : "Refresh analysis"
          }
        >
          <RefreshCw
            size={16}
            className={refreshing ? "spin" : undefined}
          />
        </button>
      </div>
    </header>
  );
}
