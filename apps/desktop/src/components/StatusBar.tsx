import { Activity, GitBranch, LockKeyhole, TriangleAlert } from "lucide-react";

import { countDiagnosticCoverage } from "../lib/coverage";
import { relativeTime } from "../lib/format";
import type { DashboardSnapshot, RuntimeStatus, View } from "../lib/types";
import { cn } from "../lib/utils";
import { collectIdeBridges, focusProject } from "../lib/workspace";
import { useWorkspaceTools } from "../state/WorkspaceToolsProvider";
import { Button } from "./ui/button";
import { Separator } from "./ui/separator";
import { Tooltip, TooltipContent, TooltipTrigger } from "./ui/tooltip";

interface StatusBarProps {
  dashboard: DashboardSnapshot | null;
  runtime: RuntimeStatus | null;
  view: View;
  live: boolean;
  lastUpdated: string | null;
  onOpenGit: () => void;
  onOpenDiagnostics: () => void;
  onOpenServices: () => void;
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
  onOpenServices,
  onOpenSettings,
}: StatusBarProps) {
  const { services, serviceExits } = useWorkspaceTools();
  const runningServices = services.filter(
    (service) => service.state === "running"
  ).length;
  const orphanedServices = services.filter(
    (service) => service.state === "orphaned"
  ).length;
  const failedServices = serviceExits.filter(
    (serviceExit) => !serviceExit.success
  ).length;
  const servicesLabel =
    failedServices > 0
      ? `${failedServices} failed${
          runningServices > 0 ? ` · ${runningServices} running` : ""
        }`
      : runningServices > 0
        ? `${runningServices} running`
        : orphanedServices > 0
          ? `${orphanedServices} orphaned`
          : "0 running";
  const servicesNote =
    services.length === 0 && serviceExits.length === 0
      ? "No managed processes started this session"
      : `${runningServices} running · ${orphanedServices} orphaned · ${serviceExits.length} recent exits${failedServices > 0 ? ` (${failedServices} failed)` : ""}`;
  const projects = dashboard?.projects ?? [];
  const repository = focusProject(projects, view);
  const git = repository?.git?.isRepository ? repository.git : undefined;
  const coverage = countDiagnosticCoverage(projects);
  const findings =
    (dashboard?.totalErrors ?? 0) + (dashboard?.totalWarnings ?? 0);
  const diagnosticsLabel =
    coverage.total === 0
      ? "Diagnostics"
      : coverage.current === 0
        ? coverage.stale > 0
          ? "Diagnostics stale"
          : "Diagnostics not collected"
        : `${findings} ${findings === 1 ? "Diagnostic" : "Diagnostics"}`;
  const coverageNote =
    coverage.total === 0
      ? "No workspaces registered"
      : coverage.current === coverage.total
        ? "Current diagnostics"
        : coverage.current === 0
          ? coverage.stale > 0
            ? "Stored diagnostics are stale"
            : "No diagnostics collected yet"
          : `${coverage.current} of ${coverage.total} workspaces have current diagnostics`;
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
        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="ghost"
              size="sm"
              className="status-action status-git h-6 rounded-[3px] px-1.5 text-[10.5px] text-muted-foreground"
              onClick={onOpenGit}
            >
              <span className="contents">
                <GitBranch size={12} aria-hidden="true" />
              </span>
              <span className="status-branch">{git?.branch ?? "No repository"}</span>
              {git && git.ahead + git.behind > 0 ? (
                <span className="font-mono text-[9.5px]">
                  ↑{git.ahead} ↓{git.behind}
                </span>
              ) : null}
            </Button>
          </TooltipTrigger>
          <TooltipContent>
            {git
              ? `${repository?.name} · ${git.upstream ?? "no upstream"}`
              : "Open Git Activity"}
          </TooltipContent>
        </Tooltip>

        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="ghost"
              size="sm"
              className={cn(
                "status-action status-privacy h-6 rounded-[3px] px-1.5 text-[10.5px]",
                live ? "text-success" : "text-warning"
              )}
              onClick={onOpenSettings}
            >
              <span className="contents">
                <LockKeyhole size={11} aria-hidden="true" />
              </span>
              <span>{live ? "Local-First · Offline" : "Runtime not connected"}</span>
            </Button>
          </TooltipTrigger>
          <TooltipContent>
            {live
              ? "Local-first architecture — review the privacy boundary"
              : "The local runtime is not connected — open Settings to review"}
          </TooltipContent>
        </Tooltip>

        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="ghost"
              size="sm"
              className="status-action status-diagnostics h-6 rounded-[3px] px-1.5 text-[10.5px] text-muted-foreground"
              onClick={onOpenDiagnostics}
            >
              <span className="contents">
                <TriangleAlert size={11} aria-hidden="true" />
              </span>
              <span>{diagnosticsLabel}</span>
            </Button>
          </TooltipTrigger>
          <TooltipContent>{`Open diagnostics · ${coverageNote}`}</TooltipContent>
        </Tooltip>

        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="ghost"
              size="sm"
              className={cn(
                "status-action status-services h-6 rounded-[3px] px-1.5 text-[10.5px]",
                failedServices > 0
                  ? "text-destructive"
                  : runningServices > 0
                    ? "text-success"
                    : "text-muted-foreground"
              )}
              onClick={onOpenServices}
            >
              <span className="contents">
                <Activity size={11} aria-hidden="true" />
              </span>
              <span className="status-services-label">{servicesLabel}</span>
            </Button>
          </TooltipTrigger>
          <TooltipContent>{`Open services · ${servicesNote}`}</TooltipContent>
        </Tooltip>
      </div>

      <div className="status-group status-right flex min-w-0 items-center gap-3">
        <span
          className="status-meta inline-flex items-center gap-1.5"
          role="status"
          aria-live="polite"
        >
          <span
            aria-hidden="true"
            className={cn(
              "status-dot size-1.5 rounded-full",
              live ? "bg-success" : "bg-warning"
            )}
          />
          {live
            ? `Engine · ${runtime?.serverVersion ?? "connected"}`
            : "Engine · offline"}
        </span>
        <Separator orientation="vertical" className="h-3" />
        <Tooltip>
          <TooltipTrigger asChild>
            <span
              className="status-meta max-[920px]:hidden cursor-default"
              title={bridges.map((bridge) => bridge.name).join(", ")}
            >
              {bridgeLabel}
            </span>
          </TooltipTrigger>
          <TooltipContent>
            {bridges.map((b) => b.name).join(", ") || "No IDE bridges"}
          </TooltipContent>
        </Tooltip>
        <span className="status-meta max-[760px]:hidden">
          {live ? `Synced ${relativeTime(lastUpdated)}` : "Offline · not synced"}
        </span>
      </div>
    </footer>
  );
}
