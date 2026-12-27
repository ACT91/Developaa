import { useCallback, useEffect, useRef, useState } from "react";

import type { ApiClient } from "../lib/api";
import type {
  ConnectorInstallResult,
  ConnectorStatus,
} from "../lib/types";

export interface ConnectorSetupController {
  status: ConnectorStatus | null;
  loading: boolean;
  installing: string | null;
  opening: boolean;
  statusError: string | null;
  actionError: string | null;
  notice: string | null;
  refresh: () => Promise<void>;
  install: (editorId?: string) => Promise<ConnectorInstallResult | null>;
  openLocation: (kind: "package" | "folder") => Promise<void>;
  clearMessages: () => void;
}

export function useConnectorSetup(
  api: ApiClient | null,
  refreshKey?: number | string | null
): ConnectorSetupController {
  const [status, setStatus] = useState<ConnectorStatus | null>(null);
  const [loading, setLoading] = useState(false);
  const [installing, setInstalling] = useState<string | null>(null);
  const [opening, setOpening] = useState(false);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const statusRequest = useRef(0);

  const refresh = useCallback(async () => {
    if (!api) {
      return;
    }
    const request = ++statusRequest.current;
    setLoading(true);
    try {
      const next = await api.getConnectorStatus();
      if (statusRequest.current === request) {
        setStatus(next);
        setStatusError(null);
      }
    } catch (caught) {
      if (statusRequest.current === request) {
        setStatusError(caught instanceof Error ? caught.message : String(caught));
      }
    } finally {
      if (statusRequest.current === request) {
        setLoading(false);
      }
    }
  }, [api]);

  useEffect(() => {
    void refresh();
  }, [refresh, refreshKey]);

  const install = useCallback(
    async (editorId?: string): Promise<ConnectorInstallResult | null> => {
      if (!api) {
        setActionError(
          "Editor connector installation requires the desktop application."
        );
        return null;
      }
      setInstalling(editorId ?? "default");
      setActionError(null);
      setNotice(null);
      try {
        const result = await api.installConnectorExtension(editorId);
        setStatus(result.status);
        setNotice(result.message);
        setStatusError(null);
        return result;
      } catch (caught) {
        setActionError(caught instanceof Error ? caught.message : String(caught));
        return null;
      } finally {
        setInstalling(null);
      }
    },
    [api]
  );

  const openLocation = useCallback(
    async (kind: "package" | "folder") => {
      if (!api) {
        setActionError(
          "Opening the bundled editor connector requires the desktop application."
        );
        return;
      }
      setOpening(true);
      setActionError(null);
      setNotice(null);
      try {
        await api.openConnectorLocation(kind);
        setNotice(
          kind === "package"
            ? "Opened the bundled extension package in your file manager."
            : "Opened the bundled extension folder in your file manager."
        );
      } catch (caught) {
        setActionError(caught instanceof Error ? caught.message : String(caught));
      } finally {
        setOpening(false);
      }
    },
    [api]
  );

  const clearMessages = useCallback(() => {
    setActionError(null);
    setNotice(null);
  }, []);

  return {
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
    clearMessages,
  };
}
