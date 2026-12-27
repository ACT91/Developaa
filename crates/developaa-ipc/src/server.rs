use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use developaa_common::version::{
    negotiate_protocol_version, SERVER_VERSION, SUPPORTED_PROTOCOL_VERSIONS,
};
use developaa_core::{Core, CoreEvent, Error as CoreError};
use developaa_protocol::message::{
    error_codes, error_kinds, parse_incoming, IncomingMessage, RequestId, RpcErrorObject,
    RpcNotification, RpcRequest, RpcResponse,
};
use developaa_protocol::methods::*;
use developaa_protocol::types::ManagedServiceInfo;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::io::BufReader;
use tokio::sync::{broadcast, mpsc, watch};
use tracing::{debug, info, warn};

use crate::error::{Error, Result};
use crate::transport::{encode_frame, read_frame, write_frame, IpcListener, IpcStream};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
const WRITE_QUEUE: usize = 256;
const DEFAULT_WRITE_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_QUEUE_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_CONSECUTIVE_RATE_LIMITED: u32 = 20;
const DEFAULT_RATE_LIMIT_BURST: u32 = 80;
const DEFAULT_RATE_LIMIT_PER_SECOND: u32 = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitConfig {
    pub burst: u32,
    pub requests_per_second: u32,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            burst: DEFAULT_RATE_LIMIT_BURST,
            requests_per_second: DEFAULT_RATE_LIMIT_PER_SECOND,
        }
    }
}

impl RateLimitConfig {
    pub fn new(burst: u32, requests_per_second: u32) -> Self {
        Self {
            burst: burst.max(1),
            requests_per_second: requests_per_second.max(1),
        }
    }
}

pub type ManagedServiceSnapshot = Arc<dyn Fn() -> Vec<ManagedServiceInfo> + Send + Sync>;

#[derive(Clone)]
pub struct ManagedServiceSource(ManagedServiceSnapshot);

impl ManagedServiceSource {
    pub fn new<F>(provider: F) -> Self
    where
        F: Fn() -> Vec<ManagedServiceInfo> + Send + Sync + 'static,
    {
        Self(Arc::new(provider))
    }

    fn snapshot(&self) -> Vec<ManagedServiceInfo> {
        (self.0)()
    }
}

impl std::fmt::Debug for ManagedServiceSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ManagedServiceSource")
    }
}

#[derive(Debug, Clone)]
pub struct IpcServerConfig {
    pub token: String,
    pub max_connections: usize,
    pub rate_limit: RateLimitConfig,
    pub queue_timeout: Duration,
    pub write_timeout: Duration,
    pub managed_services: Option<ManagedServiceSource>,
}

impl IpcServerConfig {
    pub fn new(token: impl Into<String>) -> Self {
        Self {
            token: token.into(),
            max_connections: 32,
            rate_limit: RateLimitConfig::default(),
            queue_timeout: DEFAULT_QUEUE_TIMEOUT,
            write_timeout: DEFAULT_WRITE_TIMEOUT,
            managed_services: None,
        }
    }

    /// Supply the desktop-managed service snapshot for `services/list`.
    /// Hosts without managed services (such as the headless daemon) omit it
    /// and report an empty list.
    pub fn with_managed_services<F>(mut self, provider: F) -> Self
    where
        F: Fn() -> Vec<ManagedServiceInfo> + Send + Sync + 'static,
    {
        self.managed_services = Some(ManagedServiceSource::new(provider));
        self
    }

    pub fn with_rate_limit(mut self, burst: u32, requests_per_second: u32) -> Self {
        self.rate_limit = RateLimitConfig::new(burst, requests_per_second);
        self
    }

