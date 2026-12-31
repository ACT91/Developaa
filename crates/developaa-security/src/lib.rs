use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Maximum number of files admitted to one bounded local scan.
pub const MAX_SCAN_FILES: usize = 5_000;
/// Maximum size of one file considered by the scanner.
pub const MAX_SCAN_FILE_BYTES: u64 = 1_048_576;
/// Maximum number of findings kept in one unified report.
pub const MAX_SCAN_FINDINGS: usize = 500;
/// Maximum directory depth traversed by the bounded file collector.
pub const MAX_SCAN_DEPTH: usize = 12;
/// Maximum number of rules an extension may declare.
pub const MAX_SECURITY_RULES: usize = 64;
/// Maximum number of findings accepted in one report capability request.
pub const MAX_REPORTED_FINDINGS_PER_CALL: usize = 500;
/// Maximum UTF-8 byte length of a finding message.
pub const MAX_FINDING_MESSAGE_BYTES: usize = 500;
/// Maximum UTF-8 byte length of finding evidence.
pub const MAX_FINDING_EVIDENCE_BYTES: usize = 240;
/// Maximum UTF-8 byte length of a finding file path.
pub const MAX_FINDING_FILE_BYTES: usize = 512;
/// Marker source for built-in findings.
pub const BUILTIN_SOURCE: &str = "builtin";

const IGNORED_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    "target",
    "dist",
    "build",
    "vendor",
    ".next",
    ".cache",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SecuritySeverity {
    Critical,
    High,
    Medium,
    Low,
}

impl SecuritySeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            SecuritySeverity::Critical => "critical",
            SecuritySeverity::High => "high",
            SecuritySeverity::Medium => "medium",
            SecuritySeverity::Low => "low",
        }
    }
}

impl fmt::Display for SecuritySeverity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SecurityCategory {
    Secret,
    Injection,
    Transport,
    Authentication,
    Configuration,
}

impl SecurityCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            SecurityCategory::Secret => "secret",
            SecurityCategory::Injection => "injection",
            SecurityCategory::Transport => "transport",
            SecurityCategory::Authentication => "authentication",
            SecurityCategory::Configuration => "configuration",
        }
    }
}

impl fmt::Display for SecurityCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SecuritySourceKind {
    Builtin,
    Extension,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SecuritySourceStatus {
    Ran,
    Disabled,
    NotGranted,
    Failed,
    Skipped,
}

impl SecuritySourceStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            SecuritySourceStatus::Ran => "ran",
            SecuritySourceStatus::Disabled => "disabled",
            SecuritySourceStatus::NotGranted => "not-granted",
            SecuritySourceStatus::Failed => "failed",
            SecuritySourceStatus::Skipped => "skipped",
        }
    }
}

impl fmt::Display for SecuritySourceStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Rule catalog entry declared by a security extension manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SecurityRuleDefinition {
    pub id: String,
    pub title: String,
    pub category: SecurityCategory,
    pub severity: SecuritySeverity,
    pub description: String,
    pub remediation: String,
}

/// Security rules applied by one scan source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityRuleSummary {
    pub id: String,
    pub title: String,
    pub category: SecurityCategory,
    pub severity: SecuritySeverity,
    pub description: String,
    pub remediation: String,
    pub source: String,
    pub source_name: String,
}

/// Finding candidate emitted by an extension through `security.findings.report`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SecurityFindingInput {
    pub rule: String,
    pub file: String,
    pub line: usize,
    #[serde(default = "default_column")]
    pub column: usize,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
}

fn default_column() -> usize {
    1
}

/// Scan context shared with an isolated extension worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SecurityScanRequest {
    pub workspace_id: String,
    pub workspace_name: String,
    pub workspace_root: PathBuf,
    pub files: Vec<String>,
    pub files_truncated: bool,
}

