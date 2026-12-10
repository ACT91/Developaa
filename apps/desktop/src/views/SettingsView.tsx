import { Check, Copy, Download, LockKeyhole, Moon, Sun, X } from "lucide-react";
import { useState } from "react";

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

  const exportLogs = async () => {
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const path = await save({ title: "Export Developaa logs", defaultPath: "developaa.log", filters: [{ name: "Log file", extensions: ["log", "txt"] }] });
      if (!path) return;
      await api?.exportLogs(path.toString());
      setLogMessage("Latest local log exported.");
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
          <p className="min-w-0 flex-1 text-[10.5px] text-muted-foreground">Export the latest rotating Developaa application log to a location you choose. Logs remain local unless you share the exported file.</p>
          <button type="button" className="inline-flex h-7 shrink-0 items-center gap-1.5 rounded border border-line bg-raised px-2.5 text-[10.5px] hover:bg-overlay disabled:opacity-50" onClick={() => void exportLogs()} disabled={!api?.live}><Download size={13}/> Export logs</button>
        </div>
        {logMessage ? <p className="border-t border-line px-3 py-2 text-[10px] text-muted-foreground" role="status">{logMessage}</p> : null}
      </section>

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
