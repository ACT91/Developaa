//! Explicit npm, crates.io, PyPI, and Packagist latest-version query
//! preparation and parsing.
//!
//! This module performs no network access. The desktop shell sends fixed
//! registry requests only after the developer confirms the action.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::inventory::DependencyKind;
use crate::lockfile::LockedDependency;
use crate::registry::{
    pypi_normalize, registry_ecosystem, valid_composer_name, valid_composer_version,
    valid_npm_name, valid_pypi_name, valid_python_version,
};

pub const NPM_REGISTRY_ENDPOINT: &str = "https://registry.npmjs.org/";
pub const CRATES_IO_ENDPOINT: &str = "https://crates.io/api/v1/crates/";
pub const PYPI_ENDPOINT: &str = "https://pypi.org/pypi/";
pub const PACKAGIST_ENDPOINT: &str = "https://repo.packagist.org/p2/";

const MAX_QUERIES: usize = 100;
const MAX_VERSION_CHARS: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OutdatedTarget {
    pub name: String,
    pub version: String,
    pub ecosystem: String,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<DependencyKind>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum VersionStatus {
    Current,
    UpdateAvailable,
    AheadOfLatest,
    Incomparable,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum OutdatedFailureKind {
    LookupFailed,
    BudgetExceeded,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OutdatedFailure {
    pub name: String,
    pub version: String,
    pub ecosystem: String,
    pub source: String,
    pub kind: OutdatedFailureKind,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OutdatedPackage {
    pub name: String,
    pub version: String,
    pub latest_version: String,
    pub ecosystem: String,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<DependencyKind>,
    pub status: VersionStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OutdatedReport {
    pub checked_at: String,
    pub checked_packages: usize,
    pub skipped_packages: usize,
    pub truncated: bool,
    pub packages: Vec<OutdatedPackage>,
    pub failures: Vec<OutdatedFailure>,
}

#[derive(Debug, Default)]
pub struct PreparedQueries {
    pub targets: Vec<OutdatedTarget>,
    pub skipped: usize,
    pub truncated: bool,
}

/// Prepare one latest-version query per direct, registry-identified package
/// version.
///
/// Transitive entries are not included. Direct entries without a confirmed
/// registry identity or with an unsafe package name are counted as skipped.
/// Duplicate direct entries of the same package version are merged.
pub fn prepare_queries(locked: &[LockedDependency]) -> PreparedQueries {
    let mut prepared = PreparedQueries::default();
    let mut seen = BTreeSet::new();

    for entry in locked.iter().filter(|entry| entry.direct) {
        let Some(ecosystem) = registry_ecosystem(entry) else {
            prepared.skipped += 1;
            continue;
        };
        if !valid_package_name(ecosystem, &entry.name) {
            prepared.skipped += 1;
            continue;
        }
        let key = (
            ecosystem.to_string(),
            entry.name.to_ascii_lowercase(),
            entry.version.clone(),
        );
        if !seen.insert(key) {
            continue;
        }
        if prepared.targets.len() >= MAX_QUERIES {
            prepared.truncated = true;
            continue;
        }
        prepared.targets.push(OutdatedTarget {
            name: entry.name.clone(),
            version: entry.version.clone(),
            ecosystem: ecosystem.to_string(),
            source: entry.source.clone(),
            scope: entry.scope,
        });
    }

    prepared
}

/// Build the fixed registry URL for one prepared target.
///
/// Only npm, crates.io, PyPI, and Packagist are supported. Package names are
/// validated before they are placed in the URL path, scoped npm names encode
/// the separating slash, and PyPI names use PEP 503 normalization.
pub fn latest_url(target: &OutdatedTarget) -> Option<String> {
    match target.ecosystem.as_str() {
        "npm" => npm_latest_url(&target.name),
        "crates.io" => crates_latest_url(&target.name),
        "PyPI" => pypi_latest_url(&target.name),
        "Packagist" => packagist_latest_url(&target.name),
        _ => None,
    }
}

fn npm_latest_url(name: &str) -> Option<String> {
    if !valid_npm_name(name) {
        return None;
    }
    let encoded = if name.starts_with('@') {
        name.replacen('/', "%2F", 1)
    } else {
        name.to_string()
    };
    Some(format!("{NPM_REGISTRY_ENDPOINT}{encoded}/latest"))
}

fn crates_latest_url(name: &str) -> Option<String> {
    if !valid_crate_name(name) {
        return None;
    }
    Some(format!("{CRATES_IO_ENDPOINT}{name}"))
}

fn pypi_latest_url(name: &str) -> Option<String> {
    if !valid_pypi_name(name) {
        return None;
    }
    let normalized = pypi_normalize(name);
    valid_pypi_name(&normalized).then(|| format!("{PYPI_ENDPOINT}{normalized}/json"))
}

fn packagist_latest_url(name: &str) -> Option<String> {
    if !valid_composer_name(name) {
        return None;
    }
    Some(format!("{PACKAGIST_ENDPOINT}{name}.json"))
}

/// Extract the current latest version from a registry response.
///
/// npm uses the `latest` dist-tag response's `version`. crates.io prefers
/// `max_stable_version` and falls back to `newest_version` and `max_version`
/// when no stable release is reported. PyPI uses `info.version`. Packagist
/// selects the highest stable version reported in its `packages` map, falling
/// back to the highest pre-release when no stable version is available.
pub fn parse_latest(target: &OutdatedTarget, response: &Value) -> Result<String, String> {
    let latest = match target.ecosystem.as_str() {
        "npm" => response
            .get("version")
            .and_then(Value::as_str)
            .filter(|version| valid_version(version))
            .map(str::to_string),
        "crates.io" => response
            .get("crate")
            .and_then(|krate| {
                ["max_stable_version", "newest_version", "max_version"]
                    .into_iter()
                    .find_map(|field| krate.get(field).and_then(Value::as_str))
            })
            .filter(|version| valid_version(version))
            .map(str::to_string),
        "PyPI" => response
            .get("info")
            .and_then(|info| info.get("version"))
            .and_then(Value::as_str)
            .filter(|version| version.len() <= MAX_VERSION_CHARS && valid_python_version(version))
            .map(str::to_string),
        "Packagist" => parse_packagist_latest(target, response),
        _ => None,
    };
    latest.ok_or_else(|| "The registry returned an unexpected latest-version response.".to_string())
}

fn parse_packagist_latest(target: &OutdatedTarget, response: &Value) -> Option<String> {
    let entries = response
        .get("packages")?
        .as_object()?
        .get(&target.name)?
        .as_array()?;
    let mut stable: Option<(ComposerVersion, String)> = None;
    let mut prerelease: Option<(ComposerVersion, String)> = None;
    for entry in entries {
        let Some(version) = entry.get("version").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if version.len() > MAX_VERSION_CHARS || !valid_composer_version(version) {
            continue;
        }
        let normalized = entry
            .get("version_normalized")
            .and_then(Value::as_str)
            .map(str::trim);
        let Some(parsed) = normalized
            .and_then(parse_composer_version)
            .or_else(|| parse_composer_version(version))
        else {
            continue;
        };
        let slot = if matches!(
            parsed.stability,
            ComposerStability::Stable | ComposerStability::Patch(_)
        ) {
            &mut stable
        } else {
            &mut prerelease
        };
        let replace = match slot {
            Some((current, _)) => compare_composer_parsed(&parsed, current) == Ordering::Greater,
            None => true,
        };
        if replace {
            *slot = Some((parsed, version.to_string()));
        }
    }
    stable.or(prerelease).map(|(_, version)| version)
}

/// Combine a prepared target with a parsed latest version.
pub fn build_package(target: &OutdatedTarget, latest_version: String) -> OutdatedPackage {
    let status = version_status_for(&target.ecosystem, &target.version, &latest_version);
    OutdatedPackage {
        name: target.name.clone(),
        version: target.version.clone(),
        latest_version,
        ecosystem: target.ecosystem.clone(),
        source: target.source.clone(),
        scope: target.scope,
        status,
    }
}

/// Build a failure identity for a lookup that did not return a latest version.
pub fn lookup_failure(target: &OutdatedTarget) -> OutdatedFailure {
    failure(target, OutdatedFailureKind::LookupFailed)
}

/// Build a failure identity for a target left unfinished by the batch budget.
pub fn budget_failure(target: &OutdatedTarget) -> OutdatedFailure {
    failure(target, OutdatedFailureKind::BudgetExceeded)
}

fn failure(target: &OutdatedTarget, kind: OutdatedFailureKind) -> OutdatedFailure {
    OutdatedFailure {
        name: target.name.clone(),
        version: target.version.clone(),
        ecosystem: target.ecosystem.clone(),
        source: target.source.clone(),
        kind,
    }
}

/// Order failures deterministically by reason, package name, and version.
pub fn sort_failures(failures: &mut [OutdatedFailure]) {
    failures.sort_by(|left, right| {
        failure_rank(left.kind)
            .cmp(&failure_rank(right.kind))
            .then_with(|| {
                left.name
                    .to_ascii_lowercase()
                    .cmp(&right.name.to_ascii_lowercase())
            })
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.version.cmp(&right.version))
            .then_with(|| left.ecosystem.cmp(&right.ecosystem))
            .then_with(|| left.source.cmp(&right.source))
    });
}

fn failure_rank(kind: OutdatedFailureKind) -> u8 {
    match kind {
        OutdatedFailureKind::LookupFailed => 0,
        OutdatedFailureKind::BudgetExceeded => 1,
    }
}

/// Order packages for display: updates first, then ahead-of-latest and
/// incomparable results, then current packages. Ties sort by package name.
pub fn sort_packages(packages: &mut [OutdatedPackage]) {
    packages.sort_by(|left, right| {
        status_rank(left.status)
            .cmp(&status_rank(right.status))
            .then_with(|| {
                left.name
                    .to_ascii_lowercase()
                    .cmp(&right.name.to_ascii_lowercase())
            })
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.version.cmp(&right.version))
            .then_with(|| left.ecosystem.cmp(&right.ecosystem))
            .then_with(|| left.source.cmp(&right.source))
    });
}

fn status_rank(status: VersionStatus) -> u8 {
    match status {
        VersionStatus::UpdateAvailable => 0,
        VersionStatus::AheadOfLatest => 1,
        VersionStatus::Incomparable => 2,
        VersionStatus::Current => 3,
    }
}

fn version_status_for(ecosystem: &str, resolved: &str, latest: &str) -> VersionStatus {
    if resolved == latest {
        return VersionStatus::Current;
    }
    let order = match ecosystem {
        "PyPI" => compare_python_versions(resolved, latest),
        "Packagist" => compare_composer_versions(resolved, latest),
        _ => compare_versions(resolved, latest),
    };
    match order {
        Some(Ordering::Equal) => VersionStatus::Current,
        Some(Ordering::Less) => VersionStatus::UpdateAvailable,
        Some(Ordering::Greater) => VersionStatus::AheadOfLatest,
        None => VersionStatus::Incomparable,
    }
}

/// Compare two semantic versions conservatively.
///
/// Returns `None` when either value is not a strict three-part semantic
/// version with optional prerelease and build metadata.
fn compare_versions(left: &str, right: &str) -> Option<Ordering> {
    let left = parse_version(left)?;
    let right = parse_version(right)?;
    let core = left.core.cmp(&right.core);
    if core != Ordering::Equal {
        return Some(core);
    }
    match (left.prerelease.is_empty(), right.prerelease.is_empty()) {
        (true, true) => Some(Ordering::Equal),
        (true, false) => Some(Ordering::Greater),
        (false, true) => Some(Ordering::Less),
        (false, false) => Some(compare_prerelease(&left.prerelease, &right.prerelease)),
    }
}

struct ParsedVersion<'a> {
    core: [u64; 3],
    prerelease: Vec<&'a str>,
}

fn parse_version(value: &str) -> Option<ParsedVersion<'_>> {
    if value.is_empty()
        || value.len() > MAX_VERSION_CHARS
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+'))
    {
        return None;
    }
    let (without_build, build) = match value.split_once('+') {
        Some((head, build)) => (head, Some(build)),
        None => (value, None),
    };
    if let Some(build) = build {
        if build.is_empty()
            || build.split('.').any(|part| {
                part.is_empty()
                    || !part
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            })
        {
            return None;
        }
    }
    let (core, prerelease) = match without_build.split_once('-') {
        Some((core, prerelease)) => (core, Some(prerelease)),
        None => (without_build, None),
    };
    let parts: Vec<_> = core.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let mut numbers = [0u64; 3];
    for (index, part) in parts.into_iter().enumerate() {
        if part.is_empty()
            || !part.bytes().all(|byte| byte.is_ascii_digit())
            || (part.len() > 1 && part.starts_with('0'))
        {
            return None;
        }
        numbers[index] = part.parse().ok()?;
    }
    let mut prerelease_ids = Vec::new();
    if let Some(prerelease) = prerelease {
        if prerelease.is_empty() {
            return None;
        }
        for identifier in prerelease.split('.') {
            if identifier.is_empty()
                || !identifier
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            {
                return None;
            }
            if identifier.bytes().all(|byte| byte.is_ascii_digit())
                && identifier.len() > 1
                && identifier.starts_with('0')
            {
                return None;
            }
            prerelease_ids.push(identifier);
        }
    }
    Some(ParsedVersion {
        core: numbers,
        prerelease: prerelease_ids,
    })
}

fn compare_prerelease(left: &[&str], right: &[&str]) -> Ordering {
    for (left_id, right_id) in left.iter().zip(right) {
        let left_numeric = left_id.bytes().all(|byte| byte.is_ascii_digit());
        let right_numeric = right_id.bytes().all(|byte| byte.is_ascii_digit());
        let order = match (left_numeric, right_numeric) {
            (true, true) => left_id.len().cmp(&right_id.len()),
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => left_id.cmp(right_id),
        };
        if order != Ordering::Equal {
            return order;
        }
        if left_numeric && right_numeric {
            let text_order = left_id.cmp(right_id);
            if text_order != Ordering::Equal {
                return text_order;
            }
        }
    }
    left.len().cmp(&right.len())
}

fn valid_version(value: &str) -> bool {
    parse_version(value).is_some()
}

/// Compare two PEP 440-style release versions when they contain only an
/// optional epoch and numeric release segments. Pre-, post-, dev-, and local
/// versions are reported as incomparable unless the version strings are equal.
fn compare_python_versions(left: &str, right: &str) -> Option<Ordering> {
    let left = parse_python_version(left)?;
    let right = parse_python_version(right)?;
    let epoch = left.epoch.cmp(&right.epoch);
    if epoch != Ordering::Equal {
        return Some(epoch);
    }
    let length = left.release.len().max(right.release.len());
    for index in 0..length {
        let left_part = left.release.get(index).copied().unwrap_or(0);
        let right_part = right.release.get(index).copied().unwrap_or(0);
        let order = left_part.cmp(&right_part);
        if order != Ordering::Equal {
            return Some(order);
        }
    }
    Some(Ordering::Equal)
}

struct PythonVersion {
    epoch: u64,
    release: Vec<u64>,
}

fn parse_python_version(value: &str) -> Option<PythonVersion> {
    if value.is_empty() || value.len() > MAX_VERSION_CHARS {
        return None;
    }
    let (epoch, release) = match value.split_once('!') {
        Some((epoch, release)) => {
            if epoch.is_empty() || !epoch.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            (epoch.parse().ok()?, release)
        }
        None => (0, value),
    };
    if release.is_empty() {
        return None;
    }
    let mut numbers = Vec::new();
    for part in release.split('.') {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) || numbers.len() >= 8
        {
            return None;
        }
        numbers.push(part.parse().ok()?);
    }
    Some(PythonVersion {
        epoch,
        release: numbers,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ComposerStability {
    Dev(u64),
    Alpha(u64),
    Beta(u64),
    Rc(u64),
    Stable,
    Patch(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ComposerVersion {
    core: [u64; 4],
    stability: ComposerStability,
}

fn compare_composer_versions(left: &str, right: &str) -> Option<Ordering> {
    let left = parse_composer_version(left)?;
    let right = parse_composer_version(right)?;
    Some(compare_composer_parsed(&left, &right))
}

fn compare_composer_parsed(left: &ComposerVersion, right: &ComposerVersion) -> Ordering {
    left.core
        .cmp(&right.core)
        .then_with(|| left.stability.cmp(&right.stability))
}

/// Parse a conservative Composer version subset: one to four numeric release
/// segments with an optional leading `v` and an optional stability suffix.
/// Branch versions such as `dev-main` and other non-numeric versions return
/// `None` so they are reported as incomparable.
fn parse_composer_version(value: &str) -> Option<ComposerVersion> {
    if value.is_empty() || value.len() > MAX_VERSION_CHARS {
        return None;
    }
    let value = value
        .strip_prefix('v')
        .or_else(|| value.strip_prefix('V'))
        .unwrap_or(value);
    let without_build = value.split_once('+').map_or(value, |(head, _)| head);
    let (core, qualifier) = match without_build.split_once('-') {
        Some((core, qualifier)) => (core, Some(qualifier)),
        None => (without_build, None),
    };
    let parts: Vec<_> = core.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let mut numbers = [0u64; 4];
    for (index, part) in parts.into_iter().enumerate() {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        numbers[index] = part.parse().ok()?;
    }
    let stability = match qualifier {
        None => ComposerStability::Stable,
        Some("") => return None,
        Some(qualifier) => parse_composer_stability(qualifier)?,
    };
    Some(ComposerVersion {
        core: numbers,
        stability,
    })
}

fn parse_composer_stability(qualifier: &str) -> Option<ComposerStability> {
    let lower = qualifier.to_ascii_lowercase();
    let suffixes = [
        ("dev", 0u8),
        ("alpha", 1),
        ("beta", 2),
        ("rc", 3),
        ("patch", 5),
        ("pl", 5),
        ("p", 5),
        ("a", 1),
        ("b", 2),
    ];
    for (prefix, kind) in suffixes {
        let Some(rest) = lower.strip_prefix(prefix) else {
            continue;
        };
        let rest = rest.trim_start_matches(['.', '-', '_']);
        if !rest.is_empty() && !rest.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let number: u64 = if rest.is_empty() {
            0
        } else {
            rest.parse().ok()?
        };
        return Some(match kind {
            0 => ComposerStability::Dev(number),
            1 => ComposerStability::Alpha(number),
            2 => ComposerStability::Beta(number),
            3 => ComposerStability::Rc(number),
            _ => ComposerStability::Patch(number),
        });
    }
    None
}

fn valid_package_name(ecosystem: &str, name: &str) -> bool {
    match ecosystem {
        "npm" => valid_npm_name(name),
        "crates.io" => valid_crate_name(name),
        "PyPI" => valid_pypi_name(name),
        "Packagist" => valid_composer_name(name),
        _ => false,
    }
}

fn valid_crate_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_VERSION_CHARS
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        && name.bytes().any(|byte| byte.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(name: &str, version: &str, source: &str, local: bool) -> LockedDependency {
        LockedDependency {
            name: name.to_string(),
            version: version.to_string(),
            source: source.to_string(),
            direct: true,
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

    fn target(name: &str, version: &str, ecosystem: &str) -> OutdatedTarget {
        OutdatedTarget {
            name: name.to_string(),
            version: version.to_string(),
            ecosystem: ecosystem.to_string(),
            source: match ecosystem {
                "npm" => "package-lock.json",
                "crates.io" => "Cargo.lock",
                "PyPI" => "poetry.lock",
                "Packagist" => "composer.lock",
                _ => "unknown",
            }
            .to_string(),
            scope: None,
        }
    }

    #[test]
    fn prepares_only_direct_registry_packages() {
        let mut transitive = npm_entry("transitive", "1.0.0");
        transitive.direct = false;
        let mut git = entry("custom", "1.0.0", "Cargo.lock", false);
        git.resolved = Some("git+https://github.com/example/custom#abc123".to_string());
        let local = entry("demo", "0.1.0", "Cargo.lock", true);
        let mut missing = entry("unresolved", "1.0.0", "package-lock.json", false);
        missing.resolved = None;
        let mut unsafe_name = npm_entry("safe", "1.0.0");
        unsafe_name.name = "../escape".to_string();

        let prepared = prepare_queries(&[
            npm_entry("react", "18.3.1"),
            npm_entry("react", "18.3.1"),
            cargo_entry("serde", "1.0.210"),
            transitive,
            git,
            local,
            missing,
            unsafe_name,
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
    }

    #[test]
    fn prepares_pnpm_and_yarn_registry_targets() {
        let pnpm = entry("react", "18.3.1", "pnpm-lock.yaml", false);
        let mut berry = entry("vite", "5.4.0", "yarn.lock", false);
        berry.resolved = Some("vite@npm:5.4.0".to_string());
        let mut classic = entry("react-dom", "18.3.1", "yarn.lock", false);
        classic.resolved =
            Some("https://registry.yarnpkg.com/react-dom/-/react-dom-18.3.1.tgz#abc".to_string());
        let mut yarn_git = entry("custom", "1.0.0", "yarn.lock", false);
        yarn_git.resolved = Some("custom@https://github.com/example/custom.git#abc".to_string());
        let mut patched = entry("left-pad", "1.3.0", "yarn.lock", false);
        patched.resolved = Some("left-pad@patch:left-pad@npm%3A1.3.0#optional".to_string());

        let prepared = prepare_queries(&[pnpm, berry, classic, yarn_git, patched]);
        assert_eq!(prepared.targets.len(), 3);
        assert_eq!(prepared.skipped, 2);
        assert!(prepared.targets.iter().any(|item| item.name == "react"
            && item.ecosystem == "npm"
            && item.source == "pnpm-lock.yaml"));
        assert!(prepared
            .targets
            .iter()
            .any(|item| item.name == "vite" && item.source == "yarn.lock"));
        assert!(prepared
            .targets
            .iter()
            .any(|item| item.name == "react-dom" && item.source == "yarn.lock"));
    }

    #[test]
    fn caps_the_number_of_prepared_queries() {
        let entries: Vec<_> = (0..=MAX_QUERIES)
            .map(|index| cargo_entry(&format!("package{index}"), "1.0.0"))
            .collect();
        let prepared = prepare_queries(&entries);
        assert_eq!(prepared.targets.len(), MAX_QUERIES);
        assert!(prepared.truncated);
        assert_eq!(prepared.skipped, 0);
    }

    #[test]
    fn builds_fixed_registry_urls_for_valid_names() {
        assert_eq!(
            latest_url(&target("react", "18.3.1", "npm")).as_deref(),
            Some("https://registry.npmjs.org/react/latest")
        );
        assert_eq!(
            latest_url(&target("@types/node", "20.11.30", "npm")).as_deref(),
            Some("https://registry.npmjs.org/@types%2Fnode/latest")
        );
        assert_eq!(
            latest_url(&target("serde", "1.0.210", "crates.io")).as_deref(),
            Some("https://crates.io/api/v1/crates/serde")
        );
        assert_eq!(
            latest_url(&target("Flask-SQLAlchemy", "3.1.1", "PyPI")).as_deref(),
            Some("https://pypi.org/pypi/flask-sqlalchemy/json")
        );
        assert_eq!(
            latest_url(&target("monolog/monolog", "3.14.0", "Packagist")).as_deref(),
            Some("https://repo.packagist.org/p2/monolog/monolog.json")
        );
    }

    #[test]
    fn rejects_unsafe_names_and_unknown_ecosystems() {
        for name in [
            "../escape",
            "@scope/name/extra",
            "@scope",
            "a b",
            ".hidden",
            "_private",
            "name?query",
            "",
        ] {
            assert!(
                latest_url(&target(name, "1.0.0", "npm")).is_none(),
                "npm name should be rejected: {name}"
            );
        }
        for name in ["../escape", "crate/name", "crate.name", "", "-"] {
            assert!(
                latest_url(&target(name, "1.0.0", "crates.io")).is_none(),
                "crate name should be rejected: {name}"
            );
        }
        for name in ["../escape", "bad/name", "-bad", "", "name?query"] {
            assert!(
                latest_url(&target(name, "1.0.0", "PyPI")).is_none(),
                "PyPI name should be rejected: {name}"
            );
        }
        for name in [
            "../escape",
            "Monolog/Monolog",
            "monolog",
            "monolog/monolog/extra",
            "",
        ] {
            assert!(
                latest_url(&target(name, "1.0.0", "Packagist")).is_none(),
                "Packagist name should be rejected: {name}"
            );
        }
        assert!(latest_url(&target("serde", "1.0.0", "pypi")).is_none());
        assert!(latest_url(&target("serde", "1.0.0", "packagist")).is_none());
    }

    #[test]
    fn parses_npm_latest_responses() {
        let target = target("react", "18.3.1", "npm");
        let version = parse_latest(&target, &json!({"version": "18.3.1"})).expect("npm latest");
        assert_eq!(version, "18.3.1");
        assert!(parse_latest(&target, &json!({})).is_err());
        assert!(parse_latest(&target, &json!({"version": "../1.2.3"})).is_err());
        assert!(parse_latest(&target, &json!({"version": "not-a-version"})).is_err());
    }

    #[test]
    fn parses_crates_latest_responses() {
        let target = target("serde", "1.0.210", "crates.io");
        let version = parse_latest(
            &target,
            &json!({"crate": {
                "max_stable_version": "1.0.219",
                "newest_version": "1.0.220-rc.1"
            }}),
        )
        .expect("stable version");
        assert_eq!(version, "1.0.219");

        let fallback = parse_latest(
            &target,
            &json!({"crate": {"max_stable_version": null, "newest_version": "1.0.220-rc.1"}}),
        )
        .expect("newest fallback");
        assert_eq!(fallback, "1.0.220-rc.1");

        let max_fallback = parse_latest(&target, &json!({"crate": {"max_version": "1.0.219"}}))
            .expect("max fallback");
        assert_eq!(max_fallback, "1.0.219");

        assert!(parse_latest(&target, &json!({"crate": {}})).is_err());
        assert!(parse_latest(&target, &json!({"version": "1.0.0"})).is_err());
    }

    #[test]
    fn parses_pypi_and_packagist_latest_responses() {
        let pypi = target("requests", "2.31.0", "PyPI");
        let version =
            parse_latest(&pypi, &json!({"info": {"version": "2.32.3"}})).expect("pypi latest");
        assert_eq!(version, "2.32.3");
        assert!(parse_latest(&pypi, &json!({"info": {}})).is_err());
        assert!(parse_latest(&pypi, &json!({"info": {"version": "../1.0"}})).is_err());

        let composer = target("monolog/monolog", "3.14.0", "Packagist");
        let composer_response = json!({"packages": {
            "monolog/monolog": [
                {"version": "v3.14.0", "version_normalized": "3.14.0.0"},
                {"version": "v3.15.0-RC1", "version_normalized": "3.15.0.0-RC1"},
                {"version": "v3.14.2", "version_normalized": "3.14.2.0"}
            ]
        }});
        let version = parse_latest(&composer, &composer_response).expect("packagist latest");
        assert_eq!(version, "v3.14.2");

        let prerelease_only = json!({"packages": {
            "monolog/monolog": [
                {"version": "v3.15.0-RC1", "version_normalized": "3.15.0.0-RC1"}
            ]
        }});
        assert_eq!(
            parse_latest(&composer, &prerelease_only).expect("prerelease fallback"),
            "v3.15.0-RC1"
        );
        assert!(parse_latest(&composer, &json!({"packages": {}})).is_err());
        let wrong_package = json!({"packages": {"other/pkg": [{"version": "1.0.0"}]}});
        assert!(parse_latest(&composer, &wrong_package).is_err());
    }

    #[test]
    fn prepares_pypi_and_packagist_targets() {
        let mut poetry = entry("requests", "2.31.0", "poetry.lock", false);
        poetry.direct = true;
        let mut pipfile = entry("flask", "3.0.2", "Pipfile.lock", false);
        pipfile.direct = true;
        pipfile.resolved = Some("https://pypi.org/simple".to_string());
        let mut custom_poetry = entry("private", "1.0.0", "poetry.lock", false);
        custom_poetry.direct = true;
        custom_poetry.resolved = Some("https://internal.example/simple".to_string());
        let mut composer = entry("monolog/monolog", "3.14.0", "composer.lock", false);
        composer.direct = true;
        composer.resolved = Some("https://packagist.org/downloads/".to_string());
        let mut custom_composer = entry("custom/pkg", "1.0.0", "composer.lock", false);
        custom_composer.direct = true;
        custom_composer.resolved = Some("https://packages.example.com/downloads/".to_string());

        let prepared =
            prepare_queries(&[poetry, pipfile, custom_poetry, composer, custom_composer]);
        assert_eq!(prepared.targets.len(), 3);
        assert_eq!(prepared.skipped, 2);
        assert!(prepared
            .targets
            .iter()
            .any(|item| item.name == "requests" && item.ecosystem == "PyPI"));
        assert!(prepared
            .targets
            .iter()
            .any(|item| item.name == "flask" && item.ecosystem == "PyPI"));
        assert!(prepared
            .targets
            .iter()
            .any(|item| item.name == "monolog/monolog" && item.ecosystem == "Packagist"));
    }

    #[test]
    fn compares_pypi_and_composer_versions_conservatively() {
        assert_eq!(
            version_status_for("PyPI", "2.0", "2.0.0"),
            VersionStatus::Current
        );
        assert_eq!(
            version_status_for("PyPI", "1.10.0", "1.2.0"),
            VersionStatus::AheadOfLatest
        );
        assert_eq!(
            version_status_for("PyPI", "1.0", "1.1"),
            VersionStatus::UpdateAvailable
        );
        assert_eq!(
            version_status_for("PyPI", "1.0rc1", "1.0"),
            VersionStatus::Incomparable
        );
        assert_eq!(
            version_status_for("PyPI", "1.0rc1", "1.0rc1"),
            VersionStatus::Current
        );

        assert_eq!(
            version_status_for("Packagist", "v3.14.0", "3.14.2"),
            VersionStatus::UpdateAvailable
        );
        assert_eq!(
            version_status_for("Packagist", "2.0", "2.0.0"),
            VersionStatus::Current
        );
        assert_eq!(
            version_status_for("Packagist", "1.0.0-beta1", "1.0.0"),
            VersionStatus::UpdateAvailable
        );
        assert_eq!(
            version_status_for("Packagist", "dev-main", "1.0.0"),
            VersionStatus::Incomparable
        );
    }

    #[test]
    fn compares_semantic_versions_conservatively() {
        let status = |resolved: &str, latest: &str| version_status_for("npm", resolved, latest);
        assert_eq!(status("18.3.1", "18.3.1"), VersionStatus::Current);
        assert_eq!(status("18.3.1", "18.3.2"), VersionStatus::UpdateAvailable);
        assert_eq!(status("1.10.0", "1.2.0"), VersionStatus::AheadOfLatest);
        assert_eq!(
            status("1.0.0-rc.1", "1.0.0"),
            VersionStatus::UpdateAvailable
        );
        assert_eq!(status("1.0.0", "1.0.0-rc.1"), VersionStatus::AheadOfLatest);
        assert_eq!(
            status("1.0.0-alpha.2", "1.0.0-alpha.10"),
            VersionStatus::UpdateAvailable
        );
        assert_eq!(
            status("1.0.0-alpha", "1.0.0-alpha.1"),
            VersionStatus::UpdateAvailable
        );
        assert_eq!(
            status("1.0.0+build.1", "1.0.0+build.2"),
            VersionStatus::Current
        );
    }

    #[test]
    fn marks_non_semantic_versions_as_incomparable() {
        let status = |resolved: &str, latest: &str| version_status_for("npm", resolved, latest);
        assert_eq!(status("1.0", "1.0.0"), VersionStatus::Incomparable);
        assert_eq!(status("01.0.0", "1.0.0"), VersionStatus::Incomparable);
        assert_eq!(status("1.0.0", "latest"), VersionStatus::Incomparable);
    }

    #[test]
    fn builds_report_packages_with_comparison_status() {
        let mut target = target("react", "18.3.1", "npm");
        target.scope = Some(DependencyKind::Development);
        let package = build_package(&target, "19.0.0".to_string());
        assert_eq!(package.name, "react");
        assert_eq!(package.version, "18.3.1");
        assert_eq!(package.latest_version, "19.0.0");
        assert_eq!(package.ecosystem, "npm");
        assert_eq!(package.source, "package-lock.json");
        assert_eq!(package.scope, Some(DependencyKind::Development));
        assert_eq!(package.status, VersionStatus::UpdateAvailable);
    }

    #[test]
    fn builds_failure_identities_with_reasons() {
        let target = target("react", "18.3.1", "npm");
        let lookup = lookup_failure(&target);
        assert_eq!(lookup.name, "react");
        assert_eq!(lookup.version, "18.3.1");
        assert_eq!(lookup.ecosystem, "npm");
        assert_eq!(lookup.source, "package-lock.json");
        assert_eq!(lookup.kind, OutdatedFailureKind::LookupFailed);
        let budget = budget_failure(&target);
        assert_eq!(budget.kind, OutdatedFailureKind::BudgetExceeded);
    }

    #[test]
    fn sorts_failures_by_reason_then_name() {
        let mut failures = vec![
            budget_failure(&target("zeta", "1.0.0", "npm")),
            lookup_failure(&target("beta", "1.0.0", "npm")),
            budget_failure(&target("alpha", "1.0.0", "npm")),
            lookup_failure(&target("alpha", "2.0.0", "npm")),
            lookup_failure(&target("alpha", "2.0.0", "crates.io")),
        ];

        sort_failures(&mut failures);

        let order: Vec<_> = failures
            .iter()
            .map(|item| {
                (
                    item.name.as_str(),
                    item.version.as_str(),
                    item.ecosystem.as_str(),
                    item.kind,
                )
            })
            .collect();
        assert_eq!(
            order,
            vec![
                (
                    "alpha",
                    "2.0.0",
                    "crates.io",
                    OutdatedFailureKind::LookupFailed
                ),
                ("alpha", "2.0.0", "npm", OutdatedFailureKind::LookupFailed),
                ("beta", "1.0.0", "npm", OutdatedFailureKind::LookupFailed),
                ("alpha", "1.0.0", "npm", OutdatedFailureKind::BudgetExceeded),
                ("zeta", "1.0.0", "npm", OutdatedFailureKind::BudgetExceeded),
            ]
        );
    }

    #[test]
    fn sorts_updates_first_and_names_deterministically() {
        let mut packages = vec![
            build_package(&target("current-beta", "2.0.0", "npm"), "2.0.0".into()),
            build_package(&target("ahead", "2.0.0", "npm"), "1.0.0".into()),
            build_package(&target("zebra", "1.0.0", "npm"), "2.0.0".into()),
            build_package(&target("weird", "1.0", "npm"), "2.0.0".into()),
            build_package(&target("alpha", "1.0.0", "npm"), "2.0.0".into()),
            build_package(&target("current-alpha", "1.0.0", "npm"), "1.0.0".into()),
        ];

        sort_packages(&mut packages);

        let order: Vec<_> = packages.iter().map(|pkg| pkg.name.as_str()).collect();
        assert_eq!(
            order,
            vec![
                "alpha",
                "zebra",
                "ahead",
                "weird",
                "current-alpha",
                "current-beta"
            ]
        );
    }
}
