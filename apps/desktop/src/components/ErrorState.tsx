import { AlertTriangle, RefreshCw } from "lucide-react";

export function ErrorState({
  message,
  onRetry,
}: {
  message: string;
  onRetry?: () => void;
}) {
  return (
    <div className="error-state" role="alert">
      <AlertTriangle size={15} className="error-state-icon" />
      <div className="error-state-copy">
        <strong>Could not load intelligence</strong>
        <p>{message}</p>
      </div>
      {onRetry ? (
        <button type="button" className="button" onClick={onRetry}>
          <RefreshCw size={12} />
          Retry
        </button>
      ) : null}
    </div>
  );
}
