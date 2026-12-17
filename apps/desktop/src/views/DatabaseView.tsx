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

import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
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
  "grid size-5 shrink-0 place-items-center rounded text-muted-foreground hover:bg-overlay hover:text-foreground disabled:pointer-events-none disabled:opacity-40";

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
  const { dashboard, api } = useDevelopaa();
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

  const changeWorkspace = (next: string) => {
    if (next === selectedWorkspaceId) {
      return;
    }
    if (
      dirty &&
      !window.confirm("Discard unsaved database connection changes?")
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
    if (!window.confirm("Clear the saved query history for this workspace?")) {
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

  if (projects.length === 0) {
    return (
      <div className="page mx-auto w-full max-w-[1400px] p-3">
        <div className="rounded-lg border border-line bg-surface px-4 py-10 text-center">
          <FolderTree
            size={22}
            strokeWidth={1.5}
            className="mx-auto text-faint"
          />
          <h2 className="mt-2 text-[13px] font-medium">
            No workspaces registered
          </h2>
          <p className="mx-auto mt-1 max-w-[440px] text-[11px] leading-relaxed text-muted-foreground">
            Database connection profiles, schema snapshots, and query history
            are scoped to a registered workspace. Add a project to start
            inspecting a database.
          </p>
        </div>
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
          <label
            className="text-[10px] text-muted-foreground"
            htmlFor="database-workspace"
          >
            Workspace
          </label>
          <select
            id="database-workspace"
            className="h-7 max-w-[260px] min-w-0 rounded-[4px] border border-line bg-surface px-2 text-[11px] text-foreground outline-none focus:border-line-strong disabled:opacity-50"
            value={selectedWorkspaceId ?? ""}
            onChange={(event) => changeWorkspace(event.target.value)}
            disabled={controlsDisabled}
          >
            {projects.map((project) => (
              <option key={project.id} value={project.id}>
                {project.name}
              </option>
            ))}
          </select>
          <Button
            type="button"
            variant="secondary"
            onClick={() => void discardProfiles()}
            disabled={!dirty || controlsDisabled}
          >
            <RefreshCw size={12} /> Discard
          </Button>
          <Button
            type="button"
            onClick={() => void saveProfiles()}
            disabled={!dirty || controlsDisabled}
          >
            <Save size={12} /> {busy === "save" ? "Saving…" : "Save profiles"}
          </Button>
        </div>
      </header>

      {!api?.live ? (
        <div
          role="alert"
          className="rounded border border-warning/30 bg-warning/5 p-3 text-[11px] text-warning"
        >
          Database Inspector requires the desktop application.
        </div>
      ) : null}
      {error ? (
        <div
          role="alert"
          className="rounded border border-destructive/30 bg-destructive/5 p-3 text-[11px] text-destructive"
        >
          {error}
        </div>
      ) : null}
      {notice ? (
        <div
          role="status"
          className="rounded border border-success/30 bg-success/5 p-3 text-[11px] text-success"
        >
          {notice}
        </div>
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
              <RefreshCw size={12} /> Retry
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
                <button
                  type="button"
                  className={iconButton}
                  onClick={addProfile}
                  disabled={controlsDisabled}
                  aria-label="Add connection profile"
                  title="Add connection profile"
                >
                  <Plus size={12} />
                </button>
              }
            >
              {profiles.length === 0 ? (
                <div className="rounded border border-dashed border-line px-3 py-6 text-center">
                  <Database
                    size={18}
                    strokeWidth={1.5}
                    className="mx-auto text-faint"
                  />
                  <p className="mt-2 text-[11px] text-muted-foreground">
                    No saved connections.
                  </p>
                  <Button
                    type="button"
                    variant="secondary"
                    size="sm"
                    className="mt-2"
                    onClick={addProfile}
                    disabled={controlsDisabled}
                  >
                    <Plus size={11} /> New connection
                  </Button>
                </div>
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
                        <button
                          type="button"
                          className="flex min-w-0 flex-1 items-center gap-1.5 text-left"
                          onClick={() => selectProfile(profile.id)}
                          title={`Use ${profile.name || "untitled connection"}`}
                        >
                          <Database
                            size={11}
                            className="shrink-0 text-muted-foreground"
                          />
                          <span className="min-w-0 flex-1">
                            <span className="block truncate text-[10.5px] text-foreground">
                              {profile.name || "Untitled connection"}
                            </span>
                            <span className="flex items-center gap-1 text-[9px] text-muted-foreground">
                              {driverLabel(profile.driver)}
                              {stored ? (
                                <>
                                  <KeyRound size={8} /> stored
                                </>
                              ) : null}
                            </span>
                          </span>
                        </button>
                        <button
                          type="button"
                          className={iconButton}
                          onClick={() => removeProfile(profile.id)}
                          disabled={controlsDisabled}
                          aria-label={`Remove ${profile.name || "connection"}`}
                          title="Remove connection profile"
                        >
                          <Trash2 size={11} />
                        </button>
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
                  <label className="flex flex-col gap-1 text-[10px] text-muted-foreground">
                    Name
                    <input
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
                  </label>
                  <label className="flex flex-col gap-1 text-[10px] text-muted-foreground">
                    Driver
                    <select
                      className={field}
                      value={activeProfile.driver}
                      onChange={(event) =>
                        changeDriver(
                          activeProfile.id,
                          event.target.value as DatabaseDriver
                        )
                      }
                      disabled={controlsDisabled}
                      aria-label="Database driver"
                    >
                      {DRIVER_ORDER.map((driver) => (
                        <option key={driver} value={driver}>
                          {driverLabel(driver)}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label className="flex flex-col gap-1 text-[10px] text-muted-foreground">
                    Connection URL
                    <input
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
                  </label>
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
                      <input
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
                          <KeyRound size={11} /> Store password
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
                <button
                  type="button"
                  className={iconButton}
                  onClick={() => void loadSchema()}
                  disabled={queryDisabled || busy === "schema"}
                  aria-label="Load database schema"
                  title="Load database schema"
                >
                  <RefreshCw
                    size={12}
                    className={busy === "schema" ? "animate-spin" : undefined}
                  />
                </button>
              }
            >
              {!activeProfile ? (
                <p className="text-[10.5px] text-muted-foreground">
                  Select a connection to inspect its schema.
                </p>
              ) : !schema ? (
                <div className="rounded border border-dashed border-line px-3 py-5 text-center">
                  <ListTree
                    size={18}
                    strokeWidth={1.5}
                    className="mx-auto text-faint"
                  />
                  <p className="mt-2 text-[10.5px] text-muted-foreground">
                    Schema inspection is an explicit connection.
                  </p>
                  <Button
                    type="button"
                    variant="secondary"
                    size="sm"
                    className="mt-2"
                    onClick={() => void loadSchema()}
                    disabled={queryDisabled}
                  >
                    {busy === "schema" ? "Loading…" : "Load schema"}
                  </Button>
                </div>
              ) : schema.namespaces.length === 0 ? (
                <p className="text-[10.5px] text-muted-foreground">
                  No user tables or views were returned.
                </p>
              ) : (
                <div className="max-h-[42vh] overflow-auto pr-1">
                  {schema.namespaces.map((namespace) => (
                    <div key={namespace.name} className="mb-2">
                      <div className="mb-1 flex items-center gap-1 text-[10px] font-medium text-foreground">
                        <Database size={10} className="text-muted-foreground" />
                        <span className="truncate">{namespace.name}</span>
                        <span className="text-[9px] font-normal text-muted-foreground">
                          {namespace.tables.length}
                        </span>
                      </div>
                      <div className="flex flex-col gap-0.5">
                        {namespace.tables.map((table) => (
                          <details
                            key={`${namespace.name}.${table.name}`}
                            className="rounded border border-line/70 bg-raised/40"
                          >
                            <summary className="flex cursor-pointer list-none items-center gap-1 px-1.5 py-1 text-[10px]">
                              <span className="min-w-0 flex-1 truncate">
                                {table.name}
                              </span>
                              <span className="text-[8.5px] uppercase tracking-wide text-muted-foreground">
                                {table.kind}
                              </span>
                            </summary>
                            <div className="border-t border-line/70 px-1.5 py-1">
                              <button
                                type="button"
                                className="mb-1 text-[9.5px] text-info hover:underline"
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
                              </button>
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
                          </details>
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
                      <CircleStop size={11} />{" "}
                      {cancelPending ? "Cancelling…" : "Cancel"}
                    </Button>
                  ) : null}
                  <Button
                    type="button"
                    size="sm"
                    onClick={() => void runQuery()}
                    disabled={queryDisabled || query.trim().length === 0}
                  >
                    <Play size={11} />{" "}
                    {busy === "query" ? "Running…" : "Run"}
                  </Button>
                </div>
              }
              flush
            >
              <textarea
                className="min-h-40 w-full resize-y bg-transparent px-3 py-2 font-mono text-[11px] text-foreground outline-none placeholder:text-faint"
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
                      <Download size={10} /> CSV
                    </Button>
                    <Button
                      type="button"
                      variant="secondary"
                      size="xs"
                      onClick={() => void exportResult("json")}
                      disabled={busy !== null}
                      title="Export the displayed snapshot as JSON"
                    >
                      <Download size={10} /> JSON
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
                    <table className="w-full border-collapse text-left text-[10px]">
                      <thead className="sticky top-0 bg-raised">
                        <tr>
                          {result.columns.map((column, index) => (
                            <th
                              key={`${column}-${index}`}
                              className="border-b border-line px-2.5 py-2 font-semibold"
                            >
                              {column}
                            </th>
                          ))}
                        </tr>
                      </thead>
                      <tbody>
                        {result.rows.map((row, rowIndex) => (
                          <tr
                            key={rowIndex}
                            className="border-b border-line/70"
                          >
                            {row.map((cell, index) => (
                              <td
                                key={index}
                                className="max-w-72 truncate px-2.5 py-1.5 font-mono"
                                title={cell}
                              >
                                {cell}
                              </td>
                            ))}
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  )}
                  {result.truncated ? (
                    <p className="border-t border-line px-2.5 py-2 text-[9.5px] text-warning">
                      Showing the first 500 rows. The export contains this same
                      displayed snapshot.
                    </p>
                  ) : null}
                </div>
              ) : (
                <div className="px-4 py-10 text-center">
                  <Database
                    size={20}
                    strokeWidth={1.5}
                    className="mx-auto text-faint"
                  />
                  <p className="mt-2 text-[11px] text-muted-foreground">
                    Run an explicit read-only query to see results here.
                  </p>
                </div>
              )}
            </Panel>
          </div>

          <Panel
            title="History"
            meta={`${history.length}`}
            action={
              <button
                type="button"
                className={iconButton}
                onClick={() => void clearHistory()}
                disabled={
                  controlsDisabled || busy === "history" || history.length === 0
                }
                aria-label="Clear query history"
                title="Clear query history"
              >
                <Trash2 size={12} />
              </button>
            }
          >
            {history.length === 0 ? (
              <div className="rounded border border-dashed border-line px-3 py-6 text-center">
                <Clock3
                  size={18}
                  strokeWidth={1.5}
                  className="mx-auto text-faint"
                />
                <p className="mt-2 text-[10.5px] text-muted-foreground">
                  No queries recorded for this workspace.
                </p>
              </div>
            ) : (
              <div className="flex max-h-[62vh] flex-col gap-1 overflow-auto pr-1">
                {history.map((entry) => (
                  <button
                    key={entry.id}
                    type="button"
                    className="min-w-0 rounded border border-line/70 bg-raised/40 px-2 py-1.5 text-left hover:bg-overlay"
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
                  </button>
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
