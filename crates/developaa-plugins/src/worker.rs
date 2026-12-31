use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use developaa_security::{
    read_scan_file_strict, validate_finding_input, validate_scan_request, SecurityFileContent,
    SecurityFindingInput, SecurityRuleDefinition, SecurityScanRequest,
};
use serde::{Deserialize, Serialize};

use crate::{
    is_plugin_active, is_plugin_enabled, notification_content, read_permissions,
    security_file_read_path, security_findings_report, validate_installed_package,
    CapabilityRouter, InstalledPackage, PluginError, PluginManifest, PluginPermissions,
    PluginSignature, Result, WasmPluginHost, MAX_CAPABILITY_PAYLOAD_BYTES, SECURITY_CAPABILITIES,
};

/// Internal environment marker used to re-exec the host executable as a
/// hidden plugin worker process. It selects an execution mode; it is not a
/// security boundary.
pub const PLUGIN_WORKER_ENV: &str = "DEVELOPAA_INTERNAL_PLUGIN_WORKER";
/// Wire protocol version exchanged between the host and its plugin worker.
pub const WORKER_PROTOCOL_VERSION: &str = "1";
/// Default hard deadline for one isolated plugin invocation.
pub const DEFAULT_WORKER_TIMEOUT: Duration = Duration::from_secs(30);
/// Default hard deadline for one isolated security scan invocation.
pub const DEFAULT_SCAN_WORKER_TIMEOUT: Duration = Duration::from_secs(60);
/// Maximum serialized invocation request accepted by a worker.
pub const MAX_WORKER_REQUEST_BYTES: usize = 8 * 1024 * 1024;
/// Maximum length of one worker NDJSON event line (excluding newline).
pub const MAX_WORKER_LINE_BYTES: usize = 7 * 1024 * 1024;
/// Maximum total NDJSON output accepted from one worker.
pub const MAX_WORKER_OUTPUT_BYTES: usize = 8 * 1024 * 1024;
/// Maximum stderr bytes retained while draining a worker.
pub const MAX_WORKER_STDERR_BYTES: usize = 64 * 1024;
/// Maximum notification events accepted from one worker invocation.
pub const MAX_WORKER_NOTIFICATION_EVENTS: usize = 64;
/// Maximum finding events accepted from one worker scan invocation.
pub const MAX_WORKER_FINDING_EVENTS: usize = 1_000;
/// Maximum UTF-8 byte length of a worker error event message.
pub const MAX_WORKER_ERROR_BYTES: usize = 64 * 1024;
const MAX_WORKER_EVENTS: usize = MAX_WORKER_NOTIFICATION_EVENTS + MAX_WORKER_FINDING_EVENTS + 3;
/// Fuel budget for one isolated extension scan invocation.
const SCAN_FUEL_LIMIT: u64 = 100_000_000;
/// Guest wall-clock deadline for one isolated extension scan invocation.
const SCAN_WALL_CLOCK_TIMEOUT: Duration = Duration::from_secs(30);

/// Sanitized snapshot payloads sent from the host to a plugin worker.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PluginPayloads {
    pub projects: serde_json::Value,
    pub diagnostics: serde_json::Value,
    pub git_status: serde_json::Value,
}

/// Options for one isolated plugin invocation.
#[derive(Debug, Clone)]
pub struct IsolatedWorkerOptions {
    /// Hard deadline for the worker process. Zero is rejected.
    pub timeout: Duration,
    /// Executable to re-exec in hidden worker mode. Defaults to the current
    /// executable.
    pub executable: Option<PathBuf>,
}

