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
import { useEffect, useRef, useState } from "react";

import type { DashboardSnapshot, View } from "../lib/types";
import type { Theme } from "../lib/theme";
import { cn } from "../lib/utils";
import { gitChangeCount, totalGitChanges } from "../lib/workspace";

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
    case "projects":
      return "projects";
    case "search":
      return "search";
    case "diagnostics":
      return "diagnostics";
    case "environment":
    case "services":
    case "api":
    case "database":
    case "security":
      return "tools";
    case "git":
      return "git";
    case "extensions":
      return "extensions";
    case "settings":
      return "settings";
    default:
      return "dashboard";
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
  const [open, setOpen] = useState<NavTarget | null>(null);
  const navRef = useRef<HTMLElement>(null);
  const active = activeTarget(view);
  const projects = dashboard?.projects ?? [];
  const projectItems: MenuEntry[] = projects.slice(0, 5).map((project) => ({
    id: `project-${project.id}`,
    label: project.name,
    detail: project.framework ?? project.language,
    icon: FolderTree,
    run: () => onNavigate({ name: "project", id: project.id }),
  }));
  const gitProjects: MenuEntry[] = projects
    .filter((project) => project.git?.isRepository)
    .sort((left, right) => gitChangeCount(right.git) - gitChangeCount(left.git))
    .slice(0, 4)
    .map((project) => ({
      id: `git-${project.id}`,
      label: project.name,
      detail: `${gitChangeCount(project.git)} changed path${
        gitChangeCount(project.git) === 1 ? "" : "s"
      } · ${project.git?.branch ?? "detached"}`,
      icon: GitBranch,
      run: () => onNavigate({ name: "project", id: project.id }),
    }));

  const menus: Record<NavTarget, MenuEntry[]> = {
    dashboard: [
      {
        id: "overview",
        label: "Project Overview",
        detail: "Cross-project health and priority issues",
        icon: LayoutDashboard,
        run: () => onNavigate({ name: "dashboard" }),
      },
      {
        id: "palette",
        label: "Command Palette",
        detail: "Search every view and project",
        icon: Command,
        run: onOpenPalette,
      },
      {
        id: "settings",
        label: "Settings",
        detail: "Appearance, runtime, and privacy",
        icon: Settings,
        separatorBefore: true,
        run: () => onNavigate({ name: "settings" }),
      },
      {
        id: "theme",
        label: `Switch to ${theme === "dark" ? "Light" : "Dark"} theme`,
        icon: theme === "dark" ? Sun : Moon,
        run: onToggleTheme,
      },
    ],
    projects: [
      {
        id: "all-projects",
        label: "All Projects",
        detail: `${dashboard?.totalProjects ?? 0} tracked workspace${
          (dashboard?.totalProjects ?? 0) === 1 ? "" : "s"
        }`,
        icon: FolderTree,
        run: () => onNavigate({ name: "projects" }),
      },
      ...projectItems.map((entry, index) => ({
        ...entry,
        separatorBefore: index === 0,
      })),
    ],
    search: [
      {
        id: "cross-project-search",
        label: "Cross-Project Search",
        detail: "Metadata, diagnostics, deps, ports, actions (Ctrl+Shift+F)",
        icon: Search,
        run: () => onNavigate({ name: "search" }),
      },
      {
        id: "search-palette",
        label: "Command Palette",
        detail: "Run commands and jump to views",
        icon: Command,
        separatorBefore: true,
        run: onOpenPalette,
      },
    ],
    diagnostics: [
      {
        id: "diagnostics",
        label: "All Diagnostics",
        detail: `${dashboard?.totalErrors ?? 0} errors · ${
          dashboard?.totalWarnings ?? 0
        } warnings`,
        icon: Bug,
        run: () => onNavigate({ name: "diagnostics" }),
      },
      {
        id: "run-diagnostics",
        label: refreshing ? "Scanning…" : "Run Diagnostics",
        detail: "Refresh from connected IDE bridges",
        icon: RefreshCw,
        disabled: refreshing,
        separatorBefore: true,
        run: onRefresh,
      },
    ],
    tools: [
      {
        id: "environment",
        label: "Development Environment",
        detail: "Toolchains, manifests, and scripts",
        icon: Boxes,
        run: () => onNavigate({ name: "environment" }),
      },
      {
        id: "services",
        label: "Services & Process Output",
        detail: "Run scripts and inspect managed processes",
        icon: CirclePlay,
        run: () => onNavigate({ name: "services" }),
      },
      {
        id: "api",
        label: "API Inspector",
        detail: "HTTP requests and responses",
        icon: Globe,
        separatorBefore: true,
        run: () => onNavigate({ name: "api" }),
      },
      {
        id: "database",
        label: "Database Inspector",
        detail: "PostgreSQL, MySQL, and SQLite read-only queries",
        icon: Database,
        run: () => onNavigate({ name: "database" }),
      },
      {
        id: "security",
        label: "Security Inspection",
        detail: "Local credential and TLS pattern scan",
        icon: ShieldCheck,
        run: () => onNavigate({ name: "security" }),
      },
    ],
    git: [
      {
        id: "git",
        label: "Git Activity",
        detail: `${totalGitChanges(projects)} changed path${
          totalGitChanges(projects) === 1 ? "" : "s"
        }`,
        icon: GitBranch,
        run: () => onNavigate({ name: "git" }),
      },
      ...gitProjects.map((entry, index) => ({
        ...entry,
        separatorBefore: index === 0,
      })),
    ],
    extensions: [
      {
        id: "extensions",
        label: "Extensions & Integrations",
        detail: "Connectors, built-in capabilities, platform status",
        icon: Puzzle,
        run: () => onNavigate({ name: "extensions" }),
      },
      {
        id: "plugin-platform",
        label: "Plugin Platform Status",
        detail: "Design stage · not installable",
        icon: ShieldCheck,
        separatorBefore: true,
        run: () => onNavigate({ name: "extensions" }),
      },
    ],
    settings: [
      {
        id: "settings",
        label: "Settings",
        detail: "Appearance, local core, and privacy",
        icon: Settings,
        run: () => onNavigate({ name: "settings" }),
      },
      {
        id: "theme-setting",
        label: `Switch to ${theme === "dark" ? "Light" : "Dark"} theme`,
        icon: theme === "dark" ? Sun : Moon,
        run: onToggleTheme,
      },
    ],
  };

  useEffect(() => {
    setOpen(null);
  }, [view]);

  useEffect(() => {
    const onPointerDown = (event: PointerEvent) => {
      if (!navRef.current?.contains(event.target as Node)) {
        setOpen(null);
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setOpen(null);
      }
    };
    document.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, []);

  const navigate = (item: MenuEntry) => {
    setOpen(null);
    item.run();
  };

  return (
    <nav
      ref={navRef}
      className="top-nav flex items-center gap-0.5 max-[900px]:hidden"
      role="menubar"
      aria-label="Developaa menus"
    >
      {NAV_ITEMS.map((item) => {
        const isActive = active === item.target;
        const isOpen = open === item.target;
        return (
          <div
            key={item.target}
            className="top-nav-group relative flex h-7 items-center"
            role="none"
            onPointerEnter={() => {
              if (open && !isOpen) {
                setOpen(item.target);
              }
            }}
          >
            <button
              type="button"
              className={cn(
                "top-nav-item flex h-7 items-center rounded-[3px] px-2 text-[11px] whitespace-nowrap transition-colors",
                isOpen
                  ? "bg-raised text-foreground"
                  : isActive
                    ? "active text-foreground"
                    : "text-muted-foreground hover:bg-raised/70 hover:text-foreground"
              )}
              role="menuitem"
              aria-current={isActive ? "page" : undefined}
              aria-haspopup="menu"
              aria-expanded={isOpen}
              onClick={() => setOpen(isOpen ? null : item.target)}
            >
              {item.label}
            </button>

            {isOpen ? (
              <div
                className="top-nav-dropdown absolute top-full left-0 z-50 mt-1.5 w-[264px] overflow-hidden rounded-md border border-line-strong bg-overlay py-1 text-[11px] shadow-2xl"
                role="menu"
                aria-label={`${item.label} menu`}
              >
                {menus[item.target].map((entry) => (
                  <div key={entry.id} role="none">
                    {entry.separatorBefore ? (
                      <div
                        className="my-1 h-px bg-line"
                        role="separator"
                        aria-hidden="true"
                      />
                    ) : null}
                    <button
                      type="button"
                      className="flex w-full items-center gap-2 px-2.5 py-1.5 text-left transition-colors hover:bg-raised disabled:pointer-events-none disabled:opacity-50"
                      role="menuitem"
                      disabled={entry.disabled}
                      onClick={() => navigate(entry)}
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
                    </button>
                  </div>
                ))}
              </div>
            ) : null}
          </div>
        );
      })}

      <button
        type="button"
        className="top-nav-item ml-0.5 grid h-7 w-7 place-items-center rounded-[3px] text-muted-foreground transition-colors hover:bg-raised/70 hover:text-foreground"
        role="menuitem"
        aria-label="Command palette"
        title="Command Palette (Ctrl+P)"
        onClick={() => {
          setOpen(null);
          onOpenPalette();
        }}
      >
        <Command size={13} />
      </button>
    </nav>
  );
}
