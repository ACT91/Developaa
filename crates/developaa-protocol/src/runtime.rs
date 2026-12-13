use std::path::Path;

use serde::{Deserialize, Serialize};

/// Handshake file written by the core so IDE extensions can discover the
/// endpoint and authenticate. The file lives in the user's local data
/// directory and is readable only by that user (0600 on Unix).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeInfo {
    pub endpoint: String,
    pub token: String,
    pub pid: u32,
    pub protocol_version: String,
    pub server_version: String,
    pub started_at: String,
}

impl RuntimeInfo {
    pub fn read(path: &Path) -> std::io::Result<Self> {
        let data = std::fs::read(path)?;
        serde_json::from_slice(&data).map_err(std::io::Error::other)
    }

    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let data = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, data)?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_file_round_trips_and_is_private_on_unix() {
        let directory =
            std::env::temp_dir().join(format!("developaa-runtime-info-{}", uuid::Uuid::new_v4()));
        let path = directory.join("runtime.json");
        let expected = RuntimeInfo {
            endpoint: "local-endpoint".into(),
            token: "test-token".into(),
            pid: std::process::id(),
            protocol_version: "1.0.0".into(),
            server_version: "0.1.0".into(),
            started_at: "2026-12-13T00:00:00Z".into(),
        };

        expected.write(&path).expect("write runtime file");
        let actual = RuntimeInfo::read(&path).expect("read runtime file");
        assert_eq!(actual.endpoint, expected.endpoint);
        assert_eq!(actual.token, expected.token);
        assert_eq!(actual.pid, expected.pid);
        assert_eq!(actual.protocol_version, expected.protocol_version);
        assert_eq!(actual.server_version, expected.server_version);
        assert_eq!(actual.started_at, expected.started_at);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path)
                .expect("inspect runtime file")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600, "runtime token file must be owner-only");
        }

        std::fs::remove_dir_all(directory).expect("remove runtime fixture");
    }
}
