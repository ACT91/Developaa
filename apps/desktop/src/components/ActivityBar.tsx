import {
  Bug,
  FolderTree,
  GitBranch,
  LayoutDashboard,
  LockKeyhole,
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
  warningCount: number;
  changeCount: number;
  onSelect: (target: ActivityTarget) => void;
}

const ITEMS: { target: ActivityTarget; label: string; icon: LucideIcon }[] = [
  { target: "dashboard", label: "Project Overview", icon: LayoutDashboard },
  { target: "projects", label: "Projects", icon: FolderTree },
  { target: "diagnostics", label: "Diagnostics", icon: Bug },
  { target: "git", label: "Git Activity", icon: GitBranch },
];

function badgeCount(value: number): string | null {
  if (value <= 0) {
    return null;
  }
  return value > 99 ? "99+" : String(value);
}

export function ActivityBar({
  view,
  live,
  errorCount,
  warningCount,
  changeCount,
  onSelect,
}: ActivityBarProps) {
  const active = activityForView(view);
  const diagnosticCount = badgeCount(errorCount + warningCount);
  const changes = badgeCount(changeCount);

  return (
    <nav className="activity-bar" aria-label="Primary navigation">
      <div className="activity-group">
        {ITEMS.map((item) => {
          const Icon = item.icon;
          const selected = active === item.target;
          const badge =
            item.target === "diagnostics"
              ? diagnosticCount
              : item.target === "git"
                ? changes
                : null;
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
              <Icon size={20} strokeWidth={1.6} />
              {badge ? <span className="activity-badge">{badge}</span> : null}
            </button>
          );
        })}
      </div>

      <span className="activity-spacer" />

      <div className="activity-group">
        <button
          type="button"
          className={`activity-item privacy${live ? " live" : " demo"}`}
          aria-label="Local privacy settings"
          title={
            live
              ? "Local-first · no source contents collected"
              : "Demo mode · configure the local engine"
          }
          onClick={() => onSelect("settings")}
        >
          <LockKeyhole size={19} strokeWidth={1.6} />
        </button>
        <button
          type="button"
          className={`activity-item${active === "settings" ? " active" : ""}`}
          aria-label="Settings"
          aria-current={active === "settings" ? "page" : undefined}
          title="Settings"
          onClick={() => onSelect("settings")}
        >
          <Settings size={20} strokeWidth={1.6} />
        </button>
      </div>
    </nav>
  );
}
