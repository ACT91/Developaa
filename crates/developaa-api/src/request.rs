use std::collections::{BTreeMap, BTreeSet};

use crate::model::{
    is_valid_header_name, url_has_userinfo, validate_request_spec, ApiAuth, ApiHeader,
    ApiRequestSpec, MAX_BODY_BYTES,
};
use crate::template::{placeholder_names, substitute};

pub const MAX_RESOLVED_URL_CHARS: usize = 16_384;
pub const MAX_RESOLVED_HEADER_VALUE_CHARS: usize = 32_768;
const MAX_BASIC_USERNAME_CHARS: usize = 512;

/// A request after environment substitution and authentication headers are
/// applied. It is only sent by the desktop shell in response to an explicit
/// user action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedApiRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<ApiHeader>,
    pub body: Option<String>,
}

/// Names of environment variables referenced anywhere in the request.
pub fn referenced_variables(spec: &ApiRequestSpec) -> Result<BTreeSet<String>, String> {
    validate_request_spec(spec)?;
    let mut names = BTreeSet::new();
    names.extend(placeholder_names(&spec.url)?);
    for header in &spec.headers {
        names.extend(placeholder_names(&header.value)?);
    }
    if let Some(body) = &spec.body {
        names.extend(placeholder_names(body)?);
    }
    match &spec.auth {
        ApiAuth::None => {}
        ApiAuth::Bearer { variable } => {
            names.insert(variable.clone());
        }
        ApiAuth::Basic {
            username,
            password_variable,
        } => {
            names.extend(placeholder_names(username)?);
            names.insert(password_variable.clone());
        }
        ApiAuth::ApiKey { variable, .. } => {
            names.insert(variable.clone());
        }
    }
    Ok(names)
}

pub fn resolve_request(
    spec: &ApiRequestSpec,
    variables: &BTreeMap<String, String>,
) -> Result<ResolvedApiRequest, String> {
    validate_request_spec(spec)?;
    let url = substitute(&spec.url, variables)?;

    let mut headers = Vec::with_capacity(spec.headers.len() + 1);
    for header in &spec.headers {
        headers.push(ApiHeader {
            name: header.name.clone(),
            value: substitute(&header.value, variables)?,
        });
    }

    let body = match &spec.body {
        Some(body) => Some(substitute(body, variables)?),
        None => None,
    };

    if let Some(auth) = resolve_auth(&spec.auth, variables)? {
        if headers
            .iter()
            .any(|header| header.name.eq_ignore_ascii_case(&auth.name))
        {
            return Err(format!(
                "The request already defines a {} header; remove it or set authentication to none.",
                auth.name
            ));
        }
        headers.push(auth);
    }

    validate_resolved_url(&url)?;
    for header in &headers {
        validate_resolved_header(header)?;
    }
    if let Some(body) = &body {
        if body.len() > MAX_BODY_BYTES {
            return Err("Request body exceeds the 1 MB limit.".to_string());
        }
    }

    Ok(ResolvedApiRequest {
        method: spec.method.clone(),
        url,
        headers,
        body,
    })
}

fn resolve_auth(
    auth: &ApiAuth,
    variables: &BTreeMap<String, String>,
) -> Result<Option<ApiHeader>, String> {
    match auth {
        ApiAuth::None => Ok(None),
        ApiAuth::Bearer { variable } => {
            let value = required_variable(variables, variable)?;
            if value.is_empty() {
                return Err(format!("Environment variable {variable} is empty."));
            }
            Ok(Some(ApiHeader {
                name: "Authorization".to_string(),
                value: format!("Bearer {value}"),
            }))
        }
        ApiAuth::Basic {
            username,
            password_variable,
        } => {
            let username = substitute(username, variables)?;
            if username.chars().count() > MAX_BASIC_USERNAME_CHARS {
                return Err("Basic authentication username is too long.".to_string());
            }
            let password = required_variable(variables, password_variable)?;
            let encoded = base64_encode(format!("{username}:{password}").as_bytes());
            Ok(Some(ApiHeader {
                name: "Authorization".to_string(),
                value: format!("Basic {encoded}"),
            }))
        }
        ApiAuth::ApiKey { header, variable } => {
            let value = required_variable(variables, variable)?;
            if value.is_empty() {
                return Err(format!("Environment variable {variable} is empty."));
            }
            Ok(Some(ApiHeader {
                name: header.clone(),
                value,
            }))
        }
    }
}

fn required_variable(variables: &BTreeMap<String, String>, name: &str) -> Result<String, String> {
    variables
        .get(name)
        .cloned()
        .ok_or_else(|| format!("Missing environment variable: {name}"))
}

fn validate_resolved_url(url: &str) -> Result<(), String> {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err("Only HTTP and HTTPS URLs are supported.".to_string());
    }
    if url
        .chars()
        .any(|character| character.is_control() || character.is_whitespace())
    {
        return Err("Request URL cannot contain whitespace or control characters.".to_string());
    }
    if url.chars().count() > MAX_RESOLVED_URL_CHARS {
        return Err("Request URL exceeds the 16 KB limit.".to_string());
    }
    if url_has_userinfo(url) {
        return Err(
            "Request URLs cannot include embedded credentials; use the authentication helper or environment variables."
                .to_string(),
        );
    }
    Ok(())
}

fn validate_resolved_header(header: &ApiHeader) -> Result<(), String> {
    if !is_valid_header_name(&header.name) {
        return Err("Header names must be valid HTTP header tokens.".to_string());
    }
    if header.value.chars().count() > MAX_RESOLVED_HEADER_VALUE_CHARS {
        return Err("Request header value exceeds the 32 KB limit.".to_string());
    }
    if header
        .value
        .chars()
        .any(|character| matches!(character, '\r' | '\n' | '\0'))
    {
        return Err("Header values cannot contain line breaks or NUL characters.".to_string());
    }
    Ok(())
}

pub(crate) fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0];
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);
        output.push(ALPHABET[(first >> 2) as usize] as char);
        output.push(ALPHABET[(((first & 0x03) << 4) | (second >> 4)) as usize] as char);
        if chunk.len() > 1 {
            output.push(ALPHABET[(((second & 0x0f) << 2) | (third >> 6)) as usize] as char);
        } else {
            output.push('=');
        }
        if chunk.len() > 2 {
            output.push(ALPHABET[(third & 0x3f) as usize] as char);
        } else {
            output.push('=');
        }
    }
    output
}
