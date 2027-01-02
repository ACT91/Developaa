import {
  Boxes,
  Bug,
  CirclePlay,
  Database,
  FolderTree,
  GitBranch,
  Globe,
  LayoutDashboard,
  LockKeyhole,
  Puzzle,
  Search,
  Settings,
  ShieldCheck,
  type LucideIcon,
} from "lucide-react";

import { cn } from "../lib/utils";
import { activityForView } from "../lib/views";
import type { View } from "../lib/types";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "./ui/tooltip";

export type ActivityTarget =
  | "dashboard"
  | "projects"
  | "search"
  | "environment"
  | "services"
  | "diagnostics"
  | "git"
  | "api"
  | "database"
  | "security"
  | "extensions"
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
  { target: "search", label: "Metadata Search", icon: Search },
  { target: "environment", label: "Environment", icon: Boxes },
  { target: "services", label: "Services & Logs", icon: CirclePlay },
  { target: "diagnostics", label: "Diagnostics", icon: Bug },
  { target: "git", label: "Git Activity", icon: GitBranch },
  { target: "api", label: "API Inspector", icon: Globe },
  { target: "database", label: "Database Inspector", icon: Database },
  { target: "security", label: "Security Inspection", icon: ShieldCheck },
  { target: "extensions", label: "Extensions & Integrations", icon: Puzzle },
];

function badgeCount(value: number): string | null {
  if (value <= 0) return null;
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
    <nav
      className="activity-bar flex w-12 shrink-0 flex-col items-center bg-background pb-1"
      aria-label="Primary navigation"
    >
      <div className="activity-group flex w-full flex-col items-center">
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
            <Tooltip key={item.target}>
              <TooltipTrigger asChild>
                <Button
                  variant="ghost"
                  size="icon"
                  className={cn(
                    "activity-item relative h-11 w-full rounded-none text-muted-foreground hover:bg-raised/70 hover:text-foreground",
                    selected &&
                      "active text-foreground before:absolute before:inset-y-2.5 before:left-0 before:w-[2px] before:rounded-r-sm before:bg-primary"
                  )}
                  aria-label={item.label}
                  aria-current={selected ? "page" : undefined}
                  onClick={() => onSelect(item.target)}
                >
                  <Icon size={20} strokeWidth={1.55} />
                  {badge ? (
                    <Badge className="activity-badge absolute top-1.5 right-1.5 h-[15px] min-w-[15px] justify-center rounded-full border-0 bg-primary px-1 py-0 text-[8.5px] leading-[15px] font-semibold text-primary-foreground tabular-nums">
                      {badge}
                    </Badge>
                  ) : null}
                </Button>
              </TooltipTrigger>
              <TooltipContent side="right">{item.label}</TooltipContent>
            </Tooltip>
          );
        })}
      </div>

      <div className="activity-group mt-auto flex w-full flex-col items-center">
        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="ghost"
              size="icon"
              className={cn(
                "activity-item h-11 w-full rounded-none text-muted-foreground hover:bg-raised/70",
                live ? "text-success hover:text-success" : "text-warning"
              )}
              aria-label="Local privacy settings"
              onClick={() => onSelect("settings")}
            >
              <LockKeyhole aria-hidden="true" size={19} strokeWidth={1.55} />
            </Button>
          </TooltipTrigger>
          <TooltipContent side="right">
            {live
              ? "Local-first · source files open locally, never uploaded"
              : "Desktop runtime required · start the local engine"}
          </TooltipContent>
        </Tooltip>

        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="ghost"
              size="icon"
              className={cn(
                "activity-item relative h-11 w-full rounded-none text-muted-foreground hover:bg-raised/70 hover:text-foreground",
                active === "settings" &&
                  "active text-foreground before:absolute before:inset-y-2 before:left-0 before:w-[2px] before:rounded-r-sm before:bg-primary"
              )}
              aria-label="Settings"
              aria-current={active === "settings" ? "page" : undefined}
              onClick={() => onSelect("settings")}
            >
              <Settings aria-hidden="true" size={20} strokeWidth={1.55} />
            </Button>
          </TooltipTrigger>
          <TooltipContent side="right">Settings</TooltipContent>
        </Tooltip>
      </div>
    </nav>
  );
}
