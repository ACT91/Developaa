use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use developaa_security::{
    valid_scan_path, validate_finding_input, validate_security_rules, SecurityFileContent,
    SecurityFileList, SecurityFindingsReport, SecurityFindingsReportResponse,
    SecurityRuleDefinition, SecurityScanContextResponse, MAX_REPORTED_FINDINGS_PER_CALL,
    MAX_SCAN_FILES, MAX_SCAN_FILE_BYTES,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

mod audit;
mod security;
mod signing;
mod trust;
mod worker;

pub use audit::{append_audit_event, audit_log_path, read_audit_log, AuditEvent};
pub use security::scan_security_extensions;
pub use signing::{create_developer_key, sign_package, DeveloperKeyInfo, PluginSignature};
pub use trust::{
    create_key_revocation_record, create_key_rotation_record, default_publisher_trust_store_path,
    import_publisher_trust_record, publisher_trust_status, publisher_trust_summaries,
    read_publisher_trust_record, read_publisher_trust_store, read_trusted_signer,
    remove_trusted_publisher, trust_plugin_signer, trust_publisher_root,
    verify_publisher_for_execution, verify_publisher_for_install, write_publisher_trust_record,
    KeyRevocationRecord, KeyRotationRecord, PublisherTrustRecord, PublisherTrustState,
    PublisherTrustStatus, PublisherTrustStore, PublisherTrustSummary, TrustedPublisher,
    TrustedSigner,
};

pub use signing::verify_signature as verify_plugin_signature;

pub const MAX_PACKAGE_BYTES: u64 = 20 * 1024 * 1024;
pub const MAX_PACKAGE_FILES: usize = 256;
pub const MAX_UNPACKED_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_CAPABILITY_PAYLOAD_BYTES: usize = 1024 * 1024;
pub const DEFAULT_HANDLER_TIMEOUT: Duration = Duration::from_secs(2);
pub const DEFAULT_CAPABILITY_CALL_LIMIT: usize = 64;
const SIGNATURE_FILE: &str = "signature.json";
pub(crate) static INSTALL_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Fixed ZIP entry metadata for deterministic `.dap` archives.
///
/// Entry timestamps, host operating-system attributes, permissions, and
/// compression level are explicit so identical inputs produce identical bytes
/// on every platform. The DOS epoch is 1980-01-01 00:00:00.
pub(crate) fn package_zip_options() -> zip::write::SimpleFileOptions {
    zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .compression_level(Some(6))
        .last_modified_time(zip::DateTime::DEFAULT)
        .system(zip::System::Unix)
        .unix_permissions(0o644)
}

/// Serialize a manifest in the canonical form written into packages.
pub(crate) fn serialize_manifest(manifest: &PluginManifest) -> Result<Vec<u8>> {
    serde_json::to_vec_pretty(manifest)
        .map_err(|error| PluginError::InvalidManifest(error.to_string()))
}

#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    #[error("plugin package exceeds the 20 MB limit")]
    PackageTooLarge,
    #[error("plugin package is invalid: {0}")]
    InvalidPackage(String),
    #[error("plugin manifest is invalid: {0}")]
    InvalidManifest(String),
    #[error("plugin file hash does not match manifest: {0}")]
    HashMismatch(String),
    #[error("plugin requests an unsupported capability: {0}")]
    UnsupportedCapability(String),
    #[error("plugin has not been granted capability: {0}")]
    PermissionDenied(String),
    #[error("capability payload exceeds the 1 MB limit")]
    PayloadTooLarge,
    #[error("capability payload is invalid: {0}")]
    InvalidCapabilityPayload(String),
    #[error("no host handler is registered for capability: {0}")]
    NoHandler(String),
    #[error("host handler for {capability} timed out after {timeout:?}")]
    HandlerTimeout {
        capability: String,
        timeout: Duration,
    },
    #[error("host handler for {capability} failed: {detail}")]
    HandlerFailed { capability: String, detail: String },
    #[error("capability call limit of {limit} reached before {capability}")]
    CallLimitExceeded { capability: String, limit: usize },
    #[error(
        "plugin {plugin_id} is pinned to signer {expected}, but this package's signer is {actual}"
    )]
    SignerMismatch {
        plugin_id: String,
        expected: String,
        actual: String,
    },
    #[error("publisher trust check failed: {0}")]
    PublisherTrustRejected(String),
    #[error("plugin worker failed: {detail}")]
    WorkerFailed { detail: String },
    #[error("plugin worker timed out after {timeout:?}")]
    WorkerTimeout { timeout: Duration },
    #[error("plugin invocation failed in plugin worker: {0}")]
    WorkerInvocationFailed(String),
}

pub type Result<T> = std::result::Result<T, PluginError>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub manifest_version: String,
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub version: String,
    pub publisher: String,
    /// Stable reverse-DNS publisher identity used only when the developer
    /// explicitly trusts a matching publisher root in the separate local
    /// publisher trust store. Absent on legacy packages.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher_id: Option<String>,
    pub api_version: String,
    pub runtime: String,
    pub entrypoint: String,
    pub capabilities: Vec<CapabilityRequest>,
    pub files: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ui: Option<UiContribution>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub security: Option<SecurityContribution>,
}

/// Optional security contribution declared in a plugin manifest. Extensions
/// that declare rules must request the full security capability set.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SecurityContribution {
    pub rules: Vec<SecurityRuleDefinition>,
}

/// Capabilities required to run a security extension in scan mode.
pub const SECURITY_CAPABILITIES: [&str; 4] = [
    "security.scan.context",
    "security.files.list",
    "security.file.read",
    "security.findings.report",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityRequest {
    pub id: String,
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct UiContribution {
    #[serde(default)]
    pub panels: Vec<UiEntry>,
    #[serde(default)]
    pub commands: Vec<UiEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct UiEntry {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capability: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PluginPermissions {
    pub granted_capabilities: BTreeSet<String>,
}

/// Grants an update inherits from the active version, plus the permission
/// changes that require explicit approval. A capability that was requested but
/// declined before stays declined; only capabilities absent from the previous
/// manifest are reported as new.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateGrantPlan {
    pub grants: BTreeSet<String>,
    pub new_capabilities: BTreeSet<String>,
    pub declined_capabilities: BTreeSet<String>,
}

pub fn plan_update_grants(
    previous: &PluginManifest,
    previous_grants: &BTreeSet<String>,
    next: &PluginManifest,
) -> UpdateGrantPlan {
    let previous_requested: BTreeSet<_> = previous
        .capabilities
        .iter()
        .map(|capability| capability.id.clone())
        .collect();
    let next_requested: BTreeSet<_> = next
        .capabilities
        .iter()
        .map(|capability| capability.id.clone())
        .collect();
    UpdateGrantPlan {
        grants: previous_grants
            .intersection(&next_requested)
            .cloned()
            .collect(),
        new_capabilities: next_requested
            .difference(&previous_requested)
            .cloned()
            .collect(),
        declined_capabilities: next_requested
            .intersection(&previous_requested)
            .filter(|capability| !previous_grants.contains(*capability))
            .cloned()
            .collect(),
    }
}

#[derive(Debug, Clone)]
pub struct ValidatedPackage {
    pub manifest: PluginManifest,
    pub archive_path: std::path::PathBuf,
    pub signature: Option<PluginSignature>,
}

#[derive(Debug, Clone)]
pub struct InstalledPackage {
    pub manifest: PluginManifest,
    pub install_path: PathBuf,
    pub signature: Option<PluginSignature>,
}

pub fn validate_package(path: impl AsRef<Path>) -> Result<ValidatedPackage> {
    let path = path.as_ref();
    let metadata =
        std::fs::metadata(path).map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    if metadata.len() > MAX_PACKAGE_BYTES {
        return Err(PluginError::PackageTooLarge);
    }
    let file = File::open(path).map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    if archive.is_empty() || archive.len() > MAX_PACKAGE_FILES {
        return Err(PluginError::InvalidPackage(
            "invalid file count".to_string(),
        ));
    }

    let mut seen_names = BTreeSet::new();
    let mut file_names = BTreeSet::new();
    let mut total_size = 0_u64;
    let mut manifest_bytes = None;
    let mut signature_bytes = None;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        let Some(enclosed) = entry.enclosed_name() else {
            return Err(PluginError::InvalidPackage(
                "archive path escapes package root".into(),
            ));
        };
        let name = enclosed.to_string_lossy().replace('\\', "/");
        if name.is_empty() || !seen_names.insert(name.clone()) {
            return Err(PluginError::InvalidPackage(format!(
                "duplicate or empty archive path: {name}"
            )));
        }
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(PluginError::InvalidPackage(format!(
                "symlink entries are forbidden: {name}"
            )));
        }
        if entry.is_dir() {
            continue;
        }
        file_names.insert(name.clone());
        total_size = total_size.saturating_add(entry.size());
        if total_size > MAX_UNPACKED_BYTES {
            return Err(PluginError::InvalidPackage(
                "unpacked content exceeds 64 MB".into(),
            ));
        }
        if name == "manifest.json" {
            if entry.size() > 256 * 1024 {
                return Err(PluginError::InvalidManifest(
                    "manifest exceeds 256 KB".into(),
                ));
            }
            let mut bytes = Vec::with_capacity(entry.size() as usize);
            entry
                .read_to_end(&mut bytes)
                .map_err(|error| PluginError::InvalidManifest(error.to_string()))?;
            manifest_bytes = Some(bytes);
        } else if name == SIGNATURE_FILE {
            if entry.size() > 8 * 1024 {
                return Err(PluginError::InvalidPackage(
                    "package signature exceeds 8 KB".into(),
                ));
            }
            let mut bytes = Vec::with_capacity(entry.size() as usize);
            entry
                .read_to_end(&mut bytes)
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
            signature_bytes = Some(bytes);
        }
    }

    let bytes = manifest_bytes
        .ok_or_else(|| PluginError::InvalidManifest("manifest.json is missing".into()))?;
    let manifest: PluginManifest = serde_json::from_slice(&bytes)
        .map_err(|error| PluginError::InvalidManifest(error.to_string()))?;
    validate_manifest(&manifest, &file_names)?;
    verify_hashes(&mut archive, &manifest)?;
    let signature = match signature_bytes {
        Some(bytes) => {
            let signature: PluginSignature = serde_json::from_slice(&bytes).map_err(|error| {
                PluginError::InvalidPackage(format!("package signature is invalid: {error}"))
            })?;
            signing::verify_signature(&manifest, &signature)?;
            Some(signature)
        }
        None => None,
    };
    Ok(ValidatedPackage {
        manifest,
        archive_path: path.to_path_buf(),
        signature,
    })
}

/// Package declared source files into a deterministic `.dap` archive.
///
/// The archive contains `manifest.json` first, followed by payload files in
/// sorted path order, with fixed ZIP metadata from [`package_zip_options`].
/// Source manifests are re-serialized canonically and hashes are recalculated.
pub fn pack_directory(
    source_directory: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
) -> Result<ValidatedPackage> {
    let source = source_directory
        .as_ref()
        .canonicalize()
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    if !source.is_dir() {
        return Err(PluginError::InvalidPackage(
            "plugin source path must be a directory".into(),
        ));
    }
    let manifest_path = source.join("manifest.json");
    let manifest_metadata = fs::symlink_metadata(&manifest_path)
        .map_err(|error| PluginError::InvalidManifest(error.to_string()))?;
    if manifest_metadata.file_type().is_symlink()
        || !manifest_metadata.is_file()
        || manifest_metadata.len() > 256 * 1024
    {
        return Err(PluginError::InvalidManifest(
            "source manifest is invalid".into(),
        ));
    }
    let mut manifest: PluginManifest = serde_json::from_slice(
        &fs::read(&manifest_path)
            .map_err(|error| PluginError::InvalidManifest(error.to_string()))?,
    )
    .map_err(|error| PluginError::InvalidManifest(error.to_string()))?;

    let mut files = BTreeMap::new();
    let mut total_size = 0_u64;
    let mut archive_names = BTreeSet::from(["manifest.json".to_string()]);
    for name in manifest.files.keys() {
        if !valid_archive_path(name)
            || matches!(
                name.as_str(),
                "manifest.json" | "permissions.json" | SIGNATURE_FILE
            )
        {
            return Err(PluginError::InvalidManifest(format!(
                "invalid source file path: {name}"
            )));
        }
        let path = source.join(name);
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| PluginError::InvalidManifest(error.to_string()))?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(PluginError::InvalidManifest(format!(
                "source entry is not a regular file: {name}"
            )));
        }
        total_size = total_size.saturating_add(metadata.len());
        if total_size > MAX_UNPACKED_BYTES {
            return Err(PluginError::InvalidPackage(
                "source files exceed 64 MB".into(),
            ));
        }
        let contents =
            fs::read(&path).map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        files.insert(name.clone(), contents);
        archive_names.insert(name.clone());
    }
    if files.len() + 1 > MAX_PACKAGE_FILES {
        return Err(PluginError::InvalidPackage(
            "source contains too many declared files".into(),
        ));
    }
    manifest.files = files
        .iter()
        .map(|(name, contents)| (name.clone(), format!("{:x}", Sha256::digest(contents))))
        .collect();
    validate_manifest(&manifest, &archive_names)?;
    let manifest_bytes = serialize_manifest(&manifest)?;

    let output = output_path.as_ref();
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    let parent = parent
        .canonicalize()
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    let file_name = output
        .file_name()
        .ok_or_else(|| PluginError::InvalidPackage("output path must name a file".into()))?;
    let destination = parent.join(file_name);
    if destination.exists() {
        return Err(PluginError::InvalidPackage(
            "output package already exists".into(),
        ));
    }
    let sequence = INSTALL_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let staging = parent.join(format!(
        ".developaa-package-{}-{sequence}.tmp",
        std::process::id()
    ));
    let package_result = (|| {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staging)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        let mut archive = zip::ZipWriter::new(file);
        let options = package_zip_options();
        archive
            .start_file("manifest.json", options)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        archive
            .write_all(&manifest_bytes)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        for (name, contents) in files {
            archive
                .start_file(&name, options)
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
            archive
                .write_all(&contents)
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        }
        archive
            .finish()
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        validate_package(&staging)?;
        if destination.exists() {
            return Err(PluginError::InvalidPackage(
                "output package already exists".into(),
            ));
        }
        fs::hard_link(&staging, &destination)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        fs::remove_file(&staging)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        validate_package(&destination)
    })();
    if package_result.is_err() {
        let _ = fs::remove_file(&staging);
    }
    package_result
}

fn validate_manifest(manifest: &PluginManifest, archive_names: &BTreeSet<String>) -> Result<()> {
    if manifest.manifest_version != "1"
        || manifest.api_version != "1"
        || manifest.runtime != "wasm32-wasip2"
    {
        return Err(PluginError::InvalidManifest(
            "unsupported manifest, API, or runtime version".into(),
        ));
    }
    if !valid_plugin_id(&manifest.id)
        || !valid_semver(&manifest.version)
        || manifest.version.len() > 100
        || manifest.name.trim().is_empty()
        || manifest.name.len() > 80
        || manifest.publisher.trim().is_empty()
        || manifest.publisher.len() > 120
        || manifest
            .publisher_id
            .as_deref()
            .is_some_and(|publisher_id| !valid_publisher_id(publisher_id))
        || manifest
            .description
            .as_ref()
            .is_some_and(|value| value.len() > 500)
        || manifest.capabilities.len() > 32
        || manifest.files.len() > MAX_PACKAGE_FILES - 1
    {
        return Err(PluginError::InvalidManifest(
            "invalid plugin identity or version".into(),
        ));
    }
    if !valid_archive_path(&manifest.entrypoint) || !manifest.entrypoint.ends_with(".wasm") {
        return Err(PluginError::InvalidManifest(
            "entrypoint must be a safe relative .wasm path".into(),
        ));
    }
    if !manifest.files.contains_key(&manifest.entrypoint) {
        return Err(PluginError::InvalidManifest(
            "entrypoint must be listed in files".into(),
        ));
    }
    for (name, hash) in &manifest.files {
        if !valid_archive_path(name)
            || matches!(
                name.as_str(),
                "manifest.json" | "permissions.json" | SIGNATURE_FILE
            )
        {
            return Err(PluginError::InvalidManifest(format!(
                "invalid declared file path: {name}"
            )));
        }
        if hash.len() != 64
            || !hash
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        {
            return Err(PluginError::InvalidManifest(format!(
                "invalid SHA-256 hash for {name}"
            )));
        }
        if !archive_names.contains(name) {
            return Err(PluginError::InvalidManifest(format!(
                "declared file is missing: {name}"
            )));
        }
    }
    if archive_names.iter().any(|name| {
        name != "manifest.json"
            && name != SIGNATURE_FILE
            && !name.ends_with('/')
            && !manifest.files.contains_key(name)
    }) {
        return Err(PluginError::InvalidManifest(
            "package contains undeclared files".into(),
        ));
    }
    let mut capabilities = BTreeSet::new();
    for capability in &manifest.capabilities {
        if capability.version != "1"
            || !supported_capability(&capability.id)
            || capability
                .reason
                .as_ref()
                .is_some_and(|value| value.len() > 240)
        {
            return Err(PluginError::UnsupportedCapability(capability.id.clone()));
        }
        if !capabilities.insert(capability.id.clone()) {
            return Err(PluginError::InvalidManifest(format!(
                "duplicate capability: {}",
                capability.id
            )));
        }
    }
    if let Some(ui) = &manifest.ui {
        if ui.panels.len() > 8 || ui.commands.len() > 16 {
            return Err(PluginError::InvalidManifest(
                "UI contribution limit exceeded".into(),
            ));
        }
        for (items, capability) in [(&ui.panels, "ui.panel"), (&ui.commands, "ui.command")] {
            if !items.is_empty() && !capabilities.contains(capability) {
                return Err(PluginError::InvalidManifest(format!(
                    "UI contribution requires the {capability} capability"
                )));
            }
            let mut ids = BTreeSet::new();
            for item in items {
                if item.id.is_empty()
                    || item.id.len() > 64
                    || !item.id.as_bytes()[0].is_ascii_lowercase()
                        && !item.id.as_bytes()[0].is_ascii_digit()
                    || !item.id.bytes().all(|byte| {
                        byte.is_ascii_lowercase()
                            || byte.is_ascii_digit()
                            || matches!(byte, b'.' | b'_' | b'-')
                    })
                    || item.title.trim().is_empty()
                    || item.title.len() > 80
                    || item
                        .capability
                        .as_deref()
                        .is_some_and(|value| value != capability)
                    || !ids.insert(&item.id)
                {
                    return Err(PluginError::InvalidManifest(
                        "invalid or duplicate UI contribution".into(),
                    ));
                }
            }
        }
    }
    let requests_security = capabilities
        .iter()
        .any(|capability| capability.starts_with("security."));
    if let Some(security) = &manifest.security {
        validate_security_rules(&security.rules).map_err(PluginError::InvalidManifest)?;
        for capability in SECURITY_CAPABILITIES {
            if !capabilities.contains(capability) {
                return Err(PluginError::InvalidManifest(format!(
                    "security contribution requires the {capability} capability"
                )));
            }
        }
    } else if requests_security {
        return Err(PluginError::InvalidManifest(
            "security capabilities require a security contribution with rules".into(),
        ));
    }
    Ok(())
}

