import { RefreshCw } from "lucide-react";
import type { ReactNode } from "react";

import { Alert, AlertDescription, AlertTitle } from "./ui/alert";
import { Button } from "./ui/button";

export function ErrorState({
  message,
  onRetry,
  title = "Could not load data",
  action,
}: {
  message: string;
  onRetry?: () => void;
  title?: string;
  action?: ReactNode;
}) {
  return (
    <Alert variant="destructive" className="flex items-start gap-3">
      <div className="min-w-0 flex-1">
        <AlertTitle>{title}</AlertTitle>
        <AlertDescription>{message}</AlertDescription>
      </div>
      <div className="flex shrink-0 flex-wrap items-center gap-2">
        {action}
        {onRetry ? (
          <Button variant="secondary" size="sm" onClick={onRetry}>
            <RefreshCw aria-hidden="true" size={12} />
            Retry
          </Button>
        ) : null}
      </div>
    </Alert>
  );
}
