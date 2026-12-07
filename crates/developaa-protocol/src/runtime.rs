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