fn verify_hashes<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    manifest: &PluginManifest,
) -> Result<()> {
    for (path, expected) in &manifest.files {
        let mut entry = archive
            .by_name(path)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        let mut hasher = Sha256::new();
        let mut buffer = [0_u8; 16 * 1024];
        loop {
            let read = entry
                .read(&mut buffer)
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        let actual = format!("{:x}", hasher.finalize());
        if actual != *expected {
            return Err(PluginError::HashMismatch(path.clone()));
        }
    }
    Ok(())
}

fn valid_archive_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && path.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        })
        && !path.as_bytes().contains(&0)
}

pub fn valid_plugin_id(id: &str) -> bool {
    id.len() <= 160
        && id.contains('.')
        && id.split(['.', '-']).all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

/// Publisher IDs use the same reverse-DNS shape as plugin IDs and are matched
/// only against an explicitly configured local publisher trust store.
pub fn valid_publisher_id(id: &str) -> bool {
    valid_plugin_id(id)
}

fn valid_semver(version: &str) -> bool {
    if version.is_empty()
        || !version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+'))
    {
        return false;
    }
    let mut sections = version.split('+');
    let before_build = sections.next().unwrap_or_default();
    let build = sections.next();
    if sections.next().is_some()
        || build.is_some_and(|section| section.is_empty() || section.split('.').any(str::is_empty))
    {
        return false;
    }
    let mut prerelease_parts = before_build.splitn(2, '-');
    let core = prerelease_parts.next().unwrap_or_default();
    let prerelease = prerelease_parts.next();
    if prerelease.is_some_and(|section| {
        section.is_empty()
            || section.split('.').any(|part| {
                part.is_empty()
                    || (part.len() > 1
                        && part.starts_with('0')
                        && part.bytes().all(|byte| byte.is_ascii_digit()))
            })
    }) {
        return false;
    }
    let parts: Vec<_> = core.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty()
                && (part == &"0" || !part.starts_with('0'))
                && part.bytes().all(|byte| byte.is_ascii_digit())
        })
}

pub fn supported_capability(id: &str) -> bool {
    host_callable_capability(id) || matches!(id, "ui.panel" | "ui.command")
}

/// Capabilities callable through `developaa:plugin/host@1.0.0.call`.
///
/// `ui.panel` and `ui.command` are declarative manifest contributions and
/// cannot be called through the host interface.
pub fn host_callable_capability(id: &str) -> bool {
    matches!(
        id,
        "workspace.projects.read"
            | "diagnostics.read"
            | "git.status.read"
            | "notifications.create"
            | "security.scan.context"
            | "security.files.list"
            | "security.file.read"
            | "security.findings.report"
    )
}

/// Maximum UTF-8 byte length of a notification title.
pub const MAX_NOTIFICATION_TITLE_BYTES: usize = 80;
/// Maximum UTF-8 byte length of a notification message.
pub const MAX_NOTIFICATION_MESSAGE_BYTES: usize = 500;

/// Extract and validate the title and message of a `notifications.create`
/// request. Both hosts use this so the accepted request shape cannot drift from
/// the router's validation. Only `title` and `message` are accepted.
pub fn notification_content(payload: &serde_json::Value) -> Result<(&str, &str)> {
    let object = payload.as_object().ok_or_else(|| {
        PluginError::InvalidCapabilityPayload(
            "notifications.create expects a JSON object request".into(),
        )
    })?;
    if let Some(field) = object
        .keys()
        .find(|field| !matches!(field.as_str(), "title" | "message"))
    {
        return Err(PluginError::InvalidCapabilityPayload(format!(
            "notifications.create request has unexpected field: {field}"
        )));
    }
    let title = object
        .get("title")
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.trim().is_empty() && value.len() <= MAX_NOTIFICATION_TITLE_BYTES)
        .ok_or_else(|| {
            PluginError::InvalidCapabilityPayload(
                "notification title must be 1 to 80 UTF-8 bytes".into(),
            )
        })?;
    let message = object
        .get("message")
        .and_then(serde_json::Value::as_str)
        .filter(|value| value.len() <= MAX_NOTIFICATION_MESSAGE_BYTES)
        .ok_or_else(|| {
            PluginError::InvalidCapabilityPayload(
                "notification message must be at most 500 UTF-8 bytes".into(),
            )
        })?;
    Ok((title, message))
}

/// Extract and validate the single relative `path` field of a
/// `security.file.read` request.
pub fn security_file_read_path(payload: &serde_json::Value) -> Result<String> {
    let object = payload.as_object().ok_or_else(|| {
        PluginError::InvalidCapabilityPayload(
            "security.file.read expects a JSON object request".into(),
        )
    })?;
    if let Some(field) = object.keys().find(|field| field.as_str() != "path") {
        return Err(PluginError::InvalidCapabilityPayload(format!(
            "security.file.read request has unexpected field: {field}"
        )));
    }
    let path = object
        .get("path")
        .and_then(serde_json::Value::as_str)
        .filter(|path| valid_scan_path(path))
        .ok_or_else(|| {
            PluginError::InvalidCapabilityPayload(
                "security.file.read path must be a bounded normalized relative path".into(),
            )
        })?;
    Ok(path.to_string())
}

/// Parse and validate a `security.findings.report` request payload. The
/// extension-specific rule catalog and allowed file list are validated by the
/// scan handler before findings are emitted.
pub fn security_findings_report(payload: &serde_json::Value) -> Result<SecurityFindingsReport> {
    let report: SecurityFindingsReport =
        serde_json::from_value(payload.clone()).map_err(|error| {
            PluginError::InvalidCapabilityPayload(format!(
                "security.findings.report request is invalid: {error}"
            ))
        })?;
    if report.findings.len() > MAX_REPORTED_FINDINGS_PER_CALL {
        return Err(PluginError::InvalidCapabilityPayload(format!(
            "security.findings.report accepts at most {MAX_REPORTED_FINDINGS_PER_CALL} findings per call"
        )));
    }
    for (index, finding) in report.findings.iter().enumerate() {
        validate_finding_input(finding).map_err(|detail| {
            PluginError::InvalidCapabilityPayload(format!(
                "security.findings.report finding {index} is invalid: {detail}"
            ))
        })?;
    }
    Ok(report)
}

/// Validate the request payload for a callable v1 capability.
///
/// Read capabilities accept only an empty JSON object. Notifications accept
/// only a non-whitespace bounded `title` and bounded `message` string. Security
/// capabilities validate their bounded file and finding payloads here; scan
/// context, allowed files, and rule catalog membership are enforced by the
/// handlers. The `ui.*` capabilities are manifest contributions and have no
/// host-call request schema.
pub fn validate_capability_request(capability: &str, payload: &serde_json::Value) -> Result<()> {
    match capability {
        "workspace.projects.read"
        | "diagnostics.read"
        | "git.status.read"
        | "security.scan.context"
        | "security.files.list" => {
            if payload.as_object().is_some_and(|object| object.is_empty()) {
                Ok(())
            } else {
                Err(PluginError::InvalidCapabilityPayload(format!(
                    "{capability} expects an empty JSON object request"
                )))
            }
        }
        "notifications.create" => notification_content(payload).map(|_| ()),
        "security.file.read" => security_file_read_path(payload).map(|_| ()),
        "security.findings.report" => security_findings_report(payload).map(|_| ()),
        "ui.panel" | "ui.command" => Err(PluginError::InvalidCapabilityPayload(format!(
            "{capability} is a manifest UI contribution, not a host-call capability"
        ))),
        _ => Err(PluginError::UnsupportedCapability(capability.to_string())),
    }
}

/// Reduce serialized project summaries to the fields exposed by
/// `workspace.projects.read`. Git, editor activity, and analysis details require
/// their own capabilities and must not leak through the project list.
pub fn project_metadata_payload(projects: &serde_json::Value) -> serde_json::Value {
    const EXPOSED_FIELDS: [&str; 9] = [
        "id",
        "name",
        "rootPath",
        "language",
        "framework",
        "ide",
        "available",
        "lastSeenAt",
        "updatedAt",
    ];
    let items = projects
        .as_array()
        .into_iter()
        .flatten()
        .map(|project| {
            let mut metadata = serde_json::Map::new();
            for field in EXPOSED_FIELDS {
                if let Some(value) = project.get(field) {
                    metadata.insert(field.to_string(), value.clone());
                }
            }
            serde_json::Value::Object(metadata)
        })
        .collect();
    serde_json::Value::Array(items)
}

/// Reduce serialized project summaries to the fields exposed by
/// `git.status.read`. Commit history, changed-file status details, and any
/// other project fields are excluded. Counts default to zero and
/// `changedFiles` defaults to an empty array to keep the response shape
/// stable; `branch` and `upstream` remain optional.
pub fn git_status_payload(projects: &serde_json::Value) -> serde_json::Value {
    const COUNT_FIELDS: [&str; 7] = [
        "ahead",
        "behind",
        "staged",
        "modified",
        "untracked",
        "deleted",
        "renamed",
    ];
    let items = projects
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|project| {
            let git = project.get("git")?.as_object()?;
            let workspace_id = project.get("id")?.clone();
            let project_name = project.get("name")?.clone();
            let mut status = serde_json::Map::new();
            status.insert("isRepository".into(), git.get("isRepository")?.clone());
            for field in ["branch", "upstream"] {
                if let Some(value) = git.get(field) {
                    status.insert(field.into(), value.clone());
                }
            }
            for field in COUNT_FIELDS {
                status.insert(
                    field.into(),
                    git.get(field)
                        .cloned()
                        .unwrap_or_else(|| serde_json::json!(0)),
                );
            }
            status.insert(
                "changedFiles".into(),
                git.get("changedFiles")
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!([])),
            );
            status.insert("collectedAt".into(), git.get("collectedAt")?.clone());
            Some(serde_json::json!({
                "workspaceId": workspace_id,
                "projectName": project_name,
                "git": serde_json::Value::Object(status),
            }))
        })
        .collect();
    serde_json::Value::Array(items)
}

fn response_object<'a>(
    value: &'a serde_json::Value,
    label: &str,
) -> std::result::Result<&'a serde_json::Map<String, serde_json::Value>, String> {
    value
        .as_object()
        .ok_or_else(|| format!("{label} must be a JSON object"))
}

fn response_allows_only(
    object: &serde_json::Map<String, serde_json::Value>,
    allowed: &[&str],
    label: &str,
) -> std::result::Result<(), String> {
    if let Some(field) = object
        .keys()
        .find(|field| !allowed.contains(&field.as_str()))
    {
        return Err(format!("{label} has unexpected field: {field}"));
    }
    Ok(())
}

fn response_require_string(
    object: &serde_json::Map<String, serde_json::Value>,
    field: &str,
    label: &str,
) -> std::result::Result<(), String> {
    match object.get(field) {
        Some(serde_json::Value::String(_)) => Ok(()),
        Some(_) => Err(format!("{label}.{field} must be a string")),
        None => Err(format!("{label}.{field} is required")),
    }
}

fn response_optional_string(
    object: &serde_json::Map<String, serde_json::Value>,
    field: &str,
    label: &str,
) -> std::result::Result<(), String> {
    match object.get(field) {
        None | Some(serde_json::Value::String(_)) => Ok(()),
        Some(_) => Err(format!("{label}.{field} must be a string")),
    }
}

fn response_optional_bool(
    object: &serde_json::Map<String, serde_json::Value>,
    field: &str,
    label: &str,
) -> std::result::Result<(), String> {
    match object.get(field) {
        None | Some(serde_json::Value::Bool(_)) => Ok(()),
        Some(_) => Err(format!("{label}.{field} must be a boolean")),
    }
}

fn response_require_string_array(
    object: &serde_json::Map<String, serde_json::Value>,
    field: &str,
    label: &str,
) -> std::result::Result<(), String> {
    match object.get(field) {
        Some(serde_json::Value::Array(items)) if items.iter().all(|item| item.is_string()) => {
            Ok(())
        }
        Some(_) => Err(format!("{label}.{field} must be an array of strings")),
        None => Err(format!("{label}.{field} is required")),
    }
}

fn response_require_count(
    object: &serde_json::Map<String, serde_json::Value>,
    field: &str,
    label: &str,
) -> std::result::Result<(), String> {
    match object.get(field) {
        Some(value) if value.as_u64().is_some() => Ok(()),
        Some(_) => Err(format!("{label}.{field} must be a non-negative integer")),
        None => Err(format!("{label}.{field} is required")),
    }
}

fn validate_project_metadata_response(
    response: &serde_json::Value,
) -> std::result::Result<(), String> {
    let items = response
        .as_array()
        .ok_or("workspace.projects.read response must be a JSON array")?;
    for (index, item) in items.iter().enumerate() {
        let label = format!("workspace.projects.read response[{index}]");
        let project = response_object(item, &label)?;
        response_allows_only(
            project,
            &[
                "id",
                "name",
                "rootPath",
                "language",
                "framework",
                "ide",
                "available",
                "lastSeenAt",
                "updatedAt",
            ],
            &label,
        )?;
        response_require_string(project, "id", &label)?;
        response_require_string(project, "name", &label)?;
        for field in [
            "rootPath",
            "language",
            "framework",
            "lastSeenAt",
            "updatedAt",
        ] {
            response_optional_string(project, field, &label)?;
        }
        response_optional_bool(project, "available", &label)?;
        if let Some(ide) = project.get("ide") {
            let ide_label = format!("{label}.ide");
            let ide = response_object(ide, &ide_label)?;
            response_allows_only(ide, &["name", "version"], &ide_label)?;
            response_require_string(ide, "name", &ide_label)?;
            response_require_string(ide, "version", &ide_label)?;
        }
    }
    Ok(())
}

fn validate_diagnostics_response(response: &serde_json::Value) -> std::result::Result<(), String> {
    const SEVERITIES: [&str; 4] = ["error", "warning", "information", "hint"];
    let items = response
        .as_array()
        .ok_or("diagnostics.read response must be a JSON array")?;
    for (index, item) in items.iter().enumerate() {
        let label = format!("diagnostics.read response[{index}]");
        let entry = response_object(item, &label)?;
        response_allows_only(entry, &["workspaceId", "projectName", "diagnostic"], &label)?;
        response_require_string(entry, "workspaceId", &label)?;
        response_require_string(entry, "projectName", &label)?;
        let diagnostic_label = format!("{label}.diagnostic");
        let diagnostic = response_object(
            entry
                .get("diagnostic")
                .ok_or_else(|| format!("{diagnostic_label} is required"))?,
            &diagnostic_label,
        )?;
        response_allows_only(
            diagnostic,
            &[
                "file", "severity", "code", "source", "message", "line", "column",
            ],
            &diagnostic_label,
        )?;
        response_require_string(diagnostic, "file", &diagnostic_label)?;
        response_require_string(diagnostic, "message", &diagnostic_label)?;
        match diagnostic.get("severity") {
            Some(serde_json::Value::String(severity))
                if SEVERITIES.contains(&severity.as_str()) => {}
            Some(_) => {
                return Err(format!(
                    "{diagnostic_label}.severity must be error, warning, information, or hint"
                ));
            }
            None => return Err(format!("{diagnostic_label}.severity is required")),
        }
        response_optional_string(diagnostic, "code", &diagnostic_label)?;
        response_optional_string(diagnostic, "source", &diagnostic_label)?;
        response_require_count(diagnostic, "line", &diagnostic_label)?;
        response_require_count(diagnostic, "column", &diagnostic_label)?;
    }
    Ok(())
}

