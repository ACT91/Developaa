import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";

import { RuntimeInfo } from "./types";

/**
 * Mirrors developaa-common::paths. Keep these paths in sync with the Rust
 * engine; the handshake file is the only discovery mechanism the extension
 * needs.
 */
export function defaultRuntimeFile(): string {
  if (process.platform === "win32") {
    const local = process.env.LOCALAPPDATA;
    if (local) {
      return path.join(local, "Developaa", "runtime.json");
    }
    const profile = process.env.USERPROFILE;
    if (profile) {
      return path.join(profile, "AppData", "Local", "Developaa", "runtime.json");
    }
    return path.join(os.tmpdir(), "Developaa", "runtime.json");
  }

  const runtimeDir = process.env.XDG_RUNTIME_DIR;
  if (runtimeDir) {
    return path.join(runtimeDir, "developaa", "runtime.json");
  }
  const dataDir = process.env.XDG_DATA_HOME;
  if (dataDir) {
    return path.join(dataDir, "developaa", "runtime.json");
  }
  const home = process.env.HOME;
  if (home) {
    return path.join(home, ".local", "share", "developaa", "runtime.json");
  }
  return path.join(os.tmpdir(), "Developaa", "runtime.json");
}

export function runtimeFile(): string {
  const configured = vscode.workspace
    .getConfiguration("developaa")
    .get<string>("runtimeFile", "")
    .trim();
  return configured.length > 0 ? configured : defaultRuntimeFile();
}

export function readRuntimeInfo(file = runtimeFile()): RuntimeInfo | undefined {
  try {
    const raw = fs.readFileSync(file, "utf8");
    const parsed = JSON.parse(raw) as Partial<RuntimeInfo>;
    if (
      typeof parsed.endpoint !== "string" ||
      typeof parsed.token !== "string" ||
      typeof parsed.protocolVersion !== "string"
    ) {
      return undefined;
    }
    return parsed as RuntimeInfo;
  } catch {
    return undefined;
  }
}

export function runtimeDirectory(): string {
  return path.dirname(runtimeFile());
}
