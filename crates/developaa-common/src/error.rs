use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error("could not resolve application directory: {0}")]
    Directory(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
