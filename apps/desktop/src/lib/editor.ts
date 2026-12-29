import { toast } from "sonner";

import type { ApiClient } from "./api";
import type { OpenLocationOutcome } from "./types";

function separatorFor(rootPath: string): "\\" | "/" {
  return rootPath.includes("\\") || /^[A-Za-z]:/.test(rootPath) ? "\\" : "/";
}

export function projectAbsolutePath(rootPath: string, relative: string): string {
  const separator = separatorFor(rootPath);
  const root = rootPath.replace(/[\\/]+$/, "");
  const segments = relative
    .replace(/\\/g, "/")
    .split("/")
    .filter(Boolean);
  return [root, ...segments].join(separator);
}

export function projectLocationLabel(
  rootPath: string,
  relative: string,
  line?: number,
  column?: number
): string {
  const absolute = projectAbsolutePath(rootPath, relative);
  if (line === undefined || line === null) {
    return absolute;
  }
  return `${absolute}:${Math.max(1, line)}:${Math.max(1, column ?? 1)}`;
}

export async function copyTextToClipboard(text: string): Promise<boolean> {
  try {
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Fall back to a hidden selection when the async clipboard is unavailable.
  }
  try {
    const area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.top = "0";
    area.style.left = "0";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.focus();
    area.select();
    const copied = document.execCommand("copy");
    document.body.removeChild(area);
    return copied;
  } catch {
    return false;
  }
}

export interface OpenProjectLocationOptions {
  api: ApiClient;
  projectId: string;
  rootPath: string;
  path: string;
  line?: number;
  column?: number;
  preferredEditorName?: string;
}

/**
 * Open a project-relative file (and optional line/column) in the first
 * supported VS Code-family editor. The backend falls back to the OS file
 * manager when no editor CLI is detected. If every launch path fails, the
 * absolute path:line:column is copied to the clipboard for manual use.
 */
export async function openProjectInEditor(
  options: OpenProjectLocationOptions
): Promise<OpenLocationOutcome | null> {
  const { api, projectId, rootPath, path, line, column, preferredEditorName } =
    options;
  try {
    const outcome = await api.openInEditor(
      projectId,
      path,
      line,
      column,
      preferredEditorName
    );
    if (outcome.mode === "editor") {
      toast.success(outcome.message);
    } else {
      toast.info(outcome.message);
    }
    return outcome;
  } catch (caught) {
    const message = caught instanceof Error ? caught.message : String(caught);
    const location = projectLocationLabel(rootPath, path, line, column);
    const copied = await copyTextToClipboard(location);
    toast.error("Could not open in editor", {
      description: copied
        ? `${message} Copied ${location} to the clipboard.`
        : `${message} Location: ${location}`,
    });
    return null;
  }
}
