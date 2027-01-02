import {
  ArrowLeft,
  ExternalLink,
  FileCode2,
  FileDiff,
  LockKeyhole,
  MonitorOff,
  RefreshCw,
  X,
} from "lucide-react";
import { lazy, Suspense, useCallback, useEffect, useState } from "react";

import { openProjectInEditor } from "../lib/editor";
import { changedFileBadges, changedFileTitle } from "../lib/git";
import { formatBytes } from "../lib/source";
import type {
  GitChangedFile,
  GitFileDiff,
  SourceFile,
} from "../lib/types";
import { useDevelopaa } from "../state/DevelopaaProvider";
import { DiffViewer } from "./DiffViewer";
import { LoadingState } from "./LoadingState";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import {
  Card,
  CardContent,
  CardFooter,
  CardHeader,
} from "./ui/card";
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "./ui/empty";

interface SourcePreviewProps {
  projectId: string;
  rootPath: string;
  path: string;
  changedFile?: GitChangedFile | null;
  initialMode?: "diff" | "source";
  onClose: () => void;
}

type PreviewMode = "diff" | "source";

const MonacoSource = lazy(() =>
  import("./MonacoSource").then((module) => ({
    default: module.MonacoSource,
  }))
);

function errorText(caught: unknown): string {
  return caught instanceof Error ? caught.message : String(caught);
}

function PreviewError({
  title,
  message,
  onRetry,
}: {
  title: string;
  message: string;
  onRetry: () => void;
}) {
  return (
    <Empty className="h-full gap-2 rounded-none border-0 p-6 md:p-6">
      <EmptyHeader className="max-w-md gap-1.5">
        <EmptyMedia variant="icon" className="mb-0 size-8 rounded-md">
          <MonitorOff aria-hidden="true" size={20} className="text-faint" />
        </EmptyMedia>
        <EmptyTitle className="text-[11.5px] font-medium tracking-normal">
          {title}
        </EmptyTitle>
        <EmptyDescription className="text-[11px] leading-relaxed">
          {message}
        </EmptyDescription>
      </EmptyHeader>
      <EmptyContent className="max-w-none">
        <Button type="button" variant="secondary" size="sm" onClick={onRetry}>
          <RefreshCw aria-hidden="true" size={12} />
          Retry
        </Button>
      </EmptyContent>
    </Empty>
  );
}

