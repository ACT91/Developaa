use std::collections::HashMap;
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use developaa_common::paths;
use developaa_common::version::{PROTOCOL_VERSION, SERVER_VERSION};
use developaa_api::{
    ApiCollection, ApiEnvironment, ApiHistoryEntry, ApiRequestSpec, ApiWorkspaceState,
    MAX_API_DOCUMENT_BYTES, MAX_NAME_CHARS,
};
use developaa_database::{
    DatabaseConnectionProfile, DatabaseQueryResult, DatabaseSecretStatus, DatabaseWorkspaceState,
};
use developaa_core::advisory::{self, AdvisoryDetail, AdvisoryReport};
use developaa_core::installed::InstalledReport;
use developaa_core::outdated::{self, OutdatedFailure, OutdatedPackage, OutdatedReport};
use developaa_core::{open_core, Core, DependencyInventory};
use developaa_environment::environment::{self, EnvironmentSnapshot, EnvironmentTask};
use developaa_environment::ports::{
    collect_listening_ports, collect_process_parents, ListeningPort,
};
use developaa_ipc::{IpcListener, IpcServer, IpcServerConfig};
use developaa_plugins::{
    append_audit_event, default_publisher_trust_store_path, git_status_payload,
    install_package_with_grants_and_trust, invoke_installed_isolated, is_plugin_active,
    is_plugin_enabled, is_plugin_worker_process, list_installed, project_metadata_payload,
    publisher_trust_status, publisher_trust_summaries, read_audit_log, read_permissions,
    run_plugin_worker, set_active_version, set_plugin_enabled, uninstall_package,
    validate_installed_package, validate_package, verify_publisher_for_execution, AuditEvent,
    PluginManifest, PluginPayloads, PluginPermissions, PluginSignature, PublisherTrustStatus,
    PublisherTrustSummary,
};
use developaa_protocol::runtime::RuntimeInfo;
use developaa_protocol::types::{
    now, DashboardSnapshot, GitFileDiff, ManagedServiceInfo, ManagedServiceState, ProjectSnapshot,
    WorkspaceId,
};
use futures_util::{stream, StreamExt};
use serde::Serialize;
use tauri::{Emitter, Manager, RunEvent, State};
use std::time::Instant;
use tokio::sync::watch;

mod api;
mod connector;
mod containers;
mod database;
mod health_probe;
mod log_redaction;
mod search;
mod service_logs;
mod service_runner;
mod update;

use service_logs::{PersistedServiceLogLine, ServiceLogSettings, ServiceLogStore};

