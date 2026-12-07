pub mod error;
pub mod manager;

pub use error::{Error, Result};
pub use manager::{DiagnosticsManager, MAX_DIAGNOSTICS};
