import {
  Boxes,
  Braces,
  Cable,
  CheckCircle2,
  Database,
  FolderTree,
  GitBranch,
  Globe,
  Layers,
  LockKeyhole,
  PackageOpen,
  Play,
  Puzzle,
  RefreshCw,
  ShieldCheck,
  Terminal,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useState } from "react";

import { ConnectorSetup } from "../components/ConnectorSetup";
import { useConfirmDialog } from "../components/ConfirmDialogProvider";
import { ErrorState } from "../components/ErrorState";
import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { StatStrip } from "../components/StatStrip";
import { Alert, AlertDescription } from "../components/ui/alert";
import { Button } from "../components/ui/button";
import { Checkbox } from "../components/ui/checkbox";
import { Label } from "../components/ui/label";
import { Spinner } from "../components/ui/spinner";
import {
  connectorHeadline,
  coverageEditorLabel,
  coverageExtensionVersion,
  coverageNeedsReconnect,
  installedConnectorCount,
} from "../lib/connector";
import { coverageLabel } from "../lib/coverage";
import { relativeTime } from "../lib/format";
import type {
  DiagnosticCoverageState,
  InstalledPlugin,
  PluginAuditEvent,
  PluginPackagePreview,
  ProjectSummary,
  PublisherTrustState,
  PublisherTrustStatus,
  PublisherTrustSummary,
  View,
} from "../lib/types";
import { cn } from "../lib/utils";
import { useDevelopaa } from "../state/DevelopaaProvider";
import { useConnectorSetup } from "../state/useConnectorSetup";

interface ExtensionsViewProps {
  query: string;
  onNavigate: (view: View) => void;
  onOpenProject: (id: string) => void;
}

interface Capability {
  id: string;
  name: string;
  summary: string;
  icon: LucideIcon;
  action: View;
  actionLabel: string;
  keywords: string;
}

const CAPABILITIES: Capability[] = [
  {
    id: "project-intelligence",
    name: "Project intelligence",
    summary:
      "Cross-project diagnostics, git state, editor activity, health, and priority triage.",
    icon: Layers,
    action: { name: "dashboard" },
    actionLabel: "Open overview",
    keywords: "dashboard diagnostics health priority",
  },
  {
    id: "environment",
    name: "Environment inspection",
    summary:
      "Installed toolchains, package managers, manifests, and discovered runnable tasks per workspace.",
    icon: Boxes,
    action: { name: "environment" },
    actionLabel: "Inspect environment",
    keywords: "runtime toolchain node python rust docker manifest",
  },
  {
    id: "services",
    name: "Service management",
    summary:
      "Run discovered project tasks through the project's package manager or native manifest adapters, track managed processes, and read local stdout and stderr.",
    icon: Play,
    action: { name: "services" },
    actionLabel: "Open services",
    keywords: "process logs script run stdout stderr",
  },
  {
    id: "api",
    name: "API inspector",
    summary:
      "Send HTTP requests with headers and bodies, then inspect status, headers, body, and timing.",
    icon: Globe,
    action: { name: "api" },
    actionLabel: "Open API inspector",
    keywords: "http request response postman rest",
  },
  {
    id: "database",
    name: "Database inspector",
    summary:
      "Browse PostgreSQL, MySQL, and SQLite schema metadata and run read-only SELECT, WITH, and EXPLAIN statements with bounds.",
    icon: Database,
    action: { name: "database" },
    actionLabel: "Open database inspector",
    keywords: "sql postgresql mysql sqlite schema query",
  },
  {
    id: "security",
    name: "Security inspection",
    summary:
      "Scan local files with built-in rules and installed security extensions.",
    icon: ShieldCheck,
    action: { name: "security" },
    actionLabel: "Open security",
    keywords: "secret credential tls xss injection extension scan",
  },
  {
    id: "git",
    name: "Git workspace state",
    summary:
      "Branch, upstream, ahead/behind, staged, modified, deleted, renamed, and untracked paths.",
    icon: GitBranch,
    action: { name: "git" },
    actionLabel: "Open git activity",
    keywords: "repository branch changes diff",
  },
  {
    id: "source",
    name: "Local source preview",
    summary:
      "Open one source file on demand from a registered project root in a read-only viewer.",
    icon: Braces,
    action: { name: "projects" },
    actionLabel: "Choose a project",
    keywords: "monaco read source file viewer",
  },
];

const PLATFORM_KINDS = [
  {
    name: "Integrations",
    icon: Cable,
    description:
      "Connect Docker, GitHub, PostgreSQL, Redis, Kubernetes, and other external tools.",
  },
  {
    name: "Development extensions",
    icon: Braces,
    description:
      "Add language and framework intelligence for Laravel, Flutter, Django, Rust, .NET, and others.",
  },
  {
    name: "Custom plugins",
    icon: Puzzle,
    description:
      "Add panels and workflows such as dependency hygiene, deployment, or migrations.",
  },
];

const PLATFORM_STAGES = [
  "Validate each local package archive, manifest, and declared SHA-256 hash.",
  "Approve requested capabilities individually before installing.",
  "Run WASM components with fuel and memory limits and no ambient OS access.",
  "Verify local Ed25519 signatures, pin each plugin's first signing key, and evaluate locally trusted publisher roots, rotations, and revocations offline.",
];

