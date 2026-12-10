use std::path::{Path, PathBuf};

use developaa_protocol::types::WorkspaceId;
use serde::{de::DeserializeOwned, Serialize};
use sled::Db;

use crate::error::Result;
use crate::migration;

const WORKSPACE_PREFIX: &str = "workspace:";
const VERSION_KEY: &str = "meta:schema_version";

/// Durable local store. The database lives in the user's app-data directory,
/// not next to the user's source code.
pub struct Storage {
    pub(crate) db: Db,
    data_dir: PathBuf,
}

impl Storage {
    pub fn open(data_dir: impl AsRef<Path>) -> Result<Self> {
        let data_dir = data_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&data_dir)?;

        let previous = migration::marker_version(&data_dir);
        let backup = if previous < migration::CURRENT_SCHEMA_VERSION {
            migration::backup_database(&data_dir, previous)?
        } else {
            None
        };

        let db = sled::open(data_dir.join("db"))?;
        let storage = Self {
            db,
            data_dir: data_dir.clone(),
        };

        match migration::migrate(&storage) {
            Ok(version) => {
                migration::write_marker(storage.data_dir(), version)?;
                storage.flush()?;
                Ok(storage)
            }
            Err(error) => {
                // Release the sled lock before restoring the pre-migration copy.
                drop(storage);
                if let Some(backup) = backup {
                    let _ = migration::restore_database(&data_dir, &backup);
                }
                Err(error)
            }
        }
    }

    pub fn open_default() -> Result<Self> {
        Self::open(developaa_common::paths::data_dir())
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Version of the schema currently stored in this database.
    pub fn schema_version(&self) -> u32 {
        self.stored_schema_version().unwrap_or(0)
    }

    pub(crate) fn stored_schema_version(&self) -> Result<u32> {
        let Some(value) = self.db.get(VERSION_KEY)? else {
            return Ok(0);
        };
        let text = std::str::from_utf8(&value)
            .map_err(|_| crate::Error::Schema("schema version is not valid UTF-8".to_string()))?;
        text.parse::<u32>()
            .map_err(|_| crate::Error::Schema(format!("schema version {text:?} is not a number")))
    }

    pub(crate) fn write_stored_schema_version(&self, version: u32) -> Result<()> {
        self.db
            .insert(VERSION_KEY, version.to_string().as_bytes())?;
        Ok(())
    }

    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let Some(value) = self.db.get(key)? else {
            return Ok(None);
        };
        Ok(Some(serde_json::from_slice(&value)?))
    }

    pub fn set<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        let data = serde_json::to_vec(value)?;
        self.db.insert(key, data)?;
        Ok(())
    }

    pub fn remove(&self, key: &str) -> Result<()> {
        self.db.remove(key)?;
        Ok(())
    }

    pub fn flush(&self) -> Result<()> {
        self.db.flush()?;
        Ok(())
    }

    pub fn set_workspace_data<T: Serialize>(
        &self,
        workspace_id: &WorkspaceId,
        data_type: &str,
        value: &T,
    ) -> Result<()> {
        self.set(&workspace_key(workspace_id, data_type), value)
    }

    pub fn get_workspace_data<T: DeserializeOwned>(
        &self,
        workspace_id: &WorkspaceId,
        data_type: &str,
    ) -> Result<Option<T>> {
        self.get(&workspace_key(workspace_id, data_type))
    }

    /// Returns IDs that have a persisted project record.
    pub fn workspace_ids(&self) -> Result<Vec<WorkspaceId>> {
        let mut ids = Vec::new();
        for entry in self.db.scan_prefix(WORKSPACE_PREFIX) {
            let (key, _) = entry?;
            let key = String::from_utf8_lossy(&key);
            if let Some(id) = key
                .strip_prefix(WORKSPACE_PREFIX)
                .and_then(|value| value.strip_suffix(":project"))
            {
                ids.push(WorkspaceId::from_string(id.to_string()));
            }
        }
        ids.sort_by(|left, right| left.as_str().cmp(right.as_str()));
        Ok(ids)
    }

    pub fn delete_workspace(&self, workspace_id: &WorkspaceId) -> Result<()> {
        let prefix = format!("workspace:{}:", workspace_id.as_str());
        let keys: Vec<_> = self
            .db
            .scan_prefix(prefix.as_bytes())
            .filter_map(|entry| entry.ok().map(|(key, _)| key))
            .collect();
        for key in keys {
            self.db.remove(key)?;
        }
        Ok(())
    }
}

fn workspace_key(workspace_id: &WorkspaceId, data_type: &str) -> String {
    format!("workspace:{}:{}", workspace_id.as_str(), data_type)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_workspace_data() {
        let directory = tempfile::tempdir().expect("temp dir");
        let storage = Storage::open(directory.path()).expect("open storage");
        let id = WorkspaceId::from_string("workspace-1");

        storage
            .set_workspace_data(&id, "project", &serde_json::json!({"name": "demo"}))
            .expect("write");
        let value: Option<serde_json::Value> =
            storage.get_workspace_data(&id, "project").expect("read");
        assert_eq!(value.expect("value")["name"], "demo");
        assert_eq!(storage.workspace_ids().expect("ids"), vec![id.clone()]);

        storage.delete_workspace(&id).expect("delete");
        assert!(storage.workspace_ids().expect("ids").is_empty());
    }
}
