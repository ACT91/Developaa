import {
  GitBranch,
  LockKeyhole,
  TriangleAlert,
} from "lucide-react";

import { relativeTime } from "../lib/format";
import type {
  DashboardSnapshot,
  RuntimeStatus,
  View,
} from "../lib/types";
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
    <footer className="status-bar">
      <div className="status-group">
        <button
          type="button"
          className="status-item status-action status-git"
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
            <span className="status-sync">
              ↑{git.ahead} ↓{git.behind}
            </span>
          ) : null}
        </button>

        <button
          type="button"
          className="status-item status-action status-privacy"
          onClick={onOpenSettings}
          title="Local-first architecture — review the privacy boundary"
        >
          <LockKeyhole size={11} />
          <span>Local-First · Offline</span>
        </button>

        <button
          type="button"
          className="status-item status-action status-diagnostics"
          onClick={onOpenDiagnostics}
          title="Open diagnostics"
        >
          <TriangleAlert size={11} />
          <span>
            {diagnostics} {diagnostics === 1 ? "Diagnostic" : "Diagnostics"}
          </span>
        </button>
      </div>

      <div className="status-group status-right">
        <span className="status-meta">
          <span className={`status-dot ${live ? "live" : "demo"}`} />
          Engine · {runtime?.serverVersion ?? "not connected"}
        </span>
        <span className="status-meta" title={bridges.map((bridge) => bridge.name).join(", ")}>
          {bridgeLabel}
        </span>
        <span className="status-meta">
          Synced {relativeTime(lastUpdated)}
        </span>
      </div>
    </footer>
  );
}