    pub fn with_timeouts(mut self, queue_timeout: Duration, write_timeout: Duration) -> Self {
        self.queue_timeout = queue_timeout;
        self.write_timeout = write_timeout;
        self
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
                            let config = self.config.clone();
                            let active = self.active.clone();
                            let connection_shutdown = shutdown.clone();
                            tokio::spawn(async move {
                                if let Err(error) = handle_connection(
                                    stream,
                                    core,
                                    config,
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
    config: IpcServerConfig,
    active: Arc<AtomicUsize>,
    mut shutdown: watch::Receiver<bool>,
) -> Result<()> {
    active.fetch_add(1, Ordering::Relaxed);
    let _guard = ActiveGuard(active);
    let queue_timeout = config.queue_timeout;

    let (read_half, write_half) = tokio::io::split(stream);
    let mut reader = BufReader::new(read_half);
    let (writer_tx, writer_rx) = mpsc::channel::<String>(WRITE_QUEUE);
    let mut writer_task = tokio::spawn(writer_loop(write_half, writer_rx, config.write_timeout));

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
                    structured_error(
                        error_codes::INVALID_REQUEST,
                        error_kinds::HANDSHAKE_TIMEOUT,
                        "handshake timed out",
                        false,
                        serde_json::json!({}),
                    ),
                ),
                queue_timeout,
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
                    structured_error(
                        error_codes::NOT_INITIALIZED,
                        error_kinds::NOT_INITIALIZED,
                        "initialize must be the first message",
                        false,
                        serde_json::json!({}),
                    ),
                ),
                queue_timeout,
            )
            .await;
            return Ok(());
        }
        Err(error) => {
            let _ = send_response(
                &writer_tx,
                RpcResponse::failure(
                    RequestId::Null,
                    structured_error(
                        error_codes::PARSE_ERROR,
                        error_kinds::PARSE_ERROR,
                        error.to_string(),
                        false,
                        serde_json::json!({}),
                    ),
                ),
                queue_timeout,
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
                structured_error(
                    error_codes::NOT_INITIALIZED,
                    error_kinds::NOT_INITIALIZED,
                    "initialize must be the first request",
                    false,
                    serde_json::json!({}),
                ),
            ),
            queue_timeout,
        )
        .await;
        return Ok(());
    }

    let params: InitializeParams = match parse_params(request.params) {
        Ok(params) => params,
        Err(error) => {
            let _ = send_response(
                &writer_tx,
                RpcResponse::failure(request.id, error),
                queue_timeout,
            )
            .await;
            return Ok(());
        }
    };

    if !constant_time_eq(&params.token, &config.token) {
        let _ = send_response(
            &writer_tx,
            RpcResponse::failure(
                request.id,
                structured_error(
                    error_codes::UNAUTHORIZED,
                    error_kinds::UNAUTHORIZED,
                    "invalid runtime token",
                    false,
                    serde_json::json!({}),
                ),
            ),
            queue_timeout,
        )
        .await;
        return Ok(());
    }

    let Some(negotiated_version) = negotiate_protocol_version(
        &params.protocol_version,
        &params.supported_protocol_versions,
    ) else {
        let _ = send_response(
            &writer_tx,
            RpcResponse::failure(
                request.id,
                structured_error(
                    error_codes::UNSUPPORTED_VERSION,
                    error_kinds::UNSUPPORTED_VERSION,
                    "protocol version mismatch",
                    false,
                    serde_json::json!({
                        "supportedVersions": SUPPORTED_PROTOCOL_VERSIONS,
                        "requestedVersion": params.protocol_version,
                    }),
                ),
            ),
            queue_timeout,
        )
        .await;
        return Ok(());
    };

    let connection_id = uuid::Uuid::new_v4().to_string();
    let rate_limit = RateLimitConfig::new(
        config.rate_limit.burst,
        config.rate_limit.requests_per_second,
    );
    info!(
        connection_id = %connection_id,
        client = %params.client.name,
        kind = %params.client.kind,
        negotiated_protocol = negotiated_version,
        "client initialized"
    );

    let initialized = InitializeResult {
        protocol_version: negotiated_version.to_string(),
        server_version: SERVER_VERSION.to_string(),
        capabilities: ServerCapabilities {
            diagnostics: true,
            git: true,
            activity: true,
            analysis: true,
            live_updates: true,
            supported_methods: method::SUPPORTED
                .iter()
                .map(|name| (*name).to_string())
                .collect(),
            rate_limit: Some(RateLimitCapability {
                burst: rate_limit.burst,
                requests_per_second: rate_limit.requests_per_second,
            }),
        },
        connection_id: connection_id.clone(),
    };

    if send_response(
        &writer_tx,
        RpcResponse::success(request.id, initialized),
        queue_timeout,
    )
    .await
    .is_err()
    {
        writer_task.abort();
        return Ok(());
    }

    core.register_connector_connection(&connection_id, &params.client.name, &params.client.version)
        .await;

    let mut events = core.subscribe();
    let broadcast_tx = writer_tx.clone();
    let broadcast_core = core.clone();
    let mut broadcast_shutdown = shutdown.clone();
    let broadcast_queue_timeout = config.queue_timeout;
    let mut broadcast_task = tokio::spawn(async move {
        broadcast_loop(
            broadcast_core,
            &mut events,
            broadcast_tx,
            &mut broadcast_shutdown,
            broadcast_queue_timeout,
        )
        .await;
    });

    let read_result = {
        let mut read_future = Box::pin(read_loop(
            &mut reader,
            &writer_tx,
            &core,
            &mut shutdown,
            &config,
            &connection_id,
        ));
        tokio::select! {
            result = &mut read_future => result,
            _ = &mut writer_task => {
                debug!("connection writer stopped; closing connection");
                Ok(())
            }
            _ = &mut broadcast_task => {
                debug!("live update stream stopped; closing connection");
                Ok(())
            }
        }
    };

    broadcast_task.abort();
    writer_task.abort();
    core.disconnect_connector_connection(&connection_id).await;

    read_result
}

