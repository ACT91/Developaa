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
import { useDevelopaa } from "../state/DevelopaaProvider";
import { Button } from "../components/ui/button";
import { Badge } from "../components/ui/badge";
import { Alert, AlertDescription } from "../components/ui/alert";
import { Separator } from "../components/ui/separator";

interface OnboardingViewProps {
  onNavigate: (view: View) => void;
  onDismiss: () => void;
}

const VSCODE_INSTALL_COMMAND =
  "code --install-extension developaa-vscode-0.1.0.vsix";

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
      {/* Hero */}
      <header className="onboarding-hero overflow-hidden rounded-lg border border-line bg-surface px-5 py-5">
        <Badge variant="info" className="normal-case tracking-normal text-[9.5px]">
          <LockKeyhole size={11} />
          Local-first developer preview
        </Badge>
        <h1 className="mt-3 text-[22px] font-semibold tracking-tight text-foreground">
          Welcome to Developaa
        </h1>
        <p className="mt-1.5 max-w-[680px] text-[12px] leading-relaxed text-muted-foreground">
          A workspace for the projects already on this machine. There is no account, no telemetry
          endpoint, and no sample project. The dashboard stays empty until you register a real folder.
        </p>
        <div className="mt-4 flex flex-wrap items-center gap-2">
          <Button
            onClick={() => void addFirstProject()}
            disabled={!api?.live || adding}
          >
            <FolderPlus size={13} />
            {adding ? "Opening folder picker…" : "Add your first project"}
            {!adding ? <ArrowRight size={12} /> : null}
          </Button>
          <Button
            variant="secondary"
            onClick={() => onNavigate({ name: "security" })}
          >
            Review the local boundary
          </Button>
          <span className="text-[10px] text-faint">
            {api?.live
              ? `${projects} ${projects === 1 ? "project" : "projects"} registered`
              : "Waiting for the local engine"}
          </span>
        </div>
        {error ? (
          <Alert variant="destructive" className="mt-2 py-2 text-[10.5px]">
            <AlertDescription className="text-[10.5px]">
              {error}
            </AlertDescription>
          </Alert>
        ) : null}
      </header>

      {/* Steps */}
      <div className="onboarding-steps grid grid-cols-3 gap-3 max-[900px]:grid-cols-1">
        <Step
          index="01"
          icon={LockKeyhole}
          title="Everything stays local"
          detail="Developaa reads manifests, Git state, diagnostics, and ports on this machine. It does not edit project files, and workspace data is not uploaded."
        >
          <p className="mt-2 text-[10px] leading-relaxed text-faint">
            Network requests happen only when you explicitly send one, and application logs stay in
            the local app-data directory.
          </p>
        </Step>

        <Step
          index="02"
          icon={FolderPlus}
          title="Register a real project"
          detail="Choose any local folder. Developaa reads it in place and keeps only workspace metadata, so nothing is copied into the app."
        >
          <Button
            variant="secondary"
            size="sm"
            className="mt-3"
            onClick={() => void addFirstProject()}
            disabled={!api?.live || adding}
          >
            <FolderPlus size={12} />
            Add project
          </Button>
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
            <Button
              variant="ghost"
              size="icon-sm"
              onClick={() => void copyCommand()}
              aria-label="Copy VS Code extension install command"
              title="Copy command"
            >
              {copied ? (
                <Check size={11} className="text-success" />
              ) : (
                <Copy size={11} />
              )}
            </Button>
          </div>
          <Button
            variant="link"
            size="sm"
            className="mt-2 h-auto p-0 text-[10px]"
            onClick={() => onNavigate({ name: "extensions" })}
          >
            Open connector setup
            <span className="contents">
              <ArrowRight size={11} />
            </span>
          </Button>
        </Step>
      </div>

      <Separator />

      {/* Footer */}
      <footer className="onboarding-footer flex flex-wrap items-center justify-between gap-3 rounded-lg border border-line bg-raised/40 px-4 py-3">
        <p className="text-[10.5px] leading-relaxed text-muted-foreground">
          Reopen this guide from the command palette with{" "}
          <span className="font-mono text-[10px]">Open Welcome Guide</span>.
        </p>
        <Button variant="secondary" size="sm" onClick={onDismiss}>
          Skip for now
        </Button>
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
      <p className="mt-1 text-[10.5px] leading-relaxed text-muted-foreground">{detail}</p>
      <div className="mt-auto">{children}</div>
    </section>
  );
}
