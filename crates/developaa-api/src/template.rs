use std::collections::BTreeMap;

use crate::model::is_valid_variable_name;

/// Return the variable names referenced by `{{name}}` placeholders.
pub fn placeholder_names(template: &str) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    let mut rest = template;
    loop {
        let Some(start) = rest.find("{{") else {
            if rest.contains("}}") {
                return Err("Template contains an unmatched }}.".to_string());
            }
            break;
        };
        if rest[..start].contains("}}") {
            return Err("Template contains an unmatched }}.".to_string());
        }
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            return Err("Template contains an unclosed {{ placeholder.".to_string());
        };
        let raw = &after[..end];
        if raw.contains("{{") {
            return Err("Template contains a nested {{ placeholder.".to_string());
        }
        let name = raw.trim();
        if !is_valid_variable_name(name) {
            return Err(format!(
                "Invalid environment variable name in template: {name:?}."
            ));
        }
        names.push(name.to_string());
        rest = &after[end + 2..];
    }
    Ok(names)
}

pub fn validate_template(template: &str) -> Result<(), String> {
    placeholder_names(template).map(|_| ())
}

/// Substitute `{{name}}` placeholders in a single pass. Values are not
/// recursively expanded.
pub fn substitute(template: &str, variables: &BTreeMap<String, String>) -> Result<String, String> {
    let mut output = String::with_capacity(template.len());
    let mut rest = template;
    loop {
        let Some(start) = rest.find("{{") else {
            if rest.contains("}}") {
                return Err("Template contains an unmatched }}.".to_string());
            }
            output.push_str(rest);
            break;
        };
        if rest[..start].contains("}}") {
            return Err("Template contains an unmatched }}.".to_string());
        }
        output.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            return Err("Template contains an unclosed {{ placeholder.".to_string());
        };
        let raw = &after[..end];
        if raw.contains("{{") {
            return Err("Template contains a nested {{ placeholder.".to_string());
        }
        let name = raw.trim();
        if !is_valid_variable_name(name) {
            return Err(format!(
                "Invalid environment variable name in template: {name:?}."
            ));
        }
        let Some(value) = variables.get(name) else {
            return Err(format!("Missing environment variable: {name}"));
        };
        output.push_str(value);
        rest = &after[end + 2..];
    }
    Ok(output)
}
