pub use developaa_security::{
    SecurityCategory, SecurityFileContent, SecurityFileList, SecurityFindingInput,
    SecurityFindingsReport, SecurityFindingsReportResponse, SecurityRuleDefinition,
    SecurityScanContextResponse, SecuritySeverity, MAX_FINDING_EVIDENCE_BYTES,
    MAX_FINDING_MESSAGE_BYTES, MAX_SCAN_FINDINGS,
};

/// Encode one JSON capability request, invoke the WIT generated host function,
/// and decode its JSON response.
pub fn call_json<F>(
    call_host: F,
    capability: &str,
    payload: &serde_json::Value,
) -> std::result::Result<serde_json::Value, String>
where
    F: FnOnce(&str, &str) -> std::result::Result<String, String>,
{
    let payload_json = payload.to_string();
    let response = call_host(capability, &payload_json)?;
    serde_json::from_str(&response).map_err(|error| format!("host returned invalid JSON: {error}"))
}

/// Typed helpers for security extension capabilities.
pub mod security {
    use super::call_json;
    use super::{
        SecurityFileContent, SecurityFileList, SecurityFindingInput, SecurityFindingsReport,
        SecurityFindingsReportResponse, SecurityScanContextResponse,
    };
    use serde_json::json;

    /// Ask the host whether this invocation is an active security scan.
    pub fn scan_context<F>(call_host: F) -> Result<SecurityScanContextResponse, String>
    where
        F: FnOnce(&str, &str) -> Result<String, String>,
    {
        let value = call_json(call_host, "security.scan.context", &json!({}))?;
        serde_json::from_value(value)
            .map_err(|error| format!("invalid security.scan.context response: {error}"))
    }

    /// Request the bounded, pre-collected list of scan candidate files.
    pub fn list_files<F>(call_host: F) -> Result<SecurityFileList, String>
    where
        F: FnOnce(&str, &str) -> Result<String, String>,
    {
        let value = call_json(call_host, "security.files.list", &json!({}))?;
        serde_json::from_value(value)
            .map_err(|error| format!("invalid security.files.list response: {error}"))
    }

    /// Read one allowed candidate file as bounded UTF-8 text.
    pub fn read_file<F>(call_host: F, path: &str) -> Result<SecurityFileContent, String>
    where
        F: FnOnce(&str, &str) -> Result<String, String>,
    {
        let value = call_json(call_host, "security.file.read", &json!({ "path": path }))?;
        serde_json::from_value(value)
            .map_err(|error| format!("invalid security.file.read response: {error}"))
    }

    /// Report validated findings for this extension. The host attributes the
    /// extension source, enforces the rule catalog and allowed file list, and
    /// bounds the response.
    pub fn report_findings<F>(
        call_host: F,
        findings: &[SecurityFindingInput],
        truncated: bool,
    ) -> Result<SecurityFindingsReportResponse, String>
    where
        F: FnOnce(&str, &str) -> Result<String, String>,
    {
        let report = SecurityFindingsReport {
            findings: findings.to_vec(),
            truncated,
        };
        let payload = serde_json::to_value(&report)
            .map_err(|error| format!("could not encode security findings report: {error}"))?;
        let value = call_json(call_host, "security.findings.report", &payload)?;
        serde_json::from_value(value)
            .map_err(|error| format!("invalid security.findings.report response: {error}"))
    }

    /// Convenience helper for encoding a scan result as the plugin run output.
    pub fn scan_output(plugin: &str, findings: usize, truncated: bool) -> String {
        json!({ "plugin": plugin, "reported": findings, "truncated": truncated }).to_string()
    }
}
