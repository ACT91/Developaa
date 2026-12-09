import { GitBranch, LockKeyhole, TriangleAlert } from "lucide-react";

import { relativeTime } from "../lib/format";
import type { DashboardSnapshot, RuntimeStatus, View } from "../lib/types";
import { cn } from "../lib/utils";
import { collectIdeBridges, focusProject } from "../lib/workspace";

interface StatusBarProps {
  dashboard: DashboardSnapshot | null;
  runtime: RuntimeStatus | null;
  view: View;
  live: boolean;
  lastUpdated: string | null;
  onOpenGit: () => void;
  onOpenDiagnostics: () => void;
  onOpenSettings: () => void;
}

const item =
  "status-item inline-flex h-[22px] items-center gap-1.5 rounded-[3px] px-1.5 text-[10.5px] whitespace-nowrap text-muted-foreground transition-colors hover:bg-raised hover:text-foreground";

export function StatusBar({
  dashboard,
  runtime,
  view,
  live,
  lastUpdated,
  onOpenGit,
  onOpenDiagnostics,
  onOpenSettings,
}: StatusBarProps) {
  const projects = dashboard?.projects ?? [];
  const repository = focusProject(projects, view);
  const git = repository?.git?.isRepository ? repository.git : undefined;
  const diagnostics =
    (dashboard?.totalErrors ?? 0) + (dashboard?.totalWarnings ?? 0);
  const bridges = collectIdeBridges(projects);
  const bridgeLabel =
    bridges.length === 0
      ? "No IDE bridge"
      : bridges.length <= 2
        ? bridges.map((bridge) => bridge.name).join(" + ")
        : `${bridges.slice(0, 2).map((bridge) => bridge.name).join(" + ")} +${
            bridges.length - 2
          }`;

  return (
    <footer className="status-bar flex h-[26px] min-w-0 items-center justify-between gap-3 border-t border-line bg-background px-3 text-[10.5px] text-muted-foreground">
      <div className="status-group flex min-w-0 items-center gap-1">
        <button
          type="button"
          className={cn(item, "status-action status-git")}
          onClick={onOpenGit}
          title={
            git
              ? `${repository?.name} · ${git.upstream ?? "no upstream"}`
              : "Open Git Activity"
          }
        >
          <GitBranch size={12} />
          <span className="status-branch">{git?.branch ?? "No repository"}</span>
          {git && git.ahead + git.behind > 0 ? (
            <span className="status-sync font-mono text-[9.5px]">
              ↑{git.ahead} ↓{git.behind}
            </span>
          ) : null}
        </button>

        <button
          type="button"
          className={cn(item, "status-action status-privacy text-success")}
          onClick={onOpenSettings}
          title="Local-first architecture — review the privacy boundary"
        >
          <LockKeyhole size={11} />
          <span>Local-First · Offline</span>
        </button>

        <button
          type="button"
          className={cn(item, "status-action status-diagnostics")}
          onClick={onOpenDiagnostics}
          title="Open diagnostics"
        >
          <TriangleAlert size={11} />
          <span>
            {diagnostics} {diagnostics === 1 ? "Diagnostic" : "Diagnostics"}
          </span>
        </button>
      </div>

      <div className="status-group status-right flex min-w-0 items-center gap-3">
        <span className="status-meta inline-flex items-center gap-1.5">
          <span
            className={cn(
              "status-dot size-1.5 rounded-full",
              live ? "live bg-success" : "bg-warning"
            )}
          />
          Engine · {runtime?.serverVersion ?? "not connected"}
        </span>
        <span
          className="status-meta max-[920px]:hidden"
          title={bridges.map((bridge) => bridge.name).join(", ")}
        >
          {bridgeLabel}
        </span>
        <span className="status-meta max-[760px]:hidden">
          Synced {relativeTime(lastUpdated)}
        </span>
      </div>
    </footer>
  );
}
