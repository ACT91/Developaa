import {
  CircleAlert,
  Moon,
  PanelBottom,
  PlugZap,
  Sun,
  TriangleAlert,
} from "lucide-react";

import { relativeTime } from "../lib/format";
import type { Theme } from "../lib/theme";

interface StatusBarProps {
  live: boolean;
  endpoint?: string;
  lastUpdated: string | null;
  errorCount: number;
  warningCount: number;
  theme: Theme;
  panelOpen: boolean;
  onTogglePanel: () => void;
  onToggleTheme: () => void;
  onOpenDiagnostics: () => void;
}

export function StatusBar({
  live,
  endpoint,
  lastUpdated,
  errorCount,
  warningCount,
  theme,
  panelOpen,
  onTogglePanel,
  onToggleTheme,
  onOpenDiagnostics,
}: StatusBarProps) {
  return (
    <footer className="status-bar">
      <span className="status-remote" title={endpoint}>
        <PlugZap size={12} />
        {live ? "Developaa Core" : "Demo Workspace"}
      </span>
      {endpoint ? (
        <code className="status-endpoint" title={endpoint}>
          {endpoint}
        </code>
      ) : null}

      <span className="status-spacer" />

      <span className="status-item status-updated">
        Updated {relativeTime(lastUpdated)}
      </span>

      <button
        type="button"
        className={`status-button${panelOpen ? " active" : ""}`}
        onClick={onTogglePanel}
        title="Toggle Panel (Ctrl+J)"
        aria-pressed={panelOpen}
      >
        <PanelBottom size={12} />
        Panel
      </button>

      <button
        type="button"
        className="status-button"
        onClick={onOpenDiagnostics}
        title="Show diagnostics"
      >
        <CircleAlert size={12} />
        {errorCount}
        <TriangleAlert size={12} />
        {warningCount}
      </button>

      <button
        type="button"
        className="status-button status-theme"
        onClick={onToggleTheme}
        title={`Switch to ${theme === "dark" ? "light" : "dark"} theme`}
        aria-label={`Switch to ${theme === "dark" ? "light" : "dark"} theme`}
      >
        {theme === "dark" ? <Moon size={12} /> : <Sun size={12} />}
        {theme === "dark" ? "Dark" : "Light"}
      </button>

      <span className="status-item">v0.1.0</span>
    </footer>
  );
}