async fn read_loop(
    reader: &mut BufReader<tokio::io::ReadHalf<IpcStream>>,
    writer: &mpsc::Sender<String>,
    core: &Arc<Core>,
    shutdown: &mut watch::Receiver<bool>,
    config: &IpcServerConfig,
    connection_id: &str,
) -> Result<()> {
    let mut limiter = TokenBucket::new(&config.rate_limit);
    let mut consecutive_limited = 0u32;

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

        if let Err(retry_after_ms) = limiter.acquire(Instant::now()) {
            consecutive_limited += 1;
            let parsed = parse_incoming(&frame);
            let (request_id, is_notification) = match &parsed {
                Ok(IncomingMessage::Request(request)) => (request.id.clone(), false),
                Ok(IncomingMessage::Notification(_)) => (RequestId::Null, true),
                Err(_) => (RequestId::Null, false),
            };
            if !is_notification {
                let error = rate_limited_error(retry_after_ms, &config.rate_limit);
                if send_response(
                    writer,
                    RpcResponse::failure(request_id, error),
                    config.queue_timeout,
                )
                .await
                .is_err()
                {
                    break;
                }
            }
            if consecutive_limited >= MAX_CONSECUTIVE_RATE_LIMITED {
                debug!(
                    consecutive_limited,
                    "closing connection after sustained rate limiting"
                );
                break;
            }
            continue;
        }
        consecutive_limited = 0;

        let incoming = match parse_incoming(&frame) {
            Ok(incoming) => incoming,
            Err(error) => {
                if send_response(
                    writer,
                    RpcResponse::failure(
                        RequestId::Null,
                        structured_error(
                            error_codes::PARSE_ERROR,
                            error_kinds::PARSE_ERROR,
                            error.to_string(),
                            false,
                            serde_json::json!({}),
                        ),
                    ),
                    config.queue_timeout,
                )
                .await
                .is_err()
                {
                    break;
                }
                continue;
            }
        };

        match incoming {
            IncomingMessage::Request(request) => {
                let response = handle_request(core, config, &request, connection_id).await;
                if let Err(error) = send_response(writer, response, config.queue_timeout).await {
                    debug!(error = %error, "failed to write response");
                    break;
                }
            }
            IncomingMessage::Notification(notification) => {
                if let Err(error) =
                    handle_notification(core, config, &notification, connection_id).await
                {
                    debug!(method = %notification.method, error = %error.message, "notification failed");
                }
            }
        }
    }

    Ok(())
}