const PUBLISHER_TRUST_LABELS: Record<PublisherTrustState, string> = {
  verified: "matches a locally trusted publisher key",
  unverified: "no matching local publisher root",
  untrusted: "not signed by the locally trusted publisher key",
  rotated: "rotated key (existing installs only)",
  revoked: "revoked publisher key",
  mismatch: "publisher identity does not match the signing key",
};

function publisherTrustTone(state: PublisherTrustState) {
  if (state === "verified") return "border-success/30 bg-success/5 text-success";
  if (state === "unverified") return "border-line bg-raised text-muted-foreground";
  if (state === "rotated") return "border-warning/30 bg-warning/10 text-warning";
  return "border-destructive/30 bg-destructive/5 text-destructive";
}

function publisherTrustTitle(status: PublisherTrustStatus) {
  return status.detail ?? PUBLISHER_TRUST_LABELS[status.state];
}

function coverageBadgeTone(state: DiagnosticCoverageState): string {
  if (state === "connected") {
    return "border-success/30 bg-success/5 text-success";
  }
  if (state === "collected") {
    return "border-info/30 bg-info/5 text-info";
  }
  if (state === "stale") {
    return "border-warning/30 bg-warning/10 text-warning";
  }
  return "border-line bg-raised text-muted-foreground";
}

function grantedUiContributions(plugin: InstalledPlugin) {
  const granted = new Set(plugin.grantedCapabilities);
  return {
    commands: (plugin.manifest.ui?.commands ?? []).filter((command) =>
      granted.has(command.capability ?? "ui.command")
    ),
    panels: (plugin.manifest.ui?.panels ?? []).filter((panel) =>
      granted.has(panel.capability ?? "ui.panel")
    ),
  };
}

