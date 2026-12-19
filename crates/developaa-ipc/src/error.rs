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
    Rpc { code: i64, message: String },

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
