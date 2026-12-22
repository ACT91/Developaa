import { useState } from "react";

import { Panel } from "../../components/Panel";
import { Alert, AlertDescription } from "../../components/ui/alert";
import { Badge } from "../../components/ui/badge";
import { Button } from "../../components/ui/button";
import type { SecurityFinding } from "../../lib/types";
import { useDevelopaa } from "../../state/DevelopaaProvider";

interface Props {
  projectId: string;
}

export function ProjectSecurityTab({ projectId }: Props) {
  const { api } = useDevelopaa();
  const [findings, setFindings] = useState<SecurityFinding[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const scan = async () => {
    try {
      setError(null);
      setFindings(await api!.scanProjectSecurity(projectId));
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  };

  const severityVariant = (s: string) => {
    if (s === "critical" || s === "high") return "destructive" as const;
    if (s === "medium" || s === "moderate") return "warning" as const;
    return "info" as const;
  };

  return (
    <Panel
      title="Local security scan"
      meta={findings ? `${findings.length} findings` : "Manual scan"}
      flush
    >
      <div className="flex items-center justify-between gap-4 border-b border-line px-3 py-2">
        <p className="text-[10px] text-muted-foreground">
          Checks bounded local text files for likely hard-coded credentials and
          weak TLS settings. Secret values are never shown.
        </p>
        <Button size="sm" onClick={() => void scan()}>
          Scan project
        </Button>
      </div>

      {error ? (
        <Alert variant="destructive" className="m-3">
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      ) : null}

      {findings == null ? (
        <p className="p-4 text-[11px] text-muted-foreground">
          Run a scan to check local project files.
        </p>
      ) : findings.length === 0 ? (
        <p className="p-4 text-[11px] text-success">
          No matching patterns found in the scanned files.
        </p>
      ) : (
        <div className="divide-y divide-line">
          {findings.map((finding, index) => (
            <div
              key={`${finding.file}:${finding.line}:${index}`}
              className="flex flex-wrap items-center gap-2 px-3 py-2 text-[10px]"
            >
              <Badge variant={severityVariant(finding.severity)}>
                {finding.severity}
              </Badge>
              <span className="min-w-0 flex-1">{finding.message}</span>
              <code className="ml-auto max-w-[45%] truncate text-muted-foreground">
                {finding.file}:{finding.line}
              </code>
            </div>
          ))}
        </div>
      )}
    </Panel>
  );
}
