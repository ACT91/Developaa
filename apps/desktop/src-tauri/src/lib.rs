use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use developaa_common::paths;
use developaa_common::version::{PROTOCOL_VERSION, SERVER_VERSION};
use developaa_core::{open_core, Core};
use developaa_ipc::{IpcListener, IpcServer, IpcServerConfig};
use developaa_protocol::runtime::RuntimeInfo;
use developaa_protocol::types::{now, DashboardSnapshot, ProjectSnapshot, WorkspaceId};
use serde::Serialize;
use tauri::{Emitter, Manager, RunEvent, State};
use tokio::sync::watch;

struct DesktopState {
    core: Arc<Core>,
    server: Arc<IpcServer>,
    detail: RuntimeDetail,
    shutdown: Mutex<Option<watch::Sender<bool>>>,
    runtime_file: PathBuf,
    token: String,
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
    simulated: bool,
    active_connections: usize,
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
            simulated: false,
            active_connections: self.server.active_connections(),
        }
    }
}

#[tauri::command]
async fn get_dashboard(state: State<'_, DesktopState>) -> Result<DashboardSnapshot, String> {
    Ok(state.core.dashboard().await)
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
async fn get_runtime_status(state: State<'_, DesktopState>) -> Result<RuntimeStatus, String> {
    Ok(state.runtime_status())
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
            get_project,
            get_runtime_status
        ])
        .setup(|app| {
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
            remove_own_runtime_file(&state);
        });
}