fn validate_git_status_response(response: &serde_json::Value) -> std::result::Result<(), String> {
    let items = response
        .as_array()
        .ok_or("git.status.read response must be a JSON array")?;
    for (index, item) in items.iter().enumerate() {
        let label = format!("git.status.read response[{index}]");
        let entry = response_object(item, &label)?;
        response_allows_only(entry, &["workspaceId", "projectName", "git"], &label)?;
        response_require_string(entry, "workspaceId", &label)?;
        response_require_string(entry, "projectName", &label)?;
        let git_label = format!("{label}.git");
        let git = response_object(
            entry
                .get("git")
                .ok_or_else(|| format!("{git_label} is required"))?,
            &git_label,
        )?;
        response_allows_only(
            git,
            &[
                "isRepository",
                "branch",
                "upstream",
                "ahead",
                "behind",
                "staged",
                "modified",
                "untracked",
                "deleted",
                "renamed",
                "changedFiles",
                "collectedAt",
            ],
            &git_label,
        )?;
        match git.get("isRepository") {
            Some(serde_json::Value::Bool(_)) => {}
            Some(_) => return Err(format!("{git_label}.isRepository must be a boolean")),
            None => return Err(format!("{git_label}.isRepository is required")),
        }
        response_require_string(git, "collectedAt", &git_label)?;
        response_optional_string(git, "branch", &git_label)?;
        response_optional_string(git, "upstream", &git_label)?;
        for field in [
            "ahead",
            "behind",
            "staged",
            "modified",
            "untracked",
            "deleted",
            "renamed",
        ] {
            response_require_count(git, field, &git_label)?;
        }
        response_require_string_array(git, "changedFiles", &git_label)?;
    }
    Ok(())
}

fn validate_notification_response(response: &serde_json::Value) -> std::result::Result<(), String> {
    let label = "notifications.create response";
    let object = response_object(response, label)?;
    response_allows_only(object, &["delivered"], label)?;
    match object.get("delivered") {
        Some(serde_json::Value::Bool(true)) => Ok(()),
        Some(_) => Err(format!("{label}.delivered must be true")),
        None => Err(format!("{label}.delivered is required")),
    }
}

fn parse_security_response<T: DeserializeOwned>(
    capability: &str,
    response: &serde_json::Value,
) -> std::result::Result<T, String> {
    serde_json::from_value(response.clone())
        .map_err(|error| format!("{capability} response is invalid: {error}"))
}

fn validate_security_scan_context_response(
    response: &serde_json::Value,
) -> std::result::Result<(), String> {
    let parsed: SecurityScanContextResponse =
        parse_security_response("security.scan.context", response)?;
    if let Some(workspace_id) = &parsed.workspace_id {
        if workspace_id.trim().is_empty() || workspace_id.len() > 160 {
            return Err("security.scan.context workspaceId is invalid".into());
        }
    }
    if let Some(workspace_name) = &parsed.workspace_name {
        if workspace_name.trim().is_empty() || workspace_name.len() > 200 {
            return Err("security.scan.context workspaceName is invalid".into());
        }
    }
    if parsed.active && (parsed.workspace_id.is_none() || parsed.workspace_name.is_none()) {
        return Err("active security.scan.context requires workspaceId and workspaceName".into());
    }
    Ok(())
}

fn validate_security_file_list_response(
    response: &serde_json::Value,
) -> std::result::Result<(), String> {
    let parsed: SecurityFileList = parse_security_response("security.files.list", response)?;
    if parsed.files.len() > MAX_SCAN_FILES {
        return Err(format!(
            "security.files.list exceeds the {MAX_SCAN_FILES} file limit"
        ));
    }
    let mut seen = BTreeSet::new();
    for file in &parsed.files {
        if !valid_scan_path(file) {
            return Err(format!("security.files.list contains invalid path: {file}"));
        }
        if !seen.insert(file.as_str()) {
            return Err(format!(
                "security.files.list contains duplicate path: {file}"
            ));
        }
    }
    Ok(())
}

fn validate_security_file_read_response(
    response: &serde_json::Value,
) -> std::result::Result<(), String> {
    let parsed: SecurityFileContent = parse_security_response("security.file.read", response)?;
    if !valid_scan_path(&parsed.path) {
        return Err("security.file.read path is invalid".into());
    }
    if parsed.content.len() > MAX_SCAN_FILE_BYTES as usize {
        return Err("security.file.read content exceeds the 1 MB limit".into());
    }
    if parsed.bytes != parsed.content.len() {
        return Err("security.file.read bytes must match content length".into());
    }
    if parsed.content.contains('\0') {
        return Err("security.file.read content must be text".into());
    }
    Ok(())
}

fn validate_security_findings_report_response(
    response: &serde_json::Value,
) -> std::result::Result<(), String> {
    let parsed: SecurityFindingsReportResponse =
        parse_security_response("security.findings.report", response)?;
    if parsed.accepted > MAX_REPORTED_FINDINGS_PER_CALL {
        return Err("security.findings.report accepted count exceeds the request limit".into());
    }
    Ok(())
}

/// Validate a successful host-handler response for a callable v1 capability.
///
/// Invalid handler responses become `HandlerFailed` errors and are audited as
/// failed capability calls. Manifest-only `ui.*` contributions have no
/// host-call response schema.
pub fn validate_capability_response(capability: &str, response: &serde_json::Value) -> Result<()> {
    let validation = match capability {
        "workspace.projects.read" => validate_project_metadata_response(response),
        "diagnostics.read" => validate_diagnostics_response(response),
        "git.status.read" => validate_git_status_response(response),
        "notifications.create" => validate_notification_response(response),
        "security.scan.context" => validate_security_scan_context_response(response),
        "security.files.list" => validate_security_file_list_response(response),
        "security.file.read" => validate_security_file_read_response(response),
        "security.findings.report" => validate_security_findings_report_response(response),
        "ui.panel" | "ui.command" => Err(format!(
            "{capability} is a manifest UI contribution with no host-call response"
        )),
        _ => return Err(PluginError::UnsupportedCapability(capability.to_string())),
    };
    validation.map_err(|detail| PluginError::HandlerFailed {
        capability: capability.to_string(),
        detail: format!("handler returned an invalid response: {detail}"),
    })
}

/// Validate and atomically install a `.dap` package into the local plugin store.
/// The caller is responsible for obtaining user consent before invoking this.
///
/// Publisher trust is checked against the default local trust store path next
/// to the plugin store. Untrusted side-loads remain allowed when no local
/// publisher policy applies.
pub fn install_package(
    package_path: impl AsRef<Path>,
    store_path: impl AsRef<Path>,
) -> Result<PathBuf> {
    let trust_store_path = trust::default_publisher_trust_store_path(&store_path)?;
    install_package_with_trust(package_path, store_path, trust_store_path)
}

/// Validate and atomically install a `.dap` package with an explicit local
/// publisher trust store path.
pub fn install_package_with_trust(
    package_path: impl AsRef<Path>,
    store_path: impl AsRef<Path>,
    trust_store_path: impl AsRef<Path>,
) -> Result<PathBuf> {
    let validated = validate_package(package_path)?;
    trust::verify_publisher_for_install(
        trust_store_path,
        &validated.manifest,
        validated.signature.as_ref(),
    )?;
    let store_path = store_path.as_ref();
    fs::create_dir_all(store_path).map_err(|error| {
        PluginError::InvalidPackage(format!("cannot create plugin store: {error}"))
    })?;
    let store = store_path.canonicalize().map_err(|error| {
        PluginError::InvalidPackage(format!("cannot resolve plugin store: {error}"))
    })?;
    trust::verify_trusted_signer(&store, &validated.manifest, validated.signature.as_ref())?;
    let plugin_root = store.join(&validated.manifest.id);
    match fs::symlink_metadata(&plugin_root) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            return Err(PluginError::InvalidPackage(
                "plugin store path is not a real directory".into(),
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(&plugin_root)
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        }
        Err(error) => return Err(PluginError::InvalidPackage(error.to_string())),
    }
    let plugin_root = plugin_root
        .canonicalize()
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    if plugin_root.parent() != Some(store.as_path()) {
        return Err(PluginError::InvalidPackage(
            "plugin path escaped local store".into(),
        ));
    }
    let version = plugin_root.join(&validated.manifest.version);
    if version.exists() {
        return Err(PluginError::InvalidPackage(
            "this plugin version is already installed".into(),
        ));
    }
    let sequence = INSTALL_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let staging = plugin_root.join(format!(".install-{}-{sequence}", std::process::id()));
    fs::create_dir(&staging).map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    let install_result = extract_validated_package(&validated, &staging);
    if let Err(error) = install_result {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    if version.exists() {
        let _ = fs::remove_dir_all(&staging);
        return Err(PluginError::InvalidPackage(
            "this plugin version is already installed".into(),
        ));
    }
    fs::rename(&staging, &version).map_err(|error| {
        let _ = fs::remove_dir_all(&staging);
        PluginError::InvalidPackage(format!("could not commit plugin install: {error}"))
    })?;
    if let Err(error) =
        trust::remember_trusted_signer(&store, &validated.manifest, validated.signature.as_ref())
    {
        let _ = fs::remove_dir_all(&version);
        return Err(error);
    }
    Ok(version)
}

pub fn install_package_with_grants(
    package_path: impl AsRef<Path>,
    store_path: impl AsRef<Path>,
    grants: BTreeSet<String>,
) -> Result<PathBuf> {
    let trust_store_path = trust::default_publisher_trust_store_path(&store_path)?;
    install_package_with_grants_and_trust(package_path, store_path, trust_store_path, grants)
}

/// Validate and install a package with explicit permission grants and an
/// explicit local publisher trust store path.
pub fn install_package_with_grants_and_trust(
    package_path: impl AsRef<Path>,
    store_path: impl AsRef<Path>,
    trust_store_path: impl AsRef<Path>,
    grants: BTreeSet<String>,
) -> Result<PathBuf> {
    let store_path = store_path.as_ref().to_path_buf();
    let validated = validate_package(package_path.as_ref())?;
    let previous_trusted_signer = trust::read_trusted_signer(&store_path, &validated.manifest.id)?;
    let requested: BTreeSet<_> = validated
        .manifest
        .capabilities
        .iter()
        .map(|capability| capability.id.clone())
        .collect();
    if !grants.is_subset(&requested) {
        return Err(PluginError::InvalidManifest(
            "a permission was granted that the plugin did not request".into(),
        ));
    }
    if !installed_plugin_versions(&store_path, &validated.manifest.id)?.is_empty()
        && validated.signature.is_none()
    {
        return Err(PluginError::InvalidManifest(
            "installing another version of an installed plugin requires a signed package".into(),
        ));
    }
    let installed = install_package_with_trust(package_path, &store_path, trust_store_path)?;
    let permissions = PluginPermissions {
        granted_capabilities: grants,
    };
    let encoded = serde_json::to_vec_pretty(&permissions)
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    let permissions_path = installed.join("permissions.json");
    let write_result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&permissions_path)?;
        file.write_all(&encoded)?;
        file.sync_all()
    })();
    if let Err(error) = write_result {
        let _ = fs::remove_dir_all(&installed);
        if previous_trusted_signer.is_none() {
            let _ = trust::clear_trusted_signer(&store_path, &validated.manifest.id);
        }
        return Err(PluginError::InvalidPackage(format!(
            "could not save plugin permissions: {error}"
        )));
    }
    if let Err(error) = set_active_version(
        &store_path,
        &validated.manifest.id,
        &validated.manifest.version,
    ) {
        let _ = fs::remove_dir_all(&installed);
        if previous_trusted_signer.is_none() {
            let _ = trust::clear_trusted_signer(&store_path, &validated.manifest.id);
        }
        return Err(error);
    }
    Ok(installed)
}

pub fn read_permissions(installed_path: impl AsRef<Path>) -> Result<PluginPermissions> {
    let path = installed_path.as_ref().join("permissions.json");
    let metadata = fs::symlink_metadata(&path)
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > 64 * 1024 {
        return Err(PluginError::InvalidPackage(
            "plugin permission record is invalid".into(),
        ));
    }
    let permissions: PluginPermissions = serde_json::from_slice(
        &fs::read(path).map_err(|error| PluginError::InvalidPackage(error.to_string()))?,
    )
    .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    if permissions
        .granted_capabilities
        .iter()
        .any(|capability| !supported_capability(capability))
    {
        return Err(PluginError::InvalidPackage(
            "plugin permission record contains an unsupported capability".into(),
        ));
    }
    Ok(permissions)
}

pub fn validate_installed_package(path: impl AsRef<Path>) -> Result<InstalledPackage> {
    let root = path.as_ref();
    let metadata = fs::symlink_metadata(root)
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(PluginError::InvalidPackage(
            "installed plugin path is not a real directory".into(),
        ));
    }
    let root = root
        .canonicalize()
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    let manifest_path = root.join("manifest.json");
    let manifest_metadata = fs::symlink_metadata(&manifest_path)
        .map_err(|error| PluginError::InvalidManifest(error.to_string()))?;
    if manifest_metadata.file_type().is_symlink()
        || !manifest_metadata.is_file()
        || manifest_metadata.len() > 256 * 1024
    {
        return Err(PluginError::InvalidManifest(
            "installed manifest is invalid".into(),
        ));
    }
    let manifest: PluginManifest = serde_json::from_slice(
        &fs::read(&manifest_path)
            .map_err(|error| PluginError::InvalidManifest(error.to_string()))?,
    )
    .map_err(|error| PluginError::InvalidManifest(error.to_string()))?;

    let mut file_paths = BTreeSet::new();
    let mut total_bytes = 0_u64;
    let mut count = 0_usize;
    collect_installed_files(&root, &root, &mut file_paths, &mut total_bytes, &mut count)?;
    if !file_paths.contains("manifest.json") {
        return Err(PluginError::InvalidManifest(
            "installed manifest is missing".into(),
        ));
    }
    let manifest_files: BTreeSet<_> = file_paths
        .iter()
        .filter(|path| path.as_str() != "permissions.json" && path.as_str() != SIGNATURE_FILE)
        .cloned()
        .collect();
    validate_manifest(&manifest, &manifest_files)?;
    for (relative, expected) in &manifest.files {
        let mut file = File::open(root.join(relative))
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        let mut hasher = Sha256::new();
        let mut buffer = [0_u8; 16 * 1024];
        loop {
            let read = file
                .read(&mut buffer)
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        if format!("{:x}", hasher.finalize()) != *expected {
            return Err(PluginError::HashMismatch(relative.clone()));
        }
    }
    let signature = match fs::symlink_metadata(root.join(SIGNATURE_FILE)) {
        Ok(metadata)
            if metadata.file_type().is_symlink()
                || !metadata.is_file()
                || metadata.len() > 8 * 1024 =>
        {
            return Err(PluginError::InvalidPackage(
                "installed package signature is invalid".into(),
            ));
        }
        Ok(_) => {
            let signature: PluginSignature = serde_json::from_slice(
                &fs::read(root.join(SIGNATURE_FILE))
                    .map_err(|error| PluginError::InvalidPackage(error.to_string()))?,
            )
            .map_err(|error| {
                PluginError::InvalidPackage(format!("installed signature is invalid: {error}"))
            })?;
            signing::verify_signature(&manifest, &signature)?;
            Some(signature)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(PluginError::InvalidPackage(error.to_string())),
    };
    Ok(InstalledPackage {
        manifest,
        install_path: root,
        signature,
    })
}

fn collect_installed_files(
    root: &Path,
    current: &Path,
    files: &mut BTreeSet<String>,
    total_bytes: &mut u64,
    count: &mut usize,
) -> Result<()> {
    for entry in
        fs::read_dir(current).map_err(|error| PluginError::InvalidPackage(error.to_string()))?
    {
        let entry = entry.map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        let kind = entry
            .file_type()
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        if kind.is_symlink() {
            return Err(PluginError::InvalidPackage(
                "symlinks are forbidden in installed plugins".into(),
            ));
        }
        let path = entry.path();
        let relative = path
            .strip_prefix(root)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        let name = relative.to_string_lossy().replace('\\', "/");
        if !valid_archive_path(&name) {
            return Err(PluginError::InvalidPackage(
                "unsafe installed plugin file path".into(),
            ));
        }
        if kind.is_dir() {
            collect_installed_files(root, &path, files, total_bytes, count)?;
        } else if kind.is_file() {
            *count += 1;
            if *count > MAX_PACKAGE_FILES {
                return Err(PluginError::InvalidPackage(
                    "installed plugin contains too many files".into(),
                ));
            }
            *total_bytes = total_bytes.saturating_add(
                entry
                    .metadata()
                    .map_err(|error| PluginError::InvalidPackage(error.to_string()))?
                    .len(),
            );
            if *total_bytes > MAX_UNPACKED_BYTES {
                return Err(PluginError::InvalidPackage(
                    "installed plugin exceeds the 64 MB limit".into(),
                ));
            }
            if !files.insert(name) {
                return Err(PluginError::InvalidPackage(
                    "duplicate installed plugin path".into(),
                ));
            }
        } else {
            return Err(PluginError::InvalidPackage(
                "unsupported file type in installed plugin".into(),
            ));
        }
    }
    Ok(())
}

fn extract_validated_package(package: &ValidatedPackage, destination: &Path) -> Result<()> {
    let mut archive = zip::ZipArchive::new(
        File::open(&package.archive_path)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?,
    )
    .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        let Some(relative) = entry.enclosed_name() else {
            return Err(PluginError::InvalidPackage(
                "archive path escapes package root".into(),
            ));
        };
        if entry.is_dir() {
            fs::create_dir_all(destination.join(relative))
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
            continue;
        }
        let target = destination.join(relative);
        let parent = target
            .parent()
            .ok_or_else(|| PluginError::InvalidPackage("invalid package file path".into()))?;
        fs::create_dir_all(parent)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        let mut written = 0_u64;
        let mut buffer = [0_u8; 16 * 1024];
        loop {
            let count = entry
                .read(&mut buffer)
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
            if count == 0 {
                break;
            }
            written = written.saturating_add(count as u64);
            if written > MAX_UNPACKED_BYTES {
                return Err(PluginError::InvalidPackage(
                    "package extraction limit exceeded".into(),
                ));
            }
            output
                .write_all(&buffer[..count])
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        }
    }
    Ok(())
}

