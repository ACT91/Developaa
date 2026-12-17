use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::template::{placeholder_names, validate_template};

pub const MAX_COLLECTIONS: usize = 100;
pub const MAX_FOLDERS_PER_COLLECTION: usize = 50;
pub const MAX_REQUESTS_PER_FOLDER: usize = 100;
pub const MAX_REQUESTS_PER_COLLECTION: usize = 500;
pub const MAX_ENVIRONMENTS: usize = 20;
pub const MAX_VARIABLES_PER_ENVIRONMENT: usize = 100;
pub const MAX_HISTORY_ENTRIES: usize = 50;
pub const MAX_NAME_CHARS: usize = 80;
pub const MAX_ID_CHARS: usize = 64;
pub const MAX_VARIABLE_NAME_CHARS: usize = 64;
pub const MAX_VALUE_BYTES: usize = 8_192;
pub const MAX_URL_CHARS: usize = 4_096;
pub const MAX_HEADER_NAME_CHARS: usize = 128;
pub const MAX_HEADER_VALUE_CHARS: usize = 8_192;
pub const MAX_HEADERS: usize = 100;
pub const MAX_BODY_BYTES: usize = 1_048_576;
pub const MAX_HISTORY_URL_CHARS: usize = 8_192;
pub const MAX_HISTORY_ERROR_CHARS: usize = 300;
pub const SUPPORTED_METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"];

