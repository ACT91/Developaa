import {
  ArrowRight,
  Check,
  Code2,
  Copy,
  FolderPlus,
  LockKeyhole,
  type LucideIcon,
} from "lucide-react";
import { useState, type ReactNode } from "react";

import type { View } from "../lib/types";
import { cn } from "../lib/utils";
import { useDevelopaa } from "../state/DevelopaaProvider";

const VSCODE_INSTALL_COMMAND =
  "code --install-extension developaa-vscode-0.1.0.vsix";

interface OnboardingViewProps {
  onNavigate: (view: View) => void;
  onDismiss: () => void;
}

const primaryButton =
  "inline-flex h-8 items-center gap-1.5 rounded bg-primary px-3 text-[11px] font-medium text-primary-foreground transition-opacity hover:opacity-90 disabled:opacity-50";
const secondaryButton =
  "inline-flex h-8 items-center gap-1.5 rounded border border-line bg-raised px-3 text-[11px] text-foreground transition-colors hover:bg-overlay disabled:opacity-50";

export function OnboardingView({ onNavigate, onDismiss }: OnboardingViewProps) {
  const { api, dashboard, addProject } = useDevelopaa();
  const [adding, setAdding] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const projects = dashboard?.totalProjects ?? 0;

  const addFirstProject = async () => {
    if (!api) {
      setError("The desktop runtime is not connected yet.");
      return;
    }
    setAdding(true);
    setError(null);
    try {
      const added = await addProject();
      if (added) {
        onDismiss();
        onNavigate({ name: "projects" });
      }
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setAdding(false);
    }
  };

  const copyCommand = async () => {
    try {
      await navigator.clipboard.writeText(VSCODE_INSTALL_COMMAND);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1_600);
    } catch {
      setCopied(false);
    }
  };

  return (
    <div className="onboarding-view mx-auto flex w-full max-w-[1040px] flex-col gap-3 px-[18px] pt-[14px] pb-[22px]">
      <header className="onboarding-hero overflow-hidden rounded-lg border border-line bg-surface px-5 py-5">
        <span className="inline-flex items-center gap-1.5 rounded-full border border-info/30 bg-info/10 px-2 py-0.5 text-[9.5px] font-medium tracking-[0.05em] text-info uppercase">
          <LockKeyhole size={11} />
          Local-first developer preview
        </span>
        <h1 className="mt-3 text-[22px] font-semibold tracking-tight text-foreground">
          Welcome to Developaa
        </h1>
        <p className="mt-1.5 max-w-[680px] text-[12px] leading-relaxed text-muted-foreground">
          A workspace for the projects already on this machine. There is no
          account, no telemetry endpoint, and no sample project. The dashboard
          stays empty until you register a real folder.
        </p>
        <div className="mt-4 flex flex-wrap items-center gap-2">
          <button
            type="button"
            className={primaryButton}
            onClick={() => void addFirstProject()}
            disabled={!api?.live || adding}
          >
            <FolderPlus size={13} />
            {adding ? "Opening folder picker…" : "Add your first project"}
            {!adding ? <ArrowRight size={12} /> : null}
          </button>
          <button
            type="button"
            className={secondaryButton}
            onClick={() => onNavigate({ name: "security" })}
          >
            Review the local boundary
          </button>
          <span className="text-[10px] text-faint">
            {api?.live
              ? `${projects} ${projects === 1 ? "project" : "projects"} registered`
              : "Waiting for the local engine"}
          </span>
        </div>
        {error ? (
          <p className="mt-2 text-[10.5px] text-destructive" role="alert">
            {error}
          </p>
        ) : null}
      </header>

      <div className="onboarding-steps grid grid-cols-3 gap-3 max-[900px]:grid-cols-1">
        <Step
          index="01"
          icon={LockKeyhole}
          title="Everything stays local"
          detail="Developaa reads manifests, Git state, diagnostics, and ports on this machine. It does not edit project files, and workspace data is not uploaded."
        >
          <p className="mt-2 text-[10px] leading-relaxed text-faint">
            Network requests happen only when you explicitly send one, and
            application logs stay in the local app-data directory.
          </p>
        </Step>

        <Step
          index="02"
          icon={FolderPlus}
          title="Register a real project"
          detail="Choose any local folder. Developaa reads it in place and keeps only workspace metadata, so nothing is copied into the app."
        >
          <button
            type="button"
            className={cn(secondaryButton, "mt-3")}
            onClick={() => void addFirstProject()}
            disabled={!api?.live || adding}
          >
            <FolderPlus size={12} />
            Add project
          </button>
        </Step>

        <Step
          index="03"
          icon={Code2}
          title="Connect your editor"
          detail="Optional. The first-party VS Code connector adds active-file and diagnostic context over an authenticated local connection."
        >
          <div className="mt-2.5 flex items-center gap-1 rounded border border-line bg-background p-1">
            <code className="min-w-0 flex-1 truncate px-1 font-mono text-[9.5px] text-muted-foreground">
              {VSCODE_INSTALL_COMMAND}
            </code>
            <button
              type="button"
              className="grid size-5 shrink-0 place-items-center rounded-sm text-faint hover:bg-raised hover:text-foreground"
              onClick={() => void copyCommand()}
              aria-label="Copy VS Code extension install command"
              title="Copy command"
            >
              {copied ? (
                <Check size={11} className="text-success" />
              ) : (
                <Copy size={11} />
              )}
            </button>
          </div>
          <button
            type="button"
            className="link-button mt-2 inline-flex items-center gap-0.5 text-[10px] font-medium text-info hover:underline"
            onClick={() => onNavigate({ name: "extensions" })}
          >
            Open connector setup
            <ArrowRight size={11} />
          </button>
        </Step>
      </div>

      <footer className="onboarding-footer flex flex-wrap items-center justify-between gap-3 rounded-lg border border-line bg-raised/40 px-4 py-3">
        <p className="text-[10.5px] leading-relaxed text-muted-foreground">
          Reopen this guide from the command palette with{" "}
          <span className="font-mono text-[10px]">Open Welcome Guide</span>.
        </p>
        <button type="button" className={secondaryButton} onClick={onDismiss}>
          Skip for now
        </button>
      </footer>
    </div>
  );
}

function Step({
  index,
  icon: Icon,
  title,
  detail,
  children,
}: {
  index: string;
  icon: LucideIcon;
  title: string;
  detail: string;
  children: ReactNode;
}) {
  return (
    <section className="onboarding-step flex min-w-0 flex-col rounded-lg border border-line bg-surface p-4">
      <div className="flex items-center justify-between gap-2">
        <span className="grid size-7 place-items-center rounded-md border border-line bg-raised text-info">
          <Icon size={14} />
        </span>
        <span className="font-mono text-[9.5px] text-faint">{index}</span>
      </div>
      <h2 className="mt-3 text-[12px] font-medium text-foreground">{title}</h2>
      <p className="mt-1 text-[10.5px] leading-relaxed text-muted-foreground">
        {detail}
      </p>
      <div className="mt-auto">{children}</div>
    </section>
  );
}