struct DesktopState {
    core: Arc<Core>,
    server: Arc<IpcServer>,
    detail: RuntimeDetail,
    shutdown: Mutex<Option<watch::Sender<bool>>>,
    runtime_file: PathBuf,
    token: String,
    services: Arc<Mutex<HashMap<u32, ManagedService>>>,
    service_logs: Arc<ServiceLogStore>,
    plugin_store: PathBuf,
    publisher_trust_store: PathBuf,
    api_secrets: Arc<dyn api::SecretStore>,
    api_ops: tokio::sync::Mutex<()>,
    database_secrets: Arc<dyn api::SecretStore>,
    database_ops: tokio::sync::Mutex<()>,
    database_cancellation: database::QueryCancellation,
    log_export_snapshot: Mutex<Option<(String, String)>>,
    updates: tokio::sync::Mutex<update::UpdateState>,
    update_ops: tokio::sync::Mutex<()>,
    _log_guard: tracing_appender::non_blocking::WorkerGuard,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: String,
    channel: String,
    signing_status: String,
    platform: String,
    platform_supported: bool,
    releases_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstalledPluginInfo {
    manifest: PluginManifest,
    granted_capabilities: BTreeSet<String>,
    enabled: bool,
    active: bool,
    signature: Option<PluginSignature>,
    publisher_trust: PublisherTrustStatus,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PluginPackagePreview {
    manifest: PluginManifest,
    signature: Option<PluginSignature>,
    publisher_trust: PublisherTrustStatus,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LogExportPreview {
    snapshot_id: String,
    file_name: String,
    source_size_bytes: u64,
    included_size_bytes: usize,
    modified_at_unix_seconds: u64,
    included_lines: usize,
    omitted_lines: usize,
    redacted_values: usize,
    content: String,
}

struct ManagedService {
    child: Child,
    workspace_id: String,
    script: String,
    started_at: String,
    state: ManagedServiceState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct ManagedServiceExit {
    pid: u32,
    workspace_id: String,
    script: String,
    started_at: String,
    finished_at: String,
    success: bool,
    code: Option<i32>,
    signal: Option<i32>,
}

const MAX_SERVICE_OUTPUT_LINE_BYTES: usize = 8 * 1024;

struct RuntimeDetail {
    endpoint: String,
    server_version: String,
    protocol_version: String,
    started_at: String,
    data_dir: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RuntimeStatus {
    endpoint: String,
    server_version: String,
    protocol_version: String,
    started_at: String,
    data_dir: String,
    connected: bool,
    active_connections: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SourceFile {
    path: String,
    content: String,
    size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct HttpResponse {
    status: u16,
    status_text: String,
    duration_ms: u128,
    headers: Vec<(String, String)>,
    body: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SecurityFinding {
    file: String,
    line: usize,
    rule: String,
    severity: String,
    message: String,
}

const MAX_SOURCE_BYTES: u64 = 1_048_576;
const DENY_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".next",
    ".nuxt",
    ".cache",
    ".turbo",
    "node_modules",
    "target",
    "dist",
    "build",
    "coverage",
    "vendor",
];
const DENY_SUFFIXES: &[&str] = &[
    ".pem",
    ".key",
    ".p12",
    ".pfx",
    ".keystore",
    ".jks",
    ".der",
    ".crt",
    ".cer",
];
const DENY_NAMES: &[&str] = &[
    ".npmrc",
    ".pypirc",
    ".netrc",
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
];

fn is_sensitive(relative: &Path) -> bool {
    for component in relative.components() {
        let Component::Normal(part) = component else {
            return true;
        };
        let name = part.to_string_lossy().to_ascii_lowercase();
        if DENY_DIRS.iter().any(|blocked| name == *blocked)
            || DENY_NAMES.iter().any(|blocked| name == *blocked)
            || name.starts_with(".env")
            || name.ends_with(".env")
            || name.starts_with("credentials.")
            || name.starts_with("secrets.")
            || DENY_SUFFIXES.iter().any(|suffix| name.ends_with(suffix))
        {
            return true;
        }
    }
    false
}

fn read_source_file(root: &Path, relative: &str) -> Result<SourceFile, String> {
    let relative_path = Path::new(relative);
    if relative_path.is_absolute() || relative.trim().is_empty() {
        return Err("Only relative paths inside the registered project can be previewed.".into());
    }
    if is_sensitive(relative_path) {
        return Err("That path is blocked because it can contain secrets, credentials, dependencies, or build output.".into());
    }

    let canonical_root = root
        .canonicalize()
        .map_err(|_| "The registered project root is no longer available.".to_string())?;
    let candidate = canonical_root.join(relative_path);
    let canonical_file = candidate
        .canonicalize()
        .map_err(|_| "That file could not be found inside the registered project.".to_string())?;

    if !canonical_file.starts_with(&canonical_root) {
        return Err("That path resolves outside the registered project.".into());
    }
    let canonical_relative = canonical_file
        .strip_prefix(&canonical_root)
        .map_err(|_| "That path resolves outside the registered project.".to_string())?;
    if is_sensitive(canonical_relative) {
        return Err("That path is blocked because it can contain secrets, credentials, dependencies, or build output.".into());
    }

    let metadata = std::fs::metadata(&canonical_file)
        .map_err(|_| "The file could not be inspected.".to_string())?;
    if !metadata.is_file() {
        return Err("Only regular files can be previewed.".into());
    }
    if metadata.len() > MAX_SOURCE_BYTES {
        return Err("That file is larger than the 1 MB preview limit.".into());
    }

    let bytes =
        std::fs::read(&canonical_file).map_err(|_| "The file could not be read.".to_string())?;
    let content = String::from_utf8(bytes)
        .map_err(|_| "Binary or non-UTF-8 files cannot be previewed.".to_string())?;
    if content.contains('\0') {
        return Err("Binary files cannot be previewed.".into());
    }

    Ok(SourceFile {
        path: relative.replace('\\', "/"),
        size: metadata.len(),
        content,
    })
}

fn normalize_project_path(relative: &str) -> Result<String, String> {
    if relative.is_empty() || relative.contains('\0') {
        return Err("Choose a relative path inside the registered project.".into());
    }
    let normalized = relative.replace('\\', "/");
    let path = Path::new(&normalized);
    if path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err("That path must stay inside the registered project.".into());
    }
    Ok(normalized)
}

/// Resolve a project-relative path to an absolute location while guaranteeing
/// it stays inside the registered root. Deleted files are allowed: the nearest
/// existing ancestor is canonicalized so symlinked directories cannot escape.
fn resolve_project_location(root: &Path, relative: &str) -> Result<(PathBuf, String), String> {
    let normalized = normalize_project_path(relative)?;
    let canonical_root = root
        .canonicalize()
        .map_err(|_| "The registered project root is no longer available.".to_string())?;
    let candidate = canonical_root.join(Path::new(&normalized));

    if candidate.exists() {
        let canonical = candidate
            .canonicalize()
            .map_err(|_| "That location could not be resolved inside the registered project.".to_string())?;
        if !canonical.starts_with(&canonical_root) {
            return Err("That path resolves outside the registered project.".into());
        }
        return Ok((canonical, normalized));
    }

    let mut ancestor: Option<&Path> = Some(candidate.as_path());
    let mut contained = false;
    while let Some(path) = ancestor {
        if path.exists() {
            let canonical = path.canonicalize().map_err(|_| {
                "That location could not be resolved inside the registered project.".to_string()
            })?;
            contained = canonical.starts_with(&canonical_root);
            break;
        }
        if path == canonical_root.as_path() {
            contained = true;
            break;
        }
        ancestor = path.parent();
    }
    if !contained {
        return Err("That path resolves outside the registered project.".into());
    }
    Ok((candidate, normalized))
}

fn collect_project_diff(root: &Path, relative: &str) -> Result<GitFileDiff, String> {
    let normalized = developaa_git::validate_diff_path(relative).map_err(|error| error.to_string())?;
    if is_sensitive(Path::new(&normalized)) {
        return Err("That path is blocked because it can contain secrets, credentials, dependencies, or build output.".into());
    }
    developaa_git::collect_file_diff(root, &normalized).map_err(|error| error.to_string())
}

impl DesktopState {
    fn runtime_status(&self) -> RuntimeStatus {
        RuntimeStatus {
            endpoint: self.detail.endpoint.clone(),
            server_version: self.detail.server_version.clone(),
            protocol_version: self.detail.protocol_version.clone(),
            started_at: self.detail.started_at.clone(),
            data_dir: self.detail.data_dir.clone(),
            connected: true,
            active_connections: self.server.active_connections(),
        }
    }
}

#[tauri::command]
async fn get_dashboard(state: State<'_, DesktopState>) -> Result<DashboardSnapshot, String> {
    Ok(state.core.dashboard().await)
}

#[tauri::command]
async fn register_project(
    state: State<'_, DesktopState>,
    path: String,
) -> Result<ProjectSnapshot, String> {
    let root = PathBuf::from(&path)
        .canonicalize()
        .map_err(|error| format!("Project directory is unavailable: {error}"))?;
    if !root.is_dir() {
        return Err("Select a project directory.".into());
    }
    let project = state
        .core
        .register_workspace(developaa_protocol::methods::WorkspaceRegisterParams {
            workspace_id: WorkspaceId::new(),
            path: root.to_string_lossy().into_owned(),
            ide: None,
            language: None,
            framework: None,
        })
        .await
        .map_err(|error| error.to_string())?;
    state
        .core
        .snapshot(&project.id)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn remove_project(
    state: State<'_, DesktopState>,
    workspace_id: String,
) -> Result<(), String> {
    let id = WorkspaceId::from_string(workspace_id.clone());

    // Stop managed process trees before removing their workspace metadata. Keep
    // the project registered if a process cannot be stopped so the developer
    // can retry from the service manager.
    {
        let mut services = state
            .services
            .lock()
            .map_err(|_| "Service manager is unavailable.".to_string())?;
        stop_workspace_services_with(&mut services, &workspace_id, terminate_service)?;
    }

    let _api_guard = state.api_ops.lock().await;
    api::remove_workspace_secrets(&state.core, &state.api_secrets, &id).await?;
    let _database_guard = state.database_ops.lock().await;
    database::remove_workspace_secrets(&state.core, &state.database_secrets, &id).await?;
    state.service_logs.clear_workspace(&workspace_id)?;
    state
        .core
        .unregister_workspace(&id)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn refresh_project(
    state: State<'_, DesktopState>,
    workspace_id: String,
) -> Result<ProjectSnapshot, String> {
    let id = WorkspaceId::from_string(workspace_id);
    state
        .core
        .refresh_git(&id)
        .await
        .map_err(|error| error.to_string())?;
    state
        .core
        .snapshot(&id)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn inspect_dependencies(
    state: State<'_, DesktopState>,
    workspace_id: String,
) -> Result<DependencyInventory, String> {
    let id = WorkspaceId::from_string(workspace_id);
    state
        .core
        .dependencies(&id)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn check_dependency_installed_state(
    state: State<'_, DesktopState>,
    workspace_id: String,
) -> Result<InstalledReport, String> {
    let id = WorkspaceId::from_string(workspace_id);
    state
        .core
        .installed_dependencies(&id)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn export_dependency_sbom(
    state: State<'_, DesktopState>,
    workspace_id: String,
    destination: String,
) -> Result<usize, String> {
    let id = WorkspaceId::from_string(workspace_id);
    let snapshot = state
        .core
        .snapshot(&id)
        .await
        .map_err(|error| error.to_string())?;
    let inventory = state
        .core
        .dependencies(&id)
        .await
        .map_err(|error| error.to_string())?;
    if inventory.locked.is_empty() {
        return Err("No lockfile-resolved packages are available to export.".to_string());
    }
    let document = developaa_core::cyclonedx_sbom(
        &snapshot.project.name,
        &inventory.locked,
        &inventory.lockfiles,
    );
    let components = document
        .get("components")
        .and_then(serde_json::Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let content = serde_json::to_string_pretty(&document)
        .map_err(|error| format!("Could not generate the SBOM: {error}"))?;
    let target = validate_new_export_destination(
        state.core.data_dir(),
        Path::new(&destination),
        "application data",
    )?;
    write_new_export(&target, content.as_bytes(), "SBOM")?;
    Ok(components)
}

const OSV_BATCH_TIMEOUT_SECONDS: u64 = 20;
const OSV_DETAIL_TIMEOUT_SECONDS: u64 = 8;
const OSV_DETAIL_BUDGET_SECONDS: u64 = 30;
const OSV_MAX_BATCH_RESPONSE_BYTES: usize = 4 * 1_048_576;
const OSV_MAX_DETAIL_RESPONSE_BYTES: usize = 512 * 1024;
const OSV_MAX_DETAILS: usize = 40;
const OSV_DETAIL_CONCURRENCY: usize = 6;

#[tauri::command]
async fn check_dependency_advisories(
    state: State<'_, DesktopState>,
    workspace_id: String,
) -> Result<AdvisoryReport, String> {
    let id = WorkspaceId::from_string(workspace_id);
    let inventory = state
        .core
        .dependencies(&id)
        .await
        .map_err(|error| error.to_string())?;
    let prepared = advisory::prepare_queries(&inventory.locked);
    let mut details_truncated = false;
    if prepared.targets.is_empty() {
        return Ok(AdvisoryReport {
            checked_at: now(),
            checked_packages: 0,
            skipped_packages: prepared.skipped,
            truncated: prepared.truncated,
            packages: Vec::new(),
            details: Vec::new(),
            details_truncated,
        });
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(OSV_BATCH_TIMEOUT_SECONDS))
        .build()
        .map_err(|error| format!("Could not prepare the OSV.dev request: {error}"))?;
    let request = advisory::querybatch_request(&prepared.targets);
    let body = serde_json::to_vec(&request)
        .map_err(|error| format!("Could not prepare the OSV.dev request: {error}"))?;
    if body.len() > 1_048_576 {
        return Err("OSV.dev request exceeds the 1 MB limit.".to_string());
    }
    let response = client
        .post(advisory::OSV_QUERYBATCH_ENDPOINT)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(body)
        .send()
        .await
        .map_err(|error| format!("OSV.dev request failed: {error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("OSV.dev returned HTTP {}.", status.as_u16()));
    }
    let bytes = read_response_body(
        response,
        OSV_MAX_BATCH_RESPONSE_BYTES,
        "4 MB advisory",
    )
    .await?;
    let value: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| "OSV.dev returned an unreadable response.".to_string())?;
    let parsed = advisory::parse_querybatch(&prepared.targets, &value)?;

    let mut unique_ids = BTreeSet::new();
    for package in &parsed.packages {
        unique_ids.extend(package.ids.iter().cloned());
    }
    let mut detail_ids: Vec<String> = unique_ids.into_iter().collect();
    if detail_ids.len() > OSV_MAX_DETAILS {
        detail_ids.truncate(OSV_MAX_DETAILS);
        details_truncated = true;
    }
    let details = fetch_advisory_details(&detail_ids, &mut details_truncated).await;

    Ok(AdvisoryReport {
        checked_at: now(),
        checked_packages: prepared.targets.len(),
        skipped_packages: prepared.skipped,
        truncated: prepared.truncated || parsed.truncated,
        packages: parsed.packages,
        details,
        details_truncated,
    })
}

async fn fetch_advisory_details(ids: &[String], truncated: &mut bool) -> Vec<AdvisoryDetail> {
    if ids.is_empty() {
        return Vec::new();
    }
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(OSV_DETAIL_TIMEOUT_SECONDS))
        .build()
    {
        Ok(client) => client,
        Err(_) => {
            *truncated = true;
            return Vec::new();
        }
    };
    let mut details = stream::iter(
        ids.iter()
            .cloned()
            .map(|id| fetch_advisory_detail(&client, id)),
    )
    .buffer_unordered(OSV_DETAIL_CONCURRENCY);
    let deadline = Instant::now() + std::time::Duration::from_secs(OSV_DETAIL_BUDGET_SECONDS);
    let mut collected = Vec::new();
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            *truncated = true;
            break;
        }
        match tokio::time::timeout(remaining, details.next()).await {
            Ok(Some(Some(detail))) => collected.push(detail),
            Ok(Some(None)) => {}
            Ok(None) => break,
            Err(_) => {
                *truncated = true;
                break;
            }
        }
    }
    collected.sort_by(|left, right| left.id.cmp(&right.id));
    collected
}

async fn fetch_advisory_detail(client: &reqwest::Client, id: String) -> Option<AdvisoryDetail> {
    let url = advisory::vulnerability_url(&id)?;
    let response = client.get(url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = read_response_body(
        response,
        OSV_MAX_DETAIL_RESPONSE_BYTES,
        "512 KB advisory",
    )
    .await
    .ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    Some(advisory::parse_vulnerability(&id, &value))
}

const REGISTRY_TIMEOUT_SECONDS: u64 = 10;
const REGISTRY_BUDGET_SECONDS: u64 = 30;
const REGISTRY_MAX_RESPONSE_BYTES: usize = 4 * 1_048_576;
const REGISTRY_CONCURRENCY: usize = 4;

#[tauri::command]
async fn check_dependency_updates(
    state: State<'_, DesktopState>,
    workspace_id: String,
) -> Result<OutdatedReport, String> {
    let id = WorkspaceId::from_string(workspace_id);
    let inventory = state
        .core
        .dependencies(&id)
        .await
        .map_err(|error| error.to_string())?;
    let prepared = outdated::prepare_queries(&inventory.locked);
    if prepared.targets.is_empty() {
        return Ok(OutdatedReport {
            checked_at: now(),
            checked_packages: 0,
            skipped_packages: prepared.skipped,
            truncated: prepared.truncated,
            packages: Vec::new(),
            failures: Vec::new(),
        });
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(REGISTRY_TIMEOUT_SECONDS))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(format!(
            "Developaa/{} (mwactac@gmail.com)",
            env!("CARGO_PKG_VERSION")
        ))
        .build()
        .map_err(|error| format!("Could not prepare the registry request: {error}"))?;
    let fetched = fetch_latest_versions(&client, &prepared.targets).await;

    Ok(OutdatedReport {
        checked_at: now(),
        checked_packages: fetched.attempted,
        skipped_packages: prepared.skipped,
        truncated: prepared.truncated || fetched.budget_exceeded,
        packages: fetched.packages,
        failures: fetched.failures,
    })
}

struct LatestFetch {
    packages: Vec<OutdatedPackage>,
    failures: Vec<OutdatedFailure>,
    attempted: usize,
    budget_exceeded: bool,
}

async fn fetch_latest_versions(
    client: &reqwest::Client,
    targets: &[outdated::OutdatedTarget],
) -> LatestFetch {
    let mut fetched = LatestFetch {
        packages: Vec::new(),
        failures: Vec::new(),
        attempted: 0,
        budget_exceeded: false,
    };
    let mut completed = vec![false; targets.len()];
    let mut responses = stream::iter(
        targets
            .iter()
            .cloned()
            .enumerate()
            .map(|(index, target)| async move {
                (index, fetch_latest_version(client, target).await)
            }),
    )
    .buffer_unordered(REGISTRY_CONCURRENCY);
    let deadline = Instant::now() + std::time::Duration::from_secs(REGISTRY_BUDGET_SECONDS);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            fetched.budget_exceeded = true;
            break;
        }
        match tokio::time::timeout(remaining, responses.next()).await {
            Ok(Some((index, Ok(package)))) => {
                completed[index] = true;
                fetched.attempted += 1;
                fetched.packages.push(package);
            }
            Ok(Some((index, Err(failure)))) => {
                completed[index] = true;
                fetched.attempted += 1;
                fetched.failures.push(failure);
            }
            Ok(None) => break,
            Err(_) => {
                fetched.budget_exceeded = true;
                break;
            }
        }
    }
    if fetched.budget_exceeded {
        for (index, target) in targets.iter().enumerate() {
            if !completed[index] {
                fetched.failures.push(outdated::budget_failure(target));
            }
        }
    }
    outdated::sort_packages(&mut fetched.packages);
    outdated::sort_failures(&mut fetched.failures);
    fetched
}

async fn fetch_latest_version(
    client: &reqwest::Client,
    target: outdated::OutdatedTarget,
) -> Result<OutdatedPackage, OutdatedFailure> {
    let Some(url) = outdated::latest_url(&target) else {
        return Err(outdated::lookup_failure(&target));
    };
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|_| outdated::lookup_failure(&target))?;
    if !response.status().is_success() {
        return Err(outdated::lookup_failure(&target));
    }
    let bytes = read_response_body(
        response,
        REGISTRY_MAX_RESPONSE_BYTES,
        "4 MB registry",
    )
    .await
    .map_err(|_| outdated::lookup_failure(&target))?;
    let value: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| outdated::lookup_failure(&target))?;
    let latest = outdated::parse_latest(&target, &value)
        .map_err(|_| outdated::lookup_failure(&target))?;
    Ok(outdated::build_package(&target, latest))
}

fn managed_service_snapshot(
    services: &Arc<Mutex<HashMap<u32, ManagedService>>>,
) -> Vec<ManagedServiceInfo> {
    let Ok(services) = services.lock() else {
        return Vec::new();
    };
    let mut infos: Vec<ManagedServiceInfo> = services
        .iter()
        .map(|(pid, service)| ManagedServiceInfo {
            pid: *pid,
            workspace_id: service.workspace_id.clone(),
            script: service.script.clone(),
            started_at: service.started_at.clone(),
            state: service.state,
        })
        .collect();
    infos.sort_by_key(|info| info.pid);
    infos
}

fn find_managed_owner<'a>(
    pid: u32,
    managed: &'a HashMap<u32, (String, String)>,
    parents: &HashMap<u32, u32>,
) -> Option<&'a (String, String)> {
    let mut current = pid;
    let mut visited = BTreeSet::new();
    while visited.insert(current) && visited.len() <= 64 {
        if let Some(owner) = managed.get(&current) {
            return Some(owner);
        }
        match parents.get(&current) {
            Some(parent) if *parent != 0 && *parent != current => current = *parent,
            _ => return None,
        }
    }
    None
}

fn annotate_managed_ports(
    ports: &mut [ListeningPort],
    managed: &HashMap<u32, (String, String)>,
    parents: &HashMap<u32, u32>,
) {
    for port in ports {
        if let Some(pid) = port.pid {
            if let Some((workspace_id, script)) = find_managed_owner(pid, managed, parents) {
                port.workspace_id = Some(workspace_id.clone());
                port.script = Some(script.clone());
            }
        }
    }
}

async fn collect_annotated_ports(state: &DesktopState) -> Result<Vec<ListeningPort>, String> {
    let managed: HashMap<u32, (String, String)> = {
        let services = state
            .services
            .lock()
            .map_err(|_| "Service manager is unavailable.".to_string())?;
        services
            .iter()
            .map(|(pid, service)| {
                (
                    *pid,
                    (service.workspace_id.clone(), service.script.clone()),
                )
            })
            .collect()
    };

    tokio::task::spawn_blocking(move || {
        let mut ports = collect_listening_ports()?;
        if !managed.is_empty() {
            let parents = collect_process_parents();
            annotate_managed_ports(&mut ports, &managed, &parents);
        }
        Ok::<Vec<ListeningPort>, String>(ports)
    })
    .await
    .map_err(|error| format!("Port inspection task failed: {error}"))?
}

#[tauri::command]
async fn list_listening_ports(
    state: State<'_, DesktopState>,
) -> Result<Vec<ListeningPort>, String> {
    collect_annotated_ports(&state).await
}

/// Build a bounded, local-only metadata search index on explicit request.
/// It reads in-memory metadata and diagnostics, supported root manifests and
/// lockfiles, and the local TCP listener table. No source files are indexed,
/// nothing is persisted by this command, and no network is contacted.
#[tauri::command]
async fn build_workspace_index(
    state: State<'_, DesktopState>,
) -> Result<search::WorkspaceIndex, String> {
    let ports = collect_annotated_ports(&state).await;
    Ok(search::build_workspace_index(&state.core, ports).await)
}

#[tauri::command]
async fn list_containers(
    state: State<'_, DesktopState>,
) -> Result<Vec<containers::ContainerInfo>, String> {
    let dashboard = state.core.dashboard().await;
    let roots: Vec<(String, PathBuf)> = dashboard
        .projects
        .into_iter()
        .map(|project| (project.id.to_string(), PathBuf::from(project.root_path)))
        .collect();
    tokio::task::spawn_blocking(move || containers::inspect_containers(&roots))
        .await
        .map_err(|error| format!("Container inspection task failed: {error}"))?
}

#[tauri::command]
async fn probe_service_http(url: String) -> Result<health_probe::HttpHealthResult, String> {
    health_probe::probe_http_health(&url).await
}

#[tauri::command]
async fn control_container(
    action: String,
    container_id: String,
) -> Result<containers::ContainerActionResult, String> {
    tokio::task::spawn_blocking(move || containers::run_container_action(&action, &container_id))
        .await
        .map_err(|error| format!("Container action task failed: {error}"))?
}

#[tauri::command]
async fn get_project(
    state: State<'_, DesktopState>,
    workspace_id: String,
) -> Result<ProjectSnapshot, String> {
    let id = WorkspaceId::from_string(workspace_id);
    state
        .core
        .snapshot(&id)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn inspect_environment(
    state: State<'_, DesktopState>,
    workspace_id: String,
) -> Result<EnvironmentSnapshot, String> {
    let id = WorkspaceId::from_string(workspace_id);
    let snapshot = state.core.snapshot(&id).await.map_err(|error| error.to_string())?;
    let root = PathBuf::from(&snapshot.project.root_path);
    tokio::task::spawn_blocking(move || environment::inspect_project(&root))
        .await
        .map_err(|error| format!("Environment inspection task failed: {error}"))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ApiSendResult {
    response: Option<HttpResponse>,
    error: Option<String>,
    state: ApiWorkspaceState,
}

async fn execute_http_request(
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<String>,
) -> Result<HttpResponse, String> {
    let parsed = reqwest::Url::parse(&url).map_err(|error| format!("Invalid URL: {error}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only HTTP and HTTPS URLs are supported.".into());
    }
    let method = reqwest::Method::from_bytes(method.as_bytes()).map_err(|_| "Unsupported HTTP method.".to_string())?;
    if !matches!(method.as_str(), "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD") {
        return Err("Supported methods are GET, POST, PUT, PATCH, DELETE, and HEAD.".into());
    }
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(60)).build().map_err(|error| error.to_string())?;
    let mut request = client.request(method, parsed);
    for (name, value) in headers {
        let name = reqwest::header::HeaderName::from_bytes(name.trim().as_bytes()).map_err(|error| format!("Invalid header name: {error}"))?;
        let value = reqwest::header::HeaderValue::from_str(value.trim()).map_err(|error| format!("Invalid header value: {error}"))?;
        request = request.header(name, value);
    }
    if let Some(body) = body {
        if body.len() > 1_048_576 { return Err("Request body exceeds the 1 MB limit.".into()); }
        request = request.body(body);
    }
    let started = Instant::now();
    let response = request.send().await.map_err(|error| error.to_string())?;
    let status = response.status();
    let response_headers = response.headers().iter().map(|(name, value)| (name.to_string(), value.to_str().unwrap_or("[binary]").to_string())).collect();
    const MAX_RESPONSE_BYTES: usize = 5 * 1_048_576;
    let bytes = read_response_body(response, MAX_RESPONSE_BYTES, "5 MB display").await?;
    Ok(HttpResponse { status: status.as_u16(), status_text: status.canonical_reason().unwrap_or("").to_string(), duration_ms: started.elapsed().as_millis(), headers: response_headers, body: String::from_utf8_lossy(&bytes).into_owned() })
}

async fn read_response_body(
    response: reqwest::Response,
    limit: usize,
    limit_label: &str,
) -> Result<Vec<u8>, String> {
    if response.content_length().is_some_and(|length| length > limit as u64) {
        return Err(format!("Response body exceeds the {limit_label} limit."));
    }
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| error.to_string())?;
        if bytes.len() + chunk.len() > limit {
            return Err(format!("Response body exceeds the {limit_label} limit."));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn history_label(value: Option<String>) -> Option<String> {
    let value = value?;
    let cleaned: String = value
        .chars()
        .map(|character| if character.is_control() { ' ' } else { character })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.chars().take(MAX_NAME_CHARS).collect())
    }
}

async fn send_api_request_inner(
    core: &Core,
    secrets: &Arc<dyn api::SecretStore>,
    workspace_id: WorkspaceId,
    environment_id: Option<String>,
    request: ApiRequestSpec,
    request_name: Option<String>,
) -> Result<ApiSendResult, String> {
    let workspace = core
        .api_state(&workspace_id)
        .await
        .map_err(|error| error.to_string())?;
    let prepared = api::prepare_request(
        &workspace_id,
        &workspace,
        environment_id.as_deref(),
        &request,
        secrets,
    )
    .await?;
    let method = prepared.request.method.clone();
    let history_url = api::history_url(&prepared.request.url, &prepared.secret_values);
    let request_name = history_label(request_name);
    let environment_name = prepared.environment_name;
    let recorded_at = now();
    let outcome = execute_http_request(
        prepared.request.method,
        prepared.request.url,
        prepared
            .request
            .headers
            .into_iter()
            .map(|header| (header.name, header.value))
            .collect(),
        prepared.request.body,
    )
    .await;

    let (entry, response, error) = match outcome {
        Ok(response) => {
            let entry = ApiHistoryEntry {
                id: format!("hist_{}", uuid::Uuid::new_v4().simple()),
                method,
                url: history_url,
                request_name,
                environment_name,
                status: Some(response.status),
                status_text: Some(response.status_text.clone()),
                duration_ms: Some(u64::try_from(response.duration_ms).unwrap_or(u64::MAX)),
                error: None,
                recorded_at,
            };
            (entry, Some(response), None)
        }
        Err(error) => {
            let redacted = api::history_error(&error, &prepared.secret_values);
            let entry = ApiHistoryEntry {
                id: format!("hist_{}", uuid::Uuid::new_v4().simple()),
                method,
                url: history_url,
                request_name,
                environment_name,
                status: None,
                status_text: None,
                duration_ms: None,
                error: Some(redacted.clone()),
                recorded_at,
            };
            (entry, None, Some(redacted))
        }
    };
    let state = core
        .record_api_history(&workspace_id, entry)
        .await
        .map_err(|history_error| {
            format!("The request was attempted, but its history could not be saved: {history_error}")
        })?;
    Ok(ApiSendResult {
        response,
        error,
        state,
    })
}

#[tauri::command]
async fn send_api_request(
    state: State<'_, DesktopState>,
    workspace_id: String,
    environment_id: Option<String>,
    request: ApiRequestSpec,
    request_name: Option<String>,
) -> Result<ApiSendResult, String> {
    let _guard = state.api_ops.lock().await;
    send_api_request_inner(
        &state.core,
        &state.api_secrets,
        WorkspaceId::from_string(workspace_id),
        environment_id,
        request,
        request_name,
    )
    .await
}

#[tauri::command]
async fn get_api_workspace(
    state: State<'_, DesktopState>,
    workspace_id: String,
) -> Result<ApiWorkspaceState, String> {
    let id = WorkspaceId::from_string(workspace_id);
    state
        .core
        .api_state(&id)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn save_api_workspace(
    state: State<'_, DesktopState>,
    workspace_id: String,
    collections: Vec<ApiCollection>,
    environments: Vec<ApiEnvironment>,
) -> Result<ApiWorkspaceState, String> {
    let _guard = state.api_ops.lock().await;
    let id = WorkspaceId::from_string(workspace_id);
    api::save_workspace(
        &state.core,
        &state.api_secrets,
        &id,
        collections,
        environments,
    )
    .await
}

#[tauri::command]
async fn set_api_secret(
    state: State<'_, DesktopState>,
    workspace_id: String,
    environment_id: String,
    name: String,
    value: String,
) -> Result<(), String> {
    let _guard = state.api_ops.lock().await;
    let id = WorkspaceId::from_string(workspace_id);
    api::set_environment_secret(
        &state.core,
        &state.api_secrets,
        &id,
        &environment_id,
        &name,
        &value,
    )
    .await
}

#[tauri::command]
async fn clear_api_secret(
    state: State<'_, DesktopState>,
    workspace_id: String,
    environment_id: String,
    name: String,
) -> Result<(), String> {
    let _guard = state.api_ops.lock().await;
    let id = WorkspaceId::from_string(workspace_id);
    api::clear_environment_secret(
        &state.core,
        &state.api_secrets,
        &id,
        &environment_id,
        &name,
    )
    .await
}

#[tauri::command]
async fn get_api_secret_status(
    state: State<'_, DesktopState>,
    workspace_id: String,
) -> Result<Vec<api::ApiSecretStatus>, String> {
    let id = WorkspaceId::from_string(workspace_id);
    api::secret_statuses(&state.core, &state.api_secrets, &id).await
}

#[tauri::command]
async fn clear_api_history(
    state: State<'_, DesktopState>,
    workspace_id: String,
) -> Result<ApiWorkspaceState, String> {
    let _guard = state.api_ops.lock().await;
    let id = WorkspaceId::from_string(workspace_id);
    state
        .core
        .clear_api_history(&id)
        .await
        .map_err(|error| error.to_string())
}

fn read_bounded_api_import(path: &Path) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path)
        .map_err(|_| "Could not open the selected API import file.".to_string())?;
    let metadata = file
        .metadata()
        .map_err(|_| "Could not inspect the selected API import file.".to_string())?;
    if !metadata.is_file() {
        return Err("Select an API import file.".to_string());
    }
    if metadata.len() > MAX_API_DOCUMENT_BYTES as u64 {
        return Err("API import exceeds the 32 MB limit.".to_string());
    }
    let mut bytes = Vec::new();
    file.take((MAX_API_DOCUMENT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not read the API import file.".to_string())?;
    if bytes.len() > MAX_API_DOCUMENT_BYTES {
        return Err("API import exceeds the 32 MB limit.".to_string());
    }
    Ok(bytes)
}

#[tauri::command]
async fn import_api_workspace(
    state: State<'_, DesktopState>,
    workspace_id: String,
    path: String,
) -> Result<api::ApiImportResult, String> {
    let _guard = state.api_ops.lock().await;
    let id = WorkspaceId::from_string(workspace_id);
    state
        .core
        .api_state(&id)
        .await
        .map_err(|error| error.to_string())?;
    let bytes = read_bounded_api_import(Path::new(&path))?;
    let document = developaa_api::parse_import(&bytes)?;
    let (workspace, summary) = state
        .core
        .import_api_workspace(&id, &document)
        .await
        .map_err(|error| error.to_string())?;
    Ok(api::ApiImportResult {
        state: workspace,
        collections: summary.collections,
        environments: summary.environments,
    })
}

#[tauri::command]
async fn export_api_workspace(
    state: State<'_, DesktopState>,
    workspace_id: String,
    destination: String,
) -> Result<api::ApiExportSummary, String> {
    let _guard = state.api_ops.lock().await;
    let id = WorkspaceId::from_string(workspace_id);
    let workspace = state
        .core
        .api_state(&id)
        .await
        .map_err(|error| error.to_string())?;
    let content = developaa_api::export_document(&workspace, &now())?;
    let target = validate_new_export_destination(
        state.core.data_dir(),
        Path::new(&destination),
        "application data",
    )?;
    write_new_export(&target, content.as_bytes(), "API")?;
    Ok(api::ApiExportSummary {
        collections: workspace.collections.len(),
        environments: workspace.environments.len(),
    })
}

fn ensure_script_not_running(
    services: &HashMap<u32, ManagedService>,
    workspace_id: &str,
    script: &str,
) -> Result<(), String> {
    if let Some((pid, service)) = services
        .iter()
        .find(|(_, service)| service.workspace_id == workspace_id && service.script == script)
    {
        let state = match service.state {
            ManagedServiceState::Running => "running",
            ManagedServiceState::Orphaned => "orphaned",
        };
        return Err(format!(
            "Script \"{script}\" already has a managed process (PID {pid}, {state}). Stop it or dismiss its orphaned record before starting another."
        ));
    }
    Ok(())
}

fn task_command(root: &Path, task: &EnvironmentTask) -> Result<Command, String> {
    let spec = service_runner::task_command_spec(task, cfg!(windows))?;
    let mut command = Command::new(&spec.program);
    command.args(&spec.args);
    command
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_managed_process_tree(&mut command);
    Ok(command)
}

/// Resolve a task id against the project's freshly discovered manifest catalog
/// and return the canonical root, validated task, and fixed-argument command.
async fn resolve_task_command(
    state: &DesktopState,
    workspace_id: &str,
    task_id: &str,
) -> Result<(EnvironmentTask, Command), String> {
    let id = WorkspaceId::from_string(workspace_id.to_owned());
    let snapshot = state
        .core
        .snapshot(&id)
        .await
        .map_err(|error| error.to_string())?;
    let root = Path::new(&snapshot.project.root_path)
        .canonicalize()
        .map_err(|error| error.to_string())?;
    let task = service_runner::resolve_task(&root, task_id)?;
    let command = task_command(&root, &task)?;
    Ok((task, command))
}

fn emit_service_exited(app: &tauri::AppHandle, exit: ManagedServiceExit) {
    let ManagedServiceExit {
        pid,
        workspace_id,
        script,
        started_at,
        finished_at,
        success,
        code,
        signal,
    } = exit;
    let _ = app.emit("developaa://service", serde_json::json!({
        "type": "exited",
        "pid": pid,
        "workspaceId": workspace_id,
        "script": script,
        "startedAt": started_at,
        "finishedAt": finished_at,
        "success": success,
        "code": code,
        "signal": signal
    }));
}

fn emit_service_started(
    app: &tauri::AppHandle,
    pid: u32,
    workspace_id: &str,
    script: &str,
    started_at: &str,
) {
    let _ = app.emit("developaa://service", serde_json::json!({
        "type": "started",
        "pid": pid,
        "workspaceId": workspace_id,
        "script": script,
        "startedAt": started_at
    }));
}

#[tauri::command]
async fn start_project_script(
    app: tauri::AppHandle,
    state: State<'_, DesktopState>,
    workspace_id: String,
    script: String,
) -> Result<u32, String> {
    let (task, mut command) = resolve_task_command(&state, &workspace_id, &script).await?;
    let script = task.id;
    let mut services = state
        .services
        .lock()
        .map_err(|_| "Service manager is unavailable.".to_string())?;
    let (_, finished) = reap_finished_services(&mut services);
    for exit in finished {
        emit_service_exited(&app, exit);
    }
    ensure_script_not_running(&services, &workspace_id, &script)?;
    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not start task \"{script}\": {error}"))?;
    let pid = child.id();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let started_at = now();
    emit_service_started(&app, pid, &workspace_id, &script, &started_at);
    let service_logs = state.service_logs.clone();
    if let Some(stream) = stdout {
        spawn_service_reader(
            stream,
            app.clone(),
            pid,
            "stdout",
            workspace_id.clone(),
            script.clone(),
            service_logs.clone(),
        );
    }
    if let Some(stream) = stderr {
        spawn_service_reader(
            stream,
            app.clone(),
            pid,
            "stderr",
            workspace_id.clone(),
            script.clone(),
            service_logs,
        );
    }
    services.insert(pid, ManagedService {
        child,
        workspace_id,
        script,
        started_at,
        state: ManagedServiceState::Running,
    });
    Ok(pid)
}

fn restart_target(
    services: &HashMap<u32, ManagedService>,
    pid: u32,
) -> Result<(String, String), String> {
    let service = services
        .get(&pid)
        .ok_or_else(|| "This process is no longer managed by Developaa.".to_string())?;
    if service.state == ManagedServiceState::Orphaned {
        return Err(format!(
            "PID {pid} is orphaned; stop or dismiss it before restarting."
        ));
    }
    Ok((service.workspace_id.clone(), service.script.clone()))
}

fn prepare_managed_service_restart<F, G>(
    services: &mut HashMap<u32, ManagedService>,
    pid: u32,
    terminate: F,
    spawn: G,
) -> Result<ManagedService, String>
where
    F: FnOnce(&mut ManagedService) -> Result<(), String>,
    G: FnOnce() -> Result<Child, String>,
{
    let (workspace_id, script) = restart_target(services, pid)?;
    if services.iter().any(|(other_pid, service)| {
        *other_pid != pid && service.workspace_id == workspace_id && service.script == script
    }) {
        return Err(format!(
            "Script \"{script}\" already has another managed process. Stop it before restarting."
        ));
    }
    stop_managed_service_with(services, pid, terminate)?;
    let child = spawn().map_err(|error| {
        format!("Stopped PID {pid}, but could not start \"{script}\" again: {error}")
    })?;
    Ok(ManagedService {
        child,
        workspace_id,
        script,
        started_at: now(),
        state: ManagedServiceState::Running,
    })
}

#[tauri::command]
async fn restart_project_script(
    app: tauri::AppHandle,
    state: State<'_, DesktopState>,
    pid: u32,
) -> Result<u32, String> {
    let (workspace_id, script) = {
        let services = state
            .services
            .lock()
            .map_err(|_| "Service manager is unavailable.".to_string())?;
        restart_target(&services, pid)?
    };
    let (task, mut command) = resolve_task_command(&state, &workspace_id, &script).await?;
    let script = task.id;
    let mut services = state
        .services
        .lock()
        .map_err(|_| "Service manager is unavailable.".to_string())?;
    let current = restart_target(&services, pid)?;
    if current.0 != workspace_id || current.1 != script {
        return Err("The managed process changed before it could be restarted.".into());
    }
    let mut service = prepare_managed_service_restart(&mut services, pid, terminate_service, || {
        command
            .spawn()
            .map_err(|error| format!("Could not start task \"{script}\": {error}"))
    })?;
    let new_pid = service.child.id();
    let stdout = service.child.stdout.take();
    let stderr = service.child.stderr.take();
    let workspace_id = service.workspace_id.clone();
    let script = service.script.clone();
    let started_at = service.started_at.clone();
    services.insert(new_pid, service);
    emit_service_started(&app, new_pid, &workspace_id, &script, &started_at);
    let service_logs = state.service_logs.clone();
    if let Some(stream) = stdout {
        spawn_service_reader(
            stream,
            app.clone(),
            new_pid,
            "stdout",
            workspace_id.clone(),
            script.clone(),
            service_logs.clone(),
        );
    }
    if let Some(stream) = stderr {
        spawn_service_reader(
            stream,
            app.clone(),
            new_pid,
            "stderr",
            workspace_id,
            script,
            service_logs,
        );
    }
    Ok(new_pid)
}

fn read_service_lines<R: Read>(mut reader: R, mut on_line: impl FnMut(String)) {
    fn emit_line(
        buffer: &mut Vec<u8>,
        truncated: &mut bool,
        on_line: &mut impl FnMut(String),
    ) {
        if buffer.last() == Some(&b'\r') {
            buffer.pop();
        }
        let mut line = String::from_utf8_lossy(buffer).into_owned();
        if *truncated {
            line.push_str("… [truncated]");
        }
        on_line(line);
        buffer.clear();
        *truncated = false;
    }

    let mut buffer = Vec::with_capacity(256);
    let mut chunk = [0u8; 4096];
    let mut truncated = false;
    let mut pending_line = false;
    loop {
        let count = match reader.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(count) => count,
        };
        for &byte in &chunk[..count] {
            if byte == b'\n' {
                emit_line(&mut buffer, &mut truncated, &mut on_line);
                pending_line = false;
                continue;
            }
            pending_line = true;
            if buffer.len() < MAX_SERVICE_OUTPUT_LINE_BYTES {
                buffer.push(byte);
            } else {
                truncated = true;
            }
        }
    }
    if pending_line {
        emit_line(&mut buffer, &mut truncated, &mut on_line);
    }
}

fn spawn_service_reader<R: Read + Send + 'static>(
    stream: R,
    app: tauri::AppHandle,
    pid: u32,
    label: &'static str,
    workspace_id: String,
    script: String,
    service_logs: Arc<ServiceLogStore>,
) {
    std::thread::spawn(move || {
        read_service_lines(stream, |line| {
            if let Err(error) = service_logs.record(&workspace_id, pid, &script, label, &line) {
                tracing::warn!(pid, %error, "could not persist managed service output");
            }
            let _ = app.emit("developaa://service", serde_json::json!({
                "type": "output",
                "pid": pid,
                "workspaceId": workspace_id.as_str(),
                "script": script.as_str(),
                "stream": label,
                "line": line
            }));
        });
    });
}

fn configure_managed_process_tree(_command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        _command.process_group(0);
    }
}

