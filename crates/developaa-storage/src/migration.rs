use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use developaa_projects::path_key;
use developaa_protocol::types::ProjectInfo;
use serde::{Deserialize, Serialize};

use crate::{Error, Result, Storage};

/// Current on-disk schema version. Increment this when a migration is added.
pub const CURRENT_SCHEMA_VERSION: u32 = 2;

const SCHEMA_FILE: &str = "schema.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SchemaMarker {
    version: u32,
    updated_at_seconds: u64,
}

/// Read the version recorded beside the database before the database is opened.
///
/// A missing or unreadable marker is treated as version zero so the upgrade
/// path always makes a backup before touching an existing database.
pub(crate) fn marker_version(data_dir: &Path) -> u32 {
    let Ok(contents) = fs::read_to_string(data_dir.join(SCHEMA_FILE)) else {
        return 0;
    };
    serde_json::from_str::<SchemaMarker>(&contents)
        .map(|marker| marker.version)
        .unwrap_or(0)
}

/// Copy the database before a migration. Sled must not be open while the copy
/// runs, so this is called from `Storage::open` before `sled::open`.
pub(crate) fn backup_database(data_dir: &Path, from_version: u32) -> Result<Option<PathBuf>> {
    let db_path = data_dir.join("db");
    if !db_path.is_dir() {
        return Ok(None);
    }

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    let backup_root = data_dir.join("backups");
    fs::create_dir_all(&backup_root)?;
    let backup = backup_root.join(format!("db-v{from_version}-{stamp}"));
    copy_directory(&db_path, &backup)?;
    Ok(Some(backup))
}

pub(crate) fn restore_database(data_dir: &Path, backup: &Path) -> Result<()> {
    let db_path = data_dir.join("db");
    if db_path.exists() {
        fs::remove_dir_all(&db_path)?;
    }
    copy_directory(backup, &db_path)
}

pub(crate) fn write_marker(data_dir: &Path, version: u32) -> Result<()> {
    let marker = SchemaMarker {
        version,
        updated_at_seconds: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0),
    };
    let target = data_dir.join(SCHEMA_FILE);
    let temporary = data_dir.join(format!("{SCHEMA_FILE}.tmp"));
    fs::write(&temporary, serde_json::to_vec_pretty(&marker)?)?;
    if target.exists() {
        fs::remove_file(&target)?;
    }
    fs::rename(temporary, target)?;
    Ok(())
}

/// Apply every migration newer than the version recorded in the database.
pub(crate) fn migrate(storage: &Storage) -> Result<u32> {
    let from = storage.stored_schema_version()?;
    if from > CURRENT_SCHEMA_VERSION {
        return Err(Error::Schema(format!(
            "database schema version {from} is newer than this application supports \
             ({CURRENT_SCHEMA_VERSION}); upgrade Developaa before opening this data directory"
        )));
    }

    let mut version = from;
    for (target, migration) in MIGRATIONS {
        if *target <= version {
            continue;
        }
        migration(storage)?;
        storage.write_stored_schema_version(*target)?;
        storage.flush()?;
        version = *target;
    }

    Ok(version)
}

type Migration = fn(&Storage) -> Result<()>;

/// Ordered migrations. Never edit a shipped migration; add a new one.
const MIGRATIONS: &[(u32, Migration)] =
    &[(1, migrate_validate_records), (2, migrate_reconcile_paths)];

/// Version 1 establishes a validated baseline for existing records.
fn migrate_validate_records(storage: &Storage) -> Result<()> {
    for id in storage.workspace_ids()? {
        let project = storage.get_workspace_data::<ProjectInfo>(&id, "project")?;
        if project
            .as_ref()
            .is_some_and(|project| project.root_path.trim().is_empty())
        {
            return Err(Error::Schema(format!(
                "workspace {} has an empty project path",
                id.as_str()
            )));
        }
    }
    Ok(())
}

