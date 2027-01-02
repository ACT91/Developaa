import {
  AlertTriangle,
  CheckCircle2,
  FolderOpen,
  PackageOpen,
  RefreshCw,
} from "lucide-react";

import { installActionLabel, liveConnectionLabels } from "../lib/connector";
import type { ConnectorSetupController } from "../state/useConnectorSetup";
import { Alert, AlertDescription } from "./ui/alert";
import { Button } from "./ui/button";
import { Spinner } from "./ui/spinner";

interface ConnectorSetupProps {
  controller: ConnectorSetupController;
  compact?: boolean;
}

export function ConnectorSetup({
  controller,
  compact = false,
}: ConnectorSetupProps) {
  const {
    status,
    loading,
    installing,
    opening,
    statusError,
    actionError,
    notice,
    refresh,
    install,
    openLocation,
  } = controller;

  if (!status) {
    if (loading) {
      return (
        <div
          className="flex items-center gap-2 text-[10.5px] text-muted-foreground"
          role="status"
          aria-live="polite"
        >
          <Spinner className="size-3" aria-hidden="true" />
          Checking installed editor CLIs...
        </div>
      );
    }
    return (
      <div className="flex flex-col items-start gap-2">
        <p className="text-[10.5px] leading-relaxed text-muted-foreground">
          {statusError ?? "Connector status is unavailable."}
        </p>
        {statusError ? (
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => void refresh()}
            disabled={loading}
          >
            <RefreshCw size={11} aria-hidden="true" />
            Retry
          </Button>
        ) : null}
      </div>
    );
  }

  const { bundled, editors, liveConnections } = status;
  const showPackageActions = bundled.available && (!compact || editors.length === 0);
  const actionsBusy = installing !== null || opening;

  return (
    <div className="min-w-0">
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="text-[11px] font-medium">
              {bundled.available && bundled.version
                ? `Bundled VS Code extension v${bundled.version}`
                : "No bundled VS Code extension package"}
            </span>
            <span
              className={
                bundled.available
                  ? "rounded-[3px] border border-success/30 bg-success/5 px-1.5 py-px text-[9px] text-success"
                  : "rounded-[3px] border border-warning/30 bg-warning/10 px-1.5 py-px text-[9px] text-warning"
              }
            >
              {bundled.available ? "Packaged" : "Missing"}
            </span>
          </div>
          {bundled.available && bundled.path ? (
            compact && editors.length > 0 ? null : (
              <div className="mt-0.5 break-all font-mono text-[9px] text-faint">
                {bundled.path}
              </div>
            )
          ) : (
            <p className="mt-0.5 max-w-[640px] text-[9.5px] leading-relaxed text-muted-foreground">
              This build has no generated extension package. Generate it with{" "}
              <code className="font-mono">node scripts/package-vscode-extension.mjs</code>{" "}
              before packaging the desktop app.
            </p>
          )}
        </div>
        <div className="flex shrink-0 flex-wrap gap-1.5">
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => void refresh()}
            disabled={loading || installing !== null}
          >
            {loading ? (
              <Spinner className="size-3" aria-hidden="true" />
            ) : (
              <RefreshCw size={11} aria-hidden="true" />
            )}
            {loading ? "Refreshing" : "Refresh"}
          </Button>
        </div>
      </div>

      {showPackageActions ? (
        <div className="mt-2 flex flex-wrap gap-1.5">
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => void openLocation("package")}
            disabled={actionsBusy}
          >
            <PackageOpen size={11} aria-hidden="true" />
            {opening ? "Opening..." : "Show bundled package"}
          </Button>
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => void openLocation("folder")}
            disabled={actionsBusy}
          >
            <FolderOpen size={11} aria-hidden="true" />
            Open package folder
          </Button>
        </div>
      ) : null}

      {statusError ? (
        <Alert
          variant="destructive"
          className="mt-2 grid-cols-[0_1fr] rounded border px-2 py-1.5 text-[10px]"
        >
          <AlertDescription className="text-[10px]">
            {statusError}
          </AlertDescription>
        </Alert>
      ) : null}
      {actionError ? (
        <Alert
          variant="destructive"
          className="mt-2 grid-cols-[0_1fr] rounded border px-2 py-1.5 text-[10px]"
        >
          <AlertDescription className="text-[10px]">
            {actionError}
          </AlertDescription>
        </Alert>
      ) : null}
      {notice ? (
        <div
          className="mt-2 flex items-start gap-1.5 rounded border border-success/30 bg-success/5 px-2 py-1.5 text-[10px] leading-relaxed text-success"
          role="status"
          aria-live="polite"
        >
          <CheckCircle2 size={12} aria-hidden="true" className="mt-0.5 shrink-0" />
          <span>{notice}</span>
        </div>
      ) : null}

      {liveConnections.length > 0 ? (
        <div className="mt-2 rounded border border-success/30 bg-success/5 px-2 py-1.5 text-[10px] leading-relaxed text-success">
          <span className="font-medium">Connected now:</span>{" "}
          {liveConnectionLabels(status).join(", ")}
        </div>
      ) : null}

      {editors.length === 0 ? (
        <div className="mt-2.5 rounded border border-warning/30 bg-warning/5 px-2.5 py-2">
          <div className="flex items-center gap-1.5 text-[10.5px] font-medium text-warning">
            <AlertTriangle size={12} aria-hidden="true" />
            No supported VS Code-family editor CLI was detected
          </div>
          <p className="mt-1 text-[10px] leading-relaxed text-muted-foreground">
            Checked{" "}
            <code className="font-mono">code</code>,{" "}
            <code className="font-mono">code-insiders</code>,{" "}
            <code className="font-mono">cursor</code>,{" "}
            <code className="font-mono">codium</code>,{" "}
            <code className="font-mono">windsurf</code>, and{" "}
            <code className="font-mono">code-oss</code> on PATH and in standard
            install locations. Install VS Code or a compatible editor, then
            Refresh.
          </p>
          {bundled.available && bundled.path ? (
            <p className="mt-1 text-[10px] leading-relaxed text-muted-foreground">
              Manual install: in your editor open Extensions, choose
              &ldquo;Install from VSIX...&rdquo;, and select{" "}
              <code className="break-all font-mono text-[9.5px] text-foreground">
                {bundled.path}
              </code>
              .
            </p>
          ) : null}
        </div>
      ) : (
        <ul className="mt-2.5 divide-y divide-line overflow-hidden rounded border border-line bg-background">
          {editors.map((editor) => {
            const isInstalling = installing === editor.id;
            const disabled =
              !bundled.available || installing !== null || opening;
            return (
              <li
                key={editor.id}
                className="flex flex-wrap items-center gap-2 px-2.5 py-2"
              >
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span className="text-[10.5px] font-medium">
                      {editor.name}
                    </span>
                    {editor.installed ? (
                      <span className="inline-flex items-center gap-1 rounded-[3px] border border-success/30 bg-success/5 px-1.5 py-px text-[9px] text-success">
                        <CheckCircle2 size={9} aria-hidden="true" />
                        Installed
                        {editor.installedVersion
                          ? ` v${editor.installedVersion}`
                          : ""}
                      </span>
                    ) : (
                      <span className="rounded-[3px] border border-line bg-raised px-1.5 py-px text-[9px] text-muted-foreground">
                        Not installed
                      </span>
                    )}
                  </div>
                  <div className="mt-0.5 break-all font-mono text-[9px] text-faint">
                    {editor.cli}
                  </div>
                  {editor.probeError ? (
                    <div className="mt-1 text-[9.5px] leading-relaxed text-warning">
                      Could not read installed extensions: {editor.probeError}
                    </div>
                  ) : null}
                </div>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={() => void install(editor.id)}
                  disabled={disabled}
                  title={
                    !bundled.available
                      ? "The bundled extension package is missing"
                      : undefined
                  }
                >
                  {isInstalling ? (
                    <Spinner className="size-3" aria-hidden="true" />
                  ) : null}
                  {isInstalling
                    ? "Installing..."
                    : installActionLabel(editor, bundled.version)}
                </Button>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
