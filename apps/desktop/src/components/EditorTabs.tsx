import {
  Boxes,
  Bug,
  CirclePlay,
  Compass,
  Database,
  FileCode2,
  FolderTree,
  GitBranch,
  Globe,
  LayoutDashboard,
  Play,
  Puzzle,
  Search,
  Settings,
  ShieldCheck,
  X,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useRef } from "react";

import type { DashboardSnapshot, View } from "../lib/types";
import { cn } from "../lib/utils";
import { viewKey, viewTitle } from "../lib/views";
import { Button } from "./ui/button";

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
    case "search":
      return Search;
    case "project":
      return FileCode2;
    case "environment":
      return Boxes;
    case "services":
      return CirclePlay;
    case "diagnostics":
      return Bug;
    case "git":
      return GitBranch;
    case "api":
      return Globe;
    case "database":
      return Database;
    case "security":
      return ShieldCheck;
    case "extensions":
      return Puzzle;
    case "settings":
      return Settings;
    case "onboarding":
      return Compass;
    default:
      return LayoutDashboard;
  }
}

function tabTone(view: View): string {
  switch (view.name) {
    case "projects":
      return "text-purple";
    case "search":
      return "text-info";
    case "project":
      return "text-success";
    case "environment":
      return "text-info";
    case "services":
      return "text-success";
    case "diagnostics":
      return "text-destructive";
    case "git":
      return "text-warning";
    case "api":
      return "text-info";
    case "database":
      return "text-purple";
    case "security":
      return "text-warning";
    case "extensions":
      return "text-purple";
    case "settings":
      return "text-success";
    default:
      return "text-info";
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
    <div className="editor-tabs-bar relative flex h-9 shrink-0 items-stretch bg-background">
      <div
        className="editor-tabs-scroll flex min-w-0 flex-1 items-stretch overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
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
              className={cn(
                "editor-tab group relative z-10 flex h-full shrink-0 items-center border-r border-line/70 pr-1.5 pl-2 text-[11px] text-muted-foreground transition-colors first:border-l-0 last:border-r-0 hover:bg-raised hover:text-foreground",
                active &&
                  "active rounded-t-[3px] border-x border-t border-line bg-surface text-foreground hover:bg-surface"
              )}
              role="tab"
              aria-selected={active}
              title={title}
            >
              <button
                type="button"
                className="editor-tab-main flex h-full min-w-0 items-center gap-1.5 px-0.5"
                tabIndex={active ? 0 : -1}
                onClick={() => onSelect(tab)}
              >
                <Icon
                  size={13}
                  strokeWidth={1.8}
                  className={cn("editor-tab-icon shrink-0", tabTone(tab))}
                />
                <span className="editor-tab-label max-w-[180px] truncate">
                  {title}
                </span>
              </button>
              {tab.name !== "dashboard" ? (
                <button
                  type="button"
                  className={cn(
                    "editor-tab-close ml-1 grid size-4 shrink-0 place-items-center rounded-[3px] text-faint opacity-0 transition-opacity hover:bg-raised hover:text-foreground group-hover:opacity-100 focus-visible:opacity-100",
                    active && "opacity-100"
                  )}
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

      <div className="editor-tab-actions flex shrink-0 items-center border-l border-line px-2">
        <Button
          type="button"
          size="sm"
          className="run-button h-6 gap-1.5 px-2.5 text-[10.5px]"
          onClick={onRunDiagnostics}
          disabled={refreshing}
          title="Refresh diagnostics from the IDE bridges"
        >
          <Play
            size={11}
            className={refreshing ? "animate-spin" : undefined}
          />
          <span>{refreshing ? "Scanning…" : "Run Diagnostics"}</span>
        </Button>
      </div>

      <div
        className="pointer-events-none absolute inset-x-0 bottom-0 h-px bg-line"
        aria-hidden="true"
      />
    </div>
  );
}