pub fn list_installed(store_path: impl AsRef<Path>) -> Result<Vec<PathBuf>> {
    let store_path = store_path.as_ref();
    if !store_path.exists() {
        return Ok(Vec::new());
    }
    let store = store_path.canonicalize().map_err(|error| {
        PluginError::InvalidPackage(format!("cannot resolve plugin store: {error}"))
    })?;
    let entries = fs::read_dir(store).map_err(|error| {
        PluginError::InvalidPackage(format!("cannot read plugin store: {error}"))
    })?;
    let mut versions = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        let metadata = entry
            .file_type()
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        if !metadata.is_dir() || metadata.is_symlink() {
            continue;
        }
        for version in fs::read_dir(entry.path())
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?
        {
            let version =
                version.map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
            let metadata = version
                .file_type()
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
            if metadata.is_dir()
                && !metadata.is_symlink()
                && version.path().join("manifest.json").is_file()
            {
                versions.push(
                    version
                        .path()
                        .canonicalize()
                        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?,
                );
            }
        }
    }
    versions.sort();
    Ok(versions)
}

/// Return the installed versions of one plugin in ascending SemVer order.
///
/// A missing plugin store is treated as empty. Invalid manifests in the store
/// are surfaced instead of being silently skipped.
pub fn installed_plugin_versions(
    store_path: impl AsRef<Path>,
    plugin_id: &str,
) -> Result<Vec<String>> {
    if !valid_plugin_id(plugin_id) {
        return Err(PluginError::InvalidPackage("invalid plugin ID".into()));
    }
    let store_path = store_path.as_ref();
    if !store_path.exists() {
        return Ok(Vec::new());
    }
    let mut versions = Vec::new();
    for path in list_installed(store_path)? {
        let manifest: PluginManifest = serde_json::from_slice(
            &fs::read(path.join("manifest.json"))
                .map_err(|error| PluginError::InvalidManifest(error.to_string()))?,
        )
        .map_err(|error| PluginError::InvalidManifest(error.to_string()))?;
        if manifest.id == plugin_id {
            versions.push(manifest.version);
        }
    }
    versions.sort_by(|left, right| {
        semver::Version::parse(left)
            .ok()
            .cmp(&semver::Version::parse(right).ok())
    });
    Ok(versions)
}

pub fn is_plugin_enabled(
    installed_path: impl AsRef<Path>,
    store_path: impl AsRef<Path>,
) -> Result<bool> {
    let (store, plugin_id, version) =
        installed_identity(installed_path.as_ref(), store_path.as_ref())?;
    let Some(state_dir) = plugin_state_dir(&store, &plugin_id, false)? else {
        return Ok(true);
    };
    let marker = state_dir.join(format!("{version}.disabled"));
    match fs::symlink_metadata(&marker) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => Err(
            PluginError::InvalidPackage("plugin enabled-state marker is invalid".into()),
        ),
        Ok(_) => Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(PluginError::InvalidPackage(error.to_string())),
    }
}

pub fn set_plugin_enabled(
    installed_path: impl AsRef<Path>,
    store_path: impl AsRef<Path>,
    enabled: bool,
) -> Result<()> {
    validate_installed_package(installed_path.as_ref())?;
    let (store, plugin_id, version) =
        installed_identity(installed_path.as_ref(), store_path.as_ref())?;
    let plugin_state = plugin_state_dir(&store, &plugin_id, true)?.ok_or_else(|| {
        PluginError::InvalidPackage("plugin state directory is unavailable".into())
    })?;
    let marker = plugin_state.join(format!("{version}.disabled"));
    if enabled {
        match fs::symlink_metadata(&marker) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
                return Err(PluginError::InvalidPackage(
                    "plugin enabled-state marker is invalid".into(),
                ));
            }
            Ok(_) => fs::remove_file(marker)
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(PluginError::InvalidPackage(error.to_string())),
        }
    } else {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(marker)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    }
    Ok(())
}

/// Read the installed version selected for normal launch and UI display.
///
/// Older stores have no pointer. In that case every installed version remains
/// usable and `is_plugin_active` reports true for compatibility.
pub fn read_active_version(
    store_path: impl AsRef<Path>,
    plugin_id: &str,
) -> Result<Option<String>> {
    if !valid_plugin_id(plugin_id) {
        return Err(PluginError::InvalidPackage("invalid plugin ID".into()));
    }
    let store = store_path.as_ref();
    let Some(state_dir) = plugin_state_dir(store, plugin_id, false)? else {
        return Ok(None);
    };
    let path = state_dir.join("active");
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(PluginError::InvalidPackage(error.to_string())),
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > 100 {
        return Err(PluginError::InvalidPackage(
            "plugin active-version marker is invalid".into(),
        ));
    }
    let version = fs::read_to_string(&path)
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    let version = version.trim();
    if !valid_semver(version) {
        return Err(PluginError::InvalidPackage(
            "plugin active-version marker is invalid".into(),
        ));
    }
    Ok(Some(version.to_string()))
}

/// Select an already installed version as the active version.
pub fn set_active_version(
    store_path: impl AsRef<Path>,
    plugin_id: &str,
    version: &str,
) -> Result<()> {
    if !valid_plugin_id(plugin_id) || !valid_semver(version) {
        return Err(PluginError::InvalidPackage(
            "invalid plugin identity for active version".into(),
        ));
    }
    let store = store_path.as_ref();
    let version_path = store.join(plugin_id).join(version);
    let metadata = fs::symlink_metadata(&version_path)
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    if metadata.file_type().is_symlink()
        || !metadata.is_dir()
        || !version_path.join("manifest.json").is_file()
    {
        return Err(PluginError::InvalidPackage(format!(
            "plugin {plugin_id} {version} is not installed"
        )));
    }
    let state_dir = plugin_state_dir(store, plugin_id, true)?.ok_or_else(|| {
        PluginError::InvalidPackage("plugin state directory is unavailable".into())
    })?;
    let marker = state_dir.join("active");
    if let Ok(metadata) = fs::symlink_metadata(&marker) {
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(PluginError::InvalidPackage(
                "plugin active-version marker is invalid".into(),
            ));
        }
    }
    let sequence = INSTALL_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temporary = state_dir.join(format!(".active-{}-{sequence}.tmp", std::process::id()));
    fs::write(&temporary, version.as_bytes())
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    if marker.exists() {
        fs::remove_file(&marker).map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    }
    fs::rename(&temporary, &marker).map_err(|error| {
        let _ = fs::remove_file(&temporary);
        PluginError::InvalidPackage(error.to_string())
    })
}

pub fn is_plugin_active(
    installed_path: impl AsRef<Path>,
    store_path: impl AsRef<Path>,
) -> Result<bool> {
    let (store, plugin_id, version) =
        installed_identity(installed_path.as_ref(), store_path.as_ref())?;
    Ok(read_active_version(&store, &plugin_id)?
        .map(|active| active == version)
        .unwrap_or(true))
}

fn clear_active_version(store: &Path, plugin_id: &str) -> Result<()> {
    let Some(state_dir) = plugin_state_dir(store, plugin_id, false)? else {
        return Ok(());
    };
    let marker = state_dir.join("active");
    match fs::symlink_metadata(&marker) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => Err(
            PluginError::InvalidPackage("plugin active-version marker is invalid".into()),
        ),
        Ok(_) => {
            fs::remove_file(marker).map_err(|error| PluginError::InvalidPackage(error.to_string()))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(PluginError::InvalidPackage(error.to_string())),
    }
}

fn plugin_state_dir(store: &Path, plugin_id: &str, create: bool) -> Result<Option<PathBuf>> {
    let root = store.join(".state");
    let plugin = root.join(plugin_id);
    for path in [&root, &plugin] {
        match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err(PluginError::InvalidPackage(
                    "plugin state path is not a real directory".into(),
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound && !create => {
                return Ok(None);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(path)
                    .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
            }
            Err(error) => return Err(PluginError::InvalidPackage(error.to_string())),
        }
    }
    Ok(Some(plugin))
}

fn installed_identity(
    installed_path: &Path,
    store_path: &Path,
) -> Result<(PathBuf, String, String)> {
    let store = store_path.canonicalize().map_err(|error| {
        PluginError::InvalidPackage(format!("cannot resolve plugin store: {error}"))
    })?;
    let metadata = fs::symlink_metadata(installed_path)
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(PluginError::InvalidPackage(
            "installed plugin path is invalid".into(),
        ));
    }
    let installed = installed_path
        .canonicalize()
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    if installed.parent().and_then(Path::parent) != Some(store.as_path()) {
        return Err(PluginError::InvalidPackage(
            "plugin path is outside its store".into(),
        ));
    }
    let plugin_id = installed
        .parent()
        .and_then(Path::file_name)
        .and_then(|value| value.to_str())
        .ok_or_else(|| PluginError::InvalidPackage("invalid plugin ID path".into()))?
        .to_string();
    let version = installed
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| PluginError::InvalidPackage("invalid plugin version path".into()))?
        .to_string();
    if !valid_plugin_id(&plugin_id) || !valid_semver(&version) {
        return Err(PluginError::InvalidPackage(
            "invalid plugin store identity".into(),
        ));
    }
    Ok((store, plugin_id, version))
}

pub fn uninstall_package(
    installed_path: impl AsRef<Path>,
    store_path: impl AsRef<Path>,
) -> Result<()> {
    let store = store_path.as_ref().canonicalize().map_err(|error| {
        PluginError::InvalidPackage(format!("cannot resolve plugin store: {error}"))
    })?;
    let installed = installed_path.as_ref();
    let metadata = fs::symlink_metadata(installed)
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(PluginError::InvalidPackage(
            "installed plugin path is not a real directory".into(),
        ));
    }
    let installed = installed
        .canonicalize()
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    if !installed.starts_with(&store) || installed == store {
        return Err(PluginError::InvalidPackage(
            "refusing to remove a path outside the plugin store".into(),
        ));
    }
    if installed.parent().and_then(Path::parent) != Some(store.as_path()) {
        return Err(PluginError::InvalidPackage(
            "plugin removal must target one installed version".into(),
        ));
    }
    let plugin_id = installed
        .parent()
        .and_then(Path::file_name)
        .and_then(|value| value.to_str())
        .ok_or_else(|| PluginError::InvalidPackage("invalid plugin ID path".into()))?;
    let version = installed
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| PluginError::InvalidPackage("invalid plugin version path".into()))?;
    let marker = plugin_state_dir(&store, plugin_id, false)?
        .map(|state_dir| state_dir.join(format!("{version}.disabled")));
    if let Some(marker) = &marker {
        if let Ok(metadata) = fs::symlink_metadata(marker) {
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                return Err(PluginError::InvalidPackage(
                    "plugin enabled-state marker is invalid".into(),
                ));
            }
        }
    }
    let plugin_root = installed
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| PluginError::InvalidPackage("invalid plugin path".into()))?;
    fs::remove_dir_all(&installed)
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    if let Some(marker) = marker.filter(|path| path.exists()) {
        fs::remove_file(marker).map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    }
    if read_active_version(&store, plugin_id)?.as_deref() == Some(version) {
        let remaining = installed_versions_in(&plugin_root)?;
        if let Some(next) = remaining.last() {
            set_active_version(&store, plugin_id, next)?;
        } else {
            clear_active_version(&store, plugin_id)?;
        }
    }
    if installed_versions_in(&plugin_root)?.is_empty() {
        trust::clear_trusted_signer(&store, plugin_id)?;
    }
    Ok(())
}

fn installed_versions_in(plugin_root: &Path) -> Result<Vec<String>> {
    let mut versions = Vec::new();
    for entry in
        fs::read_dir(plugin_root).map_err(|error| PluginError::InvalidPackage(error.to_string()))?
    {
        let entry = entry.map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        let metadata = entry
            .file_type()
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        if !metadata.is_dir() || metadata.is_symlink() {
            continue;
        }
        let Some(version) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if valid_semver(&version) && entry.path().join("manifest.json").is_file() {
            versions.push(version);
        }
    }
    versions.sort_by(|left, right| {
        semver::Version::parse(left)
            .ok()
            .cmp(&semver::Version::parse(right).ok())
    });
    Ok(versions)
}

type CapabilityHandler =
    dyn Fn(&serde_json::Value) -> Result<serde_json::Value> + Send + Sync + 'static;

#[derive(Clone)]
struct AuditContext {
    store: PathBuf,
    plugin_id: String,
    version: String,
    publisher: String,
}

pub struct CapabilityRouter {
    grants: HashMap<String, BTreeSet<String>>,
    handlers: HashMap<String, Arc<CapabilityHandler>>,
    handler_timeout: Duration,
    call_limit: usize,
    calls: AtomicUsize,
    audit: Option<AuditContext>,
}

impl CapabilityRouter {
    pub fn new() -> Self {
        Self::with_handler_timeout_inner(DEFAULT_HANDLER_TIMEOUT)
    }

    /// Create a router with a bounded wait for each registered host handler.
    ///
    /// The timeout bounds how long the guest waits for a handler result; it
    /// cannot forcibly stop a handler that is still running on its worker
    /// thread once the deadline passes.
    pub fn with_handler_timeout(timeout: Duration) -> Result<Self> {
        if timeout.is_zero() {
            return Err(PluginError::InvalidPackage(
                "host handler timeout must be non-zero".into(),
            ));
        }
        Ok(Self::with_handler_timeout_inner(timeout))
    }

    /// Create a router that allows a bounded number of host capability calls
    /// per plugin invocation. Every capability dispatch through the router
    /// counts, including denied calls and calls with invalid request payload
    /// shapes. Exceeding the limit returns `CallLimitExceeded` without
    /// dispatching a handler; only the first excess call is audited, and later
    /// excess calls return the error without appending more audit events.
    pub fn with_call_limit(call_limit: usize) -> Result<Self> {
        if call_limit == 0 {
            return Err(PluginError::InvalidPackage(
                "capability call limit must be non-zero".into(),
            ));
        }
        Ok(Self::with_limits_inner(DEFAULT_HANDLER_TIMEOUT, call_limit))
    }

    fn with_handler_timeout_inner(timeout: Duration) -> Self {
        Self::with_limits_inner(timeout, DEFAULT_CAPABILITY_CALL_LIMIT)
    }

    fn with_limits_inner(timeout: Duration, call_limit: usize) -> Self {
        Self {
            grants: HashMap::new(),
            handlers: HashMap::new(),
            handler_timeout: timeout,
            call_limit,
            calls: AtomicUsize::new(0),
            audit: None,
        }
    }

    pub fn handler_timeout(&self) -> Duration {
        self.handler_timeout
    }

    pub fn call_limit(&self) -> usize {
        self.call_limit
    }

    /// Record denied or failed capability calls in the local plugin audit log.
    pub fn enable_audit(
        &mut self,
        store_path: impl AsRef<Path>,
        plugin_id: impl Into<String>,
        version: impl Into<String>,
        publisher: impl Into<String>,
    ) {
        self.audit = Some(AuditContext {
            store: store_path.as_ref().to_path_buf(),
            plugin_id: plugin_id.into(),
            version: version.into(),
            publisher: publisher.into(),
        });
    }

    pub fn grant(
        &mut self,
        plugin_id: impl Into<String>,
        capability: impl Into<String>,
    ) -> Result<()> {
        let capability = capability.into();
        if !supported_capability(&capability) {
            return Err(PluginError::UnsupportedCapability(capability));
        }
        self.grants
            .entry(plugin_id.into())
            .or_default()
            .insert(capability);
        Ok(())
    }

    pub fn register_handler<F>(&mut self, capability: impl Into<String>, handler: F) -> Result<()>
    where
        F: Fn(&serde_json::Value) -> Result<serde_json::Value> + Send + Sync + 'static,
    {
        let capability = capability.into();
        if !host_callable_capability(&capability) {
            return Err(PluginError::UnsupportedCapability(capability));
        }
        self.handlers.insert(capability, Arc::new(handler));
        Ok(())
    }

    pub fn dispatch(
        &self,
        plugin_id: &str,
        capability: &str,
        payload: &serde_json::Value,
    ) -> Result<serde_json::Value> {
        let sequence = self.calls.fetch_add(1, Ordering::AcqRel);
        let result = if sequence >= self.call_limit {
            Err(PluginError::CallLimitExceeded {
                capability: capability.to_string(),
                limit: self.call_limit,
            })
        } else {
            self.dispatch_inner(plugin_id, capability, payload)
        };
        if let (Err(error), Some(audit)) = (&result, &self.audit) {
            // Audit the first call rejected by the quota, then stop writing
            // audit entries so a looping guest cannot amplify log writes.
            let should_audit = !matches!(error, PluginError::CallLimitExceeded { .. })
                || sequence == self.call_limit;
            if should_audit {
                audit::append_audit_failure(
                    &audit.store,
                    &audit.plugin_id,
                    &audit.version,
                    &audit.publisher,
                    capability,
                    error,
                );
            }
        }
        result
    }

