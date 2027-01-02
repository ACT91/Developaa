import {
  Boxes,
  Bug,
  CirclePlay,
  Command,
  Database,
  FolderTree,
  GitBranch,
  Globe,
  LayoutDashboard,
  Moon,
  Puzzle,
  RefreshCw,
  Search,
  Settings,
  ShieldCheck,
  Sun,
  type LucideIcon,
} from "lucide-react";

import { countDiagnosticCoverage } from "../lib/coverage";
import type { DashboardSnapshot, View } from "../lib/types";
import { pairedTheme, themeDefinition, themeScheme, type Theme } from "../lib/theme";
import { cn } from "../lib/utils";
import { gitChangeCount, totalGitChanges } from "../lib/workspace";
import { Button } from "./ui/button";
import {
  NavigationMenu,
  NavigationMenuContent,
  NavigationMenuItem,
  NavigationMenuLink,
  NavigationMenuList,
  NavigationMenuTrigger,
} from "./ui/navigation-menu";
import { Separator } from "./ui/separator";

interface TopNavProps {
  view: View;
  dashboard: DashboardSnapshot | null;
  theme: Theme;
  refreshing: boolean;
  onNavigate: (view: View) => void;
  onRefresh: () => void;
  onToggleTheme: () => void;
  onOpenPalette: () => void;
}

interface MenuEntry {
  id: string;
  label: string;
  detail?: string;
  icon: LucideIcon;
  disabled?: boolean;
  separatorBefore?: boolean;
  run: () => void;
}

type NavTarget =
  | "dashboard"
  | "projects"
  | "search"
  | "diagnostics"
  | "tools"
  | "git"
  | "extensions"
  | "settings";

const NAV_ITEMS: { target: NavTarget; label: string }[] = [
  { target: "dashboard", label: "Overview" },
  { target: "projects", label: "Projects" },
  { target: "search", label: "Search" },
  { target: "diagnostics", label: "Diagnostics" },
  { target: "tools", label: "Tools" },
  { target: "git", label: "Git" },
  { target: "extensions", label: "Extensions" },
];

function activeTarget(view: View): NavTarget {
  switch (view.name) {
    case "project":
    case "projects": return "projects";
    case "search": return "search";
    case "diagnostics": return "diagnostics";
    case "environment":
    case "services":
    case "api":
    case "database":
    case "security": return "tools";
    case "git": return "git";
    case "extensions": return "extensions";
    case "settings": return "settings";
    default: return "dashboard";
  }
}

function MenuIcon({ icon: Icon }: { icon: LucideIcon }) {
  return <Icon size={13} strokeWidth={1.8} className="shrink-0 text-faint" />;
}