/// Validate the scan request relayed to an extension worker.
pub fn validate_scan_request(request: &SecurityScanRequest) -> Result<(), String> {
    if request.workspace_id.trim().is_empty() || request.workspace_id.len() > 160 {
        return Err("workspaceId must be a non-empty identifier".into());
    }
    if request.workspace_name.trim().is_empty() || request.workspace_name.len() > 200 {
        return Err("workspaceName must be non-empty and at most 200 bytes".into());
    }
    if request.workspace_root.as_os_str().is_empty() {
        return Err("workspaceRoot is required".into());
    }
    if request.files.len() > MAX_SCAN_FILES {
        return Err(format!(
            "scan file list exceeds the {MAX_SCAN_FILES} file limit"
        ));
    }
    let mut seen = HashSet::new();
    for file in &request.files {
        if !valid_scan_path(file) {
            return Err(format!("invalid scan file path: {file}"));
        }
        if !seen.insert(file.as_str()) {
            return Err(format!("duplicate scan file path: {file}"));
        }
    }
    Ok(())
}

/// Response of `security.scan.context`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SecurityScanContextResponse {
    pub active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_name: Option<String>,
}

/// Response of `security.files.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SecurityFileList {
    pub files: Vec<String>,
    pub truncated: bool,
}

/// Response of `security.file.read`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SecurityFileContent {
    pub path: String,
    pub content: String,
    pub bytes: usize,
}

/// Request of `security.findings.report`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SecurityFindingsReport {
    pub findings: Vec<SecurityFindingInput>,
    #[serde(default)]
    pub truncated: bool,
}

/// Response of `security.findings.report`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SecurityFindingsReportResponse {
    pub accepted: usize,
}

/// Unified finding returned by the host scan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityFinding {
    pub rule: String,
    pub title: String,
    pub category: SecurityCategory,
    pub severity: SecuritySeverity,
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
    pub remediation: String,
    pub source: String,
    pub fingerprint: String,
}

/// Source-level status included in the unified report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecuritySourceReport {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub kind: SecuritySourceKind,
    pub status: SecuritySourceStatus,
    pub findings: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub truncated: bool,
}

/// Bounds applied to one scan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityScanLimits {
    pub max_files: usize,
    pub max_file_bytes: u64,
    pub max_findings: usize,
    pub max_depth: usize,
}

/// Unified security scan report shared by the desktop app and CLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityScanReport {
    pub workspace_id: String,
    pub findings: Vec<SecurityFinding>,
    pub rules: Vec<SecurityRuleSummary>,
    pub sources: Vec<SecuritySourceReport>,
    pub scanned_files: usize,
    pub truncated: bool,
    pub limits: SecurityScanLimits,
}

/// Bounded collection of candidate files under a project root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanFileCollection {
    pub root: PathBuf,
    pub files: Vec<String>,
    pub truncated: bool,
}

/// Outcome of the built-in scanner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltinScanResult {
    pub findings: Vec<SecurityFinding>,
    pub truncated: bool,
}

/// Extension result before global dedupe and capping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityExtensionResult {
    pub id: String,
    pub name: String,
    pub version: String,
    pub status: SecuritySourceStatus,
    pub message: Option<String>,
    pub truncated: bool,
    pub rules: Vec<SecurityRuleSummary>,
    pub findings: Vec<SecurityFinding>,
}

/// Built-in rule catalog. The same four rules are shared by desktop and CLI.
pub fn builtin_rules() -> Vec<SecurityRuleDefinition> {
    vec![
        SecurityRuleDefinition {
            id: "private-key".into(),
            title: "Private key material".into(),
            category: SecurityCategory::Secret,
            severity: SecuritySeverity::Critical,
            description: "Detects PEM private key blocks in text files.".into(),
            remediation:
                "Remove the key from source control, rotate it, and load secrets from local storage."
                    .into(),
        },
        SecurityRuleDefinition {
            id: "aws-key-marker".into(),
            title: "Cloud credential marker".into(),
            category: SecurityCategory::Secret,
            severity: SecuritySeverity::High,
            description: "Detects lines that combine an AKIA marker with AWS wording.".into(),
            remediation:
                "Remove the credential, rotate the access key, and use environment credentials."
                    .into(),
        },
        SecurityRuleDefinition {
            id: "credential-assignment".into(),
            title: "Hard-coded credential assignment".into(),
            category: SecurityCategory::Secret,
            severity: SecuritySeverity::High,
            description:
                "Detects assignments to common credential names with literal values of eight or more characters."
                    .into(),
            remediation:
                "Move credentials to environment variables or a secret manager and rotate exposed values."
                    .into(),
        },
        SecurityRuleDefinition {
            id: "weak-transport-config".into(),
            title: "Disabled TLS verification".into(),
            category: SecurityCategory::Transport,
            severity: SecuritySeverity::Medium,
            description: "Detects disabled TLS verification settings such as verify=false and sslmode=disable."
                .into(),
            remediation: "Enable TLS certificate verification for remote connections.".into(),
        },
    ]
}

