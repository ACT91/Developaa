//! Root-level lockfile parsing for resolved dependency versions.
//!
//! Lockfiles are read as metadata only. Developaa does not read dependency
//! directories, contact registries, verify checksums, or claim that a locked
//! package is installed on disk.
//!
//! Supported formats are `package-lock.json` (v1 and v2/v3), `pnpm-lock.yaml`
//! (packages section), `yarn.lock` (Classic and Berry), `Cargo.lock`,
//! `poetry.lock`, `Pipfile.lock`, and `composer.lock`.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::inventory::DependencyKind;
use crate::registry::{
    pypi_normalize, valid_composer_name, valid_npm_name, valid_pypi_name, valid_python_version,
};

const MAX_LOCKFILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_LOCKED_DEPENDENCIES: usize = 10_000;
const MAX_NESTING: usize = 8;
const MAX_NAME_CHARS: usize = 200;
const MAX_VERSION_CHARS: usize = 100;
const MAX_SOURCE_CHARS: usize = 500;

/// Direct dependency names declared by supported manifests, keyed by
/// ecosystem, used to mark matching lockfile entries as direct.
#[derive(Debug, Default, Clone)]
pub struct DirectDependencies {
    pub npm: BTreeSet<String>,
    pub cargo: BTreeSet<String>,
    /// PEP 503-normalized Python project names.
    pub python: BTreeSet<String>,
    /// Lowercase Composer `vendor/package` names.
    pub composer: BTreeSet<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LockedDependency {
    pub name: String,
    pub version: String,
    /// Lockfile that supplied the version.
    pub source: String,
    pub direct: bool,
    /// True for Cargo.lock packages without a registry source, such as
    /// workspace members and path dependencies.
    #[serde(default)]
    pub local: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<DependencyKind>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LockfileSummary {
    pub path: String,
    pub ecosystem: String,
    pub packages: usize,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Default)]
pub struct LockfileScan {
    pub locked: Vec<LockedDependency>,
    pub lockfiles: Vec<LockfileSummary>,
}

pub fn scan(root: &Path, direct: &DirectDependencies) -> LockfileScan {
    let mut scan = LockfileScan::default();

    if root.join("package-lock.json").is_file() {
        let (entries, summary) = parse_package_lock(root, &direct.npm);
        scan.locked.extend(entries);
        scan.lockfiles.push(summary);
    }
    if root.join("Cargo.lock").is_file() {
        let (entries, summary) = parse_cargo_lock(root, &direct.cargo);
        scan.locked.extend(entries);
        scan.lockfiles.push(summary);
    }
    if root.join("pnpm-lock.yaml").is_file() {
        let (entries, summary) = parse_pnpm_lock(root, &direct.npm);
        scan.locked.extend(entries);
        scan.lockfiles.push(summary);
    }
    if root.join("yarn.lock").is_file() {
        let (entries, summary) = parse_yarn_lock(root, &direct.npm);
        scan.locked.extend(entries);
        scan.lockfiles.push(summary);
    }
    if root.join("poetry.lock").is_file() {
        let (entries, summary) = parse_poetry_lock(root, &direct.python);
        scan.locked.extend(entries);
        scan.lockfiles.push(summary);
    }
    if root.join("Pipfile.lock").is_file() {
        let (entries, summary) = parse_pipfile_lock(root, &direct.python);
        scan.locked.extend(entries);
        scan.lockfiles.push(summary);
    }
    if root.join("composer.lock").is_file() {
        let (entries, summary) = parse_composer_lock(root, &direct.composer);
        scan.locked.extend(entries);
        scan.lockfiles.push(summary);
    }

    if root.join("go.sum").is_file() {
        scan.lockfiles.push(LockfileSummary {
            path: "go.sum".to_string(),
            ecosystem: "other".to_string(),
            packages: 0,
            truncated: false,
            note: Some(
                "go.sum records checksums rather than resolved versions; not read.".to_string(),
            ),
        });
    }

    scan.locked.sort_by(|left, right| {
        left.name
            .to_ascii_lowercase()
            .cmp(&right.name.to_ascii_lowercase())
            .then_with(|| left.version.cmp(&right.version))
            .then_with(|| left.source.cmp(&right.source))
    });
    scan.locked.dedup_by(|left, right| {
        left.name == right.name
            && left.version == right.version
            && left.source == right.source
            && left.resolved == right.resolved
            && left.direct == right.direct
            && left.local == right.local
            && left.scope == right.scope
    });

    scan
}

fn parse_package_lock(
    root: &Path,
    direct: &BTreeSet<String>,
) -> (Vec<LockedDependency>, LockfileSummary) {
    let path = "package-lock.json";
    let text = match read_bounded(&root.join(path)) {
        Ok(text) => text,
        Err(note) => return (Vec::new(), summary(path, "npm", 0, false, Some(note))),
    };
    let value: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            return (
                Vec::new(),
                summary(
                    path,
                    "npm",
                    0,
                    false,
                    Some(format!("could not be parsed: {error}")),
                ),
            )
        }
    };

    let mut entries = Vec::new();
    let mut truncated = false;

    if let Some(packages) = value.get("packages").and_then(Value::as_object) {
        for (key, package) in packages {
            if !key.contains("node_modules/") {
                continue;
            }
            if entries.len() >= MAX_LOCKED_DEPENDENCIES {
                truncated = true;
                break;
            }
            let Some(name) = npm_name_from_path(key) else {
                continue;
            };
            let Some(version) = package.get("version").and_then(Value::as_str) else {
                continue;
            };
            if version.is_empty() {
                continue;
            }
            entries.push(LockedDependency {
                name: clip(name, MAX_NAME_CHARS),
                version: clip(version, MAX_VERSION_CHARS),
                source: path.to_string(),
                direct: is_top_level_npm_path(key) && direct.contains(name),
                local: false,
                resolved: package
                    .get("resolved")
                    .and_then(Value::as_str)
                    .map(|value| clip(value, MAX_SOURCE_CHARS)),
                scope: npm_scope(package),
            });
        }
    } else if let Some(dependencies) = value.get("dependencies").and_then(Value::as_object) {
        walk_npm_v1(dependencies, direct, 0, true, &mut entries, &mut truncated);
    }

    let count = entries.len();
    (entries, summary(path, "npm", count, truncated, None))
}

fn walk_npm_v1(
    dependencies: &serde_json::Map<String, Value>,
    direct: &BTreeSet<String>,
    depth: usize,
    root_level: bool,
    entries: &mut Vec<LockedDependency>,
    truncated: &mut bool,
) {
    if depth > MAX_NESTING {
        return;
    }
    for (name, package) in dependencies {
        if entries.len() >= MAX_LOCKED_DEPENDENCIES {
            *truncated = true;
            return;
        }
        let Some(version) = package.get("version").and_then(Value::as_str) else {
            continue;
        };
        if version.is_empty() {
            continue;
        }
        entries.push(LockedDependency {
            name: clip(name, MAX_NAME_CHARS),
            version: clip(version, MAX_VERSION_CHARS),
            source: "package-lock.json".to_string(),
            direct: root_level && direct.contains(name),
            local: false,
            resolved: package
                .get("resolved")
                .and_then(Value::as_str)
                .map(|value| clip(value, MAX_SOURCE_CHARS)),
            scope: npm_scope(package),
        });
        if let Some(children) = package.get("dependencies").and_then(Value::as_object) {
            walk_npm_v1(children, direct, depth + 1, false, entries, truncated);
        }
    }
}

