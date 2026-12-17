use crate::model::{DatabaseDriver, MAX_QUERY_CHARS};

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

/// Validate that a query contains exactly one SQL statement, respecting the
/// selected driver's quoting and comment rules. MySQL and SQLite execute
/// queries without bind parameters, which can otherwise allow a second
/// statement after a semicolon to escape the read-only boundary.
pub fn validate_single_statement(query: &str, driver: DatabaseDriver) -> Result<(), String> {
    let chars: Vec<char> = query.chars().collect();
    let length = chars.len();
    let mut index = 0;
    let mut saw_content = false;
    let mut terminated = false;
    let mut previous_mysql_word: Option<String> = None;

    while index < length {
        let character = chars[index];
        if character.is_whitespace() {
            index += 1;
            continue;
        }
        let is_comment = if character == '-' && chars.get(index + 1) == Some(&'-') {
            match driver {
                DatabaseDriver::MySql => chars
                    .get(index + 2)
                    .is_none_or(|next| next.is_ascii_whitespace() || next.is_ascii_control()),
                DatabaseDriver::PostgreSql | DatabaseDriver::Sqlite => true,
            }
        } else {
            false
        };
        if is_comment {
            index += 2;
            while index < length && !matches!(chars[index], '\n' | '\r') {
                index += 1;
            }
            continue;
        }
        if driver == DatabaseDriver::MySql && character == '#' {
            index += 1;
            while index < length && !matches!(chars[index], '\n' | '\r') {
                index += 1;
            }
            continue;
        }
        if character == '/' && chars.get(index + 1) == Some(&'*') {
            if driver == DatabaseDriver::MySql && chars.get(index + 2) == Some(&'!') {
                return Err(
                    "MySQL executable comments (/*! ... */) are not allowed in read-only queries."
                        .to_string(),
                );
            }
            index += 2;
            let mut depth = 1usize;
            while index < length && depth > 0 {
                if driver == DatabaseDriver::PostgreSql
                    && chars[index] == '/'
                    && chars.get(index + 1) == Some(&'*')
                {
                    depth += 1;
                    index += 2;
                } else if chars[index] == '*' && chars.get(index + 1) == Some(&'/') {
                    depth -= 1;
                    index += 2;
                } else {
                    index += 1;
                }
            }
            if depth != 0 {
                return Err("Queries cannot contain unterminated comments.".to_string());
            }
            continue;
        }
        let is_quote = character == '\''
            || character == '"'
            || (character == '`'
                && matches!(driver, DatabaseDriver::MySql | DatabaseDriver::Sqlite))
            || (character == '[' && driver == DatabaseDriver::Sqlite);
        if is_quote {
            if terminated {
                return Err(multiple_statement_error());
            }
            saw_content = true;
            index = skip_quoted(&chars, index, character, driver)?;
            continue;
        }
        if driver == DatabaseDriver::PostgreSql && character == '$' {
            if let Some(tag_end) = postgres_dollar_tag_end(&chars, index) {
                if terminated {
                    return Err(multiple_statement_error());
                }
                saw_content = true;
                let delimiter: Vec<char> = chars[index..=tag_end].to_vec();
                let mut cursor = tag_end + 1;
                let mut found = false;
                while cursor + delimiter.len() <= length {
                    if chars[cursor..cursor + delimiter.len()] == delimiter[..] {
                        cursor += delimiter.len();
                        found = true;
                        break;
                    }
                    cursor += 1;
                }
                if !found {
                    return Err(
                        "Queries cannot contain unterminated dollar-quoted strings.".to_string()
                    );
                }
                index = cursor;
                continue;
            }
        }
        if character == ';' {
            if !saw_content {
                return Err("Only one SQL statement can run at a time.".to_string());
            }
            if terminated {
                return Err(multiple_statement_error());
            }
            terminated = true;
            index += 1;
            continue;
        }
        if terminated {
            return Err(multiple_statement_error());
        }
        if driver == DatabaseDriver::MySql && (character.is_ascii_alphabetic() || character == '_')
        {
            let mut word_end = index + 1;
            while word_end < length
                && (chars[word_end].is_ascii_alphanumeric() || matches!(chars[word_end], '_' | '$'))
            {
                word_end += 1;
            }
            let word: String = chars[index..word_end]
                .iter()
                .collect::<String>()
                .to_ascii_uppercase();
            if matches!(word.as_str(), "OUTFILE" | "DUMPFILE")
                && previous_mysql_word.as_deref() == Some("INTO")
            {
                return Err(
                    "MySQL SELECT ... INTO OUTFILE and INTO DUMPFILE are not allowed in read-only queries."
                        .to_string(),
                );
            }
            previous_mysql_word = Some(word);
            saw_content = true;
            index = word_end;
            continue;
        }
        saw_content = true;
        index += 1;
    }

    if !saw_content {
        return Err("Enter a single read-only SQL statement.".to_string());
    }
    Ok(())
}

fn multiple_statement_error() -> String {
    "Only one SQL statement can run at a time.".to_string()
}

fn is_identifier_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '_' | '$')
}

fn postgres_escape_string_prefix(chars: &[char], quote_index: usize) -> bool {
    if quote_index == 0 {
        return false;
    }
    if !matches!(chars[quote_index - 1], 'e' | 'E') {
        return false;
    }
    quote_index < 2 || !is_identifier_character(chars[quote_index - 2])
}

fn skip_quoted(
    chars: &[char],
    start: usize,
    quote: char,
    driver: DatabaseDriver,
) -> Result<usize, String> {
    let length = chars.len();
    if quote == '[' {
        let mut index = start + 1;
        while index < length {
            if chars[index] == ']' {
                return Ok(index + 1);
            }
            index += 1;
        }
        return Err("Queries cannot contain unterminated quoted identifiers.".to_string());
    }
    let backslash_escapes = match driver {
        DatabaseDriver::MySql => matches!(quote, '\'' | '"'),
        DatabaseDriver::PostgreSql => quote == '\'' && postgres_escape_string_prefix(chars, start),
        DatabaseDriver::Sqlite => false,
    };
    let mut index = start + 1;
    while index < length {
        let character = chars[index];
        if backslash_escapes && character == '\\' {
            index += 2;
            continue;
        }
        if character == quote {
            if chars.get(index + 1) == Some(&quote) {
                index += 2;
                continue;
            }
            return Ok(index + 1);
        }
        index += 1;
    }
    Err("Queries cannot contain unterminated quoted strings or identifiers.".to_string())
}

fn postgres_dollar_tag_end(chars: &[char], start: usize) -> Option<usize> {
    let length = chars.len();
    let mut index = start + 1;
    if index >= length {
        return None;
    }
    if chars[index] == '$' {
        return Some(index);
    }
    if !(chars[index].is_ascii_alphabetic() || chars[index] == '_') {
        return None;
    }
    index += 1;
    while index < length && (chars[index].is_ascii_alphanumeric() || chars[index] == '_') {
        index += 1;
    }
    if chars.get(index) == Some(&'$') {
        Some(index)
    } else {
        None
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
