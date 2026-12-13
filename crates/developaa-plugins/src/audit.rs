use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

use crate::{PluginError, Result};

const MAX_AUDIT_BYTES: u64 = 1024 * 1024;
const MAX_AUDIT_EVENT_BYTES: usize = 8 * 1024;
const MAX_AUDIT_READ_BYTES: u64 = 4 * 1024 * 1024;

/// One local plugin lifecycle or capability event.
///
/// Audit records intentionally contain plugin identity and outcome metadata
/// only. They never include capability payloads, workspace source, or secrets.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct AuditEvent {
    pub timestamp: String,
    pub action: String,
    pub plugin_id: String,
    pub version: String,
    pub publisher: String,
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl AuditEvent {
    pub fn new(
        action: impl Into<String>,
        plugin_id: impl Into<String>,
        version: impl Into<String>,
        publisher: impl Into<String>,
        outcome: impl Into<String>,
        detail: Option<String>,
    ) -> Self {
        Self {
            timestamp: OffsetDateTime::now_utc()
                .format(&Rfc3339)
                .expect("current UTC timestamp should fit RFC 3339"),
            action: action.into(),
            plugin_id: plugin_id.into(),
            version: version.into(),
            publisher: publisher.into(),
            outcome: outcome.into(),
            detail: detail.map(|value| value.chars().take(500).collect()),
        }
    }
}

fn audit_directory(store: &Path, create: bool) -> Result<Option<PathBuf>> {
    let root = store.join(".state");
    match fs::symlink_metadata(&root) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            return Err(PluginError::InvalidPackage(
                "plugin state path is not a real directory".into(),
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && !create => {
            return Ok(None);
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(&root)
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        }
        Err(error) => return Err(PluginError::InvalidPackage(error.to_string())),
    }
    Ok(Some(root))
}

pub fn audit_log_path(store: impl AsRef<Path>) -> Result<PathBuf> {
    let directory = audit_directory(store.as_ref(), true)?.ok_or_else(|| {
        PluginError::InvalidPackage("plugin state directory is unavailable".into())
    })?;
    Ok(directory.join("audit.log"))
}

/// Append one event to `<store>/.state/audit.log`.
///
/// The log rotates at 1 MiB so a long-running installation cannot grow it
/// without bound. Audit write failures are returned to the caller; they must
/// not be silently ignored by lifecycle commands.
pub fn append_audit_event(store: impl AsRef<Path>, event: &AuditEvent) -> Result<()> {
    let path = audit_log_path(store)?;
    let metadata = fs::symlink_metadata(&path);
    match metadata {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            return Err(PluginError::InvalidPackage(
                "plugin audit log is not a regular file".into(),
            ));
        }
        Ok(metadata) if metadata.len() >= MAX_AUDIT_BYTES => {
            let rotated = path.with_extension("log.1");
            if rotated.exists() {
                fs::remove_file(&rotated)
                    .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
            }
            fs::rename(&path, &rotated)
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(PluginError::InvalidPackage(error.to_string())),
    }

    let mut encoded = serde_json::to_vec(event)
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    encoded.push(b'\n');
    if encoded.len() > MAX_AUDIT_EVENT_BYTES {
        return Err(PluginError::InvalidPackage(
            "plugin audit event is too large".into(),
        ));
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    file.write_all(&encoded)
        .and_then(|_| file.sync_data())
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))
}

/// Read the newest audit events, oldest first.
pub fn read_audit_log(store: impl AsRef<Path>, limit: usize) -> Result<Vec<AuditEvent>> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let Some(directory) = audit_directory(store.as_ref(), false)? else {
        return Ok(Vec::new());
    };
    let path = directory.join("audit.log");
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(PluginError::InvalidPackage(error.to_string())),
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(PluginError::InvalidPackage(
            "plugin audit log is not a regular file".into(),
        ));
    }
    let reader = BufReader::new(
        fs::File::open(&path).map_err(|error| PluginError::InvalidPackage(error.to_string()))?,
    );
    let mut events = Vec::new();
    let mut bytes = 0_u64;
    for line in reader.lines() {
        let line = line.map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        bytes = bytes.saturating_add(line.len() as u64 + 1);
        if bytes > MAX_AUDIT_READ_BYTES {
            break;
        }
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(event) = serde_json::from_str::<AuditEvent>(&line) {
            events.push(event);
            if events.len() > limit {
                events.remove(0);
            }
        }
    }
    Ok(events)
}

/// Append a capability denial or invocation failure without allowing an audit
/// write failure to replace the original plugin error.
pub(crate) fn append_audit_failure(
    store: &Path,
    plugin_id: &str,
    version: &str,
    publisher: &str,
    capability: &str,
    error: &PluginError,
) {
    let outcome = match error {
        PluginError::PermissionDenied(_) => "denied",
        _ => "failed",
    };
    let event = AuditEvent::new(
        "capability",
        plugin_id,
        version,
        publisher,
        outcome,
        Some(format!("{capability}: {error}")),
    );
    let _ = append_audit_event(store, &event);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_events_are_appended_and_read_back_in_order() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("plugins");
        fs::create_dir_all(&store).unwrap();
        for index in 0..3 {
            append_audit_event(
                &store,
                &AuditEvent::new(
                    "install",
                    "dev.example.audit",
                    format!("1.0.{index}"),
                    "Tests",
                    "success",
                    None,
                ),
            )
            .unwrap();
        }
        let events = read_audit_log(&store, 2).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].version, "1.0.1");
        assert_eq!(events[1].version, "1.0.2");
        assert!(audit_log_path(&store).unwrap().is_file());
    }

    #[test]
    fn audit_log_rotates_before_appending_when_full() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("plugins");
        let path = audit_log_path(&store).unwrap();
        fs::write(&path, vec![b'x'; MAX_AUDIT_BYTES as usize]).unwrap();
        append_audit_event(
            &store,
            &AuditEvent::new(
                "update",
                "dev.example.audit",
                "2.0.0",
                "Tests",
                "success",
                None,
            ),
        )
        .unwrap();
        assert!(path.with_extension("log.1").is_file());
        let events = read_audit_log(&store, 10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].version, "2.0.0");
    }
}
