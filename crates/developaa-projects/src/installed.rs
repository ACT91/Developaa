//! Explicit local npm installed-state verification.
//!
//! Only direct registry-identified npm entries resolved by
//! `package-lock.json`, `pnpm-lock.yaml`, or `yarn.lock` are checked. The check
//! reads `node_modules/<package>/package.json` metadata on explicit action,
//! performs no network access, writes nothing, and rejects symlinks and
//! platform reparse points while locating package metadata. Direct Cargo,
//! Python (PyPI), and Composer (Packagist) entries are skipped.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::inventory::DependencyKind;
use crate::lockfile::LockedDependency;
use crate::registry::{registry_ecosystem, valid_npm_name};

pub const MAX_INSTALLED_PACKAGES: usize = 200;
const MAX_PACKAGE_JSON_BYTES: u64 = 256 * 1024;
const MAX_TOTAL_READ_BYTES: u64 = 4 * 1024 * 1024;
const MAX_VERSION_CHARS: usize = 100;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum InstalledStatus {
    Match,
    Mismatch,
    Missing,
    Unverified,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledTarget {
    pub name: String,
    pub version: String,
    pub source: String,
    pub scope: Option<DependencyKind>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPackage {
    pub name: String,
    pub resolved_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installed_version: Option<String>,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<DependencyKind>,
    pub status: InstalledStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InstalledReport {
    pub checked_at: String,
    pub checked_packages: usize,
    pub skipped_packages: usize,
    pub truncated: bool,
    pub packages: Vec<InstalledPackage>,
}

#[derive(Debug, Default)]
pub struct PreparedTargets {
    pub targets: Vec<InstalledTarget>,
    pub skipped: usize,
    pub truncated: bool,
}

/// Select direct registry-identified npm entries for an installed-state
/// check.
///
/// Transitive entries, Cargo, Python, Composer, local/git/unconfirmed entries,
/// and entries whose package names fail validation are skipped and counted.
/// Duplicate direct entries of the same package version are merged.
pub fn prepare_targets(locked: &[LockedDependency]) -> PreparedTargets {
    let mut prepared = PreparedTargets::default();
    let mut seen = BTreeSet::new();

    for entry in locked.iter().filter(|entry| entry.direct) {
        if registry_ecosystem(entry) != Some("npm") || !valid_npm_name(&entry.name) {
            prepared.skipped += 1;
            continue;
        }
        let key = (entry.name.to_ascii_lowercase(), entry.version.clone());
        if !seen.insert(key) {
            continue;
        }
        if prepared.targets.len() >= MAX_INSTALLED_PACKAGES {
            prepared.truncated = true;
            continue;
        }
        prepared.targets.push(InstalledTarget {
            name: entry.name.clone(),
            version: entry.version.clone(),
            source: entry.source.clone(),
            scope: entry.scope,
        });
    }

    prepared
}

/// Read bounded `node_modules` metadata for the prepared npm targets.
///
/// The project root is canonicalized, and every path component under
/// `node_modules` is checked without following symlinks or reparse points.
/// Missing metadata is reported separately from mismatched versions and from
/// metadata that could not be safely read or validated.
pub fn inspect(
    root: &Path,
    locked: &[LockedDependency],
    checked_at: String,
) -> Result<InstalledReport, String> {
    let root = root
        .canonicalize()
        .map_err(|error| format!("Could not resolve the project root: {error}"))?;
    let prepared = prepare_targets(locked);
    let node_modules = inspect_dir(&root.join("node_modules"));
    let mut packages = Vec::with_capacity(prepared.targets.len());
    let mut remaining_bytes = MAX_TOTAL_READ_BYTES;
    let mut truncated = prepared.truncated;
    let mut budget_exhausted = false;

    for target in prepared.targets {
        if budget_exhausted {
            packages.push(build_package(target, None, InstalledStatus::Unverified));
            continue;
        }
        let outcome = match node_modules {
            DirState::Missing => MetadataOutcome::Missing,
            DirState::Blocked => MetadataOutcome::Unverified,
            DirState::Directory => inspect_target(&root, &target.name, &mut remaining_bytes),
        };
        let (status, installed_version) = match outcome {
            MetadataOutcome::Missing => (InstalledStatus::Missing, None),
            MetadataOutcome::Unverified => (InstalledStatus::Unverified, None),
            MetadataOutcome::BudgetExceeded => {
                truncated = true;
                budget_exhausted = true;
                (InstalledStatus::Unverified, None)
            }
            MetadataOutcome::Metadata { version } => {
                if version == target.version {
                    (InstalledStatus::Match, Some(version))
                } else {
                    (InstalledStatus::Mismatch, Some(version))
                }
            }
        };
        packages.push(build_package(target, installed_version, status));
    }

    sort_packages(&mut packages);
    Ok(InstalledReport {
        checked_at,
        checked_packages: packages.len(),
        skipped_packages: prepared.skipped,
        truncated,
        packages,
    })
}

fn build_package(
    target: InstalledTarget,
    installed_version: Option<String>,
    status: InstalledStatus,
) -> InstalledPackage {
    InstalledPackage {
        name: target.name,
        resolved_version: target.version,
        installed_version,
        source: target.source,
        scope: target.scope,
        status,
    }
}

/// Order packages for display: mismatches, missing metadata, and unverified
/// entries first, then matches. Ties sort by package name and version.
pub fn sort_packages(packages: &mut [InstalledPackage]) {
    packages.sort_by(|left, right| {
        status_rank(left.status)
            .cmp(&status_rank(right.status))
            .then_with(|| {
                left.name
                    .to_ascii_lowercase()
                    .cmp(&right.name.to_ascii_lowercase())
            })
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.resolved_version.cmp(&right.resolved_version))
            .then_with(|| left.source.cmp(&right.source))
    });
}

fn status_rank(status: InstalledStatus) -> u8 {
    match status {
        InstalledStatus::Mismatch => 0,
        InstalledStatus::Missing => 1,
        InstalledStatus::Unverified => 2,
        InstalledStatus::Match => 3,
    }
}

enum DirState {
    Missing,
    Blocked,
    Directory,
}

fn inspect_dir(path: &Path) -> DirState {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => DirState::Missing,
        Err(_) => DirState::Blocked,
        Ok(metadata) => {
            if is_link_or_reparse(&metadata) || !metadata.is_dir() {
                DirState::Blocked
            } else {
                DirState::Directory
            }
        }
    }
}

enum MetadataOutcome {
    Missing,
    Unverified,
    BudgetExceeded,
    Metadata { version: String },
}

fn inspect_target(root: &Path, package: &str, remaining_bytes: &mut u64) -> MetadataOutcome {
    if !valid_npm_name(package) {
        return MetadataOutcome::Unverified;
    }
    let segments: Vec<&str> = if let Some(rest) = package.strip_prefix('@') {
        match rest.split_once('/') {
            Some((scope, leaf)) => vec![&package[..=scope.len()], leaf],
            None => return MetadataOutcome::Unverified,
        }
    } else {
        vec![package]
    };
    let mut directory = root.join("node_modules");
    for segment in &segments {
        directory.push(segment);
        match inspect_dir(&directory) {
            DirState::Missing => return MetadataOutcome::Missing,
            DirState::Blocked => return MetadataOutcome::Unverified,
            DirState::Directory => {}
        }
    }

    let manifest = directory.join("package.json");
    let metadata = match fs::symlink_metadata(&manifest) {
        Err(error) if error.kind() == ErrorKind::NotFound => return MetadataOutcome::Missing,
        Err(_) => return MetadataOutcome::Unverified,
        Ok(metadata) => metadata,
    };
    if is_link_or_reparse(&metadata) || !metadata.is_file() {
        return MetadataOutcome::Unverified;
    }
    if metadata.len() > MAX_PACKAGE_JSON_BYTES {
        return MetadataOutcome::Unverified;
    }
    if metadata.len() > *remaining_bytes {
        *remaining_bytes = 0;
        return MetadataOutcome::BudgetExceeded;
    }
    match manifest.canonicalize() {
        Ok(canonical) if canonical.starts_with(root) => {}
        _ => return MetadataOutcome::Unverified,
    }
    let Ok(file) = File::open(&manifest) else {
        return MetadataOutcome::Unverified;
    };
    let mut bytes = Vec::new();
    if file
        .take(MAX_PACKAGE_JSON_BYTES + 1)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return MetadataOutcome::Unverified;
    }
    if bytes.len() as u64 > MAX_PACKAGE_JSON_BYTES {
        return MetadataOutcome::Unverified;
    }
    let read_bytes = bytes.len() as u64;
    if read_bytes > *remaining_bytes {
        *remaining_bytes = 0;
        return MetadataOutcome::BudgetExceeded;
    }
    *remaining_bytes -= read_bytes;
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return MetadataOutcome::Unverified;
    };
    let Some(name) = value.get("name").and_then(Value::as_str) else {
        return MetadataOutcome::Unverified;
    };
    let Some(version) = value.get("version").and_then(Value::as_str) else {
        return MetadataOutcome::Unverified;
    };
    if name != package || !valid_installed_version(version) {
        return MetadataOutcome::Unverified;
    }
    MetadataOutcome::Metadata {
        version: version.to_string(),
    }
}

