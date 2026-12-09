import { AlertTriangle, RefreshCw } from "lucide-react";

import { Button } from "./ui/button";

export function ErrorState({
  message,
  onRetry,
}: {
  message: string;
  onRetry?: () => void;
}) {
  return (
    <div
      className="flex items-start gap-3 rounded-lg border border-destructive/25 bg-destructive/5 px-3.5 py-3"
      role="alert"
    >
      <AlertTriangle
        size={15}
        className="mt-0.5 shrink-0 text-destructive"
        aria-hidden="true"
      />
      <div className="min-w-0 flex-1">
        <strong className="block text-[11.5px] font-medium">
          Could not load intelligence
        </strong>
        <p className="mt-0.5 text-[11px] leading-relaxed text-muted-foreground">
          {message}
        </p>
      </div>
      {onRetry ? (
        <Button variant="secondary" size="sm" onClick={onRetry}>
          <RefreshCw size={12} />
          Retry
        </Button>
      ) : null}
    </div>
  );
}
