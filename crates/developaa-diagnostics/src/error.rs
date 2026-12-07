use developaa_protocol::types::WorkspaceId;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error("workspace not found: {0}")]
    NotFound(WorkspaceId),

    #[error("invalid diagnostics payload: {0}")]
    InvalidData(String),

    #[error("diagnostics payload exceeded the {limit} item limit")]
    TooMany { limit: usize },
}

pub type Result<T> = std::result::Result<T, Error>;
