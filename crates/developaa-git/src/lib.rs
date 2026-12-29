pub mod collector;
pub mod error;
pub mod manager;

pub use collector::{collect_file_diff, collect_status, parse_status, validate_diff_path};
pub use error::{Error, Result};
pub use manager::GitManager;
