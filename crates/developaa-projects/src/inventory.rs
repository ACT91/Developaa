use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::lockfile::{self, DirectDependencies, LockedDependency, LockfileSummary};
use crate::registry::{pypi_normalize, valid_pypi_name};

const MAX_MANIFEST_BYTES: u64 = 512 * 1024;
const MAX_DEPENDENCIES: usize = 5_000;
const MAX_REQUIREMENT_CHARS: usize = 300;

/// Scope of a declared dependency.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum DependencyKind {
    Runtime,
    Development,
    Build,
    Peer,
    Optional,
}

impl DependencyKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DependencyKind::Runtime => "runtime",
            DependencyKind::Development => "development",
            DependencyKind::Build => "build",
            DependencyKind::Peer => "peer",
            DependencyKind::Optional => "optional",
        }
    }
}

/// A dependency declared directly in a supported project manifest.
///
/// `requirement` is the constraint exactly as declared. The declaration list
/// does not resolve transitive packages, installed versions, or registries;
/// resolved lockfile entries are reported separately.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Dependency {
    pub name: String,
    pub requirement: String,
    pub kind: DependencyKind,
    pub manifest: String,
}

/// Explicit coverage limits for a dependency inventory.
///
/// The collector only reads supported manifest and lockfile files directly in
/// the project root. This metadata states which ecosystems were inspected and
/// which known ecosystems or workspace scopes were skipped so callers never
/// imply monorepo-wide coverage.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InventoryCoverage {
    /// True when only files directly in the project root were read.
    pub root_only: bool,
    /// Ecosystems with at least one supported root manifest, in fixed order.
    pub checked_ecosystems: Vec<String>,
    /// Root ecosystem manifests that are present but not parsed.
    pub skipped_ecosystems: Vec<String>,
    /// Known nested or workspace scopes that were not read.
    pub skipped_scopes: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DependencyInventory {
    pub dependencies: Vec<Dependency>,
    /// Resolved versions found in supported root-level lockfiles.
    pub locked: Vec<LockedDependency>,
    /// Every recognized lockfile at the project root, including unsupported
    /// formats reported with a note.
    pub lockfiles: Vec<LockfileSummary>,
    /// Manifests that contributed at least one dependency.
    pub manifests: Vec<String>,
    /// True when a safety limit was reached. Applies to declarations and
    /// resolved entries.
    pub truncated: bool,
    /// Which ecosystems and scopes were checked or skipped.
    pub coverage: InventoryCoverage,
}