pub fn builtin_rule(id: &str) -> Option<SecurityRuleDefinition> {
    builtin_rules().into_iter().find(|rule| rule.id == id)
}

pub fn valid_security_rule_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        && id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'_' | b'-')
        })
}

/// Whether a string is a safe normalized relative scan path.
pub fn valid_scan_path(path: &str) -> bool {
    if path.is_empty()
        || path.len() > MAX_FINDING_FILE_BYTES
        || path.starts_with('/')
        || path.contains('\\')
        || path.contains(':')
        || path.contains('\0')
        || path.chars().any(|character| character.is_control())
    {
        return false;
    }
    path.split('/').all(|part| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part.len() <= 255
            && !part.chars().any(char::is_control)
    })
}

/// Validate a manifest security rule catalog.
pub fn validate_security_rules(rules: &[SecurityRuleDefinition]) -> Result<(), String> {
    if rules.is_empty() {
        return Err("security rules must not be empty".into());
    }
    if rules.len() > MAX_SECURITY_RULES {
        return Err(format!(
            "security rules exceed the {MAX_SECURITY_RULES} rule limit"
        ));
    }
    let builtin_ids: HashSet<&str> = [
        "private-key",
        "aws-key-marker",
        "credential-assignment",
        "weak-transport-config",
    ]
    .into_iter()
    .collect();
    let mut ids = HashSet::new();
    for rule in rules {
        if !valid_security_rule_id(&rule.id) {
            return Err(format!("invalid security rule id: {}", rule.id));
        }
        if builtin_ids.contains(rule.id.as_str()) {
            return Err(format!(
                "security rule id {} conflicts with a built-in rule",
                rule.id
            ));
        }
        if !ids.insert(rule.id.as_str()) {
            return Err(format!("duplicate security rule id: {}", rule.id));
        }
        let title = rule.title.trim();
        if title.is_empty() || title.len() > 80 || rule.title.chars().any(char::is_control) {
            return Err(format!("invalid security rule title for {}", rule.id));
        }
        let description = rule.description.trim();
        if description.is_empty()
            || description.len() > 500
            || rule.description.chars().any(char::is_control)
        {
            return Err(format!("invalid security rule description for {}", rule.id));
        }
        let remediation = rule.remediation.trim();
        if remediation.is_empty()
            || remediation.len() > 500
            || rule.remediation.chars().any(char::is_control)
        {
            return Err(format!("invalid security rule remediation for {}", rule.id));
        }
    }
    Ok(())
}

/// Validate a finding candidate reported by an extension.
pub fn validate_finding_input(input: &SecurityFindingInput) -> Result<(), String> {
    if !valid_security_rule_id(&input.rule) {
        return Err(format!("invalid rule id: {}", input.rule));
    }
    if !valid_scan_path(&input.file) {
        return Err(format!("invalid finding file path: {}", input.file));
    }
    if input.line == 0 || input.line > 10_000_000 {
        return Err("finding line must be between 1 and 10000000".into());
    }
    if input.column == 0 || input.column > 10_000 {
        return Err("finding column must be between 1 and 10000".into());
    }
    if input.message.trim().is_empty()
        || input.message.len() > MAX_FINDING_MESSAGE_BYTES
        || input.message.contains('\0')
    {
        return Err(format!(
            "finding message must be 1 to {MAX_FINDING_MESSAGE_BYTES} UTF-8 bytes"
        ));
    }
    if let Some(evidence) = &input.evidence {
        if evidence.trim().is_empty()
            || evidence.len() > MAX_FINDING_EVIDENCE_BYTES
            || evidence.contains('\0')
        {
            return Err(format!(
                "finding evidence must be 1 to {MAX_FINDING_EVIDENCE_BYTES} UTF-8 bytes"
            ));
        }
    }
    Ok(())
}

