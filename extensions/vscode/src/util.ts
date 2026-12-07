import { createHash } from "crypto";
import * as path from "path";

export function workspaceIdFor(folderPath: string): string {
  const digest = createHash("sha1")
    .update(folderPath.toLowerCase())
    .digest("hex")
    .slice(0, 20);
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
