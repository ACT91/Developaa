import {
  Download,
  Folder,
  FolderTree,
  LockKeyhole,
  Plus,
  RefreshCw,
  Save,
  Send,
  Trash2,
  Upload,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";

import { useConfirmDialog } from "../components/ConfirmDialogProvider";
import { EmptyState } from "../components/EmptyState";
import { ErrorState } from "../components/ErrorState";
import { LoadingState } from "../components/LoadingState";
import { Panel } from "../components/Panel";
import { Alert, AlertDescription } from "../components/ui/alert";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Checkbox } from "../components/ui/checkbox";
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
import { Textarea } from "../components/ui/textarea";
import { relativeTime } from "../lib/format";
import type {
  ApiAuth,
  ApiCollection,
  ApiEnvironment,
  ApiEnvironmentVariable,
  ApiHeader,
  ApiHistoryEntry,
  ApiRequestSpec,
  ApiSecretStatus,
  HttpResponseSnapshot,
  SavedApiRequest,
} from "../lib/types";
import { cn } from "../lib/utils";
import { recentProject } from "../lib/workspace";
import { useDevelopaa } from "../state/DevelopaaProvider";

const METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"] as const;

const field =
  "min-w-0 h-7 rounded border border-line bg-raised px-2 text-[11px] text-foreground outline-none focus:border-primary disabled:opacity-50";
const area =
  "min-w-0 rounded border border-line bg-raised px-2 py-2 text-[11px] text-foreground outline-none focus:border-primary disabled:opacity-50";
const iconButton =
  "grid size-6 shrink-0 place-items-center rounded text-muted-foreground hover:bg-overlay hover:text-foreground disabled:pointer-events-none disabled:opacity-40";

type AuthType = "none" | "bearer" | "basic" | "apiKey";

interface RequestDraft {
  name: string;
  method: string;
  url: string;
  headers: ApiHeader[];
  body: string;
  authType: AuthType;
  authVariable: string;
  basicUsername: string;
  passwordVariable: string;
  apiKeyHeader: string;
}

interface RequestSelection {
  collectionId: string;
  folderId: string;
  requestId: string;
}

let idCounter = 0;

function newId(prefix: string): string {
  idCounter += 1;
  return `${prefix}_${Date.now().toString(36)}_${idCounter.toString(36)}_${Math.random()
    .toString(36)
    .slice(2, 8)}`;
}

function emptyDraft(): RequestDraft {
  return {
    name: "",
    method: "GET",
    url: "",
    headers: [],
    body: "",
    authType: "none",
    authVariable: "",
    basicUsername: "",
    passwordVariable: "",
    apiKeyHeader: "X-API-Key",
  };
}

function newRequestSpec(): ApiRequestSpec {
  return {
    method: "GET",
    url: "https://api.example.com",
    headers: [],
    auth: { type: "none" },
  };
}

function draftFromSaved(saved: SavedApiRequest): RequestDraft {
  const base: RequestDraft = {
    name: saved.name,
    method: saved.method,
    url: saved.url,
    headers: saved.headers.map((header) => ({ ...header })),
    body: saved.body ?? "",
    authType: "none",
    authVariable: "",
    basicUsername: "",
    passwordVariable: "",
    apiKeyHeader: "X-API-Key",
  };
  switch (saved.auth.type) {
    case "bearer":
      return { ...base, authType: "bearer", authVariable: saved.auth.variable };
    case "basic":
      return {
        ...base,
        authType: "basic",
        basicUsername: saved.auth.username,
        passwordVariable: saved.auth.passwordVariable,
      };
    case "apiKey":
      return {
        ...base,
        authType: "apiKey",
        apiKeyHeader: saved.auth.header,
        authVariable: saved.auth.variable,
      };
    default:
      return base;
  }
}

function authFromDraft(draft: RequestDraft): ApiAuth {
  switch (draft.authType) {
    case "bearer":
      return { type: "bearer", variable: draft.authVariable.trim() };
    case "basic":
      return {
        type: "basic",
        username: draft.basicUsername.trim(),
        passwordVariable: draft.passwordVariable.trim(),
      };
    case "apiKey":
      return {
        type: "apiKey",
        header: draft.apiKeyHeader.trim(),
        variable: draft.authVariable.trim(),
      };
    default:
      return { type: "none" };
  }
}

function specFromDraft(draft: RequestDraft): ApiRequestSpec {
  const headers = draft.headers
    .map((header) => ({ name: header.name.trim(), value: header.value.trim() }))
    .filter((header) => header.name.length > 0 || header.value.length > 0);
  const spec: ApiRequestSpec = {
    method: draft.method,
    url: draft.url.trim(),
    headers,
    auth: authFromDraft(draft),
  };
  if (draft.body.length > 0) {
    spec.body = draft.body;
  }
  return spec;
}

function nextVariableName(variables: ApiEnvironmentVariable[]): string {
  let index = 1;
  while (variables.some((variable) => variable.name === `VAR_${index}`)) {
    index += 1;
  }
  return `VAR_${index}`;
}

function messageOf(caught: unknown): string {
  return caught instanceof Error ? caught.message : String(caught);
}

function formatBody(body: string): string {
  try {
    return JSON.stringify(JSON.parse(body), null, 2);
  } catch {
    return body;
  }
}