fn npm_name_from_path(key: &str) -> Option<&str> {
    let name = key.rsplit("node_modules/").next()?;
    let name = name.trim_end_matches('/');
    if name.is_empty() || name.contains("node_modules/") {
        None
    } else {
        Some(name)
    }
}

fn is_top_level_npm_path(key: &str) -> bool {
    let Some(rest) = key.strip_prefix("node_modules/") else {
        return false;
    };
    !rest.contains("node_modules/")
}

fn npm_scope(package: &Value) -> Option<DependencyKind> {
    if package.get("dev").and_then(Value::as_bool) == Some(true) {
        Some(DependencyKind::Development)
    } else if package.get("optional").and_then(Value::as_bool) == Some(true) {
        Some(DependencyKind::Optional)
    } else {
        None
    }
}

fn parse_cargo_lock(
    root: &Path,
    direct: &BTreeSet<String>,
) -> (Vec<LockedDependency>, LockfileSummary) {
    let path = "Cargo.lock";
    let text = match read_bounded(&root.join(path)) {
        Ok(text) => text,
        Err(note) => return (Vec::new(), summary(path, "cargo", 0, false, Some(note))),
    };
    let value: toml::Value = match text.parse() {
        Ok(value) => value,
        Err(error) => {
            return (
                Vec::new(),
                summary(
                    path,
                    "cargo",
                    0,
                    false,
                    Some(format!("could not be parsed: {error}")),
                ),
            )
        }
    };
    let Some(packages) = value.get("package").and_then(toml::Value::as_array) else {
        return (
            Vec::new(),
            summary(
                path,
                "cargo",
                0,
                false,
                Some("no [[package]] entries".to_string()),
            ),
        );
    };

    let mut entries = Vec::new();
    let mut truncated = false;
    for package in packages {
        if entries.len() >= MAX_LOCKED_DEPENDENCIES {
            truncated = true;
            break;
        }
        let Some(name) = package.get("name").and_then(toml::Value::as_str) else {
            continue;
        };
        let Some(version) = package.get("version").and_then(toml::Value::as_str) else {
            continue;
        };
        entries.push(LockedDependency {
            name: clip(name, MAX_NAME_CHARS),
            version: clip(version, MAX_VERSION_CHARS),
            source: path.to_string(),
            direct: direct.contains(name),
            local: package
                .get("source")
                .and_then(toml::Value::as_str)
                .is_none(),
            resolved: package
                .get("source")
                .and_then(toml::Value::as_str)
                .map(|value| clip(value, MAX_SOURCE_CHARS)),
            scope: None,
        });
    }

    let count = entries.len();
    (entries, summary(path, "cargo", count, truncated, None))
}

fn parse_poetry_lock(
    root: &Path,
    direct: &BTreeSet<String>,
) -> (Vec<LockedDependency>, LockfileSummary) {
    let path = "poetry.lock";
    let text = match read_bounded(&root.join(path)) {
        Ok(text) => text,
        Err(note) => return (Vec::new(), summary(path, "python", 0, false, Some(note))),
    };
    let value: toml::Value = match text.parse() {
        Ok(value) => value,
        Err(error) => {
            return (
                Vec::new(),
                summary(
                    path,
                    "python",
                    0,
                    false,
                    Some(format!("could not be parsed: {error}")),
                ),
            )
        }
    };
    let Some(packages) = value.get("package").and_then(toml::Value::as_array) else {
        return (
            Vec::new(),
            summary(
                path,
                "python",
                0,
                false,
                Some("no [[package]] entries".to_string()),
            ),
        );
    };

    let mut entries = Vec::new();
    let mut truncated = false;
    for package in packages {
        if entries.len() >= MAX_LOCKED_DEPENDENCIES {
            truncated = true;
            break;
        }
        let Some(name) = package.get("name").and_then(toml::Value::as_str) else {
            continue;
        };
        if !valid_pypi_name(name) {
            continue;
        }
        let Some(version) = package.get("version").and_then(toml::Value::as_str) else {
            continue;
        };
        if !valid_python_version(version) {
            continue;
        }
        let name = pypi_normalize(name);
        let (local, resolved) = poetry_source(package);
        entries.push(LockedDependency {
            name: clip(&name, MAX_NAME_CHARS),
            version: clip(version, MAX_VERSION_CHARS),
            source: path.to_string(),
            direct: direct.contains(&name),
            local,
            resolved: resolved.map(|value| clip(&value, MAX_SOURCE_CHARS)),
            scope: poetry_scope(package),
        });
    }

    let count = entries.len();
    let note = if count == 0 {
        Some("no package entries".to_string())
    } else {
        None
    };
    (entries, summary(path, "python", count, truncated, note))
}

fn poetry_source(package: &toml::Value) -> (bool, Option<String>) {
    let Some(source) = package.get("source").and_then(toml::Value::as_table) else {
        // Poetry omits `[package.source]` for packages resolved from the
        // default PyPI index.
        return (false, None);
    };
    let kind = source
        .get("type")
        .and_then(toml::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let url = source
        .get("url")
        .and_then(toml::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let reference = source
        .get("reference")
        .and_then(toml::Value::as_str)
        .or_else(|| {
            source
                .get("resolved_reference")
                .and_then(toml::Value::as_str)
        })
        .map(str::trim)
        .filter(|value| !value.is_empty());
    match kind {
        Some("legacy") => (false, Some(url.unwrap_or("legacy").to_string())),
        Some("git") => {
            let resolved = match (url, reference) {
                (Some(url), Some(reference)) => format!("git+{url}#{reference}"),
                (Some(url), None) => format!("git+{url}"),
                _ => "git".to_string(),
            };
            (false, Some(resolved))
        }
        Some("directory") | Some("file") => (
            true,
            Some(url.unwrap_or(kind.unwrap_or("path")).to_string()),
        ),
        Some("url") => (false, Some(url.unwrap_or("url").to_string())),
        Some(kind) => (false, Some(format!("source:{kind}"))),
        None => (false, Some("source".to_string())),
    }
}

fn poetry_scope(package: &toml::Value) -> Option<DependencyKind> {
    if let Some(groups) = package.get("groups").and_then(toml::Value::as_array) {
        let groups: Vec<&str> = groups.iter().filter_map(toml::Value::as_str).collect();
        if groups.contains(&"main") {
            return None;
        }
        if groups
            .iter()
            .any(|group| python_group_is_development(group))
        {
            return Some(DependencyKind::Development);
        }
        if !groups.is_empty() {
            return Some(DependencyKind::Optional);
        }
    }
    if let Some(category) = package.get("category").and_then(toml::Value::as_str) {
        if category == "dev" {
            return Some(DependencyKind::Development);
        }
    }
    None
}

fn python_group_is_development(group: &str) -> bool {
    let name = group.to_ascii_lowercase();
    name.contains("dev") || name.contains("test") || name.contains("lint")
}

fn parse_pipfile_lock(
    root: &Path,
    direct: &BTreeSet<String>,
) -> (Vec<LockedDependency>, LockfileSummary) {
    let path = "Pipfile.lock";
    let text = match read_bounded(&root.join(path)) {
        Ok(text) => text,
        Err(note) => return (Vec::new(), summary(path, "python", 0, false, Some(note))),
    };
    let value: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            return (
                Vec::new(),
                summary(
                    path,
                    "python",
                    0,
                    false,
                    Some(format!("could not be parsed: {error}")),
                ),
            )
        }
    };
    let sources = pipfile_sources(&value);
    let mut entries = Vec::new();
    let mut truncated = false;

    for (field, scope) in [
        ("default", None),
        ("develop", Some(DependencyKind::Development)),
    ] {
        let Some(packages) = value.get(field).and_then(Value::as_object) else {
            continue;
        };
        for (raw_name, package) in packages {
            if entries.len() >= MAX_LOCKED_DEPENDENCIES {
                truncated = true;
                break;
            }
            let Some(package) = package.as_object() else {
                continue;
            };
            if !valid_pypi_name(raw_name) {
                continue;
            }
            let Some(version) = package
                .get("version")
                .and_then(Value::as_str)
                .and_then(|version| version.strip_prefix("=="))
            else {
                continue;
            };
            if !valid_python_version(version) {
                continue;
            }
            let name = pypi_normalize(raw_name);
            let (local, resolved) = pipfile_source(package, &sources);
            entries.push(LockedDependency {
                name: clip(&name, MAX_NAME_CHARS),
                version: clip(version, MAX_VERSION_CHARS),
                source: path.to_string(),
                direct: direct.contains(&name),
                local,
                resolved: resolved.map(|value| clip(&value, MAX_SOURCE_CHARS)),
                scope,
            });
        }
        if truncated {
            break;
        }
    }

    let count = entries.len();
    let note = if count == 0 {
        Some("no package entries".to_string())
    } else {
        None
    };
    (entries, summary(path, "python", count, truncated, note))
}

