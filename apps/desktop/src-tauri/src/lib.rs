use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};

use developaa_common::paths;
use developaa_common::version::{PROTOCOL_VERSION, SERVER_VERSION};
use developaa_core::{open_core, Core};
use developaa_ipc::{IpcListener, IpcServer, IpcServerConfig};
use developaa_protocol::runtime::RuntimeInfo;
use developaa_protocol::types::{now, DashboardSnapshot, ProjectSnapshot, WorkspaceId};
use serde::Serialize;
use tauri::{Emitter, Manager, RunEvent, State};
use std::time::Instant;
use tokio::sync::watch;

struct DesktopState {
    core: Arc<Core>,
    server: Arc<IpcServer>,
    detail: RuntimeDetail,
    shutdown: Mutex<Option<watch::Sender<bool>>>,
    runtime_file: PathBuf,
    token: String,
    services: Mutex<HashMap<u32, ManagedService>>,
}

struct ManagedService {
    child: Child,
    workspace_id: String,
    script: String,
    started_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ManagedServiceInfo {
    pid: u32,
    workspace_id: String,
    script: String,
    started_at: String,
}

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
struct EnvironmentSnapshot {
    tools: Vec<EnvironmentTool>,
    scripts: Vec<EnvironmentScript>,
    manifests: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
struct EnvironmentTool {
    name: String,
    version: Option<String>,
    available: bool,
}

#[derive(Debug, Clone, Serialize)]
struct EnvironmentScript {
    name: String,
    command: String,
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DatabaseResult {
    columns: Vec<String>,
    rows: Vec<Vec<String>>,
    duration_ms: u128,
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
    let id = WorkspaceId::from_string(format!("local-{}", uuid::Uuid::new_v4()));
    state
        .core
        .register_workspace(developaa_protocol::methods::WorkspaceRegisterParams {
            workspace_id: id.clone(),
            path: root.to_string_lossy().into_owned(),
            ide: None,
            language: None,
            framework: None,
        })
        .await
        .map_err(|error| error.to_string())?;
    state.core.snapshot(&id).await.map_err(|error| error.to_string())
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
    let root = Path::new(&snapshot.project.root_path);
    let mut manifests = Vec::new();
    for name in ["package.json", "Cargo.toml", "pyproject.toml", "requirements.txt", "go.mod", "pom.xml", "build.gradle", "composer.json", "Gemfile", "docker-compose.yml", "compose.yaml", "Dockerfile"] {
        if root.join(name).is_file() { manifests.push(name.to_string()); }
    }
    let scripts = std::fs::read(root.join("package.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|json| json.get("scripts").and_then(serde_json::Value::as_object).cloned())
        .map(|items| items.into_iter().map(|(name, command)| EnvironmentScript { name, command: command.as_str().unwrap_or("").to_string() }).collect())
        .unwrap_or_default();
    let probes = [("Git", "git", "--version"), ("Node.js", "node", "--version"), ("npm", "npm", "--version"), ("Python", "python", "--version"), ("Rust", "rustc", "--version"), ("Docker", "docker", "--version")];
    let tools = probes.into_iter().map(|(name, executable, argument)| {
        let output = std::process::Command::new(executable).arg(argument).output().ok();
        let version = output.as_ref().filter(|result| result.status.success()).map(|result| String::from_utf8_lossy(&result.stdout).trim().to_string()).filter(|value| !value.is_empty());
        EnvironmentTool { name: name.to_string(), available: version.is_some(), version }
    }).collect();
    Ok(EnvironmentSnapshot { tools, scripts, manifests })
}

#[tauri::command]
async fn send_http_request(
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
    if response.content_length().is_some_and(|length| length > MAX_RESPONSE_BYTES as u64) {
        return Err("Response body exceeds the 5 MB display limit.".into());
    }
    use futures_util::StreamExt;
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| error.to_string())?;
        if bytes.len() + chunk.len() > MAX_RESPONSE_BYTES {
            return Err("Response body exceeds the 5 MB display limit.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(HttpResponse { status: status.as_u16(), status_text: status.canonical_reason().unwrap_or("").to_string(), duration_ms: started.elapsed().as_millis(), headers: response_headers, body: String::from_utf8_lossy(&bytes).into_owned() })
}

#[tauri::command]
async fn start_project_script(
    app: tauri::AppHandle,
    state: State<'_, DesktopState>,
    workspace_id: String,
    script: String,
) -> Result<u32, String> {
    let id = WorkspaceId::from_string(workspace_id.clone());
    let snapshot = state.core.snapshot(&id).await.map_err(|error| error.to_string())?;
    let root = Path::new(&snapshot.project.root_path).canonicalize().map_err(|error| error.to_string())?;
    let package_path = root.join("package.json");
    let package: serde_json::Value = serde_json::from_slice(&std::fs::read(package_path).map_err(|_| "Project has no readable package.json scripts.".to_string())?).map_err(|_| "Project package.json is invalid.".to_string())?;
    if script.is_empty() || !script.chars().all(|character| character.is_ascii_alphanumeric() || "_:-.".contains(character)) || package.get("scripts").and_then(|scripts| scripts.get(&script)).and_then(serde_json::Value::as_str).is_none() {
        return Err("That script is not defined in this project's package.json.".into());
    }
    #[cfg(windows)]
    let mut command = {
        let mut command = Command::new("cmd");
        command.args(["/C", "npm.cmd", "run", "--", &script]);
        command
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut command = Command::new("npm");
        command.args(["run", "--", &script]);
        command
    };
    command.current_dir(&root).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| format!("Could not start script: {error}"))?;
    let pid = child.id();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let started_at = now();
    let _ = app.emit("developaa://service", serde_json::json!({
        "type": "started",
        "pid": pid,
        "workspaceId": workspace_id,
        "script": script,
        "startedAt": started_at
    }));
    if let Some(stream) = stdout { spawn_service_reader(stream, app.clone(), pid, "stdout"); }
    if let Some(stream) = stderr { spawn_service_reader(stream, app.clone(), pid, "stderr"); }
    state.services.lock().map_err(|_| "Service manager is unavailable.".to_string())?.insert(pid, ManagedService {
        child,
        workspace_id,
        script,
        started_at,
    });
    Ok(pid)
}

fn spawn_service_reader<R: Read + Send + 'static>(stream: R, app: tauri::AppHandle, pid: u32, label: &'static str) {
    std::thread::spawn(move || {
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            let _ = app.emit("developaa://service", serde_json::json!({"type":"output","pid":pid,"stream":label,"line":line}));
        }
    });
}

#[tauri::command]
async fn stop_project_script(state: State<'_, DesktopState>, pid: u32) -> Result<(), String> {
    let mut services = state.services.lock().map_err(|_| "Service manager is unavailable.".to_string())?;
    let mut service = services.remove(&pid).ok_or_else(|| "This process is no longer managed by Developaa.".to_string())?;
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).status();
    }
    service.child.kill().map_err(|error| format!("Could not stop process: {error}"))?;
    let _ = service.child.wait();
    Ok(())
}

#[tauri::command]
async fn list_managed_services(
    app: tauri::AppHandle,
    state: State<'_, DesktopState>,
) -> Result<Vec<ManagedServiceInfo>, String> {
    let mut services = state.services.lock().map_err(|_| "Service manager is unavailable.".to_string())?;
    let mut active = Vec::new();
    let mut finished = Vec::new();
    for (pid, service) in services.iter_mut() {
        match service.child.try_wait() {
            Ok(Some(_)) => finished.push(*pid),
            Ok(None) | Err(_) => active.push(ManagedServiceInfo {
                pid: *pid,
                workspace_id: service.workspace_id.clone(),
                script: service.script.clone(),
                started_at: service.started_at.clone(),
            }),
        }
    }
    for pid in finished {
        services.remove(&pid);
        let _ = app.emit("developaa://service", serde_json::json!({"type":"exited","pid":pid}));
    }
    Ok(active)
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
async fn inspect_postgres(connection_url: String, query: Option<String>) -> Result<DatabaseResult, String> {
    use sqlx::{Column, Connection, Row, TypeInfo};
    if connection_url.len() > 4096 || !(connection_url.starts_with("postgres://") || connection_url.starts_with("postgresql://")) {
        return Err("Enter a valid PostgreSQL connection URL.".into());
    }
    let mut connection = tokio::time::timeout(std::time::Duration::from_secs(10), sqlx::PgConnection::connect(&connection_url))
        .await.map_err(|_| "PostgreSQL connection timed out after 10 seconds.".to_string())?
        .map_err(|error| format!("PostgreSQL connection failed: {error}"))?;
    sqlx::query("BEGIN READ ONLY").execute(&mut connection).await.map_err(|error| error.to_string())?;
    let started = Instant::now();
    let (columns, rows) = if let Some(statement) = query.filter(|value| !value.trim().is_empty()) {
        let trimmed = statement.trim_start();
        let upper = trimmed.to_ascii_uppercase();
        if !(upper.starts_with("SELECT ") || upper.starts_with("SELECT\n") || upper.starts_with("WITH ") || upper.starts_with("WITH\n") || upper.starts_with("EXPLAIN ")) {
            let _ = sqlx::query("ROLLBACK").execute(&mut connection).await;
            return Err("Only SELECT, WITH, and EXPLAIN queries are allowed.".into());
        }
        use futures_util::{StreamExt, TryStreamExt};
        let rows = tokio::time::timeout(std::time::Duration::from_secs(15), async {
            sqlx::query(&statement).fetch(&mut connection).take(501).try_collect::<Vec<_>>().await
        }).await.map_err(|_| "Query timed out after 15 seconds.".to_string())?
            .map_err(|error| format!("Query failed: {error}"))?;
        let columns = rows.first().map(|row| row.columns().iter().map(|column| column.name().to_string()).collect()).unwrap_or_default();
        let values = rows.iter().take(500).map(|row| row.columns().iter().enumerate().map(|(index, column)| {
            let value = match column.type_info().name() {
                "BOOL" => row.try_get::<Option<bool>, _>(index).map(|value| value.map(|item| item.to_string())),
                "INT2" => row.try_get::<Option<i16>, _>(index).map(|value| value.map(|item| item.to_string())),
                "INT4" => row.try_get::<Option<i32>, _>(index).map(|value| value.map(|item| item.to_string())),
                "INT8" => row.try_get::<Option<i64>, _>(index).map(|value| value.map(|item| item.to_string())),
                "FLOAT4" => row.try_get::<Option<f32>, _>(index).map(|value| value.map(|item| item.to_string())),
                "FLOAT8" => row.try_get::<Option<f64>, _>(index).map(|value| value.map(|item| item.to_string())),
                "JSON" | "JSONB" => row.try_get::<Option<serde_json::Value>, _>(index).map(|value| value.map(|item| item.to_string())),
                _ => row.try_get::<Option<String>, _>(index),
            };
            value.map(|item| item.unwrap_or_else(|| "NULL".to_string())).unwrap_or_else(|_| "[unsupported type]".to_string())
        }).collect()).collect();
        (columns, values)
    } else {
        let rows = sqlx::query("SELECT table_schema, table_name, column_name, data_type, is_nullable FROM information_schema.columns WHERE table_schema NOT IN ('pg_catalog', 'information_schema') ORDER BY table_schema, table_name, ordinal_position LIMIT 500")
            .fetch_all(&mut connection).await.map_err(|error| error.to_string())?;
        let columns = vec!["schema".into(), "table".into(), "column".into(), "type".into(), "nullable".into()];
        let values = rows.iter().map(|row| vec![
            row.try_get::<String, _>(0).unwrap_or_default(), row.try_get::<String, _>(1).unwrap_or_default(),
            row.try_get::<String, _>(2).unwrap_or_default(), row.try_get::<String, _>(3).unwrap_or_default(),
            row.try_get::<String, _>(4).unwrap_or_default(),
        ]).collect();
        (columns, values)
    };
    let _ = sqlx::query("ROLLBACK").execute(&mut connection).await;
    Ok(DatabaseResult { columns, rows, duration_ms: started.elapsed().as_millis() })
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

fn remove_own_runtime_file(state: &DesktopState) {
    let Ok(current) = RuntimeInfo::read(&state.runtime_file) else {
        return;
    };
    if current.token == state.token && current.pid == std::process::id() {
        let _ = std::fs::remove_file(&state.runtime_file);
    }
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_dashboard,
            register_project,
            get_project,
            inspect_environment,
            send_http_request,
            start_project_script,
            stop_project_script,
            list_managed_services,
            scan_project_security,
            inspect_postgres,
            get_runtime_status,
            read_project_source
        ])
        .setup(|app| {
            app.handle().plugin(tauri_plugin_dialog::init())?;
            paths::ensure_directories()?;

            let core = open_core(None)?;
            let endpoint = paths::default_endpoint();
            let runtime_file = paths::runtime_info_path();
            let token = format!("{}{}", uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
            let started_at = now();

            let listener = IpcListener::bind(&endpoint)?;
            RuntimeInfo {
                endpoint: endpoint.to_string_lossy().to_string(),
                token: token.clone(),
                pid: std::process::id(),
                protocol_version: PROTOCOL_VERSION.to_string(),
                server_version: SERVER_VERSION.to_string(),
                started_at: started_at.clone(),
            }
            .write(&runtime_file)?;

            let server = Arc::new(IpcServer::new(
                core.clone(),
                IpcServerConfig::new(token.clone()),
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
                services: Mutex::new(HashMap::new()),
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
                for (pid, service) in services.iter_mut() {
                    #[cfg(windows)]
                    let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).status();
                    let _ = service.child.kill();
                }
                services.clear();
            }
            remove_own_runtime_file(&state);
        });
}

#[cfg(test)]
mod source_tests {
    use super::*;

    fn temp_root() -> PathBuf {
        std::env::temp_dir().join(format!("developaa-source-{}", uuid::Uuid::new_v4()))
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
}
