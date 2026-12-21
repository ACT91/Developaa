//! Explicit OSV.dev advisory query preparation and response parsing.
//!
//! This module performs no network access. The desktop shell sends the prepared
//! queries only after the developer confirms the action.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::inventory::DependencyKind;
use crate::lockfile::LockedDependency;
use crate::registry::registry_ecosystem;

pub const OSV_QUERYBATCH_ENDPOINT: &str = "https://api.osv.dev/v1/querybatch";
pub const OSV_VULNERABILITY_ENDPOINT: &str = "https://api.osv.dev/v1/vulns/";

const MAX_QUERIES: usize = 500;
const MAX_IDS_PER_PACKAGE: usize = 100;
const MAX_ID_CHARS: usize = 100;
const MAX_SUMMARY_CHARS: usize = 300;
const MAX_ALIASES: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AdvisoryTarget {
    pub name: String,
    pub version: String,
    pub ecosystem: String,
    pub source: String,
    pub direct: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<DependencyKind>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AdvisoryPackage {
    pub name: String,
    pub version: String,
    pub ecosystem: String,
    pub source: String,
    pub direct: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<DependencyKind>,
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AdvisoryDetail {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severity: Option<String>,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AdvisoryReport {
    pub checked_at: String,
    pub checked_packages: usize,
    pub skipped_packages: usize,
    pub truncated: bool,
    pub packages: Vec<AdvisoryPackage>,
    pub details: Vec<AdvisoryDetail>,
    pub details_truncated: bool,
}

#[derive(Debug, Default)]
pub struct PreparedQueries {
    pub targets: Vec<AdvisoryTarget>,
    pub skipped: usize,
    pub truncated: bool,
}

#[derive(Debug, Default)]
pub struct ParsedBatch {
    pub packages: Vec<AdvisoryPackage>,
    pub truncated: bool,
}

/// Prepare one query per distinct registry-identified package version.
///
/// Local, git, custom-registry, and unconfirmed identity entries are skipped
/// because their registry identity is not confirmed by the lockfile.
/// Duplicate entries are merged and retain the direct marker and scope of the
/// first confirmed entry.
pub fn prepare_queries(locked: &[LockedDependency]) -> PreparedQueries {
    let mut prepared = PreparedQueries::default();
    let mut targets: BTreeMap<(String, String, String), AdvisoryTarget> = BTreeMap::new();

    for entry in locked {
        let Some(ecosystem) = registry_ecosystem(entry) else {
            prepared.skipped += 1;
            continue;
        };
        let key = (
            ecosystem.to_string(),
            entry.name.to_ascii_lowercase(),
            entry.version.clone(),
        );
        if let Some(target) = targets.get_mut(&key) {
            target.direct |= entry.direct;
            if target.scope.is_none() {
                target.scope = entry.scope;
            }
            continue;
        }
        if targets.len() >= MAX_QUERIES {
            prepared.truncated = true;
            continue;
        }
        targets.insert(
            key,
            AdvisoryTarget {
                name: entry.name.clone(),
                version: entry.version.clone(),
                ecosystem: ecosystem.to_string(),
                source: entry.source.clone(),
                direct: entry.direct,
                scope: entry.scope,
            },
        );
    }

    prepared.targets = targets.into_values().collect();
    prepared
}

/// Build the OSV.dev querybatch request body for prepared targets.
pub fn querybatch_request(targets: &[AdvisoryTarget]) -> Value {
    json!({
        "queries": targets
            .iter()
            .map(|target| json!({
                "package": {
                    "name": target.name,
                    "ecosystem": target.ecosystem,
                },
                "version": target.version,
            }))
            .collect::<Vec<_>>(),
    })
}

/// Map an OSV.dev querybatch response back to the prepared targets.
pub fn parse_querybatch(
    targets: &[AdvisoryTarget],
    response: &Value,
) -> Result<ParsedBatch, String> {
    let results = response
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| "OSV.dev returned an unexpected response.".to_string())?;
    if results.len() != targets.len() {
        return Err(format!(
            "OSV.dev returned {} results for {} queries.",
            results.len(),
            targets.len()
        ));
    }

    let mut parsed = ParsedBatch::default();
    for (target, result) in targets.iter().zip(results) {
        if result.get("next_page_token").is_some() {
            parsed.truncated = true;
        }
        let mut ids = BTreeSet::new();
        if let Some(vulns) = result.get("vulns").and_then(Value::as_array) {
            for vuln in vulns {
                let Some(id) = vuln.get("id").and_then(Value::as_str) else {
                    continue;
                };
                if !safe_id(id) {
                    continue;
                }
                if !ids.contains(id) {
                    if ids.len() >= MAX_IDS_PER_PACKAGE {
                        parsed.truncated = true;
                        break;
                    }
                    ids.insert(id.to_string());
                }
            }
        }
        if !ids.is_empty() {
            parsed.packages.push(AdvisoryPackage {
                name: target.name.clone(),
                version: target.version.clone(),
                ecosystem: target.ecosystem.clone(),
                source: target.source.clone(),
                direct: target.direct,
                scope: target.scope,
                ids: ids.into_iter().collect(),
            });
        }
    }
    Ok(parsed)
}

/// Build a vulnerability detail URL only for an OSV-shaped identifier.
pub fn vulnerability_url(id: &str) -> Option<String> {
    if !safe_id(id) {
        return None;
    }
    Some(format!("{OSV_VULNERABILITY_ENDPOINT}{id}"))
}

/// Extract the small, display-safe subset of an OSV vulnerability record.
pub fn parse_vulnerability(id: &str, value: &Value) -> AdvisoryDetail {
    let summary = value
        .get("summary")
        .and_then(Value::as_str)
        .map(clean_summary)
        .filter(|summary| !summary.is_empty());
    let severity = value
        .get("database_specific")
        .and_then(|specific| specific.get("severity"))
        .and_then(Value::as_str)
        .map(|severity| severity.trim().to_ascii_lowercase())
        .filter(|severity| {
            matches!(
                severity.as_str(),
                "critical" | "high" | "moderate" | "medium" | "low" | "info"
            )
        });
    let mut aliases = Vec::new();
    if let Some(items) = value.get("aliases").and_then(Value::as_array) {
        for item in items {
            let Some(alias) = item.as_str() else {
                continue;
            };
            if !safe_id(alias) || alias == id || aliases.iter().any(|existing| existing == alias) {
                continue;
            }
            if aliases.len() >= MAX_ALIASES {
                break;
            }
            aliases.push(alias.to_string());
        }
    }
    AdvisoryDetail {
        id: id.to_string(),
        summary,
        severity,
        aliases,
    }
}

fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_CHARS
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn clean_summary(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_SUMMARY_CHARS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, version: &str, source: &str, local: bool) -> LockedDependency {
        LockedDependency {
            name: name.to_string(),
            version: version.to_string(),
            source: source.to_string(),
            direct: false,
            local,
            resolved: None,
            scope: None,
        }
    }

    fn npm_entry(name: &str, version: &str) -> LockedDependency {
        let mut item = entry(name, version, "package-lock.json", false);
        let leaf = name.rsplit('/').next().unwrap_or(name);
        item.resolved = Some(format!(
            "https://registry.npmjs.org/{name}/-/{leaf}-{version}.tgz"
        ));
        item
    }

    fn cargo_entry(name: &str, version: &str) -> LockedDependency {
        let mut item = entry(name, version, "Cargo.lock", false);
        item.resolved = Some("registry+https://github.com/rust-lang/crates.io-index".to_string());
        item
    }

    fn target(name: &str, version: &str, ecosystem: &str) -> AdvisoryTarget {
        AdvisoryTarget {
            name: name.to_string(),
            version: version.to_string(),
            ecosystem: ecosystem.to_string(),
            source: if ecosystem == "npm" {
                "package-lock.json".to_string()
            } else {
                "Cargo.lock".to_string()
            },
            direct: false,
            scope: None,
        }
    }

    #[test]
    fn prepares_no_queries_for_an_empty_inventory() {
        let prepared = prepare_queries(&[]);
        assert!(prepared.targets.is_empty());
        assert_eq!(prepared.skipped, 0);
        assert!(!prepared.truncated);
    }

    #[test]
    fn prepares_queries_only_for_confirmed_registry_packages() {
        let mut alias = entry("my-alias", "18.3.1", "package-lock.json", false);
        alias.resolved = Some("https://registry.npmjs.org/react/-/react-18.3.1.tgz".to_string());
        let mut git = entry("custom", "1.0.0", "Cargo.lock", false);
        git.resolved = Some("git+https://github.com/example/custom#abc123".to_string());
        let local = entry("demo", "0.1.0", "Cargo.lock", true);
        let mut missing = entry("unresolved", "1.0.0", "package-lock.json", false);
        missing.resolved = None;

        let prepared = prepare_queries(&[
            npm_entry("react", "18.3.1"),
            alias,
            cargo_entry("serde", "1.0.210"),
            git,
            local,
            missing,
        ]);

        assert_eq!(prepared.targets.len(), 2);
        assert_eq!(prepared.skipped, 4);
        assert!(!prepared.truncated);
        assert!(prepared
            .targets
            .iter()
            .any(|item| item.name == "react" && item.ecosystem == "npm"));
        assert!(prepared
            .targets
            .iter()
            .any(|item| item.name == "serde" && item.ecosystem == "crates.io"));

        let request = querybatch_request(&prepared.targets);
        let queries = request["queries"].as_array().expect("queries");
        assert_eq!(queries.len(), 2);
        assert!(queries.iter().any(|query| {
            query["package"]["name"] == "serde"
                && query["package"]["ecosystem"] == "crates.io"
                && query["version"] == "1.0.210"
        }));
    }

    #[test]
    fn prepares_queries_for_pnpm_and_yarn_entries() {
        let mut pnpm = entry("react", "18.3.1", "pnpm-lock.yaml", false);
        pnpm.direct = true;
        let mut berry = entry("vite", "5.4.0", "yarn.lock", false);
        berry.resolved = Some("vite@npm:5.4.0".to_string());
        let mut classic = npm_entry("react-dom", "18.3.1");
        classic.source = "yarn.lock".to_string();
        let mut yarn_git = entry("custom", "1.0.0", "yarn.lock", false);
        yarn_git.resolved = Some("custom@https://github.com/example/custom.git#abc".to_string());
        let mut berry_alias = entry("alias", "1.0.0", "yarn.lock", false);
        berry_alias.resolved = Some("alias@npm:real@1.0.0".to_string());
        let mut pnpm_git = entry("pnpm-git", "1.0.0", "pnpm-lock.yaml", false);
        pnpm_git.resolved = Some("git+https://github.com/example/pnpm-git.git#abc".to_string());

        let prepared = prepare_queries(&[pnpm, berry, classic, yarn_git, berry_alias, pnpm_git]);
        assert_eq!(prepared.targets.len(), 3);
        assert_eq!(prepared.skipped, 3);
        assert!(!prepared.truncated);
        let source_for = |name: &str| {
            prepared
                .targets
                .iter()
                .find(|item| item.name == name)
                .map(|item| (item.ecosystem.as_str(), item.source.as_str()))
        };
        assert_eq!(source_for("react"), Some(("npm", "pnpm-lock.yaml")));
        assert_eq!(source_for("vite"), Some(("npm", "yarn.lock")));
        assert_eq!(source_for("react-dom"), Some(("npm", "yarn.lock")));
        assert_eq!(source_for("custom"), None);
        assert_eq!(source_for("alias"), None);
        assert_eq!(source_for("pnpm-git"), None);
    }

    #[test]
    fn prepares_queries_for_pypi_and_packagist_entries() {
        let poetry = entry("django", "3.2.0", "poetry.lock", false);
        let mut pipfile = entry("flask", "3.0.2", "Pipfile.lock", false);
        pipfile.resolved = Some("https://pypi.org/simple".to_string());
        let mut composer = entry("monolog/monolog", "3.14.0", "composer.lock", false);
        composer.resolved = Some("https://packagist.org/downloads/".to_string());
        let mut custom_poetry = entry("custom", "1.0.0", "poetry.lock", false);
        custom_poetry.resolved = Some("https://internal.example/simple".to_string());
        let mut private_pipfile = entry("flask", "3.0.2", "Pipfile.lock", false);
        private_pipfile.resolved = Some("https://internal.example/simple".to_string());
        let unconfirmed_pipfile = entry("werkzeug", "3.0.0", "Pipfile.lock", false);
        let mut custom_composer = entry("custom/pkg", "1.0.0", "composer.lock", false);
        custom_composer.resolved = Some("https://packages.example.com/downloads/".to_string());

        let prepared = prepare_queries(&[
            poetry,
            pipfile,
            composer,
            custom_poetry,
            private_pipfile,
            unconfirmed_pipfile,
            custom_composer,
        ]);
        assert_eq!(prepared.targets.len(), 3);
        assert_eq!(prepared.skipped, 4);
        assert!(!prepared.truncated);
        assert!(prepared.targets.iter().any(|item| item.name == "django"
            && item.ecosystem == "PyPI"
            && item.source == "poetry.lock"));
        assert!(prepared
            .targets
            .iter()
            .any(|item| item.name == "flask" && item.ecosystem == "PyPI"));
        assert!(prepared
            .targets
            .iter()
            .any(|item| item.name == "monolog/monolog" && item.ecosystem == "Packagist"));

        let request = querybatch_request(&prepared.targets);
        let queries = request["queries"].as_array().expect("queries");
        assert!(queries.iter().any(|query| {
            query["package"]["name"] == "django"
                && query["package"]["ecosystem"] == "PyPI"
                && query["version"] == "3.2.0"
        }));
        assert!(queries.iter().any(|query| {
            query["package"]["name"] == "monolog/monolog"
                && query["package"]["ecosystem"] == "Packagist"
        }));
    }

    #[test]
    fn merges_duplicate_packages_and_preserves_direct_state() {
        let mut first = npm_entry("react", "18.3.1");
        first.direct = false;
        let mut second = npm_entry("react", "18.3.1");
        second.direct = true;
        second.scope = Some(DependencyKind::Development);

        let prepared = prepare_queries(&[first, second]);
        assert_eq!(prepared.targets.len(), 1);
        assert_eq!(prepared.skipped, 0);
        assert!(prepared.targets[0].direct);
        assert_eq!(prepared.targets[0].scope, Some(DependencyKind::Development));
    }

    #[test]
    fn caps_the_number_of_prepared_queries() {
        let entries: Vec<_> = (0..=MAX_QUERIES)
            .map(|index| cargo_entry(&format!("package-{index}"), "1.0.0"))
            .collect();
        let prepared = prepare_queries(&entries);
        assert_eq!(prepared.targets.len(), MAX_QUERIES);
        assert!(prepared.truncated);
        assert_eq!(prepared.skipped, 0);
    }

    #[test]
    fn parses_querybatch_results_in_request_order() {
        let targets = vec![
            target("react", "18.3.1", "npm"),
            target("serde", "1.0.210", "crates.io"),
        ];
        let response = json!({
            "results": [
                {
                    "vulns": [
                        {"id": "GHSA-aaaa-bbbb-cccc"},
                        {"id": "GHSA-aaaa-bbbb-cccc"},
                        {"id": "../unsafe"}
                    ]
                },
                {}
            ]
        });

        let parsed = parse_querybatch(&targets, &response).expect("parse batch");
        assert_eq!(parsed.packages.len(), 1);
        assert_eq!(parsed.packages[0].name, "react");
        assert_eq!(parsed.packages[0].ids, vec!["GHSA-aaaa-bbbb-cccc"]);
        assert!(!parsed.truncated);
    }

    #[test]
    fn rejects_unexpected_or_mismatched_batch_responses() {
        let targets = vec![
            target("react", "18.3.1", "npm"),
            target("serde", "1.0.210", "crates.io"),
        ];
        let missing = parse_querybatch(&targets, &json!({"unexpected": true}))
            .expect_err("missing results must be rejected");
        assert!(missing.contains("unexpected response"));

        let mismatch = parse_querybatch(&targets, &json!({"results": []}))
            .expect_err("mismatched result count must be rejected");
        assert!(mismatch.contains("0 results for 2 queries"));
    }

    #[test]
    fn marks_paginated_batch_results_as_truncated() {
        let targets = vec![target("react", "18.3.1", "npm")];
        let parsed = parse_querybatch(
            &targets,
            &json!({"results": [{"vulns": [], "next_page_token": "next"}]}),
        )
        .expect("parse batch");
        assert!(parsed.truncated);
    }

    #[test]
    fn parses_vulnerability_details_conservatively() {
        let detail = parse_vulnerability(
            "GHSA-vqj2-4v8m-8vrq",
            &json!({
                "id": "GHSA-vqj2-4v8m-8vrq",
                "summary": "Insecure   temporary\nfile",
                "aliases": [
                    "CVE-2022-0736",
                    "GHSA-vqj2-4v8m-8vrq",
                    "bad alias",
                    "CVE-2022-0736"
                ],
                "database_specific": {"severity": "HIGH"}
            }),
        );
        assert_eq!(detail.summary.as_deref(), Some("Insecure temporary file"));
        assert_eq!(detail.severity.as_deref(), Some("high"));
        assert_eq!(detail.aliases, vec!["CVE-2022-0736"]);
    }

    #[test]
    fn omits_unknown_severity_and_missing_summary() {
        let detail = parse_vulnerability(
            "RUSTSEC-2020-0071",
            &json!({"database_specific": {"severity": "unknown"}}),
        );
        assert!(detail.summary.is_none());
        assert!(detail.severity.is_none());
        assert!(detail.aliases.is_empty());
    }

    #[test]
    fn clips_summaries_and_aliases() {
        let detail = parse_vulnerability(
            "OSV-2020-1",
            &json!({
                "summary": "a".repeat(MAX_SUMMARY_CHARS + 50),
                "aliases": ["A-1", "A-2", "A-3", "A-4", "A-5", "A-6"]
            }),
        );
        assert_eq!(
            detail.summary.expect("summary").chars().count(),
            MAX_SUMMARY_CHARS
        );
        assert_eq!(detail.aliases.len(), MAX_ALIASES);
    }

    #[test]
    fn builds_vulnerability_urls_only_for_safe_ids() {
        assert_eq!(
            vulnerability_url("GHSA-vqj2-4v8m-8vrq").as_deref(),
            Some("https://api.osv.dev/v1/vulns/GHSA-vqj2-4v8m-8vrq")
        );
        assert!(vulnerability_url("../etc/passwd").is_none());
        assert!(vulnerability_url("GHSA ok").is_none());
        assert!(vulnerability_url("").is_none());
        assert!(vulnerability_url(&"a".repeat(MAX_ID_CHARS + 1)).is_none());
    }
}
