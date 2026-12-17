use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::model::{
    validate_collections, validate_environments, validate_workspace_state, ApiCollection,
    ApiEnvironment, ApiWorkspaceState,
};

pub const API_EXPORT_FORMAT: &str = "developaa.api.export";
pub const API_EXPORT_VERSION: u32 = 1;
pub const MAX_API_DOCUMENT_BYTES: usize = 32 * 1024 * 1024;

/// Versioned, human-readable API collection and environment exchange document.
/// It never contains secret values or request history.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApiExportDocument {
    pub format: String,
    pub version: u32,
    pub exported_at: String,
    #[serde(default)]
    pub collections: Vec<ApiCollection>,
    #[serde(default)]
    pub environments: Vec<ApiEnvironment>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApiImportSummary {
    pub collections: usize,
    pub environments: usize,
}

pub fn validate_export_document(document: &ApiExportDocument) -> Result<(), String> {
    if document.format != API_EXPORT_FORMAT {
        return Err("The file is not a Developaa API export.".to_string());
    }
    if document.version != API_EXPORT_VERSION {
        return Err(format!(
            "Unsupported API export version {}; expected {API_EXPORT_VERSION}.",
            document.version
        ));
    }
    if document.exported_at.trim().is_empty()
        || document.exported_at.chars().count() > 64
        || document.exported_at.chars().any(char::is_control)
    {
        return Err("API export timestamp is not valid.".to_string());
    }
    validate_collections(&document.collections)?;
    validate_environments(&document.environments)?;
    Ok(())
}

fn ensure_document_size<T: Serialize>(value: &T, label: &str) -> Result<Vec<u8>, String> {
    let bytes = serde_json::to_vec(value)
        .map_err(|error| format!("Could not serialize {label}: {error}"))?;
    if bytes.len() > MAX_API_DOCUMENT_BYTES {
        return Err(format!("{label} exceeds the 32 MB API data limit."));
    }
    Ok(bytes)
}

/// Validate that a persisted workspace state fits the API data size bound.
pub fn validate_workspace_state_size(state: &ApiWorkspaceState) -> Result<(), String> {
    ensure_document_size(state, "API workspace state").map(|_| ())
}

/// Serialize the collections and environments of a state as a versioned API
/// export document. Secret values and request history are excluded.
pub fn export_document(state: &ApiWorkspaceState, exported_at: &str) -> Result<String, String> {
    validate_collections(&state.collections)?;
    validate_environments(&state.environments)?;
    let document = ApiExportDocument {
        format: API_EXPORT_FORMAT.to_string(),
        version: API_EXPORT_VERSION,
        exported_at: exported_at.to_string(),
        collections: state.collections.clone(),
        environments: state.environments.clone(),
    };
    validate_export_document(&document)?;
    let content = serde_json::to_string_pretty(&document)
        .map_err(|error| format!("Could not format API export: {error}"))?;
    if content.len() > MAX_API_DOCUMENT_BYTES {
        return Err("API export exceeds the 32 MB API data limit.".to_string());
    }
    Ok(content)
}

/// Parse and validate a bounded import document. Errors never echo file
/// contents.
pub fn parse_import(bytes: &[u8]) -> Result<ApiExportDocument, String> {
    if bytes.len() > MAX_API_DOCUMENT_BYTES {
        return Err("API import exceeds the 32 MB limit.".to_string());
    }
    let document: ApiExportDocument = serde_json::from_slice(bytes).map_err(|error| {
        format!(
            "API import could not be parsed (line {}, column {}).",
            error.line(),
            error.column()
        )
    })?;
    validate_export_document(&document)?;
    Ok(document)
}

/// Merge an import into an existing state. Imports never overwrite existing
/// collections or environments; duplicate identifiers are rejected and the
/// state is left untouched on any validation error. History is preserved.
pub fn merge_import(
    state: &mut ApiWorkspaceState,
    document: &ApiExportDocument,
) -> Result<ApiImportSummary, String> {
    validate_workspace_state(state)?;
    validate_export_document(document)?;

    let collection_ids: BTreeSet<&str> = state
        .collections
        .iter()
        .map(|collection| collection.id.as_str())
        .collect();
    for collection in &document.collections {
        if collection_ids.contains(collection.id.as_str()) {
            return Err(format!(
                "A collection with ID {} already exists in this workspace.",
                collection.id
            ));
        }
    }
    let environment_ids: BTreeSet<&str> = state
        .environments
        .iter()
        .map(|environment| environment.id.as_str())
        .collect();
    for environment in &document.environments {
        if environment_ids.contains(environment.id.as_str()) {
            return Err(format!(
                "An environment with ID {} already exists in this workspace.",
                environment.id
            ));
        }
    }

    let mut candidate = state.clone();
    candidate
        .collections
        .extend(document.collections.iter().cloned());
    candidate
        .environments
        .extend(document.environments.iter().cloned());
    validate_workspace_state(&candidate)?;
    validate_workspace_state_size(&candidate)?;
    *state = candidate;
    Ok(ApiImportSummary {
        collections: document.collections.len(),
        environments: document.environments.len(),
    })
}
