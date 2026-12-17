use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use url::Url;

/// Service name used in the operating system credential store for database
/// connection profile passwords.
pub const SECRET_SERVICE_NAME: &str = "developaa.database";

pub const MAX_PROFILES: usize = 50;
pub const MAX_HISTORY_ENTRIES: usize = 50;
pub const MAX_ID_CHARS: usize = 64;
pub const MAX_NAME_CHARS: usize = 80;
pub const MAX_URL_CHARS: usize = 4_096;
pub const MAX_QUERY_CHARS: usize = 16_384;
pub const MAX_HISTORY_ERROR_CHARS: usize = 300;
pub const MAX_SECRET_BYTES: usize = 8_192;
pub const MAX_RESULT_COLUMNS: usize = 256;
pub const MAX_RESULT_ROWS: usize = 500;
pub const MAX_CELL_CHARS: usize = 32_768;
pub const MAX_SCHEMA_TABLES: usize = 300;
pub const MAX_SCHEMA_COLUMNS: usize = 2_000;
pub const MAX_DATABASE_DOCUMENT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_RESULT_EXPORT_BYTES: usize = 32 * 1024 * 1024;

const SENSITIVE_QUERY_MARKERS: &[&str] = &[
    "password", "passwd", "pwd", "secret", "token", "api_key", "apikey",
];

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DatabaseDriver {
    PostgreSql,
}

impl DatabaseDriver {
    pub fn as_str(self) -> &'static str {
        match self {
            DatabaseDriver::PostgreSql => "postgresql",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            DatabaseDriver::PostgreSql => "PostgreSQL",
        }
    }
}

