//! Pure data model for the desktop database inspector.
//!
//! This crate performs no network, file, or credential-store access. The
//! desktop shell owns those boundaries and validates everything through these
//! types before persisting, executing, or exporting.

mod export;
mod history;
mod model;
mod query;
mod secret;

pub use export::*;
pub use history::*;
pub use model::*;
pub use query::*;
pub use secret::*;