/// Read the direct dependency declarations and resolved versions for a
/// project root.
///
/// The collector inspects manifest files and recognized lockfiles at the
/// project root. It never reads source files, environment files, dependency
/// directories such as `node_modules`, or registry metadata.
pub fn dependency_inventory(root: &Path) -> DependencyInventory {
    let mut builder = Builder::default();
    let mut manifests = Vec::new();

    if parse_package_json(root, &mut builder) {
        manifests.push("package.json".to_string());
    }
    if parse_cargo_toml(root, &mut builder) {
        manifests.push("Cargo.toml".to_string());
    }
    if parse_pyproject_toml(root, &mut builder) {
        manifests.push("pyproject.toml".to_string());
    }
    if parse_requirements_txt(root, &mut builder) {
        manifests.push("requirements.txt".to_string());
    }
    if parse_pipfile(root, &mut builder) {
        manifests.push("Pipfile".to_string());
    }
    if parse_go_mod(root, &mut builder) {
        manifests.push("go.mod".to_string());
    }
    if parse_composer_json(root, &mut builder) {
        manifests.push("composer.json".to_string());
    }

    builder
        .dependencies
        .sort_by(|left, right| match left.manifest.cmp(&right.manifest) {
            Ordering::Equal => match left.kind.cmp(&right.kind) {
                Ordering::Equal => match left
                    .name
                    .to_ascii_lowercase()
                    .cmp(&right.name.to_ascii_lowercase())
                {
                    Ordering::Equal => left.requirement.cmp(&right.requirement),
                    order => order,
                },
                order => order,
            },
            order => order,
        });
    builder.dependencies.dedup_by(|left, right| {
        left.manifest == right.manifest
            && left.name == right.name
            && left.kind == right.kind
            && left.requirement == right.requirement
    });

    let npm_direct: BTreeSet<String> = builder
        .dependencies
        .iter()
        .filter(|dependency| dependency.manifest == "package.json")
        .map(|dependency| dependency.name.clone())
        .collect();
    let cargo_direct: BTreeSet<String> = builder
        .dependencies
        .iter()
        .filter(|dependency| dependency.manifest == "Cargo.toml")
        .map(|dependency| dependency.name.clone())
        .collect();
    let python_direct: BTreeSet<String> = builder
        .dependencies
        .iter()
        .filter(|dependency| {
            matches!(
                dependency.manifest.as_str(),
                "pyproject.toml" | "requirements.txt" | "Pipfile"
            ) && valid_pypi_name(&dependency.name)
        })
        .map(|dependency| pypi_normalize(&dependency.name))
        .collect();
    let composer_direct: BTreeSet<String> = builder
        .dependencies
        .iter()
        .filter(|dependency| dependency.manifest == "composer.json")
        .map(|dependency| dependency.name.trim().to_ascii_lowercase())
        .collect();
    let direct = DirectDependencies {
        npm: npm_direct,
        cargo: cargo_direct,
        python: python_direct,
        composer: composer_direct,
    };
    let scan = lockfile::scan(root, &direct);
    let truncated = builder.truncated || scan.lockfiles.iter().any(|item| item.truncated);

    DependencyInventory {
        dependencies: builder.dependencies,
        locked: scan.locked,
        lockfiles: scan.lockfiles,
        manifests,
        truncated,
        coverage: collect_coverage(root),
    }
}

fn collect_coverage(root: &Path) -> InventoryCoverage {
    let exists = |name: &str| root.join(name).is_file();
    let mut checked_ecosystems = Vec::new();
    if exists("package.json") {
        checked_ecosystems.push("npm".to_string());
    }
    if exists("Cargo.toml") {
        checked_ecosystems.push("cargo".to_string());
    }
    if exists("pyproject.toml") || exists("requirements.txt") || exists("Pipfile") {
        checked_ecosystems.push("python".to_string());
    }
    if exists("go.mod") {
        checked_ecosystems.push("go".to_string());
    }
    if exists("composer.json") {
        checked_ecosystems.push("composer".to_string());
    }

    let mut skipped_ecosystems = Vec::new();
    for (manifest, ecosystem) in [
        ("pom.xml", "Maven (pom.xml)"),
        ("build.gradle", "Gradle (build.gradle)"),
        ("build.gradle.kts", "Gradle (build.gradle.kts)"),
        ("Gemfile", "Bundler (Gemfile)"),
    ] {
        if exists(manifest) {
            skipped_ecosystems.push(ecosystem.to_string());
        }
    }

    let mut skipped_scopes = vec!["Nested manifests below the project root".to_string()];
    if read_manifest(&root.join("package.json"))
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| value.get("workspaces").cloned())
        .is_some()
    {
        skipped_scopes.push("npm/yarn workspace packages".to_string());
    }
    if exists("pnpm-workspace.yaml") {
        skipped_scopes.push("pnpm workspace packages".to_string());
    }
    if read_manifest(&root.join("Cargo.toml"))
        .and_then(|text| toml::from_str::<toml::Value>(&text).ok())
        .and_then(|value| value.get("workspace").cloned())
        .and_then(|workspace| workspace.get("members").cloned())
        .is_some()
    {
        skipped_scopes.push("Cargo workspace members".to_string());
    }
    if exists("go.work") {
        skipped_scopes.push("Go workspace modules".to_string());
    }

    InventoryCoverage {
        root_only: true,
        checked_ecosystems,
        skipped_ecosystems,
        skipped_scopes,
    }
}