#[tauri::command]
async fn stop_project_script(state: State<'_, DesktopState>, pid: u32) -> Result<(), String> {
    let mut services = state.services.lock().map_err(|_| "Service manager is unavailable.".to_string())?;
    stop_managed_service_with(&mut services, pid, terminate_service)
}

#[tauri::command]
async fn dismiss_orphaned_service(state: State<'_, DesktopState>, pid: u32) -> Result<(), String> {
    let mut services = state.services.lock().map_err(|_| "Service manager is unavailable.".to_string())?;
    forget_orphaned_service(&mut services, pid)
}

/// Stop every managed process belonging to one workspace (used by project
/// removal). Other workspaces are left untouched. If any process cannot be
/// stopped it is marked orphaned and the first error is returned after
/// attempting the remaining processes.
fn stop_workspace_services_with<F>(
    services: &mut HashMap<u32, ManagedService>,
    workspace_id: &str,
    mut terminate: F,
) -> Result<(), String>
where
    F: FnMut(&mut ManagedService) -> Result<(), String>,
{
    let pids: Vec<u32> = services
        .iter()
        .filter(|(_, service)| service.workspace_id == workspace_id)
        .map(|(pid, _)| *pid)
        .collect();
    let mut first_error = None;
    for pid in pids {
        if let Err(error) =
            stop_managed_service_with(services, pid, |service| terminate(service))
        {
            if first_error.is_none() {
                first_error = Some(error);
            }
        }
    }
    match first_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn stop_managed_service_with<F>(
    services: &mut HashMap<u32, ManagedService>,
    pid: u32,
    terminate: F,
) -> Result<(), String>
where
    F: FnOnce(&mut ManagedService) -> Result<(), String>,
{
    let result = {
        let service = services
            .get_mut(&pid)
            .ok_or_else(|| "This process is no longer managed by Developaa.".to_string())?;
        terminate(service)
    };
    match result {
        Ok(()) => {
            services.remove(&pid);
            Ok(())
        }
        Err(error) => {
            if let Some(service) = services.get_mut(&pid) {
                service.state = ManagedServiceState::Orphaned;
            }
            Err(format!(
                "Could not stop managed service PID {pid}; it remains listed as orphaned. {error}"
            ))
        }
    }
}

fn forget_orphaned_service(
    services: &mut HashMap<u32, ManagedService>,
    pid: u32,
) -> Result<(), String> {
    let service = services
        .get_mut(&pid)
        .ok_or_else(|| "This process is no longer managed by Developaa.".to_string())?;
    if service.state != ManagedServiceState::Orphaned {
        return Err("Only orphaned service records can be dismissed.".into());
    }
    match service.child.try_wait() {
        Ok(Some(_)) => {
            services.remove(&pid);
            Ok(())
        }
        Ok(None) => Err(format!(
            "PID {pid} is still running. Retry stopping it before dismissing its record."
        )),
        Err(error) => Err(format!("Could not verify PID {pid} before dismissal: {error}")),
    }
}

fn terminate_service(service: &mut ManagedService) -> Result<(), String> {
    let pid = service.child.id();
    match service.child.try_wait() {
        Ok(Some(_)) if service.state == ManagedServiceState::Running => return Ok(()),
        Ok(Some(_)) => {}
        Ok(None) => {}
        Err(error) => return Err(format!("Could not inspect the process: {error}")),
    }

    #[cfg(windows)]
    {
        let output = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .output()
            .map_err(|error| format!("Could not run taskkill: {error}"))?;
        if !output.status.success() {
            return Err(format!(
                "Windows could not confirm process-tree termination (taskkill exit code {}).",
                output
                    .status
                    .code()
                    .map_or_else(|| "unknown".to_string(), |code| code.to_string())
            ));
        }
    }

    #[cfg(unix)]
    {
        let process_group = i32::try_from(pid)
            .map_err(|_| format!("Process ID {pid} cannot be represented as a process group."))?;
        let result = unsafe { libc::kill(-process_group, libc::SIGKILL) };
        if result != 0 {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() != Some(libc::ESRCH) {
                return Err(format!("Could not terminate the process group: {error}"));
            }
        }
    }

    #[cfg(not(any(windows, unix)))]
    service
        .child
        .kill()
        .map_err(|error| format!("Could not terminate the process: {error}"))?;

    service
        .child
        .wait()
        .map_err(|error| format!("Could not reap the terminated process: {error}"))?;
    Ok(())
}

fn service_exit_details(status: std::process::ExitStatus) -> (bool, Option<i32>, Option<i32>) {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        (status.success(), status.code(), status.signal())
    }
    #[cfg(not(unix))]
    {
        (status.success(), status.code(), None)
    }
}

fn reap_finished_services(
    services: &mut HashMap<u32, ManagedService>,
) -> (Vec<ManagedServiceInfo>, Vec<ManagedServiceExit>) {
    let mut active = Vec::new();
    let mut finished = Vec::new();
    for (pid, service) in services.iter_mut() {
        if service.state == ManagedServiceState::Orphaned {
            active.push(ManagedServiceInfo {
                pid: *pid,
                workspace_id: service.workspace_id.clone(),
                script: service.script.clone(),
                started_at: service.started_at.clone(),
                state: service.state,
            });
            continue;
        }
        match service.child.try_wait() {
            Ok(Some(status)) => {
                let (success, code, signal) = service_exit_details(status);
                finished.push(ManagedServiceExit {
                    pid: *pid,
                    workspace_id: service.workspace_id.clone(),
                    script: service.script.clone(),
                    started_at: service.started_at.clone(),
                    finished_at: now(),
                    success,
                    code,
                    signal,
                });
            }
            Ok(None) => active.push(ManagedServiceInfo {
                pid: *pid,
                workspace_id: service.workspace_id.clone(),
                script: service.script.clone(),
                started_at: service.started_at.clone(),
                state: service.state,
            }),
            Err(error) => {
                tracing::warn!(pid, %error, "unable to inspect managed process; marking it orphaned");
                service.state = ManagedServiceState::Orphaned;
                active.push(ManagedServiceInfo {
                    pid: *pid,
                    workspace_id: service.workspace_id.clone(),
                    script: service.script.clone(),
                    started_at: service.started_at.clone(),
                    state: service.state,
                });
            }
        }
    }
    for exit in &finished {
        services.remove(&exit.pid);
    }
    (active, finished)
}

fn stop_services_for_shutdown_with<F>(
    services: &mut HashMap<u32, ManagedService>,
    mut terminate: F,
) -> Vec<(u32, String)>
where
    F: FnMut(&mut ManagedService) -> Result<(), String>,
{
    let mut stopped = Vec::new();
    let mut orphaned = Vec::new();
    for (pid, service) in services.iter_mut() {
        match terminate(service) {
            Ok(()) => stopped.push(*pid),
            Err(error) => {
                service.state = ManagedServiceState::Orphaned;
                orphaned.push((*pid, error));
            }
        }
    }
    for pid in stopped {
        services.remove(&pid);
    }
    orphaned
}

fn stop_services_for_shutdown(services: &mut HashMap<u32, ManagedService>) {
    for (pid, error) in stop_services_for_shutdown_with(services, terminate_service) {
        tracing::error!(
            pid,
            %error,
            "managed process tree may remain running after Developaa shutdown"
        );
    }
}

#[tauri::command]
async fn list_managed_services(
    app: tauri::AppHandle,
    state: State<'_, DesktopState>,
) -> Result<Vec<ManagedServiceInfo>, String> {
    let (active, finished) = {
        let mut services = state
            .services
            .lock()
            .map_err(|_| "Service manager is unavailable.".to_string())?;
        reap_finished_services(&mut services)
    };
    for exit in finished {
        emit_service_exited(&app, exit);
    }
    Ok(active)
}

#[tauri::command]
fn get_service_log_settings(state: State<'_, DesktopState>) -> ServiceLogSettings {
    state.service_logs.settings()
}

#[tauri::command]
fn set_service_log_persistence(
    state: State<'_, DesktopState>,
    enabled: bool,
) -> Result<ServiceLogSettings, String> {
    state.service_logs.set_enabled(enabled)
}

#[tauri::command]
fn list_persisted_service_logs(
    state: State<'_, DesktopState>,
    workspace_id: Option<String>,
) -> Result<Vec<PersistedServiceLogLine>, String> {
    match workspace_id {
        Some(workspace_id) => state.service_logs.read_workspace(&workspace_id),
        None => state.service_logs.read_all(),
    }
}

#[tauri::command]
fn clear_persisted_service_logs(
    state: State<'_, DesktopState>,
    workspace_id: Option<String>,
) -> Result<(), String> {
    match workspace_id {
        Some(workspace_id) => state.service_logs.clear_workspace(&workspace_id),
        None => state.service_logs.clear_all(),
    }
}

const MAX_LOG_SOURCE_BYTES: u64 = 50 * 1_048_576;
const MAX_LOG_EXPORT_BYTES: usize = 256 * 1_024;
const MAX_LOG_LINE_BYTES: usize = 8 * 1_024;

fn sanitize_log_tail(source: &str) -> (String, usize, usize, usize) {
    let total_lines = source.lines().count();
    let mut lines = Vec::new();
    let mut byte_count: usize = 0;
    let mut redacted_values = 0;
    for line in source.lines().rev() {
        if line.len() > MAX_LOG_LINE_BYTES {
            continue;
        }
        let (sanitized, redacted) = log_redaction::redact_credential_patterns(line);
        if sanitized.len() > MAX_LOG_LINE_BYTES {
            continue;
        }
        let line_bytes = sanitized.len().saturating_add(1);
        if byte_count.saturating_add(line_bytes) > MAX_LOG_EXPORT_BYTES {
            break;
        }
        redacted_values += redacted;
        byte_count += line_bytes;
        lines.push(sanitized);
    }

    let included_lines = lines.len();
    let omitted_lines = total_lines.saturating_sub(included_lines);
    lines.reverse();
    let mut content = lines.join("\n");
    if !content.is_empty() {
        content.push('\n');
    }
    if omitted_lines > 0 {
        let marker = format!("[{omitted_lines} earlier or oversized log lines omitted]\n");
        if content.len().saturating_add(marker.len()) <= MAX_LOG_EXPORT_BYTES {
            content.insert_str(0, &marker);
        }
    }
    (content, redacted_values, included_lines, omitted_lines)
}

