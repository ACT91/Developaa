use std::collections::BTreeSet;

use crate::model::{
    validate_id, validate_variable_name, ApiEnvironment, ApiSecretInput, MAX_HISTORY_ERROR_CHARS,
    MAX_HISTORY_URL_CHARS,
};

/// Service name used in the operating system credential store for API
/// environment secrets.
pub const SECRET_SERVICE_NAME: &str = "developaa.api";
pub const REDACTED: &str = "[REDACTED]";

const SENSITIVE_QUERY_MARKERS: &[&str] = &[
    "token",
    "secret",
    "password",
    "passwd",
    "auth",
    "key",
    "credential",
    "session",
    "signature",
    "sig",
];

/// Derive the credential-store account name for a workspace environment
/// secret. Secret values never become part of the account name.
pub fn secret_account(
    workspace_id: &str,
    environment_id: &str,
    variable: &str,
) -> Result<String, String> {
    validate_id(workspace_id, "Workspace ID")?;
    validate_id(environment_id, "Environment ID")?;
    validate_variable_name(variable, "Secret variable name")?;
    Ok(format!("{workspace_id}:{environment_id}:{variable}"))
}

/// Confirm that `name` is declared as a secret variable in `environment`.
pub fn environment_secret_variable(environment: &ApiEnvironment, name: &str) -> bool {
    environment
        .variables
        .iter()
        .any(|variable| variable.secret && variable.name == name)
}

/// Validate a single secret input against its environment before it is stored
/// in the operating system credential store.
pub fn validate_secret_input(
    environment: &ApiEnvironment,
    name: &str,
    value: &str,
) -> Result<(), String> {
    validate_environment_secret_values(
        environment,
        &[ApiSecretInput {
            name: name.to_string(),
            value: value.to_string(),
        }],
    )
}

fn validate_environment_secret_values(
    environment: &ApiEnvironment,
    secrets: &[ApiSecretInput],
) -> Result<(), String> {
    crate::model::validate_environment_secrets(environment, secrets)
}

/// Replace literal secret values with `[REDACTED]`. Longer values are replaced
/// first so one secret cannot partially mask another.
pub fn redact_secret_values(input: &str, secrets: &[String]) -> String {
    let mut values: Vec<&str> = secrets
        .iter()
        .map(String::as_str)
        .filter(|value| !value.is_empty())
        .collect();
    values.sort_by_key(|value| std::cmp::Reverse(value.len()));
    values.dedup();
    let mut output = input.to_string();
    for value in values {
        if output.contains(value) {
            output = output.replace(value, REDACTED);
        }
    }
    output
}

/// Redact credentials and secret query values before a URL is written to
/// request history or exported.
pub fn redact_url(url: &str, secrets: &[String]) -> String {
    let redacted = redact_secret_values(url, secrets);
    let mut result = redact_url_userinfo(&redacted);
    let (without_fragment, fragment) = match result.split_once('#') {
        Some((head, fragment)) => (head.to_string(), Some(fragment.to_string())),
        None => (result.clone(), None),
    };
    let (base, query) = match without_fragment.split_once('?') {
        Some((base, query)) => (base.to_string(), Some(redact_query_like(query))),
        None => (without_fragment.clone(), None),
    };
    result = base;
    if let Some(query) = query {
        result.push('?');
        result.push_str(&query);
    }
    if let Some(fragment) = fragment {
        result.push('#');
        result.push_str(&redact_query_like(&fragment));
    }
    truncate_chars(&result, MAX_HISTORY_URL_CHARS)
}

fn redact_url_userinfo(url: &str) -> String {
    let Some(scheme_end) = url.find("://") else {
        return url.to_string();
    };
    let authority_start = scheme_end + 3;
    let authority_end = url[authority_start..]
        .find(['/', '?', '#'])
        .map(|offset| authority_start + offset)
        .unwrap_or(url.len());
    let authority = &url[authority_start..authority_end];
    let Some(at) = authority.rfind('@') else {
        return url.to_string();
    };
    format!(
        "{}://{}@{}",
        &url[..scheme_end],
        REDACTED,
        &url[authority_start + at + 1..]
    )
}

fn redact_query_like(segment: &str) -> String {
    segment
        .split('&')
        .map(|pair| {
            let Some((name, _value)) = pair.split_once('=') else {
                if looks_sensitive_name(pair) {
                    return REDACTED.to_string();
                }
                return pair.to_string();
            };
            if looks_sensitive_name(name) {
                format!("{name}={REDACTED}")
            } else {
                pair.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("&")
}

fn looks_sensitive_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SENSITIVE_QUERY_MARKERS
        .iter()
        .any(|marker| lower.contains(marker))
}

/// Redact a network or validation error before placing it in request history.
/// Literal secret values are replaced everywhere, and embedded HTTP(S) URLs
/// have credentials and sensitive query parameters redacted even when they are
/// wrapped in punctuation.
pub fn redact_error(message: &str, secrets: &[String]) -> String {
    let sanitized: String = message
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    let redacted = redact_embedded_urls(&sanitized, secrets);
    truncate_chars(
        redacted
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .trim(),
        MAX_HISTORY_ERROR_CHARS,
    )
}

fn redact_embedded_urls(input: &str, secrets: &[String]) -> String {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    loop {
        let next = match (rest.find("http://"), rest.find("https://")) {
            (Some(left), Some(right)) => Some(left.min(right)),
            (Some(left), None) => Some(left),
            (None, Some(right)) => Some(right),
            (None, None) => None,
        };
        let Some(start) = next else {
            output.push_str(&redact_secret_values(rest, secrets));
            break;
        };
        output.push_str(&redact_secret_values(&rest[..start], secrets));
        let candidate = &rest[start..];
        let end = candidate
            .char_indices()
            .find(|(_, character)| {
                character.is_whitespace()
                    || matches!(character, ')' | ']' | '}' | '>' | '"' | '\'' | ',' | ';')
            })
            .map(|(index, _)| index)
            .unwrap_or(candidate.len());
        output.push_str(&redact_url(&candidate[..end], secrets));
        rest = &candidate[end..];
    }
    output
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }
    value.chars().take(max_chars).collect()
}

/// Collect the declared secret variable names for an environment.
pub fn declared_secret_names(environment: &ApiEnvironment) -> BTreeSet<String> {
    environment
        .variables
        .iter()
        .filter(|variable| variable.secret)
        .map(|variable| variable.name.clone())
        .collect()
}
