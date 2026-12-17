use crate::model::MAX_QUERY_CHARS;

/// Validate that a statement is a bounded, single read-only statement.
///
/// The keyword gate is defense in depth alongside the database session's
/// read-only transaction; the database user's own grants remain the real write
/// boundary. Statements beginning with `SELECT`, `WITH`, or `EXPLAIN` are
/// accepted after optional leading SQL comments and whitespace.
pub fn validate_read_only_query(query: &str) -> Result<(), String> {
    if query.trim().is_empty() {
        return Err("Enter a read-only SQL query.".to_string());
    }
    if query.chars().count() > MAX_QUERY_CHARS {
        return Err(format!(
            "Queries cannot exceed {MAX_QUERY_CHARS} characters."
        ));
    }
    if query.contains('\0') {
        return Err("Queries cannot contain NUL characters.".to_string());
    }
    let Some(first_word) = first_sql_word(query) else {
        return Err("Only SELECT, WITH, and EXPLAIN queries are allowed.".to_string());
    };
    match first_word.to_ascii_uppercase().as_str() {
        "SELECT" | "WITH" | "EXPLAIN" => Ok(()),
        _ => Err("Only SELECT, WITH, and EXPLAIN queries are allowed.".to_string()),
    }
}

fn first_sql_word(query: &str) -> Option<String> {
    let mut rest = query;
    loop {
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix("--") {
            rest = after.split_once('\n').map(|(_, tail)| tail).unwrap_or("");
            continue;
        }
        if let Some(after) = rest.strip_prefix("/*") {
            let end = after.find("*/")?;
            rest = &after[end + 2..];
            continue;
        }
        break;
    }
    let end = rest
        .char_indices()
        .find(|(_, character)| !character.is_ascii_alphabetic())
        .map(|(index, _)| index)
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    Some(rest[..end].to_string())
}
