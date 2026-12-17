//! Desktop boundary for the read-only database inspector.
//!
//! Connection metadata is persisted by the local engine. Passwords are kept
//! only in the operating system credential store and are inserted into the
//! connection URL in memory at connection time. PostgreSQL and MySQL queries
//! run in read-only transactions, SQLite files are opened read-only with
//! SQLITE_OPEN_READONLY semantics, and only one SELECT, WITH, or EXPLAIN
//! statement is accepted by the keyword and single-statement gates.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use developaa_core::Core;
use developaa_database::{
    bound_cell, export_result, parse_result_format, redact_database_error, resolve_connection_url,
    resolve_sqlite_location, secret_account, validate_query_result, validate_read_only_query,
    validate_secret_value, validate_single_statement, validate_workspace_state,
    validate_workspace_state_size, DatabaseConnectionProfile, DatabaseDriver, DatabaseHistoryEntry,
    DatabaseHistoryStatus, DatabaseQueryResult, DatabaseSchemaColumn, DatabaseSchemaNamespace,
    DatabaseSchemaSnapshot, DatabaseSchemaTable, DatabaseSecretStatus, DatabaseWorkspaceState,
    SqliteLocation, MAX_CELL_CHARS, MAX_RESULT_COLUMNS, MAX_RESULT_ROWS, MAX_SCHEMA_COLUMNS,
    MAX_SCHEMA_TABLES, TRUNCATED_CELL_SUFFIX,
};
use developaa_protocol::types::{now, WorkspaceId};
use serde::Serialize;
use sqlx::error::DatabaseError;
use sqlx::mysql::{MySqlConnection, MySqlRow};
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection, SqliteRow};
use sqlx::{Column, Connection, Row, TypeInfo, ValueRef};

use crate::api::SecretStore;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const QUERY_TIMEOUT: Duration = Duration::from_secs(15);
const CANCEL_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseQueryOutcome {
    pub result: Option<DatabaseQueryResult>,
    pub error: Option<String>,
    pub cancelled: bool,
    pub state: DatabaseWorkspaceState,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseCancelOutcome {
    pub requested: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingCancel {
    PostgreSql { backend_pid: i32 },
    MySql { connection_id: u64 },
}

struct ActiveQuery {
    token: u64,
    workspace_id: String,
    profile_id: String,
    pending: Option<PendingCancel>,
    cancel_flag: Arc<AtomicBool>,
    cancel_sender: tokio::sync::watch::Sender<bool>,
}

#[derive(Clone, Copy)]
struct CancelTarget {
    token: u64,
    pending: Option<PendingCancel>,
}

/// Tracks the one active read-only query so an explicit cancel action can
/// target its PostgreSQL backend or MySQL connection without waiting behind
/// the query operation. SQLite cancellation uses the local watch flag and the
/// SQLite progress handler.
pub struct QueryCancellation {
    next_token: AtomicU64,
    active: Mutex<Option<ActiveQuery>>,
}

impl Default for QueryCancellation {
    fn default() -> Self {
        Self {
            next_token: AtomicU64::new(1),
            active: Mutex::new(None),
        }
    }
}

impl QueryCancellation {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock_active(&self) -> std::sync::MutexGuard<'_, Option<ActiveQuery>> {
        self.active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn begin(&self, workspace_id: &str, profile_id: &str) -> Result<QueryRunGuard<'_>, String> {
        let mut active = self.lock_active();
        if active.is_some() {
            return Err("Another read-only query is already running.".to_string());
        }
        let token = self.next_token.fetch_add(1, Ordering::Relaxed);
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let (cancel_sender, cancel_receiver) = tokio::sync::watch::channel(false);
        *active = Some(ActiveQuery {
            token,
            workspace_id: workspace_id.to_string(),
            profile_id: profile_id.to_string(),
            pending: None,
            cancel_flag: Arc::clone(&cancel_flag),
            cancel_sender,
        });
        Ok(QueryRunGuard {
            cancellation: self,
            token,
            cancel_receiver,
            cancel_flag,
        })
    }

    fn request_cancel(&self, workspace_id: &str, profile_id: &str) -> Option<CancelTarget> {
        let mut active = self.lock_active();
        let active = active.as_mut()?;
        if active.workspace_id != workspace_id || active.profile_id != profile_id {
            return None;
        }
        active.cancel_flag.store(true, Ordering::Relaxed);
        active.cancel_sender.send_replace(true);
        Some(CancelTarget {
            token: active.token,
            pending: active.pending,
        })
    }

    fn matches_active(&self, token: u64, pending: PendingCancel) -> bool {
        let active = self.lock_active();
        matches!(
            active.as_ref(),
            Some(entry) if entry.token == token && entry.pending == Some(pending)
        )
    }

    #[cfg(test)]
    pub(crate) fn active_backend_pid(&self, workspace_id: &str, profile_id: &str) -> Option<i32> {
        let active = self.lock_active();
        active
            .as_ref()
            .filter(|entry| entry.workspace_id == workspace_id && entry.profile_id == profile_id)
            .and_then(|entry| match entry.pending {
                Some(PendingCancel::PostgreSql { backend_pid }) => Some(backend_pid),
                _ => None,
            })
    }

    #[cfg(test)]
    pub(crate) fn active_mysql_connection_id(
        &self,
        workspace_id: &str,
        profile_id: &str,
    ) -> Option<u64> {
        let active = self.lock_active();
        active
            .as_ref()
            .filter(|entry| entry.workspace_id == workspace_id && entry.profile_id == profile_id)
            .and_then(|entry| match entry.pending {
                Some(PendingCancel::MySql { connection_id }) => Some(connection_id),
                _ => None,
            })
    }

    #[cfg(test)]
    pub(crate) fn active_query(&self, workspace_id: &str, profile_id: &str) -> bool {
        let active = self.lock_active();
        active
            .as_ref()
            .is_some_and(|entry| entry.workspace_id == workspace_id && entry.profile_id == profile_id)
    }

    fn clear(&self, token: u64) {
        let mut active = self.lock_active();
        if active.as_ref().is_some_and(|entry| entry.token == token) {
            *active = None;
        }
    }
}

struct QueryRunGuard<'a> {
    cancellation: &'a QueryCancellation,
    token: u64,
    cancel_receiver: tokio::sync::watch::Receiver<bool>,
    cancel_flag: Arc<AtomicBool>,
}

impl QueryRunGuard<'_> {
    fn set_pending(&self, pending: PendingCancel) {
        let mut active = self.cancellation.lock_active();
        if let Some(entry) = active.as_mut() {
            if entry.token == self.token {
                entry.pending = Some(pending);
            }
        }
    }

    fn is_cancel_requested(&self) -> bool {
        self.cancel_flag.load(Ordering::Relaxed) || *self.cancel_receiver.borrow()
    }
}