async fn handle_request(
    core: &Arc<Core>,
    config: &IpcServerConfig,
    request: &RpcRequest,
    connection_id: &str,
) -> RpcResponse {
    match dispatch(
        core,
        config,
        Some(connection_id),
        &request.method,
        request.params.clone(),
    )
    .await
    {
        Ok(result) => RpcResponse::success(request.id.clone(), result),
        Err(error) => RpcResponse::failure(request.id.clone(), error),
    }
}

async fn handle_notification(
    core: &Arc<Core>,
    config: &IpcServerConfig,
    notification: &RpcNotification,
    connection_id: &str,
) -> std::result::Result<(), RpcErrorObject> {
    match notification.method.as_str() {
        method::ACTIVITY_PUBLISH | method::DIAGNOSTICS_PUBLISH | method::GIT_PUBLISH => {
            dispatch(
                core,
                config,
                Some(connection_id),
                &notification.method,
                notification.params.clone(),
            )
            .await?;
            Ok(())
        }
        _ => Err(structured_error(
            error_codes::METHOD_NOT_FOUND,
            error_kinds::METHOD_NOT_FOUND,
            format!("unknown notification: {}", notification.method),
            false,
            serde_json::json!({}),
        )),
    }
}

async fn dispatch(
    core: &Arc<Core>,
    config: &IpcServerConfig,
    connection_id: Option<&str>,
    method_name: &str,
    params: Value,
) -> std::result::Result<Value, RpcErrorObject> {
    match method_name {
        method::PING => Ok(serde_json::to_value(Pong {
            version: SERVER_VERSION.to_string(),
            uptime_seconds: core.uptime_seconds(),
        })
        .map_err(internal_error)?),

        method::INITIALIZE => Err(structured_error(
            error_codes::INVALID_REQUEST,
            error_kinds::INVALID_REQUEST,
            "connection is already initialized",
            false,
            serde_json::json!({}),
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
            let snapshot = match connection_id {
                Some(connection_id) => core
                    .publish_diagnostics_from_connector(
                        connection_id,
                        &params.workspace_id,
                        params.diagnostics,
                    )
                    .await
                    .map_err(core_error)?,
                None => core
                    .publish_diagnostics(&params.workspace_id, params.diagnostics)
                    .await
                    .map_err(core_error)?,
            };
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
            .map_err(|message| {
                structured_error(
                    error_codes::INTERNAL_ERROR,
                    error_kinds::INTERNAL_ERROR,
                    message,
                    false,
                    serde_json::json!({}),
                )
            })?;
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

        method::API_GET => {
            let params: ProjectGetParams = parse_params(params)?;
            let state = core
                .api_state(&params.workspace_id)
                .await
                .map_err(core_error)?;
            Ok(serde_json::to_value(state).map_err(internal_error)?)
        }

        method::DATABASE_GET => {
            let params: ProjectGetParams = parse_params(params)?;
            let state = core
                .database_state(&params.workspace_id)
                .await
                .map_err(core_error)?;
            Ok(serde_json::to_value(state).map_err(internal_error)?)
        }

        method::SERVICES_LIST => {
            let services = config
                .managed_services
                .as_ref()
                .map(ManagedServiceSource::snapshot)
                .unwrap_or_default();
            Ok(serde_json::to_value(services).map_err(internal_error)?)
        }

        _ => Err(structured_error(
            error_codes::METHOD_NOT_FOUND,
            error_kinds::METHOD_NOT_FOUND,
            format!("unknown method: {method_name}"),
            false,
            serde_json::json!({}),
        )),
    }
}

async fn broadcast_loop(
    core: Arc<Core>,
    events: &mut broadcast::Receiver<CoreEvent>,
    writer: mpsc::Sender<String>,
    shutdown: &mut watch::Receiver<bool>,
    queue_timeout: Duration,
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
                            queue_timeout,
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
                            queue_timeout,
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
                            queue_timeout,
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
    queue_timeout: Duration,
) -> Result<()> {
    let notification = RpcNotification {
        jsonrpc: developaa_protocol::JSONRPC_VERSION.to_string(),
        method: method_name.to_string(),
        params: serde_json::to_value(params)?,
    };
    let encoded = encode_frame(&notification)?;
    enqueue_frame(writer, encoded, queue_timeout).await
}

async fn send_response(
    writer: &mpsc::Sender<String>,
    response: RpcResponse,
    queue_timeout: Duration,
) -> Result<()> {
    let encoded = encode_frame(&response)?;
    enqueue_frame(writer, encoded, queue_timeout).await
}

async fn enqueue_frame(
    writer: &mpsc::Sender<String>,
    encoded: String,
    queue_timeout: Duration,
) -> Result<()> {
    match tokio::time::timeout(queue_timeout, writer.send(encoded)).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(_)) => Err(Error::Transport("connection writer closed".to_string())),
        Err(_) => Err(Error::Transport(
            "connection write queue full; closing slow client".to_string(),
        )),
    }
}

