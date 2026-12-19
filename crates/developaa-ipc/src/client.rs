//! Reusable local IPC client for task-oriented CLI commands.
//!
//! The client performs the authenticated initialize handshake, then sends
//! bounded JSON-RPC requests while ignoring live-update notifications that
//! arrive on the same connection. It never logs or returns the runtime token.

use std::path::PathBuf;
use std::time::Duration;

use developaa_common::version::{is_compatible, PROTOCOL_VERSION, SUPPORTED_PROTOCOL_VERSIONS};
use developaa_protocol::message::{RequestId, RpcRequest, RpcResponse, JSONRPC_VERSION};
use developaa_protocol::methods::{method, ClientInfo, InitializeParams, InitializeResult};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::io::{BufReader, ReadHalf, WriteHalf};

use crate::error::{Error, Result};
use crate::transport::{connect, encode_frame, read_frame, write_frame, IpcStream};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Connected and initialized IPC client.
pub struct IpcClient {
    reader: BufReader<ReadHalf<IpcStream>>,
    writer: WriteHalf<IpcStream>,
    next_id: i64,
}

impl IpcClient {
    /// Connect and complete the initialize handshake with the given runtime
    /// token. Handshake failures return a protocol error from the server (for
    /// example an unauthorized or unsupported-version response).
    pub async fn connect(
        endpoint: impl Into<PathBuf>,
        token: &str,
        client: ClientInfo,
    ) -> Result<(Self, InitializeResult)> {
        let stream = connect(endpoint).await?;
        let (read_half, write_half) = tokio::io::split(stream);
        let mut instance = Self {
            reader: BufReader::new(read_half),
            writer: write_half,
            next_id: 1,
        };
        let params = serde_json::to_value(InitializeParams {
            token: token.to_string(),
            protocol_version: PROTOCOL_VERSION.to_string(),
            supported_protocol_versions: SUPPORTED_PROTOCOL_VERSIONS
                .iter()
                .map(|version| (*version).to_string())
                .collect(),
            client,
        })?;
        let initialized: InitializeResult = instance
            .request_with_timeout(method::INITIALIZE, params, Some(HANDSHAKE_TIMEOUT))
            .await?;
        if !is_compatible(&initialized.protocol_version) {
            return Err(Error::Protocol(format!(
                "server selected unsupported protocol version {}",
                initialized.protocol_version
            )));
        }
        Ok((instance, initialized))
    }

    /// Send one request and decode its result. Live-update notifications are
    /// skipped until the response with the matching request ID arrives.
    pub async fn request<T: DeserializeOwned>(&mut self, method: &str, params: Value) -> Result<T> {
        self.request_with_timeout(method, params, Some(DEFAULT_REQUEST_TIMEOUT))
            .await
    }