fn prepare_log_export(log_directory: &Path) -> Result<(String, LogExportPreview), String> {
    let mut files = std::fs::read_dir(log_directory)
        .map_err(|error| format!("No Developaa logs are available: {error}"))?
        .filter_map(std::result::Result::ok)
        .filter(|entry| {
            entry.file_name().to_string_lossy().starts_with("developaa.log")
                && entry.file_type().is_ok_and(|kind| kind.is_file())
        })
        .collect::<Vec<_>>();
    files.sort_by_key(|entry| {
        entry.metadata().and_then(|metadata| metadata.modified()).unwrap_or(std::time::SystemTime::UNIX_EPOCH)
    });
    let source = files.last().ok_or_else(|| "No Developaa log file was found.".to_string())?;
    let metadata = source.metadata().map_err(|error| error.to_string())?;
    if metadata.len() > MAX_LOG_SOURCE_BYTES {
        return Err("The latest log file exceeds the 50 MB preview limit.".into());
    }
    let raw = std::fs::read(source.path()).map_err(|error| error.to_string())?;
    let raw = String::from_utf8_lossy(&raw);
    let (content, redacted_values, included_lines, omitted_lines) = sanitize_log_tail(&raw);
    let modified_at_unix_seconds = metadata.modified().ok()
        .and_then(|value| value.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_secs());
    let snapshot_id = uuid::Uuid::new_v4().to_string();
    let preview = LogExportPreview {
        snapshot_id,
        file_name: source.file_name().to_string_lossy().into_owned(),
        source_size_bytes: metadata.len(),
        included_size_bytes: content.len(),
        modified_at_unix_seconds,
        included_lines,
        omitted_lines,
        redacted_values,
        content: content.clone(),
    };
    Ok((content, preview))
}

fn write_new_export(target: &Path, content: &[u8], label: &str) -> Result<(), String> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
        .map_err(|error| format!("Could not create {label} export: {error}"))?;
    if let Err(error) = std::io::Write::write_all(&mut file, content) {
        drop(file);
        let _ = std::fs::remove_file(target);
        return Err(format!("Could not write {label} export: {error}"));
    }
    if let Err(error) = file.sync_all() {
        drop(file);
        let _ = std::fs::remove_file(target);
        return Err(format!("Could not finish {label} export: {error}"));
    }
    Ok(())
}

fn validate_new_export_destination(
    protected_directory: &Path,
    destination: &Path,
    protected_label: &str,
) -> Result<PathBuf, String> {
    let file_name = destination.file_name()
        .ok_or_else(|| format!("Choose a destination file for the {protected_label} export."))?;
    let parent = destination.parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()
        .map_err(|error| format!("Could not access the destination folder: {error}"))?;
    let protected_directory = protected_directory.canonicalize()
        .map_err(|error| format!("Could not access the {protected_label} directory: {error}"))?;
    if parent.starts_with(&protected_directory) {
        return Err(format!(
            "Choose a destination outside the Developaa {protected_label} directory."
        ));
    }
    let target = parent.join(file_name);
    if target.exists() {
        return Err("Choose a new destination; existing files are not overwritten.".into());
    }
    Ok(target)
}

fn validate_log_export_destination(log_directory: &Path, destination: &Path) -> Result<(), String> {
    validate_new_export_destination(log_directory, destination, "log").map(|_| ())
}

#[tauri::command]
async fn preview_logs(state: State<'_, DesktopState>) -> Result<LogExportPreview, String> {
    let log_directory = state.core.data_dir().join("logs");
    let (content, preview) = prepare_log_export(&log_directory)?;
    *state.log_export_snapshot.lock()
        .map_err(|_| "Log export is unavailable.".to_string())? = Some((preview.snapshot_id.clone(), content));
    Ok(preview)
}

#[tauri::command]
async fn export_logs(destination: String, snapshot_id: String, state: State<'_, DesktopState>) -> Result<(), String> {
    let log_directory = state.core.data_dir().join("logs");
    let target = PathBuf::from(destination);
    validate_log_export_destination(&log_directory, &target)?;
    let content = state.log_export_snapshot.lock()
        .map_err(|_| "Log export is unavailable.".to_string())?
        .as_ref()
        .filter(|(id, _)| id == &snapshot_id)
        .map(|(_, content)| content.clone())
        .ok_or_else(|| "Preview the log export again before saving it.".to_string())?;
    let parent = target.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let file_name = target.file_name().ok_or_else(|| "Choose a destination file for the log export.".to_string())?;
    let target = parent.join(file_name);
    write_new_export(&target, content.as_bytes(), "log")?;
    let mut snapshot = state.log_export_snapshot.lock()
        .map_err(|_| "Log export is unavailable.".to_string())?;
    if snapshot.as_ref().is_some_and(|(id, _)| id == &snapshot_id) {
        *snapshot = None;
    }
    Ok(())
}

#[tauri::command]
async fn discard_log_export_preview(snapshot_id: String, state: State<'_, DesktopState>) -> Result<(), String> {
    let mut snapshot = state.log_export_snapshot.lock()
        .map_err(|_| "Log export is unavailable.".to_string())?;
    if snapshot.as_ref().is_some_and(|(id, _)| id == &snapshot_id) {
        *snapshot = None;
    }
    Ok(())
}

#[tauri::command]
async fn scan_project_security(state: State<'_, DesktopState>, workspace_id: String) -> Result<Vec<SecurityFinding>, String> {
    let id = WorkspaceId::from_string(workspace_id);
    let snapshot = state.core.snapshot(&id).await.map_err(|error| error.to_string())?;
    let root = Path::new(&snapshot.project.root_path).canonicalize().map_err(|error| error.to_string())?;
    let mut files = Vec::new();
    collect_scan_files(&root, &root, 0, &mut files);
    let mut findings = Vec::new();
    for file in files {
        let Ok(metadata) = std::fs::metadata(&file) else { continue };
        if metadata.len() > 1_048_576 { continue; }
        let Ok(contents) = std::fs::read(&file) else { continue };
        if contents.contains(&0) { continue; }
        let text = String::from_utf8_lossy(&contents);
        let relative = file.strip_prefix(&root).unwrap_or(&file).to_string_lossy().replace('\\', "/");
        for (index, line) in text.lines().enumerate() {
            let lower = line.to_ascii_lowercase();
            let rule = if line.contains("-----BEGIN ") && line.contains("PRIVATE KEY-----") {
                Some(("private-key", "critical", "Private key material found"))
            } else if lower.contains("akia") && lower.chars().any(|character| character.is_ascii_alphanumeric()) && lower.contains("aws") {
                Some(("aws-key-marker", "high", "Possible cloud credential found"))
            } else if ["api_key", "api-key", "apikey", "access_token", "client_secret", "password", "secret_key"].iter().any(|marker| lower.contains(marker)) && line.contains('=') && line.split_once('=').is_some_and(|(_, value)| value.trim().trim_matches(['"', '\'']).len() >= 8 && !value.trim().starts_with(['<', '$'])) {
                Some(("credential-assignment", "high", "Possible hard-coded credential assignment"))
            } else if lower.contains("verify=false") || lower.contains("sslmode=disable") {
                Some(("weak-transport-config", "medium", "TLS verification appears disabled"))
            } else { None };
            if let Some((rule, severity, message)) = rule {
                findings.push(SecurityFinding { file: relative.clone(), line: index + 1, rule: rule.to_string(), severity: severity.to_string(), message: message.to_string() });
                if findings.len() >= 500 { return Ok(findings); }
            }
        }
    }
    Ok(findings)
}

#[tauri::command]
async fn get_database_workspace(
    state: State<'_, DesktopState>,
    workspace_id: String,
) -> Result<DatabaseWorkspaceState, String> {
    let id = WorkspaceId::from_string(workspace_id);
    state
        .core
        .database_state(&id)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn save_database_workspace(
    state: State<'_, DesktopState>,
    workspace_id: String,
    profiles: Vec<DatabaseConnectionProfile>,
) -> Result<DatabaseWorkspaceState, String> {
    let _guard = state.database_ops.lock().await;
    let id = WorkspaceId::from_string(workspace_id);
    database::save_workspace(&state.core, &state.database_secrets, &id, profiles).await
}

#[tauri::command]
async fn set_database_secret(
    state: State<'_, DesktopState>,
    workspace_id: String,
    profile_id: String,
    value: String,
) -> Result<(), String> {
    let _guard = state.database_ops.lock().await;
    let id = WorkspaceId::from_string(workspace_id);
    database::set_profile_secret(&state.core, &state.database_secrets, &id, &profile_id, &value)
        .await
}

#[tauri::command]
async fn clear_database_secret(
    state: State<'_, DesktopState>,
    workspace_id: String,
    profile_id: String,
) -> Result<(), String> {
    let _guard = state.database_ops.lock().await;
    let id = WorkspaceId::from_string(workspace_id);
    database::clear_profile_secret(&state.core, &state.database_secrets, &id, &profile_id).await
}

#[tauri::command]
async fn get_database_secret_status(
    state: State<'_, DesktopState>,
    workspace_id: String,
) -> Result<Vec<DatabaseSecretStatus>, String> {
    let id = WorkspaceId::from_string(workspace_id);
    database::secret_statuses(&state.core, &state.database_secrets, &id).await
}

#[tauri::command]
async fn clear_database_history(
    state: State<'_, DesktopState>,
    workspace_id: String,
) -> Result<DatabaseWorkspaceState, String> {
    let _guard = state.database_ops.lock().await;
    let id = WorkspaceId::from_string(workspace_id);
    state
        .core
        .clear_database_history(&id)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn inspect_database_schema(
    state: State<'_, DesktopState>,
    workspace_id: String,
    profile_id: String,
) -> Result<developaa_database::DatabaseSchemaSnapshot, String> {
    let _guard = state.database_ops.lock().await;
    let id = WorkspaceId::from_string(workspace_id);
    database::inspect_schema(&state.core, &state.database_secrets, &id, &profile_id).await
}

#[tauri::command]
async fn run_database_query(
    state: State<'_, DesktopState>,
    workspace_id: String,
    profile_id: String,
    query: String,
) -> Result<database::DatabaseQueryOutcome, String> {
    let _guard = state.database_ops.lock().await;
    let id = WorkspaceId::from_string(workspace_id);
    database::run_query(
        &state.core,
        &state.database_secrets,
        &id,
        &profile_id,
        &query,
        &state.database_cancellation,
    )
    .await
}

#[tauri::command]
async fn cancel_database_query(
    state: State<'_, DesktopState>,
    workspace_id: String,
    profile_id: String,
) -> Result<database::DatabaseCancelOutcome, String> {
    let id = WorkspaceId::from_string(workspace_id);
    database::cancel_query(
        &state.core,
        &state.database_secrets,
        &id,
        &profile_id,
        &state.database_cancellation,
    )
    .await
}

#[tauri::command]
async fn export_database_result(
    state: State<'_, DesktopState>,
    format: String,
    result: DatabaseQueryResult,
    destination: String,
) -> Result<database::DatabaseExportSummary, String> {
    let (content, summary) = database::prepare_result_export(&format, &result)?;
    let target = validate_new_export_destination(
        state.core.data_dir(),
        Path::new(&destination),
        "application data",
    )?;
    write_new_export(&target, &content, "database result")?;
    Ok(summary)
}

fn collect_scan_files(root: &Path, directory: &Path, depth: usize, files: &mut Vec<PathBuf>) {
    if depth > 12 || files.len() >= 5_000 { return; }
    let Ok(entries) = std::fs::read_dir(directory) else { return };
    for entry in entries.flatten() {
        if files.len() >= 5_000 { break; }
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_symlink() { continue; }
        if kind.is_dir() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if [".git", ".hg", ".svn", "node_modules", "target", "dist", "build", "vendor", ".next", ".cache"].contains(&name.as_str()) { continue; }
            collect_scan_files(root, &path, depth + 1, files);
        } else if kind.is_file() && path.starts_with(root) {
            files.push(path);
        }
    }
}

#[tauri::command]
async fn get_runtime_status(state: State<'_, DesktopState>) -> Result<RuntimeStatus, String> {
    Ok(state.runtime_status())
}

fn connector_resource_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .resource_dir()
        .map(|directory| directory.join("connector"))
        .map_err(|error| {
            format!("Could not resolve the bundled connector resource directory: {error}")
        })
}

async fn live_connector_connections(core: &Core) -> Vec<connector::LiveConnectorConnection> {
    core.active_connector_connections()
        .await
        .into_iter()
        .map(|connection| connector::LiveConnectorConnection {
            client_name: connection.client_name,
            extension_version: connection.extension_version,
        })
        .collect()
}

#[tauri::command]
async fn get_connector_status(
    app: tauri::AppHandle,
    state: State<'_, DesktopState>,
) -> Result<connector::ConnectorStatus, String> {
    let resource_dir = connector_resource_dir(&app)?;
    let live_connections = live_connector_connections(&state.core).await;
    tauri::async_runtime::spawn_blocking(move || connector::status(&resource_dir, live_connections))
        .await
        .map_err(|error| format!("Connector status check failed: {error}"))
}

#[tauri::command]
async fn install_connector_extension(
    app: tauri::AppHandle,
    state: State<'_, DesktopState>,
    editor_id: Option<String>,
) -> Result<connector::ConnectorInstallResult, String> {
    let resource_dir = connector_resource_dir(&app)?;
    let live_connections = live_connector_connections(&state.core).await;
    tauri::async_runtime::spawn_blocking(move || {
        connector::install(&resource_dir, editor_id.as_deref(), live_connections)
    })
    .await
    .map_err(|error| format!("Connector installation task failed: {error}"))?
}

#[tauri::command]
async fn open_connector_location(
    app: tauri::AppHandle,
    kind: String,
) -> Result<(), String> {
    let resource_dir = connector_resource_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || connector::open_location(&resource_dir, &kind))
        .await
        .map_err(|error| format!("Connector location task failed: {error}"))?
}

#[tauri::command]
async fn reconnect_connector(
    app: tauri::AppHandle,
    state: State<'_, DesktopState>,
    workspace_id: String,
    editor_id: Option<String>,
    preferred_editor_name: Option<String>,
) -> Result<connector::ConnectorReconnectResult, String> {
    let resource_dir = connector_resource_dir(&app)?;
    let id = WorkspaceId::from_string(workspace_id);
    let snapshot = state
        .core
        .snapshot(&id)
        .await
        .map_err(|error| error.to_string())?;
    let workspace_root = PathBuf::from(snapshot.project.root_path);
    tauri::async_runtime::spawn_blocking(move || {
        connector::reconnect(
            &resource_dir,
            &workspace_root,
            editor_id.as_deref(),
            preferred_editor_name.as_deref(),
        )
    })
    .await
    .map_err(|error| format!("Connector reconnect task failed: {error}"))?
}

#[tauri::command]
fn inspect_plugin_package(
    state: State<'_, DesktopState>,
    path: String,
) -> Result<PluginPackagePreview, String> {
    let package = validate_package(&path).map_err(|error| error.to_string())?;
    let publisher_trust = publisher_trust_status(
        &state.publisher_trust_store,
        &package.manifest,
        package.signature.as_ref(),
    )
    .map_err(|error| error.to_string())?;
    Ok(PluginPackagePreview {
        manifest: package.manifest,
        signature: package.signature,
        publisher_trust,
    })
}

#[tauri::command]
fn list_installed_plugins(
    state: State<'_, DesktopState>,
) -> Result<Vec<InstalledPluginInfo>, String> {
    std::fs::create_dir_all(&state.plugin_store).map_err(|error| error.to_string())?;
    list_installed(&state.plugin_store)
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|path| {
            let installed = validate_installed_package(&path).map_err(|error| error.to_string())?;
            let permissions = read_permissions(&path).map_err(|error| error.to_string())?;
            verify_grants(&installed.manifest, &permissions)?;
            let publisher_trust = publisher_trust_status(
                &state.publisher_trust_store,
                &installed.manifest,
                installed.signature.as_ref(),
            )
            .map_err(|error| error.to_string())?;
            Ok(InstalledPluginInfo {
                manifest: installed.manifest,
                granted_capabilities: permissions.granted_capabilities,
                enabled: is_plugin_enabled(&path, &state.plugin_store)
                    .map_err(|error| error.to_string())?,
                active: is_plugin_active(&path, &state.plugin_store)
                    .map_err(|error| error.to_string())?,
                signature: installed.signature,
                publisher_trust,
            })
        })
        .collect()
}

#[tauri::command]
fn list_publisher_trust(
    state: State<'_, DesktopState>,
) -> Result<Vec<PublisherTrustSummary>, String> {
    publisher_trust_summaries(&state.publisher_trust_store).map_err(|error| error.to_string())
}

#[tauri::command]
fn install_plugin_package(
    state: State<'_, DesktopState>,
    path: String,
    granted_capabilities: Vec<String>,
) -> Result<InstalledPluginInfo, String> {
    let preview = validate_package(&path).map_err(|error| error.to_string())?;
    let publisher_trust = publisher_trust_status(
        &state.publisher_trust_store,
        &preview.manifest,
        preview.signature.as_ref(),
    )
    .map_err(|error| {
        let _ = record_plugin_audit(
            &state.plugin_store,
            "install",
            &preview.manifest,
            "failed",
            Some(error.to_string()),
        );
        error.to_string()
    })?;
    let grants: BTreeSet<_> = granted_capabilities.into_iter().collect();
    let installed = install_package_with_grants_and_trust(
        &path,
        &state.plugin_store,
        &state.publisher_trust_store,
        grants.clone(),
    )
    .map_err(|error| {
        let _ = record_plugin_audit(
            &state.plugin_store,
            "install",
            &preview.manifest,
            "failed",
            Some(error.to_string()),
        );
        error.to_string()
    })?;
    record_plugin_audit(
        &state.plugin_store,
        "install",
        &preview.manifest,
        "success",
        Some(format!("installed at {}", installed.display())),
    )?;
    Ok(InstalledPluginInfo {
        manifest: preview.manifest,
        granted_capabilities: grants,
        enabled: true,
        active: true,
        signature: preview.signature,
        publisher_trust,
    })
}

#[tauri::command]
fn rollback_plugin(
    state: State<'_, DesktopState>,
    id: String,
    version: String,
) -> Result<(), String> {
    let path = find_installed_plugin(&state.plugin_store, &id, &version)?;
    let package = validate_installed_package(&path).map_err(|error| error.to_string())?;
    if let Err(error) = verify_publisher_for_execution(
        &state.publisher_trust_store,
        &package.manifest,
        package.signature.as_ref(),
    ) {
        let _ = record_plugin_audit(
            &state.plugin_store,
            "rollback",
            &package.manifest,
            "failed",
            Some(error.to_string()),
        );
        return Err(error.to_string());
    }
    set_active_version(&state.plugin_store, &id, &version).map_err(|error| error.to_string())?;
    set_plugin_enabled(&path, &state.plugin_store, true).map_err(|error| error.to_string())?;
    record_plugin_audit(
        &state.plugin_store,
        "rollback",
        &package.manifest,
        "success",
        Some(format!("activated version {version}")),
    )
}

#[tauri::command]
fn list_plugin_audit(
    state: State<'_, DesktopState>,
    limit: usize,
) -> Result<Vec<AuditEvent>, String> {
    read_audit_log(&state.plugin_store, limit.clamp(1, 1_000)).map_err(|error| error.to_string())
}