#[derive(Default)]
struct Builder {
    dependencies: Vec<Dependency>,
    truncated: bool,
}

impl Builder {
    fn push(
        &mut self,
        name: &str,
        requirement: &str,
        kind: DependencyKind,
        manifest: &str,
    ) -> bool {
        let name = name.trim();
        if name.is_empty() || name.len() > 200 {
            return false;
        }
        if self.dependencies.len() >= MAX_DEPENDENCIES {
            self.truncated = true;
            return false;
        }
        let requirement = if requirement.trim().is_empty() {
            "unspecified".to_string()
        } else {
            requirement
                .trim()
                .chars()
                .take(MAX_REQUIREMENT_CHARS)
                .collect()
        };
        self.dependencies.push(Dependency {
            name: name.to_string(),
            requirement,
            kind,
            manifest: manifest.to_string(),
        });
        true
    }
}

fn read_manifest(path: &Path) -> Option<String> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_MANIFEST_BYTES {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn parse_package_json(root: &Path, builder: &mut Builder) -> bool {
    let Some(text) = read_manifest(&root.join("package.json")) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    let mut found = false;
    for (field, kind) in [
        ("dependencies", DependencyKind::Runtime),
        ("devDependencies", DependencyKind::Development),
        ("peerDependencies", DependencyKind::Peer),
        ("optionalDependencies", DependencyKind::Optional),
    ] {
        let Some(entries) = value.get(field).and_then(serde_json::Value::as_object) else {
            continue;
        };
        for (name, requirement) in entries {
            let requirement = requirement
                .as_str()
                .map(str::to_string)
                .or_else(|| serde_json::to_string(requirement).ok())
                .unwrap_or_else(|| "unspecified".to_string());
            builder.push(name, &requirement, kind, "package.json");
            found = true;
        }
    }
    found
}

fn parse_cargo_toml(root: &Path, builder: &mut Builder) -> bool {
    let Some(text) = read_manifest(&root.join("Cargo.toml")) else {
        return false;
    };
    let Ok(value) = toml::from_str::<toml::Value>(&text) else {
        return false;
    };

    let mut found = false;
    for (field, kind) in [
        ("dependencies", DependencyKind::Runtime),
        ("dev-dependencies", DependencyKind::Development),
        ("build-dependencies", DependencyKind::Build),
    ] {
        if let Some(table) = value.get(field).and_then(toml::Value::as_table) {
            found |= collect_cargo_table(table, kind, "Cargo.toml", builder);
        }
    }

    if let Some(workspace) = value.get("workspace").and_then(toml::Value::as_table) {
        if let Some(table) = workspace
            .get("dependencies")
            .and_then(toml::Value::as_table)
        {
            found |= collect_cargo_table(table, DependencyKind::Runtime, "Cargo.toml", builder);
        }
    }

    if let Some(targets) = value.get("target").and_then(toml::Value::as_table) {
        for target in targets.values() {
            let Some(table) = target.as_table() else {
                continue;
            };
            for (field, kind) in [
                ("dependencies", DependencyKind::Runtime),
                ("dev-dependencies", DependencyKind::Development),
                ("build-dependencies", DependencyKind::Build),
            ] {
                if let Some(entries) = table.get(field).and_then(toml::Value::as_table) {
                    found |= collect_cargo_table(entries, kind, "Cargo.toml", builder);
                }
            }
        }
    }

    found
}

fn collect_cargo_table(
    table: &toml::map::Map<String, toml::Value>,
    kind: DependencyKind,
    manifest: &str,
    builder: &mut Builder,
) -> bool {
    let mut found = false;
    for (name, spec) in table {
        let Some(requirement) = cargo_requirement(spec) else {
            continue;
        };
        builder.push(name, &requirement, kind, manifest);
        found = true;
    }
    found
}

fn cargo_requirement(spec: &toml::Value) -> Option<String> {
    match spec {
        toml::Value::String(version) => Some(version.clone()),
        toml::Value::Table(map) => {
            if map.get("workspace").and_then(toml::Value::as_bool) == Some(true) {
                return Some("workspace".to_string());
            }
            let mut parts = Vec::new();
            if let Some(package) = map.get("package").and_then(toml::Value::as_str) {
                parts.push(format!("package {package}"));
            }
            if let Some(version) = map.get("version").and_then(toml::Value::as_str) {
                parts.push(format!("version {version}"));
            }
            if let Some(path) = map.get("path").and_then(toml::Value::as_str) {
                parts.push(format!("path {path}"));
            }
            if let Some(git) = map.get("git").and_then(toml::Value::as_str) {
                parts.push(format!("git {git}"));
            }
            for field in ["branch", "tag", "rev"] {
                if let Some(value) = map.get(field).and_then(toml::Value::as_str) {
                    parts.push(format!("{field} {value}"));
                }
            }
            if parts.is_empty() {
                Some("unspecified".to_string())
            } else {
                Some(parts.join(", "))
            }
        }
        _ => None,
    }
}

fn parse_pyproject_toml(root: &Path, builder: &mut Builder) -> bool {
    let Some(text) = read_manifest(&root.join("pyproject.toml")) else {
        return false;
    };
    let Ok(value) = toml::from_str::<toml::Value>(&text) else {
        return false;
    };

    let mut found = false;
    if let Some(project) = value.get("project").and_then(toml::Value::as_table) {
        if let Some(entries) = project.get("dependencies").and_then(toml::Value::as_array) {
            found |= collect_python_requirements(
                entries,
                DependencyKind::Runtime,
                "pyproject.toml",
                builder,
            );
        }
        if let Some(groups) = project
            .get("optional-dependencies")
            .and_then(toml::Value::as_table)
        {
            for (group, entries) in groups {
                let Some(entries) = entries.as_array() else {
                    continue;
                };
                found |= collect_python_requirements(
                    entries,
                    python_group_kind(group),
                    "pyproject.toml",
                    builder,
                );
            }
        }
    }

    if let Some(groups) = value
        .get("dependency-groups")
        .and_then(toml::Value::as_table)
    {
        for (group, entries) in groups {
            let Some(entries) = entries.as_array() else {
                continue;
            };
            found |= collect_python_requirements(
                entries,
                python_group_kind(group),
                "pyproject.toml",
                builder,
            );
        }
    }

    if let Some(tool) = value.get("tool").and_then(toml::Value::as_table) {
        if let Some(poetry) = tool.get("poetry").and_then(toml::Value::as_table) {
            if let Some(table) = poetry.get("dependencies").and_then(toml::Value::as_table) {
                found |=
                    collect_poetry_table(table, DependencyKind::Runtime, "pyproject.toml", builder);
            }
            if let Some(table) = poetry
                .get("dev-dependencies")
                .and_then(toml::Value::as_table)
            {
                found |= collect_poetry_table(
                    table,
                    DependencyKind::Development,
                    "pyproject.toml",
                    builder,
                );
            }
            if let Some(groups) = poetry.get("group").and_then(toml::Value::as_table) {
                for (group, definition) in groups {
                    let Some(table) = definition
                        .get("dependencies")
                        .and_then(toml::Value::as_table)
                    else {
                        continue;
                    };
                    found |= collect_poetry_table(
                        table,
                        python_group_kind(group),
                        "pyproject.toml",
                        builder,
                    );
                }
            }
        }

        if let Some(pdm) = tool.get("pdm").and_then(toml::Value::as_table) {
            if let Some(groups) = pdm.get("dev-dependencies").and_then(toml::Value::as_table) {
                for entries in groups.values() {
                    let Some(entries) = entries.as_array() else {
                        continue;
                    };
                    found |= collect_python_requirements(
                        entries,
                        DependencyKind::Development,
                        "pyproject.toml",
                        builder,
                    );
                }
            }
        }
    }

    found
}

fn parse_requirements_txt(root: &Path, builder: &mut Builder) -> bool {
    let Some(text) = read_manifest(&root.join("requirements.txt")) else {
        return false;
    };
    let mut found = false;
    for raw in text.lines() {
        let line = raw.split(" #").next().unwrap_or(raw).trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('-') {
            continue;
        }
        let Some((name, requirement)) = split_python_requirement(line) else {
            continue;
        };
        builder.push(
            &name,
            &requirement,
            DependencyKind::Runtime,
            "requirements.txt",
        );
        found = true;
    }
    found
}

fn parse_pipfile(root: &Path, builder: &mut Builder) -> bool {
    let Some(text) = read_manifest(&root.join("Pipfile")) else {
        return false;
    };
    let Ok(value) = toml::from_str::<toml::Value>(&text) else {
        return false;
    };
    let mut found = false;
    for (field, kind) in [
        ("packages", DependencyKind::Runtime),
        ("dev-packages", DependencyKind::Development),
    ] {
        if let Some(table) = value.get(field).and_then(toml::Value::as_table) {
            found |= collect_poetry_table(table, kind, "Pipfile", builder);
        }
    }
    found
}

fn parse_go_mod(root: &Path, builder: &mut Builder) -> bool {
    let Some(text) = read_manifest(&root.join("go.mod")) else {
        return false;
    };
    let mut in_require_block = false;
    let mut found = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with("require (") {
            in_require_block = true;
            continue;
        }
        if in_require_block && line == ")" {
            in_require_block = false;
            continue;
        }
        let spec = if let Some(rest) = line.strip_prefix("require ") {
            Some(rest)
        } else if in_require_block {
            Some(line)
        } else {
            None
        };
        let Some(spec) = spec else {
            continue;
        };
        let spec = spec.split("//").next().unwrap_or(spec).trim();
        let mut parts = spec.split_whitespace();
        let (Some(name), Some(version)) = (parts.next(), parts.next()) else {
            continue;
        };
        if name.is_empty() || version.is_empty() {
            continue;
        }
        builder.push(name, version, DependencyKind::Runtime, "go.mod");
        found = true;
    }
    found
}