    /// Send one request with an explicit timeout. A `None` timeout waits for
    /// the server-owned operation to finish.
    pub async fn request_with_timeout<T: DeserializeOwned>(
        &mut self,
        method: &str,
        params: Value,
        timeout: Option<Duration>,
    ) -> Result<T> {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        let request = RpcRequest {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id: RequestId::Number(id),
            method: method.to_string(),
            params,
        };
        let frame = encode_frame(&request)?;
        let writer = &mut self.writer;
        let reader = &mut self.reader;

        let exchange = async move {
            write_frame(writer, &frame).await?;
            loop {
                let Some(frame) = read_frame(reader).await? else {
                    return Err(Error::Transport(
                        "connection closed before a response arrived".to_string(),
                    ));
                };
                if frame.trim().is_empty() {
                    continue;
                }
                let value: Value = serde_json::from_str(&frame)?;
                let Some(object) = value.as_object() else {
                    continue;
                };
                if object.get("id").and_then(Value::as_i64) != Some(id) {
                    // Server notifications (project/updated, projects/changed)
                    // carry no matching id; ignore them for request/response.
                    continue;
                }
                let response: RpcResponse = serde_json::from_value(value)?;
                if let Some(error) = response.error {
                    return Err(Error::Rpc {
                        code: error.code,
                        message: error.message,
                        data: error.data,
                    });
                }
                let result = response.result.unwrap_or(Value::Null);
                return serde_json::from_value::<T>(result).map_err(Error::from);
            }
        };

        match timeout {
            Some(limit) => tokio::time::timeout(limit, exchange).await.map_err(|_| {
                Error::Transport(format!("timed out waiting for method '{method}'"))
            })?,
            None => exchange.await,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use developaa_protocol::methods::Pong;
    use tokio::io::{AsyncWrite, BufReader};

    use super::*;
    use crate::transport::{encode_frame, read_frame, write_frame, IpcListener};

    async fn write_json<W: AsyncWrite + Unpin>(writer: &mut W, value: Value) {
        let frame = encode_frame(&value).expect("encode frame");
        write_frame(writer, &frame).await.expect("write frame");
    }

    fn initialize_result(id: i64) -> Value {
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "1.0",
                "serverVersion": "0.1.0",
                "capabilities": {
                    "diagnostics": true,
                    "git": true,
                    "activity": true,
                    "analysis": true,
                    "liveUpdates": true,
                    "supportedMethods": ["ping", "project/list", "project/get"],
                    "rateLimit": { "burst": 80, "requestsPerSecond": 40 }
                },
                "connectionId": "test-connection"
            }
        })
    }

    #[tokio::test]
    async fn skips_notifications_and_maps_rpc_errors() {
        let endpoint = test_endpoint();
        let listener = IpcListener::bind(&endpoint).expect("bind IPC endpoint");
        let server = tokio::spawn(async move {
            let stream = listener.accept().await.expect("accept client");
            let (read, mut write) = tokio::io::split(stream);
            let mut reader = BufReader::new(read);

            let init: Value = serde_json::from_str(
                &read_frame(&mut reader)
                    .await
                    .expect("read initialize")
                    .expect("initialize frame"),
            )
            .expect("decode initialize");
            assert_eq!(init["method"], "initialize");
            assert_eq!(init["params"]["token"], "secret-token");
            assert_eq!(init["params"]["protocolVersion"], "1.0");
            assert_eq!(
                init["params"]["supportedProtocolVersions"],
                serde_json::json!(["1.0"])
            );
            let init_id = init["id"].as_i64().expect("initialize id");

            // A notification arriving before the response must be skipped.
            write_json(
                &mut write,
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "method": "project/updated",
                    "params": {}
                }),
            )
            .await;
            write_json(&mut write, initialize_result(init_id)).await;

            let ping: Value = serde_json::from_str(
                &read_frame(&mut reader)
                    .await
                    .expect("read ping")
                    .expect("ping frame"),
            )
            .expect("decode ping");
            assert_eq!(ping["method"], method::PING);
            let ping_id = ping["id"].as_i64().expect("ping id");
            write_json(
                &mut write,
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "method": "projects/changed",
                    "params": { "projects": [] }
                }),
            )
            .await;
            write_json(
                &mut write,
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": ping_id,
                    "result": { "version": "0.1.0", "uptime_seconds": 7 }
                }),
            )
            .await;

            let missing: Value = serde_json::from_str(
                &read_frame(&mut reader)
                    .await
                    .expect("read project/get")
                    .expect("project/get frame"),
            )
            .expect("decode project/get");
            assert_eq!(missing["method"], "project/get");
            let missing_id = missing["id"].as_i64().expect("project/get id");
            write_json(
                &mut write,
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": missing_id,
                    "error": {
                        "code": -32004,
                        "message": "workspace not found",
                        "data": { "kind": "not_found", "retryable": false }
                    }
                }),
            )
            .await;
        });

        let client_info = ClientInfo {
            name: "developaa-test-cli".to_string(),
            version: "0.1.0".to_string(),
            kind: "cli".to_string(),
        };
        let (mut client, initialized) = IpcClient::connect(&endpoint, "secret-token", client_info)
            .await
            .expect("connect and initialize");
        assert_eq!(initialized.protocol_version, "1.0");
        assert_eq!(initialized.connection_id, "test-connection");
        assert!(initialized.capabilities.supports_method("project/get"));
        assert_eq!(
            initialized.capabilities.rate_limit,
            Some(developaa_protocol::methods::RateLimitCapability {
                burst: 80,
                requests_per_second: 40,
            })
        );

        let pong: Pong = client
            .request(method::PING, serde_json::json!({}))
            .await
            .expect("ping request");
        assert_eq!(pong.version, "0.1.0");
        assert_eq!(pong.uptime_seconds, 7);

        let error = client
            .request::<Value>(
                "project/get",
                serde_json::json!({ "workspaceId": "missing" }),
            )
            .await
            .expect_err("missing workspace must fail");
        match &error {
            Error::Rpc {
                code,
                message,
                data,
            } => {
                assert_eq!(*code, -32004);
                assert_eq!(message, "workspace not found");
                assert_eq!(
                    data.as_ref().and_then(|value| value.get("kind")),
                    Some(&Value::String("not_found".to_string()))
                );
            }
            other => panic!("unexpected error: {other:?}"),
        }
        assert_eq!(error.rpc_kind(), Some("not_found"));
        assert_eq!(error.retryable(), Some(false));

        server.await.expect("server task");
    }

    #[tokio::test]
    async fn bounds_request_wait_with_a_timeout() {
        let endpoint = test_endpoint();
        let listener = IpcListener::bind(&endpoint).expect("bind IPC endpoint");
        let server = tokio::spawn(async move {
            let stream = listener.accept().await.expect("accept client");
            let (read, mut write) = tokio::io::split(stream);
            let mut reader = BufReader::new(read);
            let init: Value = serde_json::from_str(
                &read_frame(&mut reader)
                    .await
                    .expect("read initialize")
                    .expect("initialize frame"),
            )
            .expect("decode initialize");
            let init_id = init["id"].as_i64().expect("initialize id");
            write_json(&mut write, initialize_result(init_id)).await;
            let _request = read_frame(&mut reader).await.expect("read request");
            tokio::time::sleep(Duration::from_secs(30)).await;
        });

        let client_info = ClientInfo {
            name: "developaa-test-cli".to_string(),
            version: "0.1.0".to_string(),
            kind: "cli".to_string(),
        };
        let (mut client, _) = IpcClient::connect(&endpoint, "secret-token", client_info)
            .await
            .expect("connect and initialize");
        let error = client
            .request_with_timeout::<Value>(
                method::PING,
                serde_json::json!({}),
                Some(Duration::from_millis(100)),
            )
            .await
            .expect_err("request must time out");
        assert!(
            matches!(&error, Error::Transport(message) if message.contains("timed out waiting for method 'ping'")),
            "unexpected error: {error:?}"
        );

        server.abort();
        let _ = server.await;
    }

    fn test_endpoint() -> PathBuf {
        let id = uuid::Uuid::new_v4();
        #[cfg(windows)]
        {
            PathBuf::from(format!(r"\\.\pipe\developaa-ipc-client-test-{id}"))
        }
        #[cfg(target_os = "macos")]
        {
            PathBuf::from(format!("/tmp/dv-cli-{id}.sock"))
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            std::env::temp_dir()
                .join(format!("developaa-ipc-client-test-{id}"))
                .join("runtime.sock")
        }
    }
}
