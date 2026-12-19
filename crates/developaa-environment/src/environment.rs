//! Read-only environment profiles.
//!
//! Requirements are read from project metadata and compared with versions
//! reported by local executables. This module never installs, upgrades,
//! downloads, or invokes a package manager.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RequirementStatus {
    Satisfied,
    Missing,
    Mismatch,
    Unknown,
}

impl RequirementStatus {
    /// Actionable states sort before satisfied ones in the UI.
    pub fn rank(self) -> u8 {
        match self {
            RequirementStatus::Mismatch => 0,
            RequirementStatus::Missing => 1,
            RequirementStatus::Unknown => 2,
            RequirementStatus::Satisfied => 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentRequirement {
    pub tool: String,
    pub expected: String,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual: Option<String>,
    pub status: RequirementStatus,
    pub guidance: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentSnapshot {
    pub tools: Vec<EnvironmentTool>,
    pub requirements: Vec<EnvironmentRequirement>,
    pub scripts: Vec<EnvironmentScript>,
    pub manifests: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvironmentTool {
    pub name: String,
    pub version: Option<String>,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvironmentScript {
    pub name: String,
    pub command: String,
}

#[derive(Clone, Copy)]
struct EnvironmentProbe {
    key: &'static str,
    name: &'static str,
    executable: &'static str,
    args: &'static [&'static str],
}

const DEFAULT_ENVIRONMENT_PROBES: &[EnvironmentProbe] = &[
    EnvironmentProbe {
        key: "git",
        name: "Git",
        executable: "git",
        args: &["--version"],
    },
    EnvironmentProbe {
        key: "node",
        name: "Node.js",
        executable: "node",
        args: &["--version"],
    },
    EnvironmentProbe {
        key: "npm",
        name: "npm",
        executable: "npm",
        args: &["--version"],
    },
    EnvironmentProbe {
        key: "python",
        name: "Python",
        executable: "python",
        args: &["--version"],
    },
    EnvironmentProbe {
        key: "rust",
        name: "Rust",
        executable: "rustc",
        args: &["--version"],
    },
    EnvironmentProbe {
        key: "docker",
        name: "Docker",
        executable: "docker",
        args: &["--version"],
    },
];

/// Probe package managers and toolchains only when project metadata declares
/// them, so the extra process spawns match a real requirement.
fn required_environment_probe(key: &str) -> Option<EnvironmentProbe> {
    let probe = match key {
        "pnpm" => EnvironmentProbe {
            key: "pnpm",
            name: "pnpm",
            executable: "pnpm",
            args: &["--version"],
        },
        "yarn" => EnvironmentProbe {
            key: "yarn",
            name: "Yarn",
            executable: "yarn",
            args: &["--version"],
        },
        "bun" => EnvironmentProbe {
            key: "bun",
            name: "Bun",
            executable: "bun",
            args: &["--version"],
        },
        "go" => EnvironmentProbe {
            key: "go",
            name: "Go",
            executable: "go",
            args: &["version"],
        },
        _ => return None,
    };
    Some(probe)
}

type ProbeResults = HashMap<&'static str, (&'static str, Option<String>)>;

/// Run read-only version checks with fixed arguments and the ambient PATH.
/// Probes set no working directory and install, upgrade, or fetch nothing.
fn probe_tools(probes: &[EnvironmentProbe]) -> (ProbeResults, Vec<EnvironmentTool>) {
    let results: ProbeResults = probes
        .iter()
        .map(|probe| {
            let output = Command::new(probe.executable)
                .args(probe.args)
                .output()
                .ok();
            let version = output
                .as_ref()
                .filter(|result| result.status.success())
                .map(|result| {
                    let stdout = String::from_utf8_lossy(&result.stdout).trim().to_string();
                    if stdout.is_empty() {
                        String::from_utf8_lossy(&result.stderr).trim().to_string()
                    } else {
                        stdout
                    }
                })
                .filter(|value| !value.is_empty());
            (probe.key, (probe.name, version))
        })
        .collect();

    let tools = probes
        .iter()
        .map(|probe| {
            let version = results
                .get(probe.key)
                .and_then(|(_, version)| version.clone());
            EnvironmentTool {
                name: probe.name.to_string(),
                available: version.is_some(),
                version,
            }
        })
        .collect();
    (results, tools)
}

/// Probe the default local tools without comparing them with any project.
pub fn default_tools() -> Vec<EnvironmentTool> {
    probe_tools(DEFAULT_ENVIRONMENT_PROBES).1
}

/// Inspect one registered project root: list recognized manifests, read
/// declared npm scripts and tool requirements, and compare them with locally
/// available tool versions. This action is read-only and offline.
pub fn inspect_project(root: &Path) -> EnvironmentSnapshot {
    let mut manifests = Vec::new();
    for name in [
        "package.json",
        "Cargo.toml",
        "pyproject.toml",
        "requirements.txt",
        "go.mod",
        "pom.xml",
        "build.gradle",
        "composer.json",
        "Gemfile",
        "docker-compose.yml",
        "compose.yaml",
        "Dockerfile",
    ] {
        if root.join(name).is_file() {
            manifests.push(name.to_string());
        }
    }
    let scripts = std::fs::read(root.join("package.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|json| {
            json.get("scripts")
                .and_then(serde_json::Value::as_object)
                .cloned()
        })
        .map(|items| {
            items
                .into_iter()
                .map(|(name, command)| EnvironmentScript {
                    name,
                    command: command.as_str().unwrap_or("").to_string(),
                })
                .collect()
        })
        .unwrap_or_default();

    let expected = collect_requirements(root);
    let mut probes = DEFAULT_ENVIRONMENT_PROBES.to_vec();
    for requirement in &expected {
        if !probes.iter().any(|probe| probe.key == requirement.tool_key) {
            if let Some(probe) = required_environment_probe(&requirement.tool_key) {
                probes.push(probe);
            }
        }
    }
    let (results, tools) = probe_tools(&probes);

    let mut requirements: Vec<EnvironmentRequirement> = expected
        .into_iter()
        .map(|item| {
            let (display, output) = results
                .get(item.tool_key.as_str())
                .map(|(name, version)| (*name, version.as_deref()))
                .unwrap_or((item.tool_key.as_str(), None));
            let evaluation = evaluate_requirement(display, &item.expected, output);
            EnvironmentRequirement {
                tool: display.to_string(),
                expected: item.expected,
                source: item.source,
                actual: evaluation.actual,
                status: evaluation.status,
                guidance: evaluation.guidance,
            }
        })
        .collect();
    requirements.sort_by(|left, right| {
        left.status
            .rank()
            .cmp(&right.status.rank())
            .then_with(|| left.tool.cmp(&right.tool))
    });

    EnvironmentSnapshot {
        tools,
        requirements,
        scripts,
        manifests,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedRequirement {
    pub tool_key: String,
    pub expected: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementEvaluation {
    pub actual: Option<String>,
    pub status: RequirementStatus,
    pub guidance: String,
}

/// Collect declared version requirements from supported project metadata.
/// Only well-known files at the project root are read.
pub fn collect_requirements(root: &Path) -> Vec<ExpectedRequirement> {
    let mut requirements = Vec::new();

    if let Ok(text) = std::fs::read_to_string(root.join("package.json")) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(node) = value.pointer("/engines/node").and_then(|v| v.as_str()) {
                add(&mut requirements, "node", node, "package.json engines.node");
            }
            if let Some(npm) = value.pointer("/engines/npm").and_then(|v| v.as_str()) {
                add(&mut requirements, "npm", npm, "package.json engines.npm");
            }
            if let Some(package_manager) = value.get("packageManager").and_then(|v| v.as_str()) {
                if let Some((name, rest)) = package_manager.split_once('@') {
                    let version = rest.split('+').next().unwrap_or(rest);
                    let key = match name {
                        "npm" | "pnpm" | "yarn" | "bun" => Some(name),
                        _ => None,
                    };
                    if let Some(key) = key {
                        add(
                            &mut requirements,
                            key,
                            version,
                            "package.json packageManager",
                        );
                    }
                }
            }
        }
    }

    for (file, source) in [(".nvmrc", ".nvmrc"), (".node-version", ".node-version")] {
        if let Some(version) = read_version_file(&root.join(file)) {
            add(&mut requirements, "node", version, source);
        }
    }

    if let Ok(text) = std::fs::read_to_string(root.join("Cargo.toml")) {
        if let Ok(value) = text.parse::<toml::Value>() {
            // Rust's `rust-version` is a minimum supported version, not a pin.
            if let Some(rust) = value
                .get("package")
                .and_then(|section| section.get("rust-version"))
                .and_then(|v| v.as_str())
            {
                add(
                    &mut requirements,
                    "rust",
                    format!(">={rust}"),
                    "Cargo.toml rust-version",
                );
            }
            if let Some(rust) = value
                .get("workspace")
                .and_then(|section| section.get("package"))
                .and_then(|section| section.get("rust-version"))
                .and_then(|v| v.as_str())
            {
                add(
                    &mut requirements,
                    "rust",
                    format!(">={rust}"),
                    "Cargo.toml workspace.package.rust-version",
                );
            }
        }
    }

    if let Ok(text) = std::fs::read_to_string(root.join("pyproject.toml")) {
        if let Ok(value) = text.parse::<toml::Value>() {
            if let Some(python) = value
                .get("project")
                .and_then(|section| section.get("requires-python"))
                .and_then(|v| v.as_str())
            {
                add(
                    &mut requirements,
                    "python",
                    python,
                    "pyproject.toml requires-python",
                );
            }
            // Poetry projects declare Python under tool.poetry instead.
            if let Some(python) = value
                .get("tool")
                .and_then(|section| section.get("poetry"))
                .and_then(|section| section.get("dependencies"))
                .and_then(|section| section.get("python"))
                .and_then(|v| v.as_str())
            {
                add(
                    &mut requirements,
                    "python",
                    python,
                    "pyproject.toml Poetry python",
                );
            }
        }
    }

    if let Ok(text) = std::fs::read_to_string(root.join("go.mod")) {
        for line in text.lines() {
            if let Some(version) = line.trim().strip_prefix("go ") {
                add(
                    &mut requirements,
                    "go",
                    format!(">={}", version.trim()),
                    "go.mod go directive",
                );
                break;
            }
        }
    }

    if let Ok(text) = std::fs::read_to_string(root.join("rust-toolchain.toml")) {
        if let Ok(value) = text.parse::<toml::Value>() {
            if let Some(channel) = value
                .get("toolchain")
                .and_then(|section| section.get("channel"))
                .and_then(|v| v.as_str())
            {
                add(
                    &mut requirements,
                    "rust",
                    channel,
                    "rust-toolchain.toml channel",
                );
            }
        }
    }

    if let Ok(text) = std::fs::read_to_string(root.join(".tool-versions")) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split_whitespace();
            let Some(name) = parts.next() else { continue };
            let Some(version) = parts.next() else {
                continue;
            };
            let key = match name {
                "nodejs" | "node" => Some("node"),
                "python" => Some("python"),
                "rust" => Some("rust"),
                "go" | "golang" => Some("go"),
                "pnpm" => Some("pnpm"),
                "yarn" => Some("yarn"),
                "bun" => Some("bun"),
                _ => None,
            };
            if let Some(key) = key {
                add(&mut requirements, key, version, ".tool-versions");
            }
        }
    }

    let mut seen = BTreeSet::new();
    requirements.retain(|item| {
        seen.insert((
            item.tool_key.clone(),
            item.expected.clone(),
            item.source.clone(),
        ))
    });

    requirements
}

fn add(
    requirements: &mut Vec<ExpectedRequirement>,
    tool_key: &str,
    expected: impl Into<String>,
    source: &str,
) {
    let expected = expected.into().trim().to_string();
    if expected.is_empty() {
        return;
    }
    requirements.push(ExpectedRequirement {
        tool_key: tool_key.to_string(),
        expected,
        source: source.to_string(),
    });
}

fn read_version_file(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()?
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.trim_start_matches(['v', 'V']).to_string())
}

pub fn evaluate_requirement(
    tool: &str,
    expected: &str,
    output: Option<&str>,
) -> RequirementEvaluation {
    let actual = output.and_then(extract_version);
    let spec = parse_spec(expected);

    let (status, guidance) = match (output, &actual, spec) {
        (None, _, _) => (
            RequirementStatus::Missing,
            format!(
                "{tool} was not found on PATH. Install a version that satisfies '{expected}' \
                 using {}, then re-check. Developaa does not install or change tools.",
                version_hint(tool)
            ),
        ),
        (Some(_), None, _) => (
            RequirementStatus::Unknown,
            format!(
                "The installed {tool} did not report a recognizable version. \
                 Check it manually against '{expected}'."
            ),
        ),
        (Some(_), Some(_), None) => (
            RequirementStatus::Unknown,
            format!(
                "The declared requirement '{expected}' could not be compared automatically. \
                 Check it manually."
            ),
        ),
        (Some(_), Some(actual), Some(spec)) => {
            if spec.matches(actual) {
                (RequirementStatus::Satisfied, String::new())
            } else {
                (
                    RequirementStatus::Mismatch,
                    format!(
                        "Installed {tool} {} does not satisfy '{expected}'. Switch versions with {}, \
                         then re-check. Developaa does not change installed tools.",
                        actual.display(),
                        version_hint(tool)
                    ),
                )
            }
        }
    };

    RequirementEvaluation {
        actual: actual.map(|version| version.display()),
        status,
        guidance,
    }
}

fn version_hint(tool: &str) -> &'static str {
    match tool {
        "Node.js" => "nvm, fnm, Volta, or your platform package manager",
        "Rust" => "rustup",
        "Python" => "pyenv, uv, or your platform package manager",
        "Go" => "the official Go installer or your platform package manager",
        "npm" | "pnpm" | "Yarn" | "Bun" => "Corepack or the package manager's own installer",
        "Docker" => "Docker Desktop or your platform package manager",
        _ => "your platform package manager",
    }
}

fn extract_version(output: &str) -> Option<Version> {
    static VERSION_RE: OnceLock<Regex> = OnceLock::new();
    let regex = VERSION_RE.get_or_init(|| {
        Regex::new(r"(\d{1,4})\.(\d{1,4})(?:\.(\d{1,4}))?").expect("version regex")
    });
    let captures = regex.captures(output)?;
    let mut parts = vec![captures.get(1)?.as_str().parse().ok()?];
    parts.push(captures.get(2)?.as_str().parse().ok()?);
    if let Some(patch) = captures.get(3) {
        parts.push(patch.as_str().parse().ok()?);
    }
    Some(Version { parts })
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Version {
    parts: Vec<u64>,
}

impl Version {
    fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim().trim_start_matches(['v', 'V']);
        if trimmed.is_empty() {
            return None;
        }
        let mut parts = Vec::new();
        for part in trimmed.split('.') {
            parts.push(part.parse::<u64>().ok()?);
        }
        if parts.is_empty() || parts.len() > 3 {
            return None;
        }
        Some(Self { parts })
    }

    fn padded(&self) -> [u64; 3] {
        [
            self.parts.first().copied().unwrap_or(0),
            self.parts.get(1).copied().unwrap_or(0),
            self.parts.get(2).copied().unwrap_or(0),
        ]
    }

    fn compare(&self, other: &Self) -> Ordering {
        self.padded().cmp(&other.padded())
    }

    fn display(&self) -> String {
        self.parts
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(".")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RequirementSpec {
    All(Vec<Comparator>),
    Any(Vec<RequirementSpec>),
}

impl RequirementSpec {
    fn matches(&self, version: &Version) -> bool {
        match self {
            RequirementSpec::All(comparators) => comparators
                .iter()
                .all(|comparator| comparator.matches(version)),
            RequirementSpec::Any(branches) => {
                branches.is_empty() || branches.iter().any(|branch| branch.matches(version))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Comparator {
    operator: Operator,
    version: Version,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Operator {
    Gte,
    Gt,
    Lte,
    Lt,
    Eq,
    Caret,
    Tilde,
    TildeCompatible,
}

impl Comparator {
    fn matches(&self, actual: &Version) -> bool {
        match self.operator {
            Operator::Gte => actual.compare(&self.version) != Ordering::Less,
            Operator::Gt => actual.compare(&self.version) == Ordering::Greater,
            Operator::Lte => actual.compare(&self.version) != Ordering::Greater,
            Operator::Lt => actual.compare(&self.version) == Ordering::Less,
            Operator::Eq => {
                let count = self.version.parts.len();
                actual.parts.len() >= count
                    && actual
                        .parts
                        .iter()
                        .take(count)
                        .eq(self.version.parts.iter())
            }
            Operator::Caret => {
                let upper = caret_upper(&self.version);
                actual.compare(&self.version) != Ordering::Less
                    && actual.compare(&upper) == Ordering::Less
            }
            Operator::Tilde => {
                let upper = tilde_upper(&self.version, false);
                actual.compare(&self.version) != Ordering::Less
                    && actual.compare(&upper) == Ordering::Less
            }
            Operator::TildeCompatible => {
                let upper = tilde_upper(&self.version, true);
                actual.compare(&self.version) != Ordering::Less
                    && actual.compare(&upper) == Ordering::Less
            }
        }
    }
}

fn caret_upper(version: &Version) -> Version {
    let major = version.parts[0];
    if major > 0 {
        Version {
            parts: vec![major + 1, 0, 0],
        }
    } else {
        let minor = version.parts.get(1).copied().unwrap_or(0);
        if minor > 0 {
            Version {
                parts: vec![0, minor + 1, 0],
            }
        } else {
            let patch = version.parts.get(2).copied().unwrap_or(0);
            Version {
                parts: vec![0, 0, patch + 1],
            }
        }
    }
}

fn tilde_upper(version: &Version, compatible_release: bool) -> Version {
    if compatible_release && version.parts.len() >= 3 {
        // PEP 440: ~=3.10.1 means >=3.10.1, <3.11.0.
        Version {
            parts: vec![version.parts[0], version.parts[1] + 1, 0],
        }
    } else if compatible_release {
        // PEP 440: ~=3.10 means >=3.10, <4.0.
        Version {
            parts: vec![version.parts[0] + 1, 0, 0],
        }
    } else if version.parts.len() >= 2 {
        // npm: ~3.10 or ~3.10.1 means <3.11.0.
        Version {
            parts: vec![version.parts[0], version.parts[1] + 1, 0],
        }
    } else {
        Version {
            parts: vec![version.parts[0] + 1, 0, 0],
        }
    }
}

fn parse_spec(spec: &str) -> Option<RequirementSpec> {
    let spec = spec.trim();
    if spec.is_empty() {
        return None;
    }
    if spec == "*" || spec.eq_ignore_ascii_case("x") {
        return Some(RequirementSpec::Any(Vec::new()));
    }

    let branches: Vec<&str> = spec
        .split("||")
        .map(str::trim)
        .filter(|branch| !branch.is_empty())
        .collect();
    if branches.is_empty() {
        return None;
    }

    let mut parsed = Vec::new();
    for branch in branches {
        parsed.push(RequirementSpec::All(parse_all(branch)?));
    }
    if parsed.len() == 1 {
        parsed.pop()
    } else {
        Some(RequirementSpec::Any(parsed))
    }
}

fn parse_all(branch: &str) -> Option<Vec<Comparator>> {
    let normalized = branch.replace(',', " ");
    let tokens: Vec<&str> = normalized.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    let mut comparators = Vec::new();
    for token in tokens {
        comparators.extend(parse_token(token)?);
    }
    Some(comparators)
}

fn parse_token(token: &str) -> Option<Vec<Comparator>> {
    let (operator, rest) = split_operator(token);
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }

    // Only trailing wildcards such as 20 or 20.11.x are supported. Other
    // wildcard placements cannot be compared honestly, so report unknown.
    let wildcard = rest.ends_with('*') || rest.ends_with('x') || rest.ends_with('X');
    let numeric = if wildcard {
        rest.trim_end_matches(['*', 'x', 'X']).trim_end_matches('.')
    } else {
        rest
    };
    if numeric.contains('*') || numeric.contains('x') || numeric.contains('X') {
        return None;
    }
    if wildcard && operator != Operator::Eq {
        return None;
    }

    let version = Version::parse(numeric)?;
    Some(vec![Comparator { operator, version }])
}

fn split_operator(token: &str) -> (Operator, &str) {
    if let Some(rest) = token.strip_prefix(">=") {
        (Operator::Gte, rest)
    } else if let Some(rest) = token.strip_prefix("<=") {
        (Operator::Lte, rest)
    } else if let Some(rest) = token.strip_prefix("~=") {
        (Operator::TildeCompatible, rest)
    } else if let Some(rest) = token.strip_prefix("==") {
        (Operator::Eq, rest)
    } else if let Some(rest) = token.strip_prefix('>') {
        (Operator::Gt, rest)
    } else if let Some(rest) = token.strip_prefix('<') {
        (Operator::Lt, rest)
    } else if let Some(rest) = token.strip_prefix('~') {
        (Operator::Tilde, rest)
    } else if let Some(rest) = token.strip_prefix('^') {
        (Operator::Caret, rest)
    } else if let Some(rest) = token.strip_prefix('=') {
        (Operator::Eq, rest)
    } else {
        (Operator::Eq, token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_versions_from_tool_output() {
        let version = |output: &str| extract_version(output).map(|value| value.display());
        assert_eq!(version("v20.11.1").as_deref(), Some("20.11.1"));
        assert_eq!(version("Python 3.12.4").as_deref(), Some("3.12.4"));
        assert_eq!(
            version("rustc 1.83.0 (90b35a623 2024-11-26)").as_deref(),
            Some("1.83.0")
        );
        assert_eq!(
            version("git version 2.43.0.windows.1").as_deref(),
            Some("2.43.0")
        );
        assert_eq!(
            version("go version go1.22.5 windows/amd64").as_deref(),
            Some("1.22.5")
        );
        assert_eq!(
            version("Docker version 27.3.1, build 4abf17f").as_deref(),
            Some("27.3.1")
        );
        assert!(extract_version("no digits here").is_none());
    }

    #[test]
    fn evaluates_minimums_and_ranges() {
        assert_eq!(
            evaluate_requirement("Node.js", ">=20", Some("v20.11.1")).status,
            RequirementStatus::Satisfied
        );
        assert_eq!(
            evaluate_requirement("Node.js", ">=20", Some("v18.19.0")).status,
            RequirementStatus::Mismatch
        );
        assert_eq!(
            evaluate_requirement("Node.js", ">=20 <23", Some("v22.1.0")).status,
            RequirementStatus::Satisfied
        );
        assert_eq!(
            evaluate_requirement("Node.js", ">=20 <23", Some("v23.0.0")).status,
            RequirementStatus::Mismatch
        );
        assert_eq!(
            evaluate_requirement("Node.js", "^20.11.0", Some("v21.0.0")).status,
            RequirementStatus::Mismatch
        );
        assert_eq!(
            evaluate_requirement("Node.js", "~20.11", Some("v20.12.0")).status,
            RequirementStatus::Mismatch
        );
    }

    #[test]
    fn evaluates_pins_and_compatible_releases() {
        assert_eq!(
            evaluate_requirement("Node.js", "20", Some("v20.11.1")).status,
            RequirementStatus::Satisfied
        );
        assert_eq!(
            evaluate_requirement("Node.js", "20.11", Some("v20.11.9")).status,
            RequirementStatus::Satisfied
        );
        assert_eq!(
            evaluate_requirement("Node.js", "20.11.1", Some("v20.11.2")).status,
            RequirementStatus::Mismatch
        );
        assert_eq!(
            evaluate_requirement("Python", "~=3.10", Some("Python 3.12.4")).status,
            RequirementStatus::Satisfied
        );
        assert_eq!(
            evaluate_requirement("Python", "~=3.10", Some("Python 4.0.0")).status,
            RequirementStatus::Mismatch
        );
    }

    #[test]
    fn reports_missing_and_unknown_requirements() {
        assert_eq!(
            evaluate_requirement("Node.js", ">=20", None).status,
            RequirementStatus::Missing
        );
        assert_eq!(
            evaluate_requirement("Node.js", "latest", Some("v20.11.1")).status,
            RequirementStatus::Unknown
        );
        assert_eq!(
            evaluate_requirement("Node.js", "18 || 20", Some("v19.0.0")).status,
            RequirementStatus::Mismatch
        );
        assert_eq!(
            evaluate_requirement("Node.js", "18 || 20", Some("v20.1.0")).status,
            RequirementStatus::Satisfied
        );
        assert_eq!(
            evaluate_requirement("Node.js", ">=20", Some("not a version")).status,
            RequirementStatus::Unknown
        );
    }

    #[test]
    fn collects_requirements_from_project_metadata() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("package.json"),
            r#"{"engines":{"node":">=20","npm":">=10"},"packageManager":"pnpm@9.1.0"}"#,
        )
        .expect("package.json");
        std::fs::write(directory.path().join(".nvmrc"), "20.11.1\n").expect(".nvmrc");
        std::fs::write(
            directory.path().join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nrust-version = \"1.77\"\n",
        )
        .expect("Cargo.toml");
        std::fs::write(
            directory.path().join("pyproject.toml"),
            "[project]\nname = \"demo\"\nrequires-python = \">=3.10\"\n",
        )
        .expect("pyproject.toml");
        std::fs::write(directory.path().join("go.mod"), "module demo\n\ngo 1.22\n")
            .expect("go.mod");
        std::fs::write(
            directory.path().join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"1.83.0\"\n",
        )
        .expect("rust-toolchain.toml");
        std::fs::write(
            directory.path().join(".tool-versions"),
            "nodejs 22.1.0\npython 3.12.4\n",
        )
        .expect(".tool-versions");

        let found = collect_requirements(directory.path());
        let has = |tool: &str, expected: &str| {
            found
                .iter()
                .any(|item| item.tool_key == tool && item.expected == expected)
        };
        assert!(has("node", ">=20"));
        assert!(has("npm", ">=10"));
        assert!(has("pnpm", "9.1.0"));
        assert!(has("node", "20.11.1"));
        assert!(has("rust", ">=1.77"));
        assert!(has("python", ">=3.10"));
        assert!(has("go", ">=1.22"));
        assert!(has("rust", "1.83.0"));
        assert!(has("node", "22.1.0"));
        assert!(has("python", "3.12.4"));
    }

    #[test]
    fn ignores_missing_metadata() {
        let directory = tempfile::tempdir().expect("temp dir");
        assert!(collect_requirements(directory.path()).is_empty());
    }
}
