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
import { Spinner } from "./ui/spinner";
import { Tabs, TabsList, TabsTrigger } from "./ui/tabs";
import { Tooltip, TooltipContent, TooltipTrigger } from "./ui/tooltip";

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
    case "projects": return FolderTree;
    case "search": return Search;
    case "project": return FileCode2;
    case "environment": return Boxes;
    case "services": return CirclePlay;
    case "diagnostics": return Bug;
    case "git": return GitBranch;
    case "api": return Globe;
    case "database": return Database;
    case "security": return ShieldCheck;
    case "extensions": return Puzzle;
    case "settings": return Settings;
    case "onboarding": return Compass;
    default: return LayoutDashboard;
  }
}

function tabTone(view: View): string {
  switch (view.name) {
    case "projects": return "text-purple";
    case "search": return "text-info";
    case "project": return "text-success";
    case "environment": return "text-info";
    case "services": return "text-success";
    case "diagnostics": return "text-destructive";
    case "git": return "text-warning";
    case "api": return "text-info";
    case "database": return "text-purple";
    case "security": return "text-warning";
    case "extensions": return "text-purple";
    case "settings": return "text-success";
    default: return "text-info";
  }
}

function tabLabel(view: View, dashboard: DashboardSnapshot | null): string {
  if (view.name === "dashboard") return "Project Overview";
  if (view.name === "diagnostics") {
    const attention = (dashboard?.totalErrors ?? 0) + (dashboard?.totalWarnings ?? 0);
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
    if (!container || !active) return;
    const containerRect = container.getBoundingClientRect();
    const tabRect = active.getBoundingClientRect();
    if (tabRect.left < containerRect.left) {
      container.scrollLeft -= containerRect.left - tabRect.left + 4;
    } else if (tabRect.right > containerRect.right) {
      container.scrollLeft += tabRect.right - containerRect.right + 4;
    }
  }, [activeKey, tabs.length]);

  return (
    <Tabs
      value={activeKey}
      onValueChange={(key) => {
        const next = tabs.find((tab) => viewKey(tab) === key);
        if (next) onSelect(next);
      }}
      className="editor-tabs-bar relative flex h-9 shrink-0 flex-row items-stretch gap-0 bg-background data-[orientation=horizontal]:flex-row"
    >
      <div
        className="editor-tabs-scroll flex min-w-0 flex-1 items-stretch overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
        ref={scrollRef}
      >
        <TabsList
          variant="line"
          aria-label="Editors"
          className="editor-tabs-list h-full w-max min-w-full justify-start gap-0 rounded-none bg-transparent p-0 group-data-[orientation=horizontal]/tabs:h-full"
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
              >
                <Tooltip>
                  <TooltipTrigger asChild>
                    <TabsTrigger
                      value={viewKey(tab)}
                      className="editor-tab-main flex h-full min-w-0 flex-none items-center justify-start gap-1.5 rounded-none bg-transparent px-0.5 text-[11px] font-normal text-muted-foreground shadow-none transition-none after:hidden hover:bg-transparent hover:text-foreground focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring data-[state=active]:bg-transparent data-[state=active]:text-muted-foreground data-[state=active]:shadow-none"
                    >
                      <span className="contents">
                        <Icon
                          size={13}
                          strokeWidth={1.8}
                          aria-hidden="true"
                          className={cn("editor-tab-icon shrink-0", tabTone(tab))}
                        />
                      </span>
                      <span className="editor-tab-label max-w-[180px] truncate">{title}</span>
                    </TabsTrigger>
                  </TooltipTrigger>
                  <TooltipContent>{title}</TooltipContent>
                </Tooltip>
                {tab.name !== "dashboard" ? (
                  <Tooltip>
                    <TooltipTrigger asChild>
                      <Button
                        variant="ghost"
                        size="icon-xs"
                        className={cn(
                          "editor-tab-close ml-1 opacity-0 transition-opacity group-hover:opacity-100 focus-visible:opacity-100 text-faint",
                          active && "opacity-100"
                        )}
                        aria-label={`Close ${title}`}
                        onClick={() => onClose(tab)}
                      >
                        <X size={11} aria-hidden="true" />
                      </Button>
                    </TooltipTrigger>
                    <TooltipContent>Close</TooltipContent>
                  </Tooltip>
                ) : null}
              </div>
            );
          })}
        </TabsList>
      </div>

      <div className="editor-tab-actions flex shrink-0 items-center border-l border-line px-2">
        <Button
          size="sm"
          className="run-button h-6 gap-1.5 px-2.5 text-[10.5px]"
          onClick={onRunDiagnostics}
          disabled={refreshing}
          title="Refresh diagnostics from the IDE bridges"
        >
          {refreshing ? (
            <Spinner className="size-3" aria-hidden="true" />
          ) : (
            <Play size={11} aria-hidden="true" />
          )}
          <span>{refreshing ? "Scanning…" : "Run Diagnostics"}</span>
        </Button>
      </div>

      <div
        className="pointer-events-none absolute inset-x-0 bottom-0 h-px bg-line"
        aria-hidden="true"
      />
    </Tabs>
  );
}
