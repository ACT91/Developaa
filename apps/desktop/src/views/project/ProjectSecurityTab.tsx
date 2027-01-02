import { CircleAlert, FileWarning } from "lucide-react";
import { useState } from "react";

import { Panel } from "../../components/Panel";
import { Alert, AlertDescription } from "../../components/ui/alert";
import { Badge } from "../../components/ui/badge";
import { Button } from "../../components/ui/button";
import { cn } from "../../lib/utils";
import type {
  SecurityScanReport,
  SecuritySeverity,
  SecuritySourceStatus,
} from "../../lib/types";
import { useDevelopaa } from "../../state/DevelopaaProvider";

interface Props {
  projectId: string;
}

const SOURCE_STATUS_TONE: Record<SecuritySourceStatus, string> = {
  ran: "text-success",
  disabled: "text-muted-foreground",
  "not-granted": "text-muted-foreground",
  failed: "text-destructive",
  skipped: "text-warning",
};

function hasCoverageGap(report: SecurityScanReport) {
  return (
    report.truncated ||
    report.sources.some(
      (source) => source.status === "failed" || source.status === "skipped"
    )
  );
}

function severityVariant(
  severity: SecuritySeverity
): "destructive" | "warning" | "info" {
  if (severity === "critical" || severity === "high") return "destructive";
  if (severity === "medium") return "warning";
  return "info";
}

export function ProjectSecurityTab({ projectId }: Props) {
  const { api } = useDevelopaa();
  const [report, setReport] = useState<SecurityScanReport | null>(null);
  const [scanning, setScanning] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const scan = async () => {
    if (!api?.live) {
      setError("The desktop runtime is required to scan project files.");
      return;
    }
    try {
      setError(null);
      setScanning(true);
      setReport(await api.scanProjectSecurity(projectId));
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setScanning(false);
    }
  };

  const partial = report ? hasCoverageGap(report) : false;

  return (
    <Panel
      title="Local security scan"
      meta={
        report
          ? `${report.findings.length} findings · ${report.scannedFiles} files`
          : scanning
            ? "Scanning…"
            : "Not scanned"
      }
      flush
    >
      <span className="sr-only" role="status" aria-live="polite">
        {scanning
          ? "Scanning project files locally."
          : error
            ? `Security scan failed: ${error}`
            : report
              ? `Security scan complete: ${report.findings.length} findings across ${report.scannedFiles} files.`
              : ""}
      </span>
      <div className="flex flex-wrap items-center justify-between gap-4 border-b border-line px-3 py-2">
        <p className="text-[10px] text-muted-foreground">
          {api?.live
            ? "Built-in credential and TLS checks plus installed security extensions. Built-in secret matches stay hidden."
            : "Scanning requires the desktop runtime. Built-in secret matches stay hidden."}
        </p>
        <Button
          size="sm"
          onClick={() => void scan()}
          disabled={scanning || !api?.live}
          title={!api?.live ? "Requires the desktop runtime" : undefined}
        >
          {scanning ? "Scanning…" : "Scan project"}
        </Button>
      </div>

      {error ? (
        <div className="m-3 flex flex-wrap items-center gap-3">
          <Alert variant="destructive" className="min-w-0 flex-1">
            <AlertDescription>{error}</AlertDescription>
          </Alert>
          <Button
            variant="outline"
            size="sm"
            disabled={scanning || !api?.live}
            onClick={() => void scan()}
          >
            Retry
          </Button>
        </div>
      ) : null}

      {scanning && report == null ? (
        <p className="p-4 text-[11px] text-muted-foreground">
          Scanning local files with the built-in scanner and enabled security
          extensions…
        </p>
      ) : report == null ? (
        <p className="p-4 text-[11px] text-muted-foreground">
          {api?.live
            ? "Not scanned in this session. Run a scan to check local files; no files are changed."
            : "Not scanned in this session. Open Developaa as a desktop app to scan local files."}
        </p>
      ) : (
        <>
          <div className="flex flex-wrap gap-x-3 gap-y-1 border-b border-line px-3 py-2 text-[9.5px] text-muted-foreground">
            {report.sources.map((source) => (
              <span key={source.id} className="inline-flex items-center gap-1">
                <span className={cn("font-medium", SOURCE_STATUS_TONE[source.status])}>
                  {source.status}
                </span>
                <span>{source.name}</span>
                <span className="text-faint">({source.findings})</span>
              </span>
            ))}
            {report.truncated ? (
              <span className="text-warning">results truncated</span>
            ) : null}
          </div>
          {report.findings.length === 0 ? (
            <p
              className={cn(
                "p-4 text-[11px]",
                partial ? "text-warning" : "text-success"
              )}
            >
              {partial
                ? "No findings reported, but a source failed, was skipped, or scan limits were reached."
                : "No findings in the scanned files."}
            </p>
          ) : (
            <div className="divide-y divide-line">
              {report.findings.map((finding) => (
                <div
                  key={finding.fingerprint}
                  className="flex items-start gap-2.5 px-3 py-2 text-[10px]"
                >
                  {finding.severity === "low" ? (
                    <CircleAlert
                      size={13}
                      aria-hidden="true"
                      className="mt-0.5 shrink-0 text-info"
                    />
                  ) : (
                    <FileWarning
                      size={13}
                      aria-hidden="true"
                      className="mt-0.5 shrink-0 text-warning"
                    />
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <Badge variant={severityVariant(finding.severity)}>
                        {finding.severity}
                      </Badge>
                      <span className="font-medium">{finding.title}</span>
                      <span className="min-w-0 flex-1">{finding.message}</span>
                    </div>
                    <div className="mt-1 flex flex-wrap items-center gap-2 text-[9.5px] text-muted-foreground">
                      <code className="font-mono">
                        {finding.file}:{finding.line}:{finding.column}
                      </code>
                      <span className="font-mono text-faint">{finding.rule}</span>
                      <span className="text-faint">{finding.source}</span>
                    </div>
                    {finding.evidence ? (
                      <code className="mt-1 block whitespace-pre-wrap break-all rounded border border-line bg-raised px-1.5 py-1 font-mono text-[9.5px] text-muted-foreground">
                        {finding.evidence}
                      </code>
                    ) : null}
                    {finding.remediation ? (
                      <p className="mt-1 text-[9.5px] text-muted-foreground">
                        {finding.remediation}
                      </p>
                    ) : null}
                  </div>
                </div>
              ))}
            </div>
          )}
        </>
      )}
    </Panel>
  );
}
