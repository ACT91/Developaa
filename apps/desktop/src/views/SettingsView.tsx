import {
  Check,
  Copy,
  Cpu,
  Database,
  Laptop,
  LockKeyhole,
  Plug,
  Server,
  ShieldCheck,
  X,
} from "lucide-react";
import { useState, type ReactNode } from "react";

import { PageHeader } from "../components/PageHeader";
import { relativeTime } from "../lib/format";
import { useDevelopaa } from "../state/DevelopaaProvider";

export function SettingsView() {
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
    <div className="page">
      <PageHeader
        eyebrow="Local configuration"
        title="Settings"
        description="Developaa runs entirely on this machine. This page shows what the desktop knows about the local core and which data the IDE connectors are allowed to share."
      />

      <div className="settings-grid">
        <section className="panel settings-card span-2">
          <div className="panel-head compact">
            <div>
              <span className="panel-kicker">Connection</span>
              <h2>Local core</h2>
            </div>
            <span className={`connection-badge ${api?.live ? "live" : "demo"}`}>
              <span className={`status-dot ${api?.live ? "live" : "demo"}`} />
              {api?.live ? "Live" : "Demo data"}
            </span>
          </div>

          <div className="info-rows">
            <InfoRow
              icon={<Server size={15} />}
              label="IPC endpoint"
              value={runtime?.endpoint ?? "Waiting for the local core"}
              copyLabel="endpoint"
              copied={copied}
              onCopy={copy}
            />
            <InfoRow
              icon={<Cpu size={15} />}
              label="Protocol / server"
              value={
                runtime
                  ? `v${runtime.protocolVersion} · developaa-core ${runtime.serverVersion}`
                  : "Not connected"
              }
            />
            <InfoRow
              icon={<Database size={15} />}
              label="Data directory"
              value={runtime?.dataDir ?? "Resolved by the local core"}
              copyLabel="data directory"
              copied={copied}
              onCopy={copy}
            />
            <InfoRow
              icon={<Plug size={15} />}
              label="IDE connectors"
              value={
                runtime
                  ? `${runtime.activeConnections ?? 0} active ${
                      runtime.activeConnections === 1 ? "connection" : "connections"
                    }`
                  : "None"
              }
            />
            <InfoRow
              icon={<Laptop size={15} />}
              label="Core started"
              value={runtime ? relativeTime(runtime.startedAt) : "—"}
            />
          </div>
        </section>

        <section className="panel settings-card">
          <div className="panel-head compact">
            <div>
              <span className="panel-kicker">Workspace</span>
              <h2>Current footprint</h2>
            </div>
          </div>
          <div className="footprint">
            <div>
              <strong>{dashboard?.totalProjects ?? 0}</strong>
              <span>projects tracked</span>
            </div>
            <div>
              <strong>{dashboard?.totalErrors ?? 0}</strong>
              <span>open errors</span>
            </div>
            <div>
              <strong>{dashboard?.averageHealth ?? 100}</strong>
              <span>average health</span>
            </div>
          </div>
          <p className="muted small">
            Projects remain registered while the desktop is open, even if the
            IDE closes. Disconnecting an IDE does not delete its project data.
          </p>
        </section>

        <section className="panel settings-card span-2">
          <div className="panel-head compact">
            <div>
              <span className="panel-kicker">Privacy</span>
              <h2>What crosses the boundary</h2>
            </div>
            <ShieldCheck size={17} className="panel-icon success-icon" />
          </div>

          <div className="privacy-grid">
            <div className="privacy-column allowed">
              <span className="privacy-heading">
                <Check size={14} />
                Collected locally
              </span>
              <ul>
                <li>Language diagnostics and rule codes</li>
                <li>Git branch, upstream, and change counts</li>
                <li>Changed file paths and project metadata</li>
                <li>Active file path and language identifier</li>
              </ul>
            </div>
            <div className="privacy-column blocked">
              <span className="privacy-heading">
                <X size={14} />
                Never collected by default
              </span>
              <ul>
                <li>Source file contents</li>
                <li>Terminal history and command output</li>
                <li>.env files, secrets, and credentials</li>
                <li>Anything uploaded to a cloud service</li>
              </ul>
            </div>
          </div>

          <div className="privacy-note-panel">
            <LockKeyhole size={16} />
            <p>
              The connector sends only the fields listed above to the local Rust
              core over an authenticated named pipe or Unix domain socket. The
              token lives in your user-scoped runtime file and never leaves this
              machine.
            </p>
          </div>
        </section>

        <section className="panel settings-card">
          <div className="panel-head compact">
            <div>
              <span className="panel-kicker">Architecture</span>
              <h2>Three moving parts</h2>
            </div>
          </div>
          <div className="architecture-list">
            <div>
              <span className="arch-index">01</span>
              <div>
                <strong>Desktop</strong>
                <span>React + Tauri. Presentation and local control.</span>
              </div>
            </div>
            <div>
              <span className="arch-index">02</span>
              <div>
                <strong>Core</strong>
                <span>Rust. IPC, analysis, storage, and permissions.</span>
              </div>
            </div>
            <div>
              <span className="arch-index">03</span>
              <div>
                <strong>Connectors</strong>
                <span>VS Code now; JetBrains and Neovim next.</span>
              </div>
            </div>
          </div>
        </section>

        <section className="panel settings-card">
          <div className="panel-head compact">
            <div>
              <span className="panel-kicker">About</span>
              <h2>Developaa 0.1.0</h2>
            </div>
          </div>
          <p className="muted small">
            The first vertical slice: IDE diagnostics arrive over local IPC, the
            Rust core analyzes and persists them, and this desktop renders the
            result in real time.
          </p>
          <div className="about-tags">
            <span>React 18</span>
            <span>Tauri 2</span>
            <span>Rust</span>
            <span>JSON-RPC 2.0</span>
          </div>
        </section>
      </div>
    </div>
  );
}

function InfoRow({
  icon,
  label,
  value,
  copyLabel,
  copied,
  onCopy,
}: {
  icon: ReactNode;
  label: string;
  value: string;
  copyLabel?: string;
  copied?: string | null;
  onCopy?: (label: string, value: string) => Promise<void>;
}) {
  return (
    <div className="info-row">
      <span className="info-icon">{icon}</span>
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
          {copied === copyLabel ? <Check size={13} /> : <Copy size={13} />}
        </button>
      ) : null}
    </div>
  );
}