impl Default for IsolatedWorkerOptions {
    fn default() -> Self {
        Self {
            timeout: DEFAULT_WORKER_TIMEOUT,
            executable: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum WorkerInvocationMode {
    Run,
    Scan,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct WorkerInvocationRequest {
    protocol_version: String,
    store_path: PathBuf,
    install_path: PathBuf,
    manifest: PluginManifest,
    signature: Option<PluginSignature>,
    permissions: PluginPermissions,
    enabled: bool,
    mode: WorkerInvocationMode,
    #[serde(default)]
    scan: Option<SecurityScanRequest>,
    payloads: PluginPayloads,
}

/// Outcome of one isolated security scan worker invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IsolatedScanOutcome {
    pub output: String,
    pub truncated: bool,
}

struct WorkerOutcome {
    output: String,
    scan_truncated: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingWorkerEvent<'a> {
    protocol_version: &'static str,
    event: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    finding: Option<&'a SecurityFindingInput>,
}

#[derive(Debug, PartialEq, Eq)]
enum WorkerEvent {
    Notification { title: String, message: String },
    Finding { finding: SecurityFindingInput },
    ScanTruncated,
    Result { output: String },
    Error { message: String },
}

enum ReaderMessage {
    Event(WorkerEvent),
    Failed(String),
}

enum FinalEvent {
    Result(String),
    Error(String),
}

struct WorkerEventWriterInner<W: Write> {
    writer: W,
    notifications: usize,
    findings: usize,
    scan_truncated: bool,
    total_bytes: usize,
    finished: bool,
}

/// Bounds and serializes worker-to-host NDJSON events.
///
/// The writer can be cloned and shared with registered capability handlers.
/// A final event marks the stream closed so a detached timed-out handler
/// cannot append a stray notification after the result.
struct WorkerEventWriter<W: Write> {
    inner: Arc<Mutex<WorkerEventWriterInner<W>>>,
}

impl<W: Write> Clone for WorkerEventWriter<W> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<W: Write> WorkerEventWriter<W> {
    fn new(writer: W) -> Self {
        Self {
            inner: Arc::new(Mutex::new(WorkerEventWriterInner {
                writer,
                notifications: 0,
                findings: 0,
                scan_truncated: false,
                total_bytes: 0,
                finished: false,
            })),
        }
    }

    fn emit_notification(&self, title: &str, message: &str) -> Result<()> {
        let payload = serde_json::json!({ "title": title, "message": message });
        notification_content(&payload)?;
        let mut inner = lock_writer(&self.inner);
        inner.ensure_open()?;
        if inner.notifications >= MAX_WORKER_NOTIFICATION_EVENTS {
            return Err(worker_failed(
                "plugin worker notification event limit exceeded",
            ));
        }
        let encoded = encode_worker_event(&OutgoingWorkerEvent {
            protocol_version: WORKER_PROTOCOL_VERSION,
            event: "notification",
            output: None,
            title: Some(title),
            message: Some(message),
            finding: None,
        })?;
        inner.write_event_line(&encoded)?;
        inner.notifications += 1;
        Ok(())
    }

    fn emit_finding(&self, finding: &SecurityFindingInput) -> Result<()> {
        validate_finding_input(finding)
            .map_err(|detail| worker_failed(format!("invalid finding event: {detail}")))?;
        let mut inner = lock_writer(&self.inner);
        inner.ensure_open()?;
        if inner.findings >= MAX_WORKER_FINDING_EVENTS {
            return Err(worker_failed("plugin worker finding event limit exceeded"));
        }
        let encoded = encode_worker_event(&OutgoingWorkerEvent {
            protocol_version: WORKER_PROTOCOL_VERSION,
            event: "finding",
            output: None,
            title: None,
            message: None,
            finding: Some(finding),
        })?;
        inner.write_event_line(&encoded)?;
        inner.findings += 1;
        Ok(())
    }

    fn emit_scan_truncated(&self) -> Result<()> {
        let mut inner = lock_writer(&self.inner);
        inner.ensure_open()?;
        if inner.scan_truncated {
            return Ok(());
        }
        let encoded = encode_worker_event(&OutgoingWorkerEvent {
            protocol_version: WORKER_PROTOCOL_VERSION,
            event: "scan-truncated",
            output: None,
            title: None,
            message: None,
            finding: None,
        })?;
        inner.write_event_line(&encoded)?;
        inner.scan_truncated = true;
        Ok(())
    }

    fn finish_result(&self, output: &str) -> Result<()> {
        if output.len() > MAX_CAPABILITY_PAYLOAD_BYTES {
            return Err(worker_failed(format!(
                "plugin worker result exceeds the {} MB limit",
                MAX_CAPABILITY_PAYLOAD_BYTES / (1024 * 1024)
            )));
        }
        let mut inner = lock_writer(&self.inner);
        inner.ensure_open()?;
        let encoded = encode_worker_event(&OutgoingWorkerEvent {
            protocol_version: WORKER_PROTOCOL_VERSION,
            event: "result",
            output: Some(output),
            title: None,
            message: None,
            finding: None,
        })?;
        inner.write_event_line(&encoded)?;
        inner.finished = true;
        Ok(())
    }

    fn finish_error(&self, message: &str) -> Result<()> {
        let message = bounded_worker_error(message);
        let mut inner = lock_writer(&self.inner);
        inner.ensure_open()?;
        let encoded = encode_worker_event(&OutgoingWorkerEvent {
            protocol_version: WORKER_PROTOCOL_VERSION,
            event: "error",
            output: None,
            title: None,
            message: Some(&message),
            finding: None,
        })?;
        inner.write_event_line(&encoded)?;
        inner.finished = true;
        Ok(())
    }
}

impl<W: Write> WorkerEventWriterInner<W> {
    fn ensure_open(&self) -> Result<()> {
        if self.finished {
            return Err(worker_failed(
                "plugin worker already emitted its final event",
            ));
        }
        Ok(())
    }

    fn write_event_line(&mut self, encoded: &[u8]) -> Result<()> {
        let line_bytes = encoded
            .len()
            .checked_add(1)
            .ok_or_else(|| worker_failed("plugin worker event size overflow"))?;
        if line_bytes > MAX_WORKER_LINE_BYTES {
            return Err(worker_failed(format!(
                "plugin worker event exceeds the {} MB line limit",
                MAX_WORKER_LINE_BYTES / (1024 * 1024)
            )));
        }
        let new_total = self
            .total_bytes
            .checked_add(line_bytes)
            .ok_or_else(|| worker_failed("plugin worker output size overflow"))?;
        if new_total > MAX_WORKER_OUTPUT_BYTES {
            return Err(worker_failed(format!(
                "plugin worker output exceeds the {} MB limit",
                MAX_WORKER_OUTPUT_BYTES / (1024 * 1024)
            )));
        }
        self.writer
            .write_all(encoded)
            .and_then(|_| self.writer.write_all(b"\n"))
            .and_then(|_| self.writer.flush())
            .map_err(|error| {
                worker_failed(format!("could not write plugin worker output: {error}"))
            })?;
        self.total_bytes = new_total;
        Ok(())
    }
}

fn lock_writer<W: Write>(
    inner: &Mutex<WorkerEventWriterInner<W>>,
) -> MutexGuard<'_, WorkerEventWriterInner<W>> {
    inner
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn encode_worker_event(event: &OutgoingWorkerEvent<'_>) -> Result<Vec<u8>> {
    serde_json::to_vec(event)
        .map_err(|error| worker_failed(format!("could not encode plugin worker event: {error}")))
}

fn bounded_worker_error(message: &str) -> String {
    let message = if message.is_empty() {
        "plugin worker failed without detail"
    } else {
        message
    };
    if message.len() <= MAX_WORKER_ERROR_BYTES {
        return message.to_string();
    }
    let mut end = MAX_WORKER_ERROR_BYTES - 3;
    while !message.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &message[..end])
}

/// Return whether this process was launched in hidden plugin worker mode.
pub fn is_plugin_worker_process() -> bool {
    std::env::var_os(PLUGIN_WORKER_ENV).is_some_and(|value| value == "1")
}

/// Run the hidden plugin worker protocol on stdin/stdout and return a process
/// exit code. The worker emits one final NDJSON result or error event; it
/// returns 0 after emitting a final event.
pub fn run_plugin_worker() -> u8 {
    let events = WorkerEventWriter::new(io::stdout());
    match worker_process(&events) {
        Ok(output) => {
            if events.finish_result(&output).is_ok() {
                0
            } else {
                1
            }
        }
        Err(message) => {
            if events.finish_error(&message).is_ok() {
                0
            } else {
                1
            }
        }
    }
}

fn worker_process<W: Write + Send + 'static>(
    events: &WorkerEventWriter<W>,
) -> std::result::Result<String, String> {
    let request_bytes = read_bounded_request(io::stdin().lock(), MAX_WORKER_REQUEST_BYTES)
        .map_err(|error| format!("plugin worker request is invalid: {error}"))?;
    let request: WorkerInvocationRequest = serde_json::from_slice(&request_bytes)
        .map_err(|error| format!("plugin worker request is invalid: {error}"))?;
    run_worker_invocation(request, events.clone()).map_err(|error| error.to_string())
}

fn read_bounded_request<R: Read>(
    mut reader: R,
    limit: usize,
) -> std::result::Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 8 * 1024];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                if bytes.len().saturating_add(read) > limit {
                    return Err(format!(
                        "request exceeds the {} MB limit",
                        limit / (1024 * 1024)
                    ));
                }
                bytes.extend_from_slice(&buffer[..read]);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(format!("could not read request: {error}")),
        }
    }
    if bytes.is_empty() {
        return Err("request is empty".into());
    }
    Ok(bytes)
}

