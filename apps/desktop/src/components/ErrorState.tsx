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
      <div className="error-state-icon">
        <AlertTriangle size={22} />
      </div>
      <div>
        <h3>Could not load intelligence</h3>
        <p>{message}</p>
      </div>
      {onRetry ? (
        <button type="button" className="button secondary" onClick={onRetry}>
          <RefreshCw size={14} />
          Retry
        </button>
      ) : null}
    </div>
  );
}