fn parse_composer_json(root: &Path, builder: &mut Builder) -> bool {
    let Some(text) = read_manifest(&root.join("composer.json")) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    let mut found = false;
    for (field, kind) in [
        ("require", DependencyKind::Runtime),
        ("require-dev", DependencyKind::Development),
    ] {
        let Some(entries) = value.get(field).and_then(serde_json::Value::as_object) else {
            continue;
        };
        for (name, requirement) in entries {
            if is_composer_platform(name) {
                continue;
            }
            let requirement = requirement
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| "unspecified".to_string());
            builder.push(name, &requirement, kind, "composer.json");
            found = true;
        }
    }
    found
}

fn is_composer_platform(name: &str) -> bool {
    matches!(
        name,
        "php" | "hhvm" | "composer-plugin-api" | "composer-runtime-api"
    ) || name.starts_with("ext-")
        || name.starts_with("lib-")
}

fn collect_python_requirements(
    entries: &[toml::Value],
    kind: DependencyKind,
    manifest: &str,
    builder: &mut Builder,
) -> bool {
    let mut found = false;
    for entry in entries {
        let Some(spec) = entry.as_str() else {
            continue;
        };
        let Some((name, requirement)) = split_python_requirement(spec) else {
            continue;
        };
        builder.push(&name, &requirement, kind, manifest);
        found = true;
    }
    found
}

