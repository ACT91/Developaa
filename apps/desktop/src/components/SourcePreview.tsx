import { FileCode2, LockKeyhole, MonitorOff, RefreshCw, X } from "lucide-react";
import { lazy, Suspense, useCallback, useEffect, useState } from "react";

import { formatBytes } from "../lib/source";
import type { SourceFile } from "../lib/types";
import { useDevelopaa } from "../state/DevelopaaProvider";
import { Button } from "./ui/button";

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
    <section
      className="source-preview flex h-[320px] min-h-0 flex-col overflow-hidden rounded-lg border border-line bg-surface"
      aria-label={`Source preview: ${path}`}
    >
      <header className="source-preview-head flex h-9 shrink-0 items-center gap-2 border-b border-line bg-raised/60 px-3">
        <FileCode2 size={13} className="shrink-0 text-success" />
        <code className="min-w-0 flex-1 truncate font-mono text-[11px] text-foreground" title={path}>
          {path}
        </code>
        <span className="hidden items-center gap-1 rounded-[3px] border border-line bg-surface px-1.5 py-px text-[9px] font-medium text-muted-foreground sm:inline-flex">
          <LockKeyhole size={10} className="text-success" />
          Read-only · local
        </span>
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
      </header>

      <div className="source-preview-body relative min-h-0 flex-1 overflow-hidden bg-surface">
        {loading ? (
          <div className="flex h-full items-center justify-center gap-2 text-[11px] text-muted-foreground" role="status">
            <span className="size-3.5 animate-spin rounded-full border-2 border-line-strong border-t-primary" />
            <span>Reading locally…</span>
          </div>
        ) : error ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 px-6 text-center">
            <MonitorOff size={20} className="text-faint" />
            <strong className="text-[11.5px] font-medium">
              Source preview unavailable
            </strong>
            <p className="max-w-md text-[11px] leading-relaxed text-muted-foreground">
              {error}
            </p>
            <Button type="button" variant="secondary" size="sm" onClick={retry}>
              <RefreshCw size={12} />
              Retry
            </Button>
          </div>
        ) : file ? (
          <Suspense
            fallback={
              <div className="flex h-full items-center justify-center gap-2 text-[11px] text-muted-foreground">
                <span className="size-3.5 animate-spin rounded-full border-2 border-line-strong border-t-primary" />
                Preparing read-only viewer…
              </div>
            }
          >
            <MonacoSource path={file.path} content={file.content} />
          </Suspense>
        ) : null}
      </div>

      <footer className="source-preview-foot flex h-7 shrink-0 items-center gap-2 border-t border-line bg-raised/40 px-3 text-[9.5px] text-faint">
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
      </footer>
    </section>
  );
}