export function ExtensionsView({
  query,
  onNavigate,
  onOpenProject,
}: ExtensionsViewProps) {
  const {
    api,
    dashboard,
    runtime,
    loading: dashboardLoading,
    error: dashboardError,
    refresh,
  } = useDevelopaa();
  const { confirm, alert } = useConfirmDialog();
  const connector = useConnectorSetup(api, runtime?.activeConnections);
  const [installedPlugins, setInstalledPlugins] = useState<InstalledPlugin[]>([]);
  const [trustedPublishers, setTrustedPublishers] = useState<PublisherTrustSummary[]>([]);
  const [preview, setPreview] = useState<{ path: string; package: PluginPackagePreview } | null>(null);
  const [grants, setGrants] = useState<Set<string>>(new Set());
  const [pluginOutput, setPluginOutput] = useState<Record<string, string>>({});
  const [auditEvents, setAuditEvents] = useState<PluginAuditEvent[]>([]);
  const [pluginError, setPluginError] = useState<string | null>(null);
  const [pluginBusy, setPluginBusy] = useState(false);
  const [reconnectBusyId, setReconnectBusyId] = useState<string | null>(null);
  const [reconnectNotice, setReconnectNotice] = useState<string | null>(null);
  const [reconnectError, setReconnectError] = useState<string | null>(null);

  const reloadPlugins = async () => {
    if (!api) return;
    try {
      const [plugins, audit, publishers] = await Promise.all([
        api.listInstalledPlugins(),
        api.listPluginAudit(40),
        api.listPublisherTrust(),
      ]);
      setInstalledPlugins(plugins);
      setAuditEvents(audit);
      setTrustedPublishers(publishers);
      setPluginError(null);
    } catch (error) {
      setPluginError(error instanceof Error ? error.message : String(error));
    }
  };

  useEffect(() => {
    void reloadPlugins();
  }, [api]);

  const selectPluginPackage = async () => {
    if (!api) return;
    setPluginError(null);
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const path = await open({
        multiple: false,
        directory: false,
        title: "Select a Developaa plugin package",
        filters: [{ name: "Developaa plugin", extensions: ["dap"] }],
      });
      if (typeof path !== "string") return;
      const inspected = await api.inspectPluginPackage(path);
      const requested = new Set(
        inspected.manifest.capabilities.map((capability) => capability.id)
      );
      const previous =
        installedPlugins.find(
          (plugin) => plugin.manifest.id === inspected.manifest.id && plugin.active
        ) ??
        installedPlugins.find(
          (plugin) => plugin.manifest.id === inspected.manifest.id
        );
      setPreview({ path, package: inspected });
      setGrants(
        new Set(
          (previous?.grantedCapabilities ?? []).filter((capability) =>
            requested.has(capability)
          )
        )
      );
    } catch (error) {
      setPluginError(error instanceof Error ? error.message : String(error));
    }
  };

  const installSelectedPlugin = async () => {
    if (!api || !preview) return;
    setPluginBusy(true);
    setPluginError(null);
    try {
      await api.installPluginPackage(preview.path, [...grants]);
      setPreview(null);
      setGrants(new Set());
      await reloadPlugins();
    } catch (error) {
      setPluginError(error instanceof Error ? error.message : String(error));
    } finally {
      setPluginBusy(false);
    }
  };

  const runInstalledPlugin = async (plugin: InstalledPlugin) => {
    if (!api) return;
    const key = `${plugin.manifest.id}@${plugin.manifest.version}`;
    setPluginBusy(true);
    setPluginError(null);
    try {
      const output = await api.runPlugin(plugin.manifest.id, plugin.manifest.version);
      setPluginOutput((current) => ({ ...current, [key]: output }));
    } catch (error) {
      setPluginError(error instanceof Error ? error.message : String(error));
    } finally {
      setPluginBusy(false);
    }
  };

  const removeInstalledPlugin = async (plugin: InstalledPlugin) => {
    if (!api) return;
    const { id, version } = plugin.manifest;
    if (
      !(await confirm({
        title: "Remove installed plugin?",
        description: `Remove ${id} ${version} and its saved permission grants?`,
        confirmLabel: "Remove plugin",
        destructive: true,
      }))
    ) {
      return;
    }
    setPluginBusy(true);
    setPluginError(null);
    try {
      await api.uninstallPlugin(id, version);
      setPluginOutput((current) => {
        const next = { ...current };
        delete next[`${id}@${version}`];
        return next;
      });
      await reloadPlugins();
    } catch (error) {
      setPluginError(error instanceof Error ? error.message : String(error));
    } finally {
      setPluginBusy(false);
    }
  };

  const togglePlugin = async (plugin: InstalledPlugin) => {
    if (!api) return;
    setPluginBusy(true);
    setPluginError(null);
    try {
      await api.setPluginEnabled(
        plugin.manifest.id,
        plugin.manifest.version,
        !plugin.enabled
      );
      await reloadPlugins();
    } catch (error) {
      setPluginError(error instanceof Error ? error.message : String(error));
    } finally {
      setPluginBusy(false);
    }
  };

  const rollbackPlugin = async (plugin: InstalledPlugin) => {
    if (!api) return;
    setPluginBusy(true);
    setPluginError(null);
    try {
      await api.rollbackPlugin(plugin.manifest.id, plugin.manifest.version);
      await reloadPlugins();
    } catch (error) {
      setPluginError(error instanceof Error ? error.message : String(error));
    } finally {
      setPluginBusy(false);
    }
  };

  const exportAudit = async () => {
    if (!api) return;
    setPluginError(null);
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const path = await save({
        title: "Export plugin audit log",
        defaultPath: "developaa-plugin-audit.jsonl",
        filters: [{ name: "JSON Lines", extensions: ["jsonl", "log", "txt"] }],
      });
      if (!path) return;
      const count = await api.exportPluginAudit(path.toString());
      setPluginError(null);
      await alert({
        title: "Plugin audit exported",
        description: `Exported ${count} plugin audit events.`,
      });
    } catch (error) {
      setPluginError(error instanceof Error ? error.message : String(error));
    }
  };
  const reconnectWorkspace = async (project: ProjectSummary) => {
    if (!api) {
      setReconnectError("Reconnecting an editor requires the desktop application.");
      return;
    }
    setReconnectBusyId(project.id);
    setReconnectError(null);
    setReconnectNotice(null);
    try {
      const result = await api.reconnectConnector(
        project.id,
        undefined,
        project.ide.name || undefined
      );
      setReconnectNotice(result.message);
    } catch (error) {
      setReconnectError(error instanceof Error ? error.message : String(error));
    } finally {
      setReconnectBusyId(null);
    }
  };

  if (!dashboard) {
    return (
      <div className="page p-3">
        <h1 className="sr-only">Extensions and integrations</h1>
        {dashboardError ? (
          <ErrorState
            title="Could not load extensions"
            message={dashboardError}
            onRetry={refresh}
          />
        ) : dashboardLoading ? (
          <LoadingState label="Loading extensions and integrations…" />
        ) : (
          <ErrorState
            title="Extensions unavailable"
            message="No workspace data is available from the local runtime."
            onRetry={refresh}
          />
        )}
      </div>
    );
  }

  const projects = dashboard.projects;
  const connectorStatus = connector.status;
  const liveConnectorCount = connectorStatus?.liveConnections.length ?? 0;
  const detectedEditorCount = connectorStatus?.editors.length ?? 0;
  const installedEditorCount = installedConnectorCount(connectorStatus);
  const normalized = query.trim().toLowerCase();

  const visibleProjects = normalized
    ? projects.filter((project) =>
        [
          project.name,
          project.rootPath,
          project.ide.name,
          project.diagnosticCoverage.source,
          project.diagnosticCoverage.state,
          coverageLabel(project.diagnosticCoverage),
        ]
          .filter(Boolean)
          .some((value) => value!.toLowerCase().includes(normalized))
      )
    : projects;

  const visibleCapabilities = normalized
    ? CAPABILITIES.filter((capability) =>
        [capability.name, capability.summary, capability.keywords]
          .join(" ")
          .toLowerCase()
          .includes(normalized)
      )
    : CAPABILITIES;

  const previewExistingVersions = preview
    ? installedPlugins
        .filter((plugin) => plugin.manifest.id === preview.package.manifest.id)
        .map((plugin) => plugin.manifest.version)
    : [];

  return (
    <div className="page mx-auto flex w-full max-w-[1500px] flex-col gap-3 px-[18px] pt-[14px] pb-[22px]">
      <header className="min-w-0">
        <h1 className="text-[15px] font-semibold tracking-tight">
          Extensions and integrations
        </h1>
        <p className="mt-0.5 max-w-[820px] text-[11px] text-muted-foreground">
          IDE connections, local capabilities, and WASM plugins with approved
          permissions.
        </p>
      </header>

      <StatStrip
        band
        items={[
          {
            label: "Live editor connectors",
            value: liveConnectorCount,
            tone: liveConnectorCount > 0 ? "success" : "default",
            detail: connectorStatus
              ? `${detectedEditorCount} CLI detected, ${installedEditorCount} installed`
              : "Checking connector status",
          },
          {
            label: "Registered workspaces",
            value: projects.length,
            detail: "registered",
          },
          {
            label: "Built-in capabilities",
            value: CAPABILITIES.length,
            detail: "local",
          },
          {
            label: "Plugin host",
            value: api?.live ? "Available" : "Runtime required",
            tone: api?.live ? "success" : "warning",
            detail: api?.live ? "local WASM host" : "desktop app only",
          },
        ]}
      />

      <Panel
        title="Editor connectors"
        meta={connectorHeadline(connectorStatus)}
        flush
      >
        <div className="px-3 py-3">
          <ConnectorSetup controller={connector} />
        </div>
        <div className="border-t border-line px-3 py-2.5">
          <div className="flex items-center gap-1.5 text-[10.5px] font-medium">
            <Terminal size={12} aria-hidden="true" className="text-info" />
            JetBrains and Neovim connectors: build from source
          </div>
          <p className="mt-1 max-w-[820px] text-[10px] text-muted-foreground">
            Build JetBrains (JDK 21, Gradle) and Neovim (0.10+) connectors from
            source as described in each folder&rsquo;s README. They use the same
            metadata-only protocol and have no in-app installer.
          </p>
        </div>
        <div className="flex items-start gap-1.5 border-t border-line px-3 py-2 text-[10px] leading-relaxed text-muted-foreground">
          <LockKeyhole size={12} aria-hidden="true" className="mt-0.5 shrink-0" />
          <span>
            Connectors send diagnostics, git state, and workspace metadata only.
            They do not read source files, terminals, env files, or credentials.
          </span>
        </div>
      </Panel>

      <Panel
        title="Built-in capabilities"
        meta={`${visibleCapabilities.length} available`}
        flush
      >
        {visibleCapabilities.length === 0 ? (
          <p className="p-4 text-[11px] text-muted-foreground">
            No built-in capability matches the current search.
          </p>
        ) : (
          <div className="grid grid-cols-2 gap-px bg-line max-[900px]:grid-cols-1">
            {visibleCapabilities.map((capability) => {
              const Icon = capability.icon;
              return (
                <div
                  key={capability.id}
                  className="flex items-start gap-2.5 bg-surface px-3 py-3"
                >
                  <span className="mt-0.5 grid size-6 shrink-0 place-items-center rounded-[4px] border border-line bg-raised text-info">
                    <Icon size={13} strokeWidth={1.7} aria-hidden="true" />
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span className="text-[11px] font-medium">
                        {capability.name}
                      </span>
                      <span className="inline-flex items-center gap-1 text-[9px] text-success">
                        <CheckCircle2 size={10} aria-hidden="true" />
                        local
                      </span>
                    </div>
                    <p className="mt-0.5 text-[10px] leading-relaxed text-muted-foreground">
                      {capability.summary}
                    </p>
                    <Button
                      variant="link"
                      size="sm"
                      className="mt-1.5 h-auto p-0 text-[10px] text-info"
                      onClick={() => onNavigate(capability.action)}
                    >
                      {capability.actionLabel} →
                    </Button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </Panel>

      <Panel
        title="Local WASM plugins"
        meta={`${installedPlugins.length} installed`}
        action={
          <Button
            variant="outline"
            size="sm"
            onClick={() => void selectPluginPackage()}
            disabled={!api?.live || pluginBusy}
            title={!api?.live ? "Requires the desktop runtime" : undefined}
          >
            Install .dap package
          </Button>
        }
        flush
      >
        <div className="border-b border-line px-3 py-2 text-[10px] text-muted-foreground">
          Plugins run as WASM components with fuel and memory limits. First
          install may be unsigned side-load; later versions must be signed and
          keep older versions for rollback. Local keys, publisher roots,
          rotations, and revocations are evaluated offline and are not public
          identity or marketplace review. Review the source before granting
          capabilities.
        </div>
        {!api?.live ? (
          <p className="border-b border-line px-3 py-2 text-[10px] text-muted-foreground">
            Plugin management requires the desktop runtime.
          </p>
        ) : null}
        {pluginError ? (
          <div className="flex items-center gap-2 border-b border-line px-3 py-2">
            <Alert
              variant="destructive"
              className="min-w-0 flex-1 rounded-none border-0 bg-transparent p-0 text-[10px]"
            >
              <AlertDescription className="text-[10px]">
                {pluginError}
              </AlertDescription>
            </Alert>
            <Button
              variant="outline"
              size="sm"
              onClick={() => setPluginError(null)}
            >
              Dismiss
            </Button>
          </div>
        ) : null}
        {preview ? (
          <div className="border-b border-line bg-raised/50 px-3 py-3">
            <div className="flex flex-wrap items-start justify-between gap-2">
              <div>
                <div className="text-[11px] font-medium">{preview.package.manifest.name}</div>
                <div className="mt-0.5 font-mono text-[9px] text-muted-foreground">
                  {preview.package.manifest.id} · {preview.package.manifest.version} · {preview.package.manifest.publisher}
                </div>
                {preview.package.manifest.description ? <p className="mt-1 text-[10px] text-muted-foreground">{preview.package.manifest.description}</p> : null}
                <div className={cn("mt-1.5 inline-flex items-center gap-1 rounded border px-1.5 py-px text-[9px]", preview.package.signature ? "border-success/30 bg-success/5 text-success" : "border-warning/30 bg-warning/10 text-warning")}>
                  <ShieldCheck size={10} aria-hidden="true" />
                  {preview.package.signature
                    ? `Signed locally by ${preview.package.signature.keyId}`
                    : "Unsigned side-load"}
                </div>
                <div
                  className={cn("mt-1 flex flex-wrap items-center gap-1.5 rounded border px-1.5 py-px text-[9px]", publisherTrustTone(preview.package.publisherTrust.state))}
                  title={publisherTrustTitle(preview.package.publisherTrust)}
                >
                  <span className="font-medium">Publisher trust: {preview.package.publisherTrust.state}</span>
                  <span>{PUBLISHER_TRUST_LABELS[preview.package.publisherTrust.state]}</span>
                </div>
                {preview.package.publisherTrust.detail ? (
                  <p className="mt-1 max-w-[560px] text-[9px] leading-relaxed text-muted-foreground">
                    {preview.package.publisherTrust.detail}
                  </p>
                ) : null}
                {previewExistingVersions.length > 0 ? (
                  <p className="mt-1.5 max-w-[560px] text-[9px] text-muted-foreground">
                    Installed versions: {previewExistingVersions.join(", ")}. This
                    package becomes active; older versions stay for rollback.
                    {preview.package.signature ? "" : " Additional versions must be signed."}
                  </p>
                ) : null}
              </div>
              <div className="flex gap-1.5">
                <Button variant="outline" size="sm" onClick={() => setPreview(null)}>Cancel</Button>
                <Button variant="outline" size="sm" className="border-info/40 bg-info/10 text-info" onClick={() => void installSelectedPlugin()} disabled={pluginBusy || !api?.live} title={!api?.live ? "Requires the desktop runtime" : undefined}>Install and activate</Button>
              </div>
            </div>
            <div className="mt-2 text-[9px] font-medium uppercase tracking-wide text-muted-foreground">Requested permissions</div>
            {previewExistingVersions.length > 0 ? (
              <p className="mt-1 text-[9px] text-muted-foreground">
                Active-version grants stay selected. New or declined permissions
                start unchecked.
              </p>
            ) : null}
            {preview.package.manifest.capabilities.length === 0 ? <p className="mt-1 text-[10px] text-muted-foreground">This plugin requests no host capabilities.</p> : null}
            <div className="mt-1 grid gap-1 sm:grid-cols-2">
              {preview.package.manifest.capabilities.map((capability) => (
                <div key={capability.id} className="flex items-start gap-2 rounded border border-line bg-surface p-2 text-[10px]">
                  <Checkbox
                    id={`cap-${capability.id}`}
                    checked={grants.has(capability.id)}
                    onCheckedChange={(checked) => setGrants((current) => {
                      const next = new Set(current);
                      if (checked) next.add(capability.id); else next.delete(capability.id);
                      return next;
                    })}
                  />
                  <Label htmlFor={`cap-${capability.id}`} className="text-[10px]">
                    <span className="font-mono">{capability.id}</span><br />
                    <span className="text-muted-foreground">{capability.reason || "No reason supplied by publisher."}</span>
                  </Label>
                </div>
              ))}
            </div>
          </div>
        ) : null}
        {installedPlugins.length === 0 ? (
          <p className="px-3 py-5 text-[10.5px] text-muted-foreground">
            {api?.live
              ? "No local plugins installed. Install a signed .dap package to add capability-gated WASM extensions."
              : "No local plugins can be listed without the desktop runtime."}
          </p>
        ) : (
          <ul className="divide-y divide-line">
            {installedPlugins.map((plugin) => {
              const key = `${plugin.manifest.id}@${plugin.manifest.version}`;
              const { commands: uiCommands, panels: uiPanels } = grantedUiContributions(plugin);
              return (
                <li key={key} className="px-3 py-2.5">
                  <div className="flex flex-wrap items-center gap-2">
                    <div className="min-w-0 flex-1">
                      <div className="text-[10.5px] font-medium">{plugin.manifest.name} <span className="font-mono text-[9px] text-muted-foreground">{plugin.manifest.version}</span></div>
                      <div className="mt-0.5 flex flex-wrap items-center gap-2 font-mono text-[9px] text-faint"><span>{plugin.manifest.id}</span><span className={plugin.enabled ? "text-success" : "text-warning"}>{plugin.enabled ? "enabled" : "disabled"}</span><span className={plugin.active ? "text-info" : "text-faint"}>{plugin.active ? "active" : "inactive"}</span></div>
                      <div className="mt-1 flex flex-wrap items-center gap-2 text-[9px] text-muted-foreground">
                        <span>Granted: {plugin.grantedCapabilities.join(", ") || "none"}</span>
                        <span>·</span>
                        <span className={plugin.signature ? "text-success" : "text-warning"}>{plugin.signature ? `signed ${plugin.signature.keyId}` : "unsigned side-load"}</span>
                        <span
                          className={cn("rounded border px-1.5 py-px", publisherTrustTone(plugin.publisherTrust.state))}
                        >
                          publisher trust: {plugin.publisherTrust.state}
                          <span className="sr-only">
                            {" "}— {publisherTrustTitle(plugin.publisherTrust)}
                          </span>
                        </span>
                      </div>
                    </div>
                    {uiCommands.length ? uiCommands.map((command) => (
                      <Button key={command.id} variant="outline" size="sm" className="border-info/30 bg-info/5 text-info hover:bg-info/10" onClick={() => void runInstalledPlugin(plugin)} disabled={pluginBusy || !api?.live || !plugin.enabled || !plugin.active} title={!api?.live ? "Requires the desktop runtime" : !plugin.enabled ? "Enable the plugin before running it" : !plugin.active ? "Make this version active before running it" : undefined}>{command.title}</Button>
                    )) : <Button variant="outline" size="sm" onClick={() => void runInstalledPlugin(plugin)} disabled={pluginBusy || !api?.live || !plugin.enabled || !plugin.active} title={!api?.live ? "Requires the desktop runtime" : !plugin.enabled ? "Enable the plugin before running it" : !plugin.active ? "Make this version active before running it" : undefined}>Run</Button>}
                    {!plugin.active ? <Button variant="outline" size="sm" onClick={() => void rollbackPlugin(plugin)} disabled={pluginBusy || !api?.live} title={!api?.live ? "Requires the desktop runtime" : undefined}>Make active</Button> : null}
                    <Button variant="outline" size="sm" onClick={() => void togglePlugin(plugin)} disabled={pluginBusy || !api?.live} title={!api?.live ? "Requires the desktop runtime" : undefined}>{plugin.enabled ? "Disable" : "Enable"}</Button>
                    <Button variant="outline" size="sm" className="text-destructive hover:border-destructive/40" onClick={() => void removeInstalledPlugin(plugin)} disabled={pluginBusy || !api?.live} title={!api?.live ? "Requires the desktop runtime" : undefined}>Remove</Button>
                  </div>
                  {uiPanels.map((panel) => (
                    <div key={panel.id} className="mt-2 rounded border border-line bg-raised/50 p-2">
                      <div className="text-[9px] font-medium text-muted-foreground">{panel.title}</div>
                      {pluginOutput[key] ? <pre className="mt-1 max-h-40 overflow-auto font-mono text-[9px] whitespace-pre-wrap">{pluginOutput[key]}</pre> : <p className="mt-1 text-[9px] text-faint">Run the plugin command to populate this panel.</p>}
                    </div>
                  ))}
                  {!uiPanels.length && pluginOutput[key] ? <pre className="mt-2 max-h-40 overflow-auto rounded border border-line bg-raised p-2 font-mono text-[9px] whitespace-pre-wrap">{pluginOutput[key]}</pre> : null}
                </li>
              );
            })}
          </ul>
        )}
      </Panel>

      <Panel
        title="Local publisher trust"
        meta={`${trustedPublishers.length} publisher root${trustedPublishers.length === 1 ? "" : "s"}`}
        flush
      >
        <div className="border-b border-line px-3 py-2 text-[10px] text-muted-foreground">
          Local trust roots are stored separately from plugins. Import signed
          rotations and revocations with{" "}
          <code className="font-mono text-[9px]">developaa plugin publisher-trust</code>.
          This is local state, not public publisher verification.
        </div>
        {trustedPublishers.length === 0 ? (
          <p className="px-3 py-5 text-[10.5px] text-muted-foreground">
            {api?.live
              ? "No local publisher roots configured. Untrusted side-loads and local signer pins still apply."
              : "Publisher roots require the desktop runtime."}
          </p>
        ) : (
          <ul className="divide-y divide-line">
            {trustedPublishers.map((publisher) => (
              <li key={publisher.publisherId} className="px-3 py-2.5 text-[10px]">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-mono text-[10px] font-medium">{publisher.publisherId}</span>
                  <span className="rounded border border-line bg-raised px-1.5 py-px font-mono text-[9px] text-muted-foreground">
                    root {publisher.rootKeyId}
                  </span>
                  <span className="text-[9px] text-faint">trusted {relativeTime(publisher.trustedAt)}</span>
                </div>
                <div className="mt-1 flex flex-wrap items-center gap-2 text-[9px] text-muted-foreground">
                  <span>active key: {publisher.activeKeyId ?? "none"}</span>
                  <span>records: {publisher.recordCount}</span>
                  {publisher.rotatedKeyIds.length > 0 ? <span>rotated keys: {publisher.rotatedKeyIds.length}</span> : null}
                  {publisher.revokedKeyIds.length > 0 ? <span className="text-destructive">revoked keys: {publisher.revokedKeyIds.length}</span> : null}
                </div>
              </li>
            ))}
          </ul>
        )}
      </Panel>

      <Panel
        title="Plugin audit log"
        meta={`${auditEvents.length} recent event${auditEvents.length === 1 ? "" : "s"}`}
        action={
          <Button
            variant="outline"
            size="sm"
            onClick={() => void exportAudit()}
            disabled={!api?.live || pluginBusy}
            title={!api?.live ? "Requires the desktop runtime" : undefined}
          >
            Export JSONL
          </Button>
        }
        flush
      >
        <div className="border-b border-line px-3 py-2 text-[10px] text-muted-foreground">
          Lifecycle changes and capability denials are logged in{" "}
          <code className="font-mono text-[9px]">.state/audit.log</code>. Payloads
          and workspace data are never logged.
        </div>
        {auditEvents.length === 0 ? (
          <p className="px-3 py-5 text-[10.5px] text-muted-foreground">
            {api?.live
              ? "No plugin audit events recorded yet."
              : "Plugin audit events require the desktop runtime."}
          </p>
        ) : (
          <ul className="divide-y divide-line">
            {[...auditEvents].reverse().map((event, index) => (
              <li key={`${event.timestamp}-${event.pluginId}-${index}`} className="flex flex-wrap items-start gap-2 px-3 py-2 text-[10px]">
                <span
                  className={cn(
                    "mt-0.5 rounded-[3px] border px-1 py-px font-mono text-[8.5px] uppercase",
                    event.outcome === "success"
                      ? "border-success/30 bg-success/5 text-success"
                      : "border-warning/30 bg-warning/10 text-warning"
                  )}
                >
                  {event.outcome}
                </span>
                <span className="min-w-0 flex-1">
                  <span className="font-medium">{event.action}</span>{" "}
                  <span className="font-mono text-[9px] text-muted-foreground">{event.pluginId} {event.version}</span>
                  {event.detail ? <span className="block text-[9px] text-faint">{event.detail}</span> : null}
                </span>
                <span className="shrink-0 text-[9px] text-faint">{relativeTime(event.timestamp)}</span>
              </li>
            ))}
          </ul>
        )}
      </Panel>

      <div className="grid grid-cols-[minmax(0,1.35fr)_minmax(280px,0.8fr)] gap-3 max-[1000px]:grid-cols-1">
        <Panel
          title="Plugin runtime"
          meta="Local WASM execution"
          action={
            <span className="rounded-[3px] border border-warning/30 bg-warning/10 px-1.5 py-px text-[9px] font-medium text-warning">
              No marketplace
            </span>
          }
          flush
        >
          <div className="px-3 py-3">
            <p className="max-w-[760px] text-[11px] text-muted-foreground">
              Plugins use the versioned manifest and capability contract.
              Packages are verified on install, grants are stored per plugin,
              and components run on explicit Run or during a granted security
              scan. Public discovery and marketplace trust are not shipped.
            </p>
          </div>
          <div className="grid grid-cols-3 gap-px border-t border-line bg-line max-[800px]:grid-cols-1">
            {PLATFORM_KINDS.map((kind) => {
              const Icon = kind.icon;
              return (
                <div key={kind.name} className="bg-surface px-3 py-2.5">
                  <div className="flex items-center gap-1.5 text-[10.5px] font-medium">
                    <Icon size={12} aria-hidden="true" className="text-purple" />
                    {kind.name}
                  </div>
                  <p className="mt-1 text-[10px] leading-relaxed text-muted-foreground">
                    {kind.description}
                  </p>
                </div>
              );
            })}
          </div>
          <div className="border-t border-line px-3 py-2.5">
            <h3 className="text-[10px] font-semibold tracking-[0.06em] text-muted-foreground uppercase">
              Runtime guarantees and limits
            </h3>
            <ol className="mt-1.5 space-y-1">
              {PLATFORM_STAGES.map((stage, index) => (
                <li
                  key={stage}
                  className="flex items-start gap-2 text-[10.5px] leading-relaxed text-muted-foreground"
                >
                  <span className="mt-px grid size-4 shrink-0 place-items-center rounded-full border border-line bg-raised font-mono text-[8.5px] text-faint">
                    {index + 1}
                  </span>
                  {stage}
                </li>
              ))}
            </ol>
          </div>
        </Panel>

        <div className="flex min-w-0 flex-col gap-3">
          <Panel title="Installation state" meta="This session" flush>
            <dl className="divide-y divide-line text-[10.5px]">
              <Row
                label="Local engine"
                value={runtime ? `${runtime.serverVersion}` : "Not connected"}
                good={Boolean(runtime)}
              />
              <Row
                label="Bundled VS Code package"
                value={
                  connectorStatus?.bundled.available &&
                  connectorStatus.bundled.version
                    ? `v${connectorStatus.bundled.version}`
                    : "Not packaged"
                }
                good={Boolean(connectorStatus?.bundled.available)}
              />
              <Row
                label="Extension installed"
                value={
                  !connectorStatus
                    ? "Checking"
                    : detectedEditorCount === 0
                      ? "No editor CLI detected"
                      : installedEditorCount > 0
                        ? `${installedEditorCount} of ${detectedEditorCount} editors`
                        : "Not installed"
                }
                good={installedEditorCount > 0}
              />
              <Row
                label="Live editor connectors"
                value={`${liveConnectorCount} connected`}
                good={liveConnectorCount > 0}
              />
              <Row
                label="Third-party code"
                value="WASM on Run or scan"
                good={installedPlugins.length > 0}
              />
              <Row
                label="Plugin host"
                value={api?.live ? "Available" : "Runtime required"}
                good={Boolean(api?.live)}
              />
              <Row
                label="Local signatures"
                value={api?.live ? "Verified on install" : "Runtime required"}
                good={Boolean(api?.live)}
              />
              <Row
                label="Publisher roots"
                value={
                  trustedPublishers.length > 0
                    ? `${trustedPublishers.length} locally trusted`
                    : "None configured"
                }
                good={trustedPublishers.length > 0}
              />
              <Row
                label="Marketplace"
                value="Not implemented"
                good={false}
              />
            </dl>
          </Panel>

          <Panel title="Workspace connectors" meta={`${projects.length}`} flush>
            {reconnectError ? (
              <div className="flex items-center gap-2 border-b border-line px-3 py-2">
                <Alert
                  variant="destructive"
                  className="min-w-0 flex-1 grid-cols-[0_1fr] rounded-none border-0 bg-transparent p-0 text-[10px]"
                >
                  <AlertDescription className="text-[10px]">
                    {reconnectError}
                  </AlertDescription>
                </Alert>
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => setReconnectError(null)}
                >
                  Dismiss
                </Button>
              </div>
            ) : null}
            {reconnectNotice ? (
              <div
                className="border-b border-line bg-success/5 px-3 py-2 text-[10px] leading-relaxed text-success"
                role="status"
                aria-live="polite"
              >
                {reconnectNotice}
              </div>
            ) : null}
            {projects.length === 0 ? (
              <p className="p-3 text-[10.5px] text-muted-foreground">
                No connector metadata yet. Register a project, install the editor
                extension, then open the project in that editor.
              </p>
            ) : visibleProjects.length === 0 ? (
              <p className="p-3 text-[10.5px] leading-relaxed text-muted-foreground">
                No workspace connector matches the current search.
              </p>
            ) : (
              <ul className="divide-y divide-line">
                {visibleProjects.map((project) => {
                  const coverage = project.diagnosticCoverage;
                  const hasReport = coverage.state !== "not_collected";
                  const editorLabel = coverageEditorLabel(project, coverage);
                  const extensionVersion = coverageExtensionVersion(
                    project,
                    coverage,
                    connectorStatus
                  );
                  const stale = coverageNeedsReconnect(coverage);
                  const reconnecting = reconnectBusyId === project.id;
                  return (
                    <li key={project.id} className="px-3 py-2.5 text-[10px]">
                      <div className="flex items-start gap-2">
                        <FolderTree
                          size={12}
                          aria-hidden="true"
                          className="mt-0.5 shrink-0 text-faint"
                        />
                        <div className="min-w-0 flex-1">
                          <div className="flex flex-wrap items-center gap-1.5">
                            <span className="truncate text-[10.5px] font-medium">
                              {project.name}
                            </span>
                            <span
                              className={cn(
                                "shrink-0 rounded-[3px] border px-1.5 py-px text-[9px]",
                                coverageBadgeTone(coverage.state)
                              )}
                            >
                              {coverageLabel(coverage)}
                            </span>
                          </div>
                          <div
                            className="mt-0.5 break-all font-mono text-[9px] text-faint"
                            title={project.rootPath}
                          >
                            {project.rootPath}
                          </div>
                          <dl className="mt-1.5 grid grid-cols-[auto_minmax(0,1fr)] gap-x-2 gap-y-0.5 text-[9.5px] leading-relaxed">
                            <dt className="text-faint">Editor</dt>
                            <dd
                              className="truncate text-muted-foreground"
                              title={editorLabel}
                            >
                              {hasReport
                                ? editorLabel
                                : `${project.ide.name} (no publication yet)`}
                            </dd>
                            <dt className="text-faint">Extension</dt>
                            <dd className="text-muted-foreground">
                              {extensionVersion
                                ? `v${extensionVersion}`
                                : hasReport
                                  ? "Not reported"
                                  : "Not connected"}
                            </dd>
                            <dt className="text-faint">Last publication</dt>
                            <dd className="text-muted-foreground">
                              {coverage.lastPublishedAt
                                ? relativeTime(coverage.lastPublishedAt)
                                : "never"}
                            </dd>
                          </dl>
                        </div>
                      </div>
                      <div className="mt-1.5 flex flex-wrap items-center justify-end gap-1.5 pl-5">
                        {stale ? (
                          <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            onClick={() => void reconnectWorkspace(project)}
                            disabled={reconnectBusyId !== null}
                          >
                            {reconnecting ? (
                              <Spinner className="size-3" aria-hidden="true" />
                            ) : (
                              <RefreshCw size={11} aria-hidden="true" />
                            )}
                            {reconnecting
                              ? "Reconnecting..."
                              : "Reconnect editor"}
                          </Button>
                        ) : null}
                        <Button
                          variant="ghost"
                          size="sm"
                          onClick={() => onOpenProject(project.id)}
                        >
                          Open project
                        </Button>
                      </div>
                    </li>
                  );
                })}
              </ul>
            )}
            <div className="flex items-center gap-1.5 border-t border-line px-3 py-2 text-[9.5px] text-faint">
              <PackageOpen size={11} aria-hidden="true" />
              Connector metadata only
            </div>
          </Panel>
        </div>
      </div>
    </div>
  );
}

function Row({
  label,
  value,
  good,
}: {
  label: string;
  value: string;
  good: boolean;
}) {
  return (
    <div className="flex items-center justify-between gap-3 px-3 py-2">
      <dt className="text-muted-foreground">{label}</dt>
      <dd
        className={cn(
          "inline-flex items-center gap-1.5 text-right",
          good ? "text-success" : "text-warning"
        )}
      >
        <span
          aria-hidden="true"
          className={cn(
            "size-1 rounded-full",
            good ? "bg-success" : "bg-warning"
          )}
        />
        {value}
      </dd>
    </div>
  );
}
