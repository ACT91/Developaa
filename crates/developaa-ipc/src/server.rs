use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use developaa_common::version::{is_compatible, PROTOCOL_VERSION, SERVER_VERSION};
use developaa_core::{Core, CoreEvent, Error as CoreError};
use developaa_protocol::error_codes;
use developaa_protocol::message::{
    parse_incoming, IncomingMessage, RequestId, RpcErrorObject, RpcNotification, RpcRequest,
    RpcResponse,
};
use developaa_protocol::methods::*;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::io::BufReader;
use tokio::sync::{broadcast, mpsc, watch};
use tracing::{debug, info, warn};

use crate::error::{Error, Result};
use crate::transport::{encode_frame, read_frame, write_frame, IpcListener, IpcStream};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
const WRITE_QUEUE: usize = 256;

pub struct IpcServerConfig {
    pub token: String,
    pub max_connections: usize,
}

impl IpcServerConfig {
    pub fn new(token: impl Into<String>) -> Self {
        Self {
            token: token.into(),
            max_connections: 32,
        }
    }
}

pub struct IpcServer {
    core: Arc<Core>,
    config: IpcServerConfig,
    active: Arc<AtomicUsize>,
}

impl IpcServer {
    pub fn new(core: Arc<Core>, config: IpcServerConfig) -> Self {
        Self {
            core,
            config,
            active: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub fn active_connections(&self) -> usize {
        self.active.load(Ordering::Relaxed)
    }

    pub async fn serve(
        self: Arc<Self>,
        listener: IpcListener,
        mut shutdown: watch::Receiver<bool>,
    ) -> Result<()> {
        info!(endpoint = %listener.endpoint().display(), "IPC server listening");

        loop {
            tokio::select! {
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() {
                        break;
                    }
                }
                accepted = listener.accept() => {
                    match accepted {
                        Ok(stream) => {
                            if self.active.load(Ordering::Relaxed) >= self.config.max_connections {
                                warn!("rejecting connection: connection limit reached");
                                drop(stream);
                                continue;
                            }
                            let core = self.core.clone();
                            let token = self.config.token.clone();
                            let active = self.active.clone();
                            let connection_shutdown = shutdown.clone();
                            tokio::spawn(async move {
                                if let Err(error) = handle_connection(
                                    stream,
                                    core,
                                    token,
                                    active,
                                    connection_shutdown,
                                )
                                .await
                                {
                                    debug!(error = %error, "connection closed with error");
                                }
                            });
                        }
                        Err(error) => {
                            warn!(error = %error, "IPC accept failed");
                            tokio::time::sleep(Duration::from_millis(100)).await;
                        }
                    }
                }
            }
        }

        info!("IPC server stopped");
        Ok(())
    }
}

async fn handle_connection(
    stream: IpcStream,
    core: Arc<Core>,
    token: String,
    active: Arc<AtomicUsize>,
    mut shutdown: watch::Receiver<bool>,
) -> Result<()> {
    active.fetch_add(1, Ordering::Relaxed);
    let _guard = ActiveGuard(active);

    let (read_half, write_half) = tokio::io::split(stream);
    let mut reader = BufReader::new(read_half);
    let (writer_tx, writer_rx) = mpsc::channel::<String>(WRITE_QUEUE);
    let writer_task = tokio::spawn(writer_loop(write_half, writer_rx));

    let handshake = tokio::time::timeout(HANDSHAKE_TIMEOUT, read_frame(&mut reader)).await;
    let frame = match handshake {
        Ok(Ok(Some(frame))) => frame,
        Ok(Ok(None)) => return Ok(()),
        Ok(Err(error)) => return Err(error),
        Err(_) => {
            let _ = send_response(
                &writer_tx,
                RpcResponse::failure(
                    RequestId::Null,
                    RpcErrorObject::new(error_codes::INVALID_REQUEST, "handshake timed out"),
                ),
            )
            .await;
            return Ok(());
        }
    };

    let request = match parse_incoming(&frame) {
        Ok(IncomingMessage::Request(request)) => request,
        Ok(IncomingMessage::Notification(_)) => {
            let _ = send_response(
                &writer_tx,
                RpcResponse::failure(
                    RequestId::Null,
                    RpcErrorObject::new(
                        error_codes::NOT_INITIALIZED,
                        "initialize must be the first message",
                    ),
                ),
            )
            .await;
            return Ok(());
        }
        Err(error) => {
            let _ = send_response(
                &writer_tx,
                RpcResponse::failure(
                    RequestId::Null,
                    RpcErrorObject::new(error_codes::PARSE_ERROR, error.to_string()),
                ),
            )
            .await;
            return Ok(());
        }
    };

    if request.method != method::INITIALIZE {
        let _ = send_response(
            &writer_tx,
            RpcResponse::failure(
                request.id,
                RpcErrorObject::new(
                    error_codes::NOT_INITIALIZED,
                    "initialize must be the first request",
                ),
            ),
        )
        .await;
        return Ok(());
    }

    let params: InitializeParams = match parse_params(request.params) {
        Ok(params) => params,
        Err(error) => {
            let _ = send_response(&writer_tx, RpcResponse::failure(request.id, error)).await;
            return Ok(());
        }
    };

    if !constant_time_eq(&params.token, &token) {
        let _ = send_response(
            &writer_tx,
            RpcResponse::failure(
                request.id,
                RpcErrorObject::new(error_codes::UNAUTHORIZED, "invalid runtime token"),
            ),
        )
        .await;
        return Ok(());
    }

    if !is_compatible(&params.protocol_version) {
        let _ = send_response(
            &writer_tx,
            RpcResponse::failure(
                request.id,
                RpcErrorObject::with_data(
                    error_codes::UNSUPPORTED_VERSION,
                    "protocol version mismatch",
                    serde_json::json!({
                        "expected": PROTOCOL_VERSION,
                        "actual": params.protocol_version,
                    }),
                ),
            ),
        )
        .await;
        return Ok(());
    }

    let connection_id = uuid::Uuid::new_v4().to_string();
    info!(
        connection_id = %connection_id,
        client = %params.client.name,
        kind = %params.client.kind,
        "client initialized"
    );

    let initialized = InitializeResult {
        protocol_version: PROTOCOL_VERSION.to_string(),
        server_version: SERVER_VERSION.to_string(),
        capabilities: ServerCapabilities {
            diagnostics: true,
            git: true,
            activity: true,
            analysis: true,
            live_updates: true,
        },
        connection_id,
    };

    if send_response(&writer_tx, RpcResponse::success(request.id, initialized))
        .await
        .is_err()
    {
        writer_task.abort();
        return Ok(());
    }

    let mut events = core.subscribe();
    let broadcast_tx = writer_tx.clone();
    let broadcast_core = core.clone();
    let mut broadcast_shutdown = shutdown.clone();
    let broadcast_task = tokio::spawn(async move {
        broadcast_loop(
            broadcast_core,
            &mut events,
            broadcast_tx,
            &mut broadcast_shutdown,
        )
        .await;
    });

    let read_result = read_loop(&mut reader, &writer_tx, &core, &mut shutdown).await;

    broadcast_task.abort();
    writer_task.abort();

    read_result
}

async fn read_loop(
    reader: &mut BufReader<tokio::io::ReadHalf<IpcStream>>,
    writer: &mpsc::Sender<String>,
    core: &Arc<Core>,
    shutdown: &mut watch::Receiver<bool>,
) -> Result<()> {
    loop {
        let frame = tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    break;
                }
                continue;
            }
            frame = read_frame(reader) => frame,
        };

        let Some(frame) = frame? else {
            break;
        };
        if frame.trim().is_empty() {
            continue;
        }

        let incoming = match parse_incoming(&frame) {
            Ok(incoming) => incoming,
            Err(error) => {
                let _ = send_response(
                    writer,
                    RpcResponse::failure(
                        RequestId::Null,
                        RpcErrorObject::new(error_codes::PARSE_ERROR, error.to_string()),
                    ),
                )
                .await;
                continue;
            }
        };

        match incoming {
            IncomingMessage::Request(request) => {
                let response = handle_request(core, &request).await;
                if let Err(error) = send_response(writer, response).await {
                    debug!(error = %error, "failed to write response");
                    break;
                }
            }
            IncomingMessage::Notification(notification) => {
                if let Err(error) = handle_notification(core, &notification).await {
                    debug!(method = %notification.method, error = %error.message, "notification failed");
                }
            }
        }
    }

    Ok(())
}

