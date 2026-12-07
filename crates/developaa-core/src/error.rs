use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error("project error: {0}")]
    Project(#[from] developaa_projects::Error),

    #[error("diagnostics error: {0}")]
    Diagnostics(#[from] developaa_diagnostics::Error),

    #[error("git error: {0}")]
    Git(#[from] developaa_git::Error),

    #[error("storage error: {0}")]
    Storage(#[from] developaa_storage::Error),

    #[error("workspace not found: {0}")]
    NotFound(String),

    #[error("invalid request: {0}")]
    InvalidRequest(String),

    #[error("internal error: {0}")]
    Internal(String),
}

pub type Result<T> = std::result::Result<T, Error>;
