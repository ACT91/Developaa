import * as path from "path";
import * as vscode from "vscode";

import { EditorActivityPayload } from "../types";
import { toRelative } from "../util";

export function collectActivity(root: string): EditorActivityPayload {
  const updatedAt = new Date().toISOString();
  const editor = vscode.window.activeTextEditor;

  if (
    !editor ||
    editor.document.uri.scheme !== "file" ||
    !isInside(root, editor.document.uri.fsPath)
  ) {
    return { updatedAt };
  }

  return {
    activeFile: toRelative(root, editor.document.uri.fsPath),
    languageId: editor.document.languageId,
    updatedAt,
  };
}

function isInside(root: string, file: string): boolean {
  const normalize = (value: string) =>
    process.platform === "win32" ? value.toLowerCase() : value;
  const relative = path.relative(normalize(root), normalize(file));
  return (
    relative.length > 0 &&
    !relative.startsWith("..") &&
    !path.isAbsolute(relative)
  );
}
