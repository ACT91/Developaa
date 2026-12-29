use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error("git command failed: {0}")]
    Command(String),

    #[error("could not parse git output: {0}")]
    Parse(String),

    #[error("invalid git path: {0}")]
    InvalidPath(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