export function TopNav({
  view,
  dashboard,
  theme,
  refreshing,
  onNavigate,
  onRefresh,
  onToggleTheme,
  onOpenPalette,
}: TopNavProps) {
  const active = activeTarget(view);
  const nextTheme = themeDefinition(pairedTheme(theme));
  const nextThemeIcon = themeScheme(theme) === "dark" ? Sun : Moon;
  const projects = dashboard?.projects ?? [];
  const diagnosticsCoverage = countDiagnosticCoverage(projects);
  const diagnosticsDetail =
    diagnosticsCoverage.total === 0
      ? "No workspaces registered"
      : diagnosticsCoverage.current === 0
        ? diagnosticsCoverage.stale > 0
          ? "Stored diagnostics stale · reconnect an editor"
          : "Not collected · connect an editor"
        : `${dashboard?.totalErrors ?? 0} errors · ${dashboard?.totalWarnings ?? 0} warnings${
            diagnosticsCoverage.current < diagnosticsCoverage.total
              ? ` · ${diagnosticsCoverage.current}/${diagnosticsCoverage.total} covered`
              : ""
          }`;
  const projectItems: MenuEntry[] = projects.slice(0, 5).map((project) => ({
    id: `project-${project.id}`,
    label: project.name,
    detail: project.framework ?? project.language,
    icon: FolderTree,
    run: () => onNavigate({ name: "project", id: project.id }),
  }));
  const gitProjects: MenuEntry[] = projects
    .filter((project) => project.git?.isRepository)
    .sort((l, r) => gitChangeCount(r.git) - gitChangeCount(l.git))
    .slice(0, 4)
    .map((project) => ({
      id: `git-${project.id}`,
      label: project.name,
      detail: `${gitChangeCount(project.git)} changed path${gitChangeCount(project.git) === 1 ? "" : "s"} · ${project.git?.branch ?? "detached"}`,
      icon: GitBranch,
      run: () => onNavigate({ name: "project", id: project.id }),
    }));

  const menus: Record<NavTarget, MenuEntry[]> = {
    dashboard: [
      { id: "overview", label: "Project Overview", detail: "Diagnostic coverage, health, and priority issues", icon: LayoutDashboard, run: () => onNavigate({ name: "dashboard" }) },
      { id: "palette", label: "Command Palette", detail: "Search every view and project", icon: Command, run: onOpenPalette },
      { id: "settings", label: "Settings", detail: "Appearance, runtime, and privacy", icon: Settings, separatorBefore: true, run: () => onNavigate({ name: "settings" }) },
      { id: "theme", label: `Switch to ${nextTheme.label} theme`, icon: nextThemeIcon, run: onToggleTheme },
    ],
    projects: [
      { id: "all-projects", label: "All Projects", detail: `${dashboard?.totalProjects ?? 0} tracked workspace${(dashboard?.totalProjects ?? 0) === 1 ? "" : "s"}`, icon: FolderTree, run: () => onNavigate({ name: "projects" }) },
      ...projectItems.map((entry, index) => ({ ...entry, separatorBefore: index === 0 })),
    ],
    search: [
      { id: "metadata-search", label: "Metadata Search", detail: "Project metadata, diagnostics, deps, ports, actions (Ctrl+Shift+F)", icon: Search, run: () => onNavigate({ name: "search" }) },
      { id: "search-palette", label: "Command Palette", detail: "Run commands and jump to views", icon: Command, separatorBefore: true, run: onOpenPalette },
    ],
    diagnostics: [
      { id: "diagnostics", label: "All Diagnostics", detail: diagnosticsDetail, icon: Bug, run: () => onNavigate({ name: "diagnostics" }) },
      { id: "run-diagnostics", label: refreshing ? "Scanning…" : "Run Diagnostics", detail: "Refresh from connected IDE bridges", icon: RefreshCw, disabled: refreshing, separatorBefore: true, run: onRefresh },
    ],
    tools: [
      { id: "environment", label: "Development Environment", detail: "Toolchains, manifests, and scripts", icon: Boxes, run: () => onNavigate({ name: "environment" }) },
      { id: "services", label: "Services & Process Output", detail: "Run tasks and inspect managed processes", icon: CirclePlay, run: () => onNavigate({ name: "services" }) },
      { id: "api", label: "API Inspector", detail: "HTTP requests and responses", icon: Globe, separatorBefore: true, run: () => onNavigate({ name: "api" }) },
      { id: "database", label: "Database Inspector", detail: "PostgreSQL, MySQL, and SQLite read-only queries", icon: Database, run: () => onNavigate({ name: "database" }) },
      { id: "security", label: "Security Inspection", detail: "Built-in and extension rule scan", icon: ShieldCheck, run: () => onNavigate({ name: "security" }) },
    ],
    git: [
      { id: "git", label: "Git Activity", detail: `${totalGitChanges(projects)} changed path${totalGitChanges(projects) === 1 ? "" : "s"}`, icon: GitBranch, run: () => onNavigate({ name: "git" }) },
      ...gitProjects.map((entry, index) => ({ ...entry, separatorBefore: index === 0 })),
    ],
    extensions: [
      { id: "extensions", label: "Extensions & Integrations", detail: "Connectors, built-in capabilities, platform status", icon: Puzzle, run: () => onNavigate({ name: "extensions" }) },
      { id: "plugin-platform", label: "Local Plugins & Trust", detail: "Install, grant, and audit local WASM plugins", icon: ShieldCheck, separatorBefore: true, run: () => onNavigate({ name: "extensions" }) },
    ],
    settings: [
      { id: "settings", label: "Settings", detail: "Appearance, local core, and privacy", icon: Settings, run: () => onNavigate({ name: "settings" }) },
      { id: "theme-setting", label: `Switch to ${nextTheme.label} theme`, icon: nextThemeIcon, run: onToggleTheme },
    ],
  };

  return (
    <NavigationMenu
      viewport={false}
      className="top-nav max-w-none flex-none justify-start"
      aria-label="Developaa menus"
    >
      <NavigationMenuList className="top-nav-list flex-none justify-start gap-0.5">
        {NAV_ITEMS.map((item) => {
          const isActive = active === item.target;
          return (
            <NavigationMenuItem
              key={item.target}
              className="top-nav-group relative flex h-7 items-center"
            >
              <NavigationMenuTrigger
                className={cn(
                  "top-nav-item h-7 gap-0.5 rounded-[3px] px-2 text-[11px] font-normal whitespace-nowrap max-[1180px]:px-1.5 data-[state=open]:bg-raised data-[state=open]:text-foreground [&>svg]:relative [&>svg]:top-0 [&>svg]:ml-0.5 [&>svg]:size-3",
                  isActive
                    ? "active bg-transparent text-foreground"
                    : "bg-transparent text-muted-foreground hover:bg-raised/70 hover:text-foreground"
                )}
                aria-current={isActive ? "page" : undefined}
              >
                {item.label}
              </NavigationMenuTrigger>
              <NavigationMenuContent className="top-nav-dropdown absolute top-full left-0 z-50 mt-1.5 w-[264px] overflow-hidden rounded-md border border-line-strong bg-overlay p-1 text-[11px] shadow-2xl md:w-[264px]">
                {menus[item.target].map((entry) => (
                  <div key={entry.id}>
                    {entry.separatorBefore ? (
                      <Separator className="my-1" />
                    ) : null}
                    <NavigationMenuLink asChild>
                      <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        className="flex h-auto w-full items-center justify-start gap-2 rounded-none px-2.5 py-1.5 text-left text-[11px] font-normal whitespace-normal transition-colors hover:bg-raised disabled:pointer-events-none disabled:opacity-50"
                        disabled={entry.disabled}
                        onClick={entry.run}
                      >
                        <MenuIcon icon={entry.icon} />
                        <span className="min-w-0 flex-1">
                          <span className="block truncate text-[11px] text-foreground">
                            {entry.label}
                          </span>
                          {entry.detail ? (
                            <span className="mt-0.5 block truncate text-[9.5px] text-faint">
                              {entry.detail}
                            </span>
                          ) : null}
                        </span>
                      </Button>
                    </NavigationMenuLink>
                  </div>
                ))}
              </NavigationMenuContent>
            </NavigationMenuItem>
          );
        })}

        <NavigationMenuItem className="flex h-7 items-center">
          <Button
            variant="ghost"
            size="icon"
            className="top-nav-item ml-0.5 h-7 w-7"
            aria-label="Command palette"
            title="Command Palette (Ctrl+P)"
            onClick={onOpenPalette}
          >
            <Command aria-hidden="true" size={13} />
          </Button>
        </NavigationMenuItem>
      </NavigationMenuList>
    </NavigationMenu>
  );
}