#[tauri::command]
fn export_plugin_audit(
    state: State<'_, DesktopState>,
    destination: String,
) -> Result<usize, String> {
    let events = read_audit_log(&state.plugin_store, 1_000).map_err(|error| error.to_string())?;
    let mut output = Vec::new();
    for event in &events {
        output.extend_from_slice(
            &serde_json::to_vec(event).map_err(|error| error.to_string())?,
        );
        output.push(b'\n');
    }
    let target = validate_new_export_destination(
        state.core.data_dir(),
        Path::new(&destination),
        "application data",
    )?;
    write_new_export(&target, &output, "plugin audit")?;
    Ok(events.len())
}

#[tauri::command]
fn uninstall_plugin(
    state: State<'_, DesktopState>,
    id: String,
    version: String,
) -> Result<(), String> {
    let (path, manifest) = find_installed_plugin_manifest(&state.plugin_store, &id, &version)?;
    uninstall_package(path, &state.plugin_store).map_err(|error| error.to_string())?;
    record_plugin_audit(
        &state.plugin_store,
        "uninstall",
        &manifest,
        "success",
        Some(format!("removed version {version}")),
    )
}

#[tauri::command]
fn set_installed_plugin_enabled(
    state: State<'_, DesktopState>,
    id: String,
    version: String,
    enabled: bool,
) -> Result<(), String> {
    let path = find_installed_plugin(&state.plugin_store, &id, &version)?;
    let package = validate_installed_package(&path).map_err(|error| error.to_string())?;
    set_plugin_enabled(&path, &state.plugin_store, enabled).map_err(|error| error.to_string())?;
    record_plugin_audit(
        &state.plugin_store,
        if enabled { "enable" } else { "disable" },
        &package.manifest,
        "success",
        Some(format!(
            "{} version {version}",
            if enabled { "enabled" } else { "disabled" }
        )),
    )
}

#[tauri::command]
async fn run_plugin(
    app: tauri::AppHandle,
    state: State<'_, DesktopState>,
    id: String,
    version: String,
) -> Result<String, String> {
    let installed_path = find_installed_plugin(&state.plugin_store, &id, &version)?;
    let package = validate_installed_package(&installed_path).map_err(|error| error.to_string())?;
    if let Err(error) = verify_publisher_for_execution(
        &state.publisher_trust_store,
        &package.manifest,
        package.signature.as_ref(),
    ) {
        let _ = record_plugin_audit(
            &state.plugin_store,
            "run",
            &package.manifest,
            "failed",
            Some(error.to_string()),
        );
        return Err(error.to_string());
    }
    let permissions = read_permissions(&installed_path).map_err(|error| error.to_string())?;
    verify_grants(&package.manifest, &permissions)?;
    if !is_plugin_enabled(&installed_path, &state.plugin_store)
        .map_err(|error| error.to_string())?
    {
        let _ = record_plugin_audit(
            &state.plugin_store,
            "run",
            &package.manifest,
            "failed",
            Some("plugin is disabled".into()),
        );
        return Err(format!("plugin {id} {version} is disabled"));
    }

    let dashboard = state.core.dashboard().await;
    let dashboard_projects =
        serde_json::to_value(&dashboard.projects).map_err(|error| error.to_string())?;
    let projects = project_metadata_payload(&dashboard_projects);
    let mut diagnostics = Vec::new();
    for project in &dashboard.projects {
        let snapshot = state
            .core
            .snapshot(&project.id)
            .await
            .map_err(|error| error.to_string())?;
        diagnostics.extend(snapshot.diagnostics.into_iter().map(|diagnostic| {
            serde_json::json!({
                "workspaceId": project.id,
                "projectName": project.name,
                "diagnostic": diagnostic,
            })
        }));
    }
    let payloads = PluginPayloads {
        projects,
        diagnostics: serde_json::Value::Array(diagnostics),
        git_status: git_status_payload(&dashboard_projects),
    };
    let plugin_id = package.manifest.id.clone();
    let plugin_store = state.plugin_store.clone();
    let notification_app = app.clone();
    let audit_manifest = package.manifest.clone();
    let audit_store = plugin_store.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        invoke_installed_isolated(
            &plugin_store,
            &package,
            &permissions,
            true,
            payloads,
            move |title, message| {
                notification_app
                    .emit(
                        "developaa://event",
                        serde_json::json!({
                            "type": "pluginNotification",
                            "payload": {
                                "pluginId": plugin_id,
                                "title": title,
                                "message": message
                            }
                        }),
                    )
                    .map_err(|error| {
                        developaa_plugins::PluginError::InvalidPackage(error.to_string())
                    })?;
                Ok(())
            },
        )
    })
    .await
    .map_err(|error| format!("plugin worker task failed: {error}"))?
    .map_err(|error| error.to_string());
    match &result {
        Ok(_) => {
            let _ = record_plugin_audit(
                &audit_store,
                "run",
                &audit_manifest,
                "success",
                None,
            );
        }
        Err(error) => {
            let _ = record_plugin_audit(
                &audit_store,
                "run",
                &audit_manifest,
                "failed",
                Some(error.clone()),
            );
        }
    }
    result
}

fn record_plugin_audit(
    store: &Path,
    action: &str,
    manifest: &PluginManifest,
    outcome: &str,
    detail: Option<String>,
) -> Result<(), String> {
    append_audit_event(
        store,
        &AuditEvent::new(
            action,
            &manifest.id,
            &manifest.version,
            &manifest.publisher,
            outcome,
            detail,
        ),
    )
    .map_err(|error| error.to_string())
}

fn verify_grants(
    manifest: &PluginManifest,
    permissions: &PluginPermissions,
) -> Result<(), String> {
    let requested: BTreeSet<_> = manifest
        .capabilities
        .iter()
        .map(|capability| capability.id.clone())
        .collect();
    if !permissions.granted_capabilities.is_subset(&requested) {
        return Err("saved plugin grants do not match its requested capabilities".into());
    }
    Ok(())
}

fn find_installed_plugin(store: &Path, id: &str, version: &str) -> Result<PathBuf, String> {
    for path in list_installed(store).map_err(|error| error.to_string())? {
        let package = validate_installed_package(&path).map_err(|error| error.to_string())?;
        if package.manifest.id == id && package.manifest.version == version {
            return Ok(path);
        }
    }
    Err(format!("plugin {id} {version} is not installed"))
}

/// Find an installed version for removal without validating its payload.
/// A corrupt or tampered package must still be removable by the developer.
fn find_installed_plugin_manifest(
    store: &Path,
    id: &str,
    version: &str,
) -> Result<(PathBuf, PluginManifest), String> {
    for path in list_installed(store).map_err(|error| error.to_string())? {
        let manifest: PluginManifest = serde_json::from_slice(
            &std::fs::read(path.join("manifest.json"))
                .map_err(|error| format!("could not read {}: {error}", path.display()))?,
        )
        .map_err(|error| format!("invalid installed manifest at {}: {error}", path.display()))?;
        if manifest.id == id && manifest.version == version {
            return Ok((path, manifest));
        }
    }
    Err(format!("plugin {id} {version} is not installed"))
}

#[tauri::command]
async fn read_project_source(
    state: State<'_, DesktopState>,
    workspace_id: String,
    path: String,
) -> Result<SourceFile, String> {
    let id = WorkspaceId::from_string(workspace_id);
    let snapshot = state
        .core
        .snapshot(&id)
        .await
        .map_err(|error| error.to_string())?;
    read_source_file(Path::new(&snapshot.project.root_path), &path)
}

#[tauri::command]
async fn read_project_diff(
    state: State<'_, DesktopState>,
    workspace_id: String,
    path: String,
) -> Result<GitFileDiff, String> {
    let id = WorkspaceId::from_string(workspace_id);
    let snapshot = state
        .core
        .snapshot(&id)
        .await
        .map_err(|error| error.to_string())?;
    let root = PathBuf::from(&snapshot.project.root_path);
    tauri::async_runtime::spawn_blocking(move || collect_project_diff(&root, &path))
        .await
        .map_err(|error| format!("Diff collection task failed: {error}"))?
}

#[tauri::command]
async fn open_project_location(
    state: State<'_, DesktopState>,
    workspace_id: String,
    path: String,
    line: Option<u32>,
    column: Option<u32>,
    preferred_editor_name: Option<String>,
) -> Result<connector::OpenLocationOutcome, String> {
    let id = WorkspaceId::from_string(workspace_id);
    let snapshot = state
        .core
        .snapshot(&id)
        .await
        .map_err(|error| error.to_string())?;
    let root = PathBuf::from(&snapshot.project.root_path);
    let line = line.map(|value| value.clamp(1, 10_000_000));
    let column = column.map(|value| value.clamp(1, 1_000_000));
    tauri::async_runtime::spawn_blocking(move || {
        let (absolute, relative) = resolve_project_location(&root, &path)?;
        connector::open_location_in_editor(
            &absolute,
            &relative,
            line,
            column,
            preferred_editor_name.as_deref(),
        )
    })
    .await
    .map_err(|error| format!("Open location task failed: {error}"))?
}

#[tauri::command]
fn get_app_info(app: tauri::AppHandle) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        channel: update::RELEASE_CHANNEL.to_string(),
        signing_status: update::SIGNING_STATUS.to_string(),
        platform: update::platform_id().to_string(),
        platform_supported: update::platform_supported(),
        releases_url: update::RELEASES_PAGE_URL.to_string(),
    }
}

#[tauri::command]
async fn get_update_state(
    state: State<'_, DesktopState>,
) -> Result<update::UpdateStatusSnapshot, String> {
    let updates = state.updates.lock().await;
    Ok(updates.snapshot())
}

#[tauri::command]
async fn check_for_updates(
    app: tauri::AppHandle,
    state: State<'_, DesktopState>,
) -> Result<update::UpdateCheckOutcome, String> {
    let _guard = state.update_ops.lock().await;
    let current_version = app.package_info().version.to_string();
    let source = update::UpdateSource::current();
    let mut updates = state.updates.lock().await;
    update::check_for_updates(&current_version, &source, &mut updates).await
}

#[tauri::command]
async fn download_update(
    app: tauri::AppHandle,
    state: State<'_, DesktopState>,
) -> Result<update::UpdateDownloadOutcome, String> {
    let _guard = state.update_ops.lock().await;
    let pending = {
        let updates = state.updates.lock().await;
        updates.pending().cloned().ok_or_else(|| {
            "Check for updates first, then download the available release.".to_string()
        })?
    };
    let updates_root = state.core.data_dir().join("updates");
    let source = update::UpdateSource::current();
    let outcome = update::download_release(&pending, &updates_root, &source, |progress| {
        let _ = app.emit(update::UPDATE_PROGRESS_EVENT, progress);
    })
    .await?;
    let mut updates = state.updates.lock().await;
    updates.set_ready(outcome.clone());
    Ok(outcome)
}

#[tauri::command]
async fn reveal_downloaded_update(state: State<'_, DesktopState>) -> Result<(), String> {
    let path = {
        let updates = state.updates.lock().await;
        updates.ready().map(|ready| ready.path.clone()).ok_or_else(|| {
            "No verified update download is available. Check for updates and download the release first."
                .to_string()
        })?
    };
    let updates_root = state.core.data_dir().join("updates");
    update::reveal_downloaded(Path::new(&path), &updates_root)
}

#[tauri::command]
fn open_release_link(url: String) -> Result<(), String> {
    update::open_release_link(&url)
}

#[tauri::command]
fn open_service_url(address: String, port: u16) -> Result<(), String> {
    update::open_local_service_url(&address, port)
}

fn remove_own_runtime_file(state: &DesktopState) {
    let Ok(current) = RuntimeInfo::read(&state.runtime_file) else {
        return;
    };
    if current.token == state.token && current.pid == std::process::id() {
        let _ = std::fs::remove_file(&state.runtime_file);
    }
}

pub fn run() {
    // A plugin worker is this same executable re-launched with the internal
    // worker marker. Dispatch before Tauri, single-instance registration,
    // logging, database, or IPC setup. The worker exits after writing its
    // final event, terminating any detached capability-handler thread.
    if is_plugin_worker_process() {
        std::process::exit(i32::from(run_plugin_worker()));
    }
    tauri::Builder::default()
        // Register this first: a second launch must focus the existing window
        // instead of competing for the same Sled database.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            get_dashboard,
            register_project,
            remove_project,
            get_project,
            refresh_project,
            inspect_dependencies,
            check_dependency_installed_state,
            export_dependency_sbom,
            check_dependency_advisories,
            check_dependency_updates,
            inspect_environment,
            list_listening_ports,
            build_workspace_index,
            get_api_workspace,
            save_api_workspace,
            send_api_request,
            set_api_secret,
            clear_api_secret,
            get_api_secret_status,
            clear_api_history,
            import_api_workspace,
            export_api_workspace,
            start_project_script,
            restart_project_script,
            stop_project_script,
            dismiss_orphaned_service,
            list_managed_services,
            get_service_log_settings,
            set_service_log_persistence,
            list_persisted_service_logs,
            clear_persisted_service_logs,
            list_containers,
            control_container,
            probe_service_http,
            preview_logs,
            export_logs,
            discard_log_export_preview,
            scan_project_security,
            get_database_workspace,
            save_database_workspace,
            set_database_secret,
            clear_database_secret,
            get_database_secret_status,
            clear_database_history,
            inspect_database_schema,
            run_database_query,
            cancel_database_query,
            export_database_result,
            get_runtime_status,
            get_connector_status,
            install_connector_extension,
            open_connector_location,
            reconnect_connector,
            inspect_plugin_package,
            list_installed_plugins,
            list_publisher_trust,
            install_plugin_package,
            uninstall_plugin,
            set_installed_plugin_enabled,
            rollback_plugin,
            list_plugin_audit,
            export_plugin_audit,
            run_plugin,
            read_project_source,
            read_project_diff,
            open_project_location,
            get_app_info,
            get_update_state,
            check_for_updates,
            download_update,
            reveal_downloaded_update,
            open_release_link,
            open_service_url
        ])
        .setup(|app| {
            paths::ensure_directories()?;

            let log_directory = paths::data_dir().join("logs");
            std::fs::create_dir_all(&log_directory)?;
            let (writer, log_guard) = tracing_appender::non_blocking(
                tracing_appender::rolling::daily(&log_directory, "developaa.log"),
            );
            let filter = tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("developaa=info"));
            let _ = tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_target(false)
                .with_writer(writer)
                .try_init();

            let core = open_core(None)?;
            let service_logs = Arc::new(ServiceLogStore::open(core.data_dir()));
            let plugin_store = paths::data_dir().join("plugins");
            std::fs::create_dir_all(&plugin_store)?;
            let publisher_trust_store = default_publisher_trust_store_path(&plugin_store)
                .map_err(|error| std::io::Error::other(error.to_string()))?;
            let endpoint = paths::default_endpoint();
            let runtime_file = paths::runtime_info_path();
            let token = format!("{}{}", uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
            let started_at = now();

            // On Unix, binding the socket registers it with the Tokio reactor,
            // which requires running inside the Tauri async runtime. The
            // surrounding setup callback is synchronous, so bind explicitly
            // within the runtime instead of relying on the caller's context.
            let listener = tauri::async_runtime::block_on(async { IpcListener::bind(&endpoint) })?;
            RuntimeInfo {
                endpoint: endpoint.to_string_lossy().to_string(),
                token: token.clone(),
                pid: std::process::id(),
                protocol_version: PROTOCOL_VERSION.to_string(),
                server_version: SERVER_VERSION.to_string(),
                started_at: started_at.clone(),
            }
            .write(&runtime_file)?;

            let services = Arc::new(Mutex::new(HashMap::new()));
            let ipc_services = services.clone();
            let server = Arc::new(IpcServer::new(
                core.clone(),
                IpcServerConfig::new(token.clone())
                    .with_managed_services(move || managed_service_snapshot(&ipc_services)),
            ));
            let (shutdown_tx, shutdown_rx) = watch::channel(false);

            let serving = server.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = serving.serve(listener, shutdown_rx).await {
                    eprintln!("Developaa core stopped serving IDE connections: {error}");
                }
            });

            // Bridge the core event stream into the webview. React listens on
            // `developaa://event` and refreshes when a workspace changes.
            let mut events = core.subscribe();
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    match events.recv().await {
                        Ok(event) => {
                            let _ = handle.emit("developaa://event", event);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });

            app.manage(DesktopState {
                detail: RuntimeDetail {
                    endpoint: endpoint.to_string_lossy().to_string(),
                    server_version: SERVER_VERSION.to_string(),
                    protocol_version: PROTOCOL_VERSION.to_string(),
                    started_at,
                    data_dir: core.data_dir().to_string_lossy().to_string(),
                },
                core,
                server,
                shutdown: Mutex::new(Some(shutdown_tx)),
                runtime_file,
                token,
                services,
                service_logs,
                plugin_store,
                publisher_trust_store,
                api_secrets: Arc::new(api::KeyringSecretStore::new()),
                api_ops: tokio::sync::Mutex::new(()),
                database_secrets: Arc::new(api::KeyringSecretStore::with_service(
                    developaa_database::SECRET_SERVICE_NAME,
                )),
                database_ops: tokio::sync::Mutex::new(()),
                database_cancellation: database::QueryCancellation::new(),
                log_export_snapshot: Mutex::new(None),
                updates: tokio::sync::Mutex::new(update::UpdateState::default()),
                update_ops: tokio::sync::Mutex::new(()),
                _log_guard: log_guard,
            });

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to build the Developaa desktop application")
        .run(|app, event| {
            if !matches!(event, RunEvent::Exit) {
                return;
            }
            let Some(state) = app.try_state::<DesktopState>() else {
                return;
            };
            if let Some(sender) = state
                .shutdown
                .lock()
                .expect("runtime shutdown lock poisoned")
                .take()
            {
                let _ = sender.send(true);
            }
            if let Ok(mut services) = state.services.lock() {
                stop_services_for_shutdown(&mut services);
            }
            remove_own_runtime_file(&state);
        });
}

#[cfg(test)]
mod source_tests {
    use super::*;
    use developaa_environment::environment::is_valid_script_name;
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;

    fn temp_root() -> PathBuf {
        std::env::temp_dir().join(format!("developaa-source-{}", uuid::Uuid::new_v4()))
    }

    fn spawn_managed_service_fixture(mode: &str) -> Child {
        spawn_managed_service_fixture_with_marker(mode, None)
    }

    fn spawn_managed_service_fixture_with_marker(mode: &str, marker: Option<&Path>) -> Child {
        let mut command = Command::new(std::env::current_exe().expect("test executable"));
        command
            .args([
                "--exact",
                "source_tests::managed_service_child_fixture",
                "--nocapture",
            ])
            .env("DEVELOPAA_MANAGED_SERVICE_FIXTURE", mode)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(marker) = marker {
            command.env("DEVELOPAA_MANAGED_SERVICE_PORT_FILE", marker);
        }
        configure_managed_process_tree(&mut command);
        command.spawn().expect("start controlled service fixture")
    }

