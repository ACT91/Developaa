import {
  Bug,
  FileCode2,
  FolderTree,
  GitBranch,
  LayoutDashboard,
  Play,
  Settings,
  X,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useRef } from "react";

import type { DashboardSnapshot, View } from "../lib/types";
import { viewKey, viewTitle } from "../lib/views";

interface EditorTabsProps {
  tabs: View[];
  view: View;
  dashboard: DashboardSnapshot | null;
  refreshing: boolean;
  onSelect: (view: View) => void;
  onClose: (view: View) => void;
  onRunDiagnostics: () => void;
}

function tabIcon(view: View): LucideIcon {
  switch (view.name) {
    case "projects":
      return FolderTree;
    case "project":
      return FileCode2;
    case "diagnostics":
      return Bug;
    case "git":
      return GitBranch;
    case "settings":
      return Settings;
    default:
      return LayoutDashboard;
  }
}

function tabTone(view: View): string {
  switch (view.name) {
    case "projects":
      return "tab-icon-purple";
    case "project":
      return "tab-icon-green";
    case "diagnostics":
      return "tab-icon-coral";
    case "git":
      return "tab-icon-amber";
    case "settings":
      return "tab-icon-green";
    default:
      return "tab-icon-cyan";
  }
}

function tabLabel(
  view: View,
  dashboard: DashboardSnapshot | null
): string {
  if (view.name === "dashboard") {
    return "Project Overview";
  }
  if (view.name === "diagnostics") {
    const attention =
      (dashboard?.totalErrors ?? 0) + (dashboard?.totalWarnings ?? 0);
    return attention > 0 ? `Diagnostics (${attention})` : "Diagnostics";
  }
  return viewTitle(view, dashboard);
}

export function EditorTabs({
  tabs,
  view,
  dashboard,
  refreshing,
  onSelect,
  onClose,
  onRunDiagnostics,
}: EditorTabsProps) {
  const activeKey = viewKey(view);
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const container = scrollRef.current;
    const active = container?.querySelector<HTMLElement>(".editor-tab.active");
    if (!container || !active) {
      return;
    }
    const containerRect = container.getBoundingClientRect();
    const tabRect = active.getBoundingClientRect();
    if (tabRect.left < containerRect.left) {
      container.scrollLeft -= containerRect.left - tabRect.left + 4;
    } else if (tabRect.right > containerRect.right) {
      container.scrollLeft += tabRect.right - containerRect.right + 4;
    }
  }, [activeKey, tabs.length]);

  return (
    <div className="editor-tabs-bar">
      <div
        className="editor-tabs-scroll"
        ref={scrollRef}
        role="tablist"
        aria-label="Editors"
      >
        {tabs.map((tab) => {
          const active = viewKey(tab) === activeKey;
          const title = tabLabel(tab, dashboard);
          const Icon = tabIcon(tab);
          return (
            <div
              key={viewKey(tab)}
              className={`editor-tab${active ? " active" : ""}`}
              role="tab"
              aria-selected={active}
              title={title}
            >
              <button
                type="button"
                className="editor-tab-main"
                tabIndex={active ? 0 : -1}
                onClick={() => onSelect(tab)}
              >
                <Icon
                  size={13}
                  strokeWidth={1.8}
                  className={`editor-tab-icon ${tabTone(tab)}`}
                />
                <span className="editor-tab-label">{title}</span>
              </button>
              {tab.name !== "dashboard" ? (
                <button
                  type="button"
                  className="editor-tab-close"
                  aria-label={`Close ${title}`}
                  title="Close"
                  onClick={() => onClose(tab)}
                >
                  <X size={11} />
                </button>
              ) : null}
            </div>
          );
        })}
      </div>

      <div className="editor-tab-actions">
        <button
          type="button"
          className="run-button"
          onClick={onRunDiagnostics}
          disabled={refreshing}
          title="Refresh diagnostics from the IDE bridges"
        >
          <Play size={12} className={refreshing ? "spin" : undefined} />
          <span>{refreshing ? "Scanning…" : "Run Diagnostics"}</span>
        </button>
      </div>
    </div>
  );
}