async fn handle_request(core: &Arc<Core>, request: &RpcRequest) -> RpcResponse {
    match dispatch(core, &request.method, request.params.clone()).await {
        Ok(result) => RpcResponse::success(request.id.clone(), result),
        Err(error) => RpcResponse::failure(request.id.clone(), error),
    }
}

async fn handle_notification(
    core: &Arc<Core>,
    notification: &RpcNotification,
) -> std::result::Result<(), RpcErrorObject> {
    match notification.method.as_str() {
        method::ACTIVITY_PUBLISH | method::DIAGNOSTICS_PUBLISH | method::GIT_PUBLISH => {
            dispatch(core, &notification.method, notification.params.clone()).await?;
            Ok(())
        }
        _ => Err(RpcErrorObject::new(
            error_codes::METHOD_NOT_FOUND,
            format!("unknown notification: {}", notification.method),
        )),
    }
}

async fn dispatch(
    core: &Arc<Core>,
    method_name: &str,
    params: Value,
) -> std::result::Result<Value, RpcErrorObject> {
    match method_name {
        method::PING => Ok(serde_json::to_value(Pong {
            version: SERVER_VERSION.to_string(),
            uptime_seconds: core.uptime_seconds(),
        })
        .map_err(internal_error)?),

        method::INITIALIZE => Err(RpcErrorObject::new(
            error_codes::INVALID_REQUEST,
            "connection is already initialized",
        )),

        method::WORKSPACE_REGISTER => {
            let params: WorkspaceRegisterParams = parse_params(params)?;
            let project = core.register_workspace(params).await.map_err(core_error)?;
            Ok(serde_json::to_value(project).map_err(internal_error)?)
        }

        method::WORKSPACE_UNREGISTER => {
            let params: WorkspaceUnregisterParams = parse_params(params)?;
            core.unregister_workspace(&params.workspace_id)
                .await
                .map_err(core_error)?;
            Ok(Value::Null)
        }

        method::DIAGNOSTICS_PUBLISH => {
            let params: DiagnosticsPublishParams = parse_params(params)?;
            let snapshot = core
                .publish_diagnostics(&params.workspace_id, params.diagnostics)
                .await
                .map_err(core_error)?;
            Ok(serde_json::to_value(snapshot).map_err(internal_error)?)
        }

        method::GIT_PUBLISH => {
            let params: GitPublishParams = parse_params(params)?;
            core.publish_git_from_connector(&params.workspace_id, params.status)
                .await
                .map_err(core_error)?;
            let snapshot = core
                .snapshot(&params.workspace_id)
                .await
                .map_err(core_error)?;
            Ok(serde_json::to_value(snapshot).map_err(internal_error)?)
        }

        method::ACTIVITY_PUBLISH => {
            let params: ActivityPublishParams = parse_params(params)?;
            let snapshot = core
                .publish_activity(&params.workspace_id, params.activity)
                .await
                .map_err(core_error)?;
            Ok(serde_json::to_value(snapshot).map_err(internal_error)?)
        }

        method::PROJECT_GET => {
            let params: ProjectGetParams = parse_params(params)?;
            let snapshot = core
                .snapshot(&params.workspace_id)
                .await
                .map_err(core_error)?;
            Ok(serde_json::to_value(snapshot).map_err(internal_error)?)
        }

        method::PROJECT_LIST => {
            Ok(serde_json::to_value(core.list_projects().await).map_err(internal_error)?)
        }

        method::DASHBOARD_GET => {
            Ok(serde_json::to_value(core.dashboard().await).map_err(internal_error)?)
        }

        method::DEPENDENCIES_GET => {
            let params: ProjectGetParams = parse_params(params)?;
            let inventory = core
                .dependencies(&params.workspace_id)
                .await
                .map_err(core_error)?;
            Ok(serde_json::to_value(inventory).map_err(internal_error)?)
        }

        method::DEPENDENCIES_INSTALLED => {
            let params: ProjectGetParams = parse_params(params)?;
            let report = core
                .installed_dependencies(&params.workspace_id)
                .await
                .map_err(core_error)?;
            Ok(serde_json::to_value(report).map_err(internal_error)?)
        }

        method::PORTS_LIST => {
            let ports = spawn_blocking_task("port inspection", || {
                developaa_environment::ports::collect_listening_ports()
            })
            .await?
            .map_err(|message| RpcErrorObject::new(error_codes::INTERNAL_ERROR, message))?;
            Ok(serde_json::to_value(ports).map_err(internal_error)?)
        }

        method::ENVIRONMENT_INSPECT => {
            let params: ProjectGetParams = parse_params(params)?;
            let snapshot = core
                .snapshot(&params.workspace_id)
                .await
                .map_err(core_error)?;
            let root = std::path::PathBuf::from(&snapshot.project.root_path);
            let inspected = spawn_blocking_task("environment inspection", move || {
                developaa_environment::environment::inspect_project(&root)
            })
            .await?;
            Ok(serde_json::to_value(inspected).map_err(internal_error)?)
        }

        method::ENVIRONMENT_TOOLS => {
            let tools = spawn_blocking_task("environment tool inspection", || {
                developaa_environment::environment::default_tools()
            })
            .await?;
            Ok(serde_json::to_value(tools).map_err(internal_error)?)
        }

        _ => Err(RpcErrorObject::new(
            error_codes::METHOD_NOT_FOUND,
            format!("unknown method: {method_name}"),
        )),
    }
}

