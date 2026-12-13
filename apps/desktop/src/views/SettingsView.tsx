import { Check, Copy, Download, LockKeyhole, Moon, Sun, X } from "lucide-react";
import { useState } from "react";

import type { LogExportPreview } from "../lib/api";
import { relativeTime } from "../lib/format";
import type { Theme } from "../lib/theme";
import { cn } from "../lib/utils";
import { useDevelopaa } from "../state/DevelopaaProvider";

interface SettingsViewProps {
  theme: Theme;
  onThemeChange: (theme: Theme) => void;
}

const section =
  "settings-section overflow-hidden rounded-lg border border-line bg-surface";
const sectionHead =
  "settings-head flex min-h-8 items-center justify-between gap-3 border-b border-line bg-raised/60 px-3";
const sectionTitle =
  "text-[10px] font-semibold tracking-[0.06em] text-muted-foreground uppercase";

export function SettingsView({ theme, onThemeChange }: SettingsViewProps) {
  const { runtime, dashboard, api } = useDevelopaa();
  const [copied, setCopied] = useState<string | null>(null);
  const [logMessage, setLogMessage] = useState<string | null>(null);
  const [logPreview, setLogPreview] = useState<LogExportPreview | null>(null);
  const [logPreviewBusy, setLogPreviewBusy] = useState(false);

  const previewLogs = async () => {
    if (!api) return;
    setLogPreviewBusy(true);
    try {
      setLogPreview(await api.previewLogs());
      setLogMessage(null);
    } catch (caught) {
      setLogMessage(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setLogPreviewBusy(false);
    }
  };

  const discardLogPreview = async () => {
    const preview = logPreview;
    setLogPreview(null);
    if (preview) {
      await api?.discardLogExportPreview(preview.snapshotId).catch(() => {});
    }
  };

  const exportLogs = async () => {
    if (!api || !logPreview) return;
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const path = await save({ title: "Save reviewed Developaa log", defaultPath: "developaa-diagnostics.log", filters: [{ name: "Log file", extensions: ["log", "txt"] }] });
      if (!path) return;
      await api.exportLogs(path.toString(), logPreview.snapshotId);
      setLogPreview(null);
      setLogMessage("Reviewed, sanitized log saved locally.");
    } catch (caught) {
      setLogMessage(caught instanceof Error ? caught.message : String(caught));
    }
  };

  const copy = async (label: string, value: string) => {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(label);
      window.setTimeout(() => setCopied(null), 1_600);
    } catch {
      setCopied(null);
    }
  };

  return (
    <div className="page settings-page mx-auto flex w-full max-w-[1180px] flex-col gap-3 px-[18px] pt-[14px] pb-[22px]">
      <section className={section}>
        <header className={sectionHead}>
          <h2 className={sectionTitle}>Appearance</h2>
        </header>
        <div className="settings-rows flex flex-col">
          <div className="theme-setting-row flex min-h-[52px] items-center gap-4 px-3 py-2">
            <div className="theme-setting-copy min-w-0 flex-1">
              <span className="theme-setting-label text-[11px] text-foreground">
                Color theme
              </span>
              <span className="mt-0.5 block text-[10px] text-faint">
                Stored on this machine and applied before the first paint.
              </span>
            </div>
            <div
              className="theme-options inline-flex items-center gap-1 rounded-md border border-line bg-raised p-0.5"
              role="group"
              aria-label="Color theme"
            >
              <button
                type="button"
                className={cn(
                  "theme-option inline-flex h-6 items-center gap-1.5 rounded-[4px] px-2.5 text-[11px] text-muted-foreground transition-colors hover:text-foreground",
                  theme === "dark" && "active bg-surface text-foreground shadow-sm"
                )}
                onClick={() => onThemeChange("dark")}
                aria-pressed={theme === "dark"}
              >
                <Moon size={13} />
                Dark
              </button>
              <button
                type="button"
                className={cn(
                  "theme-option inline-flex h-6 items-center gap-1.5 rounded-[4px] px-2.5 text-[11px] text-muted-foreground transition-colors hover:text-foreground",
                  theme === "light" && "active bg-surface text-foreground shadow-sm"
                )}
                onClick={() => onThemeChange("light")}
                aria-pressed={theme === "light"}
              >
                <Sun size={13} />
                Light
              </button>
            </div>
          </div>
        </div>
      </section>

      <div className="settings-columns grid grid-cols-2 gap-3 max-[900px]:grid-cols-1">
        <section className={section}>
          <header className={sectionHead}>
            <h2 className={sectionTitle}>Local core</h2>
            <span
              className={cn(
                "connection inline-flex items-center gap-1.5 text-[10px]",
                api?.live ? "live text-success" : "text-warning"
              )}
            >
              <span
                className={cn(
                  "status-dot size-1.5 rounded-full",
                  api?.live ? "live bg-success" : "bg-warning"
                )}
              />
              {api?.live ? "Connected" : "Desktop runtime required"}
            </span>
          </header>
          <div className="settings-rows flex flex-col">
            <InfoRow
              label="IPC endpoint"
              value={runtime?.endpoint ?? "Waiting for the local core"}
              copyLabel="endpoint"
              copied={copied}
              onCopy={copy}
            />
            <InfoRow
              label="Protocol"
              value={
                runtime
                  ? `${runtime.protocolVersion} · core ${runtime.serverVersion}`
                  : "Not connected"
              }
            />
            <InfoRow
              label="Data directory"
              value={runtime?.dataDir ?? "Resolved by the local core"}
              copyLabel="data directory"
              copied={copied}
              onCopy={copy}
            />
            <InfoRow
              label="IDE connectors"
              value={
                runtime
                  ? `${runtime.activeConnections ?? 0} active ${
                      runtime.activeConnections === 1
                        ? "connection"
                        : "connections"
                    }`
                  : "None"
              }
            />
            <InfoRow
              label="Core started"
              value={runtime ? relativeTime(runtime.startedAt) : "—"}
            />
          </div>
        </section>

        <section className={section}>
          <header className={sectionHead}>
            <h2 className={sectionTitle}>About</h2>
          </header>
          <div className="settings-rows flex flex-col">
            <SettingRow label="Version" value="0.1.0" />
            <SettingRow
              label="Projects tracked"
              value={dashboard?.totalProjects ?? 0}
            />
            <SettingRow
              label="Stack"
              value="React 19 · Tailwind 4 · Tauri 2 · Rust"
              mono
            />
            <SettingRow label="Transport" value="JSON-RPC 2.0" mono />
            <SettingRow label="Storage" value="Sled · local only" mono />
            <SettingRow
              label="Source preview"
              value="Monaco · read-only · on demand"
              mono
            />
          </div>
        </section>
      </div>

      <section className={section}>
        <header className={sectionHead}><h2 className={sectionTitle}>Diagnostics support</h2></header>
        <div className="flex min-h-14 items-center gap-3 px-3 py-2">
          <p className="min-w-0 flex-1 text-[10.5px] text-muted-foreground">Review a sanitized preview of the latest application log before saving it. Nothing is uploaded.</p>
          <button type="button" className="inline-flex h-7 shrink-0 items-center gap-1.5 rounded border border-line bg-raised px-2.5 text-[10.5px] hover:bg-overlay disabled:opacity-50" onClick={() => void previewLogs()} disabled={!api?.live || logPreviewBusy}><Download size={13}/> {logPreviewBusy ? "Preparing…" : "Review logs"}</button>
        </div>
        {logMessage ? <p className="border-t border-line px-3 py-2 text-[10px] text-muted-foreground" role="status">{logMessage}</p> : null}
      </section>

      {logPreview ? (
        <div
          className="log-preview-overlay fixed inset-0 z-[100] flex items-center justify-center bg-black/50 p-4"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget) void discardLogPreview();
          }}
          onKeyDown={(event) => {
            if (event.key === "Escape") void discardLogPreview();
          }}
        >
          <section
            role="dialog"
            aria-modal="true"
            aria-labelledby="log-preview-title"
            className="log-preview flex max-h-[min(760px,90vh)] w-full max-w-[860px] flex-col overflow-hidden rounded-lg border border-line-strong bg-surface shadow-2xl"
            onMouseDown={(event) => event.stopPropagation()}
          >
            <header className="flex items-center gap-3 border-b border-line px-4 py-3">
              <div className="min-w-0 flex-1">
                <h2 id="log-preview-title" className="text-[12px] font-semibold text-foreground">Review log export</h2>
                <p className="mt-1 truncate font-mono text-[10px] text-muted-foreground">{logPreview.fileName}</p>
              </div>
              <button type="button" className="rounded p-1 text-muted-foreground hover:bg-overlay hover:text-foreground" aria-label="Close log preview" onClick={() => void discardLogPreview()} autoFocus><X size={14}/></button>
            </header>
            <div className="flex flex-wrap gap-x-4 gap-y-1 border-b border-line bg-raised/40 px-4 py-2 text-[10px] text-muted-foreground">
              <span>Source {(logPreview.sourceSizeBytes / 1024).toFixed(1)} KB</span>
              <span>Export {(logPreview.includedSizeBytes / 1024).toFixed(1)} KB</span>
              <span>{logPreview.includedLines} lines included</span>
              {logPreview.omittedLines > 0 ? <span>{logPreview.omittedLines} lines omitted</span> : null}
              <span>Modified {new Date(logPreview.modifiedAtUnixSeconds * 1000).toLocaleString()}</span>
            </div>
            <div className="min-h-0 flex-1 overflow-auto px-4 py-3">
              <pre className="log-preview-content whitespace-pre-wrap break-words font-mono text-[10px] leading-relaxed text-muted-foreground">{logPreview.content || "The latest log has no exportable lines."}</pre>
            </div>
            <div className="border-t border-line bg-raised/30 px-4 py-3">
              <p className="text-[10px] leading-relaxed text-muted-foreground">
                This exact preview is the file that will be saved. Credential-like values are redacted ({logPreview.redactedValues} value(s)). Only recent application log lines are included; source files, API bodies, database results, and uploads are excluded.
              </p>
              {logMessage ? <p className="mt-2 text-[10px] text-destructive" role="status">{logMessage}</p> : null}
              <div className="mt-3 flex justify-end gap-2">
                <button type="button" className="log-preview-cancel h-7 rounded border border-line px-3 text-[10px] text-muted-foreground hover:bg-overlay" onClick={() => void discardLogPreview()}>Cancel</button>
                <button type="button" className="log-preview-save inline-flex h-7 items-center gap-1.5 rounded bg-primary px-3 text-[10px] font-medium text-primary-foreground hover:opacity-90" onClick={() => void exportLogs()}><Download size={12}/> Save this preview</button>
              </div>
            </div>
          </section>
        </div>
      ) : null}

      <section className={section}>
        <header className={sectionHead}>
          <h2 className={sectionTitle}>Privacy boundary</h2>
        </header>
        <div className="privacy-columns grid grid-cols-2 gap-px bg-line max-[800px]:grid-cols-1">
          <div className="privacy-col allowed bg-surface p-3">
            <h3 className="mb-2 flex items-center gap-1.5 text-[10px] font-semibold tracking-wide text-success uppercase">
              <Check size={12} />
              Used locally
            </h3>
            <ul className="flex list-none flex-col gap-1.5 text-[10.5px] leading-relaxed text-muted-foreground">
              <li>Language diagnostics and rule codes</li>
              <li>Git branch, upstream, and change counts</li>
              <li>Changed file paths and project metadata</li>
              <li>Active file path and language identifier</li>
              <li>
                Source files you explicitly preview, read on demand and never
                stored
              </li>
            </ul>
          </div>
          <div className="privacy-col blocked bg-surface p-3">
            <h3 className="mb-2 flex items-center gap-1.5 text-[10px] font-semibold tracking-wide text-destructive uppercase">
              <X size={12} />
              Never leaves this machine
            </h3>
            <ul className="flex list-none flex-col gap-1.5 text-[10.5px] leading-relaxed text-muted-foreground">
              <li>Any source content or diff</li>
              <li>Terminal history and command output</li>
              <li>.env, keys, credentials, and dependency directories</li>
              <li>Clipboard, keystrokes, browser history, or telemetry</li>
              <li>Anything sent to a cloud service or third party</li>
            </ul>
          </div>
        </div>
        <div className="settings-note-box flex items-start gap-2 border-t border-line bg-raised/40 px-3 py-2.5 text-[10px] leading-relaxed text-faint">
          <LockKeyhole size={14} className="mt-px shrink-0 text-success" />
          <p>
            The connector sends metadata to the local Rust core over an
            authenticated named pipe or Unix domain socket. Source previews are
            read directly from a registered project root, only for the file you
            select, and are refused for sensitive paths, dependency/build
            directories, symlinks outside the project, binaries, and files over
            1 MB. Nothing is uploaded or persisted.
          </p>
        </div>
      </section>
    </div>
  );
}