fn pipfile_sources(value: &Value) -> Vec<(String, String)> {
    let Some(sources) = value
        .get("_meta")
        .and_then(|meta| meta.get("sources"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    sources
        .iter()
        .filter_map(|source| {
            let name = source.get("name").and_then(Value::as_str)?.trim();
            let url = source.get("url").and_then(Value::as_str)?.trim();
            if name.is_empty() || url.is_empty() {
                return None;
            }
            Some((name.to_string(), url.to_string()))
        })
        .collect()
}

fn pipfile_selected_source<'a>(
    package: &serde_json::Map<String, Value>,
    sources: &'a [(String, String)],
) -> Option<&'a str> {
    match package.get("index").and_then(Value::as_str) {
        Some(index) => sources
            .iter()
            .find(|(name, _)| name == index)
            .map(|(_, url)| url.as_str()),
        // Pipenv omits `index` when the package came from the default source,
        // which is the first source listed in `_meta.sources`.
        None => sources.first().map(|(_, url)| url.as_str()),
    }
}

fn pipfile_source(
    package: &serde_json::Map<String, Value>,
    sources: &[(String, String)],
) -> (bool, Option<String>) {
    if let Some(git) = package
        .get("git")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let resolved = match package
            .get("ref")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            Some(reference) => format!("git+{git}#{reference}"),
            None => format!("git+{git}"),
        };
        return (false, Some(resolved));
    }
    if let Some(path) = package
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return (true, Some(path.to_string()));
    }
    if let Some(file) = package
        .get("file")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return (true, Some(file.to_string()));
    }
    if let Some(url) = package
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return (false, Some(url.to_string()));
    }
    let resolved = pipfile_selected_source(package, sources).map(str::to_string);
    (false, resolved)
}

fn parse_composer_lock(
    root: &Path,
    direct: &BTreeSet<String>,
) -> (Vec<LockedDependency>, LockfileSummary) {
    let path = "composer.lock";
    let text = match read_bounded(&root.join(path)) {
        Ok(text) => text,
        Err(note) => return (Vec::new(), summary(path, "composer", 0, false, Some(note))),
    };
    let value: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            return (
                Vec::new(),
                summary(
                    path,
                    "composer",
                    0,
                    false,
                    Some(format!("could not be parsed: {error}")),
                ),
            )
        }
    };
    let mut entries = Vec::new();
    let mut truncated = false;
    let mut found_section = false;

    for (field, scope) in [
        ("packages", None),
        ("packages-dev", Some(DependencyKind::Development)),
    ] {
        let Some(packages) = value.get(field).and_then(Value::as_array) else {
            continue;
        };
        found_section = true;
        for package in packages {
            if entries.len() >= MAX_LOCKED_DEPENDENCIES {
                truncated = true;
                break;
            }
            let Some(name) = package.get("name").and_then(Value::as_str) else {
                continue;
            };
            let name = name.trim().to_ascii_lowercase();
            if !valid_composer_name(&name) {
                continue;
            }
            let Some(version) = package.get("version").and_then(Value::as_str) else {
                continue;
            };
            let version = version.trim();
            if !valid_composer_lock_version(version) {
                continue;
            }
            let (local, resolved) = composer_source(package);
            entries.push(LockedDependency {
                name: clip(&name, MAX_NAME_CHARS),
                version: clip(version, MAX_VERSION_CHARS),
                source: path.to_string(),
                direct: direct.contains(&name),
                local,
                resolved: resolved.map(|value| clip(&value, MAX_SOURCE_CHARS)),
                scope,
            });
        }
        if truncated {
            break;
        }
    }

    let count = entries.len();
    let note = if !found_section {
        Some("no packages entries".to_string())
    } else if count == 0 {
        Some("no package entries".to_string())
    } else {
        None
    };
    (entries, summary(path, "composer", count, truncated, note))
}

fn valid_composer_lock_version(version: &str) -> bool {
    let mut chars = version.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_alphanumeric())
        && version.len() <= MAX_VERSION_CHARS
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '+' | '_'))
}

