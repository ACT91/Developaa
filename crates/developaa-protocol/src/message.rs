use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Error, Result};

pub const JSONRPC_VERSION: &str = "2.0";

/// JSON-RPC allows a numeric id, a string id, or null for responses to
/// malformed requests. Notifications omit the id entirely.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(untagged)]
pub enum RequestId {
    Null,
    Number(i64),
    String(String),
}

impl RequestId {
    pub fn as_string(&self) -> String {
        match self {
            RequestId::Null => "null".to_string(),
            RequestId::Number(value) => value.to_string(),
            RequestId::String(value) => value.clone(),
        }
    }
}

impl From<i64> for RequestId {
    fn from(value: i64) -> Self {
        RequestId::Number(value)
    }
}

impl From<u64> for RequestId {
    fn from(value: u64) -> Self {
        RequestId::Number(value as i64)
    }
}

impl From<&str> for RequestId {
    fn from(value: &str) -> Self {
        RequestId::String(value.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcRequest {
    #[serde(default = "jsonrpc_version")]
    pub jsonrpc: String,
    pub id: RequestId,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcNotification {
    #[serde(default = "jsonrpc_version")]
    pub jsonrpc: String,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcErrorObject {
    pub code: i64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcErrorObject {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    pub fn with_data(code: i64, message: impl Into<String>, data: Value) -> Self {
        Self {
            code,
            message: message.into(),
            data: Some(data),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcResponse {
    #[serde(default = "jsonrpc_version")]
    pub jsonrpc: String,
    pub id: RequestId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcErrorObject>,
}

impl RpcResponse {
    pub fn success<T: Serialize>(id: RequestId, result: T) -> Self {
        match serde_json::to_value(result) {
            Ok(value) => Self {
                jsonrpc: JSONRPC_VERSION.to_string(),
                id,
                result: Some(value),
                error: None,
            },
            Err(error) => Self::failure(
                id,
                RpcErrorObject::with_data(
                    error_codes::INTERNAL_ERROR,
                    format!("failed to serialize response: {error}"),
                    serde_json::json!({
                        "kind": error_kinds::INTERNAL_ERROR,
                        "retryable": false,
                    }),
                ),
            ),
        }
    }

    pub fn failure(id: RequestId, error: RpcErrorObject) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id,
            result: None,
            error: Some(error),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum IncomingMessage {
    Request(RpcRequest),
    Notification(RpcNotification),
}

impl IncomingMessage {
    pub fn method(&self) -> &str {
        match self {
            IncomingMessage::Request(request) => &request.method,
            IncomingMessage::Notification(notification) => &notification.method,
        }
    }

    pub fn params(&self) -> &Value {
        match self {
            IncomingMessage::Request(request) => &request.params,
            IncomingMessage::Notification(notification) => &notification.params,
        }
    }

    pub fn request_id(&self) -> Option<&RequestId> {
        match self {
            IncomingMessage::Request(request) => Some(&request.id),
            IncomingMessage::Notification(_) => None,
        }
    }
}

/// Parse a single JSON-RPC frame, rejecting responses from clients (the
/// local protocol is request/notification only in the client to server
/// direction).
pub fn parse_incoming(line: &str) -> Result<IncomingMessage> {
    let value: Value = serde_json::from_str(line)?;
    let object = value
        .as_object()
        .ok_or_else(|| Error::InvalidMessage("frame must be a JSON object".to_string()))?;

    if object.get("jsonrpc").and_then(Value::as_str) != Some(JSONRPC_VERSION) {
        return Err(Error::InvalidMessage(
            "missing or unsupported jsonrpc version".to_string(),
        ));
    }

    let method = object
        .get("method")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::InvalidMessage("missing method".to_string()))?;

    if method.is_empty() {
        return Err(Error::InvalidMessage(
            "method must not be empty".to_string(),
        ));
    }

    let has_id = object.contains_key("id") && !object.get("id").is_some_and(Value::is_null);

    if has_id {
        let request: RpcRequest = serde_json::from_value(value)?;
        Ok(IncomingMessage::Request(request))
    } else {
        let notification: RpcNotification = serde_json::from_value(value)?;
        Ok(IncomingMessage::Notification(notification))
    }
}

fn jsonrpc_version() -> String {
    JSONRPC_VERSION.to_string()
}

pub mod error_codes {
    pub const PARSE_ERROR: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    pub const INTERNAL_ERROR: i64 = -32603;
    pub const UNAUTHORIZED: i64 = -32001;
    pub const UNSUPPORTED_VERSION: i64 = -32002;
    pub const NOT_FOUND: i64 = -32004;
    pub const NOT_INITIALIZED: i64 = -32005;
    pub const RATE_LIMITED: i64 = -32006;
}

/// Stable machine-readable labels carried in error `data.kind`.
pub mod error_kinds {
    pub const PARSE_ERROR: &str = "parse_error";
    pub const INVALID_REQUEST: &str = "invalid_request";
    pub const METHOD_NOT_FOUND: &str = "method_not_found";
    pub const INVALID_PARAMS: &str = "invalid_params";
    pub const INTERNAL_ERROR: &str = "internal_error";
    pub const UNAUTHORIZED: &str = "unauthorized";
    pub const UNSUPPORTED_VERSION: &str = "unsupported_version";
    pub const NOT_FOUND: &str = "not_found";
    pub const NOT_INITIALIZED: &str = "not_initialized";
    pub const RATE_LIMITED: &str = "rate_limited";
    pub const HANDSHAKE_TIMEOUT: &str = "handshake_timeout";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_request_and_notification() {
        let request = parse_incoming(r#"{"jsonrpc":"2.0","id":7,"method":"ping","params":{}}"#)
            .expect("request should parse");
        assert!(matches!(request, IncomingMessage::Request(_)));
        assert_eq!(request.method(), "ping");

        let notification =
            parse_incoming(r#"{"jsonrpc":"2.0","method":"activity/publish","params":{}}"#)
                .expect("notification should parse");
        assert!(matches!(notification, IncomingMessage::Notification(_)));
    }

    #[test]
    fn rejects_missing_version() {
        let result = parse_incoming(r#"{"id":1,"method":"ping"}"#);
        assert!(result.is_err());
    }

    #[test]
    fn response_serializes_without_nulls() {
        let response = RpcResponse::success(RequestId::Number(1), serde_json::json!({"ok": true}));
        let encoded = serde_json::to_string(&response).expect("serialize");
        assert!(!encoded.contains("error"));
        assert!(encoded.contains("\"result\""));
    }
}