function InfoRow({
  label,
  value,
  copyLabel,
  copied,
  onCopy,
}: {
  label: string;
  value: string;
  copyLabel?: string;
  copied?: string | null;
  onCopy?: (label: string, value: string) => Promise<void>;
}) {
  return (
    <div className="info-row flex min-h-8 items-center gap-3 border-b border-line/70 px-3 py-1.5 last:border-b-0">
      <span className="info-label w-[104px] shrink-0 text-[10px] text-faint">
        {label}
      </span>
      <code
        className="info-value min-w-0 flex-1 truncate font-mono text-[10.5px] text-foreground"
        title={value}
      >
        {value}
      </code>
      {copyLabel && onCopy ? (
        <button
          type="button"
          className="copy-button grid size-5 shrink-0 place-items-center rounded-[3px] text-faint hover:bg-raised hover:text-foreground"
          onClick={() => void onCopy(copyLabel, value)}
          aria-label={`Copy ${label}`}
          title={`Copy ${label}`}
        >
          {copied === copyLabel ? <Check size={12} /> : <Copy size={12} />}
        </button>
      ) : null}
    </div>
  );
}

function SettingRow({
  label,
  value,
  mono = false,
}: {
  label: string;
  value: string | number;
  mono?: boolean;
}) {
  return (
    <div className="info-row flex min-h-8 items-center gap-3 border-b border-line/70 px-3 py-1.5 last:border-b-0">
      <span className="info-label w-[104px] shrink-0 text-[10px] text-faint">
        {label}
      </span>
      <span
        className={cn(
          "info-value min-w-0 flex-1 truncate text-[10.5px]",
          mono ? "mono font-mono" : "plain"
        )}
      >
        {value}
      </span>
    </div>
  );
}