fn composer_source(package: &Value) -> (bool, Option<String>) {
    let notification = package
        .get("notification-url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let source = package.get("source");
    let dist = package.get("dist");
    let source_type = source
        .and_then(|source| source.get("type"))
        .and_then(Value::as_str);
    let dist_type = dist
        .and_then(|dist| dist.get("type"))
        .and_then(Value::as_str);
    let source_url = source
        .and_then(|source| source.get("url"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let dist_url = dist
        .and_then(|dist| dist.get("url"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let local = source_type == Some("path")
        || dist_type == Some("path")
        || source_url.is_some_and(|url| url.starts_with("file:"))
        || dist_url.is_some_and(|url| url.starts_with("file:"));
    let resolved = notification
        .map(str::to_string)
        .or_else(|| source_url.map(str::to_string))
        .or_else(|| dist_url.map(str::to_string))
        .or_else(|| source_type.or(dist_type).map(|kind| format!("type:{kind}")));
    (local, resolved)
}

fn parse_pnpm_lock(
    root: &Path,
    direct: &BTreeSet<String>,
) -> (Vec<LockedDependency>, LockfileSummary) {
    let path = "pnpm-lock.yaml";
    let text = match read_bounded(&root.join(path)) {
        Ok(text) => text,
        Err(note) => return (Vec::new(), summary(path, "npm", 0, false, Some(note))),
    };
    let mut entries: Vec<LockedDependency> = Vec::new();
    let mut truncated = false;
    let mut in_packages = false;
    let mut packages_indent: Option<usize> = None;
    let mut current: Option<usize> = None;
    let mut entry_field_indent: Option<usize> = None;
    let mut in_resolution = false;

    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let indent = line.bytes().take_while(|byte| *byte == b' ').count();
        let content = line[indent..].trim_end();
        if content.is_empty() || content.starts_with('\t') {
            continue;
        }
        if indent == 0 {
            current = None;
            entry_field_indent = None;
            in_resolution = false;
            in_packages = yaml_map_key(content).as_deref() == Some("packages");
            packages_indent = None;
            continue;
        }
        if !in_packages {
            continue;
        }
        let entry_indent = *packages_indent.get_or_insert(indent);
        if indent < entry_indent {
            in_packages = false;
            continue;
        }
        if indent == entry_indent {
            current = None;
            entry_field_indent = None;
            in_resolution = false;
            let Some(key) = yaml_map_key(content) else {
                continue;
            };
            let Some((name, version)) = parse_pnpm_package_key(&key) else {
                continue;
            };
            if entries.len() >= MAX_LOCKED_DEPENDENCIES {
                truncated = true;
                continue;
            }
            entries.push(LockedDependency {
                name: clip(&name, MAX_NAME_CHARS),
                version: clip(&version, MAX_VERSION_CHARS),
                source: path.to_string(),
                direct: direct.contains(&name),
                local: false,
                resolved: None,
                scope: None,
            });
            current = Some(entries.len() - 1);
        } else if let Some(index) = current {
            let field_indent = *entry_field_indent.get_or_insert(indent);
            let resolution_line = if indent == field_indent {
                in_resolution = content == "resolution:" || content == "resolution";
                content.starts_with("resolution:")
            } else {
                in_resolution && indent > field_indent
            };
            if resolution_line {
                if content.contains("directory:")
                    || content.contains("link:")
                    || content.contains("file:")
                    || content.contains("type: directory")
                    || content.contains("type: link")
                    || content.contains("type: file")
                {
                    entries[index].local = true;
                }
                if entries[index].resolved.is_none() {
                    if let Some(tarball) = pnpm_tarball(content) {
                        entries[index].resolved = Some(clip(&tarball, MAX_SOURCE_CHARS));
                    } else if let Some(source) = pnpm_git_source(content) {
                        entries[index].resolved = Some(clip(&source, MAX_SOURCE_CHARS));
                    }
                }
            }
        }
    }

    let count = entries.len();
    let note = if count == 0 {
        Some("no packages entries".to_string())
    } else {
        None
    };
    (entries, summary(path, "npm", count, truncated, note))
}

fn parse_pnpm_package_key(raw: &str) -> Option<(String, String)> {
    let key = raw.trim().trim_start_matches('/');
    if key.is_empty() || key.contains("://") {
        return None;
    }
    let key = key.split('(').next()?.trim();
    let (name, version) = if let Some(rest) = key.strip_prefix('@') {
        let slash = rest.find('/')?;
        let (scope, tail) = (&rest[..slash], &rest[slash + 1..]);
        let (leaf, version) = match (tail.find('@'), tail.find('/')) {
            (Some(at), Some(slash)) if slash < at => tail.split_once('/')?,
            (Some(_), _) => tail.split_once('@')?,
            (None, Some(_)) => tail.split_once('/')?,
            (None, None) => return None,
        };
        (format!("@{scope}/{leaf}"), version)
    } else {
        let (name, version) = match (key.find('@'), key.find('/')) {
            (Some(at), Some(slash)) if slash < at => key.split_once('/')?,
            (Some(_), _) => key.split_once('@')?,
            (None, Some(_)) => key.split_once('/')?,
            (None, None) => return None,
        };
        (name.to_string(), version)
    };
    let version = version.split('_').next()?;
    if !valid_npm_name(&name) || !valid_lock_version(version) {
        return None;
    }
    Some((name.to_string(), version.to_string()))
}

fn pnpm_git_source(content: &str) -> Option<String> {
    if !content.contains("type: git") && !content.contains("commit:") {
        return None;
    }
    let repo = pnpm_inline_value(content, "repo:");
    let commit = pnpm_inline_value(content, "commit:");
    match (repo, commit) {
        (Some(repo), Some(commit)) => Some(format!("git+{repo}#{commit}")),
        _ => Some("git".to_string()),
    }
}

fn pnpm_inline_value(content: &str, marker: &str) -> Option<String> {
    let index = content.find(marker)?;
    let value = yaml_scalar_prefix(&content[index + marker.len()..])?;
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn pnpm_tarball(content: &str) -> Option<String> {
    let marker = "tarball:";
    let index = content.find(marker)?;
    let value = yaml_scalar_prefix(&content[index + marker.len()..])?;
    if value.starts_with("http://") || value.starts_with("https://") {
        Some(value)
    } else {
        None
    }
}

fn yaml_scalar_prefix(raw: &str) -> Option<String> {
    let raw = raw.trim_start();
    if let Some(rest) = raw.strip_prefix('\'') {
        let end = rest.find('\'')?;
        return Some(rest[..end].replace("''", "'"));
    }
    if let Some(rest) = raw.strip_prefix('"') {
        let end = rest.find('"')?;
        return Some(rest[..end].to_string());
    }
    let token = raw
        .split(|ch: char| ch.is_whitespace() || ch == ',' || ch == '}')
        .next()?;
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}

fn yaml_map_key(content: &str) -> Option<String> {
    let content = content.trim_end();
    if let Some(rest) = content.strip_prefix('\'') {
        let mut key = String::new();
        let mut chars = rest.chars();
        let mut closed = false;
        while let Some(ch) = chars.next() {
            if ch == '\'' {
                if chars.clone().next() == Some('\'') {
                    chars.next();
                    key.push('\'');
                } else {
                    closed = true;
                    break;
                }
            } else {
                key.push(ch);
            }
        }
        if closed && chars.as_str().trim_start().starts_with(':') {
            Some(key)
        } else {
            None
        }
    } else if let Some(rest) = content.strip_prefix('"') {
        let mut key = String::new();
        let mut chars = rest.chars();
        let mut closed = false;
        while let Some(ch) = chars.next() {
            match ch {
                '\\' => {
                    if let Some(escaped) = chars.next() {
                        key.push(escaped);
                    }
                }
                '"' => {
                    closed = true;
                    break;
                }
                other => key.push(other),
            }
        }
        if closed && chars.as_str().trim_start().starts_with(':') {
            Some(key)
        } else {
            None
        }
    } else {
        let colon = content.find(':')?;
        let key = content[..colon].trim();
        if key.is_empty() || key.chars().any(char::is_whitespace) {
            None
        } else {
            Some(key.to_string())
        }
    }
}

struct PendingYarn {
    name: Option<String>,
    version: Option<String>,
    resolved: Option<String>,
}

fn parse_yarn_lock(
    root: &Path,
    direct: &BTreeSet<String>,
) -> (Vec<LockedDependency>, LockfileSummary) {
    let path = "yarn.lock";
    let text = match read_bounded(&root.join(path)) {
        Ok(text) => text,
        Err(note) => return (Vec::new(), summary(path, "npm", 0, false, Some(note))),
    };
    let mut entries = Vec::new();
    let mut truncated = false;
    let mut pending: Option<PendingYarn> = None;
    let mut field_indent: Option<usize> = None;

    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let indent = line.bytes().take_while(|byte| *byte == b' ').count();
        let content = line[indent..].trim_end();
        if content.is_empty() || content.starts_with('\t') {
            continue;
        }
        if indent == 0 {
            flush_yarn_entry(pending.take(), direct, &mut entries, &mut truncated);
            field_indent = None;
            if let Some(header) = content.strip_suffix(':') {
                let name = yarn_header_name(header);
                if name.is_some() {
                    pending = Some(PendingYarn {
                        name,
                        version: None,
                        resolved: None,
                    });
                }
            }
            continue;
        }
        let Some(entry) = pending.as_mut() else {
            continue;
        };
        let expected = *field_indent.get_or_insert(indent);
        if indent != expected {
            continue;
        }
        let Some((field, value)) = yarn_field(content) else {
            continue;
        };
        match field {
            "version" => {
                let value = trim_yarn_quotes(value);
                if !value.is_empty() {
                    entry.version = Some(clip(value, MAX_VERSION_CHARS));
                }
            }
            "resolved" => {
                let value = trim_yarn_quotes(value);
                if !value.is_empty() {
                    entry.resolved = Some(clip(value, MAX_SOURCE_CHARS));
                }
            }
            "resolution" if entry.resolved.is_none() => {
                let value = trim_yarn_quotes(value);
                if !value.is_empty() {
                    entry.resolved = Some(clip(value, MAX_SOURCE_CHARS));
                }
            }
            _ => {}
        }
    }
    flush_yarn_entry(pending, direct, &mut entries, &mut truncated);

    let count = entries.len();
    let note = if count == 0 {
        Some("no package entries".to_string())
    } else {
        None
    };
    (entries, summary(path, "npm", count, truncated, note))
}

fn flush_yarn_entry(
    pending: Option<PendingYarn>,
    direct: &BTreeSet<String>,
    entries: &mut Vec<LockedDependency>,
    truncated: &mut bool,
) {
    let Some(entry) = pending else {
        return;
    };
    let (Some(name), Some(version)) = (entry.name, entry.version) else {
        return;
    };
    if !valid_npm_name(&name) || !valid_lock_version(&version) {
        return;
    }
    if entries.len() >= MAX_LOCKED_DEPENDENCIES {
        *truncated = true;
        return;
    }
    let local = yarn_local_resolution(&name, entry.resolved.as_deref());
    entries.push(LockedDependency {
        name: clip(&name, MAX_NAME_CHARS),
        version: clip(&version, MAX_VERSION_CHARS),
        source: "yarn.lock".to_string(),
        direct: direct.contains(&name),
        local,
        resolved: entry.resolved,
        scope: None,
    });
}

fn yarn_local_resolution(name: &str, resolved: Option<&str>) -> bool {
    let Some(resolved) = resolved else {
        return false;
    };
    if ["file:", "portal:", "link:"]
        .iter()
        .any(|prefix| resolved.starts_with(prefix))
    {
        return true;
    }
    resolved
        .strip_prefix(name)
        .and_then(|rest| rest.strip_prefix('@'))
        .is_some_and(|rest| {
            ["workspace:", "portal:", "link:", "file:"]
                .iter()
                .any(|protocol| rest.starts_with(protocol))
        })
}

fn yarn_header_name(header: &str) -> Option<String> {
    let first = yarn_first_pattern(header)?;
    npm_name_from_spec(&first)
}

fn yarn_first_pattern(header: &str) -> Option<String> {
    let header = header.trim();
    if let Some(rest) = header.strip_prefix('"') {
        let end = rest.find('"')?;
        return Some(rest[..end].to_string());
    }
    if let Some(rest) = header.strip_prefix('\'') {
        let end = rest.find('\'')?;
        return Some(rest[..end].to_string());
    }
    header
        .split(',')
        .next()
        .map(|part| part.trim().to_string())
        .filter(|part| !part.is_empty())
}

fn npm_name_from_spec(spec: &str) -> Option<String> {
    let spec = spec.trim();
    let name = if spec.starts_with('@') {
        let slash = spec.find('/')?;
        let at = spec[slash + 1..].find('@')? + slash + 1;
        &spec[..at]
    } else {
        let at = spec.find('@')?;
        &spec[..at]
    };
    valid_npm_name(name).then(|| name.to_string())
}

fn yarn_field(content: &str) -> Option<(&str, &str)> {
    if let Some((key, value)) = content.split_once(':') {
        let key = key.trim_end();
        if matches!(key, "version" | "resolved" | "resolution") {
            return Some((key, value.trim()));
        }
        if !key.contains(' ') && !key.contains('"') && !key.contains('\'') {
            return None;
        }
    }
    let (key, value) = content.split_once(' ')?;
    let key = key.trim();
    if matches!(key, "version" | "resolved" | "resolution") {
        Some((key, value.trim()))
    } else {
        None
    }
}

fn trim_yarn_quotes(value: &str) -> &str {
    let value = value.trim();
    if value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')))
    {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

pub(crate) fn valid_lock_version(version: &str) -> bool {
    let mut chars = version.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_digit())
        && version.len() <= MAX_VERSION_CHARS
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '+'))
}

fn read_bounded(path: &Path) -> Result<String, String> {
    let metadata = fs::metadata(path).map_err(|error| format!("could not be read: {error}"))?;
    if metadata.len() > MAX_LOCKFILE_BYTES {
        return Err(format!(
            "exceeds the {} MiB read limit",
            MAX_LOCKFILE_BYTES / 1024 / 1024
        ));
    }
    fs::read_to_string(path).map_err(|error| format!("could not be read: {error}"))
}

fn summary(
    path: &str,
    ecosystem: &str,
    packages: usize,
    truncated: bool,
    note: Option<String>,
) -> LockfileSummary {
    LockfileSummary {
        path: path.to_string(),
        ecosystem: ecosystem.to_string(),
        packages,
        truncated,
        note,
    }
}

fn clip(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn direct(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn parses_package_lock_v3_entries() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("package-lock.json"),
            r#"{
                "name": "demo",
                "lockfileVersion": 3,
                "packages": {
                    "": {"name": "demo", "dependencies": {"react": "^18.0.0"}},
                    "node_modules/react": {
                        "version": "18.3.1",
                        "resolved": "https://registry.npmjs.org/react/-/react-18.3.1.tgz"
                    },
                    "node_modules/@types/node": {
                        "version": "20.11.30",
                        "dev": true
                    },
                    "node_modules/react/node_modules/loose-envify": {
                        "version": "1.4.0"
                    }
                }
            }"#,
        )
        .expect("package-lock");

        let scan = scan(
            directory.path(),
            &DirectDependencies {
                npm: direct(&["react", "@types/node"]),
                ..DirectDependencies::default()
            },
        );
        assert_eq!(scan.locked.len(), 3);
        assert_eq!(scan.lockfiles.len(), 1);
        assert_eq!(scan.lockfiles[0].packages, 3);

        let react = scan
            .locked
            .iter()
            .find(|item| item.name == "react")
            .expect("react");
        assert_eq!(react.version, "18.3.1");
        assert!(react.direct);
        assert!(react
            .resolved
            .as_deref()
            .unwrap_or("")
            .contains("react-18.3.1.tgz"));

        let types = scan
            .locked
            .iter()
            .find(|item| item.name == "@types/node")
            .expect("@types/node");
        assert!(types.direct);
        assert_eq!(types.scope, Some(DependencyKind::Development));

        let loose = scan
            .locked
            .iter()
            .find(|item| item.name == "loose-envify")
            .expect("loose-envify");
        assert!(!loose.direct);
    }

    #[test]
    fn parses_package_lock_v1_nested_tree() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("package-lock.json"),
            r#"{
                "name": "demo",
                "lockfileVersion": 1,
                "dependencies": {
                    "express": {
                        "version": "4.19.2",
                        "dependencies": {
                            "cookie": {"version": "0.6.0"}
                        }
                    }
                }
            }"#,
        )
        .expect("package-lock");

        let scan = scan(
            directory.path(),
            &DirectDependencies {
                npm: direct(&["express", "cookie"]),
                ..DirectDependencies::default()
            },
        );
        let express = scan
            .locked
            .iter()
            .find(|item| item.name == "express")
            .expect("express");
        assert!(express.direct);
        let cookie = scan
            .locked
            .iter()
            .find(|item| item.name == "cookie")
            .expect("cookie");
        assert!(!cookie.direct);
    }

    #[test]
    fn parses_cargo_lock_and_marks_direct_packages() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("Cargo.lock"),
            r#"version = 3

