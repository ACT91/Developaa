//! Pure data model for the desktop API inspector.
//!
//! This crate performs no network, file, or credential-store access. The
//! desktop shell owns those boundaries and validates everything through these
//! types before persisting or sending a request.

mod export;
mod history;
mod model;
mod request;
mod secret;
mod template;

pub use export::*;
pub use history::*;
pub use model::*;
pub use request::*;
pub use secret::*;
pub use template::*;
