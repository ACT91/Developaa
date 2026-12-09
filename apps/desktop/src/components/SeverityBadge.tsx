import { severityLabel } from "../lib/format";
import type { Severity } from "../lib/types";
import { Badge } from "./ui/badge";

const TONE: Record<Severity, "destructive" | "warning" | "info" | "default"> =
  {
    error: "destructive",
    warning: "warning",
    information: "info",
    hint: "default",
  };

export function SeverityBadge({ severity }: { severity: Severity }) {
  return (
    <Badge
      variant={TONE[severity]}
      className={`severity severity-${severity} tracking-normal normal-case`}
    >
      <span
        className="size-1.5 rounded-full bg-current"
        aria-hidden="true"
      />
      {severityLabel(severity)}
    </Badge>
  );
}
