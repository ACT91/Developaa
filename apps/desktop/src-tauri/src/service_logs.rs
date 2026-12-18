use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use developaa_protocol::types::now;
use serde::{Deserialize, Serialize};

use crate::log_redaction::redact_credential_patterns;

pub(crate) const MAX_PERSISTED_SERVICE_LOG_LINES: usize = 500;
pub(crate) const MAX_PERSISTED_SERVICE_LOG_BYTES: usize = 256 * 1024;
pub(crate) const MAX_PERSISTED_SERVICE_LOG_LINE_BYTES: usize = 8 * 1024;
const MAX_PERSISTED_SERVICE_LOGS_RETURNED: usize = 2_000;
const MAX_SERVICE_LOG_READ_BYTES: u64 = 4 * 1024 * 1024;
const SETTINGS_FILE: &str = "settings.json";

#[derive(Debug, Clone, Copy)]
struct ServiceLogLimits {
    max_lines: usize,
    max_bytes: usize,
    max_line_bytes: usize,
}

impl Default for ServiceLogLimits {
    fn default() -> Self {
        Self {
            max_lines: MAX_PERSISTED_SERVICE_LOG_LINES,
            max_bytes: MAX_PERSISTED_SERVICE_LOG_BYTES,
            max_line_bytes: MAX_PERSISTED_SERVICE_LOG_LINE_BYTES,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ServiceLogSettings {
    pub enabled: bool,
    pub max_lines_per_workspace: usize,
    pub max_bytes_per_workspace: usize,
    pub max_line_bytes: usize,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersistedServiceLogLine {
    pub at: String,
    pub workspace_id: String,
    pub pid: u32,
    pub script: String,
    pub stream: String,
    pub line: String,
}

#[derive(Debug, Deserialize, Serialize)]
struct ServiceLogPreference {
    enabled: bool,
}

struct ServiceLogState {
    line_counts: HashMap<String, usize>,
}

pub(crate) struct ServiceLogStore {
    directory: PathBuf,
    enabled: AtomicBool,
    limits: ServiceLogLimits,
    state: Mutex<ServiceLogState>,
}

impl ServiceLogStore {
    pub(crate) fn open(data_dir: &Path) -> Self {
        Self::open_with_limits(data_dir, ServiceLogLimits::default())
    }

    fn open_with_limits(data_dir: &Path, limits: ServiceLogLimits) -> Self {
        let directory = data_dir.join("service-logs");
        let enabled = load_enabled(&directory).unwrap_or(false);
        Self {
            directory,
            enabled: AtomicBool::new(enabled),
            limits,
            state: Mutex::new(ServiceLogState {
                line_counts: HashMap::new(),
            }),
        }
    }

    pub(crate) fn settings(&self) -> ServiceLogSettings {
        ServiceLogSettings {
            enabled: self.enabled.load(Ordering::SeqCst),
            max_lines_per_workspace: self.limits.max_lines,
            max_bytes_per_workspace: self.limits.max_bytes,
            max_line_bytes: self.limits.max_line_bytes,
        }
    }

    pub(crate) fn set_enabled(&self, enabled: bool) -> Result<ServiceLogSettings, String> {
        let _guard = self
            .state
            .lock()
            .map_err(|_| "Service log store is unavailable.".to_string())?;
        fs::create_dir_all(&self.directory)
            .map_err(|error| format!("Could not create the service log directory: {error}"))?;
        let preference = ServiceLogPreference { enabled };
        let mut content = serde_json::to_vec_pretty(&preference)
            .map_err(|error| format!("Could not encode service log settings: {error}"))?;
        content.push(b'\n');
        let settings_path = self.directory.join(SETTINGS_FILE);
        fs::write(&settings_path, content)
            .map_err(|error| format!("Could not save service log settings: {error}"))?;
        self.enabled.store(enabled, Ordering::SeqCst);
        Ok(self.settings())
    }

    pub(crate) fn record(
        &self,
        workspace_id: &str,
        pid: u32,
        script: &str,
        stream: &str,
        line: &str,
    ) -> Result<(), String> {
        if !self.enabled.load(Ordering::SeqCst) {
            return Ok(());
        }
        let (sanitized, _) = redact_credential_patterns(line);
        let line = truncate_log_field(&sanitized, self.limits.max_line_bytes);
        let record = PersistedServiceLogLine {
            at: now(),
            workspace_id: workspace_id.to_string(),
            pid,
            script: script.to_string(),
            stream: stream.to_string(),
            line,
        };
        let mut entry = serde_json::to_vec(&record)
            .map_err(|error| format!("Could not encode persisted service output: {error}"))?;
        entry.push(b'\n');

        let mut state = self
            .state
            .lock()
            .map_err(|_| "Service log store is unavailable.".to_string())?;
        if !self.enabled.load(Ordering::SeqCst) {
            return Ok(());
        }
        fs::create_dir_all(&self.directory)
            .map_err(|error| format!("Could not create the service log directory: {error}"))?;
        let file_name = workspace_file_name(workspace_id);
        let path = self.directory.join(&file_name);
        let existing_lines = match state.line_counts.get(&file_name).copied() {
            Some(count) => count,
            None => count_lines(&path)?,
        };
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|error| format!("Could not open the persisted service log: {error}"))?;
        file.write_all(&entry)
            .map_err(|error| format!("Could not append persisted service output: {error}"))?;
        let size = file
            .metadata()
            .map_err(|error| format!("Could not inspect the persisted service log: {error}"))?
            .len();
        drop(file);

        let line_count = existing_lines.saturating_add(1);
        state.line_counts.insert(file_name.clone(), line_count);
        if line_count > self.limits.max_lines.saturating_mul(2)
            || size > (self.limits.max_bytes as u64).saturating_mul(2)
        {
            self.compact_file(&path, &mut state, &file_name)?;
        }
        Ok(())
    }

    pub(crate) fn read_workspace(
        &self,
        workspace_id: &str,
    ) -> Result<Vec<PersistedServiceLogLine>, String> {
        let _guard = self
            .state
            .lock()
            .map_err(|_| "Service log store is unavailable.".to_string())?;
        let path = self.workspace_path(workspace_id);
        match read_file_tail(&path)? {
            Some(raw) => Ok(bounded_tail_records(&raw, self.limits)),
            None => Ok(Vec::new()),
        }
    }

    pub(crate) fn read_all(&self) -> Result<Vec<PersistedServiceLogLine>, String> {
        let _guard = self
            .state
            .lock()
            .map_err(|_| "Service log store is unavailable.".to_string())?;
        let entries = match fs::read_dir(&self.directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(format!(
                    "Could not read the service log directory: {error}"
                ))
            }
        };
        let mut lines = Vec::new();
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if !file_type.is_file() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().into_owned();
            if file_name.starts_with('.') || !file_name.ends_with(".jsonl") {
                continue;
            }
            if let Some(raw) = read_file_tail(&entry.path())? {
                lines.extend(bounded_tail_records(&raw, self.limits));
            }
        }
        lines.sort_by(|left, right| left.at.cmp(&right.at));
        if lines.len() > MAX_PERSISTED_SERVICE_LOGS_RETURNED {
            let drop = lines.len() - MAX_PERSISTED_SERVICE_LOGS_RETURNED;
            lines.drain(..drop);
        }
        Ok(lines)
    }

    pub(crate) fn clear_workspace(&self, workspace_id: &str) -> Result<(), String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "Service log store is unavailable.".to_string())?;
        let file_name = workspace_file_name(workspace_id);
        let path = self.directory.join(&file_name);
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "Could not clear persisted service logs for this workspace: {error}"
                ))
            }
        }
        state.line_counts.remove(&file_name);
        Ok(())
    }

    pub(crate) fn clear_all(&self) -> Result<(), String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "Service log store is unavailable.".to_string())?;
        let entries = match fs::read_dir(&self.directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                state.line_counts.clear();
                return Ok(());
            }
            Err(error) => {
                return Err(format!(
                    "Could not read the service log directory: {error}"
                ))
            }
        };
        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().into_owned();
            if file_name.starts_with('.') || !file_name.ends_with(".jsonl") {
                continue;
            }
            if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
                continue;
            }
            match fs::remove_file(entry.path()) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(format!(
                        "Could not clear persisted service logs: {error}"
                    ))
                }
            }
        }
        state.line_counts.clear();
        Ok(())
    }

    fn workspace_path(&self, workspace_id: &str) -> PathBuf {
        self.directory.join(workspace_file_name(workspace_id))
    }

    fn compact_file(
        &self,
        path: &Path,
        state: &mut ServiceLogState,
        file_name: &str,
    ) -> Result<(), String> {
        let raw = read_file_tail(path)?.unwrap_or_default();
        let mut kept = Vec::new();
        let mut byte_count = 0usize;
        for line in raw.lines().rev() {
            if line.is_empty() {
                continue;
            }
            let entry_bytes = line.len().saturating_add(1);
            if entry_bytes > self.limits.max_bytes {
                continue;
            }
            if serde_json::from_str::<PersistedServiceLogLine>(line).is_err() {
                continue;
            }
            if kept.len() >= self.limits.max_lines
                || byte_count.saturating_add(entry_bytes) > self.limits.max_bytes
            {
                break;
            }
            byte_count = byte_count.saturating_add(entry_bytes);
            kept.push(line.to_string());
        }
        kept.reverse();
        let count = kept.len();
        let mut content = kept.join("\n");
        if !content.is_empty() {
            content.push('\n');
        }
        write_atomic_file(path, content.as_bytes())?;
        state.line_counts.insert(file_name.to_string(), count);
        Ok(())
    }
}