async fn writer_loop<W>(mut writer: W, mut queue: mpsc::Receiver<String>, write_timeout: Duration)
where
    W: tokio::io::AsyncWrite + Unpin,
{
    while let Some(frame) = queue.recv().await {
        match tokio::time::timeout(write_timeout, write_frame(&mut writer, &frame)).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) | Err(_) => break,
        }
    }
}

async fn spawn_blocking_task<T, F>(label: &str, task: F) -> std::result::Result<T, RpcErrorObject>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    tokio::task::spawn_blocking(task).await.map_err(|error| {
        structured_error(
            error_codes::INTERNAL_ERROR,
            error_kinds::INTERNAL_ERROR,
            format!("{label} task failed: {error}"),
            false,
            serde_json::json!({}),
        )
    })
}

fn parse_params<T: DeserializeOwned>(params: Value) -> std::result::Result<T, RpcErrorObject> {
    serde_json::from_value(params).map_err(|error| {
        structured_error(
            error_codes::INVALID_PARAMS,
            error_kinds::INVALID_PARAMS,
            "invalid method parameters",
            false,
            serde_json::json!({ "details": error.to_string() }),
        )
    })
}

fn internal_error(error: serde_json::Error) -> RpcErrorObject {
    structured_error(
        error_codes::INTERNAL_ERROR,
        error_kinds::INTERNAL_ERROR,
        error.to_string(),
        false,
        serde_json::json!({}),
    )
}

fn core_error(error: CoreError) -> RpcErrorObject {
    match error {
        CoreError::NotFound(id) => structured_error(
            error_codes::NOT_FOUND,
            error_kinds::NOT_FOUND,
            format!("workspace not found: {id}"),
            false,
            serde_json::json!({}),
        ),
        CoreError::InvalidRequest(message) => structured_error(
            error_codes::INVALID_PARAMS,
            error_kinds::INVALID_PARAMS,
            message,
            false,
            serde_json::json!({}),
        ),
        CoreError::Project(_) | CoreError::Diagnostics(_) => structured_error(
            error_codes::INVALID_PARAMS,
            error_kinds::INVALID_PARAMS,
            error.to_string(),
            false,
            serde_json::json!({}),
        ),
        other => structured_error(
            error_codes::INTERNAL_ERROR,
            error_kinds::INTERNAL_ERROR,
            other.to_string(),
            false,
            serde_json::json!({}),
        ),
    }
}

fn structured_error(
    code: i64,
    kind: &str,
    message: impl Into<String>,
    retryable: bool,
    extra: Value,
) -> RpcErrorObject {
    let mut data = serde_json::Map::new();
    if let Value::Object(extra) = extra {
        data.extend(extra);
    }
    data.insert("kind".to_string(), Value::String(kind.to_string()));
    data.insert("retryable".to_string(), Value::Bool(retryable));
    RpcErrorObject::with_data(code, message, Value::Object(data))
}

fn rate_limited_error(retry_after_ms: u64, config: &RateLimitConfig) -> RpcErrorObject {
    structured_error(
        error_codes::RATE_LIMITED,
        error_kinds::RATE_LIMITED,
        format!("rate limit exceeded; retry in {retry_after_ms} ms"),
        true,
        serde_json::json!({
            "retryAfterMs": retry_after_ms,
            "burst": config.burst,
            "requestsPerSecond": config.requests_per_second,
        }),
    )
}

