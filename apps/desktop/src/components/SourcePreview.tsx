import { FileCode2, LockKeyhole, MonitorOff, RefreshCw, X } from "lucide-react";
import { lazy, Suspense, useCallback, useEffect, useState } from "react";

import { formatBytes } from "../lib/source";
import type { SourceFile } from "../lib/types";
import { useDevelopaa } from "../state/DevelopaaProvider";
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
  path: string;
  onClose: () => void;
}

const MonacoSource = lazy(() =>
  import("./MonacoSource").then((module) => ({
    default: module.MonacoSource,
  }))
);

export function SourcePreview({
  projectId,
  path,
  onClose,
}: SourcePreviewProps) {
  const { api } = useDevelopaa();
  const [file, setFile] = useState<SourceFile | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    if (!api) {
      return;
    }
    let cancelled = false;
    setLoading(true);
    setError(null);
    setFile(null);
    void api
      .readSource(projectId, path)
      .then((value) => {
        if (!cancelled) {
          setFile(value);
        }
      })
      .catch((caught) => {
        if (!cancelled) {
          setError(caught instanceof Error ? caught.message : String(caught));
        }
      })
      .finally(() => {
        if (!cancelled) {
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, path, attempt]);

  const retry = useCallback(() => setAttempt((value) => value + 1), []);

  return (
    <Card
      className="source-preview flex h-[320px] min-h-0 gap-0 overflow-hidden rounded-lg border-line bg-surface py-0 text-card-foreground shadow-none"
      aria-label={`Source preview: ${path}`}
    >
      <CardHeader className="source-preview-head flex h-9 shrink-0 flex-row items-center gap-2 space-y-0 rounded-none border-b border-line bg-raised/60 px-3 py-0 [.border-b]:pb-0">
        <FileCode2 size={13} className="shrink-0 text-success" />
        <code
          className="min-w-0 flex-1 truncate font-mono text-[11px] text-foreground"
          title={path}
        >
          {path}
        </code>
        <Badge
          variant="outline"
          className="hidden h-auto gap-1 rounded-[3px] border-line bg-surface px-1.5 py-px text-[9px] font-medium text-muted-foreground sm:inline-flex"
        >
          <LockKeyhole size={10} className="text-success" />
          Read-only · local
        </Badge>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          onClick={onClose}
          aria-label="Close source preview"
          title="Close source preview"
        >
          <X size={13} />
        </Button>
      </CardHeader>

      <CardContent className="source-preview-body relative min-h-0 flex-1 overflow-hidden bg-surface p-0">
        {loading ? (
          <div className="flex h-full items-center justify-center">
            <LoadingState label="Reading locally…" />
          </div>
        ) : error ? (
          <Empty className="h-full gap-2 rounded-none border-0 p-6 md:p-6">
            <EmptyHeader className="max-w-md gap-1.5">
              <EmptyMedia variant="icon" className="mb-0 size-8 rounded-md">
                <MonitorOff size={20} className="text-faint" />
              </EmptyMedia>
              <EmptyTitle className="text-[11.5px] font-medium tracking-normal">
                Source preview unavailable
              </EmptyTitle>
              <EmptyDescription className="text-[11px] leading-relaxed">
                {error}
              </EmptyDescription>
            </EmptyHeader>
            <EmptyContent className="max-w-none">
              <Button
                type="button"
                variant="secondary"
                size="sm"
                onClick={retry}
              >
                <RefreshCw size={12} />
                Retry
              </Button>
            </EmptyContent>
          </Empty>
        ) : file ? (
          <Suspense
            fallback={
              <div className="flex h-full items-center justify-center">
                <LoadingState label="Preparing read-only viewer…" />
              </div>
            }
          >
            <MonacoSource path={file.path} content={file.content} />
          </Suspense>
        ) : null}
      </CardContent>

      <CardFooter className="source-preview-foot h-7 shrink-0 gap-2 rounded-none border-t border-line bg-raised/40 px-3 py-0 text-[9.5px] text-faint [.border-t]:pt-0">
        <LockKeyhole size={10} className="shrink-0 text-success" />
        <span className="min-w-0 flex-1 truncate">
          Read locally on demand. Never uploaded or stored. Sensitive and
          dependency paths are blocked.
        </span>
        {file ? (
          <code className="shrink-0 font-mono tabular-nums">
            {formatBytes(file.size)}
          </code>
        ) : null}
      </CardFooter>
    </Card>
  );
}
