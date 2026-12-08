import {
  FileCode2,
  Folder,
  GitBranch,
  LayoutDashboard,
  ListChecks,
  PanelBottom,
  PanelLeft,
  Settings,
  X,
  type LucideIcon,
} from "lucide-react";

import type { DashboardSnapshot, View } from "../lib/types";
import { viewKey, viewTitle } from "../lib/views";

interface EditorTabsProps {
  tabs: View[];
  view: View;
  dashboard: DashboardSnapshot | null;
  onSelect: (view: View) => void;
  onClose: (view: View) => void;
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  panelOpen: boolean;
  onTogglePanel: () => void;
}

function tabIcon(view: View): LucideIcon {
  switch (view.name) {
    case "projects":
      return Folder;
    case "project":
      return FileCode2;
    case "diagnostics":
      return ListChecks;
    case "git":
      return GitBranch;
    case "settings":
      return Settings;
    default:
      return LayoutDashboard;
  }
}

export function EditorTabs({
  tabs,
  view,
  dashboard,
  onSelect,
  onClose,
  sidebarOpen,
  onToggleSidebar,
  panelOpen,
  onTogglePanel,
}: EditorTabsProps) {
  const activeKey = viewKey(view);

  return (
    <div className="editor-tabs-bar">
      <div className="editor-tabs-scroll" role="tablist" aria-label="Editors">
        {tabs.map((tab) => {
          const active = viewKey(tab) === activeKey;
          const title = viewTitle(tab, dashboard);
          const Icon = tabIcon(tab);
          return (
            <div
              key={viewKey(tab)}
              className={`editor-tab${active ? " active" : ""}`}
              role="tab"
              aria-selected={active}
              tabIndex={active ? 0 : -1}
              title={title}
              onClick={() => onSelect(tab)}
              onKeyDown={(event) => {
                if (event.key === "Enter" || event.key === " ") {
                  event.preventDefault();
                  onSelect(tab);
                }
              }}
            >
              <Icon size={13} strokeWidth={1.7} className="editor-tab-icon" />
              <span className="editor-tab-label">{title}</span>
              {tab.name !== "dashboard" ? (
                <button
                  type="button"
                  className="editor-tab-close"
                  aria-label={`Close ${title}`}
                  title="Close"
                  onClick={(event) => {
                    event.stopPropagation();
                    onClose(tab);
                  }}
                >
                  <X size={11} />
                </button>
              ) : null}
            </div>
          );
        })}
      </div>

      <div className="editor-tabs-actions">
        <button
          type="button"
          className={`tab-action${sidebarOpen ? " active" : ""}`}
          onClick={onToggleSidebar}
          aria-label="Toggle primary side bar"
          title="Toggle Primary Side Bar (Ctrl+B)"
        >
          <PanelLeft size={14} />
        </button>
        <button
          type="button"
          className={`tab-action${panelOpen ? " active" : ""}`}
          onClick={onTogglePanel}
          aria-label="Toggle panel"
          title="Toggle Panel (Ctrl+J)"
        >
          <PanelBottom size={14} />
        </button>
      </div>
    </div>
  );
}
