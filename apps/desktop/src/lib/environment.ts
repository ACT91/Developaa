import type { EnvironmentRequirementStatus } from "./types";

const TONES: Record<EnvironmentRequirementStatus, string> = {
  satisfied: "border-success/30 bg-success/10 text-success",
  mismatch: "border-destructive/30 bg-destructive/10 text-destructive",
  missing: "border-warning/30 bg-warning/10 text-warning",
  unknown: "border-line bg-raised text-muted-foreground",
};

const LABELS: Record<EnvironmentRequirementStatus, string> = {
  satisfied: "met",
  mismatch: "version mismatch",
  missing: "not installed",
  unknown: "check manually",
};

export function requirementTone(status: EnvironmentRequirementStatus): string {
  return TONES[status];
}

export function requirementLabel(
  status: EnvironmentRequirementStatus
): string {
  return LABELS[status];
}
