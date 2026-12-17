use std::collections::BTreeSet;
use std::path::PathBuf;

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
    MySql,
    Sqlite,
}

impl DatabaseDriver {
    pub fn as_str(self) -> &'static str {
        match self {
            DatabaseDriver::PostgreSql => "postgresql",
            DatabaseDriver::MySql => "mysql",
            DatabaseDriver::Sqlite => "sqlite",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            DatabaseDriver::PostgreSql => "PostgreSQL",
            DatabaseDriver::MySql => "MySQL",
            DatabaseDriver::Sqlite => "SQLite",
        }
    }

    /// SQLite files are local and opened without credentials; only networked
    /// drivers use the operating system credential store for passwords.
    pub fn supports_password(self) -> bool {
        !matches!(self, DatabaseDriver::Sqlite)
    }
}

/// Validated locations and read-only options for a SQLite connection profile.
/// SQLite URLs are resolved into an explicit local file path before SQLx sees
/// them so URI query parameters, relative paths, and in-memory databases cannot
/// bypass the read-only, single-file boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqliteLocation {
    pub path: PathBuf,
    pub immutable: bool,
    pub shared_cache: bool,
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

fn validate_mysql_identifier_parameter(name: &str, value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err(format!(
            "MySQL {name} must be 1 to 64 letters, digits, or underscores."
        ));
    }
    Ok(())
}

fn validate_mysql_timezone(value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > 64
        || !value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b':' | b'/' | b'_' | b'.')
        })
    {
        return Err(
            "MySQL timezone must be 1 to 64 letters, digits, or + - : / _ . characters."
                .to_string(),
        );
    }
    Ok(())
}

fn validate_mysql_tls_sni(value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > 253
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'))
    {
        return Err(
            "MySQL tls-sni-servername must be 1 to 253 letters, digits, hyphens, or dots."
                .to_string(),
        );
    }
    Ok(())
}

fn validate_mysql_query_parameters<'a>(
    pairs: impl Iterator<Item = (std::borrow::Cow<'a, str>, std::borrow::Cow<'a, str>)>,
) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for (name, value) in pairs {
        let name = name.as_ref();
        let value = value.as_ref();
        let canonical = match name {
            "sslmode" | "ssl-mode" => {
                let normalized = value.to_ascii_lowercase();
                if !matches!(
                    normalized.as_str(),
                    "disabled" | "preferred" | "required" | "verify_ca" | "verify_identity"
                ) {
                    return Err(
                        "MySQL sslmode must be disabled, preferred, required, verify_ca, or verify_identity."
                            .to_string(),
                    );
                }
                "sslmode"
            }
            "charset" => {
                validate_mysql_identifier_parameter("charset", value)?;
                "charset"
            }
            "collation" => {
                validate_mysql_identifier_parameter("collation", value)?;
                "collation"
            }
            "timezone" | "time-zone" => {
                validate_mysql_timezone(value)?;
                "timezone"
            }
            "statement-cache-capacity" => {
                let capacity = value.parse::<usize>().map_err(|_| {
                    "MySQL statement-cache-capacity must be a whole number between 0 and 1000."
                        .to_string()
                })?;
                if capacity > 1000 {
                    return Err(
                        "MySQL statement-cache-capacity must be between 0 and 1000.".to_string()
                    );
                }
                "statement-cache-capacity"
            }
            "tls-sni-servername" => {
                validate_mysql_tls_sni(value)?;
                "tls-sni-servername"
            }
            "socket" | "sslca" | "ssl-ca" | "sslcert" | "ssl-cert" | "sslkey" | "ssl-key" => {
                return Err(format!(
                    "MySQL connection parameter {name} is not supported in saved profiles."
                ));
            }
            _ => {
                return Err(format!(
                    "Unsupported MySQL connection parameter: {name}. Supported parameters are sslmode, charset, collation, timezone, statement-cache-capacity, and tls-sni-servername."
                ));
            }
        };
        if !seen.insert(canonical) {
            return Err(format!(
                "MySQL connection parameter {name} may only appear once (parameter aliases count as the same option)."
            ));
        }
    }
    Ok(())
}

fn percent_decode_path(input: &str) -> Result<String, String> {
    fn hex_digit(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    let bytes = input.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return Err(
                    "SQLite paths contain an invalid percent-encoded character.".to_string()
                );
            }
            let (Some(high), Some(low)) =
                (hex_digit(bytes[index + 1]), hex_digit(bytes[index + 2]))
            else {
                return Err(
                    "SQLite paths contain an invalid percent-encoded character.".to_string()
                );
            };
            decoded.push(high * 16 + low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).map_err(|_| "SQLite paths must decode to valid UTF-8.".to_string())
}

#[cfg(windows)]
fn normalize_sqlite_path(decoded: String) -> String {
    let bytes = decoded.as_bytes();
    if decoded.starts_with('/')
        && bytes.len() >= 3
        && bytes[1].is_ascii_alphabetic()
        && bytes[2] == b':'
    {
        return decoded[1..].to_string();
    }
    decoded
}

#[cfg(not(windows))]
fn normalize_sqlite_path(decoded: String) -> String {
    decoded
}

