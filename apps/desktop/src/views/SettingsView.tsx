import {
  AlertTriangle,
  Check,
  CheckCircle2,
  Copy,
  Download,
  ExternalLink,
  FolderOpen,
  LockKeyhole,
  RefreshCw,
  X,
} from "lucide-react";
import { useEffect, useState } from "react";

import type { LogExportPreview } from "../lib/api";
import { copyTextToClipboard } from "../lib/editor";
import type {
  ServiceLogSettings,
  UpdateCheckOutcome,
  UpdateDownloadOutcome,
  UpdateProgress,
  UpdateReleaseInfo,
} from "../lib/types";
import { relativeTime } from "../lib/format";
import { THEMES, type Theme } from "../lib/theme";
import { cn } from "../lib/utils";
import { useDevelopaa } from "../state/DevelopaaProvider";
import { useConnectorSetup } from "../state/useConnectorSetup";
import { ConnectorSetup } from "../components/ConnectorSetup";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Alert, AlertDescription } from "../components/ui/alert";
import { Separator } from "../components/ui/separator";
import { ScrollArea } from "../components/ui/scroll-area";
import { RadioGroup, RadioGroupItem } from "../components/ui/radio-group";
import { Switch } from "../components/ui/switch";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "../components/ui/dialog";

interface SettingsViewProps {
  theme: Theme;
  onThemeChange: (theme: Theme) => void;
}

const section =
  "settings-section overflow-hidden rounded-lg border border-line bg-surface";
const sectionHead =
  "settings-head flex min-h-8 items-center justify-between gap-3 px-3";
const sectionTitle =
  "text-[10px] font-semibold tracking-[0.06em] text-muted-foreground uppercase";