impl Drop for QueryRunGuard<'_> {
    fn drop(&mut self) {
        self.cancellation.clear(self.token);
    }
}

enum QueryRunError {
    Cancelled,
    Failed(String),
}

async fn wait_for_cancel(receiver: &mut tokio::sync::watch::Receiver<bool>) {
    loop {
        let already_requested = *receiver.borrow();
        if already_requested {
            return;
        }
        if receiver.changed().await.is_err() {
            std::future::pending::<()>().await;
            return;
        }
    }
}

fn is_postgres_cancel_error(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Database(database) => database.code().as_deref() == Some("57014"),
        _ => false,
    }
}

fn is_mysql_cancel_error(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Database(database) => {
            database.code().as_deref() == Some("70100")
                || database
                    .try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>()
                    .is_some_and(|mysql| mysql.number() == 1317)
        }
        _ => false,
    }
}

fn is_sqlite_interrupt_error(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Database(database) => {
            database.code().as_deref() == Some("9")
                || database
                    .try_downcast_ref::<sqlx::sqlite::SqliteError>()
                    .is_some_and(|sqlite| sqlite.code().as_deref() == Some("9"))
        }
        _ => false,
    }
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
) -> Result<Vec<(String, DatabaseDriver, String)>, String> {
    profiles
        .iter()
        .map(|profile| {
            Ok((
                profile.id.clone(),
                profile.driver,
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
    let new_drivers: BTreeMap<&str, DatabaseDriver> = profiles
        .iter()
        .map(|profile| (profile.id.as_str(), profile.driver))
        .collect();
    let stale_accounts = old_accounts
        .into_iter()
        .filter(|(profile_id, driver, _)| match new_drivers.get(profile_id.as_str()) {
            Some(new_driver) => new_driver != driver,
            None => true,
        })
        .map(|(_, _, account)| account)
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
        .filter(|(_, driver, _)| driver.supports_password())
        .map(|(_, _, account)| account)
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
    if !profile.driver.supports_password() {
        return Err("SQLite connection profiles do not use stored passwords.".to_string());
    }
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
    let profile = state
        .profiles
        .iter()
        .find(|profile| profile.id == profile_id)
        .ok_or_else(|| "The selected connection profile was not found.".to_string())?;
    if !profile.driver.supports_password() {
        return Err("SQLite connection profiles do not use stored passwords.".to_string());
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
    let accounts: Vec<(String, Option<String>)> = state
        .profiles
        .iter()
        .map(|profile| {
            let account = if profile.driver.supports_password() {
                Some(secret_account(workspace_id.as_str(), &profile.id)?)
            } else {
                None
            };
            Ok((profile.id.clone(), account))
        })
        .collect::<Result<_, String>>()?;
    if accounts.iter().all(|(_, account)| account.is_none()) {
        return Ok(accounts
            .into_iter()
            .map(|(profile_id, _)| DatabaseSecretStatus {
                profile_id,
                present: false,
            })
            .collect());
    }
    let secrets = Arc::clone(secrets);
    let statuses =
        tokio::task::spawn_blocking(move || -> Result<Vec<DatabaseSecretStatus>, String> {
            let mut statuses = Vec::with_capacity(accounts.len());
            for (profile_id, account) in accounts {
                let present = match account {
                    Some(account) => secrets.get(&account)?.is_some(),
                    None => false,
                };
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
    let secret = if profile.driver.supports_password() {
        let account = secret_account(workspace_id.as_str(), &profile.id)?;
        load_secret(secrets, account).await?
    } else {
        None
    };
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

async fn execute_postgres_query_controlled(
    connection_url: &str,
    query: &str,
    mut run: Option<&mut QueryRunGuard<'_>>,
) -> Result<DatabaseQueryResult, QueryRunError> {
    if run
        .as_ref()
        .is_some_and(|guard| guard.is_cancel_requested())
    {
        return Err(QueryRunError::Cancelled);
    }
    let connect =
        tokio::time::timeout(CONNECT_TIMEOUT, sqlx::PgConnection::connect(connection_url));
    let connect_result = match run.as_deref_mut() {
        Some(guard) => {
            tokio::select! {
                biased;
                _ = wait_for_cancel(&mut guard.cancel_receiver) => {
                    return Err(QueryRunError::Cancelled);
                }
                result = connect => result,
            }
        }
        None => connect.await,
    };
    let mut connection = connect_result
        .map_err(|_| {
            QueryRunError::Failed("PostgreSQL connection timed out after 10 seconds.".to_string())
        })?
        .map_err(|error| QueryRunError::Failed(format!("PostgreSQL connection failed: {error}")))?;

    let backend_pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut connection)
        .await
        .map_err(|error| QueryRunError::Failed(format!("PostgreSQL connection failed: {error}")))?;
    if let Some(guard) = run.as_deref() {
        guard.set_pending(PendingCancel::PostgreSql { backend_pid });
        if guard.is_cancel_requested() {
            return Err(QueryRunError::Cancelled);
        }
    }

    sqlx::query("BEGIN READ ONLY")
        .execute(&mut connection)
        .await
        .map_err(|error| {
            QueryRunError::Failed(format!("Could not start a read-only transaction: {error}"))
        })?;
    if let Some(guard) = run.as_deref() {
        if guard.is_cancel_requested() {
            let _ = sqlx::query("ROLLBACK").execute(&mut connection).await;
            return Err(QueryRunError::Cancelled);
        }
    }

    let started = Instant::now();
    let query_result = tokio::time::timeout(QUERY_TIMEOUT, async {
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
    .await;
    let rows = match query_result {
        Err(_) => {
            return Err(QueryRunError::Failed(
                "Query timed out after 15 seconds.".to_string(),
            ));
        }
        Ok(Err(error)) => {
            let _ = sqlx::query("ROLLBACK").execute(&mut connection).await;
            let cancelled = run
                .as_deref()
                .is_some_and(|guard| guard.is_cancel_requested())
                && is_postgres_cancel_error(&error);
            if cancelled {
                return Err(QueryRunError::Cancelled);
            }
            return Err(QueryRunError::Failed(format!("Query failed: {error}")));
        }
        Ok(Ok(rows)) => rows,
    };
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
        return Err(QueryRunError::Failed(format!(
            "Query returned {} columns; the display limit is {MAX_RESULT_COLUMNS} columns. Narrow the SELECT list.",
            columns.len()
        )));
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
    validate_query_result(&result).map_err(QueryRunError::Failed)?;
    Ok(result)
}

#[cfg(test)]
pub(crate) async fn execute_postgres_query(
    connection_url: &str,
    query: &str,
) -> Result<DatabaseQueryResult, String> {
    match execute_postgres_query_controlled(connection_url, query, None).await {
        Ok(result) => Ok(result),
        Err(QueryRunError::Failed(error)) => Err(error),
        Err(QueryRunError::Cancelled) => Err("Query cancelled.".to_string()),
    }
}

async fn cancel_postgres_backend(
    connection_url: &str,
    backend_pid: i32,
    cancellation: &QueryCancellation,
    target: CancelTarget,
) -> Result<bool, String> {
    let mut connection =
        tokio::time::timeout(CONNECT_TIMEOUT, sqlx::PgConnection::connect(connection_url))
            .await
            .map_err(|_| "PostgreSQL cancel connection timed out after 10 seconds.".to_string())?
            .map_err(|error| format!("PostgreSQL cancel connection failed: {error}"))?;
    // Re-check after connecting so a query that finished while the cancel
    // connection was opening cannot target a backend PID that has moved on.
    if !cancellation.matches_active(
        target.token,
        PendingCancel::PostgreSql { backend_pid },
    ) {
        return Ok(false);
    }
    tokio::time::timeout(
        CANCEL_TIMEOUT,
        sqlx::query_scalar("SELECT pg_cancel_backend($1)")
            .bind(backend_pid)
            .fetch_one(&mut connection),
    )
    .await
    .map_err(|_| "PostgreSQL cancel request timed out after 5 seconds.".to_string())?
    .map_err(|error| format!("PostgreSQL cancel request failed: {error}"))
}

fn hex_cell(bytes: &[u8]) -> String {
    const PREFIX: &str = "0x";
    let max_bytes = (MAX_CELL_CHARS - PREFIX.len()) / 2;
    let shown = &bytes[..bytes.len().min(max_bytes)];
    let truncated = bytes.len() > max_bytes;
    let mut output = String::with_capacity(
        PREFIX.len()
            + shown.len() * 2
            + if truncated {
                TRUNCATED_CELL_SUFFIX.len()
            } else {
                0
            },
    );
    output.push_str(PREFIX);
    for byte in shown {
        use std::fmt::Write as _;
        let _ = write!(output, "{byte:02x}");
    }
    if truncated {
        output.push_str(TRUNCATED_CELL_SUFFIX);
    }
    output
}

fn mysql_type_uses_hex_display(type_name: &str) -> bool {
    matches!(
        type_name,
        "BINARY"
            | "VARBINARY"
            | "TINYBLOB"
            | "BLOB"
            | "MEDIUMBLOB"
            | "LONGBLOB"
            | "BIT"
            | "GEOMETRY"
            | "VECTOR"
    )
}

fn display_mysql_cell(row: &MySqlRow, index: usize, column_type: &str) -> String {
    // MySQL's text protocol returns every value as bytes. Binary column types
    // are shown as hex even when their bytes happen to be valid UTF-8, while
    // textual and numeric values are decoded as UTF-8 (falling back to hex for
    // undecodable bytes).
    if mysql_type_uses_hex_display(column_type) {
        return match row.try_get_unchecked::<Option<Vec<u8>>, _>(index) {
            Ok(Some(bytes)) => hex_cell(&bytes),
            Ok(None) => bound_cell("NULL".to_string()),
            Err(_) => bound_cell("[unprintable value]".to_string()),
        };
    }
    match row.try_get_unchecked::<Option<String>, _>(index) {
        Ok(Some(text)) => bound_cell(text),
        Ok(None) => bound_cell("NULL".to_string()),
        Err(_) => match row.try_get_unchecked::<Option<Vec<u8>>, _>(index) {
            Ok(Some(bytes)) => hex_cell(&bytes),
            Ok(None) => bound_cell("NULL".to_string()),
            Err(_) => bound_cell("[unprintable value]".to_string()),
        },
    }
}

async fn execute_mysql_query_controlled(
    connection_url: &str,
    query: &str,
    mut run: Option<&mut QueryRunGuard<'_>>,
) -> Result<DatabaseQueryResult, QueryRunError> {
    if run
        .as_ref()
        .is_some_and(|guard| guard.is_cancel_requested())
    {
        return Err(QueryRunError::Cancelled);
    }
    let connect =
        tokio::time::timeout(CONNECT_TIMEOUT, MySqlConnection::connect(connection_url));
    let connect_result = match run.as_deref_mut() {
        Some(guard) => {
            tokio::select! {
                biased;
                _ = wait_for_cancel(&mut guard.cancel_receiver) => {
                    return Err(QueryRunError::Cancelled);
                }
                result = connect => result,
            }
        }
        None => connect.await,
    };
    let mut connection = connect_result
        .map_err(|_| {
            QueryRunError::Failed("MySQL connection timed out after 10 seconds.".to_string())
        })?
        .map_err(|error| QueryRunError::Failed(format!("MySQL connection failed: {error}")))?;

    let connection_id_text: String =
        sqlx::query_scalar("SELECT CAST(CONNECTION_ID() AS CHAR)")
            .fetch_one(&mut connection)
            .await
            .map_err(|error| QueryRunError::Failed(format!("MySQL connection failed: {error}")))?;
    let connection_id = connection_id_text.parse::<u64>().map_err(|_| {
        QueryRunError::Failed(
            "MySQL connection failed: the server returned an invalid connection identifier."
                .to_string(),
        )
    })?;
    if let Some(guard) = run.as_deref() {
        guard.set_pending(PendingCancel::MySql { connection_id });
        if guard.is_cancel_requested() {
            return Err(QueryRunError::Cancelled);
        }
    }

    sqlx::raw_sql("START TRANSACTION READ ONLY")
        .execute(&mut connection)
        .await
        .map_err(|error| {
            QueryRunError::Failed(format!("Could not start a read-only transaction: {error}"))
        })?;
    if let Some(guard) = run.as_deref() {
        if guard.is_cancel_requested() {
            let _ = sqlx::raw_sql("ROLLBACK").execute(&mut connection).await;
            return Err(QueryRunError::Cancelled);
        }
    }

    let started = Instant::now();
    let query_result = tokio::time::timeout(QUERY_TIMEOUT, async {
        use futures_util::{StreamExt, TryStreamExt};
        // The developer supplies the complete statement. It has already been
        // restricted to SELECT/WITH/EXPLAIN, passed the single-statement gate,
        // and runs inside a READ ONLY transaction; Developaa does not
        // interpolate values into it. raw_sql sends no bind arguments, so
        // SQLx uses the MySQL text protocol (COM_QUERY) instead of preparing
        // a binary-protocol statement; this avoids enabling optional SQLx
        // date/decimal type features for display.
        sqlx::raw_sql(sqlx::AssertSqlSafe(query))
            .fetch(&mut connection)
            .take(MAX_RESULT_ROWS + 1)
            .try_collect::<Vec<MySqlRow>>()
            .await
    })
    .await;
    let rows = match query_result {
        Err(_) => {
            return Err(QueryRunError::Failed(
                "Query timed out after 15 seconds.".to_string(),
            ));
        }
        Ok(Err(error)) => {
            let _ = sqlx::raw_sql("ROLLBACK").execute(&mut connection).await;
            let cancelled = run
                .as_deref()
                .is_some_and(|guard| guard.is_cancel_requested())
                && is_mysql_cancel_error(&error);
            if cancelled {
                return Err(QueryRunError::Cancelled);
            }
            return Err(QueryRunError::Failed(format!("Query failed: {error}")));
        }
        Ok(Ok(rows)) => rows,
    };
    let _ = sqlx::raw_sql("ROLLBACK").execute(&mut connection).await;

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
        return Err(QueryRunError::Failed(format!(
            "Query returned {} columns; the display limit is {MAX_RESULT_COLUMNS} columns. Narrow the SELECT list.",
            columns.len()
        )));
    }
    let values = rows
        .iter()
        .map(|row| {
            row.columns()
                .iter()
                .enumerate()
                .map(|(index, column)| {
                    display_mysql_cell(row, index, column.type_info().name())
                })
                .collect()
        })
        .collect();
    let result = DatabaseQueryResult {
        columns,
        rows: values,
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        truncated,
    };
    validate_query_result(&result).map_err(QueryRunError::Failed)?;
    Ok(result)
}

#[cfg(test)]
pub(crate) async fn execute_mysql_query(
    connection_url: &str,
    query: &str,
) -> Result<DatabaseQueryResult, String> {
    match execute_mysql_query_controlled(connection_url, query, None).await {
        Ok(result) => Ok(result),
        Err(QueryRunError::Failed(error)) => Err(error),
        Err(QueryRunError::Cancelled) => Err("Query cancelled.".to_string()),
    }
}

async fn cancel_mysql_query(
    connection_url: &str,
    connection_id: u64,
    cancellation: &QueryCancellation,
    target: CancelTarget,
) -> Result<bool, String> {
    let mut connection =
        tokio::time::timeout(CONNECT_TIMEOUT, MySqlConnection::connect(connection_url))
            .await
            .map_err(|_| "MySQL cancel connection timed out after 10 seconds.".to_string())?
            .map_err(|error| format!("MySQL cancel connection failed: {error}"))?;
    // Re-check after connecting so a query that finished while the cancel
    // connection was opening cannot target a connection ID that has moved on.
    if !cancellation.matches_active(target.token, PendingCancel::MySql { connection_id }) {
        return Ok(false);
    }
    let statement = format!("KILL QUERY {connection_id}");
    tokio::time::timeout(
        CANCEL_TIMEOUT,
        sqlx::raw_sql(sqlx::AssertSqlSafe(statement)).execute(&mut connection),
    )
    .await
    .map_err(|_| "MySQL cancel request timed out after 5 seconds.".to_string())?
    .map_err(|error| format!("MySQL cancel request failed: {error}"))?;
    Ok(true)
}

fn sqlite_connect_options(connection_url: &str) -> Result<SqliteConnectOptions, String> {
    let location: SqliteLocation = resolve_sqlite_location(connection_url)?;
    Ok(SqliteConnectOptions::new()
        .filename(&location.path)
        .read_only(true)
        .create_if_missing(false)
        .shared_cache(location.shared_cache)
        .immutable(location.immutable))
}

fn display_sqlite_cell(row: &SqliteRow, index: usize) -> String {
    let raw = match row.try_get_raw(index) {
        Ok(raw) => raw,
        Err(_) => return bound_cell("[unsupported type]".to_string()),
    };
    if raw.is_null() {
        return bound_cell("NULL".to_string());
    }
    let type_name = raw.type_info().name().to_string();
    drop(raw);
    let value = match type_name.as_str() {
        "INTEGER" => row
            .try_get_unchecked::<Option<i64>, _>(index)
            .map(|value| value.map(|item| item.to_string())),
        "REAL" => row
            .try_get_unchecked::<Option<f64>, _>(index)
            .map(|value| value.map(|item| item.to_string())),
        "BLOB" => row
            .try_get_unchecked::<Option<Vec<u8>>, _>(index)
            .map(|value| value.map(|bytes| hex_cell(&bytes))),
        "TEXT" => match row.try_get_unchecked::<Option<String>, _>(index) {
            Ok(value) => Ok(value),
            Err(_) => row
                .try_get_unchecked::<Option<Vec<u8>>, _>(index)
                .map(|value| value.map(|bytes| hex_cell(&bytes))),
        },
        _ => row.try_get_unchecked::<Option<String>, _>(index),
    };
    let value = value
        .map(|item| item.unwrap_or_else(|| "NULL".to_string()))
        .unwrap_or_else(|_| "[unprintable value]".to_string());
    bound_cell(value)
}

async fn execute_sqlite_query_controlled(
    connection_url: &str,
    query: &str,
    mut run: Option<&mut QueryRunGuard<'_>>,
) -> Result<DatabaseQueryResult, QueryRunError> {
    if run
        .as_ref()
        .is_some_and(|guard| guard.is_cancel_requested())
    {
        return Err(QueryRunError::Cancelled);
    }
    let options = sqlite_connect_options(connection_url).map_err(QueryRunError::Failed)?;
    let connect = tokio::time::timeout(CONNECT_TIMEOUT, SqliteConnection::connect_with(&options));
    let connect_result = match run.as_deref_mut() {
        Some(guard) => {
            tokio::select! {
                biased;
                _ = wait_for_cancel(&mut guard.cancel_receiver) => {
                    return Err(QueryRunError::Cancelled);
                }
                result = connect => result,
            }
        }
        None => connect.await,
    };
    let mut connection = connect_result
        .map_err(|_| {
            QueryRunError::Failed("SQLite connection timed out after 10 seconds.".to_string())
        })?
        .map_err(|error| QueryRunError::Failed(format!("SQLite connection failed: {error}")))?;

    if run
        .as_ref()
        .is_some_and(|guard| guard.is_cancel_requested())
    {
        return Err(QueryRunError::Cancelled);
    }

    // Install a progress handler before running the statement so a cancel
    // action (or a local timeout) interrupts SQLite without a server round
    // trip. The callback only reads shared atomics and never touches the
    // connection.
    let timeout_flag = Arc::new(AtomicBool::new(false));
    match run.as_deref() {
        Some(guard) => {
            let mut locked = connection.lock_handle().await.map_err(|error| {
                QueryRunError::Failed(format!("SQLite connection failed: {error}"))
            })?;
            let cancel_flag = Arc::clone(&guard.cancel_flag);
            let timeout_flag = Arc::clone(&timeout_flag);
            locked.set_progress_handler(1_000, move || {
                !cancel_flag.load(Ordering::Relaxed) && !timeout_flag.load(Ordering::Relaxed)
            });
        }
        None => {
            let mut locked = connection.lock_handle().await.map_err(|error| {
                QueryRunError::Failed(format!("SQLite connection failed: {error}"))
            })?;
            let timeout_flag = Arc::clone(&timeout_flag);
            locked.set_progress_handler(1_000, move || {
                !timeout_flag.load(Ordering::Relaxed)
            });
        }
    }
    if run
        .as_ref()
        .is_some_and(|guard| guard.is_cancel_requested())
    {
        return Err(QueryRunError::Cancelled);
    }

    let started = Instant::now();
    let query_result = tokio::time::timeout(QUERY_TIMEOUT, async {
        use futures_util::{StreamExt, TryStreamExt};
        // The statement has already passed the keyword and single-statement
        // gates, and the connection is opened with SQLITE_OPEN_READONLY.
        sqlx::query(sqlx::AssertSqlSafe(query))
            .fetch(&mut connection)
            .take(MAX_RESULT_ROWS + 1)
            .try_collect::<Vec<SqliteRow>>()
            .await
    })
    .await;
    let rows = match query_result {
        Err(_) => {
            timeout_flag.store(true, Ordering::Relaxed);
            let _ = connection.lock_handle().await.map(|mut locked| {
                locked.remove_progress_handler();
            });
            return Err(QueryRunError::Failed(
                "Query timed out after 15 seconds.".to_string(),
            ));
        }
        Ok(Err(error)) => {
            let _ = connection.lock_handle().await.map(|mut locked| {
                locked.remove_progress_handler();
            });
            let cancelled = run
                .as_deref()
                .is_some_and(|guard| guard.is_cancel_requested())
                && is_sqlite_interrupt_error(&error);
            if cancelled {
                return Err(QueryRunError::Cancelled);
            }
            return Err(QueryRunError::Failed(format!("Query failed: {error}")));
        }
        Ok(Ok(rows)) => rows,
    };
    let _ = connection.lock_handle().await.map(|mut locked| {
        locked.remove_progress_handler();
    });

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
        return Err(QueryRunError::Failed(format!(
            "Query returned {} columns; the display limit is {MAX_RESULT_COLUMNS} columns. Narrow the SELECT list.",
            columns.len()
        )));
    }
    let values = rows
        .iter()
        .map(|row| {
            (0..columns.len())
                .map(|index| display_sqlite_cell(row, index))
                .collect()
        })
        .collect();
    let result = DatabaseQueryResult {
        columns,
        rows: values,
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        truncated,
    };
    validate_query_result(&result).map_err(QueryRunError::Failed)?;
    Ok(result)
}

#[cfg(test)]
pub(crate) async fn execute_sqlite_query(
    connection_url: &str,
    query: &str,
) -> Result<DatabaseQueryResult, String> {
    match execute_sqlite_query_controlled(connection_url, query, None).await {
        Ok(result) => Ok(result),
        Err(QueryRunError::Failed(error)) => Err(error),
        Err(QueryRunError::Cancelled) => Err("Query cancelled.".to_string()),
    }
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

async fn fetch_postgres_schema(connection_url: &str) -> Result<DatabaseSchemaSnapshot, String> {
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

pub(crate) async fn fetch_schema(
    connection_url: &str,
    driver: DatabaseDriver,
) -> Result<DatabaseSchemaSnapshot, String> {
    match driver {
        DatabaseDriver::PostgreSql => fetch_postgres_schema(connection_url).await,
        DatabaseDriver::MySql => fetch_mysql_schema(connection_url).await,
        DatabaseDriver::Sqlite => fetch_sqlite_schema(connection_url).await,
    }
}

async fn fetch_mysql_schema(connection_url: &str) -> Result<DatabaseSchemaSnapshot, String> {
    let mut connection =
        tokio::time::timeout(CONNECT_TIMEOUT, MySqlConnection::connect(connection_url))
            .await
            .map_err(|_| "MySQL connection timed out after 10 seconds.".to_string())?
            .map_err(|error| format!("MySQL connection failed: {error}"))?;
    sqlx::raw_sql("START TRANSACTION READ ONLY")
        .execute(&mut connection)
        .await
        .map_err(|error| format!("Could not start a read-only transaction: {error}"))?;
    let started = Instant::now();
    let outcome = tokio::time::timeout(QUERY_TIMEOUT, async {
        let tables = sqlx::query(
            "SELECT table_schema, table_name, table_type FROM information_schema.tables \
             WHERE table_schema = DATABASE() \
             ORDER BY table_schema, table_name LIMIT 301",
        )
        .fetch_all(&mut connection)
        .await?;
        let columns = sqlx::query(
            "SELECT table_schema, table_name, column_name, column_type, is_nullable \
             FROM information_schema.columns \
             WHERE table_schema = DATABASE() \
             ORDER BY table_schema, table_name, ordinal_position LIMIT 2001",
        )
        .fetch_all(&mut connection)
        .await?;
        Ok::<_, sqlx::Error>((tables, columns))
    })
    .await
    .map_err(|_| "Schema inspection timed out after 15 seconds.".to_string())?
    .map_err(|error| format!("Schema inspection failed: {error}"))?;
    let _ = sqlx::raw_sql("ROLLBACK").execute(&mut connection).await;
    let (table_rows, column_rows) = outcome;
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let mut namespaces: BTreeMap<String, BTreeMap<String, DatabaseSchemaTable>> = BTreeMap::new();
    let tables_truncated = table_rows.len() > MAX_SCHEMA_TABLES;
    for row in table_rows.iter().take(MAX_SCHEMA_TABLES) {
        let schema: String = row
            .try_get_unchecked(0)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        let table: String = row
            .try_get_unchecked(1)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        let kind: String = row
            .try_get_unchecked(2)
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
            .try_get_unchecked(0)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        let table: String = row
            .try_get_unchecked(1)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        let name: String = row
            .try_get_unchecked(2)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        let data_type: String = row
            .try_get_unchecked(3)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        let nullable: String = row
            .try_get_unchecked(4)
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

async fn fetch_sqlite_schema(connection_url: &str) -> Result<DatabaseSchemaSnapshot, String> {
    let options = sqlite_connect_options(connection_url)?;
    let mut connection =
        tokio::time::timeout(CONNECT_TIMEOUT, SqliteConnection::connect_with(&options))
            .await
            .map_err(|_| "SQLite connection timed out after 10 seconds.".to_string())?
            .map_err(|error| format!("SQLite connection failed: {error}"))?;
    let started = Instant::now();
    let outcome = tokio::time::timeout(QUERY_TIMEOUT, async {
        let tables = sqlx::query(
            "SELECT name, type FROM sqlite_schema \
             WHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite_%' \
             ORDER BY name LIMIT 301",
        )
        .fetch_all(&mut connection)
        .await?;
        let columns = sqlx::query(
            "SELECT m.name, p.name, p.type, p.\"notnull\" \
             FROM sqlite_schema AS m JOIN pragma_table_info(m.name) AS p \
             WHERE m.type IN ('table', 'view') AND m.name NOT LIKE 'sqlite_%' \
             ORDER BY m.name, p.cid LIMIT 2001",
        )
        .fetch_all(&mut connection)
        .await?;
        Ok::<_, sqlx::Error>((tables, columns))
    })
    .await
    .map_err(|_| "Schema inspection timed out after 15 seconds.".to_string())?
    .map_err(|error| format!("Schema inspection failed: {error}"))?;
    let (table_rows, column_rows) = outcome;
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let mut tables: BTreeMap<String, DatabaseSchemaTable> = BTreeMap::new();
    let tables_truncated = table_rows.len() > MAX_SCHEMA_TABLES;
    for row in table_rows.iter().take(MAX_SCHEMA_TABLES) {
        let table: String = row
            .try_get_unchecked(0)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        let kind: String = row
            .try_get_unchecked(1)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        tables.insert(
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
        let table: String = row
            .try_get_unchecked(0)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        let name: String = row
            .try_get_unchecked(1)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        let data_type: String = row
            .try_get_unchecked(2)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        let not_null: i64 = row
            .try_get_unchecked(3)
            .map_err(|error| format!("Schema inspection failed: {error}"))?;
        if let Some(table) = tables.get_mut(&table) {
            table.columns.push(DatabaseSchemaColumn {
                name,
                data_type,
                nullable: not_null == 0,
            });
        }
    }

    let namespaces = if tables.is_empty() {
        Vec::new()
    } else {
        vec![DatabaseSchemaNamespace {
            name: "main".to_string(),
            tables: tables.into_values().collect(),
        }]
    };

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
    fetch_schema(&prepared.connection_url, prepared.profile.driver)
        .await
        .map_err(|error| redact_database_error(&error, &prepared.secret_values))
}

/// Run one read-only statement, record redacted history, and return the
/// snapshot plus updated workspace state. Validation failures return an error
/// without touching history; connection, query, and cancelled attempts are
/// recorded. Cancellation is an explicit action that targets only the active
/// query for the selected workspace and profile.
pub async fn run_query(
    core: &Core,
    secrets: &Arc<dyn SecretStore>,
    workspace_id: &WorkspaceId,
    profile_id: &str,
    query: &str,
    cancellation: &QueryCancellation,
) -> Result<DatabaseQueryOutcome, String> {
    validate_read_only_query(query)?;
    let prepared = prepare_profile(core, secrets, workspace_id, profile_id).await?;
    validate_single_statement(query, prepared.profile.driver)?;
    let mut run = cancellation.begin(workspace_id.as_str(), &prepared.profile.id)?;
    let started = Instant::now();
    let outcome = match prepared.profile.driver {
        DatabaseDriver::PostgreSql => {
            execute_postgres_query_controlled(&prepared.connection_url, query, Some(&mut run))
                .await
        }
        DatabaseDriver::MySql => {
            execute_mysql_query_controlled(&prepared.connection_url, query, Some(&mut run)).await
        }
        DatabaseDriver::Sqlite => {
            execute_sqlite_query_controlled(&prepared.connection_url, query, Some(&mut run)).await
        }
    };
    drop(run);
    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let (entry, result, error, cancelled) = match outcome {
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
            (entry, Some(result), None, false)
        }
        Err(QueryRunError::Cancelled) => {
            let entry = DatabaseHistoryEntry {
                id: format!("hist_{}", uuid::Uuid::new_v4().simple()),
                profile_id: Some(prepared.profile.id.clone()),
                profile_name: prepared.profile.name.clone(),
                driver: prepared.profile.driver,
                query: query.to_string(),
                status: DatabaseHistoryStatus::Cancelled,
                duration_ms: Some(elapsed_ms),
                row_count: None,
                error: None,
                recorded_at: now(),
            };
            (entry, None, None, true)
        }
        Err(QueryRunError::Failed(error)) => {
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
            (entry, None, Some(redacted), false)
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
        cancelled,
        state,
    })
}

pub async fn cancel_query(
    core: &Core,
    secrets: &Arc<dyn SecretStore>,
    workspace_id: &WorkspaceId,
    profile_id: &str,
    cancellation: &QueryCancellation,
) -> Result<DatabaseCancelOutcome, String> {
    let Some(target) = cancellation.request_cancel(workspace_id.as_str(), profile_id) else {
        return Ok(DatabaseCancelOutcome { requested: false });
    };
    let Some(pending) = target.pending else {
        return Ok(DatabaseCancelOutcome { requested: true });
    };
    let prepared = prepare_profile(core, secrets, workspace_id, profile_id).await?;
    if !cancellation.matches_active(target.token, pending) {
        return Ok(DatabaseCancelOutcome { requested: false });
    }
    let requested = match pending {
        PendingCancel::PostgreSql { backend_pid } => {
            cancel_postgres_backend(&prepared.connection_url, backend_pid, cancellation, target)
                .await
        }
        PendingCancel::MySql { connection_id } => {
            cancel_mysql_query(&prepared.connection_url, connection_id, cancellation, target).await
        }
    }
    .map_err(|error| redact_database_error(&error, &prepared.secret_values))?;
    Ok(DatabaseCancelOutcome { requested })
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
        let (directory, core, id) = setup().await;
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

        // Switching a saved profile from a networked driver to SQLite removes
        // the stale password, and SQLite profiles reject secret operations.
        save_workspace(&core, &secrets, &id, vec![profile()])
            .await
            .expect("restore profile");
        set_profile_secret(&core, &secrets, &id, "profile_1", "secret-value")
            .await
            .expect("store password before driver switch");
        let sqlite_profile = DatabaseConnectionProfile {
            id: "profile_1".to_string(),
            name: "Local file".to_string(),
            driver: DatabaseDriver::Sqlite,
            url: sqlite_url(&directory.path().join("switched.db")),
        };
        save_workspace(&core, &secrets, &id, vec![sqlite_profile])
            .await
            .expect("save sqlite profile under the same id");
        assert_eq!(store.get(&format!("{id}:profile_1")).expect("get"), None);
        let error = set_profile_secret(&core, &secrets, &id, "profile_1", "value")
            .await
            .expect_err("sqlite profiles do not use passwords");
        assert!(error.contains("do not use stored passwords"));
        let error = clear_profile_secret(&core, &secrets, &id, "profile_1")
            .await
            .expect_err("sqlite profiles do not use passwords");
        assert!(error.contains("do not use stored passwords"));
        assert!(!secret_statuses(&core, &secrets, &id)
            .await
            .expect("statuses")[0]
            .present);
    }

    #[test]
    fn cancellation_tracks_only_the_active_workspace_and_profile_query() {
        let cancellation = QueryCancellation::new();
        let run = cancellation
            .begin("ws_1", "profile_1")
            .expect("begin active query");
        assert!(cancellation.begin("ws_1", "profile_1").is_err());
        assert!(cancellation.request_cancel("ws_2", "profile_1").is_none());
        assert!(cancellation.request_cancel("ws_1", "profile_2").is_none());
        assert!(!run.is_cancel_requested());

        run.set_pending(PendingCancel::PostgreSql { backend_pid: 4242 });
        let target = cancellation
            .request_cancel("ws_1", "profile_1")
            .expect("matching active query");
        assert_eq!(
            target.pending,
            Some(PendingCancel::PostgreSql { backend_pid: 4242 })
        );
        assert!(run.is_cancel_requested());
        assert!(cancellation.matches_active(
            target.token,
            PendingCancel::PostgreSql { backend_pid: 4242 }
        ));
        assert!(!cancellation.matches_active(
            target.token,
            PendingCancel::MySql { connection_id: 4242 }
        ));
        assert!(!cancellation.matches_active(
            target.token + 1,
            PendingCancel::PostgreSql { backend_pid: 4242 }
        ));

        run.set_pending(PendingCancel::MySql { connection_id: 99 });
        let mysql_target = cancellation
            .request_cancel("ws_1", "profile_1")
            .expect("matching mysql active query");
        assert_eq!(
            mysql_target.pending,
            Some(PendingCancel::MySql { connection_id: 99 })
        );
        assert!(cancellation.matches_active(
            mysql_target.token,
            PendingCancel::MySql { connection_id: 99 }
        ));
        assert!(!cancellation.matches_active(
            mysql_target.token,
            PendingCancel::PostgreSql { backend_pid: 99 }
        ));

        drop(run);
        assert!(!cancellation.matches_active(
            mysql_target.token,
            PendingCancel::MySql { connection_id: 99 }
        ));
        assert!(cancellation.request_cancel("ws_1", "profile_1").is_none());
    }

    #[test]
    fn mysql_binary_column_types_use_hex_display() {
        for type_name in [
            "BINARY",
            "VARBINARY",
            "TINYBLOB",
            "BLOB",
            "MEDIUMBLOB",
            "LONGBLOB",
            "BIT",
            "GEOMETRY",
            "VECTOR",
        ] {
            assert!(
                mysql_type_uses_hex_display(type_name),
                "{type_name} should display as hex"
            );
        }
        for type_name in [
            "VARCHAR",
            "CHAR",
            "TEXT",
            "TINYTEXT",
            "MEDIUMTEXT",
            "LONGTEXT",
            "INT",
            "BIGINT UNSIGNED",
            "DECIMAL",
            "DATE",
            "DATETIME",
            "JSON",
            "ENUM",
            "SET",
            "BOOLEAN",
        ] {
            assert!(
                !mysql_type_uses_hex_display(type_name),
                "{type_name} should display as text"
            );
        }
    }

    #[tokio::test]
    async fn cancelled_sqlite_query_stops_before_opening_the_file() {
        let cancellation = QueryCancellation::new();
        let mut run = cancellation
            .begin("ws_1", "profile_1")
            .expect("begin active query");
        cancellation
            .request_cancel("ws_1", "profile_1")
            .expect("request cancellation");
        let outcome = execute_sqlite_query_controlled(
            "sqlite:///path/that/does/not/exist.db",
            "SELECT 1",
            Some(&mut run),
        )
        .await;
        assert!(matches!(outcome, Err(QueryRunError::Cancelled)));
    }

    fn sqlite_url(path: &std::path::Path) -> String {
        let text = path.to_string_lossy().replace('\\', "/");
        if text.starts_with('/') {
            format!("sqlite://{text}")
        } else {
            format!("sqlite:///{text}")
        }
    }

    fn sqlite_profile(path: &std::path::Path) -> DatabaseConnectionProfile {
        DatabaseConnectionProfile {
            id: "profile_sqlite".to_string(),
            name: "Local SQLite".to_string(),
            driver: DatabaseDriver::Sqlite,
            url: sqlite_url(path),
        }
    }

    async fn create_sqlite_fixture(path: &std::path::Path) {
        use sqlx::Connection as _;

        let options = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true);
        let mut connection = sqlx::sqlite::SqliteConnection::connect_with(&options)
            .await
            .expect("connect fixture SQLite");
        for statement in [
            "CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT NOT NULL, note TEXT, score REAL, payload BLOB, untyped)",
            "INSERT INTO items (id, name, note, score, payload, untyped) VALUES (1, 'Alpha', NULL, 1.5, X'00FF', 'value'), (2, 'Beta', 'note', NULL, NULL, 42)",
            "CREATE VIEW item_names AS SELECT id, name FROM items",
            "CREATE TABLE cap (id INTEGER PRIMARY KEY)",
            "WITH RECURSIVE counter(value) AS (VALUES(1) UNION ALL SELECT value + 1 FROM counter WHERE value < 505) INSERT INTO cap (id) SELECT value FROM counter",
        ] {
            sqlx::raw_sql(statement)
                .execute(&mut connection)
                .await
                .expect("seed fixture SQLite");
        }
        connection.close().await.expect("close fixture SQLite");
    }

    #[tokio::test]
    async fn sqlite_adapter_reads_rows_and_schema_without_writes() {
        let (directory, core, id) = setup().await;
        let database_path = directory.path().join("sample.sqlite3");
        create_sqlite_fixture(&database_path).await;
        let store = Arc::new(MemorySecretStore::default());
        let secrets: Arc<dyn SecretStore> = store.clone();
        let profile = sqlite_profile(&database_path);
        save_workspace(&core, &secrets, &id, vec![profile.clone()])
            .await
            .expect("save sqlite profile");

        let statuses = secret_statuses(&core, &secrets, &id)
            .await
            .expect("sqlite secret statuses");
        assert_eq!(statuses.len(), 1);
        assert!(!statuses[0].present);
        assert!(store.values.lock().expect("store").is_empty());

        let schema = inspect_schema(&core, &secrets, &id, &profile.id)
            .await
            .expect("inspect sqlite schema");
        assert_eq!(schema.namespaces.len(), 1);
        assert_eq!(schema.namespaces[0].name, "main");
        let items = schema.namespaces[0]
            .tables
            .iter()
            .find(|table| table.name == "items")
            .expect("items table");
        assert_eq!(items.kind, "table");
        let name_column = items
            .columns
            .iter()
            .find(|column| column.name == "name")
            .expect("name column");
        assert_eq!(name_column.data_type, "TEXT");
        assert!(!name_column.nullable);
        let note_column = items
            .columns
            .iter()
            .find(|column| column.name == "note")
            .expect("note column");
        assert!(note_column.nullable);
        let untyped_column = items
            .columns
            .iter()
            .find(|column| column.name == "untyped")
            .expect("untyped column");
        assert!(untyped_column.data_type.is_empty());
        let view = schema.namespaces[0]
            .tables
            .iter()
            .find(|table| table.name == "item_names")
            .expect("item_names view");
        assert_eq!(view.kind, "view");
        assert!(!schema.truncated);

        let outcome = run_query(
            &core,
            &secrets,
            &id,
            &profile.id,
            "SELECT id, name, note, score, payload FROM items ORDER BY id",
            &QueryCancellation::new(),
        )
        .await
        .expect("run sqlite query");
        assert!(!outcome.cancelled);
        assert!(outcome.error.is_none());
        let result = outcome.result.expect("sqlite query result");
        assert_eq!(
            result.columns,
            vec!["id", "name", "note", "score", "payload"]
        );
        assert_eq!(
            result.rows,
            vec![
                vec!["1", "Alpha", "NULL", "1.5", "0x00ff"],
                vec!["2", "Beta", "note", "NULL", "NULL"],
            ]
        );
        assert_eq!(outcome.state.history.len(), 1);
        assert_eq!(
            outcome.state.history[0].status,
            DatabaseHistoryStatus::Succeeded
        );
        assert_eq!(outcome.state.history[0].driver, DatabaseDriver::Sqlite);
        assert_eq!(outcome.state.history[0].row_count, Some(2));

        let write_error = run_query(
            &core,
            &secrets,
            &id,
            &profile.id,
            "DELETE FROM items",
            &QueryCancellation::new(),
        )
        .await
        .expect_err("keyword gate rejects writes");
        assert!(write_error.contains("Only SELECT, WITH, and EXPLAIN"));
        let multi_error = run_query(
            &core,
            &secrets,
            &id,
            &profile.id,
            "SELECT 1; DELETE FROM items",
            &QueryCancellation::new(),
        )
        .await
        .expect_err("single-statement gate rejects stacked statements");
        assert!(multi_error.contains("one SQL statement"));
        let state = core.database_state(&id).await.expect("database state");
        assert_eq!(state.history.len(), 1);

        // Bypass the keyword gate to confirm the connection itself is opened
        // with read-only SQLite semantics.
        let direct_error = execute_sqlite_query(&sqlite_url(&database_path), "DELETE FROM items")
            .await
            .expect_err("read-only SQLite connection rejects writes");
        let lower = direct_error.to_ascii_lowercase();
        assert!(
            lower.contains("readonly")
                || lower.contains("read-only")
                || lower.contains("attempt to write")
        );
        let remaining = execute_sqlite_query(
            &sqlite_url(&database_path),
            "SELECT COUNT(*) FROM items",
        )
        .await
        .expect("read fixture rows after rejected write");
        assert_eq!(remaining.rows, vec![vec!["2".to_string()]]);

        let capped = run_query(
            &core,
            &secrets,
            &id,
            &profile.id,
            "SELECT id FROM cap ORDER BY id",
            &QueryCancellation::new(),
        )
        .await
        .expect("run row-cap sqlite query");
        let capped_result = capped.result.expect("capped result");
        assert!(capped_result.truncated);
        assert_eq!(capped_result.rows.len(), MAX_RESULT_ROWS);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn sqlite_query_can_be_cancelled_explicitly() {
        let (directory, core, id) = setup().await;
        let database_path = directory.path().join("cancel.sqlite3");
        create_sqlite_fixture(&database_path).await;
        let store = Arc::new(MemorySecretStore::default());
        let secrets: Arc<dyn SecretStore> = store;
        let profile = sqlite_profile(&database_path);
        save_workspace(&core, &secrets, &id, vec![profile.clone()])
            .await
            .expect("save sqlite profile");
        let cancellation = QueryCancellation::new();
        let query_future = run_query(
            &core,
            &secrets,
            &id,
            &profile.id,
            "WITH RECURSIVE counter(value) AS (VALUES(0) UNION ALL SELECT value + 1 FROM counter) SELECT COUNT(*) FROM counter",
            &cancellation,
        );
        let cancel_future = async {
            loop {
                if cancellation.active_query(id.as_str(), &profile.id) {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            cancel_query(&core, &secrets, &id, &profile.id, &cancellation).await
        };
        let (outcome, cancel_outcome) = tokio::time::timeout(
            std::time::Duration::from_secs(8),
            async { tokio::join!(query_future, cancel_future) },
        )
        .await
        .expect("cancelled sqlite query returns promptly");
        assert!(cancel_outcome.expect("cancel command succeeds").requested);
        let outcome = outcome.expect("cancelled sqlite query returns an outcome");
        assert!(outcome.cancelled);
        assert!(outcome.result.is_none());
        assert!(outcome.error.is_none());
        let entry = &outcome.state.history[0];
        assert_eq!(entry.status, DatabaseHistoryStatus::Cancelled);
        assert!(entry.error.is_none());
        assert!(entry.row_count.is_none());
    }

    #[tokio::test]
    async fn cancelled_query_stops_before_connecting() {
        let cancellation = QueryCancellation::new();
        let mut run = cancellation
            .begin("ws_1", "profile_1")
            .expect("begin active query");
        cancellation
            .request_cancel("ws_1", "profile_1")
            .expect("request cancellation");
        let outcome = execute_postgres_query_controlled(
            "postgresql://dev@127.0.0.1:1/app",
            "SELECT 1",
            Some(&mut run),
        )
        .await;
        assert!(matches!(outcome, Err(QueryRunError::Cancelled)));
    }

    #[tokio::test]
    async fn cancel_before_backend_pid_marks_the_active_query_without_connecting() {
        let (_directory, core, id) = setup().await;
        let store = Arc::new(MemorySecretStore::default());
        let secrets: Arc<dyn SecretStore> = store;
        let cancellation = QueryCancellation::new();

        let idle = cancel_query(&core, &secrets, &id, "profile_1", &cancellation)
            .await
            .expect("cancel with no active query");
        assert!(!idle.requested);

        let run = cancellation
            .begin(id.as_str(), "profile_1")
            .expect("begin active query");
        let requested = cancel_query(&core, &secrets, &id, "profile_1", &cancellation)
            .await
            .expect("cancel active query before pid is known");
        assert!(requested.requested);
        assert!(run.is_cancel_requested());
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