const SENSITIVE_HEADER_NAMES: &[&str] = &[
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
    "x-api-key",
    "api-key",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApiHeader {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ApiAuth {
    #[default]
    None,
    Bearer {
        variable: String,
    },
    Basic {
        username: String,
        password_variable: String,
    },
    ApiKey {
        header: String,
        variable: String,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApiRequestSpec {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: Vec<ApiHeader>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default)]
    pub auth: ApiAuth,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SavedApiRequest {
    pub id: String,
    pub name: String,
    #[serde(flatten)]
    pub request: ApiRequestSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApiFolder {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub requests: Vec<SavedApiRequest>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApiCollection {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub folders: Vec<ApiFolder>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApiEnvironmentVariable {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default)]
    pub secret: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApiEnvironment {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub variables: Vec<ApiEnvironmentVariable>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApiSecretInput {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApiHistoryEntry {
    pub id: String,
    pub method: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub recorded_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApiWorkspaceState {
    #[serde(default)]
    pub collections: Vec<ApiCollection>,
    #[serde(default)]
    pub environments: Vec<ApiEnvironment>,
    #[serde(default)]
    pub history: Vec<ApiHistoryEntry>,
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

pub fn is_valid_variable_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if name.len() > MAX_VARIABLE_NAME_CHARS {
        return false;
    }
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

pub fn validate_variable_name(name: &str, label: &str) -> Result<(), String> {
    if !is_valid_variable_name(name) {
        return Err(format!(
            "{label} must start with a letter or underscore, contain only letters, digits, and underscores, and be at most {MAX_VARIABLE_NAME_CHARS} characters."
        ));
    }
    Ok(())
}

pub fn is_valid_header_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_HEADER_NAME_CHARS
        && name.bytes().all(is_header_token_byte)
}

fn is_header_token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}

pub fn validate_header_name(name: &str) -> Result<(), String> {
    if !is_valid_header_name(name) {
        return Err("Header names must be valid HTTP header tokens.".to_string());
    }
    Ok(())
}

pub fn url_has_userinfo(url: &str) -> bool {
    let Some(scheme_end) = url.find("://") else {
        return false;
    };
    let authority = url[scheme_end + 3..]
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    authority.contains('@')
}

pub fn is_sensitive_header_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SENSITIVE_HEADER_NAMES.contains(&lower.as_str())
}

pub fn validate_request_spec(spec: &ApiRequestSpec) -> Result<(), String> {
    if !SUPPORTED_METHODS.contains(&spec.method.as_str()) {
        return Err("Supported methods are GET, POST, PUT, PATCH, DELETE, and HEAD.".to_string());
    }
    if spec.url.is_empty() {
        return Err("Request URL cannot be empty.".to_string());
    }
    if spec.url.chars().count() > MAX_URL_CHARS {
        return Err(format!(
            "Request URL cannot exceed {MAX_URL_CHARS} characters."
        ));
    }
    if spec
        .url
        .chars()
        .any(|character| character.is_control() || character.is_whitespace())
    {
        return Err("Request URL cannot contain whitespace or control characters.".to_string());
    }
    if url_has_userinfo(&spec.url) {
        return Err(
            "Request URLs cannot include embedded credentials; use the authentication helper or environment variables."
                .to_string(),
        );
    }
    validate_template(&spec.url)?;

    if spec.headers.len() > MAX_HEADERS {
        return Err(format!(
            "A request cannot contain more than {MAX_HEADERS} headers."
        ));
    }
    for header in &spec.headers {
        validate_header_name(&header.name)?;
        if header.value.chars().count() > MAX_HEADER_VALUE_CHARS {
            return Err(format!(
                "Header values cannot exceed {MAX_HEADER_VALUE_CHARS} characters."
            ));
        }
        if header
            .value
            .chars()
            .any(|character| matches!(character, '\r' | '\n' | '\0'))
        {
            return Err("Header values cannot contain line breaks or NUL characters.".to_string());
        }
        let names = placeholder_names(&header.value)?;
        if is_sensitive_header_name(&header.name) && names.is_empty() {
            return Err(format!(
                "Saved requests cannot store a raw {} header; reference an environment variable with {{{{variable}}}} or use an authentication helper.",
                header.name
            ));
        }
    }

    if let Some(body) = &spec.body {
        if body.len() > MAX_BODY_BYTES {
            return Err("Request body exceeds the 1 MB limit.".to_string());
        }
        validate_template(body)?;
    }

    validate_auth(&spec.auth)?;
    validate_auth_header_conflicts(spec)?;
    Ok(())
}

fn validate_auth(auth: &ApiAuth) -> Result<(), String> {
    match auth {
        ApiAuth::None => Ok(()),
        ApiAuth::Bearer { variable } => validate_variable_name(variable, "Bearer token variable"),
        ApiAuth::Basic {
            username,
            password_variable,
        } => {
            if username.chars().count() > 512 {
                return Err("Basic authentication username is too long.".to_string());
            }
            if username.chars().any(char::is_control) {
                return Err(
                    "Basic authentication username cannot contain control characters.".to_string(),
                );
            }
            validate_template(username)?;
            validate_variable_name(password_variable, "Basic password variable")
        }
        ApiAuth::ApiKey { header, variable } => {
            validate_header_name(header)?;
            validate_variable_name(variable, "API key variable")
        }
    }
}

fn validate_auth_header_conflicts(spec: &ApiRequestSpec) -> Result<(), String> {
    let auth_header = match &spec.auth {
        ApiAuth::None => return Ok(()),
        ApiAuth::Bearer { .. } | ApiAuth::Basic { .. } => "Authorization",
        ApiAuth::ApiKey { header, .. } => header.as_str(),
    };
    if spec
        .headers
        .iter()
        .any(|header| header.name.eq_ignore_ascii_case(auth_header))
    {
        return Err(format!(
            "The request already defines a {auth_header} header; remove it or set authentication to none."
        ));
    }
    Ok(())
}

pub fn validate_saved_request(request: &SavedApiRequest) -> Result<(), String> {
    validate_id(&request.id, "Saved request ID")?;
    validate_name(&request.name, "Saved request name")?;
    validate_request_spec(&request.request)
}

pub fn validate_collection(collection: &ApiCollection) -> Result<(), String> {
    validate_id(&collection.id, "Collection ID")?;
    validate_name(&collection.name, "Collection name")?;
    if collection.folders.len() > MAX_FOLDERS_PER_COLLECTION {
        return Err(format!(
            "A collection cannot contain more than {MAX_FOLDERS_PER_COLLECTION} folders."
        ));
    }

    let mut folder_ids = BTreeSet::new();
    let mut request_ids = BTreeSet::new();
    let mut request_count = 0usize;
    for folder in &collection.folders {
        validate_id(&folder.id, "Folder ID")?;
        validate_name(&folder.name, "Folder name")?;
        if !folder_ids.insert(folder.id.as_str()) {
            return Err(format!("Duplicate folder ID: {}", folder.id));
        }
        if folder.requests.len() > MAX_REQUESTS_PER_FOLDER {
            return Err(format!(
                "A folder cannot contain more than {MAX_REQUESTS_PER_FOLDER} requests."
            ));
        }
        request_count += folder.requests.len();
        for request in &folder.requests {
            validate_saved_request(request)?;
            if !request_ids.insert(request.id.as_str()) {
                return Err(format!("Duplicate saved request ID: {}", request.id));
            }
        }
    }
    if request_count > MAX_REQUESTS_PER_COLLECTION {
        return Err(format!(
            "A collection cannot contain more than {MAX_REQUESTS_PER_COLLECTION} requests."
        ));
    }
    Ok(())
}

pub fn validate_collections(collections: &[ApiCollection]) -> Result<(), String> {
    if collections.len() > MAX_COLLECTIONS {
        return Err(format!(
            "The workspace cannot store more than {MAX_COLLECTIONS} collections."
        ));
    }
    let mut ids = BTreeSet::new();
    for collection in collections {
        validate_collection(collection)?;
        if !ids.insert(collection.id.as_str()) {
            return Err(format!("Duplicate collection ID: {}", collection.id));
        }
    }
    Ok(())
}

pub fn validate_environment(environment: &ApiEnvironment) -> Result<(), String> {
    validate_id(&environment.id, "Environment ID")?;
    validate_name(&environment.name, "Environment name")?;
    if environment.variables.len() > MAX_VARIABLES_PER_ENVIRONMENT {
        return Err(format!(
            "An environment cannot contain more than {MAX_VARIABLES_PER_ENVIRONMENT} variables."
        ));
    }
    let mut names = BTreeSet::new();
    for variable in &environment.variables {
        validate_variable_name(&variable.name, "Environment variable name")?;
        if !names.insert(variable.name.as_str()) {
            return Err(format!("Duplicate environment variable: {}", variable.name));
        }
        match (&variable.value, variable.secret) {
            (Some(_), true) => {
                return Err(format!(
                    "Secret variable {} must not include a stored value; enter secret values separately.",
                    variable.name
                ));
            }
            (Some(value), false) => {
                if value.len() > MAX_VALUE_BYTES {
                    return Err(format!(
                        "Environment variable values cannot exceed {MAX_VALUE_BYTES} bytes."
                    ));
                }
                if value.contains('\0') {
                    return Err(
                        "Environment variable values cannot contain NUL characters.".to_string()
                    );
                }
            }
            (None, false) => {}
            (None, true) => {}
        }
    }
    Ok(())
}

pub fn validate_environments(environments: &[ApiEnvironment]) -> Result<(), String> {
    if environments.len() > MAX_ENVIRONMENTS {
        return Err(format!(
            "The workspace cannot store more than {MAX_ENVIRONMENTS} environments."
        ));
    }
    let mut ids = BTreeSet::new();
    for environment in environments {
        validate_environment(environment)?;
        if !ids.insert(environment.id.as_str()) {
            return Err(format!("Duplicate environment ID: {}", environment.id));
        }
    }
    Ok(())
}

pub fn validate_environment_secrets(
    environment: &ApiEnvironment,
    secrets: &[ApiSecretInput],
) -> Result<(), String> {
    validate_environment(environment)?;
    let secret_names: BTreeSet<&str> = environment
        .variables
        .iter()
        .filter(|variable| variable.secret)
        .map(|variable| variable.name.as_str())
        .collect();
    let mut seen = BTreeSet::new();
    for secret in secrets {
        validate_variable_name(&secret.name, "Secret variable name")?;
        if !secret_names.contains(secret.name.as_str()) {
            return Err(format!(
                "Secret value supplied for {} which is not a secret variable in this environment.",
                secret.name
            ));
        }
        if !seen.insert(secret.name.as_str()) {
            return Err(format!("Duplicate secret value for {}.", secret.name));
        }
        if secret.value.is_empty() {
            return Err(format!("Secret value for {} cannot be empty.", secret.name));
        }
        if secret.value.len() > MAX_VALUE_BYTES {
            return Err(format!(
                "Secret values cannot exceed {MAX_VALUE_BYTES} bytes."
            ));
        }
        if secret.value.contains('\0') {
            return Err("Secret values cannot contain NUL characters.".to_string());
        }
    }
    Ok(())
}

pub fn validate_workspace_state(state: &ApiWorkspaceState) -> Result<(), String> {
    validate_collections(&state.collections)?;
    validate_environments(&state.environments)?;
    crate::history::validate_history(&state.history)
}

pub fn validate_history_entry(entry: &ApiHistoryEntry) -> Result<(), String> {
    validate_id(&entry.id, "History entry ID")?;
    if !SUPPORTED_METHODS.contains(&entry.method.as_str()) {
        return Err("History entry has an unsupported HTTP method.".to_string());
    }
    if entry.url.is_empty()
        || entry.url.chars().count() > MAX_HISTORY_URL_CHARS
        || entry.url.chars().any(char::is_control)
    {
        return Err("History entry URL is not valid.".to_string());
    }
    if entry.recorded_at.trim().is_empty() || entry.recorded_at.chars().count() > 64 {
        return Err("History entry timestamp is not valid.".to_string());
    }
    if entry
        .request_name
        .as_ref()
        .is_some_and(|name| name.chars().count() > MAX_NAME_CHARS)
    {
        return Err("History request name is too long.".to_string());
    }
    if entry
        .environment_name
        .as_ref()
        .is_some_and(|name| name.chars().count() > MAX_NAME_CHARS)
    {
        return Err("History environment name is too long.".to_string());
    }
    if entry
        .error
        .as_ref()
        .is_some_and(|error| error.chars().count() > MAX_HISTORY_ERROR_CHARS)
    {
        return Err("History error message is too long.".to_string());
    }
    Ok(())
}
