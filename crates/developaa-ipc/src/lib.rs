pub mod client;
pub mod error;
pub mod server;
pub mod transport;

pub use client::IpcClient;
pub use error::{Error, Result};
pub use server::{IpcServer, IpcServerConfig, RateLimitConfig};
pub use transport::{
    connect, encode_frame, read_frame, write_frame, IpcListener, IpcStream, MAX_FRAME_BYTES,
};