[[package]]
name = "demo"
version = "0.1.0"

[[package]]
name = "serde"
version = "1.0.210"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "serde"
version = "2.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#,
        )
        .expect("Cargo.lock");

        let scan = scan(
            directory.path(),
            &DirectDependencies {
                cargo: direct(&["serde"]),
                ..DirectDependencies::default()
            },
        );
        let serde: Vec<_> = scan
            .locked
            .iter()
            .filter(|item| item.name == "serde")
            .collect();
        assert_eq!(serde.len(), 2);
        assert!(serde.iter().all(|item| item.direct));
        assert!(serde.iter().all(|item| !item.local));
        assert!(serde.iter().all(|item| item.scope.is_none()));
        assert!(serde.iter().all(|item| item
            .resolved
            .as_deref()
            .unwrap_or("")
            .contains("crates.io")));

        let workspace = scan
            .locked
            .iter()
            .find(|item| item.name == "demo")
            .expect("workspace package");
        assert!(workspace.local);
        assert!(!workspace.direct);

        assert_eq!(scan.lockfiles[0].ecosystem, "cargo");
    }

    #[test]
    fn parses_pnpm_lock_v9_packages_with_scopes_and_peers() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("pnpm-lock.yaml"),
            r#"lockfileVersion: '9.0'

