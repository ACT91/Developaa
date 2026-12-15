//! Root-level lockfile parsing for resolved dependency versions.
//!
//! Lockfiles are read as metadata only. Developaa does not read dependency
//! directories, contact registries, verify checksums, or claim that a locked
//! package is installed on disk.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::inventory::DependencyKind;

const MAX_LOCKFILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_LOCKED_DEPENDENCIES: usize = 10_000;
const MAX_NESTING: usize = 8;
const MAX_NAME_CHARS: usize = 200;
const MAX_VERSION_CHARS: usize = 100;
const MAX_SOURCE_CHARS: usize = 500;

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

pub fn scan(
    root: &Path,
    npm_direct: &BTreeSet<String>,
    cargo_direct: &BTreeSet<String>,
) -> LockfileScan {
    let mut scan = LockfileScan::default();

    if root.join("package-lock.json").is_file() {
        let (entries, summary) = parse_package_lock(root, npm_direct);
        scan.locked.extend(entries);
        scan.lockfiles.push(summary);
    }
    if root.join("Cargo.lock").is_file() {
        let (entries, summary) = parse_cargo_lock(root, cargo_direct);
        scan.locked.extend(entries);
        scan.lockfiles.push(summary);
    }

    for (path, note) in [
        ("pnpm-lock.yaml", "pnpm lockfiles are not read yet."),
        ("yarn.lock", "Yarn lockfiles are not read yet."),
        ("poetry.lock", "Poetry lockfiles are not read yet."),
        ("Pipfile.lock", "Pipfile.lock is not read yet."),
        ("composer.lock", "Composer lockfiles are not read yet."),
        (
            "go.sum",
            "go.sum records checksums rather than resolved versions; not read.",
        ),
    ] {
        if root.join(path).is_file() {
            scan.lockfiles.push(LockfileSummary {
                path: path.to_string(),
                ecosystem: "other".to_string(),
                packages: 0,
                truncated: false,
                note: Some(note.to_string()),
            });
        }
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
            &direct(&["react", "@types/node"]),
            &BTreeSet::new(),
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
            &direct(&["express", "cookie"]),
            &BTreeSet::new(),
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

        let scan = scan(directory.path(), &BTreeSet::new(), &direct(&["serde"]));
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
    fn reports_unsupported_lockfiles_without_reading_them() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("pnpm-lock.yaml"),
            "lockfileVersion: 9\n",
        )
        .expect("pnpm lock");
        let scan = scan(directory.path(), &BTreeSet::new(), &BTreeSet::new());
        assert!(scan.locked.is_empty());
        assert_eq!(scan.lockfiles.len(), 1);
        assert_eq!(scan.lockfiles[0].path, "pnpm-lock.yaml");
        assert!(scan.lockfiles[0]
            .note
            .as_deref()
            .unwrap_or("")
            .contains("not read"));
    }

    #[test]
    fn reports_oversized_lockfile_without_parsing_it() {
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join("package-lock.json");
        let file = std::fs::File::create(&path).expect("lockfile");
        file.set_len(MAX_LOCKFILE_BYTES + 1).expect("size");
        let scan = scan(directory.path(), &BTreeSet::new(), &BTreeSet::new());
        assert!(scan.locked.is_empty());
        assert_eq!(scan.lockfiles.len(), 1);
        assert!(scan.lockfiles[0]
            .note
            .as_deref()
            .unwrap_or("")
            .contains("read limit"));
    }
}
