use serde::{Deserialize, Serialize};

use crate::model::{
    validate_query_result, DatabaseQueryResult, DatabaseWorkspaceState,
    MAX_DATABASE_DOCUMENT_BYTES, MAX_RESULT_EXPORT_BYTES,
};

pub const DATABASE_RESULT_EXPORT_FORMAT: &str = "developaa.database.result";
pub const DATABASE_RESULT_EXPORT_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DatabaseResultFormat {
    Csv,
    Json,
}

impl DatabaseResultFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            DatabaseResultFormat::Csv => "csv",
            DatabaseResultFormat::Json => "json",
        }
    }
}

pub fn parse_result_format(value: &str) -> Result<DatabaseResultFormat, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "csv" => Ok(DatabaseResultFormat::Csv),
        "json" => Ok(DatabaseResultFormat::Json),
        _ => Err("Supported result export formats are CSV and JSON.".to_string()),
    }
}

/// Validate that a persisted workspace state fits the database data size bound.
pub fn validate_workspace_state_size(state: &DatabaseWorkspaceState) -> Result<(), String> {
    let bytes = serde_json::to_vec(state)
        .map_err(|error| format!("Could not serialize database workspace state: {error}"))?;
    if bytes.len() > MAX_DATABASE_DOCUMENT_BYTES {
        return Err("Database workspace state exceeds the 8 MB limit.".to_string());
    }
    Ok(())
}

fn csv_escape(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DatabaseResultExportDocument<'a> {
    format: &'static str,
    version: u32,
    exported_at: &'a str,
    truncated: bool,
    columns: &'a [String],
    rows: &'a [Vec<String>],
}

/// Serialize a bounded result snapshot for a new-file export. Exports contain
/// only columns, rows, and the truncation flag; connection URLs, profiles, and
/// queries are excluded.
pub fn export_result(
    result: &DatabaseQueryResult,
    format: DatabaseResultFormat,
    exported_at: &str,
) -> Result<String, String> {
    validate_query_result(result)?;
    if exported_at.trim().is_empty()
        || exported_at.chars().count() > 64
        || exported_at.chars().any(char::is_control)
    {
        return Err("Export timestamp is not valid.".to_string());
    }
    let content = match format {
        DatabaseResultFormat::Csv => {
            let mut output = String::new();
            output.push_str(
                &result
                    .columns
                    .iter()
                    .map(|column| csv_escape(column))
                    .collect::<Vec<_>>()
                    .join(","),
            );
            output.push_str("\r\n");
            for row in &result.rows {
                output.push_str(
                    &row.iter()
                        .map(|cell| csv_escape(cell))
                        .collect::<Vec<_>>()
                        .join(","),
                );
                output.push_str("\r\n");
            }
            output
        }
        DatabaseResultFormat::Json => {
            let document = DatabaseResultExportDocument {
                format: DATABASE_RESULT_EXPORT_FORMAT,
                version: DATABASE_RESULT_EXPORT_VERSION,
                exported_at,
                truncated: result.truncated,
                columns: &result.columns,
                rows: &result.rows,
            };
            serde_json::to_string_pretty(&document)
                .map_err(|error| format!("Could not format result export: {error}"))?
        }
    };
    if content.len() > MAX_RESULT_EXPORT_BYTES {
        return Err("Result export exceeds the 32 MB limit.".to_string());
    }
    Ok(content)
}