/// Stable fingerprint for deduping findings across sources.
pub fn finding_fingerprint(
    rule: &str,
    file: &str,
    line: usize,
    column: usize,
    message: &str,
) -> String {
    let mut hasher = Sha256::new();
    for part in [rule, file, message] {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    hasher.update((line as u64).to_le_bytes());
    hasher.update((column as u64).to_le_bytes());
    format!("{:x}", hasher.finalize())
}

pub fn rule_summary(
    rule: &SecurityRuleDefinition,
    source: &str,
    source_name: &str,
) -> SecurityRuleSummary {
    SecurityRuleSummary {
        id: rule.id.clone(),
        title: rule.title.clone(),
        category: rule.category,
        severity: rule.severity,
        description: rule.description.clone(),
        remediation: rule.remediation.clone(),
        source: source.to_string(),
        source_name: source_name.to_string(),
    }
}

/// Collect candidate files under `root` within fixed file, size, and depth
/// bounds. Symlinks and well-known dependency/build directories are skipped.
pub fn collect_scan_files(root: impl AsRef<Path>) -> Result<ScanFileCollection, String> {
    let root = root
        .as_ref()
        .canonicalize()
        .map_err(|error| format!("could not resolve project root: {error}"))?;
    if !root.is_dir() {
        return Err("project root is not a directory".into());
    }
    let mut files = Vec::new();
    let mut truncated = false;
    walk_scan_files(&root, &root, 0, &mut files, &mut truncated);
    files.sort_by(|left, right| left.relative.cmp(&right.relative));
    let files = files.into_iter().map(|file| file.relative).collect();
    Ok(ScanFileCollection {
        root,
        files,
        truncated,
    })
}

struct CandidateFile {
    relative: String,
}

fn walk_scan_files(
    root: &Path,
    directory: &Path,
    depth: usize,
    files: &mut Vec<CandidateFile>,
    truncated: &mut bool,
) {
    if depth > MAX_SCAN_DEPTH || *truncated {
        return;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        if *truncated {
            return;
        }
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if IGNORED_DIRS.contains(&name.as_str()) {
                continue;
            }
            walk_scan_files(root, &path, depth + 1, files, truncated);
        } else if kind.is_file() {
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if !metadata.is_file() || metadata.len() > MAX_SCAN_FILE_BYTES {
                continue;
            }
            let Ok(relative) = path.strip_prefix(root) else {
                continue;
            };
            let relative = relative
                .components()
                .map(|component| match component {
                    Component::Normal(part) => part.to_string_lossy().into_owned(),
                    _ => String::new(),
                })
                .collect::<Vec<_>>()
                .join("/");
            if !valid_scan_path(&relative) {
                continue;
            }
            if files.len() >= MAX_SCAN_FILES {
                *truncated = true;
                return;
            }
            files.push(CandidateFile { relative });
        }
    }
}

/// Read one bounded text file for the built-in scanner. Binary files are
/// skipped; invalid UTF-8 is replaced lossily to preserve prior behavior.
pub fn read_scan_file_lossy(root: &Path, relative: &str) -> Option<String> {
    if !valid_scan_path(relative) {
        return None;
    }
    let path = root.join(relative);
    let metadata = fs::symlink_metadata(&path).ok()?;
    if metadata.file_type().is_symlink()
        || !metadata.is_file()
        || metadata.len() > MAX_SCAN_FILE_BYTES
    {
        return None;
    }
    let contents = fs::read(&path).ok()?;
    if contents.contains(&0) {
        return None;
    }
    Some(String::from_utf8_lossy(&contents).into_owned())
}

