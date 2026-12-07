use developaa_protocol::types::WorkspaceId;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error("workspace already registered: {0}")]
    AlreadyRegistered(WorkspaceId),

    #[error("workspace not found: {0}")]
    NotFound(WorkspaceId),

    #[error("invalid project path: {0}")]
    InvalidPath(String),
}

pub type Result<T> = std::result::Result<T, Error>;