    fn dispatch_inner(
        &self,
        plugin_id: &str,
        capability: &str,
        payload: &serde_json::Value,
    ) -> Result<serde_json::Value> {
        let encoded = serde_json::to_vec(payload)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        if encoded.len() > MAX_CAPABILITY_PAYLOAD_BYTES {
            return Err(PluginError::PayloadTooLarge);
        }
        if !self
            .grants
            .get(plugin_id)
            .is_some_and(|grants| grants.contains(capability))
        {
            return Err(PluginError::PermissionDenied(capability.to_string()));
        }
        validate_capability_request(capability, payload)?;
        let handler = Arc::clone(
            self.handlers
                .get(capability)
                .ok_or_else(|| PluginError::NoHandler(capability.to_string()))?,
        );
        let result = invoke_handler(capability, handler, payload.clone(), self.handler_timeout)?;
        if serde_json::to_vec(&result)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?
            .len()
            > MAX_CAPABILITY_PAYLOAD_BYTES
        {
            return Err(PluginError::PayloadTooLarge);
        }
        validate_capability_response(capability, &result)?;
        Ok(result)
    }
}

fn invoke_handler(
    capability: &str,
    handler: Arc<CapabilityHandler>,
    payload: serde_json::Value,
    timeout: Duration,
) -> Result<serde_json::Value> {
    let (sender, receiver) = mpsc::sync_channel(1);
    let started = Instant::now();
    let thread = std::thread::Builder::new()
        .name("developaa-plugin-handler".into())
        .spawn(move || {
            let _ = sender.send(handler(&payload));
        })
        .map_err(|error| PluginError::HandlerFailed {
            capability: capability.to_string(),
            detail: format!("could not start handler thread: {error}"),
        })?;
    match receiver.recv_timeout(timeout.saturating_sub(started.elapsed())) {
        Ok(result) => {
            let _ = thread.join();
            result
        }
        Err(mpsc::RecvTimeoutError::Timeout) => Err(PluginError::HandlerTimeout {
            capability: capability.to_string(),
            timeout,
        }),
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            let _ = thread.join();
            Err(PluginError::HandlerFailed {
                capability: capability.to_string(),
                detail: "handler panicked".into(),
            })
        }
    }
}