fn collect_poetry_table(
    table: &toml::map::Map<String, toml::Value>,
    kind: DependencyKind,
    manifest: &str,
    builder: &mut Builder,
) -> bool {
    let mut found = false;
    for (name, spec) in table {
        if name == "python" {
            continue;
        }
        let requirement = poetry_requirement(spec);
        builder.push(name, &requirement, kind, manifest);
        found = true;
    }
    found
}

fn poetry_requirement(spec: &toml::Value) -> String {
    match spec {
        toml::Value::String(version) => version.clone(),
        toml::Value::Table(map) => {
            let mut parts = Vec::new();
            for field in ["version", "git", "path", "url"] {
                if let Some(value) = map.get(field).and_then(toml::Value::as_str) {
                    parts.push(format!("{field} {value}"));
                }
            }
            if parts.is_empty() {
                "unspecified".to_string()
            } else {
                parts.join(", ")
            }
        }
        _ => "unspecified".to_string(),
    }
}

fn python_group_kind(group: &str) -> DependencyKind {
    let name = group.to_ascii_lowercase();
    if name.contains("dev") || name.contains("test") || name.contains("lint") {
        DependencyKind::Development
    } else {
        DependencyKind::Optional
    }
}

fn split_python_requirement(spec: &str) -> Option<(String, String)> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }
    let end = trimmed
        .find(|character: char| {
            character.is_whitespace()
                || matches!(
                    character,
                    '<' | '>' | '=' | '!' | '~' | '[' | '(' | ';' | '@' | ','
                )
        })
        .unwrap_or(trimmed.len());
    let name = trimmed[..end].trim();
    if name.is_empty() {
        return None;
    }
    let requirement = trimmed[end..].trim();
    Some((
        name.to_string(),
        if requirement.is_empty() {
            "unspecified".to_string()
        } else {
            requirement.to_string()
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_node_cargo_and_python_declarations() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("package.json"),
            r#"{
                "dependencies": {"react": "^18.3.0", "@types/node": "22.0.0"},
                "devDependencies": {"typescript": "5.6.0"},
                "peerDependencies": {"react-dom": ">=18"},
                "optionalDependencies": {"fsevents": "2.3.3"}
            }"#,
        )
        .expect("package.json");
        std::fs::write(
            directory.path().join("Cargo.toml"),
            "[package]\nname = \"demo\"\n\n[dependencies]\nserde = { version = \"1.0\", features = [\"derive\"] }\n\n[dev-dependencies]\ntempfile = \"3\"\n",
        )
        .expect("Cargo.toml");
        std::fs::write(
            directory.path().join("requirements.txt"),
            "# comment\nrequests>=2.31\nflask[async] == 3.0 ; python_version >= \"3.9\"\n",
        )
        .expect("requirements.txt");

        let inventory = dependency_inventory(directory.path());
        assert!(!inventory.truncated);
        assert_eq!(
            inventory.manifests,
            vec!["package.json", "Cargo.toml", "requirements.txt"]
        );
        assert!(inventory.dependencies.iter().any(|dependency| {
            dependency.name == "react"
                && dependency.kind == DependencyKind::Runtime
                && dependency.manifest == "package.json"
        }));
        assert!(inventory.dependencies.iter().any(|dependency| {
            dependency.name == "typescript" && dependency.kind == DependencyKind::Development
        }));
        assert!(inventory.dependencies.iter().any(|dependency| {
            dependency.name == "react-dom" && dependency.kind == DependencyKind::Peer
        }));
        assert!(inventory.dependencies.iter().any(|dependency| {
            dependency.name == "serde"
                && dependency.requirement.contains("version 1.0")
                && dependency.manifest == "Cargo.toml"
        }));
        assert!(inventory.dependencies.iter().any(|dependency| {
            dependency.name == "flask"
                && dependency.requirement.contains("[async]")
                && dependency.manifest == "requirements.txt"
        }));
        assert!(inventory.coverage.root_only);
        assert_eq!(
            inventory.coverage.checked_ecosystems,
            vec!["npm", "cargo", "python"]
        );
        assert!(inventory.coverage.skipped_ecosystems.is_empty());
        assert_eq!(
            inventory.coverage.skipped_scopes,
            vec!["Nested manifests below the project root"]
        );
    }

    #[test]
    fn reports_skipped_ecosystems_and_workspace_scopes() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("package.json"),
            r#"{"workspaces":["packages/*"],"dependencies":{"react":"18.0.0"}}"#,
        )
        .expect("package.json");
        std::fs::write(
            directory.path().join("pnpm-workspace.yaml"),
            "packages: []\n",
        )
        .expect("pnpm-workspace.yaml");
        std::fs::write(
            directory.path().join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/*\"]\n",
        )
        .expect("Cargo.toml");
        std::fs::write(directory.path().join("go.work"), "go 1.22\n").expect("go.work");
        std::fs::write(directory.path().join("pom.xml"), "<project/>").expect("pom.xml");
        std::fs::write(
            directory.path().join("Gemfile"),
            "source 'https://rubygems.org'\n",
        )
        .expect("Gemfile");

        let inventory = dependency_inventory(directory.path());
        assert_eq!(inventory.coverage.checked_ecosystems, vec!["npm", "cargo"]);
        assert_eq!(
            inventory.coverage.skipped_ecosystems,
            vec!["Maven (pom.xml)", "Bundler (Gemfile)"]
        );
        assert_eq!(
            inventory.coverage.skipped_scopes,
            vec![
                "Nested manifests below the project root",
                "npm/yarn workspace packages",
                "pnpm workspace packages",
                "Cargo workspace members",
                "Go workspace modules",
            ]
        );
    }

    #[test]
    fn reads_pyproject_project_and_poetry_sections() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("pyproject.toml"),
            r#"
[project]
dependencies = ["fastapi>=0.115", "httpx[socks]>=0.27"]

[project.optional-dependencies]
dev = ["pytest>=8"]

[tool.poetry.dependencies]
python = "^3.12"
sqlalchemy = "^2.0"

[tool.poetry.group.docs.dependencies]
mkdocs = "^1.6"
"#,
        )
        .expect("pyproject.toml");

        let inventory = dependency_inventory(directory.path());
        assert_eq!(inventory.manifests, vec!["pyproject.toml"]);
        assert!(inventory.dependencies.iter().any(|dependency| {
            dependency.name == "fastapi" && dependency.kind == DependencyKind::Runtime
        }));
        assert!(inventory.dependencies.iter().any(|dependency| {
            dependency.name == "pytest" && dependency.kind == DependencyKind::Development
        }));
        assert!(inventory.dependencies.iter().any(|dependency| {
            dependency.name == "sqlalchemy" && dependency.requirement == "^2.0"
        }));
        assert!(inventory.dependencies.iter().any(|dependency| {
            dependency.name == "mkdocs" && dependency.kind == DependencyKind::Optional
        }));
        assert!(!inventory
            .dependencies
            .iter()
            .any(|dependency| dependency.name == "python"));
    }

    #[test]
    fn reads_go_and_composer_declarations() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("go.mod"),
            "module example.com/demo\n\ngo 1.23\n\nrequire (\n\tgithub.com/gin-gonic/gin v1.10.0\n\tgolang.org/x/sync v0.8.0 // indirect\n)\n",
        )
        .expect("go.mod");
        std::fs::write(
            directory.path().join("composer.json"),
            r#"{"require":{"php":">=8.2","laravel/framework":"^11.0"},"require-dev":{"phpunit/phpunit":"^11.0"}}"#,
        )
        .expect("composer.json");

        let inventory = dependency_inventory(directory.path());
        assert!(inventory.dependencies.iter().any(|dependency| {
            dependency.name == "github.com/gin-gonic/gin" && dependency.requirement == "v1.10.0"
        }));
        assert!(inventory
            .dependencies
            .iter()
            .any(|dependency| dependency.name == "laravel/framework"));
        assert!(inventory
            .dependencies
            .iter()
            .any(|dependency| dependency.name == "phpunit/phpunit"));
        assert!(!inventory
            .dependencies
            .iter()
            .any(|dependency| dependency.name == "php"));
    }

    #[test]
    fn ignores_missing_or_oversized_manifests() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("package.json"),
            vec![b' '; (MAX_MANIFEST_BYTES + 1) as usize],
        )
        .expect("large package.json");

        let inventory = dependency_inventory(directory.path());
        assert!(inventory.dependencies.is_empty());
        assert!(inventory.manifests.is_empty());
    }

    #[test]
    fn links_lockfile_versions_to_direct_declarations() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("package.json"),
            r#"{"dependencies":{"react":"^18.3.0"}}"#,
        )
        .expect("package.json");
        std::fs::write(
            directory.path().join("package-lock.json"),
            r#"{
                "name": "demo",
                "lockfileVersion": 3,
                "packages": {
                    "": {"name": "demo"},
                    "node_modules/react": {"version": "18.3.1"},
                    "node_modules/loose-envify": {"version": "1.4.0"}
                }
            }"#,
        )
        .expect("package-lock.json");
        std::fs::write(directory.path().join("yarn.lock"), "").expect("yarn.lock");

        let inventory = dependency_inventory(directory.path());
        assert_eq!(inventory.lockfiles.len(), 2);

        let react = inventory
            .locked
            .iter()
            .find(|entry| entry.name == "react")
            .expect("react resolved");
        assert!(react.direct);
        assert_eq!(react.version, "18.3.1");

        let transitive = inventory
            .locked
            .iter()
            .find(|entry| entry.name == "loose-envify")
            .expect("transitive resolved");
        assert!(!transitive.direct);

        let yarn = inventory
            .lockfiles
            .iter()
            .find(|entry| entry.path == "yarn.lock")
            .expect("yarn reported");
        assert_eq!(yarn.packages, 0);
        assert_eq!(yarn.note.as_deref(), Some("no package entries"));
    }

    #[test]
    fn links_python_and_composer_lockfile_versions_to_direct_declarations() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("pyproject.toml"),
            r#"
[project]
name = "demo"
dependencies = ["Requests>=2.0", "typing_extensions==4.12.2"]

[tool.poetry.dependencies]
python = "^3.12"
Flask-SQLAlchemy = "^3.1"
"#,
        )
        .expect("pyproject.toml");
        std::fs::write(
            directory.path().join("poetry.lock"),
            r#"
[[package]]
name = "requests"
version = "2.31.0"

[[package]]
name = "typing-extensions"
version = "4.12.2"

[[package]]
name = "flask-sqlalchemy"
version = "3.1.1"
"#,
        )
        .expect("poetry.lock");
        std::fs::write(
            directory.path().join("composer.json"),
            r#"{"require":{"monolog/monolog":"^3.0"}}"#,
        )
        .expect("composer.json");
        std::fs::write(
            directory.path().join("composer.lock"),
            r#"{
                "packages": [
                    {
                        "name": "monolog/monolog",
                        "version": "3.14.0",
                        "notification-url": "https://packagist.org/downloads/"
                    }
                ]
            }"#,
        )
        .expect("composer.lock");

        let inventory = dependency_inventory(directory.path());
        let locked = |name: &str| {
            inventory
                .locked
                .iter()
                .find(|entry| entry.name == name)
                .expect("resolved entry")
        };
        assert!(locked("requests").direct);
        assert_eq!(locked("requests").version, "2.31.0");
        assert!(locked("typing-extensions").direct);
        assert!(locked("flask-sqlalchemy").direct);
        assert!(locked("monolog/monolog").direct);
        assert_eq!(
            locked("monolog/monolog").resolved.as_deref(),
            Some("https://packagist.org/downloads/")
        );
        assert!(inventory
            .lockfiles
            .iter()
            .any(|entry| entry.path == "poetry.lock" && entry.packages == 3));
        assert!(inventory
            .lockfiles
            .iter()
            .any(|entry| entry.path == "composer.lock" && entry.packages == 1));
    }
}
