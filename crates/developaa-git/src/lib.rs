pub mod collector;
pub mod error;
pub mod manager;

pub use collector::{collect_status, parse_status};
pub use error::{Error, Result};
pub use manager::GitManager;