/// Saved connection metadata. Passwords are never stored here; when a profile
/// has a stored password it lives in the operating system credential store.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseConnectionProfile {
    pub id: String,
    pub name: String,
    pub driver: DatabaseDriver,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseSecretStatus {
    pub profile_id: String,
    pub present: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DatabaseHistoryStatus {
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseHistoryEntry {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<String>,
    pub profile_name: String,
    pub driver: DatabaseDriver,
    pub query: String,
    pub status: DatabaseHistoryStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub recorded_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseWorkspaceState {
    #[serde(default)]
    pub profiles: Vec<DatabaseConnectionProfile>,
    #[serde(default)]
    pub history: Vec<DatabaseHistoryEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseQueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub duration_ms: u64,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseSchemaColumn {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseSchemaTable {
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub columns: Vec<DatabaseSchemaColumn>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseSchemaNamespace {
    pub name: String,
    #[serde(default)]
    pub tables: Vec<DatabaseSchemaTable>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseSchemaSnapshot {
    pub fetched_at: String,
    pub duration_ms: u64,
    pub namespaces: Vec<DatabaseSchemaNamespace>,
    pub truncated: bool,
}

pub fn validate_id(value: &str, label: &str) -> Result<(), String> {
    if value.is_empty() || value.len() > MAX_ID_CHARS {
        return Err(format!(
            "{label} must be between 1 and {MAX_ID_CHARS} characters."
        ));
    }
    if !value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(format!(
            "{label} may contain only letters, digits, hyphens, and underscores."
        ));
    }
    Ok(())
}

pub fn validate_name(value: &str, label: &str) -> Result<(), String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_NAME_CHARS {
        return Err(format!(
            "{label} must be between 1 and {MAX_NAME_CHARS} characters."
        ));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(format!("{label} cannot contain control characters."));
    }
    Ok(())
}

fn looks_sensitive_query_parameter(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SENSITIVE_QUERY_MARKERS
        .iter()
        .any(|marker| lower.contains(marker))
}

pub fn validate_profile(profile: &DatabaseConnectionProfile) -> Result<(), String> {
    validate_id(&profile.id, "Connection profile ID")?;
    validate_name(&profile.name, "Connection profile name")?;
    if profile.url.is_empty() {
        return Err("Connection URL cannot be empty.".to_string());
    }
    if profile.url != profile.url.trim() {
        return Err("Connection URLs cannot have leading or trailing whitespace.".to_string());
    }
    if profile.url.chars().count() > MAX_URL_CHARS {
        return Err(format!(
            "Connection URLs cannot exceed {MAX_URL_CHARS} characters."
        ));
    }
    if profile
        .url
        .chars()
        .any(|character| character.is_control() || character.is_whitespace())
    {
        return Err("Connection URLs cannot contain whitespace or control characters.".to_string());
    }
    let parsed = Url::parse(&profile.url).map_err(|_| {
        format!(
            "Enter a valid {} connection URL.",
            profile.driver.display_name()
        )
    })?;
    match profile.driver {
        DatabaseDriver::PostgreSql => {
            if !matches!(parsed.scheme(), "postgres" | "postgresql") {
                return Err(
                    "PostgreSQL profiles require a postgres:// or postgresql:// URL.".to_string(),
                );
            }
        }
    }
    if parsed.password().is_some() {
        return Err(
            "Saved connection profiles cannot include embedded passwords; store the password in the operating system credential store instead."
                .to_string(),
        );
    }
    if parsed.fragment().is_some() {
        return Err("Connection URLs cannot include a fragment.".to_string());
    }
    for (name, _value) in parsed.query_pairs() {
        if looks_sensitive_query_parameter(&name) {
            return Err(format!(
                "Connection URLs cannot include a likely credential parameter ({name}); store the password in the operating system credential store instead."
            ));
        }
    }
    let has_host_query = parsed
        .query_pairs()
        .any(|(name, value)| name.eq_ignore_ascii_case("host") && !value.is_empty());
    if parsed.host_str().is_none() && !has_host_query {
        return Err("Connection URLs must include a host or a host query parameter.".to_string());
    }
    Ok(())
}

pub fn validate_profiles(profiles: &[DatabaseConnectionProfile]) -> Result<(), String> {
    if profiles.len() > MAX_PROFILES {
        return Err(format!(
            "A workspace cannot store more than {MAX_PROFILES} connection profiles."
        ));
    }
    let mut ids = BTreeSet::new();
    for profile in profiles {
        validate_profile(profile)?;
        if !ids.insert(profile.id.as_str()) {
            return Err(format!("Duplicate connection profile ID: {}", profile.id));
        }
    }
    Ok(())
}

pub fn validate_history_entry(entry: &DatabaseHistoryEntry) -> Result<(), String> {
    validate_id(&entry.id, "History entry ID")?;
    if let Some(profile_id) = &entry.profile_id {
        validate_id(profile_id, "History profile ID")?;
    }
    validate_name(&entry.profile_name, "History profile name")?;
    if entry.query.trim().is_empty() {
        return Err("History entry query cannot be empty.".to_string());
    }
    if entry.query.chars().count() > MAX_QUERY_CHARS {
        return Err(format!(
            "History entry query cannot exceed {MAX_QUERY_CHARS} characters."
        ));
    }
    if entry.query.contains('\0') {
        return Err("History entry query cannot contain NUL characters.".to_string());
    }
    if entry.recorded_at.trim().is_empty() || entry.recorded_at.chars().count() > 64 {
        return Err("History entry timestamp is not valid.".to_string());
    }
    if entry.recorded_at.chars().any(char::is_control) {
        return Err("History entry timestamp is not valid.".to_string());
    }
    if let Some(row_count) = entry.row_count {
        if row_count > MAX_RESULT_ROWS {
            return Err("History entry row count is not valid.".to_string());
        }
        if entry.status == DatabaseHistoryStatus::Cancelled {
            return Err("A cancelled history entry cannot include a row count.".to_string());
        }
    }
    match (&entry.status, &entry.error) {
        (DatabaseHistoryStatus::Succeeded, Some(_)) => {
            return Err("A succeeded history entry cannot include an error.".to_string());
        }
        (DatabaseHistoryStatus::Failed, None) => {
            return Err("A failed history entry must include an error.".to_string());
        }
        (DatabaseHistoryStatus::Failed, Some(error)) => {
            if error.trim().is_empty() || error.chars().count() > MAX_HISTORY_ERROR_CHARS {
                return Err("History error message is not valid.".to_string());
            }
            if error.chars().any(char::is_control) {
                return Err("History error message cannot contain control characters.".to_string());
            }
        }
        (DatabaseHistoryStatus::Cancelled, Some(_)) => {
            return Err("A cancelled history entry cannot include an error.".to_string());
        }
        (DatabaseHistoryStatus::Succeeded | DatabaseHistoryStatus::Cancelled, None) => {}
    }
    Ok(())
}

pub fn validate_workspace_state(state: &DatabaseWorkspaceState) -> Result<(), String> {
    validate_profiles(&state.profiles)?;
    crate::history::validate_history(&state.history)
}

pub fn validate_query_result(result: &DatabaseQueryResult) -> Result<(), String> {
    if result.columns.len() > MAX_RESULT_COLUMNS {
        return Err(format!(
            "Query results cannot contain more than {MAX_RESULT_COLUMNS} columns."
        ));
    }
    if result.rows.len() > MAX_RESULT_ROWS {
        return Err(format!(
            "Query results cannot contain more than {MAX_RESULT_ROWS} rows for export."
        ));
    }
    if result.columns.iter().any(|column| {
        column.trim().is_empty()
            || column.chars().count() > 256
            || column.chars().any(char::is_control)
    }) {
        return Err("Query result column names are not valid for export.".to_string());
    }
    for row in &result.rows {
        if row.len() != result.columns.len() {
            return Err("Query result rows do not match the column count.".to_string());
        }
        for cell in row {
            if cell.contains('\0') {
                return Err(
                    "Query results containing NUL characters cannot be exported.".to_string(),
                );
            }
        }
    }
    Ok(())
}
