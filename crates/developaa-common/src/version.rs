/// Version of the local Developaa protocol. Bump this whenever the wire
/// format changes in a backwards-incompatible way.
pub const PROTOCOL_VERSION: &str = "1.0";

/// Version of this build of the engine. Kept in sync with the workspace
/// version by the release process.
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn is_compatible(client_protocol: &str) -> bool {
    client_protocol == PROTOCOL_VERSION
}