export function SettingsView({ theme, onThemeChange }: SettingsViewProps) {
  const { runtime, appInfo, dashboard, api } = useDevelopaa();
  const [copied, setCopied] = useState<string | null>(null);
  const [logMessage, setLogMessage] = useState<string | null>(null);
  const [logPreview, setLogPreview] = useState<LogExportPreview | null>(null);
  const [logPreviewBusy, setLogPreviewBusy] = useState(false);
  const [checkOutcome, setCheckOutcome] = useState<UpdateCheckOutcome | null>(null);
  const [readyDownload, setReadyDownload] = useState<UpdateDownloadOutcome | null>(null);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgress | null>(null);
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [downloadingUpdate, setDownloadingUpdate] = useState(false);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [updateNotice, setUpdateNotice] = useState<string | null>(null);
  const [latestRelease, setLatestRelease] = useState<UpdateReleaseInfo | null>(null);
  const [folderNotice, setFolderNotice] = useState<string | null>(null);
  const [folderError, setFolderError] = useState<string | null>(null);
  const [openingFolder, setOpeningFolder] = useState<"data" | "logs" | null>(null);
  const [logSettings, setLogSettings] = useState<ServiceLogSettings | null>(null);
  const [logSettingsError, setLogSettingsError] = useState<string | null>(null);
  const [savingLogSettings, setSavingLogSettings] = useState(false);
  const connector = useConnectorSetup(api, runtime?.activeConnections);

  const platformSupported = appInfo?.platformSupported ?? true;
  const dataDir = runtime?.dataDir ?? null;
  const separator = dataDir?.includes("\\") ? "\\" : "/";
  const logsDir = dataDir
    ? `${dataDir.replace(/[\\/]+$/, "")}${separator}logs`
    : null;

  useEffect(() => {
    if (!api?.live) return;
    let cancelled = false;
    void api
      .getUpdateState()
      .then((snapshot) => {
        if (!cancelled) {
          if (snapshot.ready) {
            setReadyDownload(snapshot.ready);
          }
          if (snapshot.latest) {
            setLatestRelease(snapshot.latest);
          }
        }
      })
      .catch(() => {
        // Update state is supplementary; the Settings page still works.
      });
    return () => {
      cancelled = true;
    };
  }, [api]);

  useEffect(() => {
    if (!api?.live) return;
    let cancelled = false;
    void api
      .getServiceLogSettings()
      .then((settings) => {
        if (!cancelled) {
          setLogSettings(settings);
          setLogSettingsError(null);
        }
      })
      .catch((caught) => {
        if (!cancelled) {
          setLogSettingsError(
            caught instanceof Error ? caught.message : String(caught)
          );
        }
      });
    return () => {
      cancelled = true;
    };
  }, [api]);

  useEffect(() => {
    if (!api?.live) return;
    return api.subscribeUpdateProgress((progress) => {
      setUpdateProgress(progress);
    });
  }, [api]);

  const checkForUpdates = async () => {
    if (!api) return;
    setCheckingUpdates(true);
    setUpdateError(null);
    setUpdateNotice(null);
    setCheckOutcome(null);
    setUpdateProgress(null);
    try {
      const outcome = await api.checkForUpdates();
      setCheckOutcome(outcome);
      setLatestRelease(outcome.release);
      if (outcome.status === "up_to_date") {
        setReadyDownload(null);
      } else if (
        readyDownload &&
        outcome.release &&
        readyDownload.tag !== outcome.release.tag
      ) {
        setReadyDownload(null);
      }
    } catch (caught) {
      setUpdateError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setCheckingUpdates(false);
    }
  };

  const downloadUpdate = async () => {
    if (!api) return;
    setDownloadingUpdate(true);
    setUpdateError(null);
    setUpdateNotice(null);
    setUpdateProgress(null);
    try {
      const outcome = await api.downloadUpdate();
      setReadyDownload(outcome);
    } catch (caught) {
      setUpdateError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setDownloadingUpdate(false);
      setUpdateProgress(null);
    }
  };

  const revealDownloaded = async () => {
    if (!api) return;
    setUpdateError(null);
    setUpdateNotice(null);
    try {
      await api.revealDownloadedUpdate();
      setUpdateNotice("Opened the downloaded update in your file manager.");
    } catch (caught) {
      setUpdateError(caught instanceof Error ? caught.message : String(caught));
    }
  };

  const openReleaseLink = async (url: string) => {
    if (!api) return;
    setUpdateError(null);
    try {
      await api.openReleaseLink(url);
    } catch (caught) {
      setUpdateError(caught instanceof Error ? caught.message : String(caught));
    }
  };

  const availableRelease = checkOutcome?.release ?? null;
  const readyMatchesAvailable =
    readyDownload !== null &&
    availableRelease !== null &&
    readyDownload.tag === availableRelease.tag;
  const progressPercent =
    updateProgress && updateProgress.totalBytes > 0
      ? Math.min(
          100,
          Math.round(
            (updateProgress.downloadedBytes / updateProgress.totalBytes) * 100
          )
        )
      : 0;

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
      const path = await save({
        title: "Save reviewed Developaa log",
        defaultPath: "developaa-diagnostics.log",
        filters: [{ name: "Log file", extensions: ["log", "txt"] }],
      });
      if (!path) return;
      await api.exportLogs(path.toString(), logPreview.snapshotId);
      setLogPreview(null);
      setLogMessage("Reviewed, sanitized log saved locally.");
    } catch (caught) {
      setLogMessage(caught instanceof Error ? caught.message : String(caught));
    }
  };

  const copy = async (label: string, value: string) => {
    if (await copyTextToClipboard(value)) {
      setCopied(label);
      window.setTimeout(() => setCopied(null), 1_600);
    } else {
      setCopied(null);
    }
  };

  const openFolder = async (kind: "data" | "logs") => {
    if (!api?.live) {
      setFolderNotice(null);
      setFolderError("Opening folders requires the desktop runtime.");
      return;
    }
    setOpeningFolder(kind);
    setFolderNotice(null);
    setFolderError(null);
    try {
      if (kind === "data") {
        await api.openDataDirectory();
        setFolderNotice("Opened the data folder in your file manager.");
      } else {
        await api.openLogsDirectory();
        setFolderNotice("Opened the logs folder in your file manager.");
      }
    } catch (caught) {
      setFolderError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setOpeningFolder(null);
    }
  };

  const reloadLogSettings = async () => {
    if (!api?.live) return;
    setLogSettingsError(null);
    try {
      setLogSettings(await api.getServiceLogSettings());
    } catch (caught) {
      setLogSettingsError(
        caught instanceof Error ? caught.message : String(caught)
      );
    }
  };

  const toggleLogPersistence = async (enabled: boolean) => {
    if (!api?.live) return;
    setSavingLogSettings(true);
    setLogSettingsError(null);
    try {
      setLogSettings(await api.setServiceLogPersistence(enabled));
    } catch (caught) {
      setLogSettingsError(
        caught instanceof Error ? caught.message : String(caught)
      );
    } finally {
      setSavingLogSettings(false);
    }
  };

  return (
    <div className="page settings-page mx-auto flex w-full max-w-[1180px] flex-col gap-3 px-[18px] pt-[14px] pb-[22px]">
      <h1 className="sr-only">Settings</h1>
      {/* Appearance */}
      <section className={section}>
        <header className={sectionHead}>
          <h2 className={sectionTitle}>Appearance</h2>
        </header>
        <Separator />
        <div className="theme-setting-block px-3 py-3">
          <div className="mb-2 flex items-start justify-between gap-3">
            <div className="theme-setting-copy min-w-0">
              <span className="theme-setting-label text-[11px] text-foreground">Color theme</span>
              <span className="mt-0.5 block text-[10px] text-faint">
                Stored on this machine and applied before the first paint.
              </span>
            </div>
            <Badge
              variant="secondary"
              className="theme-count h-4 shrink-0 rounded-[3px] px-1.5 text-[9px] font-normal text-muted-foreground"
            >
              {THEMES.length} themes
            </Badge>
          </div>
          <RadioGroup
            value={theme}
            onValueChange={(value) => onThemeChange(value as Theme)}
            className="theme-options grid grid-cols-2 gap-2 max-[900px]:grid-cols-1"
            aria-label="Color theme"
          >
            {THEMES.map((option) => (
              <div key={option.id} className="theme-option relative min-w-0">
                <RadioGroupItem
                  id={`theme-${option.id}`}
                  value={option.id}
                  aria-label={`${option.label} (${option.scheme})`}
                  className="peer sr-only"
                />
                <label
                  htmlFor={`theme-${option.id}`}
                  onClick={() => onThemeChange(option.id)}
                  className={cn(
                    "flex min-w-0 cursor-pointer items-center gap-2.5 rounded-md border border-line bg-surface p-2 text-left transition-colors",
                    "hover:border-line-strong hover:bg-raised/60",
                    "peer-data-[state=checked]:border-foreground/30 peer-data-[state=checked]:bg-raised",
                    "peer-focus-visible:outline-1 peer-focus-visible:outline-solid peer-focus-visible:-outline-offset-1 peer-focus-visible:outline-ring"
                  )}
                >
                  <span
                    aria-hidden="true"
                    className="theme-swatch flex size-7 shrink-0 items-center justify-center rounded-[4px] border border-line"
                    style={{ background: option.preview.background }}
                  >
                    <span
                      className="flex size-4 items-center justify-center rounded-[3px] border border-black/10"
                      style={{ background: option.preview.surface }}
                    >
                      <span
                        className="size-1.5 rounded-full"
                        style={{ background: option.preview.primary }}
                      />
                    </span>
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="flex min-w-0 items-center gap-1.5">
                      <span className="truncate text-[11px] font-medium text-foreground">
                        {option.label}
                      </span>
                      <span className="shrink-0 rounded-[3px] border border-line px-1 py-px text-[8px] font-normal tracking-wide text-faint uppercase">
                        {option.scheme}
                      </span>
                    </span>
                    <span className="mt-0.5 block truncate text-[10px] text-muted-foreground">
                      {option.description}
                    </span>
                  </span>
                  <span
                    aria-hidden="true"
                    className={cn(
                      "flex size-3.5 shrink-0 items-center justify-center rounded-full border",
                      theme === option.id
                        ? "border-foreground/40 bg-foreground text-background"
                        : "border-input bg-transparent"
                    )}
                  >
                    {theme === option.id ? <Check aria-hidden="true" size={9} strokeWidth={3} /> : null}
                  </span>
                </label>
              </div>
            ))}
          </RadioGroup>
        </div>
      </section>

      {/* Editor connectors */}
      <section className={section}>
        <header className={sectionHead}>
          <h2 className={sectionTitle}>Editor connectors</h2>
        </header>
        <Separator />
        <div className="px-3 py-3">
          <ConnectorSetup controller={connector} />
        </div>
        <p className="border-t border-line px-3 py-2 text-[10px] leading-relaxed text-faint">
          Installs the bundled VS Code-family extension only. JetBrains and
          Neovim connectors are build-from-source; connector setup never changes
          project files.
        </p>
      </section>

      {/* Preferences */}
      <section className={section}>
        <header className={sectionHead}>
          <h2 className={sectionTitle}>Preferences</h2>
        </header>
        <Separator />
        <div className="flex items-start justify-between gap-3 px-3 py-3">
          <div className="min-w-0">
            <label
              htmlFor="preference-persist-service-logs"
              className="text-[11px] text-foreground"
            >
              Persist service logs
            </label>
            <p className="mt-0.5 text-[10px] leading-relaxed text-faint">
              Saved in the app data folder for the task manager. Off by default;
              live session output is never written to disk unless enabled.
              {logSettings
                ? ` Bounded to ${logSettings.maxLinesPerWorkspace} lines or ${formatBytes(logSettings.maxBytesPerWorkspace)} per workspace.`
                : ""}
            </p>
            {!api?.live ? (
              <p className="mt-1 text-[10px] text-faint">
                Changing this preference requires the desktop runtime.
              </p>
            ) : null}
          </div>
          <Switch
            id="preference-persist-service-logs"
            checked={logSettings?.enabled ?? false}
            disabled={!api?.live || !logSettings || savingLogSettings}
            title={
              !api?.live
                ? "Requires the desktop runtime"
                : !logSettings && !logSettingsError
                  ? "Loading local service log settings"
                  : undefined
            }
            onCheckedChange={(checked) => void toggleLogPersistence(checked)}
            aria-label="Persist service logs"
          />
        </div>
        {logSettingsError ? (
          <div className="flex flex-wrap items-center gap-2 border-t border-line px-3 py-2">
            <Alert
              variant="destructive"
              className="min-w-0 flex-1 rounded-none border-0 bg-transparent p-0 text-[10px]"
            >
              <AlertDescription className="text-[10px] text-destructive">
                {logSettingsError}
              </AlertDescription>
            </Alert>
            <Button
              variant="outline"
              size="sm"
              disabled={!api?.live}
              onClick={() => void reloadLogSettings()}
            >
              Retry
            </Button>
          </div>
        ) : null}
      </section>

      <div className="settings-columns grid grid-cols-2 gap-3 max-[900px]:grid-cols-1">
        {/* Local core */}
        <section className={section}>
          <header className={sectionHead}>
            <h2 className={sectionTitle}>Local core</h2>
            <Badge
              variant="outline"
              className={cn(
                "connection h-4 gap-1.5 rounded-[3px] border-0 bg-transparent px-0 text-[10px] font-normal",
                api?.live ? "text-success" : "text-warning"
              )}
            >
              <span
                aria-hidden="true"
                className={cn(
                  "status-dot size-1.5 rounded-full",
                  api?.live ? "bg-success" : "bg-warning"
                )}
              />
              {api?.live ? "Connected" : "Desktop runtime required"}
            </Badge>
          </header>
          <Separator />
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
              label="IDE connectors"
              value={
                runtime
                  ? `${runtime.activeConnections ?? 0} active ${runtime.activeConnections === 1 ? "connection" : "connections"}`
                  : "None"
              }
            />
            <InfoRow
              label="Core started"
              value={runtime ? relativeTime(runtime.startedAt) : "—"}
            />
          </div>
        </section>

        {/* About */}
        <section className={section}>
          <header className={sectionHead}>
            <h2 className={sectionTitle}>About</h2>
          </header>
          <Separator />
          <div className="settings-rows flex flex-col">
            <SettingRow label="Version" value={appInfo?.version ?? "Unavailable"} />
            <SettingRow
              label="Release channel"
              value={
                appInfo
                  ? `${capitalize(appInfo.channel)} - ${appInfo.signingStatus}`
                  : "Unavailable"
              }
            />
            <SettingRow
              label="Platform"
              value={appInfo ? platformLabel(appInfo.platform) : "Unavailable"}
            />
            <SettingRow label="Projects tracked" value={dashboard?.totalProjects ?? 0} />
          </div>
        </section>
      </div>

      {/* Data and logs */}
      <section className={section}>
        <header className={sectionHead}>
          <h2 className={sectionTitle}>Data and logs</h2>
        </header>
        <Separator />
        <div className="settings-rows flex flex-col">
          <InfoRow
            label="Data folder"
            value={dataDir ?? "Resolved by the local core"}
            copyLabel="data directory"
            copied={copied}
            onCopy={copy}
          />
          <InfoRow
            label="Logs folder"
            value={logsDir ?? "Resolved by the local core"}
            copyLabel="logs directory"
            copied={copied}
            onCopy={copy}
          />
        </div>
        <div className="flex flex-wrap items-center gap-2 border-t border-line px-3 py-2.5">
          <Button
            variant="outline"
            size="sm"
            onClick={() => void openFolder("data")}
            disabled={!api?.live || openingFolder !== null}
            title={!api?.live ? "Requires the desktop runtime" : undefined}
          >
            <FolderOpen size={12} aria-hidden="true" />
            {openingFolder === "data" ? "Opening…" : "Open data folder"}
          </Button>
          <Button
            variant="outline"
            size="sm"
            onClick={() => void openFolder("logs")}
            disabled={!api?.live || openingFolder !== null}
            title={!api?.live ? "Requires the desktop runtime" : undefined}
          >
            <FolderOpen size={12} aria-hidden="true" />
            {openingFolder === "logs" ? "Opening…" : "Open logs folder"}
          </Button>
          {!api?.live ? (
            <span className="text-[10px] text-faint">
              Opening folders requires the desktop runtime.
            </span>
          ) : null}
        </div>
        <div aria-live="polite">
          {folderNotice ? (
            <Alert className="rounded-none border-x-0 border-b-0 border-t border-line bg-raised/40 px-3 py-2">
              <AlertDescription className="text-[10px] text-muted-foreground">
                {folderNotice}
              </AlertDescription>
            </Alert>
          ) : null}
          {folderError ? (
            <Alert
              variant="destructive"
              className="rounded-none border-x-0 border-b-0 border-t border-line bg-transparent px-3 py-2"
            >
              <AlertDescription className="text-[10px] text-destructive">
                {folderError}
              </AlertDescription>
            </Alert>
          ) : null}
        </div>
        <p className="border-t border-line px-3 py-2 text-[10px] leading-relaxed text-faint">
          The data folder holds the local database, settings, plugins, update
          downloads, and daily application logs in the logs subfolder. Export a
          sanitized log copy from Diagnostics support below.
        </p>
      </section>

      {/* App updates */}
      <section className={section}>
        <header className={sectionHead}>
          <h2 className={sectionTitle}>App updates</h2>
          <Badge
            variant="outline"
            className="h-4 rounded-[3px] border-line px-1.5 text-[9px] font-normal text-muted-foreground"
          >
            {appInfo
              ? `${capitalize(appInfo.channel)} - ${appInfo.signingStatus}`
              : "Desktop runtime required"}
          </Badge>
        </header>
        <Separator />
        <div className="flex flex-col gap-2.5 px-3 py-3">
          <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-[10px] text-muted-foreground">
            <span>
              Current version:{" "}
              <strong className="font-medium text-foreground">
                {appInfo?.version ?? "Unavailable"}
              </strong>
            </span>
            {latestRelease ? (
              <span>
                Last checked release: v{latestRelease.version}
              </span>
            ) : null}
            {readyDownload ? (
              <span className="text-success">
                Download ready: v{readyDownload.version}
              </span>
            ) : null}
          </div>
          <div className="flex flex-wrap items-start justify-between gap-3">
            <p className="min-w-0 flex-1 text-[10.5px] leading-relaxed text-muted-foreground">
              Manual check only. Developaa never checks for updates in the background and sends no
              telemetry. Checking contacts the fixed GitHub release list once; nothing downloads
              until you choose to download it, and nothing is installed automatically.
            </p>
            <div className="flex shrink-0 flex-wrap items-center gap-2">
              <Button
                variant="secondary"
                size="sm"
                onClick={() => void checkForUpdates()}
                disabled={
                  !api?.live || checkingUpdates || downloadingUpdate || !platformSupported
                }
                title={
                  !api?.live
                    ? "Requires the desktop runtime"
                    : !platformSupported && appInfo
                      ? "In-app updates are not supported on this platform"
                      : undefined
                }
              >
                <RefreshCw
                  size={13}
                  aria-hidden="true"
                  className={checkingUpdates ? "animate-spin" : undefined}
                />
                {checkingUpdates ? "Checking…" : "Check for updates"}
              </Button>
              {appInfo ? (
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => void openReleaseLink(appInfo.releasesUrl)}
                  disabled={!api?.live}
                >
                  <ExternalLink size={12} aria-hidden="true" />
                  Releases page
                </Button>
              ) : null}
            </div>
          </div>

          {!platformSupported && appInfo ? (
            <Alert className="border-line bg-raised/40 px-3 py-2">
              <AlertDescription className="flex items-start gap-2 text-[10.5px] leading-relaxed text-muted-foreground">
                <AlertTriangle size={14} aria-hidden="true" className="mt-px shrink-0 text-warning" />
                <span>
                  In-app update checks and downloads are only supported on Windows x86_64 and Linux
                  x86_64 preview builds. This {platformLabel(appInfo.platform)} build is not a
                  normal-install target for in-app updates; download a supported preview or install
                  manually from the Releases page.
                </span>
              </AlertDescription>
            </Alert>
          ) : null}

          {!api?.live ? (
            <p className="text-[10px] text-faint">
              Update checks require the desktop runtime.
            </p>
          ) : appInfo && !appInfo.platformSupported ? null : (
            <p className="text-[10px] text-faint">
              Update checks and downloads require Windows x86_64 or Linux x86_64 preview builds.
              Unsigned preview builds are installed manually after the SHA-256 checksum is verified.
            </p>
          )}

          {updateError ? (
            <Alert
              variant="destructive"
              className="rounded-md border-destructive/40 bg-destructive/5 px-3 py-2"
            >
              <AlertDescription className="text-[10.5px] text-destructive">
                {updateError}
              </AlertDescription>
            </Alert>
          ) : null}

          {updateNotice ? (
            <Alert className="rounded-md border-line bg-raised/40 px-3 py-2">
              <AlertDescription className="text-[10.5px] text-muted-foreground">
                {updateNotice}
              </AlertDescription>
            </Alert>
          ) : null}

          {checkOutcome?.status === "up_to_date" ? (
            <Alert className="rounded-md border-line bg-raised/40 px-3 py-2">
              <AlertDescription className="flex items-start gap-2 text-[10.5px] leading-relaxed text-muted-foreground">
                <CheckCircle2 size={14} aria-hidden="true" className="mt-px shrink-0 text-success" />
                <span>
                  {checkOutcome.message} Checked {relativeTime(checkOutcome.checkedAt)}.
                </span>
              </AlertDescription>
            </Alert>
          ) : null}

          {checkOutcome?.status === "available" &&
          availableRelease &&
          !readyMatchesAvailable ? (
            <div className="flex flex-col gap-2.5 rounded-md border border-line bg-raised/30 p-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-[11px] font-medium text-foreground">
                    Version {availableRelease.version} is available
                  </span>
                  <Badge
                    variant="outline"
                    className="h-4 rounded-[3px] border-line px-1.5 text-[9px] font-normal text-muted-foreground"
                  >
                    {capitalize(availableRelease.channel)} - {checkOutcome.signingStatus}
                  </Badge>
                </div>
                <span className="text-[10px] text-faint">
                  {availableRelease.publishedAt
                    ? `Published ${availableRelease.publishedAt.slice(0, 10)}`
                    : "Publication date unavailable"}
                </span>
              </div>
              <p className="text-[10.5px] leading-relaxed text-muted-foreground">
                {checkOutcome.message}
              </p>
              {availableRelease.notes ? (
                <div className="max-h-40 overflow-auto rounded border border-line bg-surface p-2">
                  <p className="mb-1 text-[9px] font-semibold tracking-[0.06em] text-faint uppercase">
                    Release notes
                  </p>
                  <p className="whitespace-pre-wrap break-words text-[10.5px] leading-relaxed text-muted-foreground">
                    {availableRelease.notes}
                    {availableRelease.notesTruncated
                      ? "\n… truncated; open the release notes for the full text."
                      : ""}
                  </p>
                </div>
              ) : null}
              <div className="grid grid-cols-2 gap-x-4 gap-y-1 text-[10px] text-muted-foreground max-[700px]:grid-cols-1">
                <span>
                  Download size: {formatBytes(availableRelease.assetSizeBytes)}
                </span>
                <span className="min-w-0 truncate">
                  Installer: <code>{availableRelease.assetName}</code>
                </span>
                <span className="col-span-full break-all">
                  SHA-256: <code>{availableRelease.assetSha256}</code>
                </span>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <Button
                  size="sm"
                  onClick={() => void downloadUpdate()}
                  disabled={!api?.live || downloadingUpdate}
                >
                  <Download size={13} aria-hidden="true" />
                  {downloadingUpdate
                    ? "Downloading…"
                    : `Download update ${availableRelease.version}`}
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => void openReleaseLink(availableRelease.releaseNotesUrl)}
                  disabled={!api?.live}
                >
                  <ExternalLink size={12} aria-hidden="true" />
                  Release notes
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => void openReleaseLink(availableRelease.checksumsUrl)}
                  disabled={!api?.live}
                >
                  <ExternalLink size={12} aria-hidden="true" />
                  SHA256SUMS
                </Button>
              </div>
              {downloadingUpdate ? (
                <div className="flex flex-col gap-1">
                  <div className="h-1.5 w-full overflow-hidden rounded-full bg-raised">
                    <div
                      className="h-full rounded-full bg-foreground transition-[width]"
                      style={{ width: `${progressPercent}%` }}
                    />
                  </div>
                  <span className="text-[10px] text-muted-foreground">
                    {updateProgress
                      ? `Downloading ${updateProgress.fileName}: ${formatBytes(
                          updateProgress.downloadedBytes
                        )} of ${formatBytes(updateProgress.totalBytes)} (${progressPercent}%)`
                      : "Starting download…"}
                  </span>
                </div>
              ) : null}
            </div>
          ) : null}

          {readyDownload ? (
            <div className="flex flex-col gap-2.5 rounded-md border border-success/40 bg-success/5 p-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="flex items-center gap-1.5 text-[11px] font-medium text-foreground">
                  <CheckCircle2 size={14} aria-hidden="true" className="shrink-0 text-success" />
                  Ready to install v{readyDownload.version} manually
                </span>
                <Badge
                  variant="outline"
                  className="h-4 rounded-[3px] border-line px-1.5 text-[9px] font-normal text-muted-foreground"
                >
                  SHA-256 verified · {readyDownload.signatureStatus} preview
                </Badge>
              </div>
              <div className="flex flex-col gap-1 text-[10.5px] leading-relaxed text-muted-foreground">
                <span className="break-all">
                  Verified download: <code>{readyDownload.path}</code>
                </span>
                <span className="break-all">
                  Size {formatBytes(readyDownload.sizeBytes)} · SHA-256{" "}
                  <code>{readyDownload.sha256}</code>
                </span>
                <span>
                  Nothing was installed or executed automatically. This preview build is unsigned;
                  verify the checksum before running the installer.
                </span>
              </div>
              <ol className="flex list-decimal flex-col gap-1 pl-4 text-[10.5px] leading-relaxed text-muted-foreground">
                {readyDownload.instructions.map((instruction) => (
                  <li key={instruction}>{instruction}</li>
                ))}
              </ol>
              <div className="flex flex-wrap items-center gap-2">
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => void revealDownloaded()}
                  disabled={!api?.live}
                >
                  <FolderOpen size={13} aria-hidden="true" />
                  Show downloaded file
                </Button>
                {availableRelease && availableRelease.tag === readyDownload.tag ? (
                  <>
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() => void openReleaseLink(availableRelease.releaseNotesUrl)}
                      disabled={!api?.live}
                    >
                      <ExternalLink aria-hidden="true" size={12} />
                      Release notes
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() => void openReleaseLink(availableRelease.checksumsUrl)}
                      disabled={!api?.live}
                    >
                      <ExternalLink aria-hidden="true" size={12} />
                      SHA256SUMS
                    </Button>
                  </>
                ) : null}
              </div>
            </div>
          ) : null}

          {!checkOutcome && !readyDownload && !checkingUpdates && !updateError ? (
            <p className="text-[10.5px] text-muted-foreground">
              No update check has been run in this session. Click Check for updates to ask the
              GitHub release list for the latest published preview.
            </p>
          ) : null}
        </div>
      </section>

      {/* Diagnostics support */}
      <section className={section}>
        <header className={sectionHead}>
          <h2 className={sectionTitle}>Diagnostics support</h2>
        </header>
        <Separator />
        <div className="flex min-h-14 items-center gap-3 px-3 py-2">
          <p className="min-w-0 flex-1 text-[10.5px] text-muted-foreground">
            Review a sanitized preview of the latest application log before saving it. Nothing is uploaded.
          </p>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void previewLogs()}
            disabled={!api?.live || logPreviewBusy}
            title={!api?.live ? "Requires the desktop runtime" : undefined}
          >
            <Download size={13} aria-hidden="true" />
            {logPreviewBusy ? "Preparing…" : "Review logs"}
          </Button>
        </div>
        {logMessage ? (
          <Alert
            className="rounded-none border-x-0 border-b-0 border-t border-line bg-transparent px-3 py-2 text-[10px]"
          >
            <AlertDescription className="text-[10px] text-muted-foreground">
              {logMessage}
            </AlertDescription>
          </Alert>
        ) : null}
      </section>

      {/* Log preview dialog */}
      <Dialog open={!!logPreview} onOpenChange={(open) => { if (!open) void discardLogPreview(); }}>
        <DialogContent className="max-h-[min(760px,90vh)] max-w-[860px] flex flex-col overflow-hidden p-0">
          <DialogHeader className="px-4 pt-4 pb-3">
            <DialogTitle>Review log export</DialogTitle>
            {logPreview ? (
              <DialogDescription className="truncate font-mono text-[10px]">
                {logPreview.fileName}
              </DialogDescription>
            ) : null}
          </DialogHeader>
          {logPreview ? (
            <>
              <div className="flex flex-wrap gap-x-4 gap-y-1 border-y border-line bg-raised/40 px-4 py-2 text-[10px] text-muted-foreground">
                <span>Source {(logPreview.sourceSizeBytes / 1024).toFixed(1)} KB</span>
                <span>Export {(logPreview.includedSizeBytes / 1024).toFixed(1)} KB</span>
                <span>{logPreview.includedLines} lines included</span>
                {logPreview.omittedLines > 0 ? <span>{logPreview.omittedLines} lines omitted</span> : null}
                <span>Modified {new Date(logPreview.modifiedAtUnixSeconds * 1000).toLocaleString()}</span>
              </div>
              <ScrollArea className="flex-1 px-4 py-3">
                <pre className="log-preview-content whitespace-pre-wrap break-words font-mono text-[10px] leading-relaxed text-muted-foreground">
                  {logPreview.content || "The latest log has no exportable lines."}
                </pre>
              </ScrollArea>
              <div className="border-t border-line bg-raised/30 px-4 py-3">
                <p className="text-[10px] leading-relaxed text-muted-foreground">
                  This exact preview is the file that will be saved. Credential-like values are
                  redacted ({logPreview.redactedValues} value(s)). Only recent application log lines
                  are included; source files, API bodies, database results, and uploads are excluded.
                </p>
                {logMessage ? (
                  <Alert
                    variant="destructive"
                    className="mt-2 border-0 bg-transparent p-0 text-[10px]"
                  >
                    <AlertDescription className="text-[10px] text-destructive">
                      {logMessage}
                    </AlertDescription>
                  </Alert>
                ) : null}
              </div>
            </>
          ) : null}
          <DialogFooter>
            <Button variant="secondary" size="sm" onClick={() => void discardLogPreview()}>
              Cancel
            </Button>
            <Button size="sm" onClick={() => void exportLogs()}>
              <Download size={12} aria-hidden="true" />
              Save this preview
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      {/* Privacy boundary */}
      <section className={section}>
        <header className={sectionHead}>
          <h2 className={sectionTitle}>Privacy boundary</h2>
        </header>
        <Separator />
        <div className="privacy-columns grid grid-cols-2 gap-px bg-line max-[800px]:grid-cols-1">
          <div className="privacy-col bg-surface p-3">
            <h3 className="mb-2 flex items-center gap-1.5 text-[10px] font-semibold tracking-wide text-success uppercase">
              <Check size={12} aria-hidden="true" />
              Used locally
            </h3>
            <ul className="flex list-none flex-col gap-1.5 text-[10.5px] leading-relaxed text-muted-foreground">
              <li>Language diagnostics and rule codes</li>
              <li>Git branch, upstream, and change counts</li>
              <li>Changed file paths and project metadata</li>
              <li>Active file path and language identifier</li>
              <li>Source files you explicitly preview, read on demand and never stored</li>
            </ul>
          </div>
          <div className="privacy-col bg-surface p-3">
            <h3 className="mb-2 flex items-center gap-1.5 text-[10px] font-semibold tracking-wide text-destructive uppercase">
              <X size={12} aria-hidden="true" />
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
          <LockKeyhole size={14} aria-hidden="true" className="mt-px shrink-0 text-success" />
          <p>
            The connector sends metadata to the local Rust core over an authenticated named pipe or
            Unix domain socket. Source previews are read directly from a registered project root, only
            for the file you select, and are refused for sensitive paths, dependency/build directories,
            symlinks outside the project, binaries, and files over 1 MB. Nothing is uploaded or persisted.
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
      <span className="info-label w-[104px] shrink-0 text-[10px] text-faint">{label}</span>
      <code
        className="info-value min-w-0 flex-1 truncate font-mono text-[10.5px] text-foreground"
        title={value}
      >
        {value}
      </code>
      {copyLabel && onCopy ? (
        <Button
          variant="ghost"
          size="icon-sm"
          className="copy-button text-faint"
          onClick={() => void onCopy(copyLabel, value)}
          aria-label={`Copy ${label}`}
          title={`Copy ${label}`}
        >
          {copied === copyLabel ? (
            <Check size={12} aria-hidden="true" />
          ) : (
            <Copy size={12} aria-hidden="true" />
          )}
        </Button>
      ) : null}
    </div>
  );
}

function capitalize(value: string): string {
  if (!value) return value;
  return `${value[0].toUpperCase()}${value.slice(1)}`;
}

function platformLabel(platform: string): string {
  switch (platform) {
    case "windows-x86_64":
      return "Windows x86_64";
    case "linux-x86_64":
      return "Linux x86_64";
    case "macos-arm64":
      return "macOS Apple Silicon";
    case "macos-x86_64":
      return "macOS Intel";
    default:
      return platform === "unsupported" ? "Unsupported platform" : platform;
  }
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 KB";
  if (bytes >= 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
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
      <span className="info-label w-[104px] shrink-0 text-[10px] text-faint">{label}</span>
      <span
        className={cn(
          "info-value min-w-0 flex-1 truncate text-[10.5px]",
          mono ? "font-mono" : ""
        )}
      >
        {value}
      </span>
    </div>
  );
}
