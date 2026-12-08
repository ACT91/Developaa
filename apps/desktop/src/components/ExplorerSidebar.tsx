import {
  ChevronDown,
  FileCode2,
  Folder,
  GitBranch,
  LayoutDashboard,
  ListChecks,
  MoreHorizontal,
  Settings,
  ShieldCheck,
  X,
  type LucideIcon,
} from "lucide-react";
import { useMemo, type ReactNode } from "react";

import { shortPath } from "../lib/format";
import type { DashboardSnapshot, View } from "../lib/types";
import { viewKey, viewTitle } from "../lib/views";

interface ExplorerSidebarProps {
  tabs: View[];
  view: View;
  dashboard: DashboardSnapshot | null;
  live: boolean;
  onSelectView: (view: View) => void;
  onCloseTab: (view: View) => void;
}

function tabIcon(view: View): LucideIcon {
  switch (view.name) {
    case "projects":
      return Folder;
    case "project":
      return FileCode2;
    case "diagnostics":
      return ListChecks;
    case "git":
      return GitBranch;
    case "settings":
      return Settings;
    default:
      return LayoutDashboard;
  }
}

function Section({
  title,
  children,
  action,
}: {
  title: string;
  children: ReactNode;
  action?: ReactNode;
}) {
  return (
    <section className="explorer-section">
      <div className="explorer-section-head">
        <ChevronDown size={12} aria-hidden="true" />
        <span>{title}</span>
        {action ? <span className="explorer-section-action">{action}</span> : null}
      </div>
      {children}
    </section>
  );
}

export function ExplorerSidebar({
  tabs,
  view,
  dashboard,
  live,
  onSelectView,
  onCloseTab,
}: ExplorerSidebarProps) {
  const totals = useMemo(() => {
    let information = 0;
    let hints = 0;
    for (const project of dashboard?.projects ?? []) {
      information += project.analysis.information;
      hints += project.analysis.hints;
    }
    return {
      errors: dashboard?.totalErrors ?? 0,
      warnings: dashboard?.totalWarnings ?? 0,
      information,
      hints,
    };
  }, [dashboard]);

  const activeKey = viewKey(view);
  const projects = dashboard?.projects ?? [];

  return (
    <aside className="explorer" aria-label="Workspace explorer">
      <header className="explorer-head">
        <span>Explorer</span>
        <button
          type="button"
          className="explorer-head-action"
          aria-label="Explorer actions"
          title="Explorer actions"
        >
          <MoreHorizontal size={14} />
        </button>
      </header>

      <div className="explorer-scroll">
        <Section title="Open Editors">
          {tabs.length === 0 ? (
            <p className="explorer-empty">No open editors</p>
          ) : (
            tabs.map((tab) => {
              const active = viewKey(tab) === activeKey;
              const Icon = tabIcon(tab);
              return (
                <div
                  className={`explorer-row${active ? " active" : ""}`}
                  key={viewKey(tab)}
                >
                  <button
                    type="button"
                    className="explorer-row-main"
                    onClick={() => onSelectView(tab)}
                    title={viewTitle(tab, dashboard)}
                  >
                    <Icon size={13} strokeWidth={1.7} />
                    <span>{viewTitle(tab, dashboard)}</span>
                  </button>
                  {tab.name !== "dashboard" ? (
                    <button
                      type="button"
                      className="explorer-row-action"
                      onClick={() => onCloseTab(tab)}
                      aria-label={`Close ${viewTitle(tab, dashboard)}`}
                      title="Close editor"
                    >
                      <X size={11} />
                    </button>
                  ) : null}
                </div>
              );
            })
          )}
        </Section>

        <Section
          title="Workspace"
          action={<span className="explorer-meta">{projects.length}</span>}
        >
          {projects.length === 0 ? (
            <p className="explorer-empty">
              Open a workspace in VS Code with the Developaa extension enabled.
            </p>
          ) : (
            projects.map((project) => {
              const active = viewKey(view) === `project:${project.id}`;
              return (
                <button
                  key={project.id}
                  type="button"
                  className={`explorer-row-main explorer-project${
                    active ? " active" : ""
                  }`}
                  onClick={() =>
                    onSelectView({ name: "project", id: project.id })
                  }
                  title={shortPath(project.rootPath, 4)}
                >
                  <Folder size={13} strokeWidth={1.7} />
                  <span>{project.name}</span>
                  {project.analysis.errors > 0 ? (
                    <span className="explorer-count error">
                      {project.analysis.errors}
                    </span>
                  ) : project.analysis.warnings > 0 ? (
                    <span className="explorer-count warning">
                      {project.analysis.warnings}
                    </span>
                  ) : (
                    <span className="explorer-count healthy" title="Healthy">
                      ●
                    </span>
                  )}
                </button>
              );
            })
          )}
        </Section>

        <Section title="Problems">
          <div className="explorer-problems">
            <ProblemRow
              label="Errors"
              count={totals.errors}
              tone="error"
              onClick={() => onSelectView({ name: "diagnostics" })}
            />
            <ProblemRow
              label="Warnings"
              count={totals.warnings}
              tone="warning"
              onClick={() => onSelectView({ name: "diagnostics" })}
            />
            <ProblemRow
              label="Information"
              count={totals.information}
              tone="information"
              onClick={() => onSelectView({ name: "diagnostics" })}
            />
            <ProblemRow
              label="Hints"
              count={totals.hints}
              tone="hint"
              onClick={() => onSelectView({ name: "diagnostics" })}
            />
          </div>
        </Section>
      </div>

      <footer className="explorer-footer">
        <span className={`status-dot ${live ? "live" : "demo"}`} />
        <span>{live ? "Local core" : "Demo workspace"}</span>
        <span className="explorer-footer-end">
          <ShieldCheck size={11} /> local
        </span>
      </footer>
    </aside>
  );
}

function ProblemRow({
  label,
  count,
  tone,
  onClick,
}: {
  label: string;
  count: number;
  tone: "error" | "warning" | "information" | "hint";
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      className={`explorer-problem severity-${tone}`}
      onClick={onClick}
    >
      <span className="severity-dot" />
      <span>{label}</span>
      <span className="explorer-count">{count}</span>
    </button>
  );
}
