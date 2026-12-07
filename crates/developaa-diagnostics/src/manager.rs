use std::collections::{HashMap, HashSet};
use std::path::Path;

use developaa_protocol::types::{Diagnostic, WorkspaceId};

use crate::error::{Error, Result};

pub const MAX_DIAGNOSTICS: usize = 5_000;
const MAX_MESSAGE_LEN: usize = 2_000;
const MAX_FILE_LEN: usize = 1_024;
const MAX_LABEL_LEN: usize = 200;

pub struct DiagnosticsManager {
    diagnostics: HashMap<WorkspaceId, Vec<Diagnostic>>,
}

impl DiagnosticsManager {
    pub fn new() -> Self {
        Self {
            diagnostics: HashMap::new(),
        }
    }

    pub fn restore(&mut self, diagnostics: impl IntoIterator<Item = (WorkspaceId, Vec<Diagnostic>)>) {
        for (workspace_id, items) in diagnostics {
            self.diagnostics.insert(workspace_id, items);
        }
    }

    pub fn publish(
        &mut self,
        workspace_id: &WorkspaceId,
        root: Option<&Path>,
        diagnostics: Vec<Diagnostic>,
    ) -> Result<Vec<Diagnostic>> {
        if diagnostics.len() > MAX_DIAGNOSTICS {
            return Err(Error::TooMany {
                limit: MAX_DIAGNOSTICS,
            });
        }

        let mut seen = HashSet::new();
        let mut normalized = Vec::with_capacity(diagnostics.len());

        for diagnostic in diagnostics {
            let file = normalize_file(root, &diagnostic.file);
            if file.is_empty() {
                continue;
            }

            let message = truncate(diagnostic.message.trim(), MAX_MESSAGE_LEN);
            if message.is_empty() {
                continue;
            }

            let item = Diagnostic {
                file: truncate(&file, MAX_FILE_LEN),
                severity: diagnostic.severity,
                code: diagnostic
                    .code
                    .map(|value| truncate(value.trim(), MAX_LABEL_LEN))
                    .filter(|value| !value.is_empty()),
                source: diagnostic
                    .source
                    .map(|value| truncate(value.trim(), MAX_LABEL_LEN))
                    .filter(|value| !value.is_empty()),
                message,
                line: diagnostic.line.max(1),
                column: diagnostic.column.max(1),
            };

            let key = format!(
                "{}:{}:{}:{:?}:{:?}:{}",
                item.file, item.line, item.column, item.severity, item.code, item.message
            );
            if seen.insert(key) {
                normalized.push(item);
            }
        }

        normalized.sort_by(|left, right| {
            severity_rank(left)
                .cmp(&severity_rank(right))
                .then_with(|| left.file.cmp(&right.file))
                .then_with(|| left.line.cmp(&right.line))
        });

        self.diagnostics
            .insert(workspace_id.clone(), normalized.clone());
        Ok(normalized)
    }

    pub fn clear(&mut self, workspace_id: &WorkspaceId) {
        self.diagnostics.insert(workspace_id.clone(), Vec::new());
    }

    pub fn remove(&mut self, workspace_id: &WorkspaceId) {
        self.diagnostics.remove(workspace_id);
    }

    pub fn get(&self, workspace_id: &WorkspaceId) -> &[Diagnostic] {
        self.diagnostics
            .get(workspace_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn all(&self) -> Vec<(WorkspaceId, Vec<Diagnostic>)> {
        self.diagnostics
            .iter()
            .map(|(id, diagnostics)| (id.clone(), diagnostics.clone()))
            .collect()
    }
}

fn severity_rank(diagnostic: &Diagnostic) -> u8 {
    match diagnostic.severity {
        developaa_protocol::types::Severity::Error => 0,
        developaa_protocol::types::Severity::Warning => 1,
        developaa_protocol::types::Severity::Information => 2,
        developaa_protocol::types::Severity::Hint => 3,
    }
}

fn normalize_file(root: Option<&Path>, file: &str) -> String {
    let mut normalized = file.trim().replace('\\', "/");

    if let Some(root) = root {
        let root_string = root.to_string_lossy().replace('\\', "/");
        if let Some(stripped) = normalized.strip_prefix(&root_string) {
            normalized = stripped.trim_start_matches('/').to_string();
        }
    }

    if normalized.len() > MAX_FILE_LEN {
        normalized.truncate(MAX_FILE_LEN);
    }

    normalized.trim_start_matches("./").to_string()
}

fn truncate(value: &str, limit: usize) -> String {
    if value.chars().count() <= limit {
        return value.to_string();
    }
    value.chars().take(limit).collect()
}

impl Default for DiagnosticsManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use developaa_protocol::types::Severity;

    #[test]
    fn normalizes_deduplicates_and_sorts() {
        let mut manager = DiagnosticsManager::new();
        let id = WorkspaceId::new();
        let root = Path::new("/work/project");

        let diagnostics = vec![
            Diagnostic {
                file: "/work/project/src/b.ts".to_string(),
                severity: Severity::Warning,
                code: Some("TS1".to_string()),
                source: Some("ts".to_string()),
                message: "warning".to_string(),
                line: 2,
                column: 1,
            },
            Diagnostic {
                file: "src/a.ts".to_string(),
                severity: Severity::Error,
                code: Some("TS2".to_string()),
                source: Some("ts".to_string()),
                message: "error".to_string(),
                line: 4,
                column: 3,
            },
            Diagnostic {
                file: "src/a.ts".to_string(),
                severity: Severity::Error,
                code: Some("TS2".to_string()),
                source: Some("ts".to_string()),
                message: "error".to_string(),
                line: 4,
                column: 3,
            },
        ];

        let stored = manager.publish(&id, Some(root), diagnostics).expect("publish");
        assert_eq!(stored.len(), 2);
        assert_eq!(stored[0].severity, Severity::Error);
        assert_eq!(stored[0].file, "src/a.ts");
        assert_eq!(stored[1].file, "src/b.ts");
    }

    #[test]
    fn rejects_oversized_payloads() {
        let mut manager = DiagnosticsManager::new();
        let diag = Diagnostic {
            file: "a".to_string(),
            severity: Severity::Hint,
            code: None,
            source: None,
            message: "hint".to_string(),
            line: 1,
            column: 1,
        };
        let result = manager.publish(
            &WorkspaceId::new(),
            None,
            std::iter::repeat(diag).take(MAX_DIAGNOSTICS + 1).collect(),
        );
        assert!(result.is_err());
    }
}