importers:

  .:
    dependencies:
      react:
        specifier: ^18.3.1
        version: 18.3.1

packages:

  react@18.3.1:
    resolution: {integrity: sha512-abc}

  react-dom@18.3.1:
    resolution: {integrity: sha512-def, tarball: https://registry.npmjs.org/react-dom/-/react-dom-18.3.1.tgz}
    peerDependencies:
      react: ^18.3.1
      directory: ^1.0.0

  '@types/node@20.11.30':
    resolution: {integrity: sha512-ghi}

  local-pkg@1.0.0:
    resolution: {directory: ../local-pkg, type: directory}

  file:../local:
    resolution: {directory: ../local}

  git-pkg@1.0.0:
    resolution: {commit: abc123, repo: https://github.com/example/git-pkg.git, type: git}

snapshots:

  react-dom@18.3.1(react@18.3.1):
    dependencies:
      react: 18.3.1
"#,
        )
        .expect("pnpm lock");

        let scan = scan(
            directory.path(),
            &DirectDependencies {
                npm: direct(&["react", "@types/node"]),
                ..DirectDependencies::default()
            },
        );
        assert_eq!(scan.lockfiles.len(), 1);
        assert_eq!(scan.lockfiles[0].path, "pnpm-lock.yaml");
        assert_eq!(scan.lockfiles[0].packages, 5);
        assert!(scan.lockfiles[0].note.is_none());

        let react = scan
            .locked
            .iter()
            .find(|item| item.name == "react")
            .expect("react");
        assert_eq!(react.version, "18.3.1");
        assert!(react.direct);
        assert_eq!(react.source, "pnpm-lock.yaml");

        let react_dom = scan
            .locked
            .iter()
            .find(|item| item.name == "react-dom")
            .expect("react-dom");
        assert_eq!(react_dom.version, "18.3.1");
        assert!(!react_dom.direct);
        assert!(!react_dom.local);
        assert_eq!(
            react_dom.resolved.as_deref(),
            Some("https://registry.npmjs.org/react-dom/-/react-dom-18.3.1.tgz")
        );

        let types = scan
            .locked
            .iter()
            .find(|item| item.name == "@types/node")
            .expect("@types/node");
        assert_eq!(types.version, "20.11.30");
        assert!(types.direct);

        let local = scan
            .locked
            .iter()
            .find(|item| item.name == "local-pkg")
            .expect("local-pkg");
        assert!(local.local);
        assert!(!local.direct);

        let git = scan
            .locked
            .iter()
            .find(|item| item.name == "git-pkg")
            .expect("git-pkg");
        assert!(!git.local);
        assert_eq!(
            git.resolved.as_deref(),
            Some("git+https://github.com/example/git-pkg.git#abc123")
        );

        assert!(!scan.locked.iter().any(|item| item.name == "file:../local"));
    }

    #[test]
    fn parses_pnpm_lock_v5_slash_keys_and_peer_suffixes() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("pnpm-lock.yaml"),
            r#"lockfileVersion: 5.4

packages:

  /react/18.2.0:
    resolution: {integrity: sha512-abc}

  /react-dom/18.2.0_react@18.2.0:
    resolution: {integrity: sha512-def}

  /@scope/pkg/1.2.3_beta@1.0.0:
    resolution: {integrity: sha512-ghi}
"#,
        )
        .expect("pnpm lock");

        let scan = scan(
            directory.path(),
            &DirectDependencies {
                npm: direct(&["react", "@scope/pkg"]),
                ..DirectDependencies::default()
            },
        );
        let react = scan
            .locked
            .iter()
            .find(|item| item.name == "react")
            .expect("react");
        assert_eq!(react.version, "18.2.0");
        assert!(react.direct);

        let react_dom = scan
            .locked
            .iter()
            .find(|item| item.name == "react-dom")
            .expect("react-dom");
        assert_eq!(react_dom.version, "18.2.0");
        assert!(!react_dom.direct);

        let scoped = scan
            .locked
            .iter()
            .find(|item| item.name == "@scope/pkg")
            .expect("@scope/pkg");
        assert_eq!(scoped.version, "1.2.3");
        assert!(scoped.direct);
        assert_eq!(scan.lockfiles[0].packages, 3);
    }

    #[test]
    fn parses_yarn_classic_lock_entries() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("yarn.lock"),
            r#"# THIS IS AN AUTOGENERATED FILE. DO NOT EDIT THIS FILE DIRECTLY.
# yarn lockfile v1


