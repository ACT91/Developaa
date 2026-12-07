use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error("invalid message: {0}")]
    InvalidMessage(String),

    #[error("unsupported protocol version: expected {expected}, got {actual}")]
    VersionMismatch { expected: String, actual: String },

    #[error("authentication failed")]
    Authentication,

    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