export function ApiView() {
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
  const [collections, setCollections] = useState<ApiCollection[]>([]);
  const [environments, setEnvironments] = useState<ApiEnvironment[]>([]);
  const [history, setHistory] = useState<ApiHistoryEntry[]>([]);
  const [dirty, setDirty] = useState(false);
  const [secretStatuses, setSecretStatuses] = useState<ApiSecretStatus[]>([]);
  const [secretInputs, setSecretInputs] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(false);
  const [loaded, setLoaded] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);
  const [focusedCollectionId, setFocusedCollectionId] = useState<string | null>(
    null
  );
  const [focusedFolderId, setFocusedFolderId] = useState<string | null>(null);
  const [activeRequest, setActiveRequest] = useState<RequestSelection | null>(
    null
  );
  const [activeEnvironmentId, setActiveEnvironmentId] = useState<string | null>(
    null
  );
  const [draft, setDraft] = useState<RequestDraft>(() => emptyDraft());
  const [response, setResponse] = useState<HttpResponseSnapshot | null>(null);
  const [sendError, setSendError] = useState<string | null>(null);

  const selected = useMemo(
    () =>
      projects.find((project) => project.id === selectedId) ??
      recentProject(projects) ??
      projects[0],
    [projects, selectedId]
  );
  const selectedWorkspaceId = selected?.id ?? null;
  const activeEnvironment =
    environments.find((environment) => environment.id === activeEnvironmentId) ??
    null;

  useEffect(() => {
    setCollections([]);
    setEnvironments([]);
    setHistory([]);
    setDirty(false);
    setSecretStatuses([]);
    setSecretInputs({});
    setFocusedCollectionId(null);
    setFocusedFolderId(null);
    setActiveRequest(null);
    setActiveEnvironmentId(null);
    setDraft(emptyDraft());
    setResponse(null);
    setSendError(null);
    setError(null);
    setNotice(null);
    setLoadError(null);
    setBusy(null);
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
        const state = await api.getApiWorkspace(selectedWorkspaceId);
        if (cancelled) {
          return;
        }
        setCollections(state.collections);
        setEnvironments(state.environments);
        setHistory(state.history);
        setLoaded(true);
        try {
          const statuses = await api.getApiSecretStatus(selectedWorkspaceId);
          if (!cancelled) {
            setSecretStatuses(statuses);
          }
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
  }, [api, selectedWorkspaceId, reloadToken]);

  const editCollections = useCallback(
    (updater: (current: ApiCollection[]) => ApiCollection[]) => {
      setCollections(updater);
      setDirty(true);
      setError(null);
      setNotice(null);
    },
    []
  );

  const editEnvironments = useCallback(
    (updater: (current: ApiEnvironment[]) => ApiEnvironment[]) => {
      setEnvironments(updater);
      setSecretInputs({});
      setDirty(true);
      setError(null);
      setNotice(null);
    },
    []
  );

  const refreshSecretStatuses = useCallback(async () => {
    if (!api || !selected) {
      return;
    }
    setSecretStatuses(await api.getApiSecretStatus(selected.id));
  }, [api, selected]);

  const changeWorkspace = async (next: string) => {
    if (next === selectedWorkspaceId) {
      return;
    }
    if (
      dirty &&
      !(await confirm({
        title: "Discard unsaved changes?",
        description: "Discard unsaved API collection and environment changes?",
        confirmLabel: "Discard changes",
        destructive: true,
      }))
    ) {
      return;
    }
    setSelectedId(next);
  };

  const saveWorkspace = async () => {
    if (!api || !selected) {
      return;
    }
    setBusy("save");
    setError(null);
    setNotice(null);
    try {
      const saved = await api.saveApiWorkspace(
        selected.id,
        collections,
        environments
      );
      setCollections(saved.collections);
      setEnvironments(saved.environments);
      setHistory(saved.history);
      setDirty(false);
      setSecretInputs({});
      try {
        await refreshSecretStatuses();
      } catch (caught) {
        setError(
          `Workspace changes were saved, but credential-store status could not be read: ${messageOf(
            caught
          )}`
        );
        return;
      }
      setNotice(
        "Saved collections and environments. Secret values remain in the operating system credential store."
      );
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  const discardChanges = async () => {
    if (!api || !selected) {
      return;
    }
    setBusy("load");
    setError(null);
    setNotice(null);
    try {
      const state = await api.getApiWorkspace(selected.id);
      setCollections(state.collections);
      setEnvironments(state.environments);
      setHistory(state.history);
      setDirty(false);
      setSecretInputs({});
      setFocusedCollectionId(null);
      setFocusedFolderId(null);
      setActiveRequest(null);
      try {
        await refreshSecretStatuses();
      } catch (caught) {
        setError(
          `Workspace state was reloaded, but credential-store status could not be read: ${messageOf(
            caught
          )}`
        );
        return;
      }
      setNotice("Discarded unsaved collection and environment changes.");
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  const importWorkspace = async () => {
    if (!api || !selected || dirty || busy !== null) {
      return;
    }
    setError(null);
    setNotice(null);
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const path = await open({
        multiple: false,
        directory: false,
        title: "Select a Developaa API export",
        filters: [{ name: "Developaa API export", extensions: ["json"] }],
      });
      if (typeof path !== "string") {
        return;
      }
      setBusy("import");
      const result = await api.importApiWorkspace(selected.id, path);
      setCollections(result.state.collections);
      setEnvironments(result.state.environments);
      setHistory(result.state.history);
      setDirty(false);
      setSecretInputs({});
      try {
        await refreshSecretStatuses();
      } catch (caught) {
        setError(
          `Import completed, but credential-store status could not be read: ${messageOf(
            caught
          )}`
        );
        return;
      }
      setNotice(
        `Imported ${result.collections} ${
          result.collections === 1 ? "collection" : "collections"
        } and ${result.environments} ${
          result.environments === 1 ? "environment" : "environments"
        }. Existing items were not overwritten; secret values were not included.`
      );
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  const exportWorkspace = async () => {
    if (!api || !selected || dirty || busy !== null) {
      return;
    }
    setBusy("export");
    setError(null);
    setNotice(null);
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const path = await save({
        title: "Export Developaa API collections and environments",
        defaultPath: "developaa-api-export.json",
        filters: [{ name: "Developaa API export", extensions: ["json"] }],
      });
      if (!path) {
        return;
      }
      const summary = await api.exportApiWorkspace(selected.id, path.toString());
      setNotice(
        `Exported ${summary.collections} ${
          summary.collections === 1 ? "collection" : "collections"
        } and ${summary.environments} ${
          summary.environments === 1 ? "environment" : "environments"
        }. Secret values and request history are excluded.`
      );
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  const addCollection = () => {
    const collectionId = newId("col");
    const folderId = newId("folder");
    const collection: ApiCollection = {
      id: collectionId,
      name: "New collection",
      folders: [{ id: folderId, name: "Requests", requests: [] }],
    };
    editCollections((current) => [...current, collection]);
    setFocusedCollectionId(collectionId);
    setFocusedFolderId(folderId);
    setActiveRequest(null);
  };

  const renameCollection = (collectionId: string, name: string) => {
    editCollections((current) =>
      current.map((collection) =>
        collection.id === collectionId ? { ...collection, name } : collection
      )
    );
  };

  const deleteCollection = (collectionId: string) => {
    editCollections((current) =>
      current.filter((collection) => collection.id !== collectionId)
    );
    if (focusedCollectionId === collectionId) {
      setFocusedCollectionId(null);
      setFocusedFolderId(null);
    }
    if (activeRequest?.collectionId === collectionId) {
      setActiveRequest(null);
      setDraft(emptyDraft());
      setResponse(null);
      setSendError(null);
    }
  };

  const addFolder = (collectionId: string) => {
    const folderId = newId("folder");
    editCollections((current) =>
      current.map((collection) =>
        collection.id === collectionId
          ? {
              ...collection,
              folders: [
                ...collection.folders,
                { id: folderId, name: "New folder", requests: [] },
              ],
            }
          : collection
      )
    );
    setFocusedCollectionId(collectionId);
    setFocusedFolderId(folderId);
    setActiveRequest(null);
  };

  const renameFolder = (
    collectionId: string,
    folderId: string,
    name: string
  ) => {
    editCollections((current) =>
      current.map((collection) =>
        collection.id === collectionId
          ? {
              ...collection,
              folders: collection.folders.map((folder) =>
                folder.id === folderId ? { ...folder, name } : folder
              ),
            }
          : collection
      )
    );
  };

  const deleteFolder = (collectionId: string, folderId: string) => {
    editCollections((current) =>
      current.map((collection) =>
        collection.id === collectionId
          ? {
              ...collection,
              folders: collection.folders.filter(
                (folder) => folder.id !== folderId
              ),
            }
          : collection
      )
    );
    if (
      focusedCollectionId === collectionId &&
      focusedFolderId === folderId
    ) {
      setFocusedFolderId(null);
    }
    if (
      activeRequest?.collectionId === collectionId &&
      activeRequest.folderId === folderId
    ) {
      setActiveRequest(null);
      setDraft(emptyDraft());
      setResponse(null);
      setSendError(null);
    }
  };

  const addRequestToFolder = (collectionId: string, folderId: string) => {
    const spec = newRequestSpec();
    const saved: SavedApiRequest = {
      id: newId("req"),
      name: "New request",
      ...spec,
    };
    editCollections((current) =>
      current.map((collection) =>
        collection.id === collectionId
          ? {
              ...collection,
              folders: collection.folders.map((folder) =>
                folder.id === folderId
                  ? { ...folder, requests: [...folder.requests, saved] }
                  : folder
              ),
            }
          : collection
      )
    );
    setFocusedCollectionId(collectionId);
    setFocusedFolderId(folderId);
    setActiveRequest({ collectionId, folderId, requestId: saved.id });
    setDraft(draftFromSaved(saved));
    setResponse(null);
    setSendError(null);
  };

  const openRequest = (
    collectionId: string,
    folderId: string,
    request: SavedApiRequest
  ) => {
    setFocusedCollectionId(collectionId);
    setFocusedFolderId(folderId);
    setActiveRequest({ collectionId, folderId, requestId: request.id });
    setDraft(draftFromSaved(request));
    setResponse(null);
    setSendError(null);
    setError(null);
    setNotice(null);
  };

  const deleteRequest = (
    collectionId: string,
    folderId: string,
    requestId: string
  ) => {
    editCollections((current) =>
      current.map((collection) =>
        collection.id === collectionId
          ? {
              ...collection,
              folders: collection.folders.map((folder) =>
                folder.id === folderId
                  ? {
                      ...folder,
                      requests: folder.requests.filter(
                        (request) => request.id !== requestId
                      ),
                    }
                  : folder
              ),
            }
          : collection
      )
    );
    if (
      activeRequest?.collectionId === collectionId &&
      activeRequest.folderId === folderId &&
      activeRequest.requestId === requestId
    ) {
      setActiveRequest(null);
      setDraft(emptyDraft());
      setResponse(null);
      setSendError(null);
    }
  };

  const selectCollection = (collectionId: string) => {
    setFocusedCollectionId(collectionId);
    setFocusedFolderId(null);
    setActiveRequest(null);
    setError(null);
  };

  const selectFolder = (collectionId: string, folderId: string) => {
    setFocusedCollectionId(collectionId);
    setFocusedFolderId(folderId);
    setActiveRequest(null);
    setError(null);
  };

  const newDraft = () => {
    setActiveRequest(null);
    setDraft(emptyDraft());
    setResponse(null);
    setSendError(null);
    setError(null);
    setNotice(null);
  };

  const saveRequest = () => {
    const name = draft.name.trim();
    if (!name) {
      setError("Enter a request name before saving it.");
      return;
    }
    if (!draft.url.trim()) {
      setError("Enter a request URL before saving it.");
      return;
    }
    setError(null);
    setNotice(null);
    const spec = specFromDraft(draft);
    if (activeRequest) {
      const selection = activeRequest;
      editCollections((current) =>
        current.map((collection) =>
          collection.id === selection.collectionId
            ? {
                ...collection,
                folders: collection.folders.map((folder) =>
                  folder.id === selection.folderId
                    ? {
                        ...folder,
                        requests: folder.requests.map((request) =>
                          request.id === selection.requestId
                            ? { ...spec, id: request.id, name }
                            : request
                        ),
                      }
                    : folder
                ),
              }
            : collection
        )
      );
      setDraft((current) => ({ ...current, name }));
      setNotice(
        "Request updated in the working copy. Save workspace to persist it."
      );
      return;
    }
    if (!focusedCollectionId || !focusedFolderId) {
      setError("Select or create a folder before saving a new request.");
      return;
    }
    const collectionId = focusedCollectionId;
    const folderId = focusedFolderId;
    const saved: SavedApiRequest = { ...spec, id: newId("req"), name };
    editCollections((current) =>
      current.map((collection) =>
        collection.id === collectionId
          ? {
              ...collection,
              folders: collection.folders.map((folder) =>
                folder.id === folderId
                  ? { ...folder, requests: [...folder.requests, saved] }
                  : folder
              ),
            }
          : collection
      )
    );
    setActiveRequest({ collectionId, folderId, requestId: saved.id });
    setDraft((current) => ({ ...current, name }));
    setNotice(
      "Request saved to the working copy. Save workspace to persist it."
    );
  };

  const addEnvironment = () => {
    const id = newId("env");
    const environment: ApiEnvironment = {
      id,
      name: "New environment",
      variables: [],
    };
    editEnvironments((current) => [...current, environment]);
    setActiveEnvironmentId(id);
  };

  const renameEnvironment = (environmentId: string, name: string) => {
    editEnvironments((current) =>
      current.map((environment) =>
        environment.id === environmentId ? { ...environment, name } : environment
      )
    );
  };

  const deleteEnvironment = (environmentId: string) => {
    editEnvironments((current) =>
      current.filter((environment) => environment.id !== environmentId)
    );
    if (activeEnvironmentId === environmentId) {
      setActiveEnvironmentId(null);
    }
  };

  const addVariable = (environmentId: string) => {
    editEnvironments((current) =>
      current.map((environment) =>
        environment.id === environmentId
          ? {
              ...environment,
              variables: [
                ...environment.variables,
                {
                  name: nextVariableName(environment.variables),
                  value: "",
                  secret: false,
                },
              ],
            }
          : environment
      )
    );
  };

  const patchVariable = (
    environmentId: string,
    index: number,
    patch: Partial<ApiEnvironmentVariable>
  ) => {
    editEnvironments((current) =>
      current.map((environment) =>
        environment.id === environmentId
          ? {
              ...environment,
              variables: environment.variables.map((variable, position) =>
                position === index ? { ...variable, ...patch } : variable
              ),
            }
          : environment
      )
    );
  };

  const toggleVariableSecret = (
    environmentId: string,
    index: number,
    secret: boolean
  ) => {
    editEnvironments((current) =>
      current.map((environment) =>
        environment.id === environmentId
          ? {
              ...environment,
              variables: environment.variables.map((variable, position) =>
                position === index
                  ? {
                      ...variable,
                      secret,
                      value: secret ? undefined : (variable.value ?? ""),
                    }
                  : variable
              ),
            }
          : environment
      )
    );
  };

  const removeVariable = (environmentId: string, index: number) => {
    editEnvironments((current) =>
      current.map((environment) =>
        environment.id === environmentId
          ? {
              ...environment,
              variables: environment.variables.filter(
                (_variable, position) => position !== index
              ),
            }
          : environment
      )
    );
  };

  const saveSecret = async (environmentId: string, name: string) => {
    if (!api || !selected || dirty) {
      return;
    }
    const key = `${environmentId}:${name}`;
    const value = secretInputs[key] ?? "";
    if (!value) {
      setError("Enter a secret value before storing it.");
      return;
    }
    setBusy("secret");
    setError(null);
    setNotice(null);
    try {
      await api.setApiSecret(selected.id, environmentId, name, value);
      setSecretInputs((current) => {
        const next = { ...current };
        delete next[key];
        return next;
      });
      try {
        await refreshSecretStatuses();
      } catch (caught) {
        setError(
          `Secret stored, but credential-store status could not be read: ${messageOf(
            caught
          )}`
        );
        return;
      }
      setNotice("Secret stored in the operating system credential store.");
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  const clearSecret = async (environmentId: string, name: string) => {
    if (!api || !selected || dirty) {
      return;
    }
    setBusy("secret");
    setError(null);
    setNotice(null);
    try {
      await api.clearApiSecret(selected.id, environmentId, name);
      try {
        await refreshSecretStatuses();
      } catch (caught) {
        setError(
          `Secret removed, but credential-store status could not be read: ${messageOf(
            caught
          )}`
        );
        return;
      }
      setNotice("Secret removed from the operating system credential store.");
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  const send = async () => {
    if (!api || !selected) {
      return;
    }
    setBusy("send");
    setError(null);
    setNotice(null);
    setSendError(null);
    setResponse(null);
    try {
      const result = await api.sendApiRequest(
        selected.id,
        activeEnvironment?.id ?? null,
        specFromDraft(draft),
        draft.name.trim() || undefined
      );
      setHistory(result.state.history);
      if (result.response) {
        setResponse(result.response);
        setSendError(null);
      } else {
        setSendError(result.error ?? "The request failed.");
      }
    } catch (caught) {
      setSendError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  const clearHistory = async () => {
    if (!api || !selected) {
      return;
    }
    setBusy("history");
    setError(null);
    setNotice(null);
    try {
      const next = await api.clearApiHistory(selected.id);
      setHistory(next.history);
      setNotice("Request history cleared.");
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setBusy(null);
    }
  };

  if (!dashboard) {
    return (
      <div className="page p-3">
        <h1 className="sr-only">API inspector</h1>
        {dashboardError ? (
          <ErrorState
            title="Could not load API workspaces"
            message={dashboardError}
            onRetry={refresh}
          />
        ) : dashboardLoading ? (
          <LoadingState label="Loading API inspector…" />
        ) : (
          <ErrorState
            title="API inspector unavailable"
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
        <h1 className="sr-only">API inspector</h1>
        <EmptyState
          variant="page"
          icon={FolderTree}
          title="No workspaces registered"
          description={
            api?.live
              ? "API collections, environments, and history are scoped to a registered workspace. Add a project to start saving requests."
              : "The desktop runtime is required to register a workspace and use the API inspector."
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

  const controlsDisabled = !api?.live || busy !== null;
  const importExportDisabled =
    !api?.live || busy !== null || dirty || loading || !loaded;

  return (
    <div className="page mx-auto flex w-full max-w-[1600px] flex-col gap-3 px-[18px] pt-[14px] pb-[22px]">
      <header className="flex flex-wrap items-end justify-between gap-3">
        <div className="min-w-0">
          <h1 className="text-[15px] font-semibold tracking-tight">
            API inspector
          </h1>
          <p className="mt-0.5 text-[11px] text-muted-foreground">
            Saved collections, environments, and request history stored by the
            local engine. Secrets live in the operating system credential store.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          {dirty ? <Badge variant="warning">Unsaved changes</Badge> : null}
          <Label
            className="text-[10px] font-normal text-muted-foreground"
            htmlFor="api-workspace"
          >
            Workspace
          </Label>
          <Select
            value={selectedWorkspaceId ?? undefined}
            onValueChange={changeWorkspace}
            disabled={!api?.live || busy !== null}
          >
            <SelectTrigger
              id="api-workspace"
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
            onClick={() => void importWorkspace()}
            disabled={importExportDisabled}
            title={
              dirty
                ? "Save or discard workspace changes before importing."
                : "Merge a Developaa API export into this workspace"
            }
          >
            <Upload aria-hidden="true" size={12} /> Import
          </Button>
          <Button
            type="button"
            variant="secondary"
            onClick={() => void exportWorkspace()}
            disabled={importExportDisabled}
            title={
              dirty
                ? "Save or discard workspace changes before exporting."
                : "Export collections and environments without secrets or history"
            }
          >
            <Download aria-hidden="true" size={12} /> Export
          </Button>
          <Button
            type="button"
            variant="secondary"
            onClick={() => void discardChanges()}
            disabled={!dirty || busy !== null || !api?.live}
          >
            <RefreshCw aria-hidden="true" size={12} /> Discard
          </Button>
          <Button
            type="button"
            onClick={() => void saveWorkspace()}
            disabled={!dirty || busy !== null || !api?.live || loading}
          >
            <Save aria-hidden="true" size={12} /> {busy === "save" ? "Saving…" : "Save workspace"}
          </Button>
        </div>
      </header>

      {!api?.live ? (
        <Alert variant="warning">
          <AlertDescription className="text-[11px]">
            API Inspector requires the desktop application.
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
        <Panel title="API workspace">
          <p className="text-[11px] leading-relaxed text-muted-foreground">
            Open Developaa as a desktop application to save API collections and
            environments, store secret values in the operating system credential
            store, and send explicit HTTP requests. The browser preview cannot
            persist or send anything.
          </p>
        </Panel>
      ) : loading && !loaded ? (
        <Panel>
          <LoadingState label="Loading API workspace…" />
        </Panel>
      ) : loadError ? (
        <Panel title="API workspace unavailable">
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
        <div className="grid grid-cols-[300px_minmax(0,1fr)_310px] gap-3 max-[1350px]:grid-cols-1">
          <div className="flex min-w-0 flex-col gap-3">
            <Panel
              title="Collections"
              meta={`${collections.length} ${
                collections.length === 1 ? "collection" : "collections"
              }`}
              action={
                <Button
                  type="button"
                  variant="ghost"
                  size="xs"
                  onClick={addCollection}
                  disabled={!api?.live}
                >
                  <Plus aria-hidden="true" size={11} /> Collection
                </Button>
              }
              flush
            >
              <div className="flex max-h-[44vh] flex-col gap-1 overflow-auto p-2">
                {collections.length === 0 ? (
                  <p className="p-1 text-[10.5px] leading-relaxed text-muted-foreground">
                    No collections yet. Add a collection, then add a folder and
                    requests. Changes stay in a working copy until you save the
                    workspace.
                  </p>
                ) : (
                  collections.map((collection) => (
                    <div
                      key={collection.id}
                      className="rounded border border-line/70 bg-raised/20"
                    >
                      <div
                        className={cn(
                          "flex items-center gap-1 rounded-t px-1.5 py-1",
                          focusedCollectionId === collection.id && "bg-raised"
                        )}
                      >
                        <Button
                          type="button"
                          variant="ghost"
                          size="sm"
                          className="flex h-auto min-w-0 flex-1 self-stretch items-center justify-start gap-1.5 rounded-none p-0 text-left text-[11px] font-normal whitespace-normal hover:bg-transparent"
                          onClick={() => selectCollection(collection.id)}
                          title="Select collection"
                        >
                          <span className="contents">
                            <FolderTree aria-hidden="true"
                              size={12}
                              className="shrink-0 text-muted-foreground"
                            />
                          </span>
                          <span className="truncate font-medium">
                            {collection.name || "Untitled collection"}
                          </span>
                        </Button>
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon-xs"
                          className={iconButton}
                          onClick={() => addFolder(collection.id)}
                          aria-label={`Add folder to ${
                            collection.name || "collection"
                          }`}
                          title="Add folder"
                        >
                          <Plus aria-hidden="true" size={11} />
                        </Button>
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon-xs"
                          className={iconButton}
                          onClick={() => deleteCollection(collection.id)}
                          aria-label={`Delete collection ${
                            collection.name || ""
                          }`}
                          title="Delete collection"
                        >
                          <Trash2 aria-hidden="true" size={11} />
                        </Button>
                      </div>
                      {focusedCollectionId === collection.id ? (
                        <div className="border-t border-line/50 px-1.5 py-1">
                          <Input
                            aria-label="Collection name"
                            className={`${field} w-full`}
                            value={collection.name}
                            onChange={(event) =>
                              renameCollection(collection.id, event.target.value)
                            }
                            placeholder="Collection name"
                          />
                        </div>
                      ) : null}
                      <div className="flex flex-col gap-0.5 px-1 pb-1">
                        {collection.folders.length === 0 ? (
                          <p className="px-2 py-1 text-[10px] text-faint">
                            No folders yet.
                          </p>
                        ) : null}
                        {collection.folders.map((folder) => (
                          <div key={folder.id}>
                            <div
                              className={cn(
                                "flex items-center gap-1 rounded px-1.5 py-1",
                                focusedFolderId === folder.id && "bg-raised"
                              )}
                            >
                              <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                className="flex h-auto min-w-0 flex-1 self-stretch items-center justify-start gap-1.5 rounded-none p-0 text-left text-[10.5px] font-normal whitespace-normal hover:bg-transparent"
                                onClick={() =>
                                  selectFolder(collection.id, folder.id)
                                }
                                title="Select folder"
                              >
                                <span className="contents">
                                  <Folder aria-hidden="true"
                                    size={11}
                                    className="shrink-0 text-muted-foreground"
                                  />
                                </span>
                                <span className="truncate">
                                  {folder.name || "Untitled folder"}
                                </span>
                              </Button>
                              <Button
                                type="button"
                                variant="ghost"
                                size="icon-xs"
                                className={iconButton}
                                onClick={() =>
                                  addRequestToFolder(collection.id, folder.id)
                                }
                                aria-label={`Add request to ${
                                  folder.name || "folder"
                                }`}
                                title="Add request"
                              >
                                <Plus aria-hidden="true" size={11} />
                              </Button>
                              <Button
                                type="button"
                                variant="ghost"
                                size="icon-xs"
                                className={iconButton}
                                onClick={() =>
                                  deleteFolder(collection.id, folder.id)
                                }
                                aria-label={`Delete folder ${folder.name || ""}`}
                                title="Delete folder"
                              >
                                <Trash2 aria-hidden="true" size={11} />
                              </Button>
                            </div>
                            {focusedCollectionId === collection.id &&
                            focusedFolderId === folder.id ? (
                              <div className="px-3.5 py-1">
                                <Input
                                  aria-label="Folder name"
                                  className={`${field} w-full`}
                                  value={folder.name}
                                  onChange={(event) =>
                                    renameFolder(
                                      collection.id,
                                      folder.id,
                                      event.target.value
                                    )
                                  }
                                  placeholder="Folder name"
                                />
                              </div>
                            ) : null}
                            {folder.requests.map((saved) => {
                              const isActive =
                                activeRequest?.collectionId === collection.id &&
                                activeRequest.folderId === folder.id &&
                                activeRequest.requestId === saved.id;
                              return (
                                <div
                                  key={saved.id}
                                  className={cn(
                                    "flex items-center gap-1 rounded px-1.5 py-1 pl-5",
                                    isActive && "bg-primary/10"
                                  )}
                                >
                                  <Button
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    className="flex h-auto min-w-0 flex-1 self-stretch items-center justify-start gap-1.5 rounded-none p-0 text-left text-[10.5px] font-normal whitespace-normal hover:bg-transparent"
                                    onClick={() =>
                                      openRequest(collection.id, folder.id, saved)
                                    }
                                    title="Open saved request"
                                  >
                                    <span className="w-10 shrink-0 font-mono text-[9px] text-muted-foreground">
                                      {saved.method}
                                    </span>
                                    <span className="truncate text-[10.5px] text-foreground">
                                      {saved.name || "Untitled request"}
                                    </span>
                                  </Button>
                                  <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon-xs"
                                    className={iconButton}
                                    onClick={() =>
                                      deleteRequest(
                                        collection.id,
                                        folder.id,
                                        saved.id
                                      )
                                    }
                                    aria-label={`Delete request ${
                                      saved.name || ""
                                    }`}
                                    title="Delete request"
                                  >
                                    <Trash2 aria-hidden="true" size={11} />
                                  </Button>
                                </div>
                              );
                            })}
                          </div>
                        ))}
                      </div>
                    </div>
                  ))
                )}
              </div>
            </Panel>

            <Panel
              title="Environments"
              meta={`${environments.length} ${
                environments.length === 1 ? "environment" : "environments"
              }`}
              action={
                <Button
                  type="button"
                  variant="ghost"
                  size="xs"
                  onClick={addEnvironment}
                  disabled={!api?.live}
                >
                  <Plus aria-hidden="true" size={11} /> Environment
                </Button>
              }
              flush
            >
              <div className="flex flex-col gap-2 p-2">
                <div className="grid gap-1 text-[10px] text-muted-foreground">
                  <Label
                    htmlFor="api-active-environment"
                    className="text-[10px] font-normal"
                  >
                    Active environment
                  </Label>
                  <Select
                    value={activeEnvironment?.id ?? "__none__"}
                    onValueChange={(value) =>
                      setActiveEnvironmentId(value === "__none__" ? null : value)
                    }
                    disabled={controlsDisabled}
                  >
                    <SelectTrigger
                      id="api-active-environment"
                      className={`${field} w-full justify-between`}
                    >
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="__none__" className="text-[11px]">
                        No environment
                      </SelectItem>
                      {environments.map((environment) => (
                        <SelectItem
                          key={environment.id}
                          value={environment.id}
                          className="text-[11px]"
                        >
                          {environment.name || "Untitled environment"}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                </div>
                {!activeEnvironment ? (
                  <p className="text-[10px] leading-relaxed text-faint">
                    Add an environment to define variables for{" "}
                    <code className="font-mono">{"{{NAME}}"}</code> placeholders
                    and authentication helpers. Secret variables store only
                    their name here; values go to the operating system
                    credential store.
                  </p>
                ) : (
                  <>
                    <div className="flex items-end gap-1">
                      <div className="grid min-w-0 flex-1 gap-1 text-[10px] text-muted-foreground">
                        <Label
                          htmlFor="api-environment-name"
                          className="text-[10px] font-normal"
                        >
                          Environment name
                        </Label>
                        <Input
                          id="api-environment-name"
                          className={field}
                          value={activeEnvironment.name}
                          onChange={(event) =>
                            renameEnvironment(
                              activeEnvironment.id,
                              event.target.value
                            )
                          }
                          placeholder="Environment name"
                        />
                      </div>
                      <Button
                        type="button"
                        variant="ghost"
                        size="icon-xs"
                        className={`${iconButton} mb-1`}
                        onClick={() => deleteEnvironment(activeEnvironment.id)}
                        aria-label="Delete environment"
                        title="Delete environment"
                      >
                        <Trash2 aria-hidden="true" size={12} />
                      </Button>
                    </div>
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[10px] font-medium text-muted-foreground">
                        Variables
                      </span>
                      <Button
                        type="button"
                        variant="ghost"
                        size="xs"
                        onClick={() => addVariable(activeEnvironment.id)}
                      >
                        <Plus aria-hidden="true" size={11} /> Variable
                      </Button>
                    </div>
                    {dirty ? (
                      <p className="text-[10px] leading-relaxed text-warning">
                        Save workspace changes before storing or clearing secret
                        values.
                      </p>
                    ) : null}
                    {activeEnvironment.variables.length === 0 ? (
                      <p className="text-[10px] text-faint">
                        No variables yet. Reference them in requests with{" "}
                        <code className="font-mono">{"{{NAME}}"}</code>.
                      </p>
                    ) : (
                      activeEnvironment.variables.map((variable, index) => {
                        const key = `${activeEnvironment.id}:${variable.name}`;
                        const present =
                          secretStatuses.find(
                            (status) =>
                              status.environmentId === activeEnvironment.id &&
                              status.name === variable.name
                          )?.present ?? false;
                        return (
                          <div
                            key={`${activeEnvironment.id}:${index}`}
                            className="flex flex-col gap-1.5 rounded border border-line/60 bg-raised/30 p-1.5"
                          >
                            <div className="flex items-center gap-1">
                              <Input
                                aria-label={`Variable ${index + 1} name`}
                                className={field}
                                value={variable.name}
                                onChange={(event) =>
                                  patchVariable(
                                    activeEnvironment.id,
                                    index,
                                    { name: event.target.value }
                                  )
                                }
                                placeholder="NAME"
                              />
                              <Button
                                type="button"
                                variant="ghost"
                                size="icon-xs"
                                className={iconButton}
                                onClick={() =>
                                  removeVariable(activeEnvironment.id, index)
                                }
                                aria-label={`Remove variable ${
                                  variable.name || index + 1
                                }`}
                                title="Remove variable"
                              >
                                <Trash2 aria-hidden="true" size={11} />
                              </Button>
                            </div>
                            <div className="flex items-center gap-1.5">
                              <Checkbox
                                id={`api-variable-secret-${activeEnvironment.id}-${index}`}
                                checked={variable.secret}
                                onCheckedChange={(checked) =>
                                  toggleVariableSecret(
                                    activeEnvironment.id,
                                    index,
                                    checked === true
                                  )
                                }
                              />
                              <Label
                                htmlFor={`api-variable-secret-${activeEnvironment.id}-${index}`}
                                className="text-[10px] font-normal text-muted-foreground"
                              >
                                Secret stored in OS credential store
                              </Label>
                            </div>
                            {variable.secret ? (
                              <>
                                <div className="flex items-center gap-1">
                                  <Input
                                    type="password"
                                    autoComplete="off"
                                    aria-label={`Secret value for ${variable.name}`}
                                    className={field}
                                    placeholder={
                                      present
                                        ? "Stored — enter a new value to replace"
                                        : "Enter secret value"
                                    }
                                    value={secretInputs[key] ?? ""}
                                    onChange={(event) =>
                                      setSecretInputs((current) => ({
                                        ...current,
                                        [key]: event.target.value,
                                      }))
                                    }
                                    disabled={dirty || controlsDisabled}
                                  />
                                  <Button
                                    type="button"
                                    variant="secondary"
                                    size="xs"
                                    onClick={() =>
                                      void saveSecret(
                                        activeEnvironment.id,
                                        variable.name
                                      )
                                    }
                                    disabled={
                                      dirty ||
                                      controlsDisabled ||
                                      !(secretInputs[key] ?? "").length
                                    }
                                  >
                                    Store
                                  </Button>
                                  <Button
                                    type="button"
                                    variant="ghost"
                                    size="xs"
                                    onClick={() =>
                                      void clearSecret(
                                        activeEnvironment.id,
                                        variable.name
                                      )
                                    }
                                    disabled={dirty || controlsDisabled || !present}
                                  >
                                    Clear
                                  </Button>
                                </div>
                                <span
                                  className={cn(
                                    "text-[9.5px] leading-relaxed",
                                    present ? "text-success" : "text-faint"
                                  )}
                                >
                                  {present
                                    ? "Stored in the OS credential store"
                                    : "Not stored — requests using this variable fail until a value is stored."}
                                </span>
                              </>
                            ) : (
                              <Input
                                aria-label={`Value for ${variable.name}`}
                                className={field}
                                value={variable.value ?? ""}
                                onChange={(event) =>
                                  patchVariable(
                                    activeEnvironment.id,
                                    index,
                                    { value: event.target.value }
                                  )
                                }
                                placeholder="Value"
                              />
                            )}
                          </div>
                        );
                      })
                    )}
                  </>
                )}
              </div>
            </Panel>
          </div>

          <div className="flex min-w-0 flex-col gap-3">
            <Panel
              title={activeRequest ? "Saved request" : "Request"}
              meta={activeRequest ? "Editing saved request" : "Working draft"}
              action={
                <div className="flex items-center gap-1">
                  <Button
                    type="button"
                    variant="ghost"
                    size="xs"
                    onClick={newDraft}
                    disabled={!api?.live}
                  >
                    New draft
                  </Button>
                  <Button
                    type="button"
                    variant="secondary"
                    size="xs"
                    onClick={saveRequest}
                    disabled={!api?.live}
                  >
                    <Save aria-hidden="true" size={11} /> Save request
                  </Button>
                </div>
              }
            >
              <div className="flex flex-col gap-3">
                <div className="grid grid-cols-[104px_minmax(0,1fr)_auto] gap-2">
                  <Select
                    value={draft.method}
                    onValueChange={(value) =>
                      setDraft((current) => ({
                        ...current,
                        method: value,
                      }))
                    }
                  >
                    <SelectTrigger
                      aria-label="HTTP method"
                      className={`${field} w-full justify-between`}
                    >
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      {METHODS.map((method) => (
                        <SelectItem
                          key={method}
                          value={method}
                          className="text-[11px]"
                        >
                          {method}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                  <Input
                    aria-label="Request URL"
                    className={`${field} font-mono`}
                    value={draft.url}
                    onChange={(event) =>
                      setDraft((current) => ({
                        ...current,
                        url: event.target.value,
                      }))
                    }
                    placeholder="https://api.example.com/users/{{USER_ID}}"
                    spellCheck={false}
                  />
                  <Button
                    type="button"
                    onClick={() => void send()}
                    disabled={controlsDisabled || dirty}
                    title={
                      dirty
                        ? "Save or discard workspace changes before sending: variables resolve from the saved environment."
                        : "Send this request explicitly through the local engine"
                    }
                  >
                    <Send aria-hidden="true" size={12} />{" "}
                    {busy === "send" ? "Sending…" : "Send request"}
                  </Button>
                </div>
                <div className="grid gap-2 md:grid-cols-2">
                  <div className="grid gap-1 text-[10px] text-muted-foreground">
                    <Label
                      htmlFor="api-request-name"
                      className="text-[10px] font-normal"
                    >
                      Request name
                    </Label>
                    <Input
                      id="api-request-name"
                      className={field}
                      value={draft.name}
                      onChange={(event) =>
                        setDraft((current) => ({
                          ...current,
                          name: event.target.value,
                        }))
                      }
                      placeholder="Used when saving and in history"
                    />
                  </div>
                  <div className="grid gap-1 text-[10px] text-muted-foreground">
                    <Label
                      htmlFor="api-auth-helper"
                      className="text-[10px] font-normal"
                    >
                      Authentication helper
                    </Label>
                    <Select
                      value={draft.authType}
                      onValueChange={(value) =>
                        setDraft((current) => ({
                          ...current,
                          authType: value as AuthType,
                        }))
                      }
                    >
                      <SelectTrigger
                        id="api-auth-helper"
                        className={`${field} w-full justify-between`}
                      >
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent className="min-w-[280px]">
                        <SelectItem value="none" className="text-[11px]">
                          None
                        </SelectItem>
                        <SelectItem value="bearer" className="text-[11px]">
                          Bearer token from environment variable
                        </SelectItem>
                        <SelectItem value="basic" className="text-[11px]">
                          Basic auth (password from environment variable)
                        </SelectItem>
                        <SelectItem value="apiKey" className="text-[11px]">
                          API key header from environment variable
                        </SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                </div>
                {draft.authType !== "none" ? (
                  <div className="grid gap-2 rounded border border-line/60 bg-raised/30 p-2 md:grid-cols-2">
                    {draft.authType === "basic" ? (
                      <div className="grid gap-1 text-[10px] text-muted-foreground">
                        <Label
                          htmlFor="api-basic-username"
                          className="text-[10px] font-normal"
                        >
                          Username
                        </Label>
                        <Input
                          id="api-basic-username"
                          className={field}
                          value={draft.basicUsername}
                          onChange={(event) =>
                            setDraft((current) => ({
                              ...current,
                              basicUsername: event.target.value,
                            }))
                          }
                          placeholder="developer"
                          spellCheck={false}
                        />
                      </div>
                    ) : null}
                    {draft.authType === "apiKey" ? (
                      <div className="grid gap-1 text-[10px] text-muted-foreground">
                        <Label
                          htmlFor="api-api-key-header"
                          className="text-[10px] font-normal"
                        >
                          Header name
                        </Label>
                        <Input
                          id="api-api-key-header"
                          className={`${field} font-mono`}
                          value={draft.apiKeyHeader}
                          onChange={(event) =>
                            setDraft((current) => ({
                              ...current,
                              apiKeyHeader: event.target.value,
                            }))
                          }
                          placeholder="X-API-Key"
                          spellCheck={false}
                        />
                      </div>
                    ) : null}
                    {draft.authType !== "basic" ? (
                      <div className="grid gap-1 text-[10px] text-muted-foreground">
                        <Label
                          htmlFor="api-auth-variable"
                          className="text-[10px] font-normal"
                        >
                          {draft.authType === "bearer"
                            ? "Token variable"
                            : "API key variable"}
                        </Label>
                        <Input
                          id="api-auth-variable"
                          className={`${field} font-mono`}
                          value={draft.authVariable}
                          onChange={(event) =>
                            setDraft((current) => ({
                              ...current,
                              authVariable: event.target.value,
                            }))
                          }
                          placeholder="TOKEN"
                          spellCheck={false}
                        />
                      </div>
                    ) : (
                      <div className="grid gap-1 text-[10px] text-muted-foreground">
                        <Label
                          htmlFor="api-password-variable"
                          className="text-[10px] font-normal"
                        >
                          Password variable
                        </Label>
                        <Input
                          id="api-password-variable"
                          className={`${field} font-mono`}
                          value={draft.passwordVariable}
                          onChange={(event) =>
                            setDraft((current) => ({
                              ...current,
                              passwordVariable: event.target.value,
                            }))
                          }
                          placeholder="PASSWORD"
                          spellCheck={false}
                        />
                      </div>
                    )}
                    <p className="text-[10px] leading-relaxed text-faint md:col-span-2">
                      Enter the environment variable name, not the secret value.
                      The value is resolved from the selected environment only
                      when you send the request.
                    </p>
                  </div>
                ) : null}
                <div className="grid gap-3 md:grid-cols-2">
                  <div className="flex min-w-0 flex-col gap-1.5">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[10px] text-muted-foreground">
                        Headers
                      </span>
                      <Button
                        type="button"
                        variant="ghost"
                        size="xs"
                        onClick={() =>
                          setDraft((current) => ({
                            ...current,
                            headers: [
                              ...current.headers,
                              { name: "", value: "" },
                            ],
                          }))
                        }
                      >
                        <Plus aria-hidden="true" size={11} /> Header
                      </Button>
                    </div>
                    {draft.headers.length === 0 ? (
                      <p className="text-[10px] leading-relaxed text-faint">
                        No headers. Sensitive headers such as Authorization must
                        use <code className="font-mono">{"{{VARIABLE}}"}</code>{" "}
                        placeholders or the authentication helper.
                      </p>
                    ) : (
                      draft.headers.map((header, index) => (
                        <div
                          key={index}
                          className="grid grid-cols-[minmax(88px,0.8fr)_minmax(0,1.2fr)_auto] gap-1"
                        >
                          <Input
                            aria-label={`Header ${index + 1} name`}
                            className={field}
                            value={header.name}
                            onChange={(event) =>
                              setDraft((current) => ({
                                ...current,
                                headers: current.headers.map((item, position) =>
                                  position === index
                                    ? { ...item, name: event.target.value }
                                    : item
                                ),
                              }))
                            }
                            placeholder="Header name"
                            spellCheck={false}
                          />
                          <Input
                            aria-label={`Header ${index + 1} value`}
                            className={field}
                            value={header.value}
                            onChange={(event) =>
                              setDraft((current) => ({
                                ...current,
                                headers: current.headers.map((item, position) =>
                                  position === index
                                    ? { ...item, value: event.target.value }
                                    : item
                                ),
                              }))
                            }
                            placeholder="value or {{VARIABLE}}"
                            spellCheck={false}
                          />
                          <Button
                            type="button"
                            variant="ghost"
                            size="icon-xs"
                            className={iconButton}
                            onClick={() =>
                              setDraft((current) => ({
                                ...current,
                                headers: current.headers.filter(
                                  (_item, position) => position !== index
                                ),
                              }))
                            }
                            aria-label={`Remove header ${index + 1}`}
                            title="Remove header"
                          >
                            <Trash2 aria-hidden="true" size={11} />
                          </Button>
                        </div>
                      ))
                    )}
                  </div>
                  <div className="flex min-w-0 flex-col gap-1 text-[10px] text-muted-foreground">
                    <Label
                      htmlFor="api-request-body"
                      className="text-[10px] font-normal"
                    >
                      Request body
                    </Label>
                    <Textarea
                      id="api-request-body"
                      className={`${area} min-h-24 resize-y font-mono`}
                      value={draft.body}
                      onChange={(event) =>
                        setDraft((current) => ({
                          ...current,
                          body: event.target.value,
                        }))
                      }
                      placeholder="JSON or plain text. Reference variables with {{NAME}}."
                      spellCheck={false}
                    />
                  </div>
                </div>
                <p className="text-[10px] leading-relaxed text-faint">
                  Every request is an explicit action. Sending uses the selected
                  environment for{" "}
                  <code className="font-mono">{"{{variable}}"}</code>{" "}
                  placeholders and authentication helpers; secret values are read
                  from the operating system credential store only at send time.
                </p>
              </div>
            </Panel>

            {sendError ? (
              <Alert variant="destructive">
                <AlertDescription className="text-[11px]">
                  {sendError}
                </AlertDescription>
              </Alert>
            ) : null}
            {response ? (
              <Panel
                title="Response"
                meta={`${response.status} ${response.statusText} · ${response.durationMs} ms`}
                flush
              >
                <Collapsible className="border-b border-line px-3 py-2 text-[10px]">
                  <CollapsibleTrigger asChild>
                    <Button
                      type="button"
                      variant="ghost"
                      size="xs"
                      className="h-auto justify-start p-0 font-normal text-muted-foreground hover:bg-transparent"
                    >
                      {response.headers.length} response headers
                    </Button>
                  </CollapsibleTrigger>
                  <CollapsibleContent>
                    <pre className="mt-2 overflow-auto whitespace-pre-wrap font-mono">
                      {response.headers
                        .map(([name, value]) => `${name}: ${value}`)
                        .join("\n")}
                    </pre>
                  </CollapsibleContent>
                </Collapsible>
                <pre className="max-h-[50vh] overflow-auto p-3 font-mono text-[11px] leading-relaxed">
                  {formatBody(response.body)}
                </pre>
              </Panel>
            ) : (
              <Panel
                title="Response"
                meta={busy === "send" ? "Waiting for response…" : "Ready"}
              >
                <p className="text-[11px] text-muted-foreground">
                  Send a request to inspect its status, headers, response body,
                  and elapsed time. Sending is never automatic.
                </p>
              </Panel>
            )}
          </div>

          <div className="flex min-w-0 flex-col gap-3">
            <Panel
              title="History"
              meta={`${history.length} stored`}
              action={
                <Button
                  type="button"
                  variant="ghost"
                  size="xs"
                  onClick={() => void clearHistory()}
                  disabled={
                    !api?.live || history.length === 0 || busy !== null
                  }
                >
                  <Trash2 aria-hidden="true" size={11} /> Clear
                </Button>
              }
              flush
            >
              {history.length === 0 ? (
                <p className="p-3 text-[10.5px] leading-relaxed text-muted-foreground">
                  No requests sent in this workspace yet. History records the
                  method, redacted URL, environment name, status or redacted
                  error, and timing. Request headers and bodies are never stored.
                </p>
              ) : (
                <div className="flex max-h-[56vh] flex-col divide-y divide-line/60 overflow-auto">
                  {history.map((entry) => (
                    <article
                      key={entry.id}
                      className="flex flex-col gap-1 px-3 py-2"
                    >
                      <div className="flex items-center gap-1.5">
                        <Badge variant="outline">{entry.method}</Badge>
                        {entry.status !== undefined ? (
                          <Badge
                            variant={entry.status >= 400 ? "warning" : "success"}
                          >
                            {entry.status}
                            {entry.statusText ? ` ${entry.statusText}` : ""}
                          </Badge>
                        ) : (
                          <Badge variant="destructive">Failed</Badge>
                        )}
                        <span
                          className="ml-auto text-[9.5px] text-faint"
                          title={entry.recordedAt}
                        >
                          {relativeTime(entry.recordedAt)}
                        </span>
                      </div>
                      <code
                        className="break-all font-mono text-[10px] text-foreground"
                        title={entry.url}
                      >
                        {entry.url}
                      </code>
                      <div className="flex flex-wrap items-center gap-x-2 text-[9.5px] text-muted-foreground">
                        {entry.requestName ? (
                          <span>{entry.requestName}</span>
                        ) : null}
                        {entry.environmentName ? (
                          <span>env: {entry.environmentName}</span>
                        ) : null}
                        {entry.durationMs !== undefined ? (
                          <span>{entry.durationMs} ms</span>
                        ) : null}
                      </div>
                      {entry.error ? (
                        <p className="text-[10px] leading-relaxed text-destructive">
                          {entry.error}
                        </p>
                      ) : null}
                    </article>
                  ))}
                </div>
              )}
            </Panel>

            <Panel title="Local storage and redaction">
              <div className="flex flex-col gap-2 text-[10px] leading-relaxed text-muted-foreground">
                <div className="flex items-start gap-2">
                  <LockKeyhole aria-hidden="true"
                    size={13}
                    className="mt-px shrink-0 text-success"
                  />
                  <p>
                    Secret values live only in the operating system credential
                    store. Collections and environment metadata keep only the
                    secret variable name and flag; secret values are never
                    returned to this view or written to project files.
                  </p>
                </div>
                <p>
                  Collections, non-secret variables, and history are saved in
                  the local Developaa engine for this workspace. History stores
                  redacted URLs and redacted errors; headers and bodies are
                  excluded.
                </p>
                <p>
                  Import and export exchange collections and environment
                  metadata only. Imports merge without overwriting existing
                  items and never include secret values or history.
                </p>
                <p>
                  Secret variables removed or renamed in a saved workspace have
                  their stored credential cleaned up. Removing a workspace
                  deletes its stored API secrets.
                </p>
              </div>
            </Panel>
          </div>
        </div>
      )}
    </div>
  );
}
