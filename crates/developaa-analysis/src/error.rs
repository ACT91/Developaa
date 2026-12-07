use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error("analysis failed: {0}")]
    AnalysisFailed(String),

    #[error("invalid analysis type: {0}")]
    InvalidAnalysisType(String),
}

pub type Result<T> = std::result::Result<T, Error>;
