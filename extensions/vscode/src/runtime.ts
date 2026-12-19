import * as vscode from "vscode";

import {
  defaultRuntimeFile,
  readRuntimeInfo as readRuntimeInfoAt,
  runtimeDirectoryFor,
} from "./runtime-info";
import { RuntimeInfo } from "./types";

export { defaultRuntimeFile };

/**
 * Mirrors developaa-common::paths. Keep these paths in sync with the Rust
 * engine; the handshake file is the only discovery mechanism the extension
 * needs.
 */
export function runtimeFile(): string {
  const configured = vscode.workspace
    .getConfiguration("developaa")
    .get<string>("runtimeFile", "")
    .trim();
  return configured.length > 0 ? configured : defaultRuntimeFile();
}

export function readRuntimeInfo(file = runtimeFile()): RuntimeInfo | undefined {
  return readRuntimeInfoAt(file);
}

export function runtimeDirectory(): string {
  return runtimeDirectoryFor(runtimeFile());
}
