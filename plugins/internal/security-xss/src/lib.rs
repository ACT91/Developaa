use developaa_plugin_sdk::security::{
    list_files, read_file, report_findings, scan_context, scan_output,
};
use developaa_plugin_sdk::{SecurityFindingInput, MAX_FINDING_EVIDENCE_BYTES, MAX_SCAN_FINDINGS};
wit_bindgen::generate!({
    path: "../../../crates/developaa-plugins/wit",
    world: "plugin",
});

struct SecurityXss;

impl Guest for SecurityXss {
    fn run() -> String {
        match run_scan() {
            Ok((reported, truncated)) => scan_output("security-xss", reported, truncated),
            Err(error) => serde_json::json!({ "error": error }).to_string(),
        }
    }
}

struct RuleMatcher {
    id: &'static str,
    message: &'static str,
    marker: &'static str,
}

const RULES: [RuleMatcher; 5] = [
    RuleMatcher {
        id: "xss-dangerous-html-sink",
        message: "DOM HTML sink writes markup; verify the input is sanitized",
        marker: "innerHTML",
    },
    RuleMatcher {
        id: "xss-react-dangerous-html",
        message: "React dangerouslySetInnerHTML requires sanitized HTML",
        marker: "dangerouslySetInnerHTML",
    },
    RuleMatcher {
        id: "xss-vue-raw-html",
        message: "Vue v-html renders raw HTML",
        marker: "v-html",
    },
    RuleMatcher {
        id: "xss-angular-bypass-security",
        message: "Angular bypassSecurityTrust* disables sanitization",
        marker: "bypassSecurityTrust",
    },
    RuleMatcher {
        id: "xss-jquery-html",
        message: "jQuery .html() writes markup; verify the input is sanitized",
        marker: ".html(",
    },
];

fn run_scan() -> Result<(usize, bool), String> {
    let context = scan_context(developaa::plugin::host::call)?;
    if !context.active {
        return Err("XSS security extension only runs inside a security scan".into());
    }
    let listed = list_files(developaa::plugin::host::call)?;
    let mut findings = Vec::new();
    let mut truncated = listed.truncated;
    'files: for path in &listed.files {
        if !is_web_source(path) {
            continue;
        }
        let content = match read_file(developaa::plugin::host::call, path) {
            Ok(file) => file.content,
            Err(_) => continue,
        };
        for (index, line) in content.lines().enumerate() {
            let Some((rule, needle)) = match_line(line) else {
                continue;
            };
            if findings.len() >= MAX_SCAN_FINDINGS {
                truncated = true;
                break 'files;
            }
            let column = line
                .find(needle)
                .map(|offset| line[..offset].chars().count() + 1)
                .unwrap_or(1);
            findings.push(SecurityFindingInput {
                rule: rule.id.to_string(),
                file: path.clone(),
                line: index + 1,
                column,
                message: rule.message.to_string(),
                evidence: Some(bounded_evidence(line)),
            });
        }
    }
    let response = report_findings(developaa::plugin::host::call, &findings, truncated)?;
    Ok((response.accepted, truncated))
}

fn is_web_source(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [
        ".html", ".htm", ".js", ".jsx", ".ts", ".tsx", ".mjs", ".cjs", ".vue", ".svelte",
        ".astro",
    ]
    .iter()
    .any(|suffix| lower.ends_with(suffix))
}

fn match_line(line: &str) -> Option<(&'static RuleMatcher, &'static str)> {
    if has_dangerous_html_sink(line) {
        return Some((&RULES[0], sink_marker(line)));
    }
    if line.contains(RULES[1].marker) {
        return Some((&RULES[1], RULES[1].marker));
    }
    if contains_attribute(line, "v-html") {
        return Some((&RULES[2], "v-html"));
    }
    if line.contains(RULES[3].marker) {
        return Some((&RULES[3], RULES[3].marker));
    }
    if line.contains(".html(")
        && (line.contains("$(") || line.contains("jQuery(") || line.contains("jQuery ."))
    {
        return Some((&RULES[4], ".html("));
    }
    None
}