#[derive(Debug)]
struct TokenBucket {
    capacity: f64,
    refill_per_second: f64,
    tokens: f64,
    last_refill: Instant,
}

impl TokenBucket {
    fn new(config: &RateLimitConfig) -> Self {
        Self::new_at(config, Instant::now())
    }

    fn new_at(config: &RateLimitConfig, now: Instant) -> Self {
        let capacity = f64::from(config.burst.max(1));
        Self {
            capacity,
            refill_per_second: f64::from(config.requests_per_second.max(1)),
            tokens: capacity,
            last_refill: now,
        }
    }

    fn acquire(&mut self, now: Instant) -> std::result::Result<(), u64> {
        if now > self.last_refill {
            let elapsed = now.duration_since(self.last_refill).as_secs_f64();
            self.tokens = (self.tokens + elapsed * self.refill_per_second).min(self.capacity);
            self.last_refill = now;
        }
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            Ok(())
        } else {
            let wait_ms = ((1.0 - self.tokens) / self.refill_per_second * 1000.0).ceil();
            Err((wait_ms as u64).max(1))
        }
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

    #[test]
    fn token_bucket_bounds_bursts_and_reports_retry_delay() {
        let start = Instant::now();
        let config = RateLimitConfig::new(2, 10);
        let mut bucket = TokenBucket::new_at(&config, start);

        assert!(bucket.acquire(start).is_ok());
        assert!(bucket.acquire(start).is_ok());
        assert_eq!(bucket.acquire(start), Err(100));
        assert!(bucket.acquire(start + Duration::from_millis(100)).is_ok());
        assert_eq!(bucket.acquire(start + Duration::from_millis(100)), Err(100));
        assert!(bucket.acquire(start + Duration::from_secs(10)).is_ok());
        assert!(bucket.acquire(start + Duration::from_secs(10)).is_ok());
        assert_eq!(bucket.acquire(start + Duration::from_secs(10)), Err(100));
    }

    #[test]
    fn structured_errors_and_rate_limits_carry_machine_readable_data() {
        let error = rate_limited_error(125, &RateLimitConfig::new(80, 40));
        assert_eq!(error.code, error_codes::RATE_LIMITED);
        let data = error.data.expect("rate limit data");
        assert_eq!(data["kind"], "rate_limited");
        assert_eq!(data["retryable"], true);
        assert_eq!(data["retryAfterMs"], 125);
        assert_eq!(data["burst"], 80);
        assert_eq!(data["requestsPerSecond"], 40);

        let invalid = parse_params::<InitializeParams>(serde_json::json!({}))
            .expect_err("missing initialize params must fail");
        let data = invalid.data.expect("invalid params data");
        assert_eq!(data["kind"], "invalid_params");
        assert_eq!(data["retryable"], false);
        assert!(data["details"].as_str().is_some());
    }

    #[tokio::test]
    async fn enqueue_times_out_when_the_write_queue_is_full() {
        let (writer, _receiver) = mpsc::channel::<String>(1);
        enqueue_frame(&writer, "first".to_string(), Duration::from_secs(1))
            .await
            .expect("first frame fits");
        let error = enqueue_frame(&writer, "second".to_string(), Duration::from_millis(10))
            .await
            .expect_err("full queue must time out");
        assert!(
            matches!(&error, Error::Transport(message) if message.contains("write queue full")),
            "unexpected error: {error:?}"
        );
    }

