import { Check, Copy } from "lucide-react";
import { useState } from "react";

import { copyTextToClipboard } from "../lib/editor";
import { requirementLabel, requirementTone } from "../lib/environment";
import type { EnvironmentRequirement } from "../lib/types";
import { cn } from "../lib/utils";
import { LoadingState } from "./LoadingState";
import { Panel } from "./Panel";
import { Alert, AlertDescription } from "./ui/alert";
import { Button } from "./ui/button";

const SUPPORTED_SOURCES =
  "package.json engines, packageManager, .nvmrc, .node-version, Cargo.toml rust-version, rust-toolchain.toml, pyproject.toml, go.mod, or .tool-versions";

interface RequirementsPanelProps {
  requirements: EnvironmentRequirement[];
  loading?: boolean;
  error?: string | null;
  onRetry?: () => void;
}

export function RequirementsPanel({
  requirements,
  loading = false,
  error = null,
  onRetry,
}: RequirementsPanelProps) {
  const [copied, setCopied] = useState<string | null>(null);
  const met = requirements.filter(
    (requirement) => requirement.status === "satisfied"
  ).length;

  const copyHint = async (key: string, text: string) => {
    const ok = await copyTextToClipboard(text);
    if (!ok) {
      setCopied(null);
      return;
    }
    setCopied(key);
    window.setTimeout(() => {
      setCopied((current) => (current === key ? null : current));
    }, 1_600);
  };

  return (
    <Panel
      title="Runtime requirements"
      meta={
        requirements.length === 0
          ? "None declared"
          : `${met}/${requirements.length} met`
      }
      flush
    >
      <span className="sr-only" role="status" aria-live="polite">
        {copied ? "Copied install guidance" : ""}
      </span>
      {error && requirements.length === 0 ? (
        <div className="flex flex-wrap items-start gap-3 p-3">
          <Alert variant="destructive" className="min-w-0 flex-1">
            <AlertDescription>{error}</AlertDescription>
          </Alert>
          {onRetry ? (
            <Button variant="outline" size="sm" onClick={onRetry}>
              Retry
            </Button>
          ) : null}
        </div>
      ) : loading && requirements.length === 0 ? (
        <LoadingState label="Checking runtime requirements…" />
      ) : requirements.length === 0 ? (
        <p className="px-4 py-5 text-[11px] leading-relaxed text-faint">
          No version requirements were found in {SUPPORTED_SOURCES}.
        </p>
      ) : (
        <ul className="divide-y divide-line">
          {requirements.map((requirement) => {
            const key = `${requirement.tool}:${requirement.expected}:${requirement.source}`;
            const actionable =
              requirement.status === "missing" ||
              requirement.status === "mismatch";
            return (
              <li key={key} className="px-4 py-2.5">
                <div className="flex flex-wrap items-center gap-2">
                  <strong className="text-[11.5px] font-medium">
                    {requirement.tool}
                  </strong>
                  <span
                    className={cn(
                      "inline-flex items-center rounded-[3px] border px-1.5 py-0.5 text-[9px] font-medium",
                      requirementTone(requirement.status)
                    )}
                  >
                    {requirementLabel(requirement.status)}
                  </span>
                  <span className="ml-auto font-mono text-[10px] text-muted-foreground">
                    expected {requirement.expected}
                  </span>
                </div>
                <div className="mt-1 flex flex-wrap items-baseline gap-x-2 gap-y-0.5 text-[10px] text-faint">
                  <span>
                    {requirement.actual
                      ? `found ${requirement.actual}`
                      : "not found on PATH"}
                  </span>
                  <span aria-hidden="true">·</span>
                  <code className="font-mono">{requirement.source}</code>
                </div>
                {actionable ? (
                  <p className="mt-1.5 flex items-start gap-1.5 text-[10px] leading-relaxed text-warning">
                    Checked only executables on PATH. Shell version-manager
                    overrides are not activated by this probe.
                  </p>
                ) : null}
                {requirement.guidance ? (
                  <p className="mt-1 text-[10px] leading-relaxed text-muted-foreground">
                    {requirement.guidance}
                  </p>
                ) : null}
                {requirement.installHint ? (
                  <div className="mt-1.5 flex items-center gap-1.5 rounded-[4px] border border-line bg-raised/40 px-2 py-1">
                    <code className="min-w-0 flex-1 font-mono text-[10px] leading-relaxed text-foreground">
                      {requirement.installHint}
                    </code>
                    <Button
                      variant="ghost"
                      size="sm"
                      className="h-5 shrink-0 gap-1 px-1.5 text-[9.5px] text-muted-foreground"
                      onClick={() =>
                        void copyHint(key, requirement.installHint)
                      }
                      aria-label={`Copy install guidance for ${requirement.tool}`}
                    >
                      {copied === key ? (
                        <Check aria-hidden="true" size={10} />
                      ) : (
                        <Copy aria-hidden="true" size={10} />
                      )}
                      {copied === key ? "Copied" : "Copy"}
                    </Button>
                  </div>
                ) : null}
                {requirement.versionManager && actionable ? (
                  <p className="mt-1 text-[9.5px] text-faint">
                    Version managers: {requirement.versionManager}
                  </p>
                ) : null}
              </li>
            );
          })}
        </ul>
      )}
      <p className="border-t border-line px-4 py-2 text-[10px] leading-relaxed text-faint">
        Local probes read tool versions from executables on PATH; shell or
        version-manager overrides are not activated. Developaa does not install,
        upgrade, or switch tools.
      </p>
    </Panel>
  );
}
