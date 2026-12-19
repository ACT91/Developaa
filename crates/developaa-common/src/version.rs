/// Version of the local Developaa protocol. Bump this whenever the wire
/// format changes in a backwards-incompatible way.
pub const PROTOCOL_VERSION: &str = "1.0";

/// Protocol versions this build can speak.
pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &[PROTOCOL_VERSION];

/// Version of this build of the engine. Kept in sync with the workspace
/// version by the release process.
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn is_compatible(client_protocol: &str) -> bool {
    SUPPORTED_PROTOCOL_VERSIONS.contains(&client_protocol)
}

/// Pick a protocol version supported by both sides. The requested version wins
/// when it is supported; otherwise the first mutually supported version in the
/// client's ordered preference list is selected.
pub fn negotiate_protocol_version(
    requested: &str,
    client_supported: &[String],
) -> Option<&'static str> {
    if is_compatible(requested) {
        return SUPPORTED_PROTOCOL_VERSIONS
            .iter()
            .copied()
            .find(|version| *version == requested);
    }
    client_supported.iter().find_map(|candidate| {
        SUPPORTED_PROTOCOL_VERSIONS
            .iter()
            .copied()
            .find(|version| *version == candidate)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_the_requested_version_when_supported() {
        assert_eq!(
            negotiate_protocol_version("1.0", &["999.0".to_string()]),
            Some("1.0")
        );
    }

    #[test]
    fn falls_back_to_an_explicitly_supported_client_version() {
        assert_eq!(
            negotiate_protocol_version("2.0", &["999.0".to_string(), "1.0".to_string()]),
            Some("1.0")
        );
    }

    #[test]
    fn rejects_when_no_version_is_shared() {
        assert_eq!(
            negotiate_protocol_version("2.0", &["999.0".to_string()]),
            None
        );
        assert!(!is_compatible("999.0"));
    }
}