    #[tokio::test]
    async fn state_and_service_methods_are_read_only_workspace_views() {
        use developaa_api::{
            ApiCollection, ApiEnvironment, ApiEnvironmentVariable, ApiHistoryEntry,
        };
        use developaa_database::{
            DatabaseConnectionProfile, DatabaseDriver, DatabaseHistoryEntry, DatabaseHistoryStatus,
        };
        use developaa_protocol::methods::WorkspaceRegisterParams;
        use developaa_protocol::types::WorkspaceId;

        let directory = tempfile::tempdir().expect("temp dir");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");
        let core = Arc::new(Core::open(directory.path().join("data")).expect("core"));
        let project = core
            .register_workspace(WorkspaceRegisterParams {
                workspace_id: WorkspaceId::new(),
                path: project_dir.to_string_lossy().to_string(),
                ide: None,
                language: None,
                framework: None,
            })
            .await
            .expect("register");
        let id = project.id;

        core.save_api_workspace(
            &id,
            vec![ApiCollection {
                id: "col_1".to_string(),
                name: "Users".to_string(),
                folders: vec![],
            }],
            vec![ApiEnvironment {
                id: "env_1".to_string(),
                name: "Development".to_string(),
                variables: vec![ApiEnvironmentVariable {
                    name: "TOKEN".to_string(),
                    value: None,
                    secret: true,
                }],
            }],
        )
        .await
        .expect("save API workspace");
        core.record_api_history(
            &id,
            ApiHistoryEntry {
                id: "hist_1".to_string(),
                method: "GET".to_string(),
                url: "https://api.example.com/users?token=[REDACTED]".to_string(),
                request_name: Some("List users".to_string()),
                environment_name: Some("Development".to_string()),
                status: Some(200),
                status_text: Some("OK".to_string()),
                duration_ms: Some(8),
                error: None,
                recorded_at: "2026-12-17T00:00:00Z".to_string(),
            },
        )
        .await
        .expect("record API history");
        core.save_database_workspace(
            &id,
            vec![DatabaseConnectionProfile {
                id: "profile_1".to_string(),
                name: "Local development".to_string(),
                driver: DatabaseDriver::PostgreSql,
                url: "postgresql://dev@localhost:5432/app".to_string(),
            }],
        )
        .await
        .expect("save database workspace");
        core.record_database_history(
            &id,
            DatabaseHistoryEntry {
                id: "hist_1".to_string(),
                profile_id: Some("profile_1".to_string()),
                profile_name: "Local development".to_string(),
                driver: DatabaseDriver::PostgreSql,
                query: "SELECT 1".to_string(),
                status: DatabaseHistoryStatus::Succeeded,
                duration_ms: Some(2),
                row_count: Some(1),
                error: None,
                recorded_at: "2026-12-17T00:00:00Z".to_string(),
            },
        )
        .await
        .expect("record database history");

        let config = IpcServerConfig::new("token").with_managed_services(|| {
            vec![ManagedServiceInfo {
                pid: 4242,
                workspace_id: "ws-test".to_string(),
                script: "dev".to_string(),
                started_at: "2026-12-17T00:00:00Z".to_string(),
                state: developaa_protocol::types::ManagedServiceState::Running,
            }]
        });

        let api = dispatch(
            &core,
            &config,
            None,
            method::API_GET,
            serde_json::json!({ "workspaceId": id.as_str() }),
        )
        .await
        .expect("api/get");
        assert_eq!(api["collections"][0]["name"], "Users");
        assert_eq!(api["environments"][0]["variables"][0]["secret"], true);
        assert!(api["environments"][0]["variables"][0]
            .get("value")
            .is_none());
        assert_eq!(api["history"][0]["method"], "GET");

        let database = dispatch(
            &core,
            &config,
            None,
            method::DATABASE_GET,
            serde_json::json!({ "workspaceId": id.as_str() }),
        )
        .await
        .expect("database/get");
        assert_eq!(database["profiles"][0]["driver"], "postgresql");
        assert_eq!(database["history"][0]["query"], "SELECT 1");

        let services = dispatch(
            &core,
            &config,
            None,
            method::SERVICES_LIST,
            serde_json::json!({}),
        )
        .await
        .expect("services/list");
        assert_eq!(services[0]["pid"], 4242);
        assert_eq!(services[0]["state"], "running");

        let headless = IpcServerConfig::new("token");
        let no_services = dispatch(
            &core,
            &headless,
            None,
            method::SERVICES_LIST,
            serde_json::json!({}),
        )
        .await
        .expect("headless services/list");
        assert_eq!(no_services, serde_json::json!([]));

        let missing = dispatch(
            &core,
            &headless,
            None,
            method::API_GET,
            serde_json::json!({ "workspaceId": "ws-missing" }),
        )
        .await
        .expect_err("missing workspace must fail");
        assert_eq!(missing.code, error_codes::NOT_FOUND);
    }
}