fn valid_installed_version(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_VERSION_CHARS
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+' | b'_'))
}

#[cfg(windows)]
fn is_link_or_reparse(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_type().is_symlink()
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_link_or_reparse(metadata: &fs::Metadata) -> bool {
    metadata.file_type().is_symlink()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[cfg(windows)]
    use std::process::Command;

    fn npm_entry(name: &str, version: &str) -> LockedDependency {
        let leaf = name.rsplit('/').next().unwrap_or(name);
        LockedDependency {
            name: name.to_string(),
            version: version.to_string(),
            source: "package-lock.json".to_string(),
            direct: true,
            local: false,
            resolved: Some(format!(
                "https://registry.npmjs.org/{name}/-/{leaf}-{version}.tgz"
            )),
            scope: None,
        }
    }

    fn cargo_entry(name: &str, version: &str) -> LockedDependency {
        LockedDependency {
            name: name.to_string(),
            version: version.to_string(),
            source: "Cargo.lock".to_string(),
            direct: true,
            local: false,
            resolved: Some("registry+https://github.com/rust-lang/crates.io-index".to_string()),
            scope: None,
        }
    }

    fn write_package(root: &Path, name: &str, value: Value) {
        let directory = root.join("node_modules").join(name);
        fs::create_dir_all(&directory).expect("create package directory");
        fs::write(
            directory.join("package.json"),
            serde_json::to_vec(&value).expect("serialize package.json"),
        )
        .expect("write package.json");
    }

    #[test]
    fn prepares_only_direct_registry_npm_packages() {
        let mut transitive = npm_entry("transitive", "1.0.0");
        transitive.direct = false;
        let mut local = npm_entry("local-package", "1.0.0");
        local.resolved = Some("file:../local-package".to_string());
        let mut unresolved = npm_entry("unresolved", "1.0.0");
        unresolved.resolved = None;
        let mut unsafe_name = npm_entry("safe", "1.0.0");
        unsafe_name.name = "../escape".to_string();
        let pypi_entry = LockedDependency {
            name: "requests".to_string(),
            version: "2.31.0".to_string(),
            source: "poetry.lock".to_string(),
            direct: true,
            local: false,
            resolved: None,
            scope: None,
        };
        let composer_entry = LockedDependency {
            name: "monolog/monolog".to_string(),
            version: "3.14.0".to_string(),
            source: "composer.lock".to_string(),
            direct: true,
            local: false,
            resolved: Some("https://packagist.org/downloads/".to_string()),
            scope: None,
        };

        let prepared = prepare_targets(&[
            npm_entry("react", "18.3.1"),
            npm_entry("react", "18.3.1"),
            npm_entry("@types/node", "20.11.30"),
            cargo_entry("serde", "1.0.210"),
            pypi_entry,
            composer_entry,
            transitive,
            local,
            unresolved,
            unsafe_name,
        ]);

        assert_eq!(prepared.targets.len(), 2);
        assert_eq!(prepared.skipped, 6);
        assert!(!prepared.truncated);
        assert!(prepared
            .targets
            .iter()
            .any(|item| item.name == "react" && item.version == "18.3.1"));
        assert!(prepared
            .targets
            .iter()
            .any(|item| item.name == "@types/node" && item.version == "20.11.30"));
    }

    #[test]
    fn prepares_pnpm_and_yarn_registry_targets() {
        let pnpm = LockedDependency {
            name: "react".to_string(),
            version: "18.3.1".to_string(),
            source: "pnpm-lock.yaml".to_string(),
            direct: true,
            local: false,
            resolved: None,
            scope: None,
        };
        let yarn = LockedDependency {
            name: "vite".to_string(),
            version: "5.4.0".to_string(),
            source: "yarn.lock".to_string(),
            direct: true,
            local: false,
            resolved: Some("vite@npm:5.4.0".to_string()),
            scope: None,
        };
        let mut custom = npm_entry("custom", "1.0.0");
        custom.source = "yarn.lock".to_string();
        custom.resolved = Some("custom@https://github.com/example/custom.git#abc".to_string());
        let prepared = prepare_targets(&[pnpm, yarn, custom]);
        assert_eq!(prepared.targets.len(), 2);
        assert_eq!(prepared.skipped, 1);
        assert!(prepared
            .targets
            .iter()
            .any(|item| item.name == "react" && item.source == "pnpm-lock.yaml"));
        assert!(prepared
            .targets
            .iter()
            .any(|item| item.name == "vite" && item.source == "yarn.lock"));
    }

    #[test]
    fn caps_the_number_of_prepared_targets() {
        let entries: Vec<_> = (0..=MAX_INSTALLED_PACKAGES)
            .map(|index| npm_entry(&format!("package{index}"), "1.0.0"))
            .collect();
        let prepared = prepare_targets(&entries);
        assert_eq!(prepared.targets.len(), MAX_INSTALLED_PACKAGES);
        assert!(prepared.truncated);
        assert_eq!(prepared.skipped, 0);
    }

    #[test]
    fn reports_match_mismatch_missing_and_unverified_metadata() {
        let directory = tempfile::tempdir().expect("temp dir");
        let root = directory.path();
        write_package(root, "react", json!({"name": "react", "version": "18.3.1"}));
        write_package(
            root,
            "@types/node",
            json!({"name": "@types/node", "version": "20.0.0"}),
        );
        write_package(
            root,
            "wrong-name",
            json!({"name": "other", "version": "1.0.0"}),
        );
        write_package(
            root,
            "bad-version",
            json!({"name": "bad-version", "version": "../1.0.0"}),
        );
        write_package(root, "bad-json", json!({"name": "bad-json"}));
        fs::write(
            root.join("node_modules/bad-json/package.json"),
            b"{not json",
        )
        .expect("write invalid json");
        let huge = json!({
            "name": "huge",
            "version": "1.0.0",
            "description": "x".repeat((MAX_PACKAGE_JSON_BYTES as usize) + 1),
        });
        write_package(root, "huge", huge);

        let report = inspect(
            root,
            &[
                npm_entry("react", "18.3.1"),
                npm_entry("@types/node", "20.11.30"),
                npm_entry("missing", "1.0.0"),
                npm_entry("wrong-name", "1.0.0"),
                npm_entry("bad-version", "1.0.0"),
                npm_entry("bad-json", "1.0.0"),
                npm_entry("huge", "1.0.0"),
                cargo_entry("serde", "1.0.210"),
            ],
            "2026-12-19T00:00:00Z".to_string(),
        )
        .expect("inspect installed state");

        assert_eq!(report.checked_at, "2026-12-19T00:00:00Z");
        assert_eq!(report.checked_packages, 7);
        assert_eq!(report.skipped_packages, 1);
        assert!(!report.truncated);
        let status = |name: &str| {
            report
                .packages
                .iter()
                .find(|item| item.name == name)
                .map(|item| (item.status, item.installed_version.as_deref()))
                .expect("package result")
        };
        assert_eq!(status("react"), (InstalledStatus::Match, Some("18.3.1")));
        assert_eq!(
            status("@types/node"),
            (InstalledStatus::Mismatch, Some("20.0.0"))
        );
        assert_eq!(status("missing"), (InstalledStatus::Missing, None));
        assert_eq!(status("wrong-name"), (InstalledStatus::Unverified, None));
        assert_eq!(status("bad-version"), (InstalledStatus::Unverified, None));
        assert_eq!(status("bad-json"), (InstalledStatus::Unverified, None));
        assert_eq!(status("huge"), (InstalledStatus::Unverified, None));
    }

    #[test]
    fn reports_missing_when_node_modules_is_absent() {
        let directory = tempfile::tempdir().expect("temp dir");
        let report = inspect(
            directory.path(),
            &[npm_entry("react", "18.3.1")],
            "2026-12-19T00:00:00Z".to_string(),
        )
        .expect("inspect installed state");
        assert_eq!(report.packages.len(), 1);
        assert_eq!(report.packages[0].status, InstalledStatus::Missing);
        assert_eq!(report.packages[0].installed_version, None);
    }

    #[test]
    fn rejects_symlinked_package_directories() {
        let root_dir = tempfile::tempdir().expect("project dir");
        let outside_dir = tempfile::tempdir().expect("outside dir");
        let root = root_dir.path();
        fs::create_dir_all(root.join("node_modules")).expect("create node_modules");
        write_package(
            outside_dir.path(),
            "react",
            json!({"name": "react", "version": "18.3.1"}),
        );
        create_directory_link(
            &root.join("node_modules").join("react"),
            &outside_dir.path().join("node_modules").join("react"),
        )
        .expect("create directory link");

        let report = inspect(
            root,
            &[npm_entry("react", "18.3.1")],
            "2026-12-19T00:00:00Z".to_string(),
        )
        .expect("inspect installed state");
        assert_eq!(report.packages[0].status, InstalledStatus::Unverified);
        assert_eq!(report.packages[0].installed_version, None);
    }

    #[test]
    fn rejects_symlinked_node_modules_directory() {
        let root_dir = tempfile::tempdir().expect("project dir");
        let outside_dir = tempfile::tempdir().expect("outside dir");
        let root = root_dir.path();
        write_package(
            outside_dir.path(),
            "react",
            json!({"name": "react", "version": "18.3.1"}),
        );
        create_directory_link(
            &root.join("node_modules"),
            &outside_dir.path().join("node_modules"),
        )
        .expect("create directory link");

        let report = inspect(
            root,
            &[npm_entry("react", "18.3.1")],
            "2026-12-19T00:00:00Z".to_string(),
        )
        .expect("inspect installed state");
        assert_eq!(report.packages[0].status, InstalledStatus::Unverified);
        assert_eq!(report.packages[0].installed_version, None);
    }

    #[test]
    fn reports_truncated_when_total_read_budget_is_exhausted() {
        let directory = tempfile::tempdir().expect("temp dir");
        let root = directory.path();
        let padding = "x".repeat(250 * 1024);
        let entries: Vec<_> = (0..18)
            .map(|index| npm_entry(&format!("package{index}"), "1.0.0"))
            .collect();
        for (index, _) in entries.iter().enumerate() {
            write_package(
                root,
                &format!("package{index}"),
                json!({
                    "name": format!("package{index}"),
                    "version": "1.0.0",
                    "description": padding,
                }),
            );
        }

        let report = inspect(root, &entries, "2026-12-19T00:00:00Z".to_string())
            .expect("inspect installed state");
        assert!(report.truncated);
        assert!(report
            .packages
            .iter()
            .any(|item| item.status == InstalledStatus::Unverified));
        assert!(report
            .packages
            .iter()
            .any(|item| item.status == InstalledStatus::Match));
    }

    #[test]
    fn sorts_problem_statuses_before_matches() {
        let mut packages = vec![
            build_package(
                InstalledTarget {
                    name: "zeta".to_string(),
                    version: "2.0.0".to_string(),
                    source: "package-lock.json".to_string(),
                    scope: None,
                },
                Some("2.0.0".to_string()),
                InstalledStatus::Match,
            ),
            build_package(
                InstalledTarget {
                    name: "beta".to_string(),
                    version: "1.0.0".to_string(),
                    source: "package-lock.json".to_string(),
                    scope: None,
                },
                Some("2.0.0".to_string()),
                InstalledStatus::Mismatch,
            ),
            build_package(
                InstalledTarget {
                    name: "alpha".to_string(),
                    version: "1.0.0".to_string(),
                    source: "package-lock.json".to_string(),
                    scope: None,
                },
                None,
                InstalledStatus::Missing,
            ),
            build_package(
                InstalledTarget {
                    name: "gamma".to_string(),
                    version: "1.0.0".to_string(),
                    source: "package-lock.json".to_string(),
                    scope: None,
                },
                None,
                InstalledStatus::Unverified,
            ),
        ];
        sort_packages(&mut packages);
        let order: Vec<_> = packages
            .iter()
            .map(|item| (item.name.as_str(), item.status))
            .collect();
        assert_eq!(
            order,
            vec![
                ("beta", InstalledStatus::Mismatch),
                ("alpha", InstalledStatus::Missing),
                ("gamma", InstalledStatus::Unverified),
                ("zeta", InstalledStatus::Match),
            ]
        );
    }

    #[cfg(unix)]
    fn create_directory_link(link: &Path, target: &Path) -> std::result::Result<(), String> {
        std::os::unix::fs::symlink(target, link).map_err(|error| error.to_string())
    }

    #[cfg(windows)]
    fn create_directory_link(link: &Path, target: &Path) -> std::result::Result<(), String> {
        let output = Command::new("cmd.exe")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(link)
            .arg(target)
            .output()
            .map_err(|error| format!("could not create directory junction: {error}"))?;
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).into_owned())
        }
    }
}