"@types/node@^20.0.0":
  version "20.11.30"
  resolved "https://registry.yarnpkg.com/@types/node/-/node-20.11.30.tgz#abc"
  integrity sha512-abc

"react@^18.2.0":
  version "18.3.1"
  resolved "https://registry.yarnpkg.com/react/-/react-18.3.1.tgz#def"
  integrity sha512-def

"react-dom@^18.2.0":
  version "18.3.1"
  resolved "https://registry.yarnpkg.com/react-dom/-/react-dom-18.3.1.tgz#ghi"
  dependencies:
    loose-envify "^1.1.0"
    react "^18.3.1"

"loose-envify@^1.1.0":
  version "1.4.0"
  resolved "https://registry.yarnpkg.com/loose-envify/-/loose-envify-1.4.0.tgz#jkl"
"#,
        )
        .expect("yarn.lock");

        let scan = scan(
            directory.path(),
            &DirectDependencies {
                npm: direct(&["react", "@types/node"]),
                ..DirectDependencies::default()
            },
        );
        assert_eq!(scan.lockfiles.len(), 1);
        assert_eq!(scan.lockfiles[0].path, "yarn.lock");
        assert_eq!(scan.lockfiles[0].packages, 4);
        assert!(scan.lockfiles[0].note.is_none());

        let react = scan
            .locked
            .iter()
            .find(|item| item.name == "react")
            .expect("react");
        assert_eq!(react.version, "18.3.1");
        assert!(react.direct);
        assert_eq!(
            react.resolved.as_deref(),
            Some("https://registry.yarnpkg.com/react/-/react-18.3.1.tgz#def")
        );

        let types = scan
            .locked
            .iter()
            .find(|item| item.name == "@types/node")
            .expect("@types/node");
        assert_eq!(types.version, "20.11.30");
        assert!(types.direct);

        let loose = scan
            .locked
            .iter()
            .find(|item| item.name == "loose-envify")
            .expect("loose-envify");
        assert_eq!(loose.version, "1.4.0");
        assert!(!loose.direct);
    }

    #[test]
    fn parses_yarn_berry_lock_entries() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("yarn.lock"),
            r#"# This file is generated by running "yarn install" inside your project.

__metadata:
  version: 8
  cacheKey: 10c0

"react@npm:^18.2.0":
  version: 18.3.1
  resolution: "react@npm:18.3.1"
  checksum: 10c0/abc
  languageName: node
  linkType: hard

"my-app@workspace:.":
  version: 0.0.0-use.local
  resolution: "my-app@workspace:."
  languageName: unknown
  linkType: soft

"left-pad@patch:left-pad@npm%3A1.3.0#optional!builtin<compat/left-pad>":
  version: 1.3.0
  resolution: "left-pad@patch:left-pad@npm%3A1.3.0#optional!builtin<compat/left-pad>"
  languageName: node
  linkType: hard
"#,
        )
        .expect("yarn.lock");

        let scan = scan(
            directory.path(),
            &DirectDependencies {
                npm: direct(&["react"]),
                ..DirectDependencies::default()
            },
        );
        assert_eq!(scan.lockfiles.len(), 1);
        assert_eq!(scan.lockfiles[0].packages, 3);

        let react = scan
            .locked
            .iter()
            .find(|item| item.name == "react")
            .expect("react");
        assert_eq!(react.version, "18.3.1");
        assert!(react.direct);
        assert_eq!(react.resolved.as_deref(), Some("react@npm:18.3.1"));

        let workspace = scan
            .locked
            .iter()
            .find(|item| item.name == "my-app")
            .expect("workspace");
        assert!(!workspace.direct);
        assert!(workspace.local);
        assert_eq!(workspace.resolved.as_deref(), Some("my-app@workspace:."));

        let patched = scan
            .locked
            .iter()
            .find(|item| item.name == "left-pad")
            .expect("patched");
        assert_eq!(patched.version, "1.3.0");
        assert!(!patched.local);
    }

    #[test]
    fn parses_poetry_lock_with_sources_and_scopes() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("poetry.lock"),
            r#"
[[package]]
name = "Requests"
version = "2.31.0"
groups = ["main"]

[[package]]
name = "typing_extensions"
version = "4.12.2"
groups = ["main", "dev"]

[[package]]
name = "pytest"
version = "8.3.4"
groups = ["dev"]

[[package]]
name = "private-pkg"
version = "1.0.0"
groups = ["main"]

[package.source]
type = "legacy"
url = "https://internal.example/simple"
reference = "internal"

[[package]]
name = "local-pkg"
version = "0.1.0"
groups = ["main"]

[package.source]
type = "directory"
url = "../local-pkg"

[[package]]
name = "git-pkg"
version = "1.0.0"
groups = ["main"]

