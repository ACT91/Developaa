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
    /// Known version managers or installer channel for this tool.
    pub version_manager: String,
    /// Concise copyable next step. Empty when the requirement is satisfied.
    pub install_hint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentSnapshot {
    pub tools: Vec<EnvironmentTool>,
    pub requirements: Vec<EnvironmentRequirement>,
    pub scripts: Vec<EnvironmentScript>,
    pub tasks: Vec<EnvironmentTask>,
    pub manifests: Vec<String>,
}

/// A runnable project task discovered from a supported manifest or from
/// `package.json` scripts. The `id` is the only value accepted by the service
/// runner; the command is rebuilt server-side from the freshly discovered
/// catalog and never taken from the webview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentTask {
    pub id: String,
    pub label: String,
    pub command: String,
    pub source: String,
    pub runner: String,
    /// Fixed argument/target validated again when building the process command.
    #[serde(skip)]
    pub target: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodePackageManager {
    Npm,
    Pnpm,
    Yarn,
    Bun,
}

impl NodePackageManager {
    pub fn name(self) -> &'static str {
        match self {
            Self::Npm => "npm",
            Self::Pnpm => "pnpm",
            Self::Yarn => "yarn",
            Self::Bun => "bun",
        }
    }
}

const NODE_LOCKFILES: &[(&str, NodePackageManager)] = &[
    ("pnpm-lock.yaml", NodePackageManager::Pnpm),
    ("yarn.lock", NodePackageManager::Yarn),
    ("bun.lock", NodePackageManager::Bun),
    ("bun.lockb", NodePackageManager::Bun),
    ("package-lock.json", NodePackageManager::Npm),
];

/// Detect the Node package manager declared by `package.json` or lockfiles.
/// `packageManager` wins over lockfiles, lockfiles follow a fixed priority,
/// and npm is the fallback. Read-only; never invokes a package manager.
pub fn detect_node_package_manager(root: &Path) -> NodePackageManager {
    if let Ok(text) = std::fs::read_to_string(root.join("package.json")) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(declared) = value.get("packageManager").and_then(|v| v.as_str()) {
                let name = declared.split('@').next().unwrap_or(declared).trim();
                match name {
                    "npm" => return NodePackageManager::Npm,
                    "pnpm" => return NodePackageManager::Pnpm,
                    "yarn" => return NodePackageManager::Yarn,
                    "bun" => return NodePackageManager::Bun,
                    _ => {}
                }
            }
        }
    }
    for (file, manager) in NODE_LOCKFILES {
        if root.join(file).is_file() {
            return *manager;
        }
    }
    NodePackageManager::Npm
}

/// Script names are passed as fixed arguments, never through a shell string.
/// Leading dashes are rejected so a script name cannot be parsed as a flag.
pub fn is_valid_script_name(script: &str) -> bool {
    !script.is_empty()
        && script.len() <= 128
        && !script.starts_with('-')
        && script
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "_:-.".contains(character))
}

fn valid_make_target(target: &str) -> bool {
    let mut chars = target.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    target.len() <= 64
        && (first.is_ascii_alphanumeric() || first == '_')
        && chars.all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.')
        })
}

fn valid_composer_script(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "_:-.".contains(character))
}

fn push_task(
    tasks: &mut Vec<EnvironmentTask>,
    base_id: &str,
    label: String,
    command: String,
    source: &str,
    runner: &str,
    target: &str,
) {
    let mut id = base_id.to_string();
    let mut suffix = 2;
    while tasks.iter().any(|task| task.id == id) {
        id = format!("{base_id}.{suffix}");
        suffix += 1;
    }
    tasks.push(EnvironmentTask {
        id,
        label,
        command,
        source: source.to_string(),
        runner: runner.to_string(),
        target: target.to_string(),
    });
}

fn package_scripts(root: &Path) -> Vec<(String, String)> {
    std::fs::read(root.join("package.json"))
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
                .map(|(name, command)| (name, command.as_str().unwrap_or("").to_string()))
                .collect()
        })
        .unwrap_or_default()
}