/// Read one bounded UTF-8 text file, rejecting binary content. Used by the
/// isolated scan worker for lazy `security.file.read` handler calls.
pub fn read_scan_file_strict(root: &Path, relative: &str) -> Result<String, String> {
    if !valid_scan_path(relative) {
        return Err("file path is not a normalized relative path".into());
    }
    let root = root
        .canonicalize()
        .map_err(|error| format!("could not resolve project root: {error}"))?;
    let candidate = root.join(relative);
    let metadata = fs::symlink_metadata(&candidate)
        .map_err(|error| format!("could not read file metadata: {error}"))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err("path is not a regular file".into());
    }
    if metadata.len() > MAX_SCAN_FILE_BYTES {
        return Err("file exceeds the 1 MB scan limit".into());
    }
    let canonical = candidate
        .canonicalize()
        .map_err(|error| format!("could not resolve file: {error}"))?;
    if !canonical.starts_with(&root) {
        return Err("file resolves outside the project root".into());
    }
    let canonical_relative = canonical
        .strip_prefix(&root)
        .map_err(|_| "file resolves outside the project root".to_string())?
        .to_string_lossy()
        .replace('\\', "/");
    if canonical_relative != relative {
        return Err("file path does not match its resolved location".into());
    }
    let bytes = fs::read(&canonical).map_err(|error| format!("could not read file: {error}"))?;
    if bytes.len() as u64 > MAX_SCAN_FILE_BYTES {
        return Err("file exceeds the 1 MB scan limit".into());
    }
    if bytes.contains(&0) {
        return Err("binary files are not scanned".into());
    }
    String::from_utf8(bytes).map_err(|_| "file is not valid UTF-8 text".into())
}

/// Run the built-in local pattern scanner over a bounded collection.
pub fn scan_builtin(collection: &ScanFileCollection) -> BuiltinScanResult {
    let rules = builtin_rules();
    let catalog = |id: &str| rules.iter().find(|rule| rule.id == id);
    let mut findings = Vec::new();
    let mut truncated = false;
    'files: for relative in &collection.files {
        let Some(text) = read_scan_file_lossy(&collection.root, relative) else {
            continue;
        };
        for (index, line) in text.lines().enumerate() {
            let lower = line.to_ascii_lowercase();
            let matched = if line.contains("-----BEGIN ") && line.contains("PRIVATE KEY-----") {
                Some(("private-key", "Private key material found"))
            } else if lower.contains("akia")
                && line
                    .chars()
                    .any(|character| character.is_ascii_alphanumeric())
                && lower.contains("aws")
            {
                Some(("aws-key-marker", "Possible cloud credential found"))
            } else if [
                "api_key",
                "api-key",
                "apikey",
                "access_token",
                "client_secret",
                "password",
                "secret_key",
            ]
            .iter()
            .any(|marker| lower.contains(marker))
                && line.contains('=')
                && line.split_once('=').is_some_and(|(_, value)| {
                    value.trim().trim_matches(['"', '\'']).len() >= 8
                        && !value.trim().starts_with(['<', '$'])
                })
            {
                Some((
                    "credential-assignment",
                    "Possible hard-coded credential assignment",
                ))
            } else if lower.contains("verify=false") || lower.contains("sslmode=disable") {
                Some(("weak-transport-config", "TLS verification appears disabled"))
            } else {
                None
            };
            let Some((rule_id, message)) = matched else {
                continue;
            };
            if findings.len() >= MAX_SCAN_FINDINGS {
                truncated = true;
                break 'files;
            }
            let Some(rule) = catalog(rule_id) else {
                continue;
            };
            findings.push(SecurityFinding {
                rule: rule.id.clone(),
                title: rule.title.clone(),
                category: rule.category,
                severity: rule.severity,
                file: relative.clone(),
                line: index + 1,
                column: 1,
                message: message.to_string(),
                evidence: None,
                remediation: rule.remediation.clone(),
                source: BUILTIN_SOURCE.to_string(),
                fingerprint: finding_fingerprint(rule_id, relative, index + 1, 1, message),
            });
        }
    }
    BuiltinScanResult {
        findings,
        truncated,
    }
}