/// Parse and validate a SQLite profile URL into an explicit absolute local path
/// plus the limited supported read-only options.
pub fn resolve_sqlite_location(url: &str) -> Result<SqliteLocation, String> {
    if url.is_empty() {
        return Err("Connection URL cannot be empty.".to_string());
    }
    if url != url.trim() {
        return Err("Connection URLs cannot have leading or trailing whitespace.".to_string());
    }
    if url.chars().count() > MAX_URL_CHARS {
        return Err(format!(
            "Connection URLs cannot exceed {MAX_URL_CHARS} characters."
        ));
    }
    if url
        .chars()
        .any(|character| character.is_control() || character.is_whitespace())
    {
        return Err("Connection URLs cannot contain whitespace or control characters.".to_string());
    }
    let parsed = Url::parse(url).map_err(|_| "Enter a valid SQLite connection URL.".to_string())?;
    if parsed.scheme() != "sqlite" {
        return Err("SQLite profiles require a sqlite:// URL.".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(
            "SQLite connection URLs cannot include a username or password; SQLite profiles use an absolute local file path without credentials."
                .to_string(),
        );
    }
    if parsed.fragment().is_some() {
        return Err("Connection URLs cannot include a fragment.".to_string());
    }
    if parsed.host_str().is_some_and(|host| !host.is_empty()) || parsed.port().is_some() {
        return Err(
            "SQLite connection URLs must point to an absolute local file path without a host or port."
                .to_string(),
        );
    }
    let mut immutable = false;
    let mut shared_cache = false;
    let mut seen = BTreeSet::new();
    for (name, value) in parsed.query_pairs() {
        let name = name.as_ref();
        let value = value.as_ref();
        if looks_sensitive_query_parameter(name) {
            return Err(format!(
                "Connection URLs cannot include a likely credential parameter ({name}); store the password in the operating system credential store instead."
            ));
        }
        let canonical = match name {
            "mode" => {
                if !value.eq_ignore_ascii_case("ro") {
                    return Err(
                        "SQLite profiles are read-only; the mode parameter may only be mode=ro."
                            .to_string(),
                    );
                }
                "mode"
            }
            "immutable" => {
                if value.eq_ignore_ascii_case("true") || value == "1" {
                    immutable = true;
                } else if value.eq_ignore_ascii_case("false") || value == "0" {
                    immutable = false;
                } else {
                    return Err("SQLite immutable must be true, false, 1, or 0.".to_string());
                }
                "immutable"
            }
            "cache" => {
                if value.eq_ignore_ascii_case("shared") {
                    shared_cache = true;
                } else if value.eq_ignore_ascii_case("private") {
                    shared_cache = false;
                } else {
                    return Err("SQLite cache must be private or shared.".to_string());
                }
                "cache"
            }
            "vfs" => {
                return Err(
                    "SQLite vfs parameters are not supported in saved profiles.".to_string()
                );
            }
            _ => {
                return Err(format!(
                    "Unsupported SQLite connection parameter: {name}. Supported parameters are mode=ro, immutable, and cache."
                ));
            }
        };
        if !seen.insert(canonical) {
            return Err(format!(
                "SQLite connection parameter {name} may only appear once."
            ));
        }
    }
    let raw_path = parsed.path();
    if raw_path.is_empty() {
        return Err("SQLite connection URLs must include an absolute file path.".to_string());
    }
    let lowercase_path = raw_path.to_ascii_lowercase();
    if ["%2f", "%5c", "%3f", "%23", "%00"]
        .iter()
        .any(|marker| lowercase_path.contains(marker))
    {
        return Err(
            "SQLite paths cannot contain percent-encoded path separators, query markers, or NUL bytes."
                .to_string(),
        );
    }
    let decoded = normalize_sqlite_path(percent_decode_path(raw_path)?);
    if decoded.contains('\0') {
        return Err("SQLite paths cannot contain NUL characters.".to_string());
    }
    let lower_decoded = decoded.to_ascii_lowercase();
    if lower_decoded.starts_with("file:") {
        return Err(
            "SQLite paths cannot use a file: URI; enter an absolute local file path.".to_string(),
        );
    }
    let path = PathBuf::from(&decoded);
    if path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(":memory:"))
    {
        return Err(
            "SQLite profiles must point to a database file, not an in-memory database.".to_string(),
        );
    }
    if !path.is_absolute() {
        return Err(
            "SQLite connection URLs must point to an absolute local file path (for example sqlite:///home/me/app.db or sqlite:///C:/data/app.db)."
                .to_string(),
        );
    }
    Ok(SqliteLocation {
        path,
        immutable,
        shared_cache,
    })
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
    match profile.driver {
        DatabaseDriver::PostgreSql => {
            if !matches!(parsed.scheme(), "postgres" | "postgresql") {
                return Err(
                    "PostgreSQL profiles require a postgres:// or postgresql:// URL.".to_string(),
                );
            }
            let has_host_query = parsed
                .query_pairs()
                .any(|(name, value)| name.eq_ignore_ascii_case("host") && !value.is_empty());
            if parsed.host_str().is_none() && !has_host_query {
                return Err(
                    "Connection URLs must include a host or a host query parameter.".to_string(),
                );
            }
        }
        DatabaseDriver::MySql => {
            if parsed.scheme() != "mysql" {
                return Err("MySQL profiles require a mysql:// URL.".to_string());
            }
            validate_mysql_query_parameters(parsed.query_pairs())?;
            if parsed.host_str().is_none_or(str::is_empty) {
                return Err("MySQL connection URLs must include a host.".to_string());
            }
        }
        DatabaseDriver::Sqlite => {
            resolve_sqlite_location(&profile.url)?;
        }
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
