use serde_json::Value;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error("transport error: {0}")]
    Transport(String),

    #[error("protocol error: {0}")]
    Protocol(String),

    #[error("frame exceeded the maximum size of {limit} bytes")]
    FrameTooLarge { limit: usize },

    #[error("authentication failed")]
    Unauthorized,

    #[error("request failed ({code}): {message}")]
    Rpc {
        code: i64,
        message: String,
        data: Option<Value>,
    },

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

impl Error {
    pub fn rpc_kind(&self) -> Option<&str> {
        match self {
            Error::Rpc { data, .. } => data
                .as_ref()
                .and_then(|value| value.get("kind"))
                .and_then(Value::as_str),
            _ => None,
        }
    }

    pub fn retryable(&self) -> Option<bool> {
        match self {
            Error::Rpc { data, .. } => data
                .as_ref()
                .and_then(|value| value.get("retryable"))
                .and_then(Value::as_bool),
            _ => None,
        }
    }

    pub fn retry_after_ms(&self) -> Option<u64> {
        match self {
            Error::Rpc { data, .. } => data
                .as_ref()
                .and_then(|value| value.get("retryAfterMs"))
                .and_then(Value::as_u64),
            _ => None,
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
