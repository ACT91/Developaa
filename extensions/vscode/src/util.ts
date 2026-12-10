import { createHash } from "crypto";
import * as path from "path";

export function workspaceIdFor(folderPath: string): string {
  // Keep this normalization aligned with `path_key` in
  // crates/developaa-projects/src/identity.rs. Windows paths are
  // case-insensitive and may arrive with either separator; POSIX paths are
  // case-sensitive and only lose a redundant trailing separator.
  let normalized =
    process.platform === "win32" ? folderPath.replace(/\//g, "\\") : folderPath;
  if (process.platform === "win32") {
    normalized = normalized
      .replace(/^\\\\\?\\UNC\\/i, "\\\\")
      .replace(/^\\\\\?\\/i, "");
    if (normalized.length > 3) {
      normalized = normalized.replace(/\\+$/, "");
    }
    normalized = normalized.toLowerCase();
  } else if (normalized.length > 1) {
    normalized = normalized.replace(/\/+$/, "");
  }
  const digest = createHash("sha1").update(normalized).digest("hex").slice(0, 20);
  return `ws-${digest}`;
}

export function toRelative(root: string, file: string): string {
  return path.relative(root, file).split(path.sep).join("/");
}

export function debounce<T extends (...args: never[]) => void>(
  fn: T,
  delayMs: number
): (...args: Parameters<T>) => void {
  let timer: NodeJS.Timeout | undefined;
  return (...args: Parameters<T>) => {
    if (timer) {
      clearTimeout(timer);
    }
    timer = setTimeout(() => {
      timer = undefined;
      fn(...args);
    }, delayMs);
  };
}

export function clampString(value: string, limit: number): string {
  return value.length <= limit ? value : value.slice(0, limit);
}

export function errorMessage(error: unknown): string {
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}
