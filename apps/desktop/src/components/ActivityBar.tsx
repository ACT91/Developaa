import {
  FolderTree,
  GitBranch,
  LayoutDashboard,
  ListChecks,
  Settings,
  type LucideIcon,
} from "lucide-react";

import { activityForView } from "../lib/views";
import type { View } from "../lib/types";

export type ActivityTarget =
  | "dashboard"
  | "projects"
  | "diagnostics"
  | "git"
  | "settings";

interface ActivityBarProps {
  view: View;
  live: boolean;
  errorCount: number;
  onSelect: (target: ActivityTarget) => void;
}

const ITEMS: { target: ActivityTarget; label: string; icon: LucideIcon }[] = [
  { target: "dashboard", label: "Overview", icon: LayoutDashboard },
  { target: "projects", label: "Projects", icon: FolderTree },
  { target: "diagnostics", label: "Diagnostics", icon: ListChecks },
  { target: "git", label: "Git Activity", icon: GitBranch },
];

export function ActivityBar({
  view,
  live,
  errorCount,
  onSelect,
}: ActivityBarProps) {
  const active = activityForView(view);

  return (
    <nav className="activity-bar" aria-label="Primary navigation">
      {ITEMS.map((item) => {
        const Icon = item.icon;
        const selected = active === item.target;
        return (
          <button
            key={item.target}
            type="button"
            className={`activity-item${selected ? " active" : ""}`}
            aria-label={item.label}
            aria-current={selected ? "page" : undefined}
            title={item.label}
            onClick={() => onSelect(item.target)}
          >
            <Icon size={22} strokeWidth={1.6} />
            {item.target === "diagnostics" && errorCount > 0 ? (
              <span className="activity-badge">{errorCount}</span>
            ) : null}
          </button>
        );
      })}

      <span className="activity-spacer" />

      <span
        className={`activity-connection ${live ? "live" : "demo"}`}
        title={live ? "Local core connected" : "Showing demo data"}
        aria-label={live ? "Local core connected" : "Showing demo data"}
      >
        <span className={`status-dot ${live ? "live" : "demo"}`} />
      </span>

      <button
        type="button"
        className={`activity-item${active === "settings" ? " active" : ""}`}
        aria-label="Settings"
        aria-current={active === "settings" ? "page" : undefined}
        title="Settings"
        onClick={() => onSelect("settings")}
      >
        <Settings size={22} strokeWidth={1.6} />
      </button>
    </nav>
  );
}
