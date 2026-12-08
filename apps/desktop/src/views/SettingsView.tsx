import {
  Check,
  Copy,
  LockKeyhole,
  Moon,
  ShieldCheck,
  Sun,
  X,
} from "lucide-react";
import { useState } from "react";

import { relativeTime } from "../lib/format";
import type { Theme } from "../lib/theme";
import { useDevelopaa } from "../state/DevelopaaProvider";

interface SettingsViewProps {
  theme: Theme;
  onThemeChange: (theme: Theme) => void;
}

export function SettingsView({ theme, onThemeChange }: SettingsViewProps) {
  const { runtime, dashboard, api } = useDevelopaa();
  const [copied, setCopied] = useState<string | null>(null);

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
    <div className="page settings-page">
      <section className="settings-section">
        <header className="settings-head">
          <h2>Appearance</h2>
        </header>
        <div className="settings-rows">
          <div className="theme-setting-row">
            <div className="theme-setting-copy">
              <span className="theme-setting-label">Color theme</span>
              <span className="theme-setting-hint">
                Applies to the shell, tables, panels, and editor views.
              </span>
            </div>
            <div
              className="theme-options"
              role="group"
              aria-label="Color theme"
            >
              <button
                type="button"
                className={`theme-option${theme === "dark" ? " active" : ""}`}
                onClick={() => onThemeChange("dark")}
                aria-pressed={theme === "dark"}
              >
                <Moon size={13} />
                Dark
              </button>
              <button
                type="button"
                className={`theme-option${
                  theme === "light" ? " active" : ""
                }`}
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

      <section className="settings-section">
        <header className="settings-head">
          <h2>Local core</h2>
          <span className={`connection ${api?.live ? "live" : "demo"}`}>
            <span className={`status-dot ${api?.live ? "live" : "demo"}`} />
            {api?.live ? "Connected" : "Demo data"}
          </span>
        </header>
        <div className="settings-rows">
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

      <div className="settings-columns">
        <section className="settings-section">
          <header className="settings-head">
            <h2>Workspace</h2>
          </header>
          <div className="settings-rows">
            <SettingRow
              label="Projects tracked"
              value={dashboard?.totalProjects ?? 0}
            />
            <SettingRow
              label="Open errors"
              value={dashboard?.totalErrors ?? 0}
            />
            <SettingRow
              label="Warnings"
              value={dashboard?.totalWarnings ?? 0}
            />
            <SettingRow
              label="Average health"
              value={dashboard?.averageHealth ?? 100}
            />
          </div>
          <p className="settings-note">
            Projects remain registered while the core is running, even after the
            IDE closes. Disconnecting an IDE does not delete its project data.
          </p>
        </section>

        <section className="settings-section">
          <header className="settings-head">
            <h2>About</h2>
          </header>
          <div className="settings-rows">
            <SettingRow label="Version" value="0.1.0" />
            <SettingRow label="Stack" value="React 18 · Tauri 2 · Rust" mono />
            <SettingRow label="Transport" value="JSON-RPC 2.0" mono />
            <SettingRow label="Storage" value="Sled · local only" mono />
          </div>
        </section>
      </div>

      <section className="settings-section">
        <header className="settings-head">
          <h2>Privacy boundary</h2>
          <ShieldCheck size={14} className="settings-head-icon" />
        </header>
        <div className="privacy-columns">
          <div className="privacy-col allowed">
            <h3>
              <Check size={12} />
              Collected locally
            </h3>
            <ul>
              <li>Language diagnostics and rule codes</li>
              <li>Git branch, upstream, and change counts</li>
              <li>Changed file paths and project metadata</li>
              <li>Active file path and language identifier</li>
            </ul>
          </div>
          <div className="privacy-col blocked">
            <h3>
              <X size={12} />
              Never collected
            </h3>
            <ul>
              <li>Source file contents</li>
              <li>Terminal history and command output</li>
              <li>.env files, secrets, and credentials</li>
              <li>Anything uploaded to a cloud service</li>
            </ul>
          </div>
        </div>
        <div className="settings-note-box">
          <LockKeyhole size={14} />
          <p>
            The connector sends only the fields listed above to the local Rust
            core over an authenticated named pipe or Unix domain socket. The
            token lives in your user-scoped runtime file and never leaves this
            machine.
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
    <div className="info-row">
      <span className="info-label">{label}</span>
      <code className="info-value" title={value}>
        {value}
      </code>
      {copyLabel && onCopy ? (
        <button
          type="button"
          className="copy-button"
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
    <div className="info-row">
      <span className="info-label">{label}</span>
      <span className={mono ? "info-value mono" : "info-value plain"}>
        {value}
      </span>
    </div>
  );
}