fn parse_make_targets(text: &str) -> Vec<String> {
    const KEYWORDS: &[&str] = &[
        "include", "-include", "sinclude", "export", "unexport", "override", "define", "endef",
        "ifeq", "ifneq", "ifdef", "ifndef", "else", "endif", "vpath",
    ];
    let mut targets = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty()
            || line.starts_with(|character: char| character.is_whitespace())
            || line.starts_with('#')
        {
            continue;
        }
        let Some(colon) = line.find(':') else {
            continue;
        };
        let right = &line[colon + 1..];
        if right.starts_with('=') || right.starts_with(':') {
            continue;
        }
        for token in line[..colon].split_whitespace() {
            if KEYWORDS.contains(&token) {
                continue;
            }
            if valid_make_target(token) && !targets.iter().any(|existing| existing == token) {
                targets.push(token.to_string());
            }
            if targets.len() >= 30 {
                return targets;
            }
        }
    }
    targets
}

/// Discover runnable tasks from supported project manifests. Detection is
/// read-only and offline: npm-family scripts follow the detected package
/// manager; Cargo, Go, Make, and Composer tasks use fixed executables and
/// validated arguments with no shell interpolation.
pub fn discover_tasks(root: &Path) -> Vec<EnvironmentTask> {
    let mut tasks = Vec::new();
    let manager = detect_node_package_manager(root);
    for (name, _) in package_scripts(root) {
        if !is_valid_script_name(&name) {
            continue;
        }
        push_task(
            &mut tasks,
            &name,
            name.clone(),
            format!("{} run {}", manager.name(), name),
            "package.json",
            manager.name(),
            &name,
        );
    }

    if let Ok(text) = std::fs::read_to_string(root.join("Cargo.toml")) {
        if let Ok(value) = text.parse::<toml::Value>() {
            let has_package = value.get("package").is_some();
            let has_workspace = value.get("workspace").is_some();
            if has_package || has_workspace {
                for action in ["build", "check", "test"] {
                    push_task(
                        &mut tasks,
                        &format!("cargo:{action}"),
                        format!("cargo {action}"),
                        format!("cargo {action}"),
                        "Cargo.toml",
                        "cargo",
                        action,
                    );
                }
                if has_package {
                    push_task(
                        &mut tasks,
                        "cargo:run",
                        "cargo run".to_string(),
                        "cargo run".to_string(),
                        "Cargo.toml",
                        "cargo",
                        "run",
                    );
                }
            }
        }
    }

    if root.join("go.mod").is_file() {
        for (action, display, target) in [
            ("build", "go build ./...", "build"),
            ("test", "go test ./...", "test"),
            ("vet", "go vet ./...", "vet"),
            ("run", "go run .", "run"),
        ] {
            push_task(
                &mut tasks,
                &format!("go:{action}"),
                display.to_string(),
                display.to_string(),
                "go.mod",
                "go",
                target,
            );
        }
    }

    for makefile in ["Makefile", "makefile", "GNUmakefile"] {
        if let Ok(text) = std::fs::read_to_string(root.join(makefile)) {
            for target in parse_make_targets(&text) {
                push_task(
                    &mut tasks,
                    &format!("make:{target}"),
                    format!("make {target}"),
                    format!("make {target}"),
                    makefile,
                    "make",
                    &target,
                );
            }
            break;
        }
    }

    if let Ok(text) = std::fs::read_to_string(root.join("composer.json")) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(scripts) = value.get("scripts").and_then(|v| v.as_object()) {
                for name in scripts.keys() {
                    if valid_composer_script(name) {
                        push_task(
                            &mut tasks,
                            &format!("composer:{name}"),
                            format!("composer run-script {name}"),
                            format!("composer run-script {name}"),
                            "composer.json",
                            "composer",
                            name,
                        );
                    }
                }
            }
        }
    }

    tasks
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

fn probe_command_spec(probe: &EnvironmentProbe, windows: bool) -> (String, Vec<String>) {
    if windows {
        // Node package managers install as .cmd shims on Windows; cmd.exe
        // resolves them through PATHEXT while every argument stays fixed.
        let mut args = vec!["/C".to_string(), probe.executable.to_string()];
        args.extend(probe.args.iter().map(|arg| (*arg).to_string()));
        ("cmd.exe".to_string(), args)
    } else {
        (
            probe.executable.to_string(),
            probe.args.iter().map(|arg| (*arg).to_string()).collect(),
        )
    }
}