/// Version 2 removes persisted duplicates created before paths became the
/// project identity. The most recently seen record wins; its ID is preserved
/// so an existing connector does not lose its workspace.
fn migrate_reconcile_paths(storage: &Storage) -> Result<()> {
    let mut groups: std::collections::BTreeMap<String, Vec<ProjectInfo>> =
        std::collections::BTreeMap::new();
    for id in storage.workspace_ids()? {
        if let Some(project) = storage.get_workspace_data::<ProjectInfo>(&id, "project")? {
            groups
                .entry(path_key(&project.root_path))
                .or_default()
                .push(project);
        }
    }

    for records in groups.values_mut() {
        if records.len() < 2 {
            continue;
        }
        records.sort_by(|left, right| {
            left.last_seen_at
                .cmp(&right.last_seen_at)
                .then_with(|| left.id.as_str().cmp(right.id.as_str()))
        });
        // The last record is the most recently seen (or the stable tie-break).
        let keep = records.last().expect("group is not empty").id.clone();
        for record in records.iter() {
            if record.id != keep {
                storage.delete_workspace(&record.id)?;
            }
        }
    }

    Ok(())
}

fn copy_directory(source: &Path, target: &Path) -> Result<()> {
    fs::create_dir_all(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let destination = target.join(entry.file_name());
        if file_type.is_dir() {
            copy_directory(&entry.path(), &destination)?;
        } else {
            fs::copy(entry.path(), destination)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use developaa_protocol::types::{
        Diagnostic, EditorActivity, GitStatus, IdeInfo, Severity, WorkspaceId,
    };

    /// Sled releases its database-file lock from cleanup threads, so an
    /// immediate reopen in the same process can briefly observe the previous
    /// handle's lock. Production restarts run in a new process, where the OS
    /// has already released every descriptor. Retry only that transient error.
    fn reopen_with_retry<T>(mut open: impl FnMut() -> std::result::Result<T, String>) -> T {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            match open() {
                Ok(value) => return value,
                Err(message)
                    if message.contains("could not acquire lock")
                        && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                Err(message) => panic!("reopen after drop: {message}"),
            }
        }
    }

    fn reopen_storage(data_dir: &Path) -> Storage {
        reopen_with_retry(|| Storage::open(data_dir).map_err(|error| error.to_string()))
    }

    fn project(id: &str, root: &str, seen: &str) -> ProjectInfo {
        ProjectInfo {
            id: WorkspaceId::from_string(id),
            name: "demo".to_string(),
            root_path: root.to_string(),
            language: "TypeScript".to_string(),
            framework: None,
            package_manager: None,
            ide: IdeInfo {
                name: "test".to_string(),
                version: "1".to_string(),
            },
            available: true,
            registered_at: seen.to_string(),
            last_seen_at: seen.to_string(),
        }
    }

    #[test]
    fn new_database_is_marked_current() {
        let directory = tempfile::tempdir().expect("temp dir");
        let storage = Storage::open(directory.path()).expect("open");
        assert_eq!(storage.schema_version(), CURRENT_SCHEMA_VERSION);
        drop(storage);

        let marker = fs::read_to_string(directory.path().join(SCHEMA_FILE)).expect("marker");
        assert!(marker.contains(&format!("\"version\": {CURRENT_SCHEMA_VERSION}")));
    }

    #[test]
    fn migration_deduplicates_paths_and_creates_a_backup() {
        let directory = tempfile::tempdir().expect("temp dir");

        {
            let storage = Storage::open(directory.path()).expect("open");
            storage.write_stored_schema_version(1).expect("version");
            storage
                .set_workspace_data(
                    &WorkspaceId::from_string("old-a"),
                    "project",
                    &project("old-a", "/projects/demo", "2024-01-01T00:00:00Z"),
                )
                .expect("first");
            storage
                .set_workspace_data(
                    &WorkspaceId::from_string("old-b"),
                    "project",
                    &project("old-b", "/projects/demo/", "2024-02-01T00:00:00Z"),
                )
                .expect("second");
            storage.flush().expect("flush");
        }
        // Simulate a database written before the schema marker existed.
        fs::remove_file(directory.path().join(SCHEMA_FILE)).expect("remove marker");

        let storage = reopen_storage(directory.path());
        assert_eq!(storage.schema_version(), CURRENT_SCHEMA_VERSION);
        assert_eq!(
            storage.workspace_ids().expect("ids"),
            vec![WorkspaceId::from_string("old-b")]
        );

        let backups: Vec<_> = fs::read_dir(directory.path().join("backups"))
            .expect("backups")
            .collect();
        assert_eq!(backups.len(), 1);
    }

    #[test]
    fn upgrading_from_v1_preserves_project_data() {
        let directory = tempfile::tempdir().expect("temp dir");
        let id = WorkspaceId::from_string("existing-workspace");
        let expected_project = project(
            "existing-workspace",
            "/projects/existing",
            "2024-01-01T00:00:00Z",
        );
        let expected_diagnostics = vec![Diagnostic {
            file: "src/app.ts".into(),
            severity: Severity::Warning,
            code: Some("TS6133".into()),
            source: Some("typescript".into()),
            message: "unused value".into(),
            line: 12,
            column: 7,
        }];
        let expected_git = GitStatus {
            is_repository: true,
            branch: Some("main".into()),
            upstream: Some("origin/main".into()),
            ahead: 2,
            behind: 1,
            modified: 3,
            changed_files: vec!["src/app.ts".into()],
            collected_at: "2024-01-01T00:00:00Z".into(),
            ..GitStatus::default()
        };
        let expected_activity = EditorActivity {
            active_file: Some("src/app.ts".into()),
            language_id: Some("typescript".into()),
            updated_at: "2024-01-01T00:00:00Z".into(),
        };

        {
            let storage = Storage::open(directory.path()).expect("open v1 fixture");
            storage.write_stored_schema_version(1).expect("version");
            storage
                .set_workspace_data(&id, "project", &expected_project)
                .expect("project");
            storage
                .set_workspace_data(&id, "diagnostics", &expected_diagnostics)
                .expect("diagnostics");
            storage
                .set_workspace_data(&id, "git", &expected_git)
                .expect("git");
            storage
                .set_workspace_data(&id, "activity", &expected_activity)
                .expect("activity");
            storage.flush().expect("flush v1 fixture");
        }
        write_marker(directory.path(), 1).expect("v1 marker");

        let storage = reopen_storage(directory.path());
        assert_eq!(storage.schema_version(), CURRENT_SCHEMA_VERSION);
        assert_eq!(
            storage
                .get_workspace_data::<ProjectInfo>(&id, "project")
                .expect("read project"),
            Some(expected_project)
        );
        assert_eq!(
            storage
                .get_workspace_data::<Vec<Diagnostic>>(&id, "diagnostics")
                .expect("read diagnostics"),
            Some(expected_diagnostics)
        );
        assert_eq!(
            storage
                .get_workspace_data::<GitStatus>(&id, "git")
                .expect("read git"),
            Some(expected_git)
        );
        assert_eq!(
            storage
                .get_workspace_data::<EditorActivity>(&id, "activity")
                .expect("read activity"),
            Some(expected_activity)
        );

        let backups: Vec<_> = fs::read_dir(directory.path().join("backups"))
            .expect("backups")
            .collect();
        assert_eq!(
            backups.len(),
            1,
            "an upgrade must keep a pre-migration copy"
        );

        storage
            .delete_workspace(&id)
            .expect("remove upgraded project");
        assert!(storage.workspace_ids().expect("ids").is_empty());
    }

    #[test]
    fn upgrading_preserves_project_list_settings_and_history() {
        let directory = tempfile::tempdir().expect("temp dir");
        let first = WorkspaceId::from_string("project-a");
        let second = WorkspaceId::from_string("project-b");
        let history = serde_json::json!({
            "history": [{
                "id": "request-1",
                "method": "GET",
                "url": "https://api.example.test/users",
                "recordedAt": "2026-12-27T10:00:00Z"
            }]
        });
        let service_logs = directory.path().join("service-logs");
        fs::create_dir_all(&service_logs).expect("service log directory");
        let settings_path = service_logs.join("settings.json");
        let settings = "{\n  \"enabled\": true\n}\n";
        fs::write(&settings_path, settings).expect("write settings");

        {
            let storage = Storage::open(directory.path()).expect("open v1 fixture");
            storage.write_stored_schema_version(1).expect("version");
            storage
                .set_workspace_data(
                    &first,
                    "project",
                    &project("project-a", "/projects/a", "2024-01-01T00:00:00Z"),
                )
                .expect("first project");
            storage
                .set_workspace_data(
                    &second,
                    "project",
                    &project("project-b", "/projects/b", "2024-02-01T00:00:00Z"),
                )
                .expect("second project");
            storage
                .set_workspace_data(&first, "api", &history)
                .expect("API history");
            storage.flush().expect("flush v1 fixture");
        }
        write_marker(directory.path(), 1).expect("v1 marker");

        let storage = reopen_storage(directory.path());
        assert_eq!(storage.schema_version(), CURRENT_SCHEMA_VERSION);
        assert_eq!(
            storage.workspace_ids().expect("ids"),
            vec![first.clone(), second.clone()]
        );
        assert_eq!(
            storage
                .get_workspace_data::<ProjectInfo>(&first, "project")
                .expect("read first project")
                .map(|project| project.root_path),
            Some("/projects/a".to_string())
        );
        assert_eq!(
            storage
                .get_workspace_data::<ProjectInfo>(&second, "project")
                .expect("read second project")
                .map(|project| project.root_path),
            Some("/projects/b".to_string())
        );
        assert_eq!(
            storage
                .get_workspace_data::<serde_json::Value>(&first, "api")
                .expect("read history"),
            Some(history)
        );
        assert_eq!(
            fs::read_to_string(&settings_path).expect("read settings"),
            settings
        );

        let backups: Vec<_> = fs::read_dir(directory.path().join("backups"))
            .expect("backups")
            .collect();
        assert_eq!(
            backups.len(),
            1,
            "an upgrade must keep a pre-migration copy"
        );
    }

    #[test]
    fn migration_is_idempotent() {
        let directory = tempfile::tempdir().expect("temp dir");
        drop(Storage::open(directory.path()).expect("open"));
        drop(reopen_storage(directory.path()));
        let backups = fs::read_dir(directory.path().join("backups"))
            .map(|entries| entries.count())
            .unwrap_or(0);
        assert_eq!(backups, 0);
    }

    #[test]
    fn failed_migration_restores_the_backup() {
        let directory = tempfile::tempdir().expect("temp dir");
        {
            let storage = Storage::open(directory.path()).expect("open");
            storage.write_stored_schema_version(1).expect("version");
            storage
                .db
                .insert("workspace:broken:project", b"not json".as_slice())
                .expect("broken record");
            storage.flush().expect("flush");
        }
        write_marker(directory.path(), 1).expect("marker");

        let error = match Storage::open(directory.path()) {
            Ok(_) => panic!("migration must fail"),
            Err(error) => error,
        };
        assert!(matches!(error, Error::Serialization(_)));

        // The original database, including the bad record, is still present.
        let db = reopen_with_retry(|| {
            sled::open(directory.path().join("db")).map_err(|error| error.to_string())
        });
        assert!(db.get("workspace:broken:project").expect("read").is_some());
        assert_eq!(
            db.get("meta:schema_version").expect("version").as_deref(),
            Some(b"1".as_slice())
        );
    }
}
