import * as path from "path";
import * as vscode from "vscode";

import { DiagnosticPayload } from "../types";
import { clampString, toRelative } from "../util";

const SEVERITY_RANK: Record<DiagnosticPayload["severity"], number> = {
  error: 0,
  warning: 1,
  information: 2,
  hint: 3,
};

export function collectDiagnostics(
  root: string,
  maxDiagnostics: number
): DiagnosticPayload[] {
  const items: DiagnosticPayload[] = [];

  for (const [uri, diagnostics] of vscode.languages.getDiagnostics()) {
    if (uri.scheme !== "file" || !isInside(root, uri.fsPath)) {
      continue;
    }

    const file = toRelative(root, uri.fsPath);
    if (!file) {
      continue;
    }

    for (const diagnostic of diagnostics) {
      const message = diagnostic.message.trim();
      if (!message) {
        continue;
      }

      items.push({
        file: clampString(file, 1_024),
        severity: mapSeverity(diagnostic.severity),
        code: diagnostic.code === undefined ? undefined : codeToString(diagnostic.code),
        source: diagnostic.source
          ? clampString(diagnostic.source, 200)
          : undefined,
        message: clampString(message, 2_000),
        line: Math.max(1, diagnostic.range.start.line + 1),
        column: Math.max(1, diagnostic.range.start.character + 1),
      });
    }
  }

  items.sort((left, right) => {
    const severity =
      SEVERITY_RANK[left.severity] - SEVERITY_RANK[right.severity];
    return (
      severity ||
      left.file.localeCompare(right.file) ||
      left.line - right.line ||
      left.column - right.column
    );
  });

  return items.slice(0, Math.max(1, maxDiagnostics));
}

function mapSeverity(
  severity: vscode.DiagnosticSeverity
): DiagnosticPayload["severity"] {
  switch (severity) {
    case vscode.DiagnosticSeverity.Error:
      return "error";
    case vscode.DiagnosticSeverity.Warning:
      return "warning";
    case vscode.DiagnosticSeverity.Information:
      return "information";
    default:
      return "hint";
  }
}

function codeToString(
  code: string | number | { value: string | number }
): string | undefined {
  const value = typeof code === "object" ? code.value : code;
  if (value === undefined || value === null) {
    return undefined;
  }
  return clampString(String(value), 200);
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