fn validate_worker_request(
    request: &WorkerInvocationRequest,
) -> Result<(InstalledPackage, PluginPermissions)> {
    if request.protocol_version != WORKER_PROTOCOL_VERSION {
        return Err(worker_failed(format!(
            "unsupported plugin worker protocol version: {}",
            request.protocol_version
        )));
    }
    let verified = validate_installed_package(&request.install_path).map_err(|error| {
        worker_failed(format!(
            "installed plugin validation failed in worker: {error}"
        ))
    })?;
    if verified.manifest != request.manifest || verified.signature != request.signature {
        return Err(worker_failed(
            "installed plugin changed before worker execution",
        ));
    }
    let permissions = read_permissions(&verified.install_path).map_err(|error| {
        worker_failed(format!(
            "could not read saved plugin grants in worker: {error}"
        ))
    })?;
    if permissions != request.permissions {
        return Err(worker_failed(
            "saved plugin grants changed before worker execution",
        ));
    }
    let requested: BTreeSet<_> = verified
        .manifest
        .capabilities
        .iter()
        .map(|capability| capability.id.as_str())
        .collect();
    if permissions
        .granted_capabilities
        .iter()
        .any(|capability| !requested.contains(capability.as_str()))
    {
        return Err(worker_failed(
            "saved plugin grants do not match its requested capabilities",
        ));
    }
    let enabled =
        is_plugin_enabled(&verified.install_path, &request.store_path).map_err(|error| {
            worker_failed(format!(
                "could not read plugin enabled state in worker: {error}"
            ))
        })?;
    if enabled != request.enabled {
        return Err(worker_failed(
            "plugin enabled state changed before worker execution",
        ));
    }
    if !enabled {
        return Err(worker_failed(format!(
            "plugin {} {} is disabled",
            verified.manifest.id, verified.manifest.version
        )));
    }
    if request.mode == WorkerInvocationMode::Scan {
        let active =
            is_plugin_active(&verified.install_path, &request.store_path).map_err(|error| {
                worker_failed(format!(
                    "could not read active plugin version in worker: {error}"
                ))
            })?;
        if !active {
            return Err(worker_failed("plugin is not the active installed version"));
        }
    }
    Ok((verified, permissions))
}

fn run_worker_invocation<W: Write + Send + 'static>(
    request: WorkerInvocationRequest,
    events: WorkerEventWriter<W>,
) -> Result<String> {
    let (package, permissions) = validate_worker_request(&request)?;
    let WorkerInvocationRequest {
        store_path,
        payloads,
        mode,
        scan,
        ..
    } = request;
    let grant_capabilities = |router: &mut CapabilityRouter, security_only: bool| -> Result<()> {
        for capability in &permissions.granted_capabilities {
            if security_only && !SECURITY_CAPABILITIES.contains(&capability.as_str()) {
                continue;
            }
            router.grant(&package.manifest.id, capability)?;
        }
        Ok(())
    };
    let (mut router, scan_mode) = match mode {
        WorkerInvocationMode::Run => {
            if scan.is_some() {
                return Err(worker_failed(
                    "plugin worker run invocation must not include scan context",
                ));
            }
            let mut router = CapabilityRouter::new();
            grant_capabilities(&mut router, false)?;
            let PluginPayloads {
                projects,
                diagnostics,
                git_status,
            } = payloads;
            router.register_handler("workspace.projects.read", move |_| Ok(projects.clone()))?;
            router.register_handler("diagnostics.read", move |_| Ok(diagnostics.clone()))?;
            router.register_handler("git.status.read", move |_| Ok(git_status.clone()))?;
            let notification_events = events.clone();
            router.register_handler("notifications.create", move |payload| {
                let (title, message) = notification_content(payload)?;
                notification_events.emit_notification(title, message)?;
                Ok(serde_json::json!({ "delivered": true }))
            })?;
            router.register_handler("security.scan.context", |_| {
                Ok(serde_json::json!({ "active": false }))
            })?;
            (router, false)
        }
        WorkerInvocationMode::Scan => {
            let scan = scan.ok_or_else(|| {
                worker_failed("plugin worker scan invocation requires scan context")
            })?;
            validate_scan_request(&scan).map_err(worker_failed)?;
            let root = scan
                .workspace_root
                .canonicalize()
                .map_err(|error| worker_failed(format!("could not resolve scan root: {error}")))?;
            if !root.is_dir() {
                return Err(worker_failed("scan root is not a directory"));
            }
            let security = package.manifest.security.as_ref().ok_or_else(|| {
                worker_failed("plugin does not declare a security rule contribution")
            })?;
            let rules: BTreeMap<String, SecurityRuleDefinition> = security
                .rules
                .iter()
                .map(|rule| (rule.id.clone(), rule.clone()))
                .collect();
            let allowed: BTreeSet<String> = scan.files.iter().cloned().collect();
            let call_limit = scan
                .files
                .len()
                .saturating_mul(2)
                .saturating_add(256)
                .min(20_000);
            let mut router = CapabilityRouter::with_call_limit(call_limit)?;
            grant_capabilities(&mut router, true)?;

            let context_workspace_id = scan.workspace_id.clone();
            let context_workspace_name = scan.workspace_name.clone();
            router.register_handler("security.scan.context", move |_| {
                Ok(serde_json::json!({
                    "active": true,
                    "workspaceId": context_workspace_id,
                    "workspaceName": context_workspace_name,
                }))
            })?;

            let listed_files = scan.files.clone();
            let files_truncated = scan.files_truncated;
            router.register_handler("security.files.list", move |_| {
                Ok(serde_json::json!({
                    "files": listed_files,
                    "truncated": files_truncated,
                }))
            })?;

            let read_root = root.clone();
            let allowed_read = allowed.clone();
            router.register_handler("security.file.read", move |payload| {
                let path = security_file_read_path(payload)?;
                if !allowed_read.contains(&path) {
                    return Err(PluginError::HandlerFailed {
                        capability: "security.file.read".into(),
                        detail: "file is not in the allowed scan file list".into(),
                    });
                }
                let content = read_scan_file_strict(&read_root, &path).map_err(|detail| {
                    PluginError::HandlerFailed {
                        capability: "security.file.read".into(),
                        detail,
                    }
                })?;
                let bytes = content.len();
                let response = SecurityFileContent {
                    path,
                    content,
                    bytes,
                };
                let encoded = serde_json::to_vec(&response)
                    .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
                if encoded.len() > MAX_CAPABILITY_PAYLOAD_BYTES {
                    return Err(PluginError::HandlerFailed {
                        capability: "security.file.read".into(),
                        detail: "file is too large for one capability response".into(),
                    });
                }
                serde_json::to_value(&response)
                    .map_err(|error| PluginError::InvalidPackage(error.to_string()))
            })?;

            let finding_events = events.clone();
            let allowed_report = allowed;
            router.register_handler("security.findings.report", move |payload| {
                let report = security_findings_report(payload)?;
                let accepted = report.findings.len();
                for finding in &report.findings {
                    if !rules.contains_key(&finding.rule) {
                        return Err(PluginError::HandlerFailed {
                            capability: "security.findings.report".into(),
                            detail: format!(
                                "finding references a rule not declared by this extension: {}",
                                finding.rule
                            ),
                        });
                    }
                    if !allowed_report.contains(&finding.file) {
                        return Err(PluginError::HandlerFailed {
                            capability: "security.findings.report".into(),
                            detail: format!(
                                "finding references a file outside the allowed scan list: {}",
                                finding.file
                            ),
                        });
                    }
                    finding_events.emit_finding(finding)?;
                }
                if report.truncated {
                    finding_events.emit_scan_truncated()?;
                }
                Ok(serde_json::json!({ "accepted": accepted }))
            })?;
            (router, true)
        }
    };
    router.enable_audit(
        &store_path,
        &package.manifest.id,
        &package.manifest.version,
        &package.manifest.publisher,
    );
    let host = if scan_mode {
        WasmPluginHost::with_limits(SCAN_FUEL_LIMIT, SCAN_WALL_CLOCK_TIMEOUT)?
    } else {
        WasmPluginHost::new()?
    };
    host.invoke_installed(&package, router, "run")
}

