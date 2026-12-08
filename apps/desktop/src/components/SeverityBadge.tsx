import { severityLabel } from "../lib/format";
import type { Severity } from "../lib/types";

export function SeverityBadge({ severity }: { severity: Severity }) {
  return (
    <span className={`severity severity-${severity}`}>
      <span className="severity-dot" aria-hidden="true" />
      {severityLabel(severity)}
    </span>
  );
}
