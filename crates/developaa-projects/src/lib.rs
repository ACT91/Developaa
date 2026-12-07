pub mod detect;
pub mod error;
pub mod manager;

pub use detect::{detect_project, DetectedProject};
pub use error::{Error, Result};
pub use manager::ProjectManager;
