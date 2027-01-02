import { FileDiff } from "lucide-react";
import { useMemo } from "react";

import type { GitDiffSection, GitFileDiff } from "../lib/types";
import { cn } from "../lib/utils";

type DiffLineKind = "add" | "del" | "hunk" | "meta" | "context";

interface DiffLine {
  kind: DiffLineKind;
  oldNumber: string;
  newNumber: string;
  text: string;
}

const SECTION_LABELS: Record<string, string> = {
  staged: "Staged changes (index)",
  unstaged: "Unstaged changes (working tree)",
  untracked: "Untracked file",
};

function sectionLabel(kind: string): string {
  return SECTION_LABELS[kind] ?? `${kind} changes`;
}

function signedLine(
  text: string,
  kind: DiffLineKind,
  sign: string
): { text: string; sign: string; kind: DiffLineKind } {
  if (kind === "add" || kind === "del") {
    return { text: text.slice(1), sign, kind };
  }
  if (kind === "context") {
    return { text: text.slice(1), sign, kind };
  }
  return { text, sign: "", kind };
}

function parseDiffLines(diff: string): DiffLine[] {
  const lines: DiffLine[] = [];
  let oldLine: number | null = null;
  let newLine: number | null = null;
  const normalized = diff.replace(/\r\n/g, "\n");

  for (const raw of normalized.split("\n")) {
    if (raw.startsWith("@@")) {
      const match = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(raw);
      oldLine = match ? Number(match[1]) : null;
      newLine = match ? Number(match[2]) : null;
      lines.push({ kind: "hunk", oldNumber: "", newNumber: "", text: raw });
      continue;
    }
    const isMeta =
      raw.startsWith("diff --git ") ||
      raw.startsWith("index ") ||
      raw.startsWith("--- ") ||
      raw.startsWith("+++ ") ||
      raw.startsWith("new file mode") ||
      raw.startsWith("deleted file mode") ||
      raw.startsWith("old mode") ||
      raw.startsWith("new mode") ||
      raw.startsWith("similarity index") ||
      raw.startsWith("rename from") ||
      raw.startsWith("rename to") ||
      raw.startsWith("Binary files ") ||
      raw.startsWith("GIT binary patch") ||
      raw.startsWith("\\ No newline");
    if (isMeta || oldLine === null || newLine === null) {
      if (raw !== "") {
        lines.push({ kind: "meta", oldNumber: "", newNumber: "", text: raw });
      }
      continue;
    }
    const parsed = signedLine(
      raw,
      raw.startsWith("+")
        ? "add"
        : raw.startsWith("-")
          ? "del"
          : "context",
      raw.slice(0, 1)
    );
    if (parsed.kind === "add") {
      lines.push({
        kind: "add",
        oldNumber: "",
        newNumber: String(newLine),
        text: parsed.text,
      });
      newLine += 1;
    } else if (parsed.kind === "del") {
      lines.push({
        kind: "del",
        oldNumber: String(oldLine),
        newNumber: "",
        text: parsed.text,
      });
      oldLine += 1;
    } else {
      lines.push({
        kind: "context",
        oldNumber: String(oldLine),
        newNumber: String(newLine),
        text: parsed.text,
      });
      oldLine += 1;
      newLine += 1;
    }
  }
  return lines;
}

const LINE_TONES: Record<DiffLineKind, string> = {
  add: "bg-success/10 text-foreground",
  del: "bg-destructive/10 text-foreground",
  hunk: "bg-info/10 text-info",
  meta: "text-faint",
  context: "text-muted-foreground",
};

const SIGN_TONES: Record<DiffLineKind, string> = {
  add: "text-success",
  del: "text-destructive",
  hunk: "text-info",
  meta: "text-faint",
  context: "text-faint",
};

const SECTION_TONES: Record<string, string> = {
  staged: "border-success/30 bg-success/10 text-success",
  unstaged: "border-warning/30 bg-warning/10 text-warning",
  untracked: "border-info/30 bg-info/10 text-info",
};