/// Merge built-in findings and extension results into the unified report.
/// Findings are deduplicated by fingerprint, capped at
/// [`MAX_SCAN_FINDINGS`], and source counts reflect the kept findings.
pub fn assemble_security_report(
    workspace_id: impl Into<String>,
    collection: &ScanFileCollection,
    builtin: BuiltinScanResult,
    extensions: Vec<SecurityExtensionResult>,
) -> SecurityScanReport {
    let builtin_definitions = builtin_rules();
    let mut rules: Vec<SecurityRuleSummary> = builtin_definitions
        .iter()
        .map(|rule| rule_summary(rule, BUILTIN_SOURCE, "Built-in scanner"))
        .collect();
    let mut seen = HashSet::new();
    let mut findings = Vec::new();
    let mut truncated = collection.truncated || builtin.truncated;

    for finding in builtin.findings {
        if !seen.insert(finding.fingerprint.clone()) {
            continue;
        }
        if findings.len() >= MAX_SCAN_FINDINGS {
            truncated = true;
            continue;
        }
        findings.push(finding);
    }

    let mut extension_counts = Vec::with_capacity(extensions.len());
    for extension in &extensions {
        let mut kept = 0_usize;
        if extension.status == SecuritySourceStatus::Ran {
            rules.extend(extension.rules.iter().cloned());
        }
        if extension.truncated {
            truncated = true;
        }
        if extension.status == SecuritySourceStatus::Ran {
            for finding in &extension.findings {
                if !seen.insert(finding.fingerprint.clone()) {
                    continue;
                }
                if findings.len() >= MAX_SCAN_FINDINGS {
                    truncated = true;
                    continue;
                }
                findings.push(finding.clone());
                kept += 1;
            }
        }
        extension_counts.push(kept);
    }

    let builtin_count = findings
        .iter()
        .filter(|finding| finding.source == BUILTIN_SOURCE)
        .count();
    let mut sources = vec![SecuritySourceReport {
        id: BUILTIN_SOURCE.to_string(),
        name: "Built-in scanner".to_string(),
        version: None,
        kind: SecuritySourceKind::Builtin,
        status: SecuritySourceStatus::Ran,
        findings: builtin_count,
        message: None,
        truncated: truncated && builtin.truncated,
    }];
    for (extension, kept) in extensions.into_iter().zip(extension_counts) {
        sources.push(SecuritySourceReport {
            id: extension.id,
            name: extension.name,
            version: Some(extension.version),
            kind: SecuritySourceKind::Extension,
            status: extension.status,
            findings: kept,
            message: extension.message,
            truncated: extension.truncated,
        });
    }

    SecurityScanReport {
        workspace_id: workspace_id.into(),
        findings,
        rules,
        sources,
        scanned_files: collection.files.len(),
        truncated,
        limits: SecurityScanLimits {
            max_files: MAX_SCAN_FILES,
            max_file_bytes: MAX_SCAN_FILE_BYTES,
            max_findings: MAX_SCAN_FINDINGS,
            max_depth: MAX_SCAN_DEPTH,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(root: &Path, relative: &str, content: &str) {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }

    #[test]
    fn builtin_scan_preserves_rules_and_messages() {
        let directory = tempfile::tempdir().unwrap();
        write(
            directory.path(),
            "config.env",
            "AWS_ACCESS_KEY_ID=AKIA1234567890ABCD\r\npassword = \"supersecretvalue\"\n",
        );
        write(
            directory.path(),
            "key.txt",
            "-----BEGIN PRIVATE KEY-----\nabc\n",
        );
        write(
            directory.path(),
            "client.js",
            "const tls = { verify=False };\n",
        );
        write(directory.path(), "clean.txt", "nothing to see here\n");
        let collection = collect_scan_files(directory.path()).unwrap();
        assert_eq!(collection.files.len(), 4);
        let builtin = scan_builtin(&collection);
        assert!(!builtin.truncated);
        assert_eq!(builtin.findings.len(), 4);
        assert!(builtin
            .findings
            .iter()
            .any(|finding| finding.rule == "private-key"
                && finding.severity == SecuritySeverity::Critical));
        assert!(builtin
            .findings
            .iter()
            .any(|finding| finding.rule == "aws-key-marker" && finding.file == "config.env"));
        assert!(builtin
            .findings
            .iter()
            .any(|finding| finding.rule == "credential-assignment"));
        assert!(builtin
            .findings
            .iter()
            .any(|finding| finding.rule == "weak-transport-config"));
        assert!(builtin
            .findings
            .iter()
            .all(|finding| finding.source == BUILTIN_SOURCE));
    }

    #[test]
    fn collection_skips_ignored_dirs_symlinks_large_and_binary_files() {
        let directory = tempfile::tempdir().unwrap();
        write(directory.path(), "src/a.ts", "a");
        write(directory.path(), "node_modules/x/index.js", "x");
        write(directory.path(), ".git/config", "secret");
        write(
            directory.path(),
            "large.bin",
            &"x".repeat(MAX_SCAN_FILE_BYTES as usize + 1),
        );
        let collection = collect_scan_files(directory.path()).unwrap();
        assert_eq!(collection.files, vec!["src/a.ts".to_string()]);
        assert!(!collection.truncated);
        assert!(read_scan_file_strict(&collection.root, "src/a.ts").is_ok());
        write(directory.path(), "binary.dat", "abc\0def");
        let binary = collect_scan_files(directory.path()).unwrap();
        assert!(read_scan_file_strict(&binary.root, "binary.dat").is_err());
        assert!(read_scan_file_lossy(&binary.root, "binary.dat").is_none());
    }

    #[test]
    fn report_dedupes_and_caps_findings_across_sources() {
        let directory = tempfile::tempdir().unwrap();
        write(directory.path(), "a.txt", "");
        let collection = collect_scan_files(directory.path()).unwrap();
        let message = "Found";
        let fingerprint = finding_fingerprint("xss-html", "a.txt", 1, 1, message);
        let finding = SecurityFinding {
            rule: "xss-html".into(),
            title: "HTML sink".into(),
            category: SecurityCategory::Injection,
            severity: SecuritySeverity::High,
            file: "a.txt".into(),
            line: 1,
            column: 1,
            message: message.into(),
            evidence: None,
            remediation: "Escape markup.".into(),
            source: "dev.example.xss".into(),
            fingerprint: fingerprint.clone(),
        };
        let rule = SecurityRuleSummary {
            id: "xss-html".into(),
            title: "HTML sink".into(),
            category: SecurityCategory::Injection,
            severity: SecuritySeverity::High,
            description: "Desc".into(),
            remediation: "Escape markup.".into(),
            source: "dev.example.xss".into(),
            source_name: "XSS".into(),
        };
        let extension = SecurityExtensionResult {
            id: "dev.example.xss".into(),
            name: "XSS".into(),
            version: "1.0.0".into(),
            status: SecuritySourceStatus::Ran,
            message: None,
            truncated: false,
            rules: vec![rule.clone()],
            findings: vec![finding.clone(), finding],
        };
        let report = assemble_security_report(
            "ws-1",
            &collection,
            BuiltinScanResult {
                findings: Vec::new(),
                truncated: false,
            },
            vec![extension],
        );
        assert_eq!(report.findings.len(), 1);
        assert_eq!(report.sources[0].findings, 0);
        assert_eq!(report.sources[1].findings, 1);
        assert_eq!(report.rules.len(), builtin_rules().len() + 1);
        assert_eq!(report.limits.max_findings, MAX_SCAN_FINDINGS);
        assert_eq!(report.scanned_files, 1);
    }

    #[test]
    fn rule_and_finding_validation_rejects_unsafe_values() {
        assert!(valid_security_rule_id("xss-dom-sink"));
        assert!(!valid_security_rule_id("XSS"));
        assert!(valid_scan_path("src/App.tsx"));
        assert!(!valid_scan_path("../secret"));
        assert!(!valid_scan_path("/etc/passwd"));
        assert!(!valid_scan_path("src\\App.tsx"));
        let mut input = SecurityFindingInput {
            rule: "xss-dom-sink".into(),
            file: "src/App.tsx".into(),
            line: 1,
            column: 1,
            message: "Unsafe sink".into(),
            evidence: None,
        };
        assert!(validate_finding_input(&input).is_ok());
        input.line = 0;
        assert!(validate_finding_input(&input).is_err());
        input.line = 1;
        input.evidence = Some("x".repeat(MAX_FINDING_EVIDENCE_BYTES + 1));
        assert!(validate_finding_input(&input).is_err());
        assert!(validate_security_rules(&builtin_rules()).is_err());
    }
}