/// Run read-only version checks with fixed arguments and the ambient PATH.
/// Probes set no working directory and install, upgrade, or fetch nothing.
fn probe_tools(probes: &[EnvironmentProbe]) -> (ProbeResults, Vec<EnvironmentTool>) {
    let results: ProbeResults = probes
        .iter()
        .map(|probe| {
            let (program, args) = probe_command_spec(probe, cfg!(windows));
            let output = Command::new(program).args(args).output().ok();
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
/// discovered project tasks and tool requirements, and compare them with locally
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
    let scripts = package_scripts(root)
        .into_iter()
        .map(|(name, command)| EnvironmentScript { name, command })
        .collect();
    let tasks = discover_tasks(root);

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
                version_manager: evaluation.version_manager,
                install_hint: evaluation.install_hint,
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
        tasks,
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
    pub version_manager: String,
    pub install_hint: String,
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
    let manager = version_hint(tool);

    let (status, guidance, install_hint) = match (output, &actual, spec) {
        (None, _, _) => (
            RequirementStatus::Missing,
            format!(
                "{tool} was not found on PATH. Install a version that satisfies '{expected}' \
                 using {}, then re-check. Developaa does not install or change tools.",
                manager
            ),
            format!("Install {tool} satisfying '{expected}' using {manager}."),
        ),
        (Some(_), None, _) => (
            RequirementStatus::Unknown,
            format!(
                "The installed {tool} did not report a recognizable version. \
                 Check it manually against '{expected}'."
            ),
            format!("Check the installed {tool} manually against '{expected}'."),
        ),
        (Some(_), Some(_), None) => (
            RequirementStatus::Unknown,
            format!(
                "The declared requirement '{expected}' could not be compared automatically. \
                 Check it manually."
            ),
            format!("Check {tool} manually against '{expected}'."),
        ),
        (Some(_), Some(actual), Some(spec)) => {
            if spec.matches(actual) {
                (RequirementStatus::Satisfied, String::new(), String::new())
            } else {
                (
                    RequirementStatus::Mismatch,
                    format!(
                        "Installed {tool} {} does not satisfy '{expected}'. Switch versions with {}, \
                         then re-check. Developaa does not change installed tools.",
                        actual.display(),
                        manager
                    ),
                    format!(
                        "Switch {tool} from {} to a version satisfying '{expected}' using {manager}.",
                        actual.display()
                    ),
                )
            }
        }
    };

    RequirementEvaluation {
        actual: actual.map(|version| version.display()),
        status,
        guidance,
        version_manager: manager.to_string(),
        install_hint,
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
    fn resolves_probe_shims_through_cmd_on_windows() {
        let probe = EnvironmentProbe {
            key: "npm",
            name: "npm",
            executable: "npm",
            args: &["--version"],
        };
        assert_eq!(
            probe_command_spec(&probe, false),
            ("npm".to_string(), vec!["--version".to_string()])
        );
        assert_eq!(
            probe_command_spec(&probe, true),
            (
                "cmd.exe".to_string(),
                vec!["/C".to_string(), "npm".to_string(), "--version".to_string()]
            )
        );
    }

    #[test]
    fn exposes_copyable_guidance_for_missing_and_mismatched_tools() {
        let missing = evaluate_requirement("Node.js", ">=20", None);
        assert_eq!(missing.status, RequirementStatus::Missing);
        assert!(missing.guidance.contains("was not found on PATH"));
        assert_eq!(
            missing.version_manager,
            "nvm, fnm, Volta, or your platform package manager"
        );
        assert_eq!(
            missing.install_hint,
            "Install Node.js satisfying '>=20' using nvm, fnm, Volta, or your platform package manager."
        );

        let mismatch = evaluate_requirement("Rust", ">=1.80", Some("rustc 1.70.0"));
        assert_eq!(mismatch.status, RequirementStatus::Mismatch);
        assert_eq!(mismatch.version_manager, "rustup");
        assert_eq!(
            mismatch.install_hint,
            "Switch Rust from 1.70.0 to a version satisfying '>=1.80' using rustup."
        );
        assert!(mismatch
            .guidance
            .contains("Developaa does not change installed tools"));

        let satisfied = evaluate_requirement("Node.js", ">=20", Some("v20.11.1"));
        assert_eq!(satisfied.status, RequirementStatus::Satisfied);
        assert!(satisfied.guidance.is_empty());
        assert!(satisfied.install_hint.is_empty());
        assert_eq!(
            satisfied.version_manager,
            "nvm, fnm, Volta, or your platform package manager"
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

    #[test]
    fn detects_package_manager_from_field_then_lockfiles() {
        let directory = tempfile::tempdir().expect("temp dir");
        assert_eq!(
            detect_node_package_manager(directory.path()),
            NodePackageManager::Npm
        );

        std::fs::write(directory.path().join("yarn.lock"), "").expect("yarn lock");
        assert_eq!(
            detect_node_package_manager(directory.path()),
            NodePackageManager::Yarn
        );
        std::fs::write(directory.path().join("pnpm-lock.yaml"), "").expect("pnpm lock");
        assert_eq!(
            detect_node_package_manager(directory.path()),
            NodePackageManager::Pnpm
        );
        std::fs::write(directory.path().join("bun.lock"), "").expect("bun lock");
        assert_eq!(
            detect_node_package_manager(directory.path()),
            NodePackageManager::Pnpm
        );

        std::fs::write(
            directory.path().join("package.json"),
            r#"{"packageManager":"bun@1.1.0+sha512.abc","scripts":{"dev":"bun --watch"}}"#,
        )
        .expect("package.json");
        assert_eq!(
            detect_node_package_manager(directory.path()),
            NodePackageManager::Bun
        );

        std::fs::write(
            directory.path().join("package.json"),
            r#"{"packageManager":"yarn@4.5.0"}"#,
        )
        .expect("package.json");
        assert_eq!(
            detect_node_package_manager(directory.path()),
            NodePackageManager::Yarn
        );
    }

    #[test]
    fn discovers_tasks_without_a_node_project() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        )
        .expect("Cargo.toml");
        std::fs::write(directory.path().join("go.mod"), "module demo\n").expect("go.mod");
        std::fs::write(
            directory.path().join("Makefile"),
            ".PHONY: test\nCFLAGS := -O2\nall: build test\nbuild:\n\techo build\ntest:\n\techo test\n$(BIN): main.o\n",
        )
        .expect("Makefile");
        std::fs::write(
            directory.path().join("composer.json"),
            r#"{"scripts":{"test":"phpunit","lint-staged":"echo ok"}}"#,
        )
        .expect("composer.json");

        let tasks = discover_tasks(directory.path());
        let find = |id: &str| tasks.iter().find(|task| task.id == id);
        assert_eq!(
            find("cargo:test").map(|task| task.command.as_str()),
            Some("cargo test")
        );
        assert_eq!(
            find("cargo:run").map(|task| task.runner.as_str()),
            Some("cargo")
        );
        assert_eq!(
            find("go:vet").map(|task| task.command.as_str()),
            Some("go vet ./...")
        );
        assert_eq!(
            find("make:all").map(|task| task.command.as_str()),
            Some("make all")
        );
        assert!(find("make:test").is_some());
        assert!(find("make:.PHONY").is_none());
        assert!(find("make:CFLAGS").is_none());
        assert_eq!(
            find("composer:test").map(|task| task.command.as_str()),
            Some("composer run-script test")
        );
        assert!(find("composer:lint-staged").is_some());
    }

    #[test]
    fn discovers_package_scripts_with_detected_manager() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("package.json"),
            r#"{"scripts":{"dev":"vite","test":"vitest","bad name":"echo nope"}}"#,
        )
        .expect("package.json");
        std::fs::write(directory.path().join("pnpm-lock.yaml"), "").expect("pnpm lock");

        let tasks = discover_tasks(directory.path());
        let dev = tasks
            .iter()
            .find(|task| task.id == "dev")
            .expect("dev task");
        assert_eq!(dev.command, "pnpm run dev");
        assert_eq!(dev.runner, "pnpm");
        assert_eq!(dev.target, "dev");
        assert_eq!(dev.source, "package.json");
        assert!(tasks.iter().all(|task| task.id != "bad name"));

        let snapshot = inspect_project(directory.path());
        assert_eq!(snapshot.scripts.len(), 3);
        assert!(snapshot.tasks.iter().any(|task| task.id == "dev"));
    }

    #[test]
    fn keeps_task_ids_unique_when_package_script_names_collide() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("package.json"),
            r#"{"scripts":{"cargo:test":"echo custom"}}"#,
        )
        .expect("package.json");
        std::fs::write(
            directory.path().join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        )
        .expect("Cargo.toml");

        let tasks = discover_tasks(directory.path());
        assert_eq!(
            tasks
                .iter()
                .find(|task| task.id == "cargo:test")
                .map(|task| task.runner.as_str()),
            Some("npm")
        );
        assert!(tasks
            .iter()
            .any(|task| task.runner == "cargo" && task.target == "test"));
    }
}
