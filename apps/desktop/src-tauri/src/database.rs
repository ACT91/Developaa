//! Desktop boundary for the read-only database inspector.
//!
//! Connection metadata is persisted by the local engine. Passwords are kept
//! only in the operating system credential store and are inserted into the
//! connection URL in memory at connection time. Queries run in a PostgreSQL
//! READ ONLY transaction and only SELECT, WITH, and EXPLAIN statements are
//! accepted by the keyword gate.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use developaa_core::Core;
use developaa_database::{
    bound_cell, export_result, parse_result_format, redact_database_error, resolve_connection_url,
    secret_account, validate_query_result, validate_read_only_query, validate_secret_value,
    validate_workspace_state, validate_workspace_state_size, DatabaseConnectionProfile,
    DatabaseHistoryEntry, DatabaseHistoryStatus, DatabaseQueryResult, DatabaseSchemaColumn,
    DatabaseSchemaNamespace, DatabaseSchemaSnapshot, DatabaseSchemaTable, DatabaseSecretStatus,
    DatabaseWorkspaceState, MAX_RESULT_COLUMNS, MAX_RESULT_ROWS, MAX_SCHEMA_COLUMNS,
    MAX_SCHEMA_TABLES,
};
use developaa_protocol::types::{now, WorkspaceId};
use serde::Serialize;
use sqlx::{Column, Connection, Row, TypeInfo};