[package.source]
type = "git"
url = "https://github.com/example/git-pkg.git"
reference = "abc123"
"#,
        )
        .expect("poetry.lock");

        let scan = scan(
            directory.path(),
            &DirectDependencies {
                python: direct(&["requests", "typing-extensions", "private-pkg"]),
                ..DirectDependencies::default()
            },
        );
        assert_eq!(scan.lockfiles.len(), 1);
        assert_eq!(scan.lockfiles[0].path, "poetry.lock");
        assert_eq!(scan.lockfiles[0].ecosystem, "python");
        assert_eq!(scan.lockfiles[0].packages, 6);

        let requests = scan
            .locked
            .iter()
            .find(|item| item.name == "requests")
            .expect("requests");
        assert_eq!(requests.version, "2.31.0");
        assert!(requests.direct);
        assert!(!requests.local);
        assert!(requests.resolved.is_none());
        assert!(requests.scope.is_none());

        let typing = scan
            .locked
            .iter()
            .find(|item| item.name == "typing-extensions")
            .expect("typing-extensions");
        assert!(typing.direct);
        assert!(typing.scope.is_none());

        let pytest = scan
            .locked
            .iter()
            .find(|item| item.name == "pytest")
            .expect("pytest");
        assert_eq!(pytest.scope, Some(DependencyKind::Development));

        let private = scan
            .locked
            .iter()
            .find(|item| item.name == "private-pkg")
            .expect("private-pkg");
        assert_eq!(
            private.resolved.as_deref(),
            Some("https://internal.example/simple")
        );
        assert!(!private.local);

        let local = scan
            .locked
            .iter()
            .find(|item| item.name == "local-pkg")
            .expect("local-pkg");
        assert!(local.local);
        assert_eq!(local.resolved.as_deref(), Some("../local-pkg"));

        let git = scan
            .locked
            .iter()
            .find(|item| item.name == "git-pkg")
            .expect("git-pkg");
        assert!(!git.local);
        assert_eq!(
            git.resolved.as_deref(),
            Some("git+https://github.com/example/git-pkg.git#abc123")
        );
    }

    #[test]
    fn parses_pipfile_lock_with_indexes_and_non_registry_sources() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("Pipfile.lock"),
            r#"{
                "_meta": {
                    "sources": [
                        {"name": "pypi", "url": "https://pypi.org/simple"},
                        {"name": "private", "url": "https://internal.example/simple"}
                    ]
                },
                "default": {
                    "Requests": {"version": "==2.31.0"},
                    "Flask": {"version": "==3.0.2", "index": "pypi"},
                    "private-pkg": {"version": "==1.2.3", "index": "private"},
                    "unknown-index": {"version": "==4.0.0", "index": "missing"},
                    "local-pkg": {"path": "./local", "version": "==0.1.0"},
                    "git-pkg": {
                        "git": "https://github.com/example/git-pkg.git",
                        "ref": "abc123",
                        "version": "==1.0.0"
                    },
                    "no-version-git": {"git": "https://github.com/example/other.git"}
                },
                "develop": {
                    "pytest": {"version": "==8.3.4"}
                }
            }"#,
        )
        .expect("Pipfile.lock");

        let scan = scan(
            directory.path(),
            &DirectDependencies {
                python: direct(&["requests", "flask", "pytest"]),
                ..DirectDependencies::default()
            },
        );
        assert_eq!(scan.lockfiles.len(), 1);
        assert_eq!(scan.lockfiles[0].path, "Pipfile.lock");
        assert_eq!(scan.lockfiles[0].ecosystem, "python");
        assert_eq!(scan.lockfiles[0].packages, 7);
        assert!(!scan.locked.iter().any(|item| item.name == "no-version-git"));

        let requests = scan
            .locked
            .iter()
            .find(|item| item.name == "requests")
            .expect("requests");
        assert_eq!(requests.version, "2.31.0");
        assert!(requests.direct);
        assert_eq!(
            requests.resolved.as_deref(),
            Some("https://pypi.org/simple")
        );

        let flask = scan
            .locked
            .iter()
            .find(|item| item.name == "flask")
            .expect("flask");
        assert!(flask.direct);
        assert_eq!(flask.resolved.as_deref(), Some("https://pypi.org/simple"));

        let pytest = scan
            .locked
            .iter()
            .find(|item| item.name == "pytest")
            .expect("pytest");
        assert_eq!(pytest.scope, Some(DependencyKind::Development));
        assert!(pytest.direct);

        let private = scan
            .locked
            .iter()
            .find(|item| item.name == "private-pkg")
            .expect("private-pkg");
        assert_eq!(
            private.resolved.as_deref(),
            Some("https://internal.example/simple")
        );
        assert!(!private.local);

        let unknown = scan
            .locked
            .iter()
            .find(|item| item.name == "unknown-index")
            .expect("unknown-index");
        assert!(unknown.resolved.is_none());

        let local = scan
            .locked
            .iter()
            .find(|item| item.name == "local-pkg")
            .expect("local-pkg");
        assert!(local.local);
        assert_eq!(local.resolved.as_deref(), Some("./local"));

        let git = scan
            .locked
            .iter()
            .find(|item| item.name == "git-pkg")
            .expect("git-pkg");
        assert!(!git.local);
        assert_eq!(
            git.resolved.as_deref(),
            Some("git+https://github.com/example/git-pkg.git#abc123")
        );
    }

    #[test]
    fn parses_composer_lock_with_packagist_and_local_entries() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("composer.lock"),
            r#"{
                "packages": [
                    {
                        "name": "Monolog/Monolog",
                        "version": "v3.14.0",
                        "source": {
                            "type": "git",
                            "url": "https://github.com/Seldaek/monolog.git"
                        },
                        "dist": {
                            "type": "zip",
                            "url": "https://api.github.com/repos/Seldaek/monolog/zipball/abc"
                        },
                        "notification-url": "https://packagist.org/downloads/"
                    },
                    {
                        "name": "local/pkg",
                        "version": "dev-main",
                        "dist": {"type": "path", "url": "packages/local"}
                    },
                    {
                        "name": "custom/pkg",
                        "version": "1.2.3",
                        "source": {
                            "type": "git",
                            "url": "https://example.com/custom.git"
                        },
                        "notification-url": "https://packages.example.com/downloads/"
                    }
                ],
                "packages-dev": [
                    {
                        "name": "phpunit/phpunit",
                        "version": "11.5.0",
                        "notification-url": "https://packagist.org/downloads/"
                    }
                ]
            }"#,
        )
        .expect("composer.lock");

        let scan = scan(
            directory.path(),
            &DirectDependencies {
                composer: direct(&["monolog/monolog", "phpunit/phpunit"]),
                ..DirectDependencies::default()
            },
        );
        assert_eq!(scan.lockfiles.len(), 1);
        assert_eq!(scan.lockfiles[0].path, "composer.lock");
        assert_eq!(scan.lockfiles[0].ecosystem, "composer");
        assert_eq!(scan.lockfiles[0].packages, 4);

        let monolog = scan
            .locked
            .iter()
            .find(|item| item.name == "monolog/monolog")
            .expect("monolog");
        assert_eq!(monolog.version, "v3.14.0");
        assert!(monolog.direct);
        assert!(!monolog.local);
        assert_eq!(
            monolog.resolved.as_deref(),
            Some("https://packagist.org/downloads/")
        );
        assert!(monolog.scope.is_none());

        let local = scan
            .locked
            .iter()
            .find(|item| item.name == "local/pkg")
            .expect("local/pkg");
        assert!(local.local);
        assert_eq!(local.version, "dev-main");
        assert!(!local.direct);

        let custom = scan
            .locked
            .iter()
            .find(|item| item.name == "custom/pkg")
            .expect("custom/pkg");
        assert!(!custom.local);
        assert_eq!(
            custom.resolved.as_deref(),
            Some("https://packages.example.com/downloads/")
        );

        let phpunit = scan
            .locked
            .iter()
            .find(|item| item.name == "phpunit/phpunit")
            .expect("phpunit");
        assert!(phpunit.direct);
        assert_eq!(phpunit.scope, Some(DependencyKind::Development));
    }

    #[test]
    fn reports_unsupported_lockfiles_without_reading_them() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("go.sum"),
            "example.com/mod v1.0.0 h1:abc\n",
        )
        .expect("go.sum");
        let scan = scan(directory.path(), &DirectDependencies::default());
        assert!(scan.locked.is_empty());
        assert_eq!(scan.lockfiles.len(), 1);
        assert_eq!(scan.lockfiles[0].path, "go.sum");
        assert!(scan.lockfiles[0]
            .note
            .as_deref()
            .unwrap_or("")
            .contains("not read"));
    }

    #[test]
    fn reports_empty_supported_lockfiles_with_notes() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("pnpm-lock.yaml"),
            "lockfileVersion: 9\n",
        )
        .expect("pnpm lock");
        std::fs::write(directory.path().join("yarn.lock"), "").expect("yarn lock");
        let scan = scan(directory.path(), &DirectDependencies::default());
        assert!(scan.locked.is_empty());
        assert_eq!(scan.lockfiles.len(), 2);
        assert!(scan.lockfiles.iter().all(|item| item.note.is_some()));
    }

    #[test]
    fn reports_oversized_lockfile_without_parsing_it() {
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join("package-lock.json");
        let file = std::fs::File::create(&path).expect("lockfile");
        file.set_len(MAX_LOCKFILE_BYTES + 1).expect("size");
        let scan = scan(directory.path(), &DirectDependencies::default());
        assert!(scan.locked.is_empty());
        assert_eq!(scan.lockfiles.len(), 1);
        assert!(scan.lockfiles[0]
            .note
            .as_deref()
            .unwrap_or("")
            .contains("read limit"));
    }
}
