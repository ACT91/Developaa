import {
  FolderKanban,
  GitBranch,
  LayoutDashboard,
  ListChecks,
  Radio,
  Settings,
  ShieldCheck,
  type LucideIcon,
} from "lucide-react";

import type { View } from "../lib/types";
import { Logo } from "./Logo";

interface SidebarProps {
  view: View;
  live: boolean;
  projectCount: number;
  averageHealth: number;
  onNavigate: (view: View) => void;
}

interface NavEntry {
  label: string;
  icon: LucideIcon;
  target: "dashboard" | "projects" | "diagnostics" | "git" | "settings";
}

const SECTIONS: { label: string; items: NavEntry[] }[] = [
  {
    label: "Workspace",
    items: [
      { label: "Overview", icon: LayoutDashboard, target: "dashboard" },
      { label: "Projects", icon: FolderKanban, target: "projects" },
    ],
  },
  {
    label: "Intelligence",
    items: [
      { label: "Diagnostics", icon: ListChecks, target: "diagnostics" },
      { label: "Git activity", icon: GitBranch, target: "git" },
    ],
  },
  {
    label: "System",
    items: [{ label: "Settings", icon: Settings, target: "settings" }],
  },
];

function isActive(view: View, target: NavEntry["target"]): boolean {
  if (target === "projects") {
    return view.name === "projects" || view.name === "project";
  }
  return view.name === target;
}

export function Sidebar({
  view,
  live,
  projectCount,
  averageHealth,
  onNavigate,
}: SidebarProps) {
  return (
    <aside className="sidebar">
      <div className="sidebar-top">
        <Logo />
      </div>

      <nav className="sidebar-nav" aria-label="Main navigation">
        {SECTIONS.map((section) => (
          <div className="nav-section" key={section.label}>
            <span className="nav-section-label">{section.label}</span>
            {section.items.map((item) => {
              const Icon = item.icon;
              const active = isActive(view, item.target);
              return (
                <button
                  key={item.target}
                  type="button"
                  className={`nav-item${active ? " active" : ""}`}
                  aria-current={active ? "page" : undefined}
                  onClick={() => onNavigate({ name: item.target } as View)}
                >
                  <Icon size={17} strokeWidth={1.8} />
                  <span>{item.label}</span>
                  {item.target === "projects" && projectCount > 0 ? (
                    <span className="nav-count">{projectCount}</span>
                  ) : null}
                </button>
              );
            })}
          </div>
        ))}
      </nav>

      <div className="sidebar-footer">
        <div className="health-mini">
          <div className="health-mini-head">
            <span>Environment health</span>
            <strong>{averageHealth}</strong>
          </div>
          <div className="health-mini-track">
            <span style={{ width: `${averageHealth}%` }} />
          </div>
        </div>

        <div className="core-pill">
          <span className={`status-dot ${live ? "live" : "demo"}`} />
          <div>
            <strong>{live ? "Local core connected" : "Preview workspace"}</strong>
            <span>{live ? "Live analysis on this device" : "Demo data"}</span>
          </div>
          <Radio size={14} />
        </div>

        <div className="privacy-chip">
          <ShieldCheck size={13} />
          <span>Local-first. No source uploads.</span>
        </div>
      </div>
    </aside>
  );
}
