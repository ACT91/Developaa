import {
  AlertCircle,
  AlertTriangle,
  Info,
  Lightbulb,
  type LucideIcon,
} from "lucide-react";

import { severityLabel } from "../lib/format";
import type { Severity } from "../lib/types";

const CONFIG: Record<Severity, { icon: LucideIcon }> = {
  error: { icon: AlertCircle },
  warning: { icon: AlertTriangle },
  information: { icon: Info },
  hint: { icon: Lightbulb },
};

export function SeverityBadge({
  severity,
  compact = false,
}: {
  severity: Severity;
  compact?: boolean;
}) {
  const Icon = CONFIG[severity].icon;
  return (
    <span className={`severity-badge severity-${severity}`}>
      <Icon size={compact ? 11 : 12} aria-hidden="true" />
      {severityLabel(severity)}
    </span>
  );
}