fn has_dangerous_html_sink(line: &str) -> bool {
    let compact: String = line.chars().filter(|character| !character.is_whitespace()).collect();
    compact.contains(".innerHTML=")
        || compact.contains(".outerHTML=")
        || compact.contains("insertAdjacentHTML(")
        || compact.contains("document.write(")
        || compact.contains("document.writeln(")
}

fn sink_marker(line: &str) -> &'static str {
    if line.contains("innerHTML") {
        "innerHTML"
    } else if line.contains("outerHTML") {
        "outerHTML"
    } else if line.contains("insertAdjacentHTML") {
        "insertAdjacentHTML("
    } else if line.contains("document.writeln") {
        "document.writeln("
    } else {
        "document.write("
    }
}

/// Match `v-html` as an attribute-like token rather than as part of a word.
fn contains_attribute(line: &str, attribute: &str) -> bool {
    let mut search_from = 0;
    while let Some(offset) = line[search_from..].find(attribute) {
        let start = search_from + offset;
        let before = line[..start].chars().next_back();
        let after = line[start + attribute.len()..].chars().next();
        let before_ok = before.is_none_or(|character| {
            character.is_whitespace() || matches!(character, '<' | '/' | '"' | '\'')
        });
        let after_ok = after.is_none_or(|character| {
            character.is_whitespace() || matches!(character, '=' | '>' | '/')
        });
        if before_ok && after_ok {
            return true;
        }
        search_from = start + attribute.len();
    }
    false
}

fn bounded_evidence(line: &str) -> String {
    let limit = MAX_FINDING_EVIDENCE_BYTES.min(200);
    let trimmed = line.trim();
    if trimmed.len() <= limit {
        return trimmed.to_string();
    }
    let mut end = limit - 3;
    while !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &trimmed[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules_for(line: &str) -> Vec<&'static str> {
        match_line(line)
            .into_iter()
            .map(|(rule, _)| rule.id)
            .collect()
    }

    #[test]
    fn matches_dom_react_vue_and_angular_sinks() {
        assert_eq!(
            rules_for("element.innerHTML = userInput;"),
            vec!["xss-dangerous-html-sink"]
        );
        assert_eq!(
            rules_for("el.insertAdjacentHTML('beforeend', markup);"),
            vec!["xss-dangerous-html-sink"]
        );
        assert_eq!(
            rules_for("<div dangerouslySetInnerHTML={{ __html: html }} />"),
            vec!["xss-react-dangerous-html"]
        );
        assert_eq!(
            rules_for("<div v-html=\"rawHtml\"></div>"),
            vec!["xss-vue-raw-html"]
        );
        assert_eq!(
            rules_for("this.sanitizer.bypassSecurityTrustHtml(value);"),
            vec!["xss-angular-bypass-security"]
        );
        assert_eq!(
            rules_for("$(\"#out\").html(markup);"),
            vec!["xss-jquery-html"]
        );
    }

    #[test]
    fn ignores_non_sinks_and_unrelated_attribute_words() {
        assert!(rules_for("const innerHTML = 'not an assignment';").is_empty());
        assert!(rules_for("<div data-v-html-mode=\"off\"></div>").is_empty());
        assert!(rules_for("const text = element.textContent;").is_empty());
        assert!(!is_web_source("README.md"));
        assert!(is_web_source("src/App.tsx"));
        assert!(is_web_source("templates/page.VUE"));
    }

    #[test]
    fn evidence_is_bounded_on_utf8_boundaries() {
        let line = format!("const x = '{}';", "é".repeat(300));
        let evidence = bounded_evidence(&line);
        assert!(evidence.len() <= 240);
        assert!(evidence.ends_with("..."));
        assert!(std::str::from_utf8(evidence.as_bytes()).is_ok());
    }
}

export!(SecurityXss);