async fn broadcast_loop(
    core: Arc<Core>,
    events: &mut broadcast::Receiver<CoreEvent>,
    writer: mpsc::Sender<String>,
    shutdown: &mut watch::Receiver<bool>,
) {
    loop {
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    break;
                }
            }
            event = events.recv() => {
                match event {
                    Ok(CoreEvent::ProjectUpdated(snapshot)) => {
                        if send_notification(
                            &writer,
                            method::PROJECT_UPDATED,
                            ProjectUpdatedParams {
                                snapshot: *snapshot,
                            },
                        )
                        .await
                        .is_err()
                        {
                            break;
                        }
                    }
                    Ok(CoreEvent::ProjectsChanged(projects)) => {
                        if send_notification(
                            &writer,
                            method::PROJECTS_CHANGED,
                            ProjectsChangedParams { projects },
                        )
                        .await
                        .is_err()
                        {
                            break;
                        }
                    }
                    Ok(CoreEvent::ProjectRemoved(_)) | Err(broadcast::error::RecvError::Lagged(_)) => {
                        let projects = core.list_projects().await;
                        if send_notification(
                            &writer,
                            method::PROJECTS_CHANGED,
                            ProjectsChangedParams { projects },
                        )
                        .await
                        .is_err()
                        {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    }
}

async fn send_notification<T: serde::Serialize>(
    writer: &mpsc::Sender<String>,
    method_name: &str,
    params: T,
) -> std::result::Result<(), ()> {
    let notification = RpcNotification {
        jsonrpc: developaa_protocol::JSONRPC_VERSION.to_string(),
        method: method_name.to_string(),
        params: serde_json::to_value(params).map_err(|_| ())?,
    };
    let encoded = encode_frame(&notification).map_err(|_| ())?;
    writer.send(encoded).await.map_err(|_| ())
}

async fn send_response(
    writer: &mpsc::Sender<String>,
    response: RpcResponse,
) -> std::result::Result<(), Error> {
    let encoded = encode_frame(&response)?;
    writer
        .send(encoded)
        .await
        .map_err(|_| Error::Transport("connection writer closed".to_string()))
}

async fn writer_loop<W>(mut writer: W, mut queue: mpsc::Receiver<String>)
where
    W: tokio::io::AsyncWrite + Unpin,
{
    while let Some(frame) = queue.recv().await {
        if write_frame(&mut writer, &frame).await.is_err() {
            break;
        }
    }
}

async fn spawn_blocking_task<T, F>(label: &str, task: F) -> std::result::Result<T, RpcErrorObject>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    tokio::task::spawn_blocking(task).await.map_err(|error| {
        RpcErrorObject::new(
            error_codes::INTERNAL_ERROR,
            format!("{label} task failed: {error}"),
        )
    })
}

fn parse_params<T: DeserializeOwned>(params: Value) -> std::result::Result<T, RpcErrorObject> {
    serde_json::from_value(params).map_err(|error| {
        RpcErrorObject::with_data(
            error_codes::INVALID_PARAMS,
            "invalid method parameters",
            serde_json::json!({ "details": error.to_string() }),
        )
    })
}

fn internal_error(error: serde_json::Error) -> RpcErrorObject {
    RpcErrorObject::new(error_codes::INTERNAL_ERROR, error.to_string())
}

fn core_error(error: CoreError) -> RpcErrorObject {
    match error {
        CoreError::NotFound(id) => {
            RpcErrorObject::new(error_codes::NOT_FOUND, format!("workspace not found: {id}"))
        }
        CoreError::InvalidRequest(message) => {
            RpcErrorObject::new(error_codes::INVALID_PARAMS, message)
        }
        CoreError::Project(_) | CoreError::Diagnostics(_) => {
            RpcErrorObject::new(error_codes::INVALID_PARAMS, error.to_string())
        }
        other => RpcErrorObject::new(error_codes::INTERNAL_ERROR, other.to_string()),
    }
}

fn constant_time_eq(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        difference |= a ^ b;
    }
    difference == 0
}

struct ActiveGuard(Arc<AtomicUsize>);

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_comparison_is_strict() {
        assert!(constant_time_eq("abc", "abc"));
        assert!(!constant_time_eq("abc", "abd"));
        assert!(!constant_time_eq("abc", "ab"));
    }
}