/// Run an installed plugin in a separate worker process with the default
/// options.
///
/// The caller is responsible for enforcing local publisher trust and grant
/// policy before invoking this function. The worker independently revalidates
/// the installed package, permissions, and enabled state, forwards
/// notifications to `on_notification`, and returns the guest output.
pub fn invoke_installed_isolated<F>(
    store_path: impl AsRef<Path>,
    package: &InstalledPackage,
    permissions: &PluginPermissions,
    enabled: bool,
    payloads: PluginPayloads,
    on_notification: F,
) -> Result<String>
where
    F: FnMut(&str, &str) -> Result<()>,
{
    invoke_installed_isolated_with_options(
        store_path,
        package,
        permissions,
        enabled,
        payloads,
        &IsolatedWorkerOptions::default(),
        on_notification,
    )
}

/// Run an installed plugin in a separate worker process with explicit options.
///
/// The worker is the current executable re-executed with an internal marker.
/// On timeout, protocol violation, callback failure, or abnormal exit the
/// parent kills and waits for the worker before returning. This is process
/// containment of the plugin runtime, not an operating-system sandbox.
#[allow(clippy::too_many_arguments)]
pub fn invoke_installed_isolated_with_options<F>(
    store_path: impl AsRef<Path>,
    package: &InstalledPackage,
    permissions: &PluginPermissions,
    enabled: bool,
    payloads: PluginPayloads,
    options: &IsolatedWorkerOptions,
    on_notification: F,
) -> Result<String>
where
    F: FnMut(&str, &str) -> Result<()>,
{
    invoke_worker_process(
        store_path.as_ref(),
        package,
        permissions,
        enabled,
        WorkerInvocationMode::Run,
        None,
        payloads,
        options,
        on_notification,
        |_| Ok(()),
    )
    .map(|outcome| outcome.output)
}

/// Run an installed security extension in an isolated scan worker process.
///
/// The worker receives the bounded workspace scan request, registers the
/// security capabilities in scan mode, and validates each reported finding
/// against the extension manifest's rule catalog and allowed file list before
/// forwarding `finding` events to `on_finding`.
pub fn invoke_installed_scan<F>(
    store_path: impl AsRef<Path>,
    package: &InstalledPackage,
    permissions: &PluginPermissions,
    enabled: bool,
    scan: SecurityScanRequest,
    on_finding: F,
) -> Result<IsolatedScanOutcome>
where
    F: FnMut(&SecurityFindingInput) -> Result<()>,
{
    let options = IsolatedWorkerOptions {
        timeout: DEFAULT_SCAN_WORKER_TIMEOUT,
        executable: None,
    };
    invoke_installed_scan_with_options(
        store_path,
        package,
        permissions,
        enabled,
        scan,
        &options,
        on_finding,
    )
}

/// Run an installed security extension in an isolated scan worker process with
/// explicit worker options.
#[allow(clippy::too_many_arguments)]
pub fn invoke_installed_scan_with_options<F>(
    store_path: impl AsRef<Path>,
    package: &InstalledPackage,
    permissions: &PluginPermissions,
    enabled: bool,
    scan: SecurityScanRequest,
    options: &IsolatedWorkerOptions,
    on_finding: F,
) -> Result<IsolatedScanOutcome>
where
    F: FnMut(&SecurityFindingInput) -> Result<()>,
{
    let outcome = invoke_worker_process(
        store_path.as_ref(),
        package,
        permissions,
        enabled,
        WorkerInvocationMode::Scan,
        Some(scan),
        PluginPayloads {
            projects: serde_json::Value::Array(Vec::new()),
            diagnostics: serde_json::Value::Array(Vec::new()),
            git_status: serde_json::Value::Array(Vec::new()),
        },
        options,
        |_, _| {
            Err(PluginError::InvalidPackage(
                "notifications are not available during security scans".into(),
            ))
        },
        on_finding,
    )?;
    Ok(IsolatedScanOutcome {
        output: outcome.output,
        truncated: outcome.scan_truncated,
    })
}