    fn run_tree_child_fixture(port_file: &Path) {
        let mut child = Command::new(std::env::current_exe().expect("test executable"))
            .args([
                "--exact",
                "source_tests::managed_service_child_fixture",
                "--nocapture",
            ])
            .env("DEVELOPAA_MANAGED_SERVICE_FIXTURE", "grandchild")
            .env("DEVELOPAA_MANAGED_SERVICE_PORT_FILE", port_file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start descendant fixture");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !port_file.exists() {
            if let Some(status) = child.try_wait().expect("check descendant startup") {
                panic!("descendant fixture exited before publishing its port: {status}");
            }
            assert!(Instant::now() < deadline, "descendant did not start in time");
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = child.wait();
    }

    #[test]
    fn managed_service_child_fixture() {
        match std::env::var("DEVELOPAA_MANAGED_SERVICE_FIXTURE").as_deref() {
            Ok("hold") => std::thread::sleep(Duration::from_secs(60)),
            Ok("tree") => {
                let port_file = std::env::var_os("DEVELOPAA_MANAGED_SERVICE_PORT_FILE")
                    .map(PathBuf::from)
                    .expect("tree fixture port-file path");
                run_tree_child_fixture(&port_file);
            }
            Ok("grandchild") => {
                let port_file = std::env::var_os("DEVELOPAA_MANAGED_SERVICE_PORT_FILE")
                    .map(PathBuf::from)
                    .expect("grandchild port-file path");
                let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind fixture port");
                let port = listener.local_addr().expect("read fixture port").port();
                std::fs::write(port_file, port.to_string()).expect("publish fixture port");
                std::thread::sleep(Duration::from_secs(60));
            }
            Ok("exit") | Err(_) => {}
            Ok("exit-code") => std::process::exit(7),
            Ok(mode) => panic!("unknown managed service fixture mode: {mode}"),
        }
    }

    #[test]
    fn reaps_a_service_after_its_fixture_exits() {
        let child = spawn_managed_service_fixture("exit");
        let pid = child.id();
        let service = ManagedService {
            child,
            workspace_id: "fixture-workspace".to_string(),
            script: "fixture-exit".to_string(),
            started_at: now(),
            state: ManagedServiceState::Running,
        };
        let mut services = HashMap::from([(pid, service)]);
        let deadline = Instant::now() + Duration::from_secs(10);

        loop {
            let (active, finished) = reap_finished_services(&mut services);
            if let Some(exit) = finished.iter().find(|exit| exit.pid == pid) {
                assert!(active.is_empty());
                assert!(services.is_empty());
                assert_eq!(exit.workspace_id, "fixture-workspace");
                assert_eq!(exit.script, "fixture-exit");
                break;
            }
            assert!(Instant::now() < deadline, "fixture did not exit in time");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn reports_nonzero_exit_status_for_finished_fixture() {
        let child = spawn_managed_service_fixture("exit-code");
        let pid = child.id();
        let service = ManagedService {
            child,
            workspace_id: "fixture-workspace".to_string(),
            script: "fixture-fail".to_string(),
            started_at: now(),
            state: ManagedServiceState::Running,
        };
        let mut services = HashMap::from([(pid, service)]);
        let deadline = Instant::now() + Duration::from_secs(10);

        loop {
            let (_, finished) = reap_finished_services(&mut services);
            if let Some(exit) = finished.iter().find(|exit| exit.pid == pid) {
                assert!(!exit.success);
                assert_eq!(exit.code, Some(7));
                assert_eq!(exit.signal, None);
                assert!(services.is_empty());
                break;
            }
            assert!(Instant::now() < deadline, "fixture did not exit in time");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn rejects_duplicate_script_while_process_is_tracked() {
        let child = spawn_managed_service_fixture("hold");
        let pid = child.id();
        let service = ManagedService {
            child,
            workspace_id: "fixture-workspace".to_string(),
            script: "fixture-hold".to_string(),
            started_at: now(),
            state: ManagedServiceState::Running,
        };
        let mut services = HashMap::from([(pid, service)]);

        let error = ensure_script_not_running(&services, "fixture-workspace", "fixture-hold")
            .expect_err("duplicate script must be rejected");
        assert!(error.contains(&format!("PID {pid}")));
        assert!(error.contains("running"));
        assert!(ensure_script_not_running(&services, "other-workspace", "fixture-hold").is_ok());
        assert!(ensure_script_not_running(&services, "fixture-workspace", "other-script").is_ok());

        services
            .get_mut(&pid)
            .expect("fixture service")
            .state = ManagedServiceState::Orphaned;
        let error = ensure_script_not_running(&services, "fixture-workspace", "fixture-hold")
            .expect_err("orphaned script still occupies the script slot");
        assert!(error.contains("orphaned"));

        stop_managed_service_with(&mut services, pid, terminate_service)
            .expect("clean up duplicate-guard fixture");
    }

    #[test]
    fn bounds_service_output_lines_and_reports_truncation() {
        let mut input = b"first\r\nsecond\n".to_vec();
        input.extend(vec![b'x'; MAX_SERVICE_OUTPUT_LINE_BYTES + 2_048]);
        input.extend_from_slice(b"\ntail");
        let mut lines = Vec::new();

        read_service_lines(std::io::Cursor::new(input), |line| lines.push(line));

        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], "first");
        assert_eq!(lines[1], "second");
        assert!(lines[2].ends_with("… [truncated]"));
        assert_eq!(
            lines[2].len(),
            MAX_SERVICE_OUTPUT_LINE_BYTES + "… [truncated]".len()
        );
        assert_eq!(lines[3], "tail");
    }

    #[test]
    fn restarts_a_tracked_service_with_a_new_process() {
        let child = spawn_managed_service_fixture("hold");
        let old_pid = child.id();
        let service = ManagedService {
            child,
            workspace_id: "fixture-workspace".to_string(),
            script: "fixture-hold".to_string(),
            started_at: now(),
            state: ManagedServiceState::Running,
        };
        let mut services = HashMap::from([(old_pid, service)]);

        let replacement = prepare_managed_service_restart(
            &mut services,
            old_pid,
            terminate_service,
            || Ok(spawn_managed_service_fixture("hold")),
        )
        .expect("restart running fixture");
        let new_pid = replacement.child.id();
        assert_ne!(new_pid, old_pid);
        assert_eq!(replacement.workspace_id, "fixture-workspace");
        assert_eq!(replacement.script, "fixture-hold");
        assert_eq!(replacement.state, ManagedServiceState::Running);
        assert!(!services.contains_key(&old_pid));
        services.insert(new_pid, replacement);

        stop_managed_service_with(&mut services, new_pid, terminate_service)
            .expect("clean up restarted fixture");
    }

    #[test]
    fn keeps_old_service_when_restart_termination_fails() {
        let child = spawn_managed_service_fixture("hold");
        let pid = child.id();
        let service = ManagedService {
            child,
            workspace_id: "fixture-workspace".to_string(),
            script: "fixture-hold".to_string(),
            started_at: now(),
            state: ManagedServiceState::Running,
        };
        let mut services = HashMap::from([(pid, service)]);
        let mut spawned = false;

        let error = prepare_managed_service_restart(
            &mut services,
            pid,
            |_| Err("controlled termination failure".to_string()),
            || {
                spawned = true;
                Ok(spawn_managed_service_fixture("hold"))
            },
        )
        .err()
        .expect("restart must fail when termination fails");
        assert!(error.contains("remains listed as orphaned"));
        assert!(!spawned);
        assert_eq!(
            services
                .get(&pid)
                .expect("old service remains tracked")
                .state,
            ManagedServiceState::Orphaned
        );

        stop_managed_service_with(&mut services, pid, terminate_service)
            .expect("clean up failed restart fixture");
    }

    #[test]
    fn refuses_to_restart_an_orphaned_service() {
        let child = spawn_managed_service_fixture("hold");
        let pid = child.id();
        let service = ManagedService {
            child,
            workspace_id: "fixture-workspace".to_string(),
            script: "fixture-hold".to_string(),
            started_at: now(),
            state: ManagedServiceState::Orphaned,
        };
        let mut services = HashMap::from([(pid, service)]);

        let error = prepare_managed_service_restart(
            &mut services,
            pid,
            terminate_service,
            || Err("should not spawn".to_string()),
        )
        .err()
        .expect("orphaned processes must not be restarted");
        assert!(error.contains("orphaned"));
        assert!(services.contains_key(&pid));
        stop_managed_service_with(&mut services, pid, terminate_service)
            .expect("clean up orphaned restart fixture");
    }

    #[test]
    fn attributes_ports_only_to_exact_managed_pid() {
        let mut ports = vec![
            ListeningPort {
                address: "127.0.0.1".to_string(),
                port: 3000,
                pid: Some(42),
                process: None,
                workspace_id: None,
                script: None,
            },
            ListeningPort {
                address: "127.0.0.1".to_string(),
                port: 3001,
                pid: Some(43),
                process: None,
                workspace_id: None,
                script: None,
            },
        ];
        let managed = HashMap::from([(42, ("ws-1".to_string(), "dev".to_string()))]);
        let parents = HashMap::new();

        annotate_managed_ports(&mut ports, &managed, &parents);

        assert_eq!(ports[0].workspace_id.as_deref(), Some("ws-1"));
        assert_eq!(ports[0].script.as_deref(), Some("dev"));
        assert_eq!(ports[1].workspace_id, None);
        assert_eq!(ports[1].script, None);
    }

    #[test]
    fn attributes_descendant_listeners_to_their_managed_root() {
        let mut ports = vec![
            ListeningPort {
                address: "127.0.0.1".to_string(),
                port: 3000,
                pid: Some(300),
                process: Some("node".to_string()),
                workspace_id: None,
                script: None,
            },
            ListeningPort {
                address: "127.0.0.1".to_string(),
                port: 3001,
                pid: Some(404),
                process: None,
                workspace_id: None,
                script: None,
            },
            ListeningPort {
                address: "127.0.0.1".to_string(),
                port: 3002,
                pid: Some(500),
                process: None,
                workspace_id: None,
                script: None,
            },
        ];
        let managed = HashMap::from([
            (100, ("ws-1".to_string(), "dev".to_string())),
            (200, ("ws-2".to_string(), "cargo:run".to_string())),
        ]);
        let parents = HashMap::from([
            (300, 250),
            (250, 150),
            (150, 100),
            (404, 200),
            (500, 501),
            (501, 500),
        ]);

        annotate_managed_ports(&mut ports, &managed, &parents);

        assert_eq!(ports[0].workspace_id.as_deref(), Some("ws-1"));
        assert_eq!(ports[0].script.as_deref(), Some("dev"));
        assert_eq!(ports[1].workspace_id.as_deref(), Some("ws-2"));
        assert_eq!(ports[1].script.as_deref(), Some("cargo:run"));
        assert_eq!(ports[2].workspace_id, None);
        assert_eq!(ports[2].script, None);
    }

    #[test]
    fn accepts_only_declared_safe_script_names() {
        assert!(is_valid_script_name("dev"));
        assert!(is_valid_script_name("test:unit-1"));
        assert!(!is_valid_script_name(""));
        assert!(!is_valid_script_name("dev && whoami"));
        assert!(!is_valid_script_name("dev/script"));
    }

    #[test]
    fn terminates_a_running_service_fixture() {
        let child = spawn_managed_service_fixture("hold");
        let mut service = ManagedService {
            child,
            workspace_id: "fixture-workspace".to_string(),
            script: "fixture-hold".to_string(),
            started_at: now(),
            state: ManagedServiceState::Running,
        };

        terminate_service(&mut service).expect("terminate fixture process tree");

        assert!(service.child.try_wait().expect("check fixture exit").is_some());
    }

    #[test]
    fn terminates_descendants_of_a_managed_service() {
        let directory = temp_root();
        std::fs::create_dir_all(&directory).expect("create fixture directory");
        let port_file = directory.join("descendant-port");
        let child = spawn_managed_service_fixture_with_marker("tree", Some(&port_file));
        let mut service = ManagedService {
            child,
            workspace_id: "fixture-workspace".to_string(),
            script: "fixture-tree".to_string(),
            started_at: now(),
            state: ManagedServiceState::Running,
        };

        let deadline = Instant::now() + Duration::from_secs(10);
        let port = loop {
            if let Ok(value) = std::fs::read_to_string(&port_file) {
                if let Ok(port) = value.parse::<u16>() {
                    break port;
                }
            }
            if service
                .child
                .try_wait()
                .expect("check process-tree fixture")
                .is_some()
            {
                panic!("process-tree fixture exited before its descendant started");
            }
            if Instant::now() >= deadline {
                terminate_service(&mut service).expect("clean up timed-out process-tree fixture");
                panic!("process-tree fixture did not start in time");
            }
            std::thread::sleep(Duration::from_millis(10));
        };

        let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let descendant_was_listening =
            TcpStream::connect_timeout(&address, Duration::from_secs(2)).is_ok();
        terminate_service(&mut service).expect("terminate managed process tree");
        assert!(service.child.try_wait().expect("check parent exit").is_some());
        assert!(
            descendant_was_listening,
            "descendant should be listening before the parent is stopped"
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if TcpStream::connect_timeout(&address, Duration::from_millis(200)).is_err() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "descendant listener should close when its process tree is terminated"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        std::fs::remove_dir_all(directory).expect("remove fixture directory");
    }

    #[test]
    fn stops_only_the_removed_workspaces_managed_processes() {
        let first = spawn_managed_service_fixture("hold");
        let second = spawn_managed_service_fixture("hold");
        let other = spawn_managed_service_fixture("hold");
        let first_pid = first.id();
        let second_pid = second.id();
        let other_pid = other.id();
        let mut services = HashMap::from([
            (
                first_pid,
                ManagedService {
                    child: first,
                    workspace_id: "fixture-a".to_string(),
                    script: "first".to_string(),
                    started_at: now(),
                    state: ManagedServiceState::Running,
                },
            ),
            (
                second_pid,
                ManagedService {
                    child: second,
                    workspace_id: "fixture-a".to_string(),
                    script: "second".to_string(),
                    started_at: now(),
                    state: ManagedServiceState::Running,
                },
            ),
            (
                other_pid,
                ManagedService {
                    child: other,
                    workspace_id: "fixture-b".to_string(),
                    script: "other".to_string(),
                    started_at: now(),
                    state: ManagedServiceState::Running,
                },
            ),
        ]);

        stop_workspace_services_with(&mut services, "fixture-a", terminate_service)
            .expect("remove workspace services");

        assert!(!services.contains_key(&first_pid));
        assert!(!services.contains_key(&second_pid));
        assert!(services.contains_key(&other_pid));

        stop_managed_service_with(&mut services, other_pid, terminate_service)
            .expect("clean up other workspace fixture");
        assert!(services.is_empty());
    }

    #[test]
    fn workspace_removal_keeps_other_processes_running_when_one_stop_fails() {
        let failing = spawn_managed_service_fixture("hold");
        let removable = spawn_managed_service_fixture("hold");
        let other = spawn_managed_service_fixture("hold");
        let failing_pid = failing.id();
        let removable_pid = removable.id();
        let other_pid = other.id();
        let mut services = HashMap::from([
            (
                failing_pid,
                ManagedService {
                    child: failing,
                    workspace_id: "fixture-a".to_string(),
                    script: "failing".to_string(),
                    started_at: now(),
                    state: ManagedServiceState::Running,
                },
            ),
            (
                removable_pid,
                ManagedService {
                    child: removable,
                    workspace_id: "fixture-a".to_string(),
                    script: "removable".to_string(),
                    started_at: now(),
                    state: ManagedServiceState::Running,
                },
            ),
            (
                other_pid,
                ManagedService {
                    child: other,
                    workspace_id: "fixture-b".to_string(),
                    script: "other".to_string(),
                    started_at: now(),
                    state: ManagedServiceState::Running,
                },
            ),
        ]);

        let error = stop_workspace_services_with(&mut services, "fixture-a", |service| {
            if service.script == "failing" {
                Err("controlled termination failure".to_string())
            } else {
                terminate_service(service)
            }
        })
        .expect_err("failed stop must keep removal from succeeding");

        assert!(error.contains("remains listed as orphaned"));
        assert_eq!(
            services
                .get(&failing_pid)
                .expect("failed process remains tracked")
                .state,
            ManagedServiceState::Orphaned
        );
        assert!(!services.contains_key(&removable_pid));
        assert!(services.contains_key(&other_pid));

        stop_managed_service_with(&mut services, failing_pid, terminate_service)
            .expect("retry orphan stop");
        stop_managed_service_with(&mut services, other_pid, terminate_service)
            .expect("clean up other workspace fixture");
        assert!(services.is_empty());
    }

    #[test]
    fn failed_stop_keeps_the_service_visible_and_retryable() {
        let child = spawn_managed_service_fixture("hold");
        let pid = child.id();
        let service = ManagedService {
            child,
            workspace_id: "fixture-workspace".to_string(),
            script: "fixture-hold".to_string(),
            started_at: now(),
            state: ManagedServiceState::Running,
        };
        let mut services = HashMap::from([(pid, service)]);

        let error = stop_managed_service_with(&mut services, pid, |_| {
            Err("controlled termination failure".to_string())
        })
        .expect_err("the controlled stop should fail");
        assert!(error.contains("remains listed as orphaned"));

        let (visible, finished) = reap_finished_services(&mut services);
        assert!(finished.is_empty());
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].state, ManagedServiceState::Orphaned);
        assert!(forget_orphaned_service(&mut services, pid)
            .expect_err("live orphan must not be dismissed")
            .contains("still running"));

        stop_managed_service_with(&mut services, pid, terminate_service)
            .expect("retry should stop the fixture");
        assert!(services.is_empty());
    }

    #[test]
    fn dismisses_an_orphan_record_only_after_its_process_exits() {
        let mut child = spawn_managed_service_fixture("exit");
        let pid = child.id();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if child.try_wait().expect("check fixture exit").is_some() {
                break;
            }
            assert!(Instant::now() < deadline, "fixture did not exit in time");
            std::thread::sleep(Duration::from_millis(10));
        }
        let service = ManagedService {
            child,
            workspace_id: "fixture-workspace".to_string(),
            script: "fixture-exit".to_string(),
            started_at: now(),
            state: ManagedServiceState::Orphaned,
        };
        let mut services = HashMap::from([(pid, service)]);

        forget_orphaned_service(&mut services, pid).expect("dismiss exited orphan record");

        assert!(services.is_empty());
    }

    #[test]
    fn shutdown_stops_managed_service_fixtures() {
        let child = spawn_managed_service_fixture("hold");
        let pid = child.id();
        let service = ManagedService {
            child,
            workspace_id: "fixture-workspace".to_string(),
            script: "fixture-hold".to_string(),
            started_at: now(),
            state: ManagedServiceState::Running,
        };
        let mut services = HashMap::from([(pid, service)]);

        stop_services_for_shutdown(&mut services);

        assert!(services.is_empty());
    }

    #[test]
    fn failed_shutdown_retains_orphan_state_for_logging() {
        let child = spawn_managed_service_fixture("hold");
        let pid = child.id();
        let service = ManagedService {
            child,
            workspace_id: "fixture-workspace".to_string(),
            script: "fixture-hold".to_string(),
            started_at: now(),
            state: ManagedServiceState::Running,
        };
        let mut services = HashMap::from([(pid, service)]);

        let orphaned = stop_services_for_shutdown_with(&mut services, |_| {
            Err("controlled shutdown failure".to_string())
        });

        assert_eq!(orphaned, vec![(pid, "controlled shutdown failure".to_string())]);
        let (visible, finished) = reap_finished_services(&mut services);
        assert!(finished.is_empty());
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].state, ManagedServiceState::Orphaned);
        stop_managed_service_with(&mut services, pid, terminate_service)
            .expect("cleanup after failure-path test");
    }

    #[test]
    fn rejects_sensitive_and_escaping_paths() {
        let root = temp_root();
        std::fs::create_dir_all(root.join("src")).expect("create fixture");
        std::fs::write(root.join("src/main.ts"), "export const value = 1;\n")
            .expect("write fixture");
        std::fs::write(root.join(".env"), "TOKEN=secret\n").expect("write fixture");

        assert!(read_source_file(&root, ".env").is_err());
        assert!(read_source_file(&root, "node_modules/pkg/index.js").is_err());
        assert!(read_source_file(&root, "../outside.txt").is_err());
        assert!(read_source_file(&root, "/etc/passwd").is_err());

        let file = read_source_file(&root, "src/main.ts").expect("read source");
        assert_eq!(file.path, "src/main.ts");
        assert!(file.content.contains("export const value"));
        assert_eq!(file.size, file.content.len() as u64);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_a_directory_link_that_escapes_the_project_root() {
        let root = temp_root();
        let outside = temp_root();
        std::fs::create_dir_all(&root).expect("create project fixture");
        std::fs::create_dir_all(&outside).expect("create external fixture");
        std::fs::write(outside.join("secret.ts"), "export const token = 'secret';\n")
            .expect("write external file");
        create_directory_link(&root.join("linked"), &outside)
            .expect("create external directory link");

        let result = read_source_file(&root, "linked/secret.ts");
        assert!(
            result.is_err(),
            "a canonical path outside the project root must be rejected"
        );

        std::fs::remove_dir_all(root).expect("remove project fixture");
        std::fs::remove_dir_all(outside).expect("remove external fixture");
    }

    #[test]
    fn resolves_open_locations_inside_the_project_root_only() {
        let root = temp_root();
        std::fs::create_dir_all(root.join("src")).expect("create fixture");
        std::fs::write(root.join("src/main.ts"), "export const value = 1;\n")
            .expect("write fixture");

        let (absolute, relative) =
            resolve_project_location(&root, "src/main.ts").expect("resolve existing file");
        assert_eq!(relative, "src/main.ts");
        assert!(absolute.ends_with(Path::new("src").join("main.ts")));

        let (deleted, relative) =
            resolve_project_location(&root, "src/deleted.ts").expect("resolve deleted file path");
        assert_eq!(relative, "src/deleted.ts");
        assert!(deleted.ends_with(Path::new("src").join("deleted.ts")));

        for unsafe_path in [
            "",
            "../outside.txt",
            "src/../../escape.ts",
            "/etc/passwd",
            "src/\0bad.ts",
        ] {
            assert!(
                resolve_project_location(&root, unsafe_path).is_err(),
                "unsafe location should be rejected: {unsafe_path:?}"
            );
        }
        #[cfg(windows)]
        assert!(resolve_project_location(&root, "C:\\Windows\\win.ini").is_err());

        let outside = temp_root();
        std::fs::create_dir_all(&outside).expect("create outside fixture");
        create_directory_link(&root.join("linked"), &outside).expect("create external link");
        assert!(resolve_project_location(&root, "linked/file.ts").is_err());

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn blocks_sensitive_and_escaping_diff_paths() {
        let root = temp_root();
        std::fs::create_dir_all(root.join("src")).expect("create fixture");
        std::fs::write(root.join(".env"), "TOKEN=secret\n").expect("write fixture");
        std::fs::write(root.join("src/main.ts"), "export const value = 1;\n")
            .expect("write fixture");

        assert!(collect_project_diff(&root, ".env").is_err());
        assert!(collect_project_diff(&root, "node_modules/pkg/index.js").is_err());
        assert!(collect_project_diff(&root, "../outside.txt").is_err());
        assert!(collect_project_diff(&root, "/etc/passwd").is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn collects_a_diff_for_a_project_repository() {
        let available = Command::new("git")
            .arg("--version")
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false);
        if !available {
            return;
        }
        let root = temp_root();
        std::fs::create_dir_all(root.join("src")).expect("create fixture");
        let run = |args: &[&str]| {
            assert!(Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(args)
                .output()
                .expect("run git fixture")
                .status
                .success());
        };
        run(&["init", "-q"]);
        run(&["config", "user.email", "test@example.com"]);
        run(&["config", "user.name", "Developaa Test"]);
        run(&["config", "core.autocrlf", "false"]);
        std::fs::write(root.join("src/main.ts"), "const value = 1;\n").expect("write base");
        run(&["add", "."]);
        run(&["commit", "-qm", "initial"]);
        std::fs::write(root.join("src/main.ts"), "const value = 2;\n").expect("write change");

        let diff = collect_project_diff(&root, "src/main.ts").expect("collect diff");
        assert_eq!(diff.path, "src/main.ts");
        assert_eq!(diff.sections.len(), 1);
        assert_eq!(diff.sections[0].kind, "unstaged");
        assert!(diff.sections[0].diff.contains("+const value = 2;"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    fn create_directory_link(link: &Path, target: &Path) -> std::result::Result<(), String> {
        std::os::unix::fs::symlink(target, link).map_err(|error| error.to_string())
    }

    #[cfg(windows)]
    fn create_directory_link(link: &Path, target: &Path) -> std::result::Result<(), String> {
        let output = Command::new("cmd.exe")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(link)
            .arg(target)
            .output()
            .map_err(|error| format!("could not create directory junction: {error}"))?;
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).into_owned())
        }
    }
}

#[cfg(test)]
mod log_export_tests {
    use super::*;

    fn fixture_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "developaa-{label}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&path).expect("create log export fixture");
        path
    }

    #[test]
    fn sanitizes_named_and_quoted_credentials_and_connection_urls() {
        let source = [
            r#"{"password":"hunter2","note":"keep"}"#,
            "Authorization: Bearer abc.def.ghi",
            "aws_access_key_id = AKIAIOSFODNN7EXAMPLE",
            "aws_secret_access_key=wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            "postgres://developer:supersecret@localhost:5432/app",
            "api_key: plainvalue",
            "token = abc123",
            "session_id=session-secret",
            "harmless line",
        ]
        .join("\n");

        let (content, redacted, included, omitted) = sanitize_log_tail(&source);

        assert_eq!(included, 9);
        assert_eq!(omitted, 0);
        assert_eq!(redacted, 8);
        assert!(content.contains(r#""password":"[REDACTED]""#));
        assert!(content.contains(r#""note":"keep""#));
        assert!(content.contains("postgres://[REDACTED]@localhost:5432/app"));
        assert!(content.contains("harmless line"));
        for secret in [
            "hunter2",
            "abc.def.ghi",
            "AKIAIOSFODNN7EXAMPLE",
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            "supersecret",
            "plainvalue",
            "abc123",
            "session-secret",
        ] {
            assert!(
                !content.contains(secret),
                "exported log still contains unredacted sensitive content"
            );
        }
    }

    #[test]
    fn keeps_a_bounded_tail_and_reports_omitted_lines() {
        let source = (0..3_000)
            .map(|index| format!("line {index:04} {}", "x".repeat(96)))
            .collect::<Vec<_>>()
            .join("\n");

        let (content, redacted, included, omitted) = sanitize_log_tail(&source);

        assert_eq!(redacted, 0);
        assert_eq!(included + omitted, 3_000);
        assert!(omitted > 0);
        assert!(content.len() <= MAX_LOG_EXPORT_BYTES);
        assert!(content.starts_with(&format!(
            "[{omitted} earlier or oversized log lines omitted]\n"
        )));
        assert!(content.contains("line 2999 "));
        assert!(!content.contains("line 0000 "));
    }

    #[test]
    fn skips_oversized_lines_without_hiding_neighboring_logs() {
        let source = format!(
            "line one\n{}\nline three",
            "x".repeat(MAX_LOG_LINE_BYTES + 1)
        );

        let (content, _, included, omitted) = sanitize_log_tail(&source);

        assert_eq!(included, 2);
        assert_eq!(omitted, 1);
        assert!(content.starts_with("[1 earlier or oversized log lines omitted]\n"));
        assert!(content.contains("line one\n"));
        assert!(content.contains("line three\n"));
        assert!(!content.contains(&"x".repeat(MAX_LOG_LINE_BYTES)));
    }

    #[test]
    fn prepares_a_sanitized_preview_from_the_latest_log_file() {
        let root = fixture_dir("log-preview");
        let logs = root.join("logs");
        std::fs::create_dir_all(&logs).expect("create log directory");
        std::fs::write(
            logs.join("developaa.log.2026-12-13"),
            "password = topsecret\nINFO ready\n",
        )
        .expect("write log fixture");

        let (content, preview) = prepare_log_export(&logs).expect("prepare log preview");

        assert_eq!(preview.file_name, "developaa.log.2026-12-13");
        assert_eq!(preview.included_lines, 2);
        assert_eq!(preview.omitted_lines, 0);
        assert_eq!(preview.redacted_values, 1);
        assert_eq!(preview.included_size_bytes, content.len());
        assert_eq!(preview.snapshot_id.len(), 36);
        assert!(content.contains("password = [REDACTED]"));
        assert!(!content.contains("topsecret"));

        std::fs::remove_dir_all(root).expect("remove log preview fixture");
    }

    #[test]
    fn rejects_existing_files_and_destinations_inside_the_log_directory() {
        let root = fixture_dir("log-destination");
        let logs = root.join("logs");
        let exports = root.join("exports");
        std::fs::create_dir_all(&logs).expect("create log directory");
        std::fs::create_dir_all(&exports).expect("create export directory");
        let existing = exports.join("existing.log");
        std::fs::write(&existing, "keep").expect("write existing destination");

        let inside_error = validate_log_export_destination(&logs, &logs.join("new.log"))
            .expect_err("log directory destinations must be rejected");
        assert!(inside_error.contains("outside the Developaa log directory"));

        let existing_error = validate_log_export_destination(&logs, &existing)
            .expect_err("existing destinations must not be overwritten");
        assert!(existing_error.contains("existing files are not overwritten"));

        validate_log_export_destination(&logs, &exports.join("new.log"))
            .expect("a new destination outside the log directory is allowed");

        std::fs::remove_dir_all(root).expect("remove log destination fixture");
    }

    #[test]
    fn plugin_audit_export_refuses_existing_files_and_app_data() {
        let root = fixture_dir("plugin-audit-destination");
        let data = root.join("data");
        let exports = root.join("exports");
        std::fs::create_dir_all(&data).expect("create data directory");
        std::fs::create_dir_all(&exports).expect("create export directory");
        let existing = exports.join("existing.jsonl");
        std::fs::write(&existing, "keep").expect("write existing destination");

        let inside_error =
            validate_new_export_destination(&data, &data.join("audit.jsonl"), "application data")
                .expect_err("application-data destinations must be rejected");
        assert!(inside_error.contains("outside the Developaa application data directory"));

        let existing_error =
            validate_new_export_destination(&data, &existing, "application data")
                .expect_err("existing destinations must not be overwritten");
        assert!(existing_error.contains("existing files are not overwritten"));

        let target = validate_new_export_destination(
            &data,
            &exports.join("new.jsonl"),
            "application data",
        )
        .expect("a new destination outside application data is allowed");
        assert_eq!(target.file_name().and_then(|name| name.to_str()), Some("new.jsonl"));

        std::fs::remove_dir_all(root).expect("remove plugin audit destination fixture");
    }

    #[test]
    fn sbom_export_writes_new_cyclonedx_json_and_refuses_reuse() {
        let root = fixture_dir("sbom-export");
        let target = root.join("demo.cdx.json");
        let document = developaa_core::cyclonedx_sbom("demo", &[], &[]);
        let content = serde_json::to_string_pretty(&document).expect("serialize SBOM");

        write_new_export(&target, content.as_bytes(), "SBOM").expect("write SBOM export");
        let saved = std::fs::read_to_string(&target).expect("read SBOM export");
        assert_eq!(saved, content);
        let parsed: serde_json::Value = serde_json::from_str(&saved).expect("valid SBOM JSON");
        assert_eq!(parsed["bomFormat"], "CycloneDX");
        assert_eq!(parsed["specVersion"], "1.5");

        let error = write_new_export(&target, content.as_bytes(), "SBOM")
            .expect_err("existing SBOM exports must not be overwritten");
        assert!(error.contains("Could not create SBOM export"));
        assert_eq!(
            std::fs::read_to_string(&target).expect("read existing SBOM"),
            content
        );

        std::fs::remove_dir_all(root).expect("remove SBOM fixture");
    }
}

#[cfg(test)]
mod adapter_e2e_tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread::JoinHandle;

    fn http_fixture_response(
        declared_length: usize,
        response_body: Option<Vec<u8>>,
    ) -> (String, JoinHandle<Vec<u8>>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind HTTP fixture");
        let address = listener.local_addr().expect("read HTTP fixture address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept HTTP request");
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .expect("set HTTP fixture timeout");
            let mut request = Vec::new();
            let mut byte = [0_u8; 1];
            while !request.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).expect("read HTTP headers");
                request.push(byte[0]);
            }

            let response_header = format!(
                "HTTP/1.1 201 Created\r\nContent-Length: {declared_length}\r\nConnection: close\r\n\r\n",
            );
            let _ = stream.write_all(response_header.as_bytes());
            if let Some(response_body) = response_body {
                let _ = stream.write_all(&response_body);
            }
            request
        });
        (format!("http://{address}/fixture"), server)
    }

    fn http_fixture(response_body: Vec<u8>) -> (String, JoinHandle<Vec<u8>>) {
        http_fixture_response(response_body.len(), Some(response_body))
    }

    #[tokio::test(flavor = "current_thread")]
    async fn http_adapter_sends_a_request_and_returns_the_controlled_response() {
        let (url, server) = http_fixture(br#"{"fixture":true}"#.to_vec());
        let response = execute_http_request(
            "GET".into(),
            url,
            vec![("x-fixture".into(), "  m2  ".into())],
            None,
        )
        .await
        .expect("send HTTP request to local fixture");

        assert_eq!(response.status, 201);
        assert_eq!(response.status_text, "Created");
        assert_eq!(response.body, r#"{"fixture":true}"#);
        let request = String::from_utf8(server.join().expect("HTTP fixture thread"))
            .expect("HTTP request is UTF-8");
        assert!(request.starts_with("GET /fixture HTTP/1.1\r\n"));
        assert!(request.to_ascii_lowercase().contains("x-fixture: m2\r\n"));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn http_adapter_rejects_unsupported_targets_and_oversized_bodies() {
        let scheme_error =
            execute_http_request("GET".into(), "file:///etc/passwd".into(), vec![], None)
                .await
                .expect_err("non-HTTP scheme must be rejected");
        assert!(scheme_error.contains("Only HTTP and HTTPS"));

        let method_error =
            execute_http_request("TRACE".into(), "http://127.0.0.1:1/".into(), vec![], None)
                .await
                .expect_err("unsupported method must be rejected before connecting");
        assert!(method_error.contains("Supported methods"));

        let body_error = execute_http_request(
            "POST".into(),
            "http://127.0.0.1:1/".into(),
            vec![],
            Some("x".repeat(1_048_577)),
        )
        .await
        .expect_err("request body over 1 MB must be rejected");
        assert!(body_error.contains("1 MB limit"));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn http_adapter_rejects_responses_over_the_display_limit() {
        // Declare the oversized body but do not send it: the adapter rejects on
        // Content-Length, and writing a body the client will not read can block
        // the fixture thread indefinitely on macOS.
        let (url, server) = http_fixture_response(5 * 1_048_576 + 1, None);
        let error = execute_http_request("GET".into(), url, vec![], None)
            .await
            .expect_err("response over 5 MB must not be returned");
        assert!(error.contains("5 MB display limit"));
        let _ = server.join().expect("HTTP fixture thread");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn http_response_reader_enforces_the_caller_limit() {
        let (url, server) = http_fixture_response(1025, None);
        let response = reqwest::get(url).await.expect("fixture response");
        let error = read_response_body(response, 1024, "1 KB test")
            .await
            .expect_err("responses above the caller limit must be rejected");
        assert!(error.contains("1 KB test limit"));
        let _ = server.join().expect("HTTP fixture thread");
    }

    #[tokio::test(flavor = "current_thread")]
    #[ignore = "runs against the ephemeral PostgreSQL service in M2 CI"]
    async fn postgres_adapter_reads_metadata_and_rows_without_writes() {
        use sqlx::{Connection, Executor};

        let connection_url = std::env::var("DATABASE_URL").expect("CI PostgreSQL URL");
        let (scheme, rest) = connection_url.split_once("://").expect("scheme in CI URL");
        let (authority, database_path) = rest
            .split_once('/')
            .map(|(authority, path)| (authority, format!("/{path}")))
            .expect("database path in CI URL");
        let (userinfo, host) = authority
            .rsplit_once('@')
            .expect("credentials in CI URL");
        let (username, password) = userinfo.split_once(':').expect("password in CI URL");
        let profile = developaa_database::DatabaseConnectionProfile {
            id: "ci_profile".to_string(),
            name: "CI PostgreSQL".to_string(),
            driver: developaa_database::DatabaseDriver::PostgreSql,
            url: format!("{scheme}://{username}@{host}{database_path}"),
        };
        developaa_database::validate_profile(&profile).expect("passwordless profile is valid");
        let resolved_url = developaa_database::resolve_connection_url(&profile, Some(password))
            .expect("credential-store password resolves into the connection URL");
        let mut setup = sqlx::PgConnection::connect(&connection_url)
            .await
            .expect("connect to fixture PostgreSQL");
        setup
            .execute("DROP TABLE IF EXISTS developaa_m2_fixture")
            .await
            .expect("remove stale fixture table");
        setup
            .execute("CREATE TABLE developaa_m2_fixture (value integer NOT NULL)")
            .await
            .expect("create fixture table");
        setup
            .execute("INSERT INTO developaa_m2_fixture(value) VALUES (7), (11)")
            .await
            .expect("seed fixture table");

        let schema = super::database::fetch_schema(
            &resolved_url,
            developaa_database::DatabaseDriver::PostgreSql,
        )
        .await
        .expect("inspect fixture schema");
        let fixture_table = schema
            .namespaces
            .iter()
            .flat_map(|namespace| namespace.tables.iter())
            .find(|table| table.name == "developaa_m2_fixture")
            .expect("fixture table in schema snapshot");
        assert_eq!(fixture_table.kind, "table");
        assert!(fixture_table
            .columns
            .iter()
            .any(|column| column.name == "value" && column.data_type == "integer"));

        let result = super::database::execute_postgres_query(
            &resolved_url,
            "SELECT value FROM developaa_m2_fixture ORDER BY value",
        )
        .await
        .expect("read fixture rows through adapter");
        assert_eq!(result.columns, vec!["value".to_string()]);
        assert_eq!(result.rows, [vec!["7".to_string()], vec!["11".to_string()]]);
        assert!(!result.truncated);

        let write_error = developaa_database::validate_read_only_query(
            "DELETE FROM developaa_m2_fixture",
        )
        .expect_err("write statement must be rejected by the keyword gate");
        assert!(write_error.contains("Only SELECT, WITH, and EXPLAIN"));
        let multi_error = developaa_database::validate_single_statement(
            "SELECT 1; DELETE FROM developaa_m2_fixture",
            developaa_database::DatabaseDriver::PostgreSql,
        )
        .expect_err("multiple statements must be rejected");
        assert!(multi_error.contains("one SQL statement"));
        let transaction_error = super::database::execute_postgres_query(
            &resolved_url,
            "DELETE FROM developaa_m2_fixture",
        )
        .await
        .expect_err("read-only transaction must reject writes");
        assert!(transaction_error.contains("read-only") || transaction_error.contains("DELETE"));
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM developaa_m2_fixture")
            .fetch_one(&mut setup)
            .await
            .expect("verify fixture remains unchanged");
        assert_eq!(count, 2);

        struct FixedSecretStore(String);
        impl api::SecretStore for FixedSecretStore {
            fn set(&self, _account: &str, _value: &str) -> Result<(), String> {
                Ok(())
            }
            fn get(&self, _account: &str) -> Result<Option<String>, String> {
                Ok(Some(self.0.clone()))
            }
            fn delete(&self, _account: &str) -> Result<(), String> {
                Ok(())
            }
        }

        let cancel_dir = tempfile::tempdir().expect("cancellation temp dir");
        let cancel_project = cancel_dir.path().join("cancel-app");
        std::fs::create_dir_all(&cancel_project).expect("cancel project dir");
        let core = Core::open(cancel_dir.path().join("data")).expect("cancellation core");
        let workspace = core
            .register_workspace(developaa_protocol::methods::WorkspaceRegisterParams {
                workspace_id: WorkspaceId::new(),
                path: cancel_project.to_string_lossy().to_string(),
                ide: None,
                language: None,
                framework: None,
            })
            .await
            .expect("register cancellation workspace");
        let secrets: Arc<dyn api::SecretStore> = Arc::new(FixedSecretStore(password.to_string()));
        database::save_workspace(&core, &secrets, &workspace.id, vec![profile.clone()])
            .await
            .expect("save cancellation profile");
        let cancellation = database::QueryCancellation::new();
        let query_future = database::run_query(
            &core,
            &secrets,
            &workspace.id,
            &profile.id,
            "SELECT pg_sleep(10)",
            &cancellation,
        );
        let cancel_future = async {
            let pid = loop {
                if let Some(pid) =
                    cancellation.active_backend_pid(workspace.id.as_str(), &profile.id)
                {
                    break pid;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            };
            let wait_active = async {
                loop {
                    let active: bool = sqlx::query_scalar(
                        "SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE pid = $1 AND state = 'active' AND query LIKE '%pg_sleep%')",
                    )
                    .bind(pid)
                    .fetch_one(&mut setup)
                    .await
                    .expect("check active query");
                    if active {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            };
            tokio::time::timeout(std::time::Duration::from_secs(5), wait_active)
                .await
                .expect("sleeping query becomes active");
            database::cancel_query(&core, &secrets, &workspace.id, &profile.id, &cancellation).await
        };
        let (outcome, cancel_outcome) = tokio::time::timeout(
            std::time::Duration::from_secs(8),
            async { tokio::join!(query_future, cancel_future) },
        )
        .await
        .expect("cancelled query returns promptly");
        assert!(cancel_outcome.expect("cancel command succeeds").requested);
        let outcome = outcome.expect("cancelled query returns an outcome");
        assert!(outcome.cancelled);
        assert!(outcome.result.is_none());
        assert!(outcome.error.is_none());
        assert_eq!(outcome.state.history.len(), 1);
        assert_eq!(
            outcome.state.history[0].status,
            developaa_database::DatabaseHistoryStatus::Cancelled
        );
        assert!(outcome.state.history[0].error.is_none());
        assert!(outcome.state.history[0].row_count.is_none());

        setup
            .execute("DROP TABLE developaa_m2_fixture")
            .await
            .expect("remove fixture table");
    }

    #[tokio::test(flavor = "current_thread")]
    #[ignore = "runs against the disposable MySQL service in CI"]
    async fn mysql_adapter_reads_metadata_rows_and_cancels_without_writes() {
        use sqlx::{Connection, Executor};

        let connection_url = std::env::var("MYSQL_DATABASE_URL").expect("CI MySQL URL");
        let (scheme, rest) = connection_url.split_once("://").expect("scheme in CI URL");
        let (authority, database_path) = rest
            .split_once('/')
            .map(|(authority, path)| (authority, format!("/{path}")))
            .expect("database path in CI URL");
        let (userinfo, host) = authority
            .rsplit_once('@')
            .expect("credentials in CI URL");
        let (username, password) = userinfo.split_once(':').expect("password in CI URL");
        let profile = developaa_database::DatabaseConnectionProfile {
            id: "ci_mysql_profile".to_string(),
            name: "CI MySQL".to_string(),
            driver: developaa_database::DatabaseDriver::MySql,
            url: format!("{scheme}://{username}@{host}{database_path}"),
        };
        developaa_database::validate_profile(&profile).expect("passwordless profile is valid");
        let resolved_url = developaa_database::resolve_connection_url(&profile, Some(password))
            .expect("credential-store password resolves into the connection URL");
        let mut setup = sqlx::MySqlConnection::connect(&connection_url)
            .await
            .expect("connect to fixture MySQL");
        setup
            .execute("DROP TABLE IF EXISTS developaa_m2_fixture")
            .await
            .expect("remove stale fixture table");
        setup
            .execute(
                "CREATE TABLE developaa_m2_fixture (id INT NOT NULL, payload VARBINARY(8) NOT NULL, label VARCHAR(32) NULL)",
            )
            .await
            .expect("create fixture table");
        setup
            .execute(
                "INSERT INTO developaa_m2_fixture (id, payload, label) VALUES (1, X'00FF', 'first'), (2, X'616263', NULL)",
            )
            .await
            .expect("seed fixture table");

        let schema = super::database::fetch_schema(
            &resolved_url,
            developaa_database::DatabaseDriver::MySql,
        )
        .await
        .expect("inspect fixture MySQL schema");
        let fixture_table = schema
            .namespaces
            .iter()
            .flat_map(|namespace| namespace.tables.iter())
            .find(|table| table.name == "developaa_m2_fixture")
            .expect("fixture table in schema snapshot");
        assert_eq!(fixture_table.kind, "table");
        assert!(fixture_table
            .columns
            .iter()
            .any(|column| column.name == "id"
                && column.data_type.to_ascii_lowercase().contains("int")));
        assert!(fixture_table.columns.iter().any(|column| {
            column.name == "payload"
                && column
                    .data_type
                    .to_ascii_lowercase()
                    .contains("varbinary")
        }));

        let result = super::database::execute_mysql_query(
            &resolved_url,
            "SELECT id, payload, label FROM developaa_m2_fixture ORDER BY id",
        )
        .await
        .expect("read fixture rows through MySQL adapter");
        assert_eq!(
            result.columns,
            vec![
                "id".to_string(),
                "payload".to_string(),
                "label".to_string()
            ]
        );
        assert_eq!(
            result.rows,
            [
                vec![
                    "1".to_string(),
                    "0x00ff".to_string(),
                    "first".to_string()
                ],
                vec!["2".to_string(), "0x616263".to_string(), "NULL".to_string()],
            ]
        );
        assert!(!result.truncated);

        let write_error = developaa_database::validate_read_only_query(
            "DELETE FROM developaa_m2_fixture",
        )
        .expect_err("write statement must be rejected by the keyword gate");
        assert!(write_error.contains("Only SELECT, WITH, and EXPLAIN"));
        let multi_error = developaa_database::validate_single_statement(
            "SELECT 1; DELETE FROM developaa_m2_fixture",
            developaa_database::DatabaseDriver::MySql,
        )
        .expect_err("multiple statements must be rejected");
        assert!(multi_error.contains("one SQL statement"));
        let outfile_error = developaa_database::validate_single_statement(
            "SELECT * FROM developaa_m2_fixture INTO OUTFILE '/tmp/developaa-fixture'",
            developaa_database::DatabaseDriver::MySql,
        )
        .expect_err("SELECT INTO OUTFILE must be rejected");
        assert!(outfile_error.contains("INTO OUTFILE"));

        sqlx::raw_sql("START TRANSACTION READ ONLY")
            .execute(&mut setup)
            .await
            .expect("read-only transaction starts");
        let transaction_error = sqlx::raw_sql(
            "INSERT INTO developaa_m2_fixture (id, payload) VALUES (3, X'00')",
        )
        .execute(&mut setup)
        .await
        .expect_err("read-only transaction must reject writes");
        let transaction_message = transaction_error.to_string().to_ascii_lowercase();
        assert!(
            transaction_message.contains("read-only") || transaction_message.contains("read only"),
            "unexpected read-only transaction error: {transaction_error}"
        );
        sqlx::raw_sql("ROLLBACK")
            .execute(&mut setup)
            .await
            .expect("read-only transaction rolls back");
        let query_error = super::database::execute_mysql_query(
            &resolved_url,
            "DELETE FROM developaa_m2_fixture",
        )
        .await
        .expect_err("the adapter's read-only transaction rejects writes");
        let query_message = query_error.to_ascii_lowercase();
        assert!(
            query_message.contains("read-only") || query_message.contains("read only"),
            "unexpected adapter write error: {query_error}"
        );
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM developaa_m2_fixture")
            .fetch_one(&mut setup)
            .await
            .expect("verify fixture remains unchanged");
        assert_eq!(count, 2);

        struct FixedSecretStore(String);
        impl api::SecretStore for FixedSecretStore {
            fn set(&self, _account: &str, _value: &str) -> Result<(), String> {
                Ok(())
            }
            fn get(&self, _account: &str) -> Result<Option<String>, String> {
                Ok(Some(self.0.clone()))
            }
            fn delete(&self, _account: &str) -> Result<(), String> {
                Ok(())
            }
        }

        let cancel_dir = tempfile::tempdir().expect("cancellation temp dir");
        let cancel_project = cancel_dir.path().join("cancel-app");
        std::fs::create_dir_all(&cancel_project).expect("cancel project dir");
        let core = Core::open(cancel_dir.path().join("data")).expect("cancellation core");
        let workspace = core
            .register_workspace(developaa_protocol::methods::WorkspaceRegisterParams {
                workspace_id: WorkspaceId::new(),
                path: cancel_project.to_string_lossy().to_string(),
                ide: None,
                language: None,
                framework: None,
            })
            .await
            .expect("register cancellation workspace");
        let secrets: Arc<dyn api::SecretStore> = Arc::new(FixedSecretStore(password.to_string()));
        database::save_workspace(&core, &secrets, &workspace.id, vec![profile.clone()])
            .await
            .expect("save cancellation profile");
        let cancellation = database::QueryCancellation::new();
        // MySQL returns a normal row `1` when KILL QUERY interrupts a query
        // that only sleeps; embedding SLEEP in a table query makes it surface
        // error 1317 so the adapter's cancellation classification is exercised.
        let query_future = database::run_query(
            &core,
            &secrets,
            &workspace.id,
            &profile.id,
            "SELECT 1 FROM developaa_m2_fixture WHERE SLEEP(10) = 0",
            &cancellation,
        );
        let cancel_future = async {
            let connection_id = loop {
                if let Some(connection_id) =
                    cancellation.active_mysql_connection_id(workspace.id.as_str(), &profile.id)
                {
                    break connection_id;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            };
            let connection_id = i64::try_from(connection_id).expect("connection id fits in i64");
            let wait_active = async {
                loop {
                    let active: i64 = sqlx::query_scalar(
                        "SELECT COUNT(*) FROM information_schema.processlist WHERE id = ? AND UPPER(COALESCE(info, '')) LIKE '%SLEEP%'",
                    )
                    .bind(connection_id)
                    .fetch_one(&mut setup)
                    .await
                    .expect("check active MySQL query");
                    if active > 0 {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            };
            tokio::time::timeout(std::time::Duration::from_secs(5), wait_active)
                .await
                .expect("sleeping MySQL query becomes active");
            database::cancel_query(&core, &secrets, &workspace.id, &profile.id, &cancellation).await
        };
        let (outcome, cancel_outcome) = tokio::time::timeout(
            std::time::Duration::from_secs(8),
            async { tokio::join!(query_future, cancel_future) },
        )
        .await
        .expect("cancelled MySQL query returns promptly");
        assert!(cancel_outcome.expect("cancel command succeeds").requested);
        let outcome = outcome.expect("cancelled query returns an outcome");
        assert!(
            outcome.cancelled,
            "expected a cancelled outcome, got result={}, error={:?}",
            outcome.result.is_some(),
            outcome.error
        );
        assert!(outcome.result.is_none());
        assert!(outcome.error.is_none());
        assert_eq!(outcome.state.history.len(), 1);
        assert_eq!(
            outcome.state.history[0].status,
            developaa_database::DatabaseHistoryStatus::Cancelled
        );
        assert!(outcome.state.history[0].error.is_none());
        assert!(outcome.state.history[0].row_count.is_none());

        setup
            .execute("DROP TABLE developaa_m2_fixture")
            .await
            .expect("remove fixture table");
    }
}

#[cfg(test)]
mod api_command_tests {
    use std::collections::BTreeMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread::JoinHandle;

    use developaa_api::{
        ApiAuth, ApiCollection, ApiEnvironment, ApiEnvironmentVariable, ApiRequestSpec,
    };
    use developaa_core::Core;
    use developaa_protocol::methods::WorkspaceRegisterParams;
    use developaa_protocol::types::WorkspaceId;

    use super::api;
    use super::send_api_request_inner;

    #[derive(Default)]
    struct TestSecrets {
        values: Mutex<BTreeMap<String, String>>,
    }

    impl api::SecretStore for TestSecrets {
        fn set(&self, account: &str, value: &str) -> Result<(), String> {
            self.values
                .lock()
                .map_err(|_| "secret store lock".to_string())?
                .insert(account.to_string(), value.to_string());
            Ok(())
        }

        fn get(&self, account: &str) -> Result<Option<String>, String> {
            Ok(self
                .values
                .lock()
                .map_err(|_| "secret store lock".to_string())?
                .get(account)
                .cloned())
        }

        fn delete(&self, account: &str) -> Result<(), String> {
            self.values
                .lock()
                .map_err(|_| "secret store lock".to_string())?
                .remove(account);
            Ok(())
        }
    }

    fn fixture_server(body: &'static [u8]) -> (String, JoinHandle<Vec<u8>>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind fixture");
        let address = listener.local_addr().expect("fixture address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept fixture request");
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .expect("fixture timeout");
            let mut request = Vec::new();
            let mut byte = [0_u8; 1];
            while !request.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).expect("read fixture headers");
                request.push(byte[0]);
            }
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(header.as_bytes()).expect("write fixture header");
            stream.write_all(body).expect("write fixture body");
            request
        });
        (format!("http://{address}/fixture"), server)
    }

    #[tokio::test(flavor = "current_thread")]
    async fn api_send_resolves_secrets_and_records_redacted_history() {
        let directory = tempfile::tempdir().expect("temp dir");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");
        let core = Core::open(directory.path().join("data")).expect("core");
        let id = core
            .register_workspace(WorkspaceRegisterParams {
                workspace_id: WorkspaceId::new(),
                path: project_dir.to_string_lossy().to_string(),
                ide: None,
                language: None,
                framework: None,
            })
            .await
            .expect("register")
            .id;
        let store = Arc::new(TestSecrets::default());
        let secrets: Arc<dyn api::SecretStore> = store.clone();
        let environments = vec![ApiEnvironment {
            id: "env_1".to_string(),
            name: "Local".to_string(),
            variables: vec![ApiEnvironmentVariable {
                name: "TOKEN".to_string(),
                value: None,
                secret: true,
            }],
        }];
        api::save_workspace(&core, &secrets, &id, Vec::<ApiCollection>::new(), environments)
            .await
            .expect("save environment");
        api::set_environment_secret(&core, &secrets, &id, "env_1", "TOKEN", "secret-value")
            .await
            .expect("set secret");

        let (url, server) = fixture_server(br#"{"ok":true}"#);
        let request = ApiRequestSpec {
            method: "GET".to_string(),
            url: format!("{url}?access_token={{{{TOKEN}}}}"),
            headers: vec![],
            body: None,
            auth: ApiAuth::Bearer {
                variable: "TOKEN".to_string(),
            },
        };
        let result = send_api_request_inner(
            &core,
            &secrets,
            id.clone(),
            Some("env_1".to_string()),
            request.clone(),
            Some("Fixture request".to_string()),
        )
        .await
        .expect("send API request");
        let response = result.response.expect("response");
        assert_eq!(response.status, 200);
        assert_eq!(response.body, r#"{"ok":true}"#);
        assert!(result.error.is_none());
        assert_eq!(result.state.history.len(), 1);
        let entry = &result.state.history[0];
        assert!(!entry.url.contains("secret-value"));
        assert!(entry.url.contains("access_token=[REDACTED]"));
        assert_eq!(entry.status, Some(200));
        assert_eq!(entry.request_name.as_deref(), Some("Fixture request"));
        let stored = serde_json::to_string(&core.api_state(&id).await.expect("state"))
            .expect("serialize state");
        assert!(!stored.contains("secret-value"));
        let sent = String::from_utf8(server.join().expect("fixture thread"))
            .expect("fixture request UTF-8");
        assert!(sent
            .to_ascii_lowercase()
            .contains("authorization: bearer secret-value"));

        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind unused port");
        let address = listener.local_addr().expect("unused address");
        drop(listener);
        let failing = ApiRequestSpec {
            url: format!("http://{address}/fail?token={{{{TOKEN}}}}"),
            ..request.clone()
        };
        let result = send_api_request_inner(
            &core,
            &secrets,
            id.clone(),
            Some("env_1".to_string()),
            failing,
            None,
        )
        .await
        .expect("failed send returns an outcome");
        assert!(result.response.is_none());
        let error = result.error.expect("network error");
        assert!(!error.contains("secret-value"));
        assert_eq!(result.state.history.len(), 2);
        assert!(result.state.history[0].error.is_some());
        assert!(!result.state.history[0].url.contains("secret-value"));
        assert!(!result.state.history[0]
            .error
            .as_deref()
            .unwrap_or("")
            .contains("secret-value"));

        api::clear_environment_secret(&core, &secrets, &id, "env_1", "TOKEN")
            .await
            .expect("clear secret");
        let error = send_api_request_inner(
            &core,
            &secrets,
            id.clone(),
            Some("env_1".to_string()),
            request,
            None,
        )
        .await
        .expect_err("missing secret must be rejected");
        assert!(error.contains("not set in the operating system credential store"));
        assert_eq!(core.api_state(&id).await.expect("state").history.len(), 2);
    }

    #[test]
    fn bounded_api_import_reader_rejects_directories_and_missing_files() {
        let directory = tempfile::tempdir().expect("temp dir");
        let error = super::read_bounded_api_import(directory.path())
            .expect_err("directory is not an import file");
        assert!(error.contains("API import file"));
        let error = super::read_bounded_api_import(&directory.path().join("missing.json"))
            .expect_err("missing file");
        assert!(error.contains("Could not open"));
        let file = directory.path().join("import.json");
        std::fs::write(&file, b"{}").expect("write fixture");
        assert_eq!(
            super::read_bounded_api_import(&file).expect("read fixture"),
            b"{}"
        );
    }
}