function DiffSectionBlock({
  section,
  binary,
}: {
  section: GitDiffSection;
  binary: boolean;
}) {
  const lines = useMemo(() => parseDiffLines(section.diff), [section.diff]);
  const label = sectionLabel(section.kind);
  const hasText = section.diff.trim().length > 0;

  return (
    <section
      className="diff-section border-b border-line last:border-b-0"
      aria-label={label}
    >
      <header className="diff-section-head sticky top-0 z-10 flex flex-wrap items-center gap-2 border-b border-line bg-raised/95 px-3 py-1 text-[10px]">
        <span
          className={cn(
            "inline-flex items-center rounded-[3px] border px-1.5 py-0.5 text-[9.5px] font-medium",
            SECTION_TONES[section.kind] ??
              "border-line bg-overlay text-muted-foreground"
          )}
        >
          {label}
        </span>
        {section.truncated ? (
          <span className="inline-flex items-center rounded-[3px] border border-warning/30 bg-warning/10 px-1.5 py-0.5 text-[9.5px] font-medium text-warning">
            Truncated at 256 KB
          </span>
        ) : null}
        {binary ? (
          <span className="inline-flex items-center rounded-[3px] border border-line bg-overlay px-1.5 py-0.5 text-[9.5px] font-medium text-faint">
            Binary diff
          </span>
        ) : null}
      </header>
      {!hasText ? (
        <div className="px-3 py-3 text-[11px] text-muted-foreground">
          {binary
            ? "Binary file changes cannot be displayed as text. Switch to Source for a preview or open the file in your editor."
            : "No text diff was returned for this section."}
        </div>
      ) : (
        <div className="min-w-max py-1 font-mono text-[10.5px] leading-[1.55]">
          {lines.map((line, index) => (
            <div
              key={`${line.kind}-${index}-${line.oldNumber}-${line.newNumber}`}
              className={cn(
                "diff-line flex min-w-full items-start whitespace-pre",
                LINE_TONES[line.kind]
              )}
            >
              <span className="diff-line-old w-10 shrink-0 border-r border-line/40 pr-1.5 text-right text-[9.5px] text-faint select-none tabular-nums">
                {line.oldNumber}
              </span>
              <span className="diff-line-new w-10 shrink-0 border-r border-line/40 pr-1.5 text-right text-[9.5px] text-faint select-none tabular-nums">
                {line.newNumber}
              </span>
              <span
                className={cn(
                  "diff-line-sign w-4 shrink-0 text-center select-none",
                  SIGN_TONES[line.kind]
                )}
              >
                {line.kind === "add"
                  ? "+"
                  : line.kind === "del"
                    ? "-"
                    : line.kind === "context"
                      ? " "
                      : ""}
              </span>
              <code className="diff-line-text block pr-4 pl-1 font-mono">
                {line.text || " "}
              </code>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}

export function DiffViewer({ diff }: { diff: GitFileDiff }) {
  const sectionCount = diff.sections.length;

  if (sectionCount === 0) {
    return (
      <div className="flex h-full items-center justify-center p-6 text-center">
        <div className="max-w-md space-y-1.5">
          <FileDiff aria-hidden="true" size={22} className="mx-auto text-faint" />
          <p className="text-[11.5px] font-medium text-foreground">
            No staged or unstaged changes were returned
          </p>
          <p className="text-[11px] leading-relaxed text-muted-foreground">
            The file may have been reverted or the working tree changed after
            the snapshot was collected. Switch to Source to read the file or
            open it in your editor.
          </p>
        </div>
      </div>
    );
  }

  return (
    <div
      className="diff-viewer h-full overflow-auto bg-surface"
      aria-label={`Diff for ${diff.path}`}
      data-testid="diff-viewer"
    >
      {diff.sections.map((section, index) => (
        <DiffSectionBlock
          key={`${section.kind}-${index}`}
          section={section}
          binary={diff.binary}
        />
      ))}
    </div>
  );
}
