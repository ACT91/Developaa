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
import { pairedTheme, themeDefinition, themeScheme, type Theme } from "../lib/theme";
import type { DashboardSnapshot, View } from "../lib/types";
import { cn } from "../lib/utils";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "./ui/input-group";
import { Kbd } from "./ui/kbd";
import { Separator } from "./ui/separator";
import { Spinner } from "./ui/spinner";
import { Tooltip, TooltipContent, TooltipTrigger } from "./ui/tooltip";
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
  const nextTheme = themeDefinition(pairedTheme(theme));
  const darkScheme = themeScheme(theme) === "dark";

  return (
    <header className="titlebar relative z-30 grid h-[42px] shrink-0 grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-3 bg-background pr-2 pl-2 select-none">
      <div className="titlebar-left flex min-w-0 items-center gap-2">
        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              className="brand-mark grid size-6 shrink-0 place-items-center rounded-[5px] bg-primary p-0 text-[11px] font-semibold text-primary-foreground hover:bg-primary/90"
              onClick={() => onNavigate({ name: "dashboard" })}
              aria-label="Developaa home"
            >
              D
            </Button>
          </TooltipTrigger>
          <TooltipContent>Developaa</TooltipContent>
        </Tooltip>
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

      <div className="titlebar-center grid min-w-0 grid-cols-[52px_minmax(0,1fr)_52px] items-center gap-1.5 max-[1180px]:grid-cols-[52px_minmax(0,1fr)]">
        <div className="flex items-center gap-1">
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                variant="ghost"
                size="icon"
                className="history-button size-6"
                onClick={onBack}
                disabled={!canGoBack}
                aria-label="Go back"
              >
                <ArrowLeft aria-hidden="true" size={14} />
              </Button>
            </TooltipTrigger>
            <TooltipContent>Go back</TooltipContent>
          </Tooltip>
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                variant="ghost"
                size="icon"
                className="history-button size-6"
                onClick={onForward}
                disabled={!canGoForward}
                aria-label="Go forward"
              >
                <ArrowRight aria-hidden="true" size={14} />
              </Button>
            </TooltipTrigger>
            <TooltipContent>Go forward</TooltipContent>
          </Tooltip>
        </div>

        <InputGroup className="command-center h-7 min-w-0 rounded-md border-line bg-surface text-muted-foreground focus-within:border-ring has-[[data-slot=input-group-control]:focus-visible]:border-ring">
          <InputGroupAddon className="py-0 pr-0 pl-2 text-muted-foreground">
            <Search size={13} aria-hidden="true" className="shrink-0" />
          </InputGroupAddon>
          <InputGroupInput
            ref={inputRef}
            type="search"
            value={query}
            onChange={(event) => onQuery(event.target.value)}
            placeholder={placeholder}
            aria-label="Search the active view"
            className="h-full min-w-0 flex-1 px-0 text-[11px] text-foreground placeholder:text-faint"
          />
          <InputGroupAddon
            align="inline-end"
            className="py-0 pr-1.5 has-[>button]:mr-0 has-[>kbd]:mr-0"
          >
            {query ? (
              <Button
                variant="ghost"
                size="icon-sm"
                className="command-clear size-6 shrink-0 text-muted-foreground"
                onClick={() => onQuery("")}
                aria-label="Clear search"
              >
                <X aria-hidden="true" size={11} />
              </Button>
            ) : (
              <Kbd className="h-4 min-w-0 shrink-0 rounded-[3px] border border-line bg-raised px-1.5 py-px font-mono text-[9px] text-faint">
                Ctrl K
              </Kbd>
            )}
          </InputGroupAddon>
        </InputGroup>
        <span aria-hidden="true" className="max-[1180px]:hidden" />
      </div>

      <div className="titlebar-actions flex items-center gap-1">
        <Badge
          variant="outline"
          className={cn(
            "engine-pill h-5 gap-1.5 rounded-full border px-2 text-[9.5px] font-medium whitespace-nowrap",
            live
              ? "border-success/30 bg-success/10 text-success"
              : "border-warning/30 bg-warning/10 text-warning"
          )}
          title={
            live
              ? "Connected to the embedded local engine"
              : "The desktop application is required to connect to the local engine"
          }
        >
          <span className="engine-dot size-1.5 rounded-full bg-current" />
          <span className="engine-label max-[1180px]:hidden">
            {live ? "Local Engine" : "Desktop Required"}
          </span>
        </Badge>

        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="ghost"
              size="icon"
              className="size-6"
              onClick={onRefresh}
              disabled={refreshing}
              aria-label="Refresh analysis"
            >
              {refreshing ? (
                <Spinner className="size-[13px]" />
              ) : (
                <RefreshCw aria-hidden="true" size={13} />
              )}
            </Button>
          </TooltipTrigger>
          <TooltipContent>
            {lastUpdated
              ? `Updated ${relativeTime(lastUpdated)} — refresh analysis`
              : "Refresh analysis"}
          </TooltipContent>
        </Tooltip>

        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="ghost"
              size="icon"
              className="theme-toggle size-6"
              onClick={onToggleTheme}
              aria-label={`Switch to ${nextTheme.label} theme`}
            >
              {darkScheme ? <Sun aria-hidden="true" size={14} /> : <Moon aria-hidden="true" size={14} />}
            </Button>
          </TooltipTrigger>
          <TooltipContent>
            Switch to {nextTheme.label} theme
          </TooltipContent>
        </Tooltip>

        <Separator orientation="vertical" className="mx-0.5 h-4" />

        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="ghost"
              size="icon"
              className={cn(
                "sidebar-toggle size-6",
                sidebarOpen && "bg-accent text-info"
              )}
              onClick={onToggleSidebar}
              aria-label="Toggle workspace context"
              aria-pressed={sidebarOpen}
            >
              <PanelLeft aria-hidden="true" size={14} />
            </Button>
          </TooltipTrigger>
          <TooltipContent>Toggle Workspace Context (Ctrl+B)</TooltipContent>
        </Tooltip>

        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="ghost"
              size="icon"
              className={cn("size-6", panelOpen && "bg-accent text-info")}
              onClick={onTogglePanel}
              aria-label="Toggle logs panel"
              aria-pressed={panelOpen}
            >
              <PanelBottom aria-hidden="true" size={14} />
            </Button>
          </TooltipTrigger>
          <TooltipContent>Toggle Logs Panel (Ctrl+J)</TooltipContent>
        </Tooltip>
      </div>
    </header>
  );
}