use crate::api::SecretStore;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const QUERY_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseQueryOutcome {
    pub result: Option<DatabaseQueryResult>,
    pub error: Option<String>,
    pub state: DatabaseWorkspaceState,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseExportSummary {
    pub format: String,
    pub rows: usize,
    pub columns: usize,
    pub bytes: usize,
}

struct PreparedProfile {
    profile: DatabaseConnectionProfile,
    connection_url: String,
    secret_values: Vec<String>,
}

fn profile_accounts(
    workspace_id: &WorkspaceId,
    profiles: &[DatabaseConnectionProfile],
) -> Result<Vec<(String, String)>, String> {
    profiles
        .iter()
        .map(|profile| {
            Ok((
                profile.id.clone(),
                secret_account(workspace_id.as_str(), &profile.id)?,
            ))
        })
        .collect()
}

async fn load_secret(
    secrets: &Arc<dyn SecretStore>,
    account: String,
) -> Result<Option<String>, String> {
    let secrets = Arc::clone(secrets);
    tokio::task::spawn_blocking(move || secrets.get(&account))
        .await
        .map_err(|error| format!("Credential-store task failed: {error}"))?
}

/// Save connection profiles after validating the candidate state. Credentials
/// for profiles that were removed are deleted from the OS credential store.
pub async fn save_workspace(
    core: &Core,
    secrets: &Arc<dyn SecretStore>,
    workspace_id: &WorkspaceId,
    profiles: Vec<DatabaseConnectionProfile>,
) -> Result<DatabaseWorkspaceState, String> {
    let previous = core
        .database_state(workspace_id)
        .await
        .map_err(|error| error.to_string())?;
    let candidate = DatabaseWorkspaceState {
        profiles: profiles.clone(),
        history: previous.history.clone(),
    };
    validate_workspace_state(&candidate)?;
    validate_workspace_state_size(&candidate)?;

    let old_accounts = profile_accounts(workspace_id, &previous.profiles)?;
    let new_ids: std::collections::BTreeSet<String> =
        profiles.iter().map(|profile| profile.id.clone()).collect();
    let stale_accounts = old_accounts
        .into_iter()
        .filter(|(profile_id, _)| !new_ids.contains(profile_id))
        .map(|(_, account)| account)
        .collect();
    crate::api::delete_accounts(secrets, stale_accounts).await?;

    core.save_database_workspace(workspace_id, profiles)
        .await
        .map_err(|error| error.to_string())
}

pub async fn remove_workspace_secrets(
    core: &Core,
    secrets: &Arc<dyn SecretStore>,
    workspace_id: &WorkspaceId,
) -> Result<(), String> {
    let state = core
        .database_state(workspace_id)
        .await
        .map_err(|error| error.to_string())?;
    let accounts = profile_accounts(workspace_id, &state.profiles)?
        .into_iter()
        .map(|(_, account)| account)
        .collect();
    crate::api::delete_accounts(secrets, accounts).await
}

pub async fn set_profile_secret(
    core: &Core,
    secrets: &Arc<dyn SecretStore>,
    workspace_id: &WorkspaceId,
    profile_id: &str,
    value: &str,
) -> Result<(), String> {
    let state = core
        .database_state(workspace_id)
        .await
        .map_err(|error| error.to_string())?;
    let profile = state
        .profiles
        .iter()
        .find(|profile| profile.id == profile_id)
        .ok_or_else(|| "The selected connection profile was not found.".to_string())?;
    validate_secret_value(value)?;
    // Resolve once before storing so a URL without a user or host fails here
    // rather than during a later connection attempt.
    let _ = resolve_connection_url(profile, Some(value))?;
    let account = secret_account(workspace_id.as_str(), profile_id)?;
    let secrets = Arc::clone(secrets);
    let value = value.to_string();
    tokio::task::spawn_blocking(move || secrets.set(&account, &value))
        .await
        .map_err(|error| format!("Credential-store task failed: {error}"))?
}

pub async fn clear_profile_secret(
    core: &Core,
    secrets: &Arc<dyn SecretStore>,
    workspace_id: &WorkspaceId,
    profile_id: &str,
) -> Result<(), String> {
    let state = core
        .database_state(workspace_id)
        .await
        .map_err(|error| error.to_string())?;
    if !state
        .profiles
        .iter()
        .any(|profile| profile.id == profile_id)
    {
        return Err("The selected connection profile was not found.".to_string());
    }
    let account = secret_account(workspace_id.as_str(), profile_id)?;
    crate::api::delete_accounts(secrets, vec![account]).await
}

pub async fn secret_statuses(
    core: &Core,
    secrets: &Arc<dyn SecretStore>,
    workspace_id: &WorkspaceId,
) -> Result<Vec<DatabaseSecretStatus>, String> {
    let state = core
        .database_state(workspace_id)
        .await
        .map_err(|error| error.to_string())?;
    let accounts = profile_accounts(workspace_id, &state.profiles)?;
    if accounts.is_empty() {
        return Ok(Vec::new());
    }
    let secrets = Arc::clone(secrets);
    let statuses =
        tokio::task::spawn_blocking(move || -> Result<Vec<DatabaseSecretStatus>, String> {
            let mut statuses = Vec::with_capacity(accounts.len());
            for (profile_id, account) in accounts {
                let present = secrets.get(&account)?.is_some();
                statuses.push(DatabaseSecretStatus {
                    profile_id,
                    present,
                });
            }
            Ok(statuses)
        })
        .await
        .map_err(|error| format!("Credential-store task failed: {error}"))??;
    Ok(statuses)
}

async fn prepare_profile(
    core: &Core,
    secrets: &Arc<dyn SecretStore>,
    workspace_id: &WorkspaceId,
    profile_id: &str,
) -> Result<PreparedProfile, String> {
    let state = core
        .database_state(workspace_id)
        .await
        .map_err(|error| error.to_string())?;
    let profile = state
        .profiles
        .iter()
        .find(|profile| profile.id == profile_id)
        .cloned()
        .ok_or_else(|| "The selected connection profile was not found.".to_string())?;
    let account = secret_account(workspace_id.as_str(), &profile.id)?;
    let secret = load_secret(secrets, account).await?;
    let secret_values: Vec<String> = secret.iter().cloned().collect();
    let connection_url = resolve_connection_url(&profile, secret.as_deref())?;
    Ok(PreparedProfile {
        profile,
        connection_url,
        secret_values,
    })
}

fn display_cell(
    row: &sqlx::postgres::PgRow,
    index: usize,
    column: &sqlx::postgres::PgColumn,
) -> String {
    let value = match column.type_info().name() {
        "BOOL" => row
            .try_get::<Option<bool>, _>(index)
            .map(|value| value.map(|item| item.to_string())),
        "INT2" => row
            .try_get::<Option<i16>, _>(index)
            .map(|value| value.map(|item| item.to_string())),
        "INT4" => row
            .try_get::<Option<i32>, _>(index)
            .map(|value| value.map(|item| item.to_string())),
        "INT8" => row
            .try_get::<Option<i64>, _>(index)
            .map(|value| value.map(|item| item.to_string())),
        "FLOAT4" => row
            .try_get::<Option<f32>, _>(index)
            .map(|value| value.map(|item| item.to_string())),
        "FLOAT8" => row
            .try_get::<Option<f64>, _>(index)
            .map(|value| value.map(|item| item.to_string())),
        "JSON" | "JSONB" => row
            .try_get::<Option<serde_json::Value>, _>(index)
            .map(|value| value.map(|item| item.to_string())),
        _ => row.try_get::<Option<String>, _>(index),
    };
    let value = value
        .map(|item| item.unwrap_or_else(|| "NULL".to_string()))
        .unwrap_or_else(|_| "[unsupported type]".to_string());
    bound_cell(value)
}

pub(crate) async fn execute_postgres_query(
    connection_url: &str,
    query: &str,
) -> Result<DatabaseQueryResult, String> {
    let mut connection =
        tokio::time::timeout(CONNECT_TIMEOUT, sqlx::PgConnection::connect(connection_url))
            .await
            .map_err(|_| "PostgreSQL connection timed out after 10 seconds.".to_string())?
            .map_err(|error| format!("PostgreSQL connection failed: {error}"))?;
    sqlx::query("BEGIN READ ONLY")
        .execute(&mut connection)
        .await
        .map_err(|error| format!("Could not start a read-only transaction: {error}"))?;
    let started = Instant::now();
    let rows = tokio::time::timeout(QUERY_TIMEOUT, async {
        use futures_util::{StreamExt, TryStreamExt};
        // The developer supplies the complete statement. It has already been
        // restricted to SELECT/WITH/EXPLAIN and runs inside a READ ONLY
        // transaction; Developaa does not interpolate values into it.
        sqlx::query(sqlx::AssertSqlSafe(query))
            .fetch(&mut connection)
            .take(MAX_RESULT_ROWS + 1)
            .try_collect::<Vec<sqlx::postgres::PgRow>>()
            .await
    })
    .await
    .map_err(|_| "Query timed out after 15 seconds.".to_string())?
    .map_err(|error| format!("Query failed: {error}"))?;
    let _ = sqlx::query("ROLLBACK").execute(&mut connection).await;

    let truncated = rows.len() > MAX_RESULT_ROWS;
    let rows = &rows[..rows.len().min(MAX_RESULT_ROWS)];
    let columns: Vec<String> = rows
        .first()
        .map(|row| {
            row.columns()
                .iter()
                .map(|column| column.name().to_string())
                .collect()
        })
        .unwrap_or_default();
    if columns.len() > MAX_RESULT_COLUMNS {
        return Err(format!(
            "Query returned {} columns; the display limit is {MAX_RESULT_COLUMNS} columns. Narrow the SELECT list.",
            columns.len()
        ));
    }
    let values = rows
        .iter()
        .map(|row| {
            row.columns()
                .iter()
                .enumerate()
                .map(|(index, column)| display_cell(row, index, column))
                .collect()
        })
        .collect();
    let result = DatabaseQueryResult {
        columns,
        rows: values,
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        truncated,
    };
    validate_query_result(&result)?;
    Ok(result)
}

fn table_kind(raw: &str) -> String {
    match raw.to_ascii_uppercase().as_str() {
        "BASE TABLE" => "table".to_string(),
        "VIEW" => "view".to_string(),
        "FOREIGN TABLE" => "foreign table".to_string(),
        "LOCAL TEMPORARY" => "temporary table".to_string(),
        _ => raw.to_ascii_lowercase(),
    }
}

pub(crate) async fn fetch_schema(connection_url: &str) -> Result<DatabaseSchemaSnapshot, String> {
    let mut connection =
        tokio::time::timeout(CONNECT_TIMEOUT, sqlx::PgConnection::connect(connection_url))
            .await
            .map_err(|_| "PostgreSQL connection timed out after 10 seconds.".to_string())?
            .map_err(|error| format!("PostgreSQL connection failed: {error}"))?;
    sqlx::query("BEGIN READ ONLY")
        .execute(&mut connection)
        .await
        .map_err(|error| format!("Could not start a read-only transaction: {error}"))?;
    let started = Instant::now();
    let outcome = tokio::time::timeout(QUERY_TIMEOUT, async {
        let tables = sqlx::query(
            "SELECT table_schema, table_name, table_type FROM information_schema.tables \
             WHERE table_schema NOT IN ('pg_catalog', 'information_schema') \
             ORDER BY table_schema, table_name LIMIT 301",
        )
        .fetch_all(&mut connection)
        .await?;
        let columns = sqlx::query(
            "SELECT table_schema, table_name, column_name, data_type, is_nullable \
             FROM information_schema.columns \
             WHERE table_schema NOT IN ('pg_catalog', 'information_schema') \
             ORDER BY table_schema, table_name, ordinal_position LIMIT 2001",
        )
        .fetch_all(&mut connection)
        .await?;
        Ok::<_, sqlx::Error>((tables, columns))
    })
    .await
    .map_err(|_| "Schema inspection timed out after 15 seconds.".to_string())?
    .map_err(|error| format!("Schema inspection failed: {error}"))?;
    let _ = sqlx::query("ROLLBACK").execute(&mut connection).await;
    let (table_rows, column_rows) = outcome;
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let mut namespaces: BTreeMap<String, BTreeMap<String, DatabaseSchemaTable>> = BTreeMap::new();
    let tables_truncated = table_rows.len() > MAX_SCHEMA_TABLES;
    for row in table_rows.iter().take(MAX_SCHEMA_TABLES) {
        let schema: String = row
            .try_get(0)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        let table: String = row
            .try_get(1)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        let kind: String = row
            .try_get(2)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        namespaces.entry(schema).or_default().insert(
            table.clone(),
            DatabaseSchemaTable {
                name: table,
                kind: table_kind(&kind),
                columns: Vec::new(),
            },
        );
    }

    let columns_truncated = column_rows.len() > MAX_SCHEMA_COLUMNS;
    for row in column_rows.iter().take(MAX_SCHEMA_COLUMNS) {
        let schema: String = row
            .try_get(0)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        let table: String = row
            .try_get(1)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        let name: String = row
            .try_get(2)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        let data_type: String = row
            .try_get(3)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        let nullable: String = row
            .try_get(4)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        if let Some(table) = namespaces
            .get_mut(&schema)
            .and_then(|tables| tables.get_mut(&table))
        {
            table.columns.push(DatabaseSchemaColumn {
                name,
                data_type,
                nullable: nullable.eq_ignore_ascii_case("YES"),
            });
        }
    }

    let namespaces = namespaces
        .into_iter()
        .map(|(name, tables)| DatabaseSchemaNamespace {
            name,
            tables: tables.into_values().collect(),
        })
        .collect();

    Ok(DatabaseSchemaSnapshot {
        fetched_at: now(),
        duration_ms,
        namespaces,
        truncated: tables_truncated || columns_truncated,
    })
}

pub async fn inspect_schema(
    core: &Core,
    secrets: &Arc<dyn SecretStore>,
    workspace_id: &WorkspaceId,
    profile_id: &str,
) -> Result<DatabaseSchemaSnapshot, String> {
    let prepared = prepare_profile(core, secrets, workspace_id, profile_id).await?;
    fetch_schema(&prepared.connection_url)
        .await
        .map_err(|error| redact_database_error(&error, &prepared.secret_values))
}

/// Run one read-only statement, record redacted history, and return the
/// snapshot plus updated workspace state. Validation failures return an error
/// without touching history; connection or query failures are recorded.
pub async fn run_query(
    core: &Core,
    secrets: &Arc<dyn SecretStore>,
    workspace_id: &WorkspaceId,
    profile_id: &str,
    query: &str,
) -> Result<DatabaseQueryOutcome, String> {
    validate_read_only_query(query)?;
    let prepared = prepare_profile(core, secrets, workspace_id, profile_id).await?;
    let outcome = execute_postgres_query(&prepared.connection_url, query).await;
    let (entry, result, error) = match outcome {
        Ok(result) => {
            let entry = DatabaseHistoryEntry {
                id: format!("hist_{}", uuid::Uuid::new_v4().simple()),
                profile_id: Some(prepared.profile.id.clone()),
                profile_name: prepared.profile.name.clone(),
                driver: prepared.profile.driver,
                query: query.to_string(),
                status: DatabaseHistoryStatus::Succeeded,
                duration_ms: Some(result.duration_ms),
                row_count: Some(result.rows.len()),
                error: None,
                recorded_at: now(),
            };
            (entry, Some(result), None)
        }
        Err(error) => {
            let redacted = redact_database_error(&error, &prepared.secret_values);
            let entry = DatabaseHistoryEntry {
                id: format!("hist_{}", uuid::Uuid::new_v4().simple()),
                profile_id: Some(prepared.profile.id.clone()),
                profile_name: prepared.profile.name.clone(),
                driver: prepared.profile.driver,
                query: query.to_string(),
                status: DatabaseHistoryStatus::Failed,
                duration_ms: None,
                row_count: None,
                error: Some(redacted.clone()),
                recorded_at: now(),
            };
            (entry, None, Some(redacted))
        }
    };
    let state = core
        .record_database_history(workspace_id, entry)
        .await
        .map_err(|history_error| {
            format!("The query was attempted, but its history could not be saved: {history_error}")
        })?;
    Ok(DatabaseQueryOutcome {
        result,
        error,
        state,
    })
}

pub fn prepare_result_export(
    format: &str,
    result: &DatabaseQueryResult,
) -> Result<(Vec<u8>, DatabaseExportSummary), String> {
    let format = parse_result_format(format)?;
    validate_query_result(result)?;
    let content = export_result(result, format, &now())?;
    let bytes = content.len();
    Ok((
        content.into_bytes(),
        DatabaseExportSummary {
            format: format.as_str().to_string(),
            rows: result.rows.len(),
            columns: result.columns.len(),
            bytes,
        },
    ))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    use developaa_core::Core;
    use developaa_database::{DatabaseConnectionProfile, DatabaseDriver, MAX_RESULT_ROWS};
    use developaa_protocol::methods::WorkspaceRegisterParams;
    use developaa_protocol::types::WorkspaceId;

    use super::*;

    #[derive(Default)]
    struct MemorySecretStore {
        values: Mutex<BTreeMap<String, String>>,
    }

    impl SecretStore for MemorySecretStore {
        fn set(&self, account: &str, value: &str) -> Result<(), String> {
            self.values
                .lock()
                .map_err(|_| "secret store lock".to_string())?
                .insert(account.to_string(), value.to_string());
            Ok(())
        }

        fn get(&self, account: &str) -> Result<Option<String>, String> {
            Ok(self
                .values
                .lock()
                .map_err(|_| "secret store lock".to_string())?
                .get(account)
                .cloned())
        }

        fn delete(&self, account: &str) -> Result<(), String> {
            self.values
                .lock()
                .map_err(|_| "secret store lock".to_string())?
                .remove(account);
            Ok(())
        }
    }

    async fn setup() -> (tempfile::TempDir, Core, WorkspaceId) {
        let directory = tempfile::tempdir().expect("temp dir");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");
        let core = Core::open(directory.path().join("data")).expect("core");
        let project = core
            .register_workspace(WorkspaceRegisterParams {
                workspace_id: WorkspaceId::new(),
                path: project_dir.to_string_lossy().to_string(),
                ide: None,
                language: None,
                framework: None,
            })
            .await
            .expect("register");
        (directory, core, project.id)
    }

    fn profile() -> DatabaseConnectionProfile {
        DatabaseConnectionProfile {
            id: "profile_1".to_string(),
            name: "Local development".to_string(),
            driver: DatabaseDriver::PostgreSql,
            url: "postgresql://dev@localhost:5432/app".to_string(),
        }
    }

    #[tokio::test]
    async fn stores_profile_passwords_only_in_the_credential_store_and_cleans_up() {
        let (_directory, core, id) = setup().await;
        let store = Arc::new(MemorySecretStore::default());
        let secrets: Arc<dyn SecretStore> = store.clone();

        let saved = save_workspace(&core, &secrets, &id, vec![profile()])
            .await
            .expect("save profiles");
        assert_eq!(saved.profiles.len(), 1);
        let serialized = serde_json::to_string(&saved).expect("serialize state");
        assert!(!serialized.contains("secret-value"));
        assert!(!serialized.contains("password"));

        set_profile_secret(&core, &secrets, &id, "profile_1", "secret-value")
            .await
            .expect("set password");
        assert_eq!(
            store
                .get(&format!("{id}:profile_1"))
                .expect("get")
                .as_deref(),
            Some("secret-value")
        );
        let statuses = secret_statuses(&core, &secrets, &id)
            .await
            .expect("statuses");
        assert_eq!(statuses.len(), 1);
        assert!(statuses[0].present);

        clear_profile_secret(&core, &secrets, &id, "profile_1")
            .await
            .expect("clear password");
        assert!(
            !secret_statuses(&core, &secrets, &id)
                .await
                .expect("statuses")[0]
                .present
        );

        set_profile_secret(&core, &secrets, &id, "profile_1", "secret-value")
            .await
            .expect("set password again");
        save_workspace(&core, &secrets, &id, vec![])
            .await
            .expect("remove profile");
        assert_eq!(store.get(&format!("{id}:profile_1")).expect("get"), None);

        let mut invalid = profile();
        invalid.url = "postgresql://dev:inline@localhost:5432/app".to_string();
        let error = save_workspace(&core, &secrets, &id, vec![invalid])
            .await
            .expect_err("embedded password must be rejected");
        assert!(error.contains("embedded passwords"));

        save_workspace(&core, &secrets, &id, vec![profile()])
            .await
            .expect("restore profile");
        set_profile_secret(&core, &secrets, &id, "profile_1", "secret-value")
            .await
            .expect("set password for removal");
        remove_workspace_secrets(&core, &secrets, &id)
            .await
            .expect("remove workspace passwords");
        assert_eq!(store.get(&format!("{id}:profile_1")).expect("get"), None);
        let error = set_profile_secret(&core, &secrets, &id, "missing", "value")
            .await
            .expect_err("missing profile");
        assert!(error.contains("not found"));
    }

    #[test]
    fn prepares_bounded_result_exports_without_connection_metadata() {
        let result = DatabaseQueryResult {
            columns: vec!["id".to_string(), "name".to_string()],
            rows: vec![vec!["1".to_string(), "Ada".to_string()]],
            duration_ms: 12,
            truncated: true,
        };
        let (content, summary) = prepare_result_export("CSV", &result).expect("prepare CSV export");
        assert_eq!(summary.format, "csv");
        assert_eq!(summary.rows, 1);
        assert_eq!(summary.columns, 2);
        assert_eq!(summary.bytes, content.len());
        let text = String::from_utf8(content).expect("CSV is UTF-8");
        assert!(text.starts_with("id,name\r\n1,Ada\r\n"));
        assert!(!text.contains("postgresql://"));

        assert!(prepare_result_export("xlsx", &result).is_err());
        let mut too_many = result;
        too_many.rows = vec![vec!["x".to_string(); 2]; MAX_RESULT_ROWS + 1];
        assert!(prepare_result_export("json", &too_many).is_err());
    }
}