#[allow(clippy::too_many_arguments)]
fn invoke_worker_process<N, F>(
    store_path: &Path,
    package: &InstalledPackage,
    permissions: &PluginPermissions,
    enabled: bool,
    mode: WorkerInvocationMode,
    scan: Option<SecurityScanRequest>,
    payloads: PluginPayloads,
    options: &IsolatedWorkerOptions,
    on_notification: N,
    on_finding: F,
) -> Result<WorkerOutcome>
where
    N: FnMut(&str, &str) -> Result<()>,
    F: FnMut(&SecurityFindingInput) -> Result<()>,
{
    if options.timeout.is_zero() {
        return Err(PluginError::InvalidPackage(
            "plugin worker timeout must be non-zero".into(),
        ));
    }
    if Instant::now().checked_add(options.timeout).is_none() {
        return Err(PluginError::InvalidPackage(
            "plugin worker timeout is too large".into(),
        ));
    }
    let request = WorkerInvocationRequest {
        protocol_version: WORKER_PROTOCOL_VERSION.to_string(),
        store_path: store_path.to_path_buf(),
        install_path: package.install_path.clone(),
        manifest: package.manifest.clone(),
        signature: package.signature.clone(),
        permissions: permissions.clone(),
        enabled,
        mode,
        scan,
        payloads,
    };
    let encoded = serde_json::to_vec(&request).map_err(|error| {
        worker_failed(format!("could not encode plugin worker request: {error}"))
    })?;
    if encoded.len() > MAX_WORKER_REQUEST_BYTES {
        return Err(worker_failed(format!(
            "plugin worker request exceeds the {} MB limit",
            MAX_WORKER_REQUEST_BYTES / (1024 * 1024)
        )));
    }
    let executable = match &options.executable {
        Some(executable) => executable.clone(),
        None => std::env::current_exe().map_err(|error| {
            worker_failed(format!(
                "could not locate plugin worker executable: {error}"
            ))
        })?,
    };
    let mut command = Command::new(executable);
    command
        .env(PLUGIN_WORKER_ENV, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = command
        .spawn()
        .map_err(|error| worker_failed(format!("could not start plugin worker: {error}")))?;
    supervise_worker(
        child,
        encoded,
        options.timeout,
        mode == WorkerInvocationMode::Scan,
        on_notification,
        on_finding,
    )
}

fn worker_failed(detail: impl Into<String>) -> PluginError {
    PluginError::WorkerFailed {
        detail: detail.into(),
    }
}

fn terminate_worker(child: &mut Child) {
    if child.kill().is_ok() {
        let _ = child.wait();
        return;
    }
    // The worker may have exited just before kill, or kill may have been
    // refused. Reap it when it is already gone without risking a wait that
    // outlives the hard deadline.
    let _ = child.try_wait();
}

fn supervise_worker<N, F>(
    mut child: Child,
    request: Vec<u8>,
    timeout: Duration,
    scan_mode: bool,
    mut on_notification: N,
    mut on_finding: F,
) -> Result<WorkerOutcome>
where
    N: FnMut(&str, &str) -> Result<()>,
    F: FnMut(&SecurityFindingInput) -> Result<()>,
{
    let (stdin, stdout, stderr) =
        match (child.stdin.take(), child.stdout.take(), child.stderr.take()) {
            (Some(stdin), Some(stdout), Some(stderr)) => (stdin, stdout, stderr),
            _ => {
                terminate_worker(&mut child);
                return Err(worker_failed(
                    "plugin worker standard streams are unavailable",
                ));
            }
        };
    let (sender, receiver) = mpsc::channel::<ReaderMessage>();
    let stdout_thread = match std::thread::Builder::new()
        .name("developaa-plugin-worker-stdout".into())
        .spawn(move || read_worker_stdout(stdout, sender))
    {
        Ok(thread) => thread,
        Err(error) => {
            terminate_worker(&mut child);
            return Err(worker_failed(format!(
                "could not start plugin worker monitor: {error}"
            )));
        }
    };
    let stderr_thread = match std::thread::Builder::new()
        .name("developaa-plugin-worker-stderr".into())
        .spawn(move || {
            let _ = drain_worker_stderr(stderr);
        }) {
        Ok(thread) => thread,
        Err(error) => {
            terminate_worker(&mut child);
            let _ = stdout_thread.join();
            return Err(worker_failed(format!(
                "could not start plugin worker monitor: {error}"
            )));
        }
    };
    let request_thread = match std::thread::Builder::new()
        .name("developaa-plugin-worker-stdin".into())
        .spawn(move || write_worker_request(stdin, request))
    {
        Ok(thread) => thread,
        Err(error) => {
            terminate_worker(&mut child);
            let _ = stdout_thread.join();
            let _ = stderr_thread.join();
            return Err(worker_failed(format!(
                "could not start plugin worker input task: {error}"
            )));
        }
    };
    let deadline = match Instant::now().checked_add(timeout) {
        Some(deadline) => deadline,
        None => {
            terminate_worker(&mut child);
            drop(receiver);
            let _ = request_thread.join();
            let _ = stdout_thread.join();
            let _ = stderr_thread.join();
            return Err(PluginError::InvalidPackage(
                "plugin worker timeout is too large".into(),
            ));
        }
    };

    let mut final_event: Option<FinalEvent> = None;
    let mut exit_status: Option<ExitStatus> = None;
    let mut reader_done = false;
    let mut abort_error: Option<PluginError> = None;
    let mut callback_error: Option<PluginError> = None;
    let mut timed_out = false;
    let mut notifications_seen = 0_usize;
    let mut findings_seen = 0_usize;
    let mut scan_truncated_seen = false;

    loop {
        loop {
            match receiver.try_recv() {
                Ok(ReaderMessage::Event(event)) => match event {
                    WorkerEvent::Notification { title, message } => {
                        if final_event.is_some() {
                            abort_error = Some(worker_failed(
                                "plugin worker emitted an event after its final event",
                            ));
                            break;
                        }
                        notifications_seen += 1;
                        if notifications_seen > MAX_WORKER_NOTIFICATION_EVENTS {
                            abort_error = Some(worker_failed(
                                "plugin worker emitted too many notification events",
                            ));
                            break;
                        }
                        if let Err(error) = on_notification(&title, &message) {
                            callback_error = Some(error);
                            break;
                        }
                    }
                    WorkerEvent::Finding { finding } => {
                        if final_event.is_some() {
                            abort_error = Some(worker_failed(
                                "plugin worker emitted an event after its final event",
                            ));
                            break;
                        }
                        if !scan_mode {
                            abort_error = Some(worker_failed(
                                "plugin worker emitted a finding event outside scan mode",
                            ));
                            break;
                        }
                        findings_seen += 1;
                        if findings_seen > MAX_WORKER_FINDING_EVENTS {
                            abort_error = Some(worker_failed(
                                "plugin worker emitted too many finding events",
                            ));
                            break;
                        }
                        if let Err(error) = on_finding(&finding) {
                            callback_error = Some(error);
                            break;
                        }
                    }
                    WorkerEvent::ScanTruncated => {
                        if final_event.is_some() {
                            abort_error = Some(worker_failed(
                                "plugin worker emitted an event after its final event",
                            ));
                            break;
                        }
                        if !scan_mode {
                            abort_error = Some(worker_failed(
                                "plugin worker emitted a scan truncation event outside scan mode",
                            ));
                            break;
                        }
                        if scan_truncated_seen {
                            abort_error = Some(worker_failed(
                                "plugin worker emitted duplicate scan truncation events",
                            ));
                            break;
                        }
                        scan_truncated_seen = true;
                    }
                    WorkerEvent::Result { output } => {
                        if final_event.is_some() {
                            abort_error =
                                Some(worker_failed("plugin worker emitted multiple final events"));
                            break;
                        }
                        final_event = Some(FinalEvent::Result(output));
                    }
                    WorkerEvent::Error { message } => {
                        if final_event.is_some() {
                            abort_error =
                                Some(worker_failed("plugin worker emitted multiple final events"));
                            break;
                        }
                        final_event = Some(FinalEvent::Error(message));
                    }
                },
                Ok(ReaderMessage::Failed(detail)) => {
                    abort_error = Some(worker_failed(detail));
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    reader_done = true;
                    break;
                }
            }
        }
        if abort_error.is_some() || callback_error.is_some() {
            break;
        }
        if exit_status.is_none() {
            match child.try_wait() {
                Ok(Some(status)) => exit_status = Some(status),
                Ok(None) => {}
                Err(error) => {
                    abort_error = Some(worker_failed(format!(
                        "could not wait for plugin worker: {error}"
                    )));
                    break;
                }
            }
        }
        if reader_done && exit_status.is_some() {
            break;
        }
        if Instant::now() >= deadline {
            timed_out = true;
            break;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        std::thread::sleep(remaining.min(Duration::from_millis(10)));
    }

    if exit_status.is_none() {
        terminate_worker(&mut child);
    }
    drop(receiver);
    // Do not join monitor threads: a descendant that inherited a pipe could
    // keep a reader or request writer blocked beyond the parent deadline. The
    // worker itself has exited or been killed and waited for above; detached
    // helper threads end once their pipes close.
    drop(request_thread);
    drop(stdout_thread);
    drop(stderr_thread);

    if timed_out {
        return Err(PluginError::WorkerTimeout { timeout });
    }
    if let Some(error) = callback_error {
        return Err(error);
    }
    if let Some(error) = abort_error {
        return Err(error);
    }
    let status = exit_status.expect("worker exit status is checked before outcome");
    if !status.success() {
        return Err(worker_failed(format!("plugin worker exited with {status}")));
    }
    match final_event {
        Some(FinalEvent::Result(output)) => Ok(WorkerOutcome {
            output,
            scan_truncated: scan_truncated_seen,
        }),
        Some(FinalEvent::Error(message)) => Err(PluginError::WorkerInvocationFailed(message)),
        None => Err(worker_failed(
            "plugin worker exited without reporting a result",
        )),
    }
}

fn write_worker_request<W: Write>(mut stdin: W, request: Vec<u8>) {
    let _ = stdin.write_all(&request);
    let _ = stdin.flush();
}

fn drain_worker_stderr<R: Read>(mut reader: R) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut buffer = [0_u8; 8 * 1024];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                if kept.len() < MAX_WORKER_STDERR_BYTES {
                    let keep = (MAX_WORKER_STDERR_BYTES - kept.len()).min(read);
                    kept.extend_from_slice(&buffer[..keep]);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    kept
}

fn read_worker_stdout<R: Read>(reader: R, sender: mpsc::Sender<ReaderMessage>) {
    let mut reader = BufReader::new(reader);
    let mut line = Vec::new();
    let mut total_bytes = 0_usize;
    let mut event_count = 0_usize;
    let mut notification_count = 0_usize;
    let mut finding_count = 0_usize;
    let mut scan_truncated_seen = false;
    let mut saw_final = false;
    loop {
        match read_bounded_line(&mut reader, &mut line, &mut total_bytes) {
            Ok(None) => {
                if !saw_final {
                    let _ = sender.send(ReaderMessage::Failed(
                        "plugin worker closed its output without reporting a result".into(),
                    ));
                }
                return;
            }
            Ok(Some(())) => {}
            Err(detail) => {
                let _ = sender.send(ReaderMessage::Failed(detail));
                return;
            }
        }
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        if event_count >= MAX_WORKER_EVENTS {
            let _ = sender.send(ReaderMessage::Failed(
                "plugin worker emitted too many events".into(),
            ));
            return;
        }
        event_count += 1;
        let event = match decode_worker_event(&line) {
            Ok(event) => event,
            Err(detail) => {
                let _ = sender.send(ReaderMessage::Failed(format!(
                    "plugin worker protocol error: {detail}"
                )));
                return;
            }
        };
        match &event {
            WorkerEvent::Notification { .. } => {
                if saw_final {
                    let _ = sender.send(ReaderMessage::Failed(
                        "plugin worker emitted an event after its final event".into(),
                    ));
                    return;
                }
                notification_count += 1;
                if notification_count > MAX_WORKER_NOTIFICATION_EVENTS {
                    let _ = sender.send(ReaderMessage::Failed(
                        "plugin worker emitted too many notification events".into(),
                    ));
                    return;
                }
            }
            WorkerEvent::Finding { .. } => {
                if saw_final {
                    let _ = sender.send(ReaderMessage::Failed(
                        "plugin worker emitted an event after its final event".into(),
                    ));
                    return;
                }
                finding_count += 1;
                if finding_count > MAX_WORKER_FINDING_EVENTS {
                    let _ = sender.send(ReaderMessage::Failed(
                        "plugin worker emitted too many finding events".into(),
                    ));
                    return;
                }
            }
            WorkerEvent::ScanTruncated => {
                if saw_final {
                    let _ = sender.send(ReaderMessage::Failed(
                        "plugin worker emitted an event after its final event".into(),
                    ));
                    return;
                }
                if scan_truncated_seen {
                    let _ = sender.send(ReaderMessage::Failed(
                        "plugin worker emitted duplicate scan truncation events".into(),
                    ));
                    return;
                }
                scan_truncated_seen = true;
            }
            WorkerEvent::Result { .. } | WorkerEvent::Error { .. } => {
                if saw_final {
                    let _ = sender.send(ReaderMessage::Failed(
                        "plugin worker emitted multiple final events".into(),
                    ));
                    return;
                }
                saw_final = true;
            }
        }
        if sender.send(ReaderMessage::Event(event)).is_err() {
            return;
        }
    }
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    line: &mut Vec<u8>,
    total_bytes: &mut usize,
) -> std::result::Result<Option<()>, String> {
    line.clear();
    loop {
        let (consumed, saw_newline) = {
            let available = match reader.fill_buf() {
                Ok(available) => available,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(format!("could not read plugin worker output: {error}")),
            };
            if available.is_empty() {
                if line.is_empty() {
                    return Ok(None);
                }
                return Err("plugin worker output ended before a newline".into());
            }
            if let Some(index) = available.iter().position(|byte| *byte == b'\n') {
                if line.len().saturating_add(index) > MAX_WORKER_LINE_BYTES {
                    return Err("plugin worker output line exceeds the 7 MB limit".into());
                }
                if total_bytes.saturating_add(index + 1) > MAX_WORKER_OUTPUT_BYTES {
                    return Err("plugin worker output exceeds the 8 MB limit".into());
                }
                line.extend_from_slice(&available[..index]);
                (index + 1, true)
            } else {
                let length = available.len();
                if line.len().saturating_add(length) > MAX_WORKER_LINE_BYTES {
                    return Err("plugin worker output line exceeds the 7 MB limit".into());
                }
                if total_bytes.saturating_add(length) > MAX_WORKER_OUTPUT_BYTES {
                    return Err("plugin worker output exceeds the 8 MB limit".into());
                }
                line.extend_from_slice(available);
                (length, false)
            }
        };
        reader.consume(consumed);
        *total_bytes += consumed;
        if saw_newline {
            return Ok(Some(()));
        }
    }
}

fn decode_worker_event(line: &[u8]) -> std::result::Result<WorkerEvent, String> {
    let value: serde_json::Value =
        serde_json::from_slice(line).map_err(|error| format!("invalid JSON: {error}"))?;
    let object = value
        .as_object()
        .ok_or_else(|| "event must be a JSON object".to_string())?;
    let kind = object
        .get("event")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "event field must be a string".to_string())?;
    match kind {
        "notification" => {
            require_exact_fields(object, &["protocolVersion", "event", "title", "message"])?;
            verify_protocol_version(object)?;
            let title = string_field(object, "title")?;
            let message = string_field(object, "message")?;
            let payload = serde_json::json!({ "title": title, "message": message });
            notification_content(&payload)
                .map_err(|error| format!("invalid notification event: {error}"))?;
            Ok(WorkerEvent::Notification {
                title: title.to_string(),
                message: message.to_string(),
            })
        }
        "finding" => {
            require_exact_fields(object, &["protocolVersion", "event", "finding"])?;
            verify_protocol_version(object)?;
            let finding_value = object
                .get("finding")
                .ok_or_else(|| "finding field is required".to_string())?;
            let finding: SecurityFindingInput = serde_json::from_value(finding_value.clone())
                .map_err(|error| format!("invalid finding event: {error}"))?;
            validate_finding_input(&finding)
                .map_err(|error| format!("invalid finding event: {error}"))?;
            Ok(WorkerEvent::Finding { finding })
        }
        "scan-truncated" => {
            require_exact_fields(object, &["protocolVersion", "event"])?;
            verify_protocol_version(object)?;
            Ok(WorkerEvent::ScanTruncated)
        }
        "result" => {
            require_exact_fields(object, &["protocolVersion", "event", "output"])?;
            verify_protocol_version(object)?;
            let output = string_field(object, "output")?;
            if output.len() > MAX_CAPABILITY_PAYLOAD_BYTES {
                return Err("result event exceeds the 1 MB limit".into());
            }
            Ok(WorkerEvent::Result {
                output: output.to_string(),
            })
        }
        "error" => {
            require_exact_fields(object, &["protocolVersion", "event", "message"])?;
            verify_protocol_version(object)?;
            let message = string_field(object, "message")?;
            if message.is_empty() {
                return Err("error event message must not be empty".into());
            }
            if message.len() > MAX_WORKER_ERROR_BYTES {
                return Err("error event exceeds the 64 KB limit".into());
            }
            Ok(WorkerEvent::Error {
                message: message.to_string(),
            })
        }
        other => Err(format!("unknown worker event type: {other}")),
    }
}

fn verify_protocol_version(
    object: &serde_json::Map<String, serde_json::Value>,
) -> std::result::Result<(), String> {
    let protocol_version = string_field(object, "protocolVersion")?;
    if protocol_version != WORKER_PROTOCOL_VERSION {
        return Err(format!("unsupported protocol version: {protocol_version}"));
    }
    Ok(())
}

fn require_exact_fields(
    object: &serde_json::Map<String, serde_json::Value>,
    expected: &[&str],
) -> std::result::Result<(), String> {
    if let Some(field) = object
        .keys()
        .find(|field| !expected.contains(&field.as_str()))
    {
        return Err(format!("unexpected field: {field}"));
    }
    for field in expected {
        if !object.contains_key(*field) {
            return Err(format!("missing field: {field}"));
        }
    }
    Ok(())
}

fn string_field<'a>(
    object: &'a serde_json::Map<String, serde_json::Value>,
    field: &str,
) -> std::result::Result<&'a str, String> {
    object
        .get(field)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("{field} must be a string"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_event(event: &OutgoingWorkerEvent<'_>) -> String {
        String::from_utf8(encode_worker_event(event).unwrap()).unwrap()
    }

    #[test]
    fn decodes_notification_result_and_error_events() {
        let line = encode_event(&OutgoingWorkerEvent {
            protocol_version: WORKER_PROTOCOL_VERSION,
            event: "notification",
            output: None,
            title: Some("Heads up"),
            message: Some("A message"),
            finding: None,
        });
        assert_eq!(
            decode_worker_event(line.as_bytes()).unwrap(),
            WorkerEvent::Notification {
                title: "Heads up".into(),
                message: "A message".into()
            }
        );

        let line = encode_event(&OutgoingWorkerEvent {
            protocol_version: WORKER_PROTOCOL_VERSION,
            event: "result",
            output: Some("output"),
            title: None,
            message: None,
            finding: None,
        });
        assert_eq!(
            decode_worker_event(line.as_bytes()).unwrap(),
            WorkerEvent::Result {
                output: "output".into()
            }
        );

        let line = encode_event(&OutgoingWorkerEvent {
            protocol_version: WORKER_PROTOCOL_VERSION,
            event: "error",
            output: None,
            title: None,
            message: Some("failed"),
            finding: None,
        });
        assert_eq!(
            decode_worker_event(line.as_bytes()).unwrap(),
            WorkerEvent::Error {
                message: "failed".into()
            }
        );
    }

    #[test]
    fn rejects_malformed_or_unexpected_worker_events() {
        for invalid in [
            "not json",
            "[]",
            r#"{"event":"result","output":"x"}"#,
            r#"{"protocolVersion":"2","event":"result","output":"x"}"#,
            r#"{"protocolVersion":"1","event":"result","output":"x","extra":true}"#,
            r#"{"protocolVersion":"1","event":"result"}"#,
            r#"{"protocolVersion":"1","event":"unknown"}"#,
            r#"{"protocolVersion":"1","event":"notification","title":" ","message":""}"#,
            r#"{"protocolVersion":"1","event":"notification","title":"ok","message":"x","output":"y"}"#,
            r#"{"protocolVersion":"1","event":"error","message":""}"#,
        ] {
            assert!(
                decode_worker_event(invalid.as_bytes()).is_err(),
                "{invalid} should be rejected"
            );
        }
        let long_error = format!(
            r#"{{"protocolVersion":"1","event":"error","message":"{}"}}"#,
            "x".repeat(MAX_WORKER_ERROR_BYTES + 1)
        );
        assert!(decode_worker_event(long_error.as_bytes()).is_err());
    }

    #[test]
    fn event_writer_bounds_notifications_and_closes_after_final_event() {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        struct SharedWriter(Arc<Mutex<Vec<u8>>>);
        impl Write for SharedWriter {
            fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buffer);
                Ok(buffer.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let writer = WorkerEventWriter::new(SharedWriter(Arc::clone(&bytes)));
        writer.emit_notification("Title", "Message").unwrap();
        assert!(writer.emit_notification(" ", "Message").is_err());
        writer.finish_result("done").unwrap();
        assert!(writer.emit_notification("Late", "Message").is_err());
        assert!(writer.finish_result("again").is_err());
        assert!(writer.finish_error("again").is_err());

        let recorded = bytes.lock().unwrap().clone();
        let lines: Vec<_> = recorded
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.is_empty())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(
            decode_worker_event(lines[0]).unwrap(),
            WorkerEvent::Notification {
                title: "Title".into(),
                message: "Message".into()
            }
        );
        assert_eq!(
            decode_worker_event(lines[1]).unwrap(),
            WorkerEvent::Result {
                output: "done".into()
            }
        );
    }

    #[test]
    fn event_writer_caps_notification_count_and_result_size() {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        struct SharedWriter(Arc<Mutex<Vec<u8>>>);
        impl Write for SharedWriter {
            fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buffer);
                Ok(buffer.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let writer = WorkerEventWriter::new(SharedWriter(Arc::clone(&bytes)));
        for index in 0..MAX_WORKER_NOTIFICATION_EVENTS {
            writer
                .emit_notification("Title", &format!("message {index}"))
                .unwrap();
        }
        let error = writer.emit_notification("Title", "too many").unwrap_err();
        assert!(error.to_string().contains("notification event limit"));
        assert!(writer
            .finish_result(&"x".repeat(MAX_CAPABILITY_PAYLOAD_BYTES + 1))
            .is_err());
    }

    #[test]
    fn bounded_line_reader_rejects_oversized_lines_without_unbounded_buffering() {
        struct LimitReader {
            remaining: usize,
        }
        impl Read for LimitReader {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                let count = buffer.len().min(self.remaining);
                buffer[..count].fill(b'x');
                self.remaining -= count;
                Ok(count)
            }
        }
        let mut reader = BufReader::new(LimitReader {
            remaining: MAX_WORKER_LINE_BYTES + 1024,
        });
        let mut line = Vec::new();
        let mut total = 0;
        let error = read_bounded_line(&mut reader, &mut line, &mut total).unwrap_err();
        assert!(error.contains("line exceeds"));
        assert_eq!(line.len(), MAX_WORKER_LINE_BYTES);
        assert!(total <= MAX_WORKER_LINE_BYTES);
    }

    #[test]
    fn stderr_drain_keeps_a_bounded_prefix_and_consumes_the_rest() {
        let input = vec![b'e'; MAX_WORKER_STDERR_BYTES * 2 + 17];
        let kept = drain_worker_stderr(&input[..]);
        assert_eq!(kept.len(), MAX_WORKER_STDERR_BYTES);
        assert!(kept.iter().all(|byte| *byte == b'e'));
    }

    #[test]
    fn rejects_empty_and_oversized_worker_requests() {
        assert!(read_bounded_request(&b""[..], 1024).is_err());
        let oversized = vec![b'x'; 1025];
        assert!(read_bounded_request(&oversized[..], 1024).is_err());
        assert_eq!(
            read_bounded_request(&b"{}"[..], 1024).unwrap(),
            b"{}".to_vec()
        );
    }

    fn test_worker_request() -> (tempfile::TempDir, WorkerInvocationRequest) {
        use sha2::{Digest, Sha256};

        let directory = tempfile::tempdir().unwrap();
        let store_path = directory.path().join("plugins");
        let install_path = store_path.join("dev.example.worker-test").join("1.0.0");
        std::fs::create_dir_all(&install_path).unwrap();
        let component = b"\0asm\x01\0\0\0";
        std::fs::write(install_path.join("plugin.wasm"), component).unwrap();
        let manifest: PluginManifest = serde_json::from_value(serde_json::json!({
            "manifestVersion": "1",
            "id": "dev.example.worker-test",
            "name": "Worker Test",
            "version": "1.0.0",
            "publisher": "CI",
            "apiVersion": "1",
            "runtime": "wasm32-wasip2",
            "entrypoint": "plugin.wasm",
            "capabilities": [{ "id": "workspace.projects.read", "version": "1" }],
            "files": { "plugin.wasm": format!("{:x}", Sha256::digest(component)) }
        }))
        .unwrap();
        std::fs::write(
            install_path.join("manifest.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        let permissions = PluginPermissions {
            granted_capabilities: BTreeSet::from(["workspace.projects.read".to_string()]),
        };
        std::fs::write(
            install_path.join("permissions.json"),
            serde_json::to_vec(&permissions).unwrap(),
        )
        .unwrap();
        let request = WorkerInvocationRequest {
            protocol_version: WORKER_PROTOCOL_VERSION.into(),
            store_path,
            install_path,
            manifest,
            signature: None,
            permissions,
            enabled: true,
            mode: WorkerInvocationMode::Run,
            scan: None,
            payloads: PluginPayloads {
                projects: serde_json::json!([]),
                diagnostics: serde_json::json!([]),
                git_status: serde_json::json!([]),
            },
        };
        (directory, request)
    }

    #[test]
    fn worker_request_revalidation_rejects_state_drift() {
        let (_directory, request) = test_worker_request();
        let (package, permissions) = validate_worker_request(&request).unwrap();
        assert_eq!(package.manifest.id, "dev.example.worker-test");
        assert_eq!(permissions, request.permissions);

        let (_directory, mut request) = test_worker_request();
        request.protocol_version = "2".into();
        assert!(validate_worker_request(&request)
            .unwrap_err()
            .to_string()
            .contains("unsupported plugin worker protocol version"));

        let (_directory, mut request) = test_worker_request();
        request.manifest.name = "Changed".into();
        assert!(validate_worker_request(&request)
            .unwrap_err()
            .to_string()
            .contains("installed plugin changed before worker execution"));

        let (_directory, mut request) = test_worker_request();
        request.permissions.granted_capabilities.clear();
        assert!(validate_worker_request(&request)
            .unwrap_err()
            .to_string()
            .contains("saved plugin grants changed before worker execution"));

        let (_directory, mut request) = test_worker_request();
        let extra_permissions = PluginPermissions {
            granted_capabilities: BTreeSet::from(["diagnostics.read".to_string()]),
        };
        std::fs::write(
            request.install_path.join("permissions.json"),
            serde_json::to_vec(&extra_permissions).unwrap(),
        )
        .unwrap();
        request.permissions = extra_permissions;
        assert!(validate_worker_request(&request)
            .unwrap_err()
            .to_string()
            .contains("do not match its requested capabilities"));

        let (_directory, mut request) = test_worker_request();
        let state_dir = request
            .store_path
            .join(".state")
            .join("dev.example.worker-test");
        std::fs::create_dir_all(&state_dir).unwrap();
        std::fs::write(state_dir.join("1.0.0.disabled"), b"").unwrap();
        assert!(validate_worker_request(&request)
            .unwrap_err()
            .to_string()
            .contains("enabled state changed before worker execution"));
        request.enabled = false;
        assert!(validate_worker_request(&request)
            .unwrap_err()
            .to_string()
            .contains("is disabled"));

        let (_directory, mut request) = test_worker_request();
        let state_dir = request
            .store_path
            .join(".state")
            .join("dev.example.worker-test");
        std::fs::create_dir_all(&state_dir).unwrap();
        std::fs::write(state_dir.join("active"), b"2.0.0").unwrap();
        request.mode = WorkerInvocationMode::Scan;
        assert!(validate_worker_request(&request)
            .unwrap_err()
            .to_string()
            .contains("not the active installed version"));
        request.mode = WorkerInvocationMode::Run;
        assert!(validate_worker_request(&request).is_ok());

        let (directory, mut request) = test_worker_request();
        request.install_path = directory.path().join("missing");
        assert!(validate_worker_request(&request)
            .unwrap_err()
            .to_string()
            .contains("installed plugin validation failed in worker"));
    }
}