fn load_enabled(directory: &Path) -> Option<bool> {
    let bytes = fs::read(directory.join(SETTINGS_FILE)).ok()?;
    let preference: ServiceLogPreference = serde_json::from_slice(&bytes).ok()?;
    Some(preference.enabled)
}

fn workspace_file_name(workspace_id: &str) -> String {
    use std::fmt::Write;
    let mut name = String::with_capacity(4 + workspace_id.len().saturating_mul(2) + 6);
    name.push_str("ws-");
    for byte in workspace_id.as_bytes() {
        let _ = write!(name, "{byte:02x}");
    }
    name.push_str(".jsonl");
    name
}

fn truncate_log_field(value: &str, max_bytes: usize) -> String {
    if value.len() <= max_bytes {
        return value.to_string();
    }
    let marker = "… [truncated]";
    if max_bytes <= marker.len() {
        let mut end = max_bytes.min(value.len());
        while end > 0 && !value.is_char_boundary(end) {
            end -= 1;
        }
        return value[..end].to_string();
    }
    let mut end = max_bytes - marker.len();
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    let mut truncated = String::with_capacity(end + marker.len());
    truncated.push_str(&value[..end]);
    truncated.push_str(marker);
    truncated
}

fn count_lines(path: &Path) -> Result<usize, String> {
    match fs::read(path) {
        Ok(bytes) => {
            let newlines = bytes.iter().filter(|byte| **byte == b'\n').count();
            if bytes.is_empty() || bytes.last() == Some(&b'\n') {
                Ok(newlines)
            } else {
                Ok(newlines.saturating_add(1))
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Err(error) => Err(format!("Could not inspect persisted service logs: {error}")),
    }
}

fn read_file_tail(path: &Path) -> Result<Option<String>, String> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Could not open persisted service logs: {error}")),
    };
    let length = file
        .metadata()
        .map_err(|error| format!("Could not inspect persisted service logs: {error}"))?
        .len();
    if length > MAX_SERVICE_LOG_READ_BYTES {
        file.seek(SeekFrom::Start(length - MAX_SERVICE_LOG_READ_BYTES))
            .map_err(|error| format!("Could not read persisted service logs: {error}"))?;
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read persisted service logs: {error}"))?;
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

fn bounded_tail_records(raw: &str, limits: ServiceLogLimits) -> Vec<PersistedServiceLogLine> {
    let mut kept = Vec::new();
    let mut byte_count = 0usize;
    for line in raw.lines().rev() {
        if line.is_empty() {
            continue;
        }
        let entry_bytes = line.len().saturating_add(1);
        if entry_bytes > limits.max_bytes {
            continue;
        }
        let Ok(mut record) = serde_json::from_str::<PersistedServiceLogLine>(line) else {
            continue;
        };
        if kept.len() >= limits.max_lines
            || byte_count.saturating_add(entry_bytes) > limits.max_bytes
        {
            break;
        }
        if record.line.len() > limits.max_line_bytes {
            record.line = truncate_log_field(&record.line, limits.max_line_bytes);
        }
        byte_count = byte_count.saturating_add(entry_bytes);
        kept.push(record);
    }
    kept.reverse();
    kept
}

fn write_atomic_file(path: &Path, content: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "Persisted service log path has no parent directory.".to_string())?;
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "service-log.jsonl".to_string());
    let temp = parent.join(format!(".{file_name}.{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(content)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&temp);
        return Err(format!(
            "Could not compact persisted service logs: {error}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root() -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "developaa-service-logs-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&root).expect("create service log fixture");
        root
    }

    fn small_limits(max_lines: usize, max_bytes: usize, max_line_bytes: usize) -> ServiceLogLimits {
        ServiceLogLimits {
            max_lines,
            max_bytes,
            max_line_bytes,
        }
    }

    #[test]
    fn logging_is_off_by_default_and_writes_nothing() {
        let root = temp_root();
        let store = ServiceLogStore::open(&root);

        assert!(!store.settings().enabled);
        store
            .record("ws-one", 7, "dev", "stdout", "hello")
            .expect("disabled record is a no-op");
        assert!(store.read_workspace("ws-one").expect("read logs").is_empty());
        assert!(!root.join("service-logs").exists());

        fs::remove_dir_all(root).expect("remove service log fixture");
    }

    #[test]
    fn opt_in_persists_across_reopen_and_can_be_disabled() {
        let root = temp_root();
        let store = ServiceLogStore::open(&root);
        let settings = store.set_enabled(true).expect("enable persisted logs");
        assert!(settings.enabled);
        store
            .record("ws-one", 7, "dev", "stdout", "ready")
            .expect("record log line");

        let reopened = ServiceLogStore::open(&root);
        assert!(reopened.settings().enabled);
        let lines = reopened.read_workspace("ws-one").expect("read logs");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].line, "ready");
        assert_eq!(lines[0].workspace_id, "ws-one");
        assert_eq!(lines[0].pid, 7);

        assert!(!reopened.set_enabled(false).expect("disable logs").enabled);
        reopened
            .record("ws-one", 7, "dev", "stdout", "after disable")
            .expect("disabled record is a no-op");
        let lines = reopened.read_workspace("ws-one").expect("read logs");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].line, "ready");

        fs::remove_dir_all(root).expect("remove service log fixture");
    }

    #[test]
    fn sanitizes_credentials_before_writing_to_disk() {
        let root = temp_root();
        let store = ServiceLogStore::open(&root);
        store.set_enabled(true).expect("enable persisted logs");
        store
            .record(
                "ws-one",
                11,
                "dev",
                "stderr",
                "Authorization: Bearer super-secret-token",
            )
            .expect("record credential line");
        store
            .record(
                "ws-one",
                11,
                "dev",
                "stdout",
                "postgres://developer:topsecret@localhost:5432/app",
            )
            .expect("record credential URL");

        let lines = store.read_workspace("ws-one").expect("read logs");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].line, "Authorization: [REDACTED]");
        assert_eq!(
            lines[1].line,
            "postgres://[REDACTED]@localhost:5432/app"
        );
        let on_disk = fs::read_to_string(root.join("service-logs").join(workspace_file_name("ws-one")))
            .expect("read stored service log");
        assert!(!on_disk.contains("super-secret-token"));
        assert!(!on_disk.contains("topsecret"));
        assert!(on_disk.contains("[REDACTED]"));

        fs::remove_dir_all(root).expect("remove service log fixture");
    }

    #[test]
    fn enforces_line_and_byte_retention_without_losing_newest_lines() {
        let root = temp_root();
        let store =
            ServiceLogStore::open_with_limits(&root, small_limits(4, 420, 64));
        store.set_enabled(true).expect("enable persisted logs");
        for index in 0..40 {
            store
                .record(
                    "ws-one",
                    9,
                    "dev",
                    "stdout",
                    &format!("line-{index:02}-{}", "x".repeat(24)),
                )
                .expect("record retained line");
        }

        let lines = store.read_workspace("ws-one").expect("read logs");
        assert!(lines.len() <= 4);
        assert!(lines.last().expect("newest line").line.starts_with("line-39-"));
        for line in &lines {
            assert!(line.line.len() <= 64);
        }
        let stored = fs::read_to_string(root.join("service-logs").join(workspace_file_name("ws-one")))
            .expect("read stored log");
        assert!(stored.len() as u64 <= 420 * 2 + 256);

        fs::remove_dir_all(root).expect("remove service log fixture");
    }

    #[test]
    fn isolates_workspaces_and_clears_selectively() {
        let root = temp_root();
        let store = ServiceLogStore::open(&root);
        store.set_enabled(true).expect("enable persisted logs");
        store
            .record("ws../escape", 1, "dev", "stdout", "first workspace")
            .expect("record first workspace");
        store
            .record("ws-two", 2, "test", "stderr", "second workspace")
            .expect("record second workspace");

        let all = store.read_all().expect("read all logs");
        assert_eq!(all.len(), 2);
        assert!(!root.join("service-logs").join("ws-..").exists());
        assert_eq!(
            store.read_workspace("ws../escape").expect("read first").len(),
            1
        );
        assert_eq!(store.read_workspace("ws-two").expect("read second").len(), 1);

        store.clear_workspace("ws../escape").expect("clear first");
        assert!(store
            .read_workspace("ws../escape")
            .expect("read first")
            .is_empty());
        assert_eq!(store.read_workspace("ws-two").expect("read second").len(), 1);

        store.clear_all().expect("clear all");
        assert!(store.read_all().expect("read all").is_empty());
        assert!(store.settings().enabled);
        assert!(root
            .join("service-logs")
            .join(SETTINGS_FILE)
            .exists());
        assert_eq!(
            fs::read_dir(root.join("service-logs"))
                .expect("list service logs")
                .filter_map(std::result::Result::ok)
                .filter(|entry| entry.file_name().to_string_lossy().ends_with(".jsonl"))
                .count(),
            0
        );

        fs::remove_dir_all(root).expect("remove service log fixture");
    }

    #[test]
    fn corrupt_settings_fail_closed_to_off() {
        let root = temp_root();
        let directory = root.join("service-logs");
        fs::create_dir_all(&directory).expect("create service log directory");
        fs::write(directory.join(SETTINGS_FILE), b"not-json")
            .expect("write corrupt settings");
        let store = ServiceLogStore::open(&root);

        assert!(!store.settings().enabled);
        store
            .record("ws-one", 1, "dev", "stdout", "must not persist")
            .expect("disabled record is a no-op");
        assert!(store.read_workspace("ws-one").expect("read logs").is_empty());
        assert!(!directory.join(workspace_file_name("ws-one")).exists());

        fs::remove_dir_all(root).expect("remove service log fixture");
    }

    #[test]
    fn truncates_long_fields_with_a_marker() {
        let root = temp_root();
        let store = ServiceLogStore::open_with_limits(&root, small_limits(10, 2048, 32));
        store.set_enabled(true).expect("enable persisted logs");
        store
            .record("ws-one", 1, "dev", "stdout", &"é".repeat(40))
            .expect("record long line");

        let lines = store.read_workspace("ws-one").expect("read logs");
        assert_eq!(lines.len(), 1);
        assert!(lines[0].line.ends_with("… [truncated]"));
        assert!(lines[0].line.len() <= 32);

        fs::remove_dir_all(root).expect("remove service log fixture");
    }
}