export function SourcePreview({
  projectId,
  rootPath,
  path,
  changedFile,
  initialMode,
  onClose,
}: SourcePreviewProps) {
  const { api } = useDevelopaa();
  const canDiff = Boolean(changedFile);
  const preferredMode: PreviewMode =
    canDiff && initialMode !== "source" ? "diff" : "source";
  const [mode, setMode] = useState<PreviewMode>(preferredMode);
  const [file, setFile] = useState<SourceFile | null>(null);
  const [sourceError, setSourceError] = useState<string | null>(null);
  const [sourceLoading, setSourceLoading] = useState(false);
  const [sourceAttempt, setSourceAttempt] = useState(0);
  const [diff, setDiff] = useState<GitFileDiff | null>(null);
  const [diffError, setDiffError] = useState<string | null>(null);
  const [diffLoading, setDiffLoading] = useState(false);
  const [diffAttempt, setDiffAttempt] = useState(0);
  const [opening, setOpening] = useState(false);

  useEffect(() => {
    setMode(preferredMode);
    setFile(null);
    setSourceError(null);
    setDiff(null);
    setDiffError(null);
    setSourceAttempt(0);
    setDiffAttempt(0);
  }, [projectId, path, preferredMode]);

  useEffect(() => {
    if (!api || mode !== "diff" || !canDiff) {
      return;
    }
    let cancelled = false;
    setDiffLoading(true);
    setDiffError(null);
    void api
      .readGitDiff(projectId, path)
      .then((value) => {
        if (!cancelled) {
          setDiff(value);
        }
      })
      .catch((caught) => {
        if (!cancelled) {
          setDiffError(errorText(caught));
        }
      })
      .finally(() => {
        if (!cancelled) {
          setDiffLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, path, mode, canDiff, diffAttempt]);

  useEffect(() => {
    if (!api || mode !== "source") {
      return;
    }
    let cancelled = false;
    setSourceLoading(true);
    setSourceError(null);
    void api
      .readSource(projectId, path)
      .then((value) => {
        if (!cancelled) {
          setFile(value);
        }
      })
      .catch((caught) => {
        if (!cancelled) {
          setSourceError(errorText(caught));
        }
      })
      .finally(() => {
        if (!cancelled) {
          setSourceLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, path, mode, sourceAttempt]);

  const retry = useCallback(() => {
    if (mode === "diff") {
      setDiffAttempt((value) => value + 1);
    } else {
      setSourceAttempt((value) => value + 1);
    }
  }, [mode]);

  const handleOpenInEditor = useCallback(async () => {
    if (!api || opening) {
      return;
    }
    setOpening(true);
    try {
      await openProjectInEditor({
        api,
        projectId,
        rootPath,
        path,
      });
    } finally {
      setOpening(false);
    }
  }, [api, opening, path, projectId, rootPath]);

  return (
    <Card
      className="source-preview flex h-[360px] min-h-0 gap-0 overflow-hidden rounded-lg border-line bg-surface py-0 text-card-foreground shadow-none"
      aria-label={canDiff ? `Diff and source preview: ${path}` : `Source preview: ${path}`}
    >
      <CardHeader className="source-preview-head flex min-h-9 shrink-0 flex-wrap flex-row items-center gap-2 space-y-0 rounded-none border-b border-line bg-raised/60 px-3 py-1 [.border-b]:pb-1">
        <Button
          type="button"
          variant="ghost"
          size="xs"
          className="h-6 shrink-0 gap-1 rounded-[3px] px-1.5 text-[10px] text-muted-foreground"
          onClick={onClose}
          aria-label="Back to project"
        >
          <ArrowLeft aria-hidden="true" size={12} />
          Back
        </Button>
        <div className="flex min-w-0 flex-1 items-center gap-1.5">
          {mode === "diff" ? (
            <FileDiff aria-hidden="true" size={13} className="shrink-0 text-info" />
          ) : (
            <FileCode2 aria-hidden="true" size={13} className="shrink-0 text-success" />
          )}
          <code
            className="min-w-0 flex-1 truncate font-mono text-[11px] text-foreground"
            title={changedFile ? changedFileTitle(changedFile) : path}
          >
            {path}
          </code>
          {changedFile ? (
            <span className="hidden flex-wrap items-center gap-1 md:inline-flex">
              {changedFileBadges(changedFile).map((badge) => (
                <span
                  key={badge.label}
                  className={`inline-flex shrink-0 items-center rounded-[3px] border px-1 py-0.5 text-[9px] font-medium ${badge.tone}`}
                  title={badge.title}
                >
                  {badge.label}
                </span>
              ))}
            </span>
          ) : null}
          {diff?.binary && mode === "diff" ? (
            <span className="inline-flex shrink-0 items-center rounded-[3px] border border-line bg-overlay px-1 py-0.5 text-[9px] font-medium text-faint">
              binary
            </span>
          ) : null}
        </div>
        <div
          role="group"
          aria-label="Preview mode"
          className="inline-flex shrink-0 items-center gap-px rounded-[4px] border border-line bg-raised p-px"
        >
          {canDiff ? (
            <Button
              type="button"
              variant="ghost"
              size="xs"
              aria-pressed={mode === "diff"}
              onClick={() => setMode("diff")}
              className={`h-5 gap-1 rounded-[2px] px-2 text-[10px] ${
                mode === "diff"
                  ? "bg-primary text-primary-foreground hover:bg-primary/90 hover:text-primary-foreground"
                  : "text-muted-foreground"
              }`}
            >
              <FileDiff aria-hidden="true" size={11} />
              Diff
            </Button>
          ) : null}
          <Button
            type="button"
            variant="ghost"
            size="xs"
            aria-pressed={mode === "source"}
            onClick={() => setMode("source")}
            className={`h-5 gap-1 rounded-[2px] px-2 text-[10px] ${
              mode === "source"
                ? "bg-primary text-primary-foreground hover:bg-primary/90 hover:text-primary-foreground"
                : "text-muted-foreground"
            }`}
          >
            <FileCode2 aria-hidden="true" size={11} />
            Source
          </Button>
        </div>
        <Button
          type="button"
          variant="secondary"
          size="xs"
          className="h-6 shrink-0 gap-1 rounded-[3px] px-2 text-[10px]"
          disabled={!api || opening}
          onClick={() => void handleOpenInEditor()}
          title="Open in your editor (falls back to the file manager)"
        >
          <ExternalLink aria-hidden="true" size={11} />
          {opening ? "Opening..." : "Open in editor"}
        </Button>
        <Badge
          variant="outline"
          className="hidden h-auto shrink-0 gap-1 rounded-[3px] border-line bg-surface px-1.5 py-px text-[9px] font-medium text-muted-foreground xl:inline-flex"
        >
          <LockKeyhole aria-hidden="true" size={10} className="text-success" />
          Read-only · local
        </Badge>
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          onClick={onClose}
          aria-label="Close preview"
          title="Close preview"
        >
          <X aria-hidden="true" size={13} />
        </Button>
      </CardHeader>

      <CardContent className="source-preview-body relative min-h-0 flex-1 overflow-hidden bg-surface p-0">
        {mode === "diff" ? (
          diffLoading && !diff ? (
            <div className="flex h-full items-center justify-center">
              <LoadingState label="Collecting local diff..." />
            </div>
          ) : diffError ? (
            <PreviewError
              title="Diff unavailable"
              message={diffError}
              onRetry={retry}
            />
          ) : diff ? (
            <DiffViewer diff={diff} />
          ) : null
        ) : sourceLoading && !file ? (
          <div className="flex h-full items-center justify-center">
            <LoadingState label="Reading locally..." />
          </div>
        ) : sourceError ? (
          <PreviewError
            title="Source preview unavailable"
            message={sourceError}
            onRetry={retry}
          />
        ) : file ? (
          <Suspense
            fallback={
              <div className="flex h-full items-center justify-center">
                <LoadingState label="Preparing read-only viewer..." />
              </div>
            }
          >
            <MonacoSource path={file.path} content={file.content} />
          </Suspense>
        ) : null}
      </CardContent>

      <CardFooter className="source-preview-foot h-7 shrink-0 gap-2 rounded-none border-t border-line bg-raised/40 px-3 py-0 text-[9.5px] text-faint [.border-t]:pt-0">
        <LockKeyhole aria-hidden="true" size={10} className="shrink-0 text-success" />
        <span className="min-w-0 flex-1 truncate">
          {mode === "diff"
            ? "Diffs are read-only and collected locally on demand. Staging and commits stay in your IDE or terminal."
            : "Read locally on demand. Never uploaded or stored. Sensitive and dependency paths are blocked."}
        </span>
        {mode === "diff" && diff ? (
          <code className="shrink-0 font-mono tabular-nums">
            {diff.sections.length}{" "}
            {diff.sections.length === 1 ? "section" : "sections"}
          </code>
        ) : mode === "source" && file ? (
          <code className="shrink-0 font-mono tabular-nums">
            {formatBytes(file.size)}
          </code>
        ) : null}
      </CardFooter>
    </Card>
  );
}
