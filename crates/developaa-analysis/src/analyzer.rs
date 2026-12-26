use std::collections::{HashMap, HashSet};

use developaa_protocol::types::{
    now, AnalysisSummary, Diagnostic, DiagnosticCoverageState, FileIssueCount, RuleIssueCount,
    Severity,
};

/// Stateless analysis over the diagnostics currently known for a project.
/// Expensive project-wide scans will be added as separate analyzers rather
/// than bloating this function.
pub struct Analyzer;

impl Analyzer {
    /// Summarize diagnostics. `health_score` is only present when `coverage`
    /// shows diagnostics came from a current source (`Connected` or
    /// `Collected`); an uncollected or stale workspace has no health score.
    pub fn analyze(
        diagnostics: &[Diagnostic],
        coverage: DiagnosticCoverageState,
    ) -> AnalysisSummary {
        let mut errors = 0;
        let mut warnings = 0;
        let mut information = 0;
        let mut hints = 0;
        let mut files: HashMap<&str, usize> = HashMap::new();
        let mut rules: HashMap<&str, usize> = HashMap::new();
        let mut affected: HashSet<&str> = HashSet::new();

        for diagnostic in diagnostics {
            match diagnostic.severity {
                Severity::Error => errors += 1,
                Severity::Warning => warnings += 1,
                Severity::Information => information += 1,
                Severity::Hint => hints += 1,
            }

            affected.insert(diagnostic.file.as_str());
            *files.entry(diagnostic.file.as_str()).or_default() += 1;

            if let Some(rule) = diagnostic
                .code
                .as_deref()
                .or(diagnostic.source.as_deref())
                .filter(|value| !value.is_empty())
            {
                *rules.entry(rule).or_default() += 1;
            }
        }

        let has_current_source = matches!(
            coverage,
            DiagnosticCoverageState::Connected | DiagnosticCoverageState::Collected
        );

        AnalysisSummary {
            total_diagnostics: diagnostics.len(),
            errors,
            warnings,
            information,
            hints,
            affected_files: affected.len(),
            health_score: has_current_source
                .then(|| health_score(errors, warnings, information, hints)),
            top_files: top_files(files),
            top_rules: top_rules(rules),
            generated_at: now(),
        }
    }
}

fn health_score(errors: usize, warnings: usize, information: usize, hints: usize) -> u8 {
    let penalty = errors as f64 * 6.0
        + warnings as f64 * 1.5
        + information as f64 * 0.25
        + hints as f64 * 0.05;
    (100.0 - penalty).clamp(0.0, 100.0).round() as u8
}

fn top_files(counts: HashMap<&str, usize>) -> Vec<FileIssueCount> {
    let mut items: Vec<_> = counts
        .into_iter()
        .map(|(file, count)| FileIssueCount {
            file: file.to_string(),
            count,
        })
        .collect();
    items.sort_by(|left, right| {
        right
            .count
            .cmp(&left.count)
            .then_with(|| left.file.cmp(&right.file))
    });
    items.truncate(5);
    items
}

fn top_rules(counts: HashMap<&str, usize>) -> Vec<RuleIssueCount> {
    let mut items: Vec<_> = counts
        .into_iter()
        .map(|(rule, count)| RuleIssueCount {
            rule: rule.to_string(),
            count,
        })
        .collect();
    items.sort_by(|left, right| {
        right
            .count
            .cmp(&left.count)
            .then_with(|| left.rule.cmp(&right.rule))
    });
    items.truncate(5);
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diagnostic(file: &str, severity: Severity, code: Option<&str>) -> Diagnostic {
        Diagnostic {
            file: file.to_string(),
            severity,
            code: code.map(str::to_string),
            source: Some("test".to_string()),
            message: "message".to_string(),
            line: 1,
            column: 1,
        }
    }

    #[test]
    fn summarizes_diagnostics() {
        let diagnostics = vec![
            diagnostic("src/a.ts", Severity::Error, Some("TS2322")),
            diagnostic("src/a.ts", Severity::Error, Some("TS2322")),
            diagnostic("src/b.ts", Severity::Warning, Some("no-unused-vars")),
            diagnostic("src/c.ts", Severity::Hint, None),
        ];

        let summary = Analyzer::analyze(&diagnostics, DiagnosticCoverageState::Connected);
        assert_eq!(summary.total_diagnostics, 4);
        assert_eq!(summary.errors, 2);
        assert_eq!(summary.warnings, 1);
        assert_eq!(summary.hints, 1);
        assert_eq!(summary.affected_files, 3);
        assert_eq!(summary.top_files[0].file, "src/a.ts");
        assert_eq!(summary.top_files[0].count, 2);
        assert_eq!(summary.top_rules[0].rule, "TS2322");
        assert!(summary.health_score.is_some_and(|score| score < 100));
    }

    #[test]
    fn connected_clean_project_has_full_health() {
        let summary = Analyzer::analyze(&[], DiagnosticCoverageState::Connected);
        assert_eq!(summary.health_score, Some(100));
        assert!(summary.top_files.is_empty());
    }

    #[test]
    fn uncollected_workspace_has_no_health_score() {
        let summary = Analyzer::analyze(&[], DiagnosticCoverageState::NotCollected);
        assert_eq!(summary.health_score, None);
        assert_eq!(summary.total_diagnostics, 0);
    }

    #[test]
    fn stale_workspace_has_no_health_score() {
        let diagnostics = vec![diagnostic("src/a.ts", Severity::Error, Some("TS2322"))];
        let summary = Analyzer::analyze(&diagnostics, DiagnosticCoverageState::Stale);
        assert_eq!(summary.health_score, None);
        assert_eq!(summary.errors, 1);
    }

    #[test]
    fn recent_collection_has_health_score() {
        let summary = Analyzer::analyze(&[], DiagnosticCoverageState::Collected);
        assert_eq!(summary.health_score, Some(100));
    }
}
