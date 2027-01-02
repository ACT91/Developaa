import {
  CircleStop,
  Clock3,
  Database,
  Download,
  FolderTree,
  KeyRound,
  ListTree,
  Play,
  Plus,
  RefreshCw,
  Save,
  Trash2,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";

import { useConfirmDialog } from "../components/ConfirmDialogProvider";
import { EmptyState } from "../components/EmptyState";
import { ErrorState } from "../components/ErrorState";
import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { Alert, AlertDescription } from "../components/ui/alert";
import { Badge } from "../components/ui/badge";
import { Spinner } from "../components/ui/spinner";
import { Button } from "../components/ui/button";
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "../components/ui/collapsible";
import { Input } from "../components/ui/input";
import { Label } from "../components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "../components/ui/select";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "../components/ui/table";
import { Textarea } from "../components/ui/textarea";
import { relativeTime } from "../lib/format";
import type {
  DatabaseConnectionProfile,
  DatabaseDriver,
  DatabaseHistoryEntry,
  DatabaseQueryResult,
  DatabaseSchemaSnapshot,
  DatabaseSecretStatus,
} from "../lib/types";
import { cn } from "../lib/utils";
import { recentProject } from "../lib/workspace";
import { useDevelopaa } from "../state/DevelopaaProvider";

const field =
  "min-w-0 h-7 rounded border border-line bg-raised px-2 text-[11px] text-foreground outline-none focus:border-primary disabled:opacity-50";
const iconButton =
  "grid size-6 shrink-0 place-items-center rounded text-muted-foreground hover:bg-overlay hover:text-foreground disabled:pointer-events-none disabled:opacity-40";

const DRIVER_ORDER: DatabaseDriver[] = ["postgresql", "mysql", "sqlite"];

const DRIVER_LABELS: Record<DatabaseDriver, string> = {
  postgresql: "PostgreSQL",
  mysql: "MySQL",
  sqlite: "SQLite",
};

const DRIVER_DEFAULT_URLS: Record<DatabaseDriver, string> = {
  postgresql: "postgresql://postgres@localhost:5432/postgres",
  mysql: "mysql://root@localhost:3306/app",
  sqlite: "",
};

const DRIVER_URL_PLACEHOLDERS: Record<DatabaseDriver, string> = {
  postgresql: "postgresql://user@localhost:5432/database",
  mysql: "mysql://user@localhost:3306/database",
  sqlite: "sqlite:///home/me/app.db or sqlite:///C:/data/app.db",
};

const DEFAULT_QUERIES: Record<DatabaseDriver, string> = {
  postgresql:
    "SELECT table_schema, table_name\nFROM information_schema.tables\nWHERE table_schema NOT IN ('pg_catalog', 'information_schema')\nORDER BY table_schema, table_name\nLIMIT 100;",
  mysql:
    "SELECT table_schema, table_name\nFROM information_schema.tables\nWHERE table_schema = DATABASE()\nORDER BY table_name\nLIMIT 100;",
  sqlite:
    "SELECT name, type\nFROM sqlite_schema\nWHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite_%'\nORDER BY name\nLIMIT 100;",
};

const DEFAULT_QUERY_VALUES = new Set(Object.values(DEFAULT_QUERIES));

let idCounter = 0;

function newProfileId(): string {
  idCounter += 1;
  return `profile_${Date.now().toString(36)}_${idCounter.toString(36)}_${Math.random()
    .toString(36)
    .slice(2, 8)}`;
}

function messageOf(caught: unknown): string {
  return caught instanceof Error ? caught.message : String(caught);
}

function driverLabel(driver: DatabaseDriver): string {
  return DRIVER_LABELS[driver];
}

function isDefaultQuery(value: string): boolean {
  return value.trim().length === 0 || DEFAULT_QUERY_VALUES.has(value);
}

function quoteIdentifier(value: string, driver: DatabaseDriver): string {
  if (driver === "mysql") {
    return `\`${value.replaceAll("`", "``")}\``;
  }
  return `"${value.replaceAll('"', '""')}"`;
}

function tableQuery(
  namespace: string,
  table: string,
  driver: DatabaseDriver
): string {
  return `SELECT *\nFROM ${quoteIdentifier(namespace, driver)}.${quoteIdentifier(
    table,
    driver
  )}\nLIMIT 100;`;
}

function tableCount(snapshot: DatabaseSchemaSnapshot | null): number {
  return (
    snapshot?.namespaces.reduce(
      (total, namespace) => total + namespace.tables.length,
      0
    ) ?? 0
  );
}

export function DatabaseView() {
  const {
    dashboard,
    api,
    loading: dashboardLoading,
    error: dashboardError,
    refresh,
    addProject,
  } = useDevelopaa();
  const { confirm } = useConfirmDialog();
  const projects = dashboard?.projects ?? [];
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [profiles, setProfiles] = useState<DatabaseConnectionProfile[]>([]);
  const [history, setHistory] = useState<DatabaseHistoryEntry[]>([]);
  const [activeProfileId, setActiveProfileId] = useState<string | null>(null);
  const [dirty, setDirty] = useState(false);
  const [secretStatuses, setSecretStatuses] = useState<DatabaseSecretStatus[]>(
    []
  );
  const [secretInput, setSecretInput] = useState("");
  const [loading, setLoading] = useState(false);
  const [loaded, setLoaded] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [cancelPending, setCancelPending] = useState(false);
  const [reloadToken, setReloadToken] = useState(0);
  const [query, setQuery] = useState(DEFAULT_QUERIES.postgresql);
  const [result, setResult] = useState<DatabaseQueryResult | null>(null);
  const [schema, setSchema] = useState<DatabaseSchemaSnapshot | null>(null);

  const syncQueryToDriver = useCallback((driver: DatabaseDriver) => {
    setQuery((current) =>
      isDefaultQuery(current) ? DEFAULT_QUERIES[driver] : current
    );
  }, []);

  const selected = useMemo(
    () =>
      projects.find((project) => project.id === selectedId) ??
      recentProject(projects) ??
      projects[0],
    [projects, selectedId]
  );
  const selectedWorkspaceId = selected?.id ?? null;
  const activeProfile =
    profiles.find((profile) => profile.id === activeProfileId) ??
    profiles[0] ??
    null;
  const activeSecretStored =
    activeProfile !== null &&
    secretStatuses.some(
      (status) => status.profileId === activeProfile.id && status.present
    );

  const refreshSecretStatuses = useCallback(
    async (workspaceId: string) => {
      if (!api) {
        return;
      }
      setSecretStatuses(await api.getDatabaseSecretStatus(workspaceId));
    },
    [api]
  );

  useEffect(() => {
    setProfiles([]);
    setHistory([]);
    setActiveProfileId(null);
    setDirty(false);
    setSecretStatuses([]);
    setSecretInput("");
    setQuery(DEFAULT_QUERIES.postgresql);
    setResult(null);
    setSchema(null);
    setError(null);
    setNotice(null);
    setLoadError(null);
    setBusy(null);
    setCancelPending(false);
    if (!api || !selectedWorkspaceId) {
      setLoading(false);
      setLoaded(false);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setLoaded(false);
    void (async () => {
      try {
        const state = await api.getDatabaseWorkspace(selectedWorkspaceId);
        if (cancelled) {
          return;
        }
        setProfiles(state.profiles);
        setHistory(state.history);
        setActiveProfileId(state.profiles[0]?.id ?? null);
        syncQueryToDriver(state.profiles[0]?.driver ?? "postgresql");
        setLoaded(true);
        try {
          await refreshSecretStatuses(selectedWorkspaceId);
        } catch (caught) {
          if (!cancelled) {
            setError(
              `Could not read the operating system credential store status: ${messageOf(
                caught
              )}`
            );
          }
        }
      } catch (caught) {
        if (!cancelled) {
          setLoadError(messageOf(caught));
        }
      } finally {
        if (!cancelled) {
          setLoading(false);
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [
    api,
    selectedWorkspaceId,
    reloadToken,
    refreshSecretStatuses,
    syncQueryToDriver,
  ]);

  const editProfiles = useCallback(
    (updater: (current: DatabaseConnectionProfile[]) => DatabaseConnectionProfile[]) => {
      setProfiles(updater);
      setDirty(true);
      setError(null);
      setNotice(null);
      setResult(null);
      setSchema(null);
    },
    []
  );

  const changeWorkspace = async (next: string) => {
    if (next === selectedWorkspaceId) {
      return;
    }
    if (
      dirty &&
      !(await confirm({
        title: "Discard unsaved changes?",
        description: "Discard unsaved database connection changes?",
        confirmLabel: "Discard changes",
        destructive: true,
      }))
    ) {
      return;
    }
    setSelectedId(next);
  };

  const addProfile = () => {
    const profile: DatabaseConnectionProfile = {
      id: newProfileId(),
      name: `Connection ${profiles.length + 1}`,
      driver: "postgresql",
      url: DRIVER_DEFAULT_URLS.postgresql,
    };
    editProfiles((current) => [...current, profile]);
    setActiveProfileId(profile.id);
    setSecretInput("");
    syncQueryToDriver(profile.driver);
  };

  const removeProfile = (profileId: string) => {
    const index = profiles.findIndex((profile) => profile.id === profileId);
    const remaining = profiles.filter((profile) => profile.id !== profileId);
    setProfiles(remaining);
    setDirty(true);
    setError(null);
    setNotice(null);
    setResult(null);
    setSchema(null);
    if (activeProfileId === profileId) {
      const next = remaining[Math.min(index, Math.max(remaining.length - 1, 0))];
      setActiveProfileId(next?.id ?? null);
      setSecretInput("");
    }
  };

  const updateProfile = (
    profileId: string,
    patch: Partial<DatabaseConnectionProfile>
  ) => {
    editProfiles((current) =>
      current.map((profile) =>
        profile.id === profileId ? { ...profile, ...patch } : profile
      )
    );
    setSecretInput("");
  };

  const changeDriver = (profileId: string, driver: DatabaseDriver) => {
    updateProfile(profileId, {
      driver,
      url: DRIVER_DEFAULT_URLS[driver],
    });
    syncQueryToDriver(driver);
  };

  const selectProfile = (profileId: string) => {
    const profile = profiles.find((item) => item.id === profileId);
    setActiveProfileId(profileId);
    if (profile) {
      syncQueryToDriver(profile.driver);
    }
    setSecretInput("");
    setResult(null);
    setSchema(null);
    setError(null);
    setNotice(null);
  };

  const saveProfiles = async () => {
    if (!api || !selected) {
      return;
    }
    setBusy("save");
    setError(null);
    setNotice(null);
    try {
      const saved = await api.saveDatabaseWorkspace(selected.id, profiles);
      setProfiles(saved.profiles);
      setHistory(saved.history);
      setActiveProfileId(
        (current) =>
          saved.profiles.find((profile) => profile.id === current)?.id ??
          saved.profiles[0]?.id ??
          null
      );
      setDirty(false);
      setSecretInput("");
      setResult(null);
      setSchema(null);
      try {
        await refreshSecretStatuses(selected.id);
      } catch (caught) {
        setError(
          `Connection profiles were saved, but credential-store status could not be read: ${messageOf(
            caught
          )}`
        );
        return;
      }
      setNotice(
        "Saved connection profiles. PostgreSQL and MySQL passwords stay in the operating system credential store."
      );
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  const discardProfiles = async () => {
    if (!api || !selected) {
      return;
    }
    setBusy("load");
    setError(null);
    setNotice(null);
    try {
      const state = await api.getDatabaseWorkspace(selected.id);
      setProfiles(state.profiles);
      setHistory(state.history);
      const reloaded =
        state.profiles.find((profile) => profile.id === activeProfileId) ??
        state.profiles[0] ??
        null;
      setActiveProfileId(reloaded?.id ?? null);
      if (reloaded) {
        syncQueryToDriver(reloaded.driver);
      }
      setDirty(false);
      setSecretInput("");
      setResult(null);
      setSchema(null);
      try {
        await refreshSecretStatuses(selected.id);
      } catch (caught) {
        setError(
          `Profiles were reloaded, but credential-store status could not be read: ${messageOf(
            caught
          )}`
        );
        return;
      }
      setNotice("Discarded unsaved connection changes.");
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  const storePassword = async () => {
    if (!api || !selected || !activeProfile || dirty) {
      return;
    }
    if (secretInput.length === 0) {
      setError("Enter a password before storing it.");
      return;
    }
    setBusy("password");
    setError(null);
    setNotice(null);
    try {
      await api.setDatabaseSecret(selected.id, activeProfile.id, secretInput);
      setSecretInput("");
      await refreshSecretStatuses(selected.id);
      setNotice("Password stored in the operating system credential store.");
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  const removePassword = async () => {
    if (!api || !selected || !activeProfile || dirty) {
      return;
    }
    setBusy("password");
    setError(null);
    setNotice(null);
    try {
      await api.clearDatabaseSecret(selected.id, activeProfile.id);
      await refreshSecretStatuses(selected.id);
      setNotice("Password removed from the operating system credential store.");
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  const loadSchema = async () => {
    if (!api || !selected || !activeProfile || dirty) {
      return;
    }
    setBusy("schema");
    setError(null);
    setNotice(null);
    try {
      setSchema(await api.inspectDatabaseSchema(selected.id, activeProfile.id));
    } catch (caught) {
      setSchema(null);
      setError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  const runQuery = async () => {
    if (!api || !selected || !activeProfile || dirty) {
      return;
    }
    if (query.trim().length === 0) {
      setError("Enter a read-only SQL query.");
      return;
    }
    setBusy("query");
    setCancelPending(false);
    setError(null);
    setNotice(null);
    setResult(null);
    try {
      const outcome = await api.runDatabaseQuery(
        selected.id,
        activeProfile.id,
        query
      );
      setHistory(outcome.state.history);
      setResult(outcome.result);
      if (outcome.cancelled) {
        setError(null);
        setNotice(
          "Query cancelled before completion. The cancelled attempt is recorded in local history."
        );
      } else if (outcome.error) {
        setNotice(null);
        setError(outcome.error);
      } else {
        setNotice(null);
      }
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setBusy(null);
      setCancelPending(false);
    }
  };

  const cancelQuery = async () => {
    if (
      !api ||
      !selected ||
      !activeProfile ||
      busy !== "query" ||
      cancelPending
    ) {
      return;
    }
    setCancelPending(true);
    setError(null);
    setNotice(null);
    try {
      const outcome = await api.cancelDatabaseQuery(
        selected.id,
        activeProfile.id
      );
      if (outcome.requested) {
        setNotice("Cancellation requested for the running query.");
      } else {
        setCancelPending(false);
        setNotice(
          "The query finished before the cancellation request was applied."
        );
      }
    } catch (caught) {
      setCancelPending(false);
      setError(`Could not cancel the running query: ${messageOf(caught)}`);
    }
  };

  const clearHistory = async () => {
    if (!api || !selected) {
      return;
    }
    if (
      !(await confirm({
        title: "Clear query history?",
        description: "Clear the saved query history for this workspace?",
        confirmLabel: "Clear history",
        destructive: true,
      }))
    ) {
      return;
    }
    setBusy("history");
    setError(null);
    setNotice(null);
    try {
      const state = await api.clearDatabaseHistory(selected.id);
      setHistory(state.history);
      setNotice("Cleared the saved query history for this workspace.");
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  const exportResult = async (format: "csv" | "json") => {
    if (!api || !result) {
      return;
    }
    setBusy("export");
    setError(null);
    setNotice(null);
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const path = await save({
        title: `Export query result as ${format.toUpperCase()}`,
        defaultPath: `developaa-query-result.${format}`,
        filters: [
          {
            name: format === "csv" ? "CSV file" : "JSON file",
            extensions: [format],
          },
        ],
      });
      if (!path) {
        return;
      }
      const summary = await api.exportDatabaseResult(
        path.toString(),
        format,
        result
      );
      setNotice(
        `Exported ${summary.rows} ${
          summary.rows === 1 ? "row" : "rows"
        } as ${summary.format.toUpperCase()} (${summary.bytes} bytes). Connection details and the query text are excluded.`
      );
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  if (!dashboard) {
    return (
      <div className="page p-3">
        <h1 className="sr-only">Database inspector</h1>
        {dashboardError ? (
          <ErrorState
            title="Could not load database workspaces"
            message={dashboardError}
            onRetry={refresh}
          />
        ) : dashboardLoading ? (
          <LoadingState label="Loading database inspector…" />
        ) : (
          <ErrorState
            title="Database inspector unavailable"
            message="No workspace data is available from the local runtime."
            onRetry={refresh}
          />
        )}
      </div>
    );
  }

  if (projects.length === 0) {
    return (
      <div className="page mx-auto w-full max-w-[1400px] p-3">
        <h1 className="sr-only">Database inspector</h1>
        <EmptyState
          variant="page"
          icon={FolderTree}
          title="No workspaces registered"
          description={
            api?.live
              ? "Database connection profiles, schema snapshots, and query history are scoped to a registered workspace. Add a project to start inspecting a database."
              : "The desktop runtime is required to register a workspace and use the database inspector."
          }
          action={
            api?.live ? (
              <Button size="sm" onClick={() => void addProject()}>
                Add project
              </Button>
            ) : undefined
          }
        />
      </div>
    );
  }

  const controlsDisabled = !api?.live || busy !== null || loading;
  const queryDisabled =
    !api?.live ||
    busy !== null ||
    loading ||
    !loaded ||
    dirty ||
    !activeProfile;
  const canManageSecret =
    api?.live && loaded && !dirty && activeProfile !== null && busy === null;

  return (
    <div className="page mx-auto flex w-full max-w-[1600px] flex-col gap-3 px-[18px] pt-[14px] pb-[22px]">
      <header className="flex flex-wrap items-end justify-between gap-3">
        <div className="min-w-0">
          <h1 className="text-[15px] font-semibold tracking-tight">
            Database inspector
          </h1>
          <p className="mt-0.5 text-[11px] text-muted-foreground">
            Read-only PostgreSQL, MySQL, and SQLite queries. Profiles and history
            stay in the local engine; PostgreSQL and MySQL passwords live in the
            operating system credential store.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          {dirty ? <Badge variant="warning">Unsaved changes</Badge> : null}
          <Label
            className="text-[10px] font-normal text-muted-foreground"
            htmlFor="database-workspace"
          >
            Workspace
          </Label>
          <Select
            value={selectedWorkspaceId ?? undefined}
            onValueChange={changeWorkspace}
            disabled={controlsDisabled}
          >
            <SelectTrigger
              id="database-workspace"
              className="h-7 max-w-[260px] min-w-0 rounded-[4px] border-line bg-surface px-2 text-[11px] text-foreground"
            >
              <SelectValue placeholder="Select workspace" />
            </SelectTrigger>
            <SelectContent>
              {projects.map((project) => (
                <SelectItem
                  key={project.id}
                  value={project.id}
                  className="text-[11px]"
                >
                  {project.name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          <Button
            type="button"
            variant="secondary"
            onClick={() => void discardProfiles()}
            disabled={!dirty || controlsDisabled}
          >
            <RefreshCw aria-hidden="true" size={12} /> Discard
          </Button>
          <Button
            type="button"
            onClick={() => void saveProfiles()}
            disabled={!dirty || controlsDisabled}
          >
            <Save aria-hidden="true" size={12} /> {busy === "save" ? "Saving…" : "Save profiles"}
          </Button>
        </div>
      </header>

      {!api?.live ? (
        <Alert variant="warning">
          <AlertDescription className="text-[11px]">
            Database Inspector requires the desktop application.
          </AlertDescription>
        </Alert>
      ) : null}
      {error ? (
        <div className="flex flex-wrap items-center gap-3">
          <Alert variant="destructive" className="min-w-0 flex-1">
            <AlertDescription className="text-[11px]">{error}</AlertDescription>
          </Alert>
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => setError(null)}
          >
            Dismiss
          </Button>
        </div>
      ) : null}
      {notice ? (
        <Alert variant="success">
          <AlertDescription className="text-[11px]">{notice}</AlertDescription>
        </Alert>
      ) : null}

      {!api?.live ? (
        <Panel title="Database workspace">
          <p className="text-[11px] leading-relaxed text-muted-foreground">
            Open Developaa as a desktop application to save connection
            profiles, store passwords in the operating system credential store,
            inspect schemas, and run explicit read-only queries. The browser
            preview cannot connect to a database.
          </p>
        </Panel>
      ) : loading && !loaded ? (
        <Panel>
          <LoadingState label="Loading database workspace…" />
        </Panel>
      ) : loadError ? (
        <Panel title="Database workspace unavailable">
          <div className="flex flex-wrap items-center gap-3">
            <p className="min-w-0 flex-1 text-[11px] text-destructive">
              {loadError}
            </p>
            <Button
              type="button"
              variant="secondary"
              onClick={() => setReloadToken((value) => value + 1)}
            >
              <RefreshCw aria-hidden="true" size={12} /> Retry
            </Button>
          </div>
        </Panel>
      ) : (
        <div className="grid grid-cols-[290px_minmax(0,1fr)_300px] gap-3 max-[1350px]:grid-cols-1">
          <div className="flex min-w-0 flex-col gap-3">
            <Panel
              title="Connections"
              meta={`${profiles.length}`}
              action={
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
                  className={iconButton}
                  onClick={addProfile}
                  disabled={controlsDisabled}
                  aria-label="Add connection profile"
                  title="Add connection profile"
                >
                  <Plus aria-hidden="true" size={12} />
                </Button>
              }
            >
              {profiles.length === 0 ? (
                <EmptyState
                  icon={Database}
                  title="No saved connections."
                  description="Add a connection profile to inspect a local or reachable database."
                  action={
                    <Button
                      type="button"
                      variant="secondary"
                      size="sm"
                      onClick={addProfile}
                      disabled={controlsDisabled}
                    >
                      <Plus aria-hidden="true" size={11} /> New connection
                    </Button>
                  }
                />
              ) : (
                <div className="flex flex-col gap-1">
                  {profiles.map((profile) => {
                    const stored = secretStatuses.some(
                      (status) =>
                        status.profileId === profile.id && status.present
                    );
                    return (
                      <div
                        key={profile.id}
                        className={cn(
                          "flex items-center gap-1 rounded border px-1.5 py-1",
                          profile.id === activeProfile?.id
                            ? "border-line-strong bg-overlay"
                            : "border-transparent hover:bg-raised"
                        )}
                      >
                        <Button
                          type="button"
                          variant="ghost"
                          size="sm"
                          className="flex h-auto min-w-0 flex-1 items-center justify-start gap-1.5 rounded-none p-0 text-left text-[10.5px] font-normal whitespace-normal hover:bg-transparent"
                          onClick={() => selectProfile(profile.id)}
                          title={`Use ${profile.name || "untitled connection"}`}
                        >
                          <span className="contents">
                            <Database aria-hidden="true"
                              size={11}
                              className="shrink-0 text-muted-foreground"
                            />
                          </span>
                          <span className="min-w-0 flex-1">
                            <span className="block truncate text-[10.5px] text-foreground">
                              {profile.name || "Untitled connection"}
                            </span>
                            <span className="flex items-center gap-1 text-[9px] text-muted-foreground">
                              {driverLabel(profile.driver)}
                              {stored ? (
                                <>
                                  <KeyRound aria-hidden="true" size={8} /> stored
                                </>
                              ) : null}
                            </span>
                          </span>
                        </Button>
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon-xs"
                          className={iconButton}
                          onClick={() => removeProfile(profile.id)}
                          disabled={controlsDisabled}
                          aria-label={`Remove ${profile.name || "connection"}`}
                          title="Remove connection profile"
                        >
                          <Trash2 aria-hidden="true" size={11} />
                        </Button>
                      </div>
                    );
                  })}
                </div>
              )}
              <p className="mt-2 text-[9.5px] leading-relaxed text-muted-foreground">
                Removing a profile, or switching it to SQLite, deletes its
                stored password when you save the connection list.
              </p>
            </Panel>

            {activeProfile ? (
              <Panel
                title="Connection details"
                meta={driverLabel(activeProfile.driver)}
              >
                <div className="flex flex-col gap-2">
                  <div className="flex flex-col gap-1 text-[10px] text-muted-foreground">
                    <Label
                      htmlFor="database-profile-name"
                      className="text-[10px] font-normal"
                    >
                      Name
                    </Label>
                    <Input
                      id="database-profile-name"
                      className={field}
                      value={activeProfile.name}
                      onChange={(event) =>
                        updateProfile(activeProfile.id, {
                          name: event.target.value,
                        })
                      }
                      disabled={controlsDisabled}
                      aria-label="Connection profile name"
                    />
                  </div>
                  <div className="flex flex-col gap-1 text-[10px] text-muted-foreground">
                    <Label
                      htmlFor="database-profile-driver"
                      className="text-[10px] font-normal"
                    >
                      Driver
                    </Label>
                    <Select
                      value={activeProfile.driver}
                      onValueChange={(value) =>
                        changeDriver(
                          activeProfile.id,
                          value as DatabaseDriver
                        )
                      }
                      disabled={controlsDisabled}
                    >
                      <SelectTrigger
                        id="database-profile-driver"
                        aria-label="Database driver"
                        className={`${field} w-full justify-between`}
                      >
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        {DRIVER_ORDER.map((driver) => (
                          <SelectItem
                            key={driver}
                            value={driver}
                            className="text-[11px]"
                          >
                            {driverLabel(driver)}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  </div>
                  <div className="flex flex-col gap-1 text-[10px] text-muted-foreground">
                    <Label
                      htmlFor="database-profile-url"
                      className="text-[10px] font-normal"
                    >
                      Connection URL
                    </Label>
                    <Input
                      id="database-profile-url"
                      className={`${field} font-mono`}
                      value={activeProfile.url}
                      spellCheck={false}
                      onChange={(event) =>
                        updateProfile(activeProfile.id, {
                          url: event.target.value,
                        })
                      }
                      disabled={controlsDisabled}
                      placeholder={
                        DRIVER_URL_PLACEHOLDERS[activeProfile.driver]
                      }
                      aria-label={`${driverLabel(
                        activeProfile.driver
                      )} connection URL`}
                    />
                  </div>
                  <p className="text-[9.5px] leading-relaxed text-muted-foreground">
                    {activeProfile.driver === "sqlite"
                      ? "Enter an absolute local file path. The file is opened read-only. SQLite profiles cannot include credentials or use a stored password. Supported options: mode=ro, immutable, and cache."
                      : activeProfile.driver === "mysql"
                        ? "Do not include a password in the URL. Passwords are stored separately in the operating system credential store and only added in memory when connecting. Supported options: sslmode, charset, collation, timezone, statement-cache-capacity, and tls-sni-servername."
                        : "Do not include a password in the URL. Passwords are stored separately in the operating system credential store and are only added in memory when connecting."}
                  </p>
                  {activeProfile.driver !== "sqlite" ? (
                    <>
                      <div className="mt-1 flex items-center justify-between gap-2 border-t border-line pt-2">
                        <span className="text-[10px] text-muted-foreground">
                          Password
                        </span>
                        <Badge
                          variant={activeSecretStored ? "success" : "outline"}
                        >
                          {activeSecretStored ? "Stored" : "Not stored"}
                        </Badge>
                      </div>
                      <Input
                        type="password"
                        className={field}
                        value={secretInput}
                        autoComplete="new-password"
                        onChange={(event) =>
                          setSecretInput(event.target.value)
                        }
                        disabled={!canManageSecret}
                        placeholder={
                          dirty
                            ? "Save profile changes first"
                            : "Password for this connection"
                        }
                        aria-label="Database password"
                      />
                      <div className="flex flex-wrap gap-1.5">
                        <Button
                          type="button"
                          variant="secondary"
                          size="sm"
                          onClick={() => void storePassword()}
                          disabled={
                            !canManageSecret ||
                            busy !== null ||
                            secretInput.length === 0
                          }
                        >
                          <KeyRound aria-hidden="true" size={11} /> Store password
                        </Button>
                        <Button
                          type="button"
                          variant="secondary"
                          size="sm"
                          onClick={() => void removePassword()}
                          disabled={
                            !canManageSecret ||
                            busy !== null ||
                            !activeSecretStored
                          }
                        >
                          Remove stored password
                        </Button>
                      </div>
                      {dirty ? (
                        <p className="text-[9.5px] text-warning">
                          Save or discard profile changes before storing or
                          removing a password.
                        </p>
                      ) : null}
                    </>
                  ) : null}
                </div>
              </Panel>
            ) : null}

            <Panel
              title="Schema"
              meta={
                schema
                  ? `${tableCount(schema)} tables · ${schema.durationMs} ms`
                  : "Not loaded"
              }
              action={
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
                  className={iconButton}
                  onClick={() => void loadSchema()}
                  disabled={queryDisabled || busy === "schema"}
                  aria-label="Load database schema"
                  title="Load database schema"
                >
                  {busy === "schema" ? (
                    <Spinner className="size-3" />
                  ) : (
                    <RefreshCw aria-hidden="true" size={12} />
                  )}
                </Button>
              }
            >
              {!activeProfile ? (
                <p className="text-[10.5px] text-muted-foreground">
                  Select a connection to inspect its schema.
                </p>
              ) : !schema ? (
                <EmptyState
                  icon={ListTree}
                  title="Schema inspection is an explicit connection."
                  description="Load the schema to inspect namespaces, tables, and columns for the active connection."
                  action={
                    <Button
                      type="button"
                      variant="secondary"
                      size="sm"
                      onClick={() => void loadSchema()}
                      disabled={queryDisabled}
                    >
                      {busy === "schema" ? "Loading…" : "Load schema"}
                    </Button>
                  }
                />
              ) : schema.namespaces.length === 0 ? (
                <EmptyState
                  icon={ListTree}
                  title="No user tables or views were returned."
                  description="The active schema contains no inspectable tables or views."
                />
              ) : (
                <div className="max-h-[42vh] overflow-auto pr-1">
                  {schema.namespaces.map((namespace) => (
                    <div key={namespace.name} className="mb-2">
                      <div className="mb-1 flex items-center gap-1 text-[10px] font-medium text-foreground">
                        <Database aria-hidden="true" size={10} className="text-muted-foreground" />
                        <span className="truncate">{namespace.name}</span>
                        <span className="text-[9px] font-normal text-muted-foreground">
                          {namespace.tables.length}
                        </span>
                      </div>
                      <div className="flex flex-col gap-0.5">
                        {namespace.tables.map((table) => (
                          <Collapsible
                            key={`${namespace.name}.${table.name}`}
                            className="rounded border border-line/70 bg-raised/40"
                          >
                            <CollapsibleTrigger asChild>
                              <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                className="flex h-auto w-full items-center justify-start gap-1 rounded-none px-1.5 py-1 text-[10px] font-normal hover:bg-raised/60"
                              >
                                <span className="min-w-0 flex-1 truncate text-left">
                                  {table.name}
                                </span>
                                <span className="text-[8.5px] uppercase tracking-wide text-muted-foreground">
                                  {table.kind}
                                </span>
                              </Button>
                            </CollapsibleTrigger>
                            <CollapsibleContent>
                            <div className="border-t border-line/70 px-1.5 py-1">
                              <Button
                                type="button"
                                variant="link"
                                size="xs"
                                className="mb-1 h-auto justify-start p-0 text-[9.5px] text-info hover:underline"
                                onClick={() => {
                                  setQuery(
                                    tableQuery(
                                      namespace.name,
                                      table.name,
                                      activeProfile?.driver ?? "postgresql"
                                    )
                                  );
                                  setResult(null);
                                  setError(null);
                                  setNotice(null);
                                }}
                              >
                                Insert SELECT for this table
                              </Button>
                              <div className="flex flex-col gap-0.5 border-l border-line pl-1.5">
                                {table.columns.map((column) => (
                                  <div
                                    key={column.name}
                                    className="flex min-w-0 items-baseline gap-1 text-[9px]"
                                  >
                                    <span className="truncate text-foreground">
                                      {column.name}
                                    </span>
                                    <span className="truncate text-muted-foreground">
                                      {column.dataType}
                                    </span>
                                    {column.nullable ? (
                                      <span className="text-faint">null</span>
                                    ) : null}
                                  </div>
                                ))}
                              </div>
                            </div>
                            </CollapsibleContent>
                          </Collapsible>
                        ))}
                      </div>
                    </div>
                  ))}
                  {schema.truncated ? (
                    <p className="text-[9px] text-warning">
                      Schema results were truncated at the inspector limit.
                    </p>
                  ) : null}
                </div>
              )}
            </Panel>
          </div>

          <div className="flex min-w-0 flex-col gap-3">
            <Panel
              title="Read-only query"
              meta="SELECT · WITH · EXPLAIN"
              action={
                <div className="flex items-center gap-1.5">
                  {busy === "query" ? (
                    <Button
                      type="button"
                      variant="secondary"
                      size="sm"
                      onClick={() => void cancelQuery()}
                      disabled={cancelPending}
                      title="Cancel the running query"
                    >
                      <CircleStop aria-hidden="true" size={11} />{" "}
                      {cancelPending ? "Cancelling…" : "Cancel"}
                    </Button>
                  ) : null}
                  <Button
                    type="button"
                    size="sm"
                    onClick={() => void runQuery()}
                    disabled={queryDisabled || query.trim().length === 0}
                  >
                    <Play aria-hidden="true" size={11} />{" "}
                    {busy === "query" ? "Running…" : "Run"}
                  </Button>
                </div>
              }
              flush
            >
              <Textarea
                className="min-h-40 resize-y rounded-none border-0 bg-transparent px-3 py-2 font-mono text-[11px] text-foreground shadow-none placeholder:text-faint focus-visible:border-0 focus-visible:ring-0"
                spellCheck={false}
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                aria-label="Read-only SQL query"
                placeholder="SELECT 1;"
              />
              <div className="flex flex-wrap items-center justify-between gap-2 border-t border-line px-3 py-2">
                <p className="text-[9.5px] text-muted-foreground">
                  Runs one read-only statement with a 15 second timeout and a
                  500 row display cap. Writes and migrations are not supported.
                  Cancel explicitly stops the active query (PostgreSQL
                  pg_cancel_backend, MySQL KILL QUERY, SQLite local interrupt).
                </p>
                {dirty ? (
                  <Badge variant="warning">Save profiles to run</Badge>
                ) : (
                  <Badge variant="outline">Read only</Badge>
                )}
              </div>
            </Panel>

            <Panel
              title="Results"
              meta={
                result
                  ? `${result.rows.length} rows · ${result.durationMs} ms${
                      result.truncated ? " · truncated" : ""
                    }`
                  : "No results"
              }
              action={
                result ? (
                  <div className="flex items-center gap-1">
                    <Button
                      type="button"
                      variant="secondary"
                      size="xs"
                      onClick={() => void exportResult("csv")}
                      disabled={busy !== null}
                      title="Export the displayed snapshot as CSV"
                    >
                      <Download aria-hidden="true" size={10} /> CSV
                    </Button>
                    <Button
                      type="button"
                      variant="secondary"
                      size="xs"
                      onClick={() => void exportResult("json")}
                      disabled={busy !== null}
                      title="Export the displayed snapshot as JSON"
                    >
                      <Download aria-hidden="true" size={10} /> JSON
                    </Button>
                  </div>
                ) : null
              }
              flush
            >
              {result ? (
                <div className="max-h-[55vh] overflow-auto">
                  {result.rows.length === 0 ? (
                    <p className="p-4 text-[11px] text-muted-foreground">
                      The query returned no rows.
                    </p>
                  ) : (
                    <Table className="border-collapse text-left text-[10px]">
                      <TableHeader className="sticky top-0 bg-raised">
                        <TableRow className="hover:bg-transparent">
                          {result.columns.map((column, index) => (
                            <TableHead
                              key={`${column}-${index}`}
                              className="h-auto border-b border-line px-2.5 py-2 text-[10px] font-semibold"
                            >
                              {column}
                            </TableHead>
                          ))}
                        </TableRow>
                      </TableHeader>
                      <TableBody>
                        {result.rows.map((row, rowIndex) => (
                          <TableRow
                            key={rowIndex}
                            className="border-b border-line/70 hover:bg-transparent"
                          >
                            {row.map((cell, index) => (
                              <TableCell
                                key={index}
                                className="max-w-72 truncate px-2.5 py-1.5 font-mono text-[10px]"
                                title={cell}
                              >
                                {cell}
                              </TableCell>
                            ))}
                          </TableRow>
                        ))}
                      </TableBody>
                    </Table>
                  )}
                  {result.truncated ? (
                    <p className="border-t border-line px-2.5 py-2 text-[9.5px] text-warning">
                      Showing the first 500 rows. The export contains this same
                      displayed snapshot.
                    </p>
                  ) : null}
                </div>
              ) : (
                <EmptyState
                  icon={Database}
                  title="Run an explicit read-only query to see results here."
                  description="Query results remain in this session and are never stored or uploaded."
                />
              )}
            </Panel>
          </div>

          <Panel
            title="History"
            meta={`${history.length}`}
            action={
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                className={iconButton}
                onClick={() => void clearHistory()}
                disabled={
                  controlsDisabled || busy === "history" || history.length === 0
                }
                aria-label="Clear query history"
                title="Clear query history"
              >
                <Trash2 aria-hidden="true" size={12} />
              </Button>
            }
          >
            {history.length === 0 ? (
              <EmptyState
                icon={Clock3}
                title="No queries recorded for this workspace."
                description="Run a read-only query to build the query history."
              />
            ) : (
              <div className="flex max-h-[62vh] flex-col gap-1 overflow-auto pr-1">
                {history.map((entry) => (
                  <Button
                    key={entry.id}
                    type="button"
                    variant="ghost"
                    size="sm"
                    className="h-auto min-w-0 w-full flex-col items-stretch justify-start gap-0 overflow-hidden rounded border border-line/70 bg-raised/40 px-2 py-1.5 text-left text-[10px] font-normal whitespace-normal hover:bg-overlay"
                    onClick={() => {
                      setQuery(entry.query);
                      setResult(null);
                      setError(null);
                      setNotice(null);
                    }}
                    title="Load this query into the editor"
                  >
                    <span className="flex items-center gap-1">
                      <Badge
                        variant={
                          entry.status === "succeeded"
                            ? "success"
                            : entry.status === "cancelled"
                              ? "warning"
                              : "destructive"
                        }
                      >
                        {entry.status}
                      </Badge>
                      <span className="min-w-0 flex-1 truncate text-[9.5px] text-muted-foreground">
                        {entry.profileName} · {driverLabel(entry.driver)}
                      </span>
                      <span
                        className="shrink-0 text-[9px] text-faint"
                        title={entry.recordedAt}
                      >
                        {relativeTime(entry.recordedAt)}
                      </span>
                    </span>
                    <span className="mt-1 line-clamp-2 block whitespace-pre-wrap break-words font-mono text-[9.5px] leading-relaxed text-foreground">
                      {entry.query}
                    </span>
                    <span className="mt-1 flex items-center gap-1 text-[9px] text-muted-foreground">
                      {entry.status === "succeeded" ? (
                        <>
                          <span>{entry.rowCount ?? 0} rows</span>
                          <span>·</span>
                          <span>{entry.durationMs ?? 0} ms</span>
                        </>
                      ) : entry.status === "cancelled" ? (
                        <span className="text-warning">
                          Cancelled
                          {entry.durationMs !== undefined
                            ? ` after ${entry.durationMs} ms`
                            : ""}
                        </span>
                      ) : (
                        <span className="line-clamp-2 break-words text-destructive">
                          {entry.error}
                        </span>
                      )}
                    </span>
                  </Button>
                ))}
              </div>
            )}
            <p className="mt-2 text-[9px] leading-relaxed text-muted-foreground">
              History is stored locally in the workspace. SQL text can contain
              literals you typed; clear it at any time.
            </p>
          </Panel>
        </div>
      )}
    </div>
  );
}
