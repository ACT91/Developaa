use regex::Regex;
use std::sync::OnceLock;

/// Redact credential-like values in a single line of text.
///
/// The patterns cover key/value credentials, quoted JSON fields, authorization
/// headers, cookies, session identifiers, cloud key names, and credentials
/// embedded in connection URLs. This is pattern-based defense in depth, not a
/// guarantee that every secret is recognized.
pub(crate) fn redact_credential_patterns(line: &str) -> (String, usize) {
    static SECRET_VALUE: OnceLock<Regex> = OnceLock::new();
    static JSON_SECRET_VALUE: OnceLock<Regex> = OnceLock::new();
    static CREDENTIAL_URL: OnceLock<Regex> = OnceLock::new();
    let secret_value = SECRET_VALUE.get_or_init(|| {
        Regex::new(
            r#"(?i)\b([a-z0-9_-]*(?:authorization|auth|password|passwd|token|secret|credential|cookie|session(?:[_-]?id)?|api[_-]?key|access[_-]?key(?:[_-]?id)?|private[_-]?key))(\s*[:=]\s*)(?:(?:bearer|basic)\s+)?("[^"]*"|'[^']*'|[^\s,;&}]+)"#,
        )
        .expect("valid log redaction expression")
    });
    let json_secret_value = JSON_SECRET_VALUE.get_or_init(|| {
        Regex::new(
            r#"(?i)("(?:[a-z0-9_-]*(?:authorization|auth|password|passwd|token|secret|credential|cookie|session(?:[_-]?id)?|api[_-]?key|access[_-]?key(?:[_-]?id)?|private[_-]?key))"\s*:\s*")(?:[^"\\]|\\.)*(")"#,
        )
        .expect("valid JSON log redaction expression")
    });
    let credential_url = CREDENTIAL_URL.get_or_init(|| {
        Regex::new(
            r"(?i)\b(postgres(?:ql)?|mysql|mariadb|mongodb(?:\+srv)?|redis)://[^@\s]*:[^@\s]*@",
        )
        .expect("valid connection redaction expression")
    });

    let secret_matches = secret_value.find_iter(line).count();
    let json_secret_matches = json_secret_value.find_iter(line).count();
    let sanitized = json_secret_value.replace_all(line, "$1[REDACTED]$2");
    let sanitized = secret_value.replace_all(&sanitized, "$1$2[REDACTED]");
    let url_matches = credential_url.find_iter(&sanitized).count();
    let sanitized = credential_url.replace_all(&sanitized, "$1://[REDACTED]@");
    (
        sanitized.into_owned(),
        secret_matches + json_secret_matches + url_matches,
    )
}
