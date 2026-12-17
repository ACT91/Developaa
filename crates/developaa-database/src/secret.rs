use url::Url;

use crate::model::{
    validate_id, validate_profile, DatabaseConnectionProfile, DatabaseDriver, MAX_CELL_CHARS,
    MAX_SECRET_BYTES,
};

pub const REDACTED: &str = "[REDACTED]";
pub const TRUNCATED_CELL_SUFFIX: &str = "… [truncated]";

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

/// Derive the credential-store account name for a saved connection profile.
/// Passwords never become part of the account name.
pub fn secret_account(workspace_id: &str, profile_id: &str) -> Result<String, String> {
    validate_id(workspace_id, "Workspace ID")?;
    validate_id(profile_id, "Connection profile ID")?;
    Ok(format!("{workspace_id}:{profile_id}"))
}

pub fn validate_secret_value(value: &str) -> Result<(), String> {
    if value.is_empty() {
        return Err("Enter a password before storing it.".to_string());
    }
    if value.len() > MAX_SECRET_BYTES {
        return Err(format!("Passwords cannot exceed {MAX_SECRET_BYTES} bytes."));
    }
    if value.contains('\0') {
        return Err("Passwords cannot contain NUL characters.".to_string());
    }
    Ok(())
}

/// Build the in-memory connection URL for a profile. Saved profile metadata is
/// validated to exclude embedded passwords; a stored password is inserted only
/// at connection time and percent-encoded by the URL parser.
pub fn resolve_connection_url(
    profile: &DatabaseConnectionProfile,
    secret: Option<&str>,
) -> Result<String, String> {
    validate_profile(profile)?;
    if profile.driver == DatabaseDriver::Sqlite {
        return if secret.is_some() {
            Err("SQLite connection profiles do not use stored passwords.".to_string())
        } else {
            Ok(profile.url.clone())
        };
    }
    let Some(secret) = secret else {
        return Ok(profile.url.clone());
    };
    validate_secret_value(secret)?;
    let mut parsed = Url::parse(&profile.url)
        .map_err(|_| "Enter a valid database connection URL.".to_string())?;
    if parsed.password().is_some() {
        return Err(
            "Saved connection profiles cannot include embedded passwords; store the password in the operating system credential store instead."
                .to_string(),
        );
    }
    parsed.set_password(Some(secret)).map_err(|_| {
        "This connection URL cannot include a stored password; include the username and host in the profile URL."
            .to_string()
    })?;
    Ok(parsed.to_string())
}

/// Bound displayed cell sizes so a single oversized value cannot make a result
/// snapshot or export unwieldy.
pub fn bound_cell(value: String) -> String {
    if value.chars().count() <= MAX_CELL_CHARS {
        return value;
    }
    let mut bounded: String = value.chars().take(MAX_CELL_CHARS).collect();
    bounded.push_str(TRUNCATED_CELL_SUFFIX);
    bounded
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

/// Redact credentials and secret query values before a connection URL is shown
/// in an error message.
pub fn redact_connection_url(url: &str, secrets: &[String]) -> String {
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
    truncate_chars(&result, 4096)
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

/// Redact a connection or query error before it is shown in history or
/// returned to the view. Literal stored passwords are replaced everywhere and
/// embedded connection URLs have credentials and sensitive query parameters
/// removed.
pub fn redact_database_error(message: &str, secrets: &[String]) -> String {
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
        crate::model::MAX_HISTORY_ERROR_CHARS,
    )
}

fn redact_embedded_urls(input: &str, secrets: &[String]) -> String {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    loop {
        let next = [
            "postgres://",
            "postgresql://",
            "mysql://",
            "mariadb://",
            "sqlite://",
            "sqlite:",
            "http://",
            "https://",
        ]
        .iter()
        .filter_map(|scheme| rest.find(scheme))
        .min();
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
        output.push_str(&redact_connection_url(&candidate[..end], secrets));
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
