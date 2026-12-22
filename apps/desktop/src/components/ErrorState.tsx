import { RefreshCw } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "./ui/alert";
import { Button } from "./ui/button";

export function ErrorState({
  message,
  onRetry,
}: {
  message: string;
  onRetry?: () => void;
}) {
  return (
    <Alert variant="destructive" className="flex items-start gap-3">
      <div className="min-w-0 flex-1">
        <AlertTitle>Could not load intelligence</AlertTitle>
        <AlertDescription>{message}</AlertDescription>
      </div>
      {onRetry ? (
        <Button variant="secondary" size="sm" onClick={onRetry} className="shrink-0">
          <RefreshCw size={12} />
          Retry
        </Button>
      ) : null}
    </Alert>
  );
}
