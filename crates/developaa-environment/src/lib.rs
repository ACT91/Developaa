//! Shared, read-only local environment inspection.
//!
//! This crate owns the environment-requirement comparison and listening-port
//! collection used by both the desktop shell and the engine's local IPC
//! surface. It performs no writes, installs nothing, and contacts no network.

pub mod environment;
pub mod ports;