impl Default for CapabilityRouter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_metadata_excludes_git_activity_and_analysis() {
        let projects = serde_json::json!([{
            "id": "ws-1",
            "name": "Example",
            "rootPath": "/projects/example",
            "language": "Rust",
            "framework": "Tauri",
            "ide": {"name": "VS Code", "version": "1.0"},
            "available": true,
            "analysis": {"errors": 2},
            "git": {"branch": "main"},
            "activity": {"activeFile": "src/secret.rs"},
            "lastSeenAt": "2026-01-01T00:00:00Z",
            "updatedAt": "2026-01-01T00:00:00Z"
        }]);
        let payload = project_metadata_payload(&projects);
        let project = &payload[0];
        assert_eq!(project["name"], "Example");
        assert_eq!(project["framework"], "Tauri");
        assert!(project.get("analysis").is_none());
        assert!(project.get("git").is_none());
        assert!(project.get("activity").is_none());
    }

    #[test]
    fn router_requires_a_grant_and_registered_handler() {
        let project_response = serde_json::json!([{
            "id": "ws-1",
            "name": "Example",
            "rootPath": "/projects/example",
            "language": "Rust",
            "ide": {"name": "VS Code", "version": "1.0"},
            "available": true,
            "lastSeenAt": "2026-01-01T00:00:00Z",
            "updatedAt": "2026-01-01T00:00:00Z"
        }]);
        let mut router = CapabilityRouter::new();
        let handler_response = project_response.clone();
        router
            .register_handler("workspace.projects.read", move |_| {
                Ok(handler_response.clone())
            })
            .unwrap();
        let payload = serde_json::json!({});
        assert!(matches!(
            router.dispatch("sample.plugin", "workspace.projects.read", &payload),
            Err(PluginError::PermissionDenied(_))
        ));
        router
            .grant("sample.plugin", "workspace.projects.read")
            .unwrap();
        assert_eq!(
            router
                .dispatch("sample.plugin", "workspace.projects.read", &payload)
                .unwrap(),
            project_response
        );
    }

    #[test]
    fn capability_responses_enforce_the_documented_shapes() {
        let valid_projects = serde_json::json!([{
            "id": "ws-1",
            "name": "Example",
            "rootPath": "/projects/example",
            "language": "Rust",
            "framework": "Tauri",
            "ide": {"name": "VS Code", "version": "1.0"},
            "available": true,
            "lastSeenAt": "2026-01-01T00:00:00Z",
            "updatedAt": "2026-01-01T00:00:00Z"
        }]);
        let valid_diagnostics = serde_json::json!([{
            "workspaceId": "ws-1",
            "projectName": "Example",
            "diagnostic": {
                "file": "src/lib.rs",
                "severity": "error",
                "code": "E0308",
                "source": "rustc",
                "message": "mismatched types",
                "line": 12,
                "column": 7
            }
        }]);
        let valid_git = serde_json::json!([{
            "workspaceId": "ws-1",
            "projectName": "Example",
            "git": {
                "isRepository": true,
                "branch": "main",
                "upstream": "origin/main",
                "ahead": 1,
                "behind": 0,
                "staged": 2,
                "modified": 3,
                "untracked": 4,
                "deleted": 0,
                "renamed": 0,
                "changedFiles": ["src/lib.rs"],
                "collectedAt": "2026-01-01T00:00:00Z"
            }
        }]);
        let valid_notification = serde_json::json!({ "delivered": true });

        assert!(validate_capability_response("workspace.projects.read", &valid_projects).is_ok());
        assert!(
            validate_capability_response("workspace.projects.read", &serde_json::json!([])).is_ok()
        );
        assert!(validate_capability_response("diagnostics.read", &valid_diagnostics).is_ok());
        assert!(validate_capability_response("diagnostics.read", &serde_json::json!([])).is_ok());
        assert!(validate_capability_response("git.status.read", &valid_git).is_ok());
        assert!(validate_capability_response("git.status.read", &serde_json::json!([])).is_ok());
        assert!(validate_capability_response("notifications.create", &valid_notification).is_ok());

        let invalid_cases = [
            (
                "workspace.projects.read",
                serde_json::json!({}),
                "must be a JSON array",
            ),
            (
                "workspace.projects.read",
                serde_json::json!(["project"]),
                "must be a JSON object",
            ),
            (
                "workspace.projects.read",
                serde_json::json!([{"id": "ws-1"}]),
                "name is required",
            ),
            (
                "workspace.projects.read",
                serde_json::json!([{"id": "ws-1", "name": "Example", "git": {}}]),
                "unexpected field: git",
            ),
            (
                "workspace.projects.read",
                serde_json::json!([{"id": "ws-1", "name": "Example", "ide": {"name": "VS Code"}}]),
                "ide.version is required",
            ),
            (
                "diagnostics.read",
                serde_json::json!({}),
                "must be a JSON array",
            ),
            (
                "diagnostics.read",
                serde_json::json!([{"workspaceId": "ws-1", "projectName": "Example"}]),
                "diagnostic is required",
            ),
            (
                "diagnostics.read",
                serde_json::json!([{
                    "workspaceId": "ws-1",
                    "projectName": "Example",
                    "diagnostic": {
                        "file": "src/lib.rs",
                        "severity": "fatal",
                        "message": "bad severity"
                    }
                }]),
                "severity must be error, warning, information, or hint",
            ),
            (
                "diagnostics.read",
                serde_json::json!([{
                    "workspaceId": "ws-1",
                    "projectName": "Example",
                    "diagnostic": {
                        "file": "src/lib.rs",
                        "severity": "error",
                        "message": "missing location"
                    }
                }]),
                "diagnostic.line is required",
            ),
            (
                "diagnostics.read",
                serde_json::json!([{
                    "workspaceId": "ws-1",
                    "projectName": "Example",
                    "diagnostic": {
                        "file": "src/lib.rs",
                        "severity": "error",
                        "message": "oops",
                        "secret": "leak"
                    }
                }]),
                "unexpected field: secret",
            ),
            (
                "git.status.read",
                serde_json::json!({}),
                "must be a JSON array",
            ),
            (
                "git.status.read",
                serde_json::json!([{"workspaceId": "ws-1", "projectName": "Example"}]),
                "git is required",
            ),
            (
                "git.status.read",
                serde_json::json!([{
                    "workspaceId": "ws-1",
                    "projectName": "Example",
                    "git": {
                        "isRepository": true,
                        "collectedAt": "2026-01-01T00:00:00Z",
                        "changedFileDetails": []
                    }
                }]),
                "unexpected field: changedFileDetails",
            ),
            (
                "git.status.read",
                serde_json::json!([{
                    "workspaceId": "ws-1",
                    "projectName": "Example",
                    "git": {
                        "isRepository": true,
                        "collectedAt": "2026-01-01T00:00:00Z",
                        "recentCommits": []
                    }
                }]),
                "unexpected field: recentCommits",
            ),
            (
                "git.status.read",
                serde_json::json!([{
                    "workspaceId": "ws-1",
                    "projectName": "Example",
                    "git": {
                        "isRepository": true,
                        "ahead": 0,
                        "behind": 0,
                        "staged": 0,
                        "modified": -1,
                        "untracked": 0,
                        "deleted": 0,
                        "renamed": 0,
                        "changedFiles": [],
                        "collectedAt": "2026-01-01T00:00:00Z"
                    }
                }]),
                "modified must be a non-negative integer",
            ),
            (
                "git.status.read",
                serde_json::json!([{
                    "workspaceId": "ws-1",
                    "projectName": "Example",
                    "git": {
                        "isRepository": true,
                        "collectedAt": "2026-01-01T00:00:00Z"
                    }
                }]),
                "git.ahead is required",
            ),
            (
                "git.status.read",
                serde_json::json!([{
                    "workspaceId": "ws-1",
                    "projectName": "Example",
                    "git": {
                        "isRepository": true,
                        "ahead": 0,
                        "behind": 0,
                        "staged": 0,
                        "modified": 0,
                        "untracked": 0,
                        "deleted": 0,
                        "renamed": 0,
                        "changedFiles": ["ok", 2],
                        "collectedAt": "2026-01-01T00:00:00Z"
                    }
                }]),
                "changedFiles must be an array of strings",
            ),
            (
                "notifications.create",
                serde_json::json!({ "delivered": false }),
                "delivered must be true",
            ),
            (
                "notifications.create",
                serde_json::json!({ "delivered": true, "extra": true }),
                "unexpected field: extra",
            ),
        ];
        for (capability, response, expected) in invalid_cases {
            let error = validate_capability_response(capability, &response).unwrap_err();
            assert!(
                matches!(
                    error,
                    PluginError::HandlerFailed {
                        capability: ref failed_capability,
                        detail: ref failed_detail,
                    } if failed_capability.as_str() == capability
                        && failed_detail.contains(expected)
                ),
                "unexpected error for {capability}: {error:?}"
            );
        }

        for capability in ["ui.panel", "ui.command"] {
            assert!(matches!(
                validate_capability_response(capability, &serde_json::json!({})),
                Err(PluginError::HandlerFailed { .. })
            ));
        }
        assert!(matches!(
            validate_capability_response("process.exec", &serde_json::json!({})),
            Err(PluginError::UnsupportedCapability(_))
        ));
    }

    #[test]
    fn router_rejects_invalid_handler_responses_and_audits_failed_calls() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("plugins");
        let mut router = CapabilityRouter::new();
        router
            .register_handler("diagnostics.read", |_| {
                Ok(serde_json::json!([{
                    "workspaceId": "ws-1",
                    "projectName": "Example",
                    "diagnostic": {
                        "file": "src/lib.rs",
                        "severity": "error",
                        "message": "oops"
                    },
                    "unexpected": true
                }]))
            })
            .unwrap();
        router.grant("sample.plugin", "diagnostics.read").unwrap();
        router.enable_audit(&store, "sample.plugin", "1.0.0", "Developaa");

        let error = router
            .dispatch("sample.plugin", "diagnostics.read", &serde_json::json!({}))
            .unwrap_err();
        assert!(
            matches!(
                error,
                PluginError::HandlerFailed {
                    ref capability,
                    ref detail,
                } if capability == "diagnostics.read"
                    && detail.contains("invalid response")
                    && detail.contains("unexpected field: unexpected")
            ),
            "unexpected error: {error:?}"
        );

        let events = read_audit_log(&store, 10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].action, "capability");
        assert_eq!(events[0].outcome, "failed");
        let detail = events[0].detail.as_deref().unwrap();
        assert!(detail.contains("diagnostics.read"));
        assert!(detail.contains("invalid response"));
    }

    #[test]
    fn git_status_payload_excludes_details_commits_and_unknown_fields() {
        let projects = serde_json::json!([
            {
                "id": "ws-1",
                "name": "Example",
                "rootPath": "/projects/example",
                "git": {
                    "isRepository": true,
                    "branch": "main",
                    "upstream": "origin/main",
                    "ahead": 1,
                    "behind": 2,
                    "staged": 3,
                    "modified": 4,
                    "untracked": 5,
                    "deleted": 6,
                    "renamed": 7,
                    "changedFiles": ["src/lib.rs"],
                    "changedFileDetails": [{
                        "path": "src/lib.rs",
                        "indexStatus": "M",
                        "worktreeStatus": ".",
                        "untracked": false,
                        "conflicted": false
                    }],
                    "recentCommits": [{
                        "hash": "abc",
                        "shortHash": "abc",
                        "author": "Someone",
                        "authoredAt": "2026-01-01T00:00:00Z",
                        "summary": "private commit"
                    }],
                    "collectedAt": "2026-01-01T00:00:00Z",
                    "unexpected": "secret"
                }
            },
            {
                "id": "ws-2",
                "name": "No Git"
            },
            {
                "id": "ws-3",
                "name": "Minimal Git",
                "git": {
                    "isRepository": false,
                    "collectedAt": "2026-01-02T00:00:00Z",
                    "changedFileDetails": [],
                    "recentCommits": []
                }
            }
        ]);
        let payload = git_status_payload(&projects);
        assert_eq!(
            payload,
            serde_json::json!([
                {
                    "workspaceId": "ws-1",
                    "projectName": "Example",
                    "git": {
                        "isRepository": true,
                        "branch": "main",
                        "upstream": "origin/main",
                        "ahead": 1,
                        "behind": 2,
                        "staged": 3,
                        "modified": 4,
                        "untracked": 5,
                        "deleted": 6,
                        "renamed": 7,
                        "changedFiles": ["src/lib.rs"],
                        "collectedAt": "2026-01-01T00:00:00Z"
                    }
                },
                {
                    "workspaceId": "ws-3",
                    "projectName": "Minimal Git",
                    "git": {
                        "isRepository": false,
                        "ahead": 0,
                        "behind": 0,
                        "staged": 0,
                        "modified": 0,
                        "untracked": 0,
                        "deleted": 0,
                        "renamed": 0,
                        "changedFiles": [],
                        "collectedAt": "2026-01-02T00:00:00Z"
                    }
                }
            ])
        );
        assert!(validate_capability_response("git.status.read", &payload).is_ok());
    }

    #[test]
    fn capability_requests_enforce_the_documented_shapes_and_byte_limits() {
        for capability in [
            "workspace.projects.read",
            "diagnostics.read",
            "git.status.read",
        ] {
            assert!(validate_capability_request(capability, &serde_json::json!({})).is_ok());
            for invalid in [
                serde_json::json!([]),
                serde_json::Value::Null,
                serde_json::json!({ "unexpected": true }),
            ] {
                assert!(
                    matches!(
                        validate_capability_request(capability, &invalid),
                        Err(PluginError::InvalidCapabilityPayload(_))
                    ),
                    "{capability} unexpectedly accepted {invalid}"
                );
            }
        }

        let at_limit = serde_json::json!({
            "title": "t".repeat(MAX_NOTIFICATION_TITLE_BYTES),
            "message": "m".repeat(MAX_NOTIFICATION_MESSAGE_BYTES)
        });
        assert!(validate_capability_request("notifications.create", &at_limit).is_ok());

        let oversized_title = serde_json::json!({
            "title": "t".repeat(MAX_NOTIFICATION_TITLE_BYTES + 1),
            "message": "ok"
        });
        assert!(matches!(
            validate_capability_request("notifications.create", &oversized_title),
            Err(PluginError::InvalidCapabilityPayload(_))
        ));

        let oversized_utf8_title = serde_json::json!({
            "title": "é".repeat(MAX_NOTIFICATION_TITLE_BYTES / 2 + 1),
            "message": "ok"
        });
        assert!(matches!(
            validate_capability_request("notifications.create", &oversized_utf8_title),
            Err(PluginError::InvalidCapabilityPayload(_))
        ));

        let oversized_message = serde_json::json!({
            "title": "valid",
            "message": "m".repeat(MAX_NOTIFICATION_MESSAGE_BYTES + 1)
        });
        assert!(matches!(
            validate_capability_request("notifications.create", &oversized_message),
            Err(PluginError::InvalidCapabilityPayload(_))
        ));

        for invalid in [
            serde_json::json!([]),
            serde_json::json!({ "title": "only a title" }),
            serde_json::json!({ "message": "only a message" }),
            serde_json::json!({ "title": "   ", "message": "ok" }),
            serde_json::json!({ "title": 42, "message": "ok" }),
            serde_json::json!({ "title": "ok", "message": null }),
            serde_json::json!({
                "title": "ok",
                "message": "ok",
                "unexpected": true
            }),
        ] {
            assert!(
                matches!(
                    validate_capability_request("notifications.create", &invalid),
                    Err(PluginError::InvalidCapabilityPayload(_))
                ),
                "notifications.create unexpectedly accepted {invalid}"
            );
        }
    }

    #[test]
    fn ui_contributions_are_manifest_only_and_cannot_be_host_called() {
        for capability in [
            "workspace.projects.read",
            "diagnostics.read",
            "git.status.read",
            "notifications.create",
        ] {
            assert!(host_callable_capability(capability));
            assert!(supported_capability(capability));
        }
        assert!(supported_capability("ui.panel"));
        assert!(supported_capability("ui.command"));
        assert!(!host_callable_capability("ui.panel"));
        assert!(!host_callable_capability("ui.command"));

        let mut router = CapabilityRouter::new();
        for capability in ["ui.panel", "ui.command"] {
            assert!(matches!(
                router.register_handler(capability, |_| Ok(serde_json::json!({}))),
                Err(PluginError::UnsupportedCapability(_))
            ));
            assert!(matches!(
                validate_capability_request(capability, &serde_json::json!({})),
                Err(PluginError::InvalidCapabilityPayload(_))
            ));
        }
        router.grant("sample.plugin", "ui.panel").unwrap();
        assert!(matches!(
            router.dispatch("sample.plugin", "ui.panel", &serde_json::json!({})),
            Err(PluginError::InvalidCapabilityPayload(_))
        ));
        assert!(matches!(
            validate_capability_request("process.exec", &serde_json::json!({})),
            Err(PluginError::UnsupportedCapability(_))
        ));
    }

    #[test]
    fn router_rejects_invalid_request_shapes_and_audits_failed_calls() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("plugins");
        let mut router = CapabilityRouter::new();
        router
            .register_handler("diagnostics.read", |_| Ok(serde_json::json!([])))
            .unwrap();
        router.grant("sample.plugin", "diagnostics.read").unwrap();
        router.enable_audit(&store, "sample.plugin", "1.0.0", "Developaa");

        let error = router
            .dispatch(
                "sample.plugin",
                "diagnostics.read",
                &serde_json::json!({ "unexpected": true }),
            )
            .unwrap_err();
        assert!(matches!(error, PluginError::InvalidCapabilityPayload(_)));

        let events = read_audit_log(&store, 10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].action, "capability");
        assert_eq!(events[0].outcome, "failed");
        assert!(events[0]
            .detail
            .as_deref()
            .unwrap()
            .contains("empty JSON object"));
    }

    #[test]
    fn router_rejects_unlisted_capabilities_and_oversized_payloads() {
        let mut router = CapabilityRouter::new();
        assert!(matches!(
            router.grant("sample.plugin", "process.exec"),
            Err(PluginError::UnsupportedCapability(_))
        ));
        router.grant("sample.plugin", "diagnostics.read").unwrap();
        let payload = serde_json::json!("x".repeat(MAX_CAPABILITY_PAYLOAD_BYTES + 1));
        assert!(matches!(
            router.dispatch("sample.plugin", "diagnostics.read", &payload),
            Err(PluginError::PayloadTooLarge)
        ));
    }

    #[test]
    fn router_bounds_handler_responses_too() {
        let mut router = CapabilityRouter::new();
        router
            .register_handler("diagnostics.read", |_| {
                Ok(serde_json::json!(
                    "x".repeat(MAX_CAPABILITY_PAYLOAD_BYTES + 1)
                ))
            })
            .unwrap();
        router.grant("sample.plugin", "diagnostics.read").unwrap();
        assert!(matches!(
            router.dispatch("sample.plugin", "diagnostics.read", &serde_json::json!({})),
            Err(PluginError::PayloadTooLarge)
        ));
    }

    #[test]
    fn router_handler_timeout_must_be_non_zero_and_defaults_to_two_seconds() {
        assert_eq!(
            CapabilityRouter::new().handler_timeout(),
            DEFAULT_HANDLER_TIMEOUT
        );
        assert_eq!(DEFAULT_HANDLER_TIMEOUT, Duration::from_secs(2));
        assert!(matches!(
            CapabilityRouter::with_handler_timeout(Duration::ZERO),
            Err(PluginError::InvalidPackage(_))
        ));
        assert_eq!(
            CapabilityRouter::with_handler_timeout(Duration::from_millis(75))
                .unwrap()
                .handler_timeout(),
            Duration::from_millis(75)
        );
    }

    #[test]
    fn router_call_limit_defaults_and_rejects_zero() {
        assert_eq!(
            CapabilityRouter::new().call_limit(),
            DEFAULT_CAPABILITY_CALL_LIMIT
        );
        assert_eq!(DEFAULT_CAPABILITY_CALL_LIMIT, 64);
        assert!(matches!(
            CapabilityRouter::with_call_limit(0),
            Err(PluginError::InvalidPackage(_))
        ));
        assert_eq!(
            CapabilityRouter::with_call_limit(7).unwrap().call_limit(),
            7
        );
        assert_eq!(
            CapabilityRouter::with_handler_timeout(Duration::from_millis(75))
                .unwrap()
                .call_limit(),
            DEFAULT_CAPABILITY_CALL_LIMIT
        );
    }

    #[test]
    fn router_bounds_capability_calls_and_audits_the_first_excess_once() {
        use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("plugins");
        let invocations = Arc::new(AtomicUsize::new(0));
        let handler_invocations = Arc::clone(&invocations);
        let mut router = CapabilityRouter::with_call_limit(2).unwrap();
        router
            .register_handler("diagnostics.read", move |_| {
                handler_invocations.fetch_add(1, AtomicOrdering::SeqCst);
                Ok(serde_json::json!([]))
            })
            .unwrap();
        router.grant("sample.plugin", "diagnostics.read").unwrap();
        router.enable_audit(&store, "sample.plugin", "1.0.0", "Developaa");

        let payload = serde_json::json!({});
        assert_eq!(
            router
                .dispatch("sample.plugin", "diagnostics.read", &payload)
                .unwrap(),
            serde_json::json!([])
        );
        assert_eq!(
            router
                .dispatch("sample.plugin", "diagnostics.read", &payload)
                .unwrap(),
            serde_json::json!([])
        );
        for _ in 0..3 {
            let error = router
                .dispatch("sample.plugin", "diagnostics.read", &payload)
                .unwrap_err();
            assert!(
                matches!(
                    error,
                    PluginError::CallLimitExceeded {
                        ref capability,
                        limit,
                    } if capability == "diagnostics.read" && limit == 2
                ),
                "unexpected error: {error:?}"
            );
        }
        assert_eq!(invocations.load(AtomicOrdering::SeqCst), 2);

        let events = read_audit_log(&store, 10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].action, "capability");
        assert_eq!(events[0].outcome, "failed");
        let detail = events[0].detail.as_deref().unwrap();
        assert!(detail.contains("diagnostics.read"));
        assert!(detail.contains("call limit"));
    }

    #[test]
    fn denied_capability_calls_count_toward_the_call_limit() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("plugins");
        let mut router = CapabilityRouter::with_call_limit(1).unwrap();
        router
            .register_handler("diagnostics.read", |_| Ok(serde_json::json!([])))
            .unwrap();
        router.enable_audit(&store, "sample.plugin", "1.0.0", "Developaa");

        let payload = serde_json::json!({});
        assert!(matches!(
            router.dispatch("sample.plugin", "diagnostics.read", &payload),
            Err(PluginError::PermissionDenied(_))
        ));
        assert!(matches!(
            router.dispatch("sample.plugin", "diagnostics.read", &payload),
            Err(PluginError::CallLimitExceeded { limit: 1, .. })
        ));

        let events = read_audit_log(&store, 10).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].outcome, "denied");
        assert_eq!(events[1].outcome, "failed");
        assert!(events[1].detail.as_deref().unwrap().contains("call limit"));
    }

    #[test]
    fn slow_handler_is_timed_out_and_audited() {
        use std::sync::{Condvar, Mutex};

        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("plugins");
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let handler_gate = Arc::clone(&gate);
        let mut router = CapabilityRouter::with_handler_timeout(Duration::from_millis(50)).unwrap();
        router
            .register_handler("diagnostics.read", move |_| {
                let (lock, changed) = &*handler_gate;
                let mut released = lock.lock().unwrap();
                while !*released {
                    released = changed.wait(released).unwrap();
                }
                Ok(serde_json::json!([]))
            })
            .unwrap();
        router.grant("sample.plugin", "diagnostics.read").unwrap();
        router.enable_audit(&store, "sample.plugin", "1.0.0", "Developaa");

        let started = Instant::now();
        let error = router
            .dispatch("sample.plugin", "diagnostics.read", &serde_json::json!({}))
            .unwrap_err();
        assert!(
            matches!(
                error,
                PluginError::HandlerTimeout {
                    ref capability,
                    timeout,
                } if capability == "diagnostics.read" && timeout == Duration::from_millis(50)
            ),
            "unexpected error: {error:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(1));

        let (lock, changed) = &*gate;
        *lock.lock().unwrap() = true;
        changed.notify_all();

        let events = read_audit_log(&store, 10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].action, "capability");
        assert_eq!(events[0].outcome, "failed");
        let detail = events[0].detail.as_deref().unwrap();
        assert!(detail.contains("diagnostics.read"));
        assert!(detail.contains("timed out"));
    }

    #[test]
    fn panicking_handler_fails_promptly_and_is_audited() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("plugins");
        let mut router =
            CapabilityRouter::with_handler_timeout(Duration::from_millis(500)).unwrap();
        router
            .register_handler("diagnostics.read", |_| panic!("handler exploded"))
            .unwrap();
        router.grant("sample.plugin", "diagnostics.read").unwrap();
        router.enable_audit(&store, "sample.plugin", "1.0.0", "Developaa");

        let error = router
            .dispatch("sample.plugin", "diagnostics.read", &serde_json::json!({}))
            .unwrap_err();
        assert!(
            matches!(
                error,
                PluginError::HandlerFailed {
                    ref capability,
                    ref detail,
                } if capability == "diagnostics.read" && detail.contains("panicked")
            ),
            "unexpected error: {error:?}"
        );

        let events = read_audit_log(&store, 10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].outcome, "failed");
        let detail = events[0].detail.as_deref().unwrap();
        assert!(detail.contains("diagnostics.read"));
        assert!(detail.contains("panicked"));
    }

    #[test]
    fn archive_paths_reject_traversal_and_platform_separators() {
        assert!(valid_archive_path("assets/icon.svg"));
        assert!(!valid_archive_path("../outside"));
        assert!(!valid_archive_path("assets\\outside"));
        assert!(!valid_plugin_id("not-a-domain"));
        assert!(valid_semver("1.2.3-beta.1"));
        assert!(!valid_semver("01.2.3"));
    }

    fn write_package(path: &Path, correct_hash: bool) {
        write_package_version(path, "1.0.0", correct_hash);
    }

    fn write_package_version(path: &Path, version: &str, correct_hash: bool) {
        write_package_version_for_publisher(path, version, None, correct_hash);
    }

    fn write_package_version_for_publisher(
        path: &Path,
        version: &str,
        publisher_id: Option<&str>,
        correct_hash: bool,
    ) {
        use std::io::Write;
        let wasm = b"\0asm\x01\0\0\0";
        let mut hash = format!("{:x}", Sha256::digest(wasm));
        if !correct_hash {
            let replacement = if &hash[0..1] == "0" { "1" } else { "0" };
            hash.replace_range(0..1, replacement);
        }
        let mut manifest = serde_json::json!({
            "manifestVersion": "1", "id": "example.test", "name": "Test",
            "version": version, "publisher": "Developaa", "apiVersion": "1",
            "runtime": "wasm32-wasip2", "entrypoint": "plugin.wasm",
            "capabilities": [{"id":"workspace.projects.read", "version":"1"}],
            "files": {"plugin.wasm": hash}
        });
        if let Some(publisher_id) = publisher_id {
            manifest["publisherId"] = serde_json::Value::String(publisher_id.to_string());
        }
        let file = File::create(path).unwrap();
        let mut archive = zip::ZipWriter::new(file);
        archive
            .start_file("plugin.wasm", zip::write::SimpleFileOptions::default())
            .unwrap();
        archive.write_all(wasm).unwrap();
        archive
            .start_file("manifest.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        archive
            .write_all(&serde_json::to_vec(&manifest).unwrap())
            .unwrap();
        archive.finish().unwrap();
    }

    #[test]
    fn validates_manifest_and_every_package_hash_before_accepting() {
        let directory = tempfile::tempdir().unwrap();
        let valid = directory.path().join("valid.dap");
        write_package(&valid, true);
        let accepted = validate_package(&valid).unwrap();
        assert_eq!(accepted.manifest.id, "example.test");

        let tampered = directory.path().join("tampered.dap");
        write_package(&tampered, false);
        assert!(matches!(
            validate_package(&tampered),
            Err(PluginError::HashMismatch(_))
        ));
    }

    #[test]
    fn local_install_is_listed_and_removable_only_inside_the_store() {
        let directory = tempfile::tempdir().unwrap();
        let package = directory.path().join("valid.dap");
        let store = directory.path().join("plugins");
        write_package(&package, true);

        assert!(list_installed(&store).unwrap().is_empty());
        let installed = install_package(&package, &store).unwrap();
        let validated = validate_installed_package(&installed).unwrap();
        assert_eq!(validated.manifest.id, "example.test");
        assert!(installed.join("manifest.json").is_file());
        assert!(installed.join("plugin.wasm").is_file());
        assert_eq!(list_installed(&store).unwrap(), vec![installed.clone()]);
        assert!(is_plugin_enabled(&installed, &store).unwrap());
        set_plugin_enabled(&installed, &store, false).unwrap();
        assert!(!is_plugin_enabled(&installed, &store).unwrap());
        set_plugin_enabled(&installed, &store, true).unwrap();
        assert!(is_plugin_enabled(&installed, &store).unwrap());
        assert!(install_package(&package, &store).is_err());

        let outside = directory.path().join("outside");
        fs::create_dir(&outside).unwrap();
        assert!(uninstall_package(&outside, &store).is_err());
        uninstall_package(&installed, &store).unwrap();
        assert!(list_installed(&store).unwrap().is_empty());
    }

    #[test]
    fn grants_must_be_requested_and_are_persisted() {
        let directory = tempfile::tempdir().unwrap();
        let package = directory.path().join("valid.dap");
        let store = directory.path().join("plugins");
        write_package(&package, true);
        assert!(install_package_with_grants(
            &package,
            &store,
            BTreeSet::from(["git.status.read".into()]),
        )
        .is_err());
        let installed = install_package_with_grants(
            &package,
            &store,
            BTreeSet::from(["workspace.projects.read".into()]),
        )
        .unwrap();
        assert_eq!(
            read_permissions(installed).unwrap().granted_capabilities,
            BTreeSet::from(["workspace.projects.read".into()])
        );
    }

    fn manifest_with_capabilities(version: &str, capabilities: &[&str]) -> PluginManifest {
        PluginManifest {
            manifest_version: "1".into(),
            id: "example.test".into(),
            name: "Test".into(),
            description: None,
            version: version.into(),
            publisher: "Developaa".into(),
            publisher_id: None,
            api_version: "1".into(),
            runtime: "wasm32-wasip2".into(),
            entrypoint: "plugin.wasm".into(),
            capabilities: capabilities
                .iter()
                .map(|id| CapabilityRequest {
                    id: (*id).into(),
                    version: "1".into(),
                    reason: None,
                })
                .collect(),
            files: BTreeMap::new(),
            ui: None,
            security: None,
        }
    }

    #[test]
    fn update_grants_preserve_approvals_and_isolate_new_permissions() {
        let previous =
            manifest_with_capabilities("1.0.0", &["diagnostics.read", "git.status.read"]);
        let previous_grants = BTreeSet::from(["diagnostics.read".into()]);

        let next = manifest_with_capabilities(
            "2.0.0",
            &[
                "diagnostics.read",
                "git.status.read",
                "notifications.create",
            ],
        );
        let plan = plan_update_grants(&previous, &previous_grants, &next);
        assert_eq!(plan.grants, BTreeSet::from(["diagnostics.read".into()]));
        assert_eq!(
            plan.new_capabilities,
            BTreeSet::from(["notifications.create".into()])
        );
        assert_eq!(
            plan.declined_capabilities,
            BTreeSet::from(["git.status.read".into()])
        );

        let next =
            manifest_with_capabilities("2.0.0", &["diagnostics.read", "notifications.create"]);
        let plan = plan_update_grants(&previous, &previous_grants, &next);
        assert!(plan.declined_capabilities.is_empty());
        assert_eq!(
            plan.new_capabilities,
            BTreeSet::from(["notifications.create".into()])
        );
    }

    #[test]
    fn installing_and_switching_versions_updates_the_active_pointer() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("plugins");
        let first = directory.path().join("first.dap");
        let second = directory.path().join("second.dap");
        let signed_second = directory.path().join("second-signed.dap");
        let key = directory.path().join("developer.key");
        write_package_version(&first, "1.0.0", true);
        write_package_version(&second, "2.0.0", true);
        let grants = BTreeSet::from(["workspace.projects.read".into()]);

        let first_path = install_package_with_grants(&first, &store, grants.clone()).unwrap();
        assert_eq!(
            read_active_version(&store, "example.test")
                .unwrap()
                .as_deref(),
            Some("1.0.0")
        );
        assert!(is_plugin_active(&first_path, &store).unwrap());

        let unsigned_error =
            install_package_with_grants(&second, &store, grants.clone()).unwrap_err();
        assert!(
            unsigned_error
                .to_string()
                .contains("requires a signed package"),
            "{unsigned_error}"
        );
        create_developer_key(&key).unwrap();
        sign_package(&second, &key, &signed_second).unwrap();
        let second_path = install_package_with_grants(&signed_second, &store, grants).unwrap();
        assert!(is_plugin_active(&second_path, &store).unwrap());
        assert!(!is_plugin_active(&first_path, &store).unwrap());

        set_active_version(&store, "example.test", "1.0.0").unwrap();
        assert!(is_plugin_active(&first_path, &store).unwrap());
        assert!(!is_plugin_active(&second_path, &store).unwrap());

        uninstall_package(&first_path, &store).unwrap();
        assert_eq!(
            read_active_version(&store, "example.test")
                .unwrap()
                .as_deref(),
            Some("2.0.0")
        );
        assert!(is_plugin_active(&second_path, &store).unwrap());
    }

    #[test]
    fn signed_versions_pin_the_first_signer_and_reject_other_keys() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("plugins");
        let first = directory.path().join("first.dap");
        let second = directory.path().join("second.dap");
        let second_signed = directory.path().join("second-signed.dap");
        let key_a = directory.path().join("a.key");
        let key_b = directory.path().join("b.key");
        write_package_version(&first, "1.0.0", true);
        write_package_version(&second, "2.0.0", true);
        let key_a_info = create_developer_key(&key_a).unwrap();
        let key_b_info = create_developer_key(&key_b).unwrap();
        let first_signed = directory.path().join("first-signed.dap");
        sign_package(&first, &key_a, &first_signed).unwrap();
        sign_package(&second, &key_b, &second_signed).unwrap();
        let grants = BTreeSet::from(["workspace.projects.read".into()]);

        let first_path =
            install_package_with_grants(&first_signed, &store, grants.clone()).unwrap();
        let pinned = read_trusted_signer(&store, "example.test")
            .unwrap()
            .expect("signed install pins the signer");
        assert_eq!(pinned.key_id, key_a_info.key_id);
        assert_eq!(pinned.public_key, key_a_info.public_key);

        let mismatch =
            install_package_with_grants(&second_signed, &store, grants.clone()).unwrap_err();
        assert!(
            matches!(
                &mismatch,
                PluginError::SignerMismatch {
                    plugin_id,
                    expected,
                    actual,
                } if plugin_id == "example.test"
                    && expected == &key_a_info.key_id
                    && actual == &key_b_info.key_id
            ),
            "{mismatch}"
        );
        assert_eq!(
            installed_plugin_versions(&store, "example.test").unwrap(),
            vec!["1.0.0".to_string()]
        );
        assert_eq!(
            read_trusted_signer(&store, "example.test")
                .unwrap()
                .unwrap()
                .key_id,
            key_a_info.key_id
        );

        let trusted = trust_plugin_signer(&second_signed, &store).unwrap();
        assert_eq!(trusted.key_id, key_b_info.key_id);
        let second_path = install_package_with_grants(&second_signed, &store, grants).unwrap();
        assert_eq!(
            installed_plugin_versions(&store, "example.test").unwrap(),
            vec!["1.0.0".to_string(), "2.0.0".to_string()]
        );

        uninstall_package(&first_path, &store).unwrap();
        assert!(read_trusted_signer(&store, "example.test")
            .unwrap()
            .is_some());
        uninstall_package(&second_path, &store).unwrap();
        assert!(read_trusted_signer(&store, "example.test")
            .unwrap()
            .is_none());
    }

    #[test]
    fn unsigned_first_install_pins_nothing_unless_a_signer_was_explicitly_trusted() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("plugins");
        let first = directory.path().join("first.dap");
        let second = directory.path().join("second.dap");
        write_package_version(&first, "1.0.0", true);
        write_package_version(&second, "2.0.0", true);
        let grants = BTreeSet::from(["workspace.projects.read".into()]);

        let first_path = install_package_with_grants(&first, &store, grants.clone()).unwrap();
        assert!(read_trusted_signer(&store, "example.test")
            .unwrap()
            .is_none());
        assert!(trust_plugin_signer(&first, &store).is_err());

        let key = directory.path().join("developer.key");
        let key_info = create_developer_key(&key).unwrap();
        let signed_second = directory.path().join("second-signed.dap");
        sign_package(&second, &key, &signed_second).unwrap();
        let trusted = trust_plugin_signer(&signed_second, &store).unwrap();
        assert_eq!(trusted.key_id, key_info.key_id);
        let second_path = install_package_with_grants(&signed_second, &store, grants).unwrap();
        assert_eq!(
            read_trusted_signer(&store, "example.test")
                .unwrap()
                .unwrap()
                .key_id,
            key_info.key_id
        );

        uninstall_package(&second_path, &store).unwrap();
        assert!(read_trusted_signer(&store, "example.test")
            .unwrap()
            .is_some());
        uninstall_package(&first_path, &store).unwrap();
        assert!(read_trusted_signer(&store, "example.test")
            .unwrap()
            .is_none());
    }

    #[test]
    fn trusted_signer_pins_fail_closed_on_invalid_records_and_unsigned_packages() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("plugins");
        let package = directory.path().join("plugin.dap");
        let key = directory.path().join("developer.key");
        let signed = directory.path().join("plugin-signed.dap");
        write_package(&package, true);
        create_developer_key(&key).unwrap();
        sign_package(&package, &key, &signed).unwrap();

        let pinned = trust_plugin_signer(&signed, &store).unwrap();
        let mismatch = install_package(&package, &store).unwrap_err();
        assert!(
            matches!(
                &mismatch,
                PluginError::SignerMismatch { actual, .. } if actual == "unsigned"
            ),
            "{mismatch}"
        );

        let pin_path = store
            .join(".state")
            .join("example.test")
            .join("trusted-signer.json");
        fs::write(
            &pin_path,
            serde_json::to_vec(&serde_json::json!({
                "schemaVersion": "1",
                "pluginId": "example.test",
                "keyId": "ed25519:0000000000000000",
                "publicKey": pinned.public_key,
                "trustedAt": pinned.trusted_at
            }))
            .unwrap(),
        )
        .unwrap();
        assert!(read_trusted_signer(&store, "example.test").is_err());
        assert!(install_package(&signed, &store).is_err());

        let repaired = trust_plugin_signer(&signed, &store).unwrap();
        assert_eq!(repaired.key_id, pinned.key_id);
        assert!(install_package(&signed, &store).is_ok());
    }

    #[test]
    fn publisher_trust_store_distinguishes_verified_roots_from_side_loads() {
        let directory = tempfile::tempdir().unwrap();
        let trust_store = directory.path().join("publisher-trust.json");
        let store = directory.path().join("plugins");
        let publisher_id = "dev.example.publisher";
        let key_a = directory.path().join("publisher-a.key");
        let key_b = directory.path().join("publisher-b.key");
        let key_a_info = create_developer_key(&key_a).unwrap();
        let key_b_info = create_developer_key(&key_b).unwrap();

        let unsigned = directory.path().join("unsigned.dap");
        write_package_version_for_publisher(&unsigned, "1.0.0", Some(publisher_id), true);
        let signed_a = directory.path().join("signed-a.dap");
        let signed_b = directory.path().join("signed-b.dap");
        sign_package(&unsigned, &key_a, &signed_a).unwrap();
        sign_package(&unsigned, &key_b, &signed_b).unwrap();
        let legacy_unsigned = directory.path().join("legacy.dap");
        write_package_version_for_publisher(&legacy_unsigned, "1.0.0", None, true);
        let legacy_signed = directory.path().join("legacy-signed.dap");
        sign_package(&legacy_unsigned, &key_a, &legacy_signed).unwrap();
        let other_unsigned = directory.path().join("other.dap");
        write_package_version_for_publisher(
            &other_unsigned,
            "1.0.0",
            Some("dev.other.publisher"),
            true,
        );
        let other_signed = directory.path().join("other-signed.dap");
        sign_package(&other_unsigned, &key_a, &other_signed).unwrap();

        let trusted_a = validate_package(&signed_a).unwrap();
        let trusted_b = validate_package(&signed_b).unwrap();
        let unsigned_package = validate_package(&unsigned).unwrap();
        let legacy_package = validate_package(&legacy_signed).unwrap();
        let other_package = validate_package(&other_signed).unwrap();

        assert_eq!(
            publisher_trust_status(
                &trust_store,
                &trusted_a.manifest,
                trusted_a.signature.as_ref()
            )
            .unwrap()
            .state,
            PublisherTrustState::Unverified
        );
        assert!(trust_publisher_root(
            &trust_store,
            publisher_id,
            &key_a_info.key_id,
            &key_b_info.public_key,
            false
        )
        .is_err());
        let trusted = trust_publisher_root(
            &trust_store,
            publisher_id,
            &key_a_info.key_id,
            &key_a_info.public_key,
            false,
        )
        .unwrap();
        assert_eq!(trusted.root_key_id, key_a_info.key_id);
        assert!(trust_publisher_root(
            &trust_store,
            publisher_id,
            &key_a_info.key_id,
            &key_a_info.public_key,
            false
        )
        .is_err());

        assert_eq!(
            publisher_trust_status(
                &trust_store,
                &trusted_a.manifest,
                trusted_a.signature.as_ref()
            )
            .unwrap()
            .state,
            PublisherTrustState::Verified
        );
        assert_eq!(
            publisher_trust_status(
                &trust_store,
                &trusted_b.manifest,
                trusted_b.signature.as_ref()
            )
            .unwrap()
            .state,
            PublisherTrustState::Untrusted
        );
        assert_eq!(
            publisher_trust_status(
                &trust_store,
                &unsigned_package.manifest,
                unsigned_package.signature.as_ref()
            )
            .unwrap()
            .state,
            PublisherTrustState::Untrusted
        );
        assert_eq!(
            publisher_trust_status(
                &trust_store,
                &legacy_package.manifest,
                legacy_package.signature.as_ref()
            )
            .unwrap()
            .state,
            PublisherTrustState::Mismatch
        );
        assert_eq!(
            publisher_trust_status(
                &trust_store,
                &other_package.manifest,
                other_package.signature.as_ref()
            )
            .unwrap()
            .state,
            PublisherTrustState::Mismatch
        );

        let grants = BTreeSet::from(["workspace.projects.read".into()]);
        install_package_with_grants_and_trust(&signed_a, &store, &trust_store, grants.clone())
            .unwrap();
        let rejected =
            install_package_with_grants_and_trust(&signed_b, &store, &trust_store, grants.clone())
                .unwrap_err();
        assert!(matches!(
            rejected,
            PluginError::PublisherTrustRejected(detail)
                if detail.contains("not its current trusted key")
        ));
        assert_eq!(
            installed_plugin_versions(&store, "example.test").unwrap(),
            vec!["1.0.0".to_string()]
        );
        assert_eq!(
            read_trusted_signer(&store, "example.test")
                .unwrap()
                .unwrap()
                .key_id,
            key_a_info.key_id
        );

        let side_load_store = directory.path().join("side-load-plugins");
        let missing_trust_store = directory.path().join("missing-trust.json");
        install_package_with_trust(&signed_b, &side_load_store, &missing_trust_store).unwrap();
        assert!(!missing_trust_store.exists());

        fs::write(&trust_store, b"{ not valid json").unwrap();
        assert!(matches!(
            publisher_trust_status(
                &trust_store,
                &trusted_a.manifest,
                trusted_a.signature.as_ref()
            ),
            Err(PluginError::InvalidPackage(_))
        ));
        assert!(matches!(
            install_package_with_trust(
                &signed_a,
                directory.path().join("malformed-store"),
                &trust_store
            ),
            Err(PluginError::InvalidPackage(_))
        ));
    }

    #[test]
    fn publisher_key_rotation_and_revocation_chain_is_enforced() {
        let directory = tempfile::tempdir().unwrap();
        let trust_store = directory.path().join("publisher-trust.json");
        let store = directory.path().join("plugins");
        let publisher_id = "dev.example.publisher";
        let key_a = directory.path().join("root.key");
        let key_b = directory.path().join("next.key");
        let key_c = directory.path().join("unrelated.key");
        let key_a_info = create_developer_key(&key_a).unwrap();
        let key_b_info = create_developer_key(&key_b).unwrap();
        let _key_c_info = create_developer_key(&key_c).unwrap();
        trust_publisher_root(
            &trust_store,
            publisher_id,
            &key_a_info.key_id,
            &key_a_info.public_key,
            false,
        )
        .unwrap();

        let first_unsigned = directory.path().join("first.dap");
        write_package_version_for_publisher(&first_unsigned, "1.0.0", Some(publisher_id), true);
        let first_signed = directory.path().join("first-signed.dap");
        sign_package(&first_unsigned, &key_a, &first_signed).unwrap();
        let second_unsigned = directory.path().join("second.dap");
        write_package_version_for_publisher(&second_unsigned, "2.0.0", Some(publisher_id), true);
        let second_root_signed = directory.path().join("second-root-signed.dap");
        let second_next_signed = directory.path().join("second-next-signed.dap");
        sign_package(&second_unsigned, &key_a, &second_root_signed).unwrap();
        sign_package(&second_unsigned, &key_b, &second_next_signed).unwrap();

        let first = validate_package(&first_signed).unwrap();
        let second_root = validate_package(&second_root_signed).unwrap();
        let second_next = validate_package(&second_next_signed).unwrap();
        let grants = BTreeSet::from(["workspace.projects.read".into()]);
        install_package_with_grants_and_trust(&first_signed, &store, &trust_store, grants.clone())
            .unwrap();
        assert_eq!(
            verify_publisher_for_install(
                &trust_store,
                &second_root.manifest,
                second_root.signature.as_ref()
            )
            .unwrap()
            .state,
            PublisherTrustState::Verified
        );

        let rotation = create_key_rotation_record(publisher_id, &key_a, &key_b).unwrap();
        let rotation_path = directory.path().join("rotation.json");
        write_publisher_trust_record(&rotation_path, &rotation).unwrap();
        let (imported, publisher) =
            import_publisher_trust_record(&trust_store, &rotation_path).unwrap();
        assert_eq!(imported.record_type(), "keyRotation");
        assert_eq!(publisher.records.len(), 1);
        let summaries = publisher_trust_summaries(&trust_store).unwrap();
        assert_eq!(summaries.len(), 1);
        assert_eq!(
            summaries[0].active_key_id.as_deref(),
            Some(key_b_info.key_id.as_str())
        );
        assert_eq!(
            summaries[0].rotated_key_ids,
            vec![key_a_info.key_id.clone()]
        );
        assert!(summaries[0].revoked_key_ids.is_empty());

        assert!(matches!(
            verify_publisher_for_install(
                &trust_store,
                &second_root.manifest,
                second_root.signature.as_ref()
            ),
            Err(PluginError::PublisherTrustRejected(detail)) if detail.contains("has been rotated")
        ));
        assert_eq!(
            verify_publisher_for_install(
                &trust_store,
                &second_next.manifest,
                second_next.signature.as_ref()
            )
            .unwrap()
            .state,
            PublisherTrustState::Verified
        );
        assert_eq!(
            verify_publisher_for_execution(&trust_store, &first.manifest, first.signature.as_ref())
                .unwrap()
                .state,
            PublisherTrustState::Rotated
        );

        let pin_mismatch = install_package_with_grants_and_trust(
            &second_next_signed,
            &store,
            &trust_store,
            grants.clone(),
        )
        .unwrap_err();
        assert!(matches!(pin_mismatch, PluginError::SignerMismatch { .. }));
        assert_eq!(
            read_trusted_signer(&store, "example.test")
                .unwrap()
                .unwrap()
                .key_id,
            key_a_info.key_id
        );
        trust_plugin_signer(&second_next_signed, &store).unwrap();
        install_package_with_grants_and_trust(&second_next_signed, &store, &trust_store, grants)
            .unwrap();
        assert_eq!(
            read_trusted_signer(&store, "example.test")
                .unwrap()
                .unwrap()
                .key_id,
            key_b_info.key_id
        );

        let bad_revocation = create_key_revocation_record(
            publisher_id,
            &key_c,
            &key_b_info.key_id,
            &key_b_info.public_key,
            "unrelated signer",
        )
        .unwrap();
        let bad_revocation_path = directory.path().join("bad-revocation.json");
        write_publisher_trust_record(&bad_revocation_path, &bad_revocation).unwrap();
        assert!(import_publisher_trust_record(&trust_store, &bad_revocation_path).is_err());
        assert_eq!(
            publisher_trust_summaries(&trust_store).unwrap()[0].record_count,
            1
        );

        let revoke_next = create_key_revocation_record(
            publisher_id,
            &key_a,
            &key_b_info.key_id,
            &key_b_info.public_key,
            "retired signing key",
        )
        .unwrap();
        let revoke_next_path = directory.path().join("revoke-next.json");
        write_publisher_trust_record(&revoke_next_path, &revoke_next).unwrap();
        import_publisher_trust_record(&trust_store, &revoke_next_path).unwrap();
        let summaries = publisher_trust_summaries(&trust_store).unwrap();
        assert!(summaries[0].active_key_id.is_none());
        assert_eq!(
            summaries[0].revoked_key_ids,
            vec![key_b_info.key_id.clone()]
        );
        assert!(matches!(
            verify_publisher_for_execution(
                &trust_store,
                &second_next.manifest,
                second_next.signature.as_ref()
            ),
            Err(PluginError::PublisherTrustRejected(detail)) if detail.contains("is revoked")
        ));
        assert_eq!(
            verify_publisher_for_execution(&trust_store, &first.manifest, first.signature.as_ref())
                .unwrap()
                .state,
            PublisherTrustState::Rotated
        );

        let revoke_root = create_key_revocation_record(
            publisher_id,
            &key_a,
            &key_a_info.key_id,
            &key_a_info.public_key,
            "retired publisher root",
        )
        .unwrap();
        let revoke_root_path = directory.path().join("revoke-root.json");
        write_publisher_trust_record(&revoke_root_path, &revoke_root).unwrap();
        import_publisher_trust_record(&trust_store, &revoke_root_path).unwrap();
        assert!(matches!(
            verify_publisher_for_execution(
                &trust_store,
                &first.manifest,
                first.signature.as_ref()
            ),
            Err(PluginError::PublisherTrustRejected(detail)) if detail.contains("is revoked")
        ));
        assert!(remove_trusted_publisher(&trust_store, publisher_id).unwrap());
        assert!(!remove_trusted_publisher(&trust_store, publisher_id).unwrap());
        assert_eq!(
            publisher_trust_status(&trust_store, &first.manifest, first.signature.as_ref())
                .unwrap()
                .state,
            PublisherTrustState::Unverified
        );
    }

    #[test]
    fn publisher_trust_records_fail_closed_when_tampered() {
        let directory = tempfile::tempdir().unwrap();
        let trust_store = directory.path().join("publisher-trust.json");
        let publisher_id = "dev.example.publisher";
        let key_a = directory.path().join("root.key");
        let key_b = directory.path().join("next.key");
        let key_a_info = create_developer_key(&key_a).unwrap();
        let _key_b_info = create_developer_key(&key_b).unwrap();
        trust_publisher_root(
            &trust_store,
            publisher_id,
            &key_a_info.key_id,
            &key_a_info.public_key,
            false,
        )
        .unwrap();

        let rotation = create_key_rotation_record(publisher_id, &key_a, &key_b).unwrap();
        let mut tampered = serde_json::to_value(&rotation).unwrap();
        let signature = tampered["previousSignature"].as_str().unwrap();
        let replacement = if signature.starts_with('0') { "1" } else { "0" };
        tampered["previousSignature"] =
            serde_json::Value::String(format!("{replacement}{}", &signature[1..]));
        let tampered_path = directory.path().join("tampered-rotation.json");
        fs::write(
            &tampered_path,
            serde_json::to_vec_pretty(&tampered).unwrap(),
        )
        .unwrap();
        assert!(read_publisher_trust_record(&tampered_path).is_err());
        assert!(import_publisher_trust_record(&trust_store, &tampered_path).is_err());
        assert_eq!(
            publisher_trust_summaries(&trust_store).unwrap()[0].record_count,
            0
        );
    }

    #[test]
    fn capability_denials_are_written_to_the_audit_log() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("plugins");
        fs::create_dir_all(&store).unwrap();
        let mut router = CapabilityRouter::new();
        router.enable_audit(&store, "example.test", "1.0.0", "Developaa");
        let error = router
            .dispatch("example.test", "diagnostics.read", &serde_json::Value::Null)
            .unwrap_err();
        assert!(matches!(error, PluginError::PermissionDenied(_)));
        let events = read_audit_log(&store, 10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].action, "capability");
        assert_eq!(events[0].outcome, "denied");
        assert!(events[0]
            .detail
            .as_deref()
            .unwrap()
            .contains("diagnostics.read"));
    }

    #[test]
    fn pack_command_builds_a_hash_checked_archive_without_overwriting_output() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("plugin-source");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("plugin.wasm"), b"component bytes").unwrap();
        let manifest = serde_json::json!({
            "manifestVersion": "1", "id": "example.test", "name": "Test",
            "version": "1.0.0", "publisher": "Developaa", "apiVersion": "1",
            "runtime": "wasm32-wasip2", "entrypoint": "plugin.wasm",
            "capabilities": [], "files": {"plugin.wasm": "0".repeat(64)}
        });
        fs::write(
            source.join("manifest.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        let output = directory.path().join("plugin.dap");
        let packed = pack_directory(&source, &output).unwrap();
        assert_eq!(packed.manifest.id, "example.test");
        assert!(validate_package(&output).is_ok());
        assert!(pack_directory(&source, &output).is_err());
    }

    #[test]
    fn pack_directory_is_byte_deterministic_with_fixed_zip_metadata() {
        let directory = tempfile::tempdir().unwrap();
        let first = directory.path().join("first");
        let second = directory.path().join("second");
        fs::create_dir_all(first.join("assets")).unwrap();
        fs::create_dir_all(second.join("assets")).unwrap();
        fs::write(first.join("plugin.wasm"), b"component bytes").unwrap();
        fs::write(first.join("assets/note.txt"), b"read me").unwrap();
        fs::write(first.join("ignored.txt"), b"not declared").unwrap();
        fs::write(second.join("assets/note.txt"), b"read me").unwrap();
        fs::write(second.join("plugin.wasm"), b"component bytes").unwrap();

        let zeros = "0".repeat(64);
        let manifest_first = format!(
            r#"{{"manifestVersion":"1","id":"example.test","name":"Test","version":"1.0.0","publisher":"Developaa","apiVersion":"1","runtime":"wasm32-wasip2","entrypoint":"plugin.wasm","capabilities":[],"files":{{"plugin.wasm":"{zeros}","assets/note.txt":"{zeros}"}}}}"#
        );
        let manifest_second = format!(
            r#"{{"manifestVersion":"1","id":"example.test","name":"Test","version":"1.0.0","publisher":"Developaa","apiVersion":"1","runtime":"wasm32-wasip2","entrypoint":"plugin.wasm","capabilities":[],"files":{{"assets/note.txt":"{zeros}","plugin.wasm":"{zeros}"}}}}"#
        );
        fs::write(first.join("manifest.json"), manifest_first).unwrap();
        fs::write(second.join("manifest.json"), manifest_second).unwrap();

        let output_first = directory.path().join("first.dap");
        let output_second = directory.path().join("second.dap");
        pack_directory(&first, &output_first).unwrap();
        pack_directory(&second, &output_second).unwrap();
        let first_bytes = fs::read(&output_first).unwrap();
        assert_eq!(first_bytes, fs::read(&output_second).unwrap());

        let mut archive = zip::ZipArchive::new(File::open(&output_first).unwrap()).unwrap();
        let names = (0..archive.len())
            .map(|index| archive.by_index(index).unwrap().name().unwrap().to_string())
            .collect::<Vec<_>>();
        assert_eq!(names, ["manifest.json", "assets/note.txt", "plugin.wasm"]);
        for index in 0..archive.len() {
            let entry = archive.by_index(index).unwrap();
            assert_eq!(entry.last_modified(), Some(zip::DateTime::DEFAULT));
            assert_eq!(entry.unix_mode(), Some(0o100644));
        }
    }

    fn sample_security_rule(id: &str) -> SecurityRuleDefinition {
        SecurityRuleDefinition {
            id: id.into(),
            title: "Example rule".into(),
            category: developaa_security::SecurityCategory::Injection,
            severity: developaa_security::SecuritySeverity::High,
            description: "Detects an example pattern.".into(),
            remediation: "Use a safe alternative.".into(),
        }
    }

    fn manifest_with_security(capabilities: &[&str]) -> PluginManifest {
        let mut manifest = manifest_with_capabilities("1.0.0", capabilities);
        manifest.files.insert("plugin.wasm".into(), "0".repeat(64));
        manifest.security = Some(SecurityContribution {
            rules: vec![sample_security_rule("example-rule")],
        });
        manifest
    }

    #[test]
    fn security_manifest_requires_all_security_capabilities_and_valid_rules() {
        let archive = BTreeSet::from(["manifest.json".to_string(), "plugin.wasm".to_string()]);
        assert!(
            validate_manifest(&manifest_with_security(&SECURITY_CAPABILITIES), &archive).is_ok()
        );

        for omitted in SECURITY_CAPABILITIES {
            let capabilities: Vec<&str> = SECURITY_CAPABILITIES
                .iter()
                .copied()
                .filter(|capability| *capability != omitted)
                .collect();
            let error = validate_manifest(&manifest_with_security(&capabilities), &archive)
                .expect_err("missing security capability must fail");
            assert!(
                error.to_string().contains(omitted),
                "unexpected error: {error}"
            );
        }

        let mut without_contribution = manifest_with_capabilities("1.0.0", &SECURITY_CAPABILITIES);
        without_contribution
            .files
            .insert("plugin.wasm".into(), "0".repeat(64));
        let error = validate_manifest(&without_contribution, &archive)
            .expect_err("security capabilities without a contribution must fail");
        assert!(
            error.to_string().contains("security contribution"),
            "{error}"
        );

        let mut empty_rules = manifest_with_security(&SECURITY_CAPABILITIES);
        empty_rules.security.as_mut().unwrap().rules.clear();
        assert!(validate_manifest(&empty_rules, &archive).is_err());

        let mut duplicate_rules = manifest_with_security(&SECURITY_CAPABILITIES);
        duplicate_rules
            .security
            .as_mut()
            .unwrap()
            .rules
            .push(sample_security_rule("example-rule"));
        assert!(validate_manifest(&duplicate_rules, &archive)
            .unwrap_err()
            .to_string()
            .contains("duplicate security rule id"));

        let mut builtin_rule = manifest_with_security(&SECURITY_CAPABILITIES);
        builtin_rule.security.as_mut().unwrap().rules[0].id = "private-key".into();
        assert!(validate_manifest(&builtin_rule, &archive)
            .unwrap_err()
            .to_string()
            .contains("conflicts with a built-in rule"));

        let mut unsafe_rule = manifest_with_security(&SECURITY_CAPABILITIES);
        unsafe_rule.security.as_mut().unwrap().rules[0].id = "../Bad Rule".into();
        assert!(validate_manifest(&unsafe_rule, &archive).is_err());

        let mut empty_remediation = manifest_with_security(&SECURITY_CAPABILITIES);
        empty_remediation.security.as_mut().unwrap().rules[0].remediation = " ".into();
        assert!(validate_manifest(&empty_remediation, &archive).is_err());
    }

    #[test]
    fn security_capability_requests_validate_paths_and_finding_bounds() {
        for capability in [
            "security.scan.context",
            "security.files.list",
            "security.file.read",
            "security.findings.report",
        ] {
            assert!(supported_capability(capability));
            assert!(host_callable_capability(capability));
        }
        assert!(
            validate_capability_request("security.scan.context", &serde_json::json!({})).is_ok()
        );
        assert!(
            validate_capability_request("security.scan.context", &serde_json::json!({"x":1}))
                .is_err()
        );
        assert!(validate_capability_request("security.files.list", &serde_json::json!({})).is_ok());
        assert!(
            validate_capability_request("security.files.list", &serde_json::json!([])).is_err()
        );

        assert!(validate_capability_request(
            "security.file.read",
            &serde_json::json!({"path": "src/app.tsx"})
        )
        .is_ok());
        for invalid in [
            serde_json::json!({"path": "../outside"}),
            serde_json::json!({"path": "C:/outside"}),
            serde_json::json!({"path": "src\\app.tsx"}),
            serde_json::json!({"path": "src/app.tsx", "extra": true}),
            serde_json::json!({}),
            serde_json::json!({"path": 7}),
        ] {
            assert!(
                validate_capability_request("security.file.read", &invalid).is_err(),
                "expected invalid file read request: {invalid}"
            );
        }

        let valid_finding = serde_json::json!({
            "rule": "example-rule",
            "file": "src/app.tsx",
            "line": 3,
            "column": 5,
            "message": "Unsafe sink",
            "evidence": "<div dangerouslySetInnerHTML={...} />"
        });
        assert!(validate_capability_request(
            "security.findings.report",
            &serde_json::json!({"findings": [], "truncated": false})
        )
        .is_ok());
        assert!(validate_capability_request(
            "security.findings.report",
            &serde_json::json!({"findings": [valid_finding.clone()]})
        )
        .is_ok());

        let too_many = (0..=MAX_REPORTED_FINDINGS_PER_CALL)
            .map(|index| {
                let mut finding = valid_finding.clone();
                finding["line"] = serde_json::json!(index + 1);
                finding
            })
            .collect::<Vec<_>>();
        assert!(validate_capability_request(
            "security.findings.report",
            &serde_json::json!({"findings": too_many})
        )
        .is_err());

        for invalid in [
            serde_json::json!({"findings": [valid_finding.clone()], "extra": true}),
            serde_json::json!({"findings": [{"rule": "example-rule"}]}),
            serde_json::json!({"findings": [valid_finding.clone()], "truncated": "yes"}),
        ] {
            assert!(validate_capability_request("security.findings.report", &invalid).is_err());
        }

        let mut bad_field = valid_finding.clone();
        bad_field["line"] = serde_json::json!(0);
        assert!(validate_capability_request(
            "security.findings.report",
            &serde_json::json!({"findings": [bad_field]})
        )
        .is_err());
        let mut bad_evidence = valid_finding.clone();
        bad_evidence["evidence"] =
            serde_json::json!("x".repeat(developaa_security::MAX_FINDING_EVIDENCE_BYTES + 1));
        assert!(validate_capability_request(
            "security.findings.report",
            &serde_json::json!({"findings": [bad_evidence]})
        )
        .is_err());
        let mut bad_file = valid_finding;
        bad_file["file"] = serde_json::json!("/absolute");
        assert!(validate_capability_request(
            "security.findings.report",
            &serde_json::json!({"findings": [bad_file]})
        )
        .is_err());
    }

    #[test]
    fn security_capability_responses_enforce_shapes_and_bounds() {
        assert!(validate_capability_response(
            "security.scan.context",
            &serde_json::json!({"active": false})
        )
        .is_ok());
        assert!(validate_capability_response(
            "security.scan.context",
            &serde_json::json!({
                "active": true,
                "workspaceId": "ws-1",
                "workspaceName": "Example"
            })
        )
        .is_ok());
        assert!(validate_capability_response(
            "security.scan.context",
            &serde_json::json!({"active": true})
        )
        .is_err());
        assert!(validate_capability_response(
            "security.scan.context",
            &serde_json::json!({"active": false, "extra": true})
        )
        .is_err());

        assert!(validate_capability_response(
            "security.files.list",
            &serde_json::json!({"files": ["a.ts", "src/b.tsx"], "truncated": false})
        )
        .is_ok());
        assert!(validate_capability_response(
            "security.files.list",
            &serde_json::json!({"files": ["a.ts", "a.ts"], "truncated": false})
        )
        .is_err());
        assert!(validate_capability_response(
            "security.files.list",
            &serde_json::json!({"files": ["../a.ts"], "truncated": false})
        )
        .is_err());

        assert!(validate_capability_response(
            "security.file.read",
            &serde_json::json!({"path": "src/a.ts", "content": "hello", "bytes": 5})
        )
        .is_ok());
        for invalid in [
            serde_json::json!({"path": "src/a.ts", "content": "hello", "bytes": 4}),
            serde_json::json!({"path": "src/a.ts", "content": "a\u{0}b", "bytes": 3}),
            serde_json::json!({"path": "src/a.ts", "content": "x".repeat(MAX_SCAN_FILE_BYTES as usize + 1), "bytes": MAX_SCAN_FILE_BYTES as usize + 1}),
            serde_json::json!({"path": "/abs", "content": "x", "bytes": 1}),
            serde_json::json!({"path": "src/a.ts", "content": "x", "bytes": 1, "extra": true}),
        ] {
            assert!(
                validate_capability_response("security.file.read", &invalid).is_err(),
                "expected invalid file read response"
            );
        }

        assert!(validate_capability_response(
            "security.findings.report",
            &serde_json::json!({"accepted": MAX_REPORTED_FINDINGS_PER_CALL})
        )
        .is_ok());
        assert!(validate_capability_response(
            "security.findings.report",
            &serde_json::json!({"accepted": MAX_REPORTED_FINDINGS_PER_CALL + 1})
        )
        .is_err());
        assert!(validate_capability_response(
            "security.findings.report",
            &serde_json::json!({"accepted": 1, "extra": true})
        )
        .is_err());
        assert!(validate_capability_response("ui.panel", &serde_json::json!({})).is_err());
        assert!(
            validate_capability_response("unknown.capability", &serde_json::json!({})).is_err()
        );
    }
}
pub mod runtime;
pub use runtime::WasmPluginHost;
pub use worker::{
    invoke_installed_isolated, invoke_installed_isolated_with_options, invoke_installed_scan,
    invoke_installed_scan_with_options, is_plugin_worker_process, run_plugin_worker,
    IsolatedScanOutcome, IsolatedWorkerOptions, PluginPayloads, DEFAULT_SCAN_WORKER_TIMEOUT,
    DEFAULT_WORKER_TIMEOUT,
};
