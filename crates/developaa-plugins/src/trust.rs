use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

use crate::signing;
use crate::{valid_plugin_id, PluginError, PluginManifest, PluginSignature, Result};

const TRUSTED_SIGNER_SCHEMA_VERSION: &str = "1";
const TRUSTED_SIGNER_FILE: &str = "trusted-signer.json";
const MAX_TRUSTED_SIGNER_BYTES: u64 = 4 * 1024;
static TRUST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

const PUBLISHER_TRUST_SCHEMA_VERSION: &str = "1";
const MAX_PUBLISHER_TRUST_STORE_BYTES: u64 = 512 * 1024;
const MAX_PUBLISHER_TRUST_RECORD_BYTES: u64 = 16 * 1024;
const MAX_TRUSTED_PUBLISHERS: usize = 128;
const MAX_RECORDS_PER_PUBLISHER: usize = 128;
const MAX_REASON_CHARS: usize = 240;
const ROTATION_DOMAIN: &str = "developaa-publisher-key-rotation-v1";
const REVOCATION_DOMAIN: &str = "developaa-publisher-key-revocation-v1";
static PUBLISHER_TRUST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// The locally pinned signing key for an installed plugin ID.
///
/// This record enforces signer continuity across versions. It is not a
/// publisher identity: the key is self-asserted inside each package signature
/// and a user can explicitly replace the pin. The record is stored under
/// `<store>/.state/<plugin-id>/trusted-signer.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct TrustedSigner {
    pub schema_version: String,
    pub plugin_id: String,
    pub key_id: String,
    pub public_key: String,
    pub trusted_at: String,
}

fn now_rfc3339() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .expect("current UTC timestamp should fit RFC 3339")
        .to_string()
}

fn validate_trusted_signer(signer: &TrustedSigner, plugin_id: &str) -> Result<()> {
    if signer.schema_version != TRUSTED_SIGNER_SCHEMA_VERSION
        || signer.plugin_id != plugin_id
        || signer.trusted_at.is_empty()
        || signer.trusted_at.len() > 64
    {
        return Err(PluginError::InvalidPackage(
            "plugin trusted-signer record is invalid".into(),
        ));
    }
    signing::verify_key_identity(&signer.key_id, &signer.public_key)
        .map_err(|_| PluginError::InvalidPackage("plugin trusted-signer key is invalid".into()))?;
    Ok(())
}

/// Read the pinned signer for one plugin ID, if any.
pub fn read_trusted_signer(
    store_path: impl AsRef<Path>,
    plugin_id: &str,
) -> Result<Option<TrustedSigner>> {
    if !valid_plugin_id(plugin_id) {
        return Err(PluginError::InvalidPackage("invalid plugin ID".into()));
    }
    let Some(state_dir) = crate::plugin_state_dir(store_path.as_ref(), plugin_id, false)? else {
        return Ok(None);
    };
    let path = state_dir.join(TRUSTED_SIGNER_FILE);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(PluginError::InvalidPackage(error.to_string())),
    };
    if metadata.file_type().is_symlink()
        || !metadata.is_file()
        || metadata.len() > MAX_TRUSTED_SIGNER_BYTES
    {
        return Err(PluginError::InvalidPackage(
            "plugin trusted-signer record is invalid".into(),
        ));
    }
    let bytes = fs::read(&path).map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    let signer: TrustedSigner = serde_json::from_slice(&bytes).map_err(|error| {
        PluginError::InvalidPackage(format!("plugin trusted-signer record is invalid: {error}"))
    })?;
    validate_trusted_signer(&signer, plugin_id)?;
    Ok(Some(signer))
}

fn write_trusted_signer(store: &Path, signer: &TrustedSigner) -> Result<()> {
    let state_dir = crate::plugin_state_dir(store, &signer.plugin_id, true)?.ok_or_else(|| {
        PluginError::InvalidPackage("plugin state directory is unavailable".into())
    })?;
    let path = state_dir.join(TRUSTED_SIGNER_FILE);
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            return Err(PluginError::InvalidPackage(
                "plugin trusted-signer record is invalid".into(),
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(PluginError::InvalidPackage(error.to_string())),
    }
    let bytes = serde_json::to_vec_pretty(signer)
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    let sequence = TRUST_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temporary = state_dir.join(format!(
        ".trusted-signer-{}-{sequence}.tmp",
        std::process::id()
    ));
    let write_result = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(&bytes)?;
        file.sync_all()
    })();
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temporary);
        return Err(PluginError::InvalidPackage(error.to_string()));
    }
    match fs::rename(&temporary, &path) {
        Ok(()) => Ok(()),
        Err(first_error) => {
            // Windows cannot rename over an existing file. Verify the existing
            // record is still a regular file before replacing it.
            match fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
                    let _ = fs::remove_file(&temporary);
                    Err(PluginError::InvalidPackage(
                        "plugin trusted-signer record is invalid".into(),
                    ))
                }
                Ok(_) => {
                    if let Err(error) = fs::remove_file(&path) {
                        let _ = fs::remove_file(&temporary);
                        return Err(PluginError::InvalidPackage(error.to_string()));
                    }
                    if let Err(error) = fs::rename(&temporary, &path) {
                        let _ = fs::remove_file(&temporary);
                        return Err(PluginError::InvalidPackage(format!(
                            "{first_error}; {error}"
                        )));
                    }
                    Ok(())
                }
                Err(error) => {
                    let _ = fs::remove_file(&temporary);
                    Err(PluginError::InvalidPackage(error.to_string()))
                }
            }
        }
    }
}

/// Explicitly trust or replace the signer for the plugin ID in a signed
/// package. This is the local key-rotation path; installing or updating does
/// not replace an existing pin implicitly.
pub fn trust_plugin_signer(
    package_path: impl AsRef<Path>,
    store_path: impl AsRef<Path>,
) -> Result<TrustedSigner> {
    let validated = crate::validate_package(package_path)?;
    let signature = validated.signature.as_ref().ok_or_else(|| {
        PluginError::InvalidPackage("a trusted signer requires a signed package".into())
    })?;
    let store_path = store_path.as_ref();
    fs::create_dir_all(store_path).map_err(|error| {
        PluginError::InvalidPackage(format!("cannot create plugin store: {error}"))
    })?;
    let store = store_path.canonicalize().map_err(|error| {
        PluginError::InvalidPackage(format!("cannot resolve plugin store: {error}"))
    })?;
    let signer = TrustedSigner {
        schema_version: TRUSTED_SIGNER_SCHEMA_VERSION.into(),
        plugin_id: validated.manifest.id.clone(),
        key_id: signature.key_id.clone(),
        public_key: signature.public_key.clone(),
        trusted_at: now_rfc3339(),
    };
    validate_trusted_signer(&signer, &validated.manifest.id)?;
    write_trusted_signer(&store, &signer)?;
    Ok(signer)
}

pub(crate) fn verify_trusted_signer(
    store: &Path,
    manifest: &PluginManifest,
    signature: Option<&PluginSignature>,
) -> Result<()> {
    let Some(trusted) = read_trusted_signer(store, &manifest.id)? else {
        return Ok(());
    };
    match signature {
        Some(signature)
            if signature.key_id == trusted.key_id && signature.public_key == trusted.public_key =>
        {
            Ok(())
        }
        Some(signature) => Err(PluginError::SignerMismatch {
            plugin_id: manifest.id.clone(),
            expected: trusted.key_id,
            actual: signature.key_id.clone(),
        }),
        None => Err(PluginError::SignerMismatch {
            plugin_id: manifest.id.clone(),
            expected: trusted.key_id,
            actual: "unsigned".into(),
        }),
    }
}

pub(crate) fn remember_trusted_signer(
    store: &Path,
    manifest: &PluginManifest,
    signature: Option<&PluginSignature>,
) -> Result<()> {
    let Some(signature) = signature else {
        return Ok(());
    };
    if read_trusted_signer(store, &manifest.id)?.is_some() {
        return Ok(());
    }
    let signer = TrustedSigner {
        schema_version: TRUSTED_SIGNER_SCHEMA_VERSION.into(),
        plugin_id: manifest.id.clone(),
        key_id: signature.key_id.clone(),
        public_key: signature.public_key.clone(),
        trusted_at: now_rfc3339(),
    };
    validate_trusted_signer(&signer, &manifest.id)?;
    write_trusted_signer(store, &signer)
}

pub(crate) fn clear_trusted_signer(store: &Path, plugin_id: &str) -> Result<()> {
    let Some(state_dir) = crate::plugin_state_dir(store, plugin_id, false)? else {
        return Ok(());
    };
    let path = state_dir.join(TRUSTED_SIGNER_FILE);
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => Err(
            PluginError::InvalidPackage("plugin trusted-signer record is invalid".into()),
        ),
        Ok(_) => {
            fs::remove_file(&path)
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
            let _ = fs::remove_dir(&state_dir);
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(PluginError::InvalidPackage(error.to_string())),
    }
}

fn invalid_trust_store(detail: impl Into<String>) -> PluginError {
    PluginError::InvalidPackage(format!(
        "publisher trust store is invalid: {}",
        detail.into()
    ))
}

/// Default local publisher trust store path for a plugin store.
///
/// The publisher trust store is a separate file next to the plugin store, not
/// inside it, so plugin-store cleanup does not erase explicit trust decisions.
pub fn default_publisher_trust_store_path(plugin_store_path: impl AsRef<Path>) -> Result<PathBuf> {
    let path = plugin_store_path.as_ref();
    if path.as_os_str().is_empty() {
        return Err(invalid_trust_store("plugin store path is empty"));
    }
    let parent = path
        .parent()
        .filter(|value| !value.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    Ok(parent.join("publisher-trust.json"))
}

fn invalid_trust_record(detail: impl Into<String>) -> PluginError {
    PluginError::InvalidPackage(format!(
        "publisher trust record is invalid: {}",
        detail.into()
    ))
}

/// Local trust store for publisher keys, separate from the plugin store.
///
/// The store records explicit local root-key decisions and signed key
/// transition and revocation records. It does not contact a network service
/// and does not establish a public or marketplace publisher identity.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct PublisherTrustStore {
    pub schema_version: String,
    pub publishers: Vec<TrustedPublisher>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct TrustedPublisher {
    pub publisher_id: String,
    pub root_key_id: String,
    pub root_public_key: String,
    pub trusted_at: String,
    pub records: Vec<PublisherTrustRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "recordType")]
pub enum PublisherTrustRecord {
    #[serde(rename = "keyRotation")]
    KeyRotation(KeyRotationRecord),
    #[serde(rename = "keyRevocation")]
    KeyRevocation(KeyRevocationRecord),
}

impl PublisherTrustRecord {
    pub fn publisher_id(&self) -> &str {
        match self {
            Self::KeyRotation(record) => &record.publisher_id,
            Self::KeyRevocation(record) => &record.publisher_id,
        }
    }

    pub fn record_type(&self) -> &'static str {
        match self {
            Self::KeyRotation(_) => "keyRotation",
            Self::KeyRevocation(_) => "keyRevocation",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct KeyRotationRecord {
    pub schema_version: String,
    pub publisher_id: String,
    pub previous_key_id: String,
    pub previous_public_key: String,
    pub next_key_id: String,
    pub next_public_key: String,
    pub issued_at: String,
    pub previous_signature: String,
    pub next_signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct KeyRevocationRecord {
    pub schema_version: String,
    pub publisher_id: String,
    pub revoked_key_id: String,
    pub revoked_public_key: String,
    pub reason: String,
    pub issued_at: String,
    pub signer_key_id: String,
    pub signer_public_key: String,
    pub signature: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PublisherTrustState {
    Verified,
    Unverified,
    Untrusted,
    Rotated,
    Revoked,
    Mismatch,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PublisherTrustStatus {
    pub state: PublisherTrustState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PublisherTrustSummary {
    pub publisher_id: String,
    pub root_key_id: String,
    pub trusted_at: String,
    pub active_key_id: Option<String>,
    pub record_count: usize,
    pub rotated_key_ids: Vec<String>,
    pub revoked_key_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EvaluatedKeyState {
    Active,
    Rotated,
    Revoked,
}

#[derive(Debug, Clone)]
struct EvaluatedKey {
    key_id: String,
    public_key: String,
    state: EvaluatedKeyState,
    is_root: bool,
}

#[derive(Debug, Clone)]
struct EvaluatedPublisher {
    keys: Vec<EvaluatedKey>,
    active_key_id: Option<String>,
}

fn now_rfc3339_string() -> String {
    now_rfc3339()
}

fn validate_publisher_identifier(publisher_id: &str) -> Result<()> {
    if !valid_plugin_id(publisher_id) {
        return Err(invalid_trust_record(
            "publisherId must be lower-case reverse-DNS style with a dot and at most 160 characters",
        ));
    }
    Ok(())
}

fn validate_timestamp(value: &str, label: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 64
        || !value.bytes().all(|byte| byte.is_ascii_graphic())
        || OffsetDateTime::parse(value, &Rfc3339).is_err()
    {
        return Err(invalid_trust_record(format!(
            "{label} must be an RFC 3339 timestamp"
        )));
    }
    Ok(())
}

fn validate_revocation_reason(reason: &str) -> Result<()> {
    if reason.trim().is_empty()
        || reason.chars().count() > MAX_REASON_CHARS
        || reason.chars().any(char::is_control)
    {
        return Err(invalid_trust_record(format!(
            "revocation reason must be 1 to {MAX_REASON_CHARS} printable characters"
        )));
    }
    Ok(())
}

fn rotation_subject(
    publisher_id: &str,
    previous_key_id: &str,
    previous_public_key: &str,
    next_key_id: &str,
    next_public_key: &str,
    issued_at: &str,
) -> Vec<u8> {
    format!(
        "{ROTATION_DOMAIN}\n{publisher_id}\n{previous_key_id}\n{previous_public_key}\n{next_key_id}\n{next_public_key}\n{issued_at}"
    )
    .into_bytes()
}

fn revocation_subject(
    publisher_id: &str,
    revoked_key_id: &str,
    revoked_public_key: &str,
    reason: &str,
    issued_at: &str,
    signer_key_id: &str,
    signer_public_key: &str,
) -> Vec<u8> {
    format!(
        "{REVOCATION_DOMAIN}\n{publisher_id}\n{revoked_key_id}\n{revoked_public_key}\n{reason}\n{issued_at}\n{signer_key_id}\n{signer_public_key}"
    )
    .into_bytes()
}

fn validate_key_rotation_record(record: &KeyRotationRecord) -> Result<()> {
    if record.schema_version != PUBLISHER_TRUST_SCHEMA_VERSION {
        return Err(invalid_trust_record(
            "key rotation uses an unsupported schemaVersion",
        ));
    }
    validate_publisher_identifier(&record.publisher_id)?;
    validate_timestamp(&record.issued_at, "rotation issuedAt")?;
    signing::verify_key_identity(&record.previous_key_id, &record.previous_public_key)
        .map_err(|_| invalid_trust_record("previous rotation key identity is invalid"))?;
    signing::verify_key_identity(&record.next_key_id, &record.next_public_key)
        .map_err(|_| invalid_trust_record("next rotation key identity is invalid"))?;
    if record.previous_key_id == record.next_key_id
        || record.previous_public_key == record.next_public_key
    {
        return Err(invalid_trust_record(
            "key rotation must change the key ID and public key",
        ));
    }
    let subject = rotation_subject(
        &record.publisher_id,
        &record.previous_key_id,
        &record.previous_public_key,
        &record.next_key_id,
        &record.next_public_key,
        &record.issued_at,
    );
    signing::verify_bytes(
        &record.previous_public_key,
        &subject,
        &record.previous_signature,
        "previous rotation signature",
    )
    .map_err(|_| invalid_trust_record("previous rotation signature is invalid"))?;
    signing::verify_bytes(
        &record.next_public_key,
        &subject,
        &record.next_signature,
        "next rotation signature",
    )
    .map_err(|_| invalid_trust_record("next rotation signature is invalid"))?;
    Ok(())
}

fn validate_key_revocation_record(record: &KeyRevocationRecord) -> Result<()> {
    if record.schema_version != PUBLISHER_TRUST_SCHEMA_VERSION {
        return Err(invalid_trust_record(
            "key revocation uses an unsupported schemaVersion",
        ));
    }
    validate_publisher_identifier(&record.publisher_id)?;
    validate_revocation_reason(&record.reason)?;
    validate_timestamp(&record.issued_at, "revocation issuedAt")?;
    signing::verify_key_identity(&record.revoked_key_id, &record.revoked_public_key)
        .map_err(|_| invalid_trust_record("revoked key identity is invalid"))?;
    signing::verify_key_identity(&record.signer_key_id, &record.signer_public_key)
        .map_err(|_| invalid_trust_record("revocation signer key identity is invalid"))?;
    let subject = revocation_subject(
        &record.publisher_id,
        &record.revoked_key_id,
        &record.revoked_public_key,
        &record.reason,
        &record.issued_at,
        &record.signer_key_id,
        &record.signer_public_key,
    );
    signing::verify_bytes(
        &record.signer_public_key,
        &subject,
        &record.signature,
        "revocation signature",
    )
    .map_err(|_| invalid_trust_record("revocation signature is invalid"))?;
    Ok(())
}

fn record_publisher_id(record: &PublisherTrustRecord) -> &str {
    record.publisher_id()
}

fn validate_trust_record(record: &PublisherTrustRecord) -> Result<()> {
    match record {
        PublisherTrustRecord::KeyRotation(record) => validate_key_rotation_record(record),
        PublisherTrustRecord::KeyRevocation(record) => validate_key_revocation_record(record),
    }
}

fn evaluate_publisher(publisher: &TrustedPublisher) -> Result<EvaluatedPublisher> {
    validate_publisher_identifier(&publisher.publisher_id)?;
    validate_timestamp(&publisher.trusted_at, "trustedAt")?;
    signing::verify_key_identity(&publisher.root_key_id, &publisher.root_public_key)
        .map_err(|_| invalid_trust_record("publisher root key identity is invalid"))?;
    if publisher.records.len() > MAX_RECORDS_PER_PUBLISHER {
        return Err(invalid_trust_record(
            "publisher trust record limit exceeded",
        ));
    }
    let mut keys = vec![EvaluatedKey {
        key_id: publisher.root_key_id.clone(),
        public_key: publisher.root_public_key.clone(),
        state: EvaluatedKeyState::Active,
        is_root: true,
    }];
    let mut active_key_id = Some(publisher.root_key_id.clone());
    let mut root_revoked = false;
    for record in &publisher.records {
        validate_trust_record(record)?;
        if record_publisher_id(record) != publisher.publisher_id {
            return Err(invalid_trust_record(
                "record publisherId does not match the trusted publisher",
            ));
        }
        if root_revoked {
            return Err(invalid_trust_record(
                "records cannot follow revocation of the root key",
            ));
        }
        match record {
            PublisherTrustRecord::KeyRotation(record) => {
                let Some(current) = active_key_id.clone() else {
                    return Err(invalid_trust_record(
                        "key rotation requires an active signing key",
                    ));
                };
                if record.previous_key_id != current {
                    return Err(invalid_trust_record(
                        "key rotation does not continue from the active key",
                    ));
                }
                if keys.iter().any(|key| {
                    key.key_id == record.next_key_id || key.public_key == record.next_public_key
                }) {
                    return Err(invalid_trust_record(
                        "key rotation reuses a key already in the publisher chain",
                    ));
                }
                let previous = keys
                    .iter_mut()
                    .find(|key| {
                        key.key_id == record.previous_key_id
                            && key.public_key == record.previous_public_key
                            && key.state == EvaluatedKeyState::Active
                    })
                    .ok_or_else(|| {
                        invalid_trust_record("key rotation previous key is not active")
                    })?;
                previous.state = EvaluatedKeyState::Rotated;
                keys.push(EvaluatedKey {
                    key_id: record.next_key_id.clone(),
                    public_key: record.next_public_key.clone(),
                    state: EvaluatedKeyState::Active,
                    is_root: false,
                });
                active_key_id = Some(record.next_key_id.clone());
            }
            PublisherTrustRecord::KeyRevocation(record) => {
                let signer_is_root = keys.iter().any(|key| {
                    key.key_id == record.signer_key_id
                        && key.public_key == record.signer_public_key
                        && key.is_root
                        && key.state != EvaluatedKeyState::Revoked
                });
                let signer_is_active = active_key_id.as_deref()
                    == Some(record.signer_key_id.as_str())
                    && keys.iter().any(|key| {
                        key.key_id == record.signer_key_id
                            && key.public_key == record.signer_public_key
                            && key.state == EvaluatedKeyState::Active
                    });
                if !signer_is_root && !signer_is_active {
                    return Err(invalid_trust_record(
                        "revocation is not signed by the trusted root or current active key",
                    ));
                }
                let target_is_root = keys.iter().any(|key| {
                    key.key_id == record.revoked_key_id
                        && key.public_key == record.revoked_public_key
                        && key.is_root
                });
                let mut target_index = None;
                for (index, key) in keys.iter().enumerate() {
                    if key.key_id == record.revoked_key_id
                        && key.public_key == record.revoked_public_key
                    {
                        if key.state == EvaluatedKeyState::Revoked {
                            return Err(invalid_trust_record(
                                "key revocation targets an already revoked key",
                            ));
                        }
                        target_index = Some(index);
                        break;
                    }
                }
                let Some(target_index) = target_index else {
                    return Err(invalid_trust_record(
                        "key revocation targets a key outside the publisher chain",
                    ));
                };
                if target_is_root {
                    root_revoked = true;
                    active_key_id = None;
                    for key in &mut keys {
                        key.state = EvaluatedKeyState::Revoked;
                    }
                } else {
                    keys[target_index].state = EvaluatedKeyState::Revoked;
                    if active_key_id.as_deref() == Some(record.revoked_key_id.as_str()) {
                        active_key_id = None;
                    }
                }
            }
        }
    }
    if let Some(active) = &active_key_id {
        let is_active = keys.iter().any(|key| {
            &key.key_id == active && key.state == EvaluatedKeyState::Active && !root_revoked
        });
        if !is_active {
            return Err(invalid_trust_record(
                "publisher active key state is inconsistent",
            ));
        }
    }
    Ok(EvaluatedPublisher {
        keys,
        active_key_id,
    })
}

fn validate_trust_store(store: &PublisherTrustStore) -> Result<()> {
    if store.schema_version != PUBLISHER_TRUST_SCHEMA_VERSION {
        return Err(invalid_trust_store("unsupported schemaVersion"));
    }
    if store.publishers.len() > MAX_TRUSTED_PUBLISHERS {
        return Err(invalid_trust_store("trusted publisher limit exceeded"));
    }
    let mut publisher_ids = BTreeSet::new();
    let mut key_ids = BTreeSet::new();
    let mut public_keys = BTreeSet::new();
    for publisher in &store.publishers {
        if publisher.publisher_id.len() > 160
            || !publisher_ids.insert(publisher.publisher_id.clone())
        {
            return Err(invalid_trust_store(
                "publisher IDs must be unique and at most 160 characters",
            ));
        }
        let evaluated = evaluate_publisher(publisher)
            .map_err(|error| invalid_trust_store(error.to_string()))?;
        for key in &evaluated.keys {
            if !key_ids.insert(key.key_id.clone()) || !public_keys.insert(key.public_key.clone()) {
                return Err(invalid_trust_store(
                    "a signing key cannot belong to more than one trust-chain entry",
                ));
            }
        }
    }
    Ok(())
}

fn empty_trust_store() -> PublisherTrustStore {
    PublisherTrustStore {
        schema_version: PUBLISHER_TRUST_SCHEMA_VERSION.into(),
        publishers: Vec::new(),
    }
}

fn load_trust_store_or_empty(path: &Path) -> Result<PublisherTrustStore> {
    Ok(read_publisher_trust_store(path)?.unwrap_or_else(empty_trust_store))
}

/// Read and validate the separate local publisher trust store.
///
/// A missing file means no publishers are locally trusted. A malformed,
/// oversized, or symlinked store fails closed.
pub fn read_publisher_trust_store(path: impl AsRef<Path>) -> Result<Option<PublisherTrustStore>> {
    let path = path.as_ref();
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(invalid_trust_store(error.to_string())),
    };
    if metadata.file_type().is_symlink()
        || !metadata.is_file()
        || metadata.len() > MAX_PUBLISHER_TRUST_STORE_BYTES
    {
        return Err(invalid_trust_store(
            "expected a regular file within the size limit",
        ));
    }
    let bytes = fs::read(path).map_err(|error| invalid_trust_store(error.to_string()))?;
    let store: PublisherTrustStore = serde_json::from_slice(&bytes)
        .map_err(|error| invalid_trust_store(format!("invalid JSON: {error}")))?;
    validate_trust_store(&store)?;
    Ok(Some(store))
}

fn write_publisher_trust_store(path: &Path, store: &PublisherTrustStore) -> Result<()> {
    validate_trust_store(store)?;
    let parent = path
        .parent()
        .filter(|value| !value.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|error| invalid_trust_store(error.to_string()))?;
    let parent = parent
        .canonicalize()
        .map_err(|error| invalid_trust_store(error.to_string()))?;
    let file_name = path
        .file_name()
        .ok_or_else(|| invalid_trust_store("trust store path must name a file"))?;
    let destination = parent.join(file_name);
    match fs::symlink_metadata(&destination) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            return Err(invalid_trust_store(
                "existing trust store path is not a regular file",
            ));
        }
        Ok(metadata) if metadata.len() > MAX_PUBLISHER_TRUST_STORE_BYTES => {
            return Err(invalid_trust_store(
                "existing trust store exceeds the size limit",
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(invalid_trust_store(error.to_string())),
    }
    let mut bytes =
        serde_json::to_vec_pretty(store).map_err(|error| invalid_trust_store(error.to_string()))?;
    bytes.push(b'\n');
    let sequence = PUBLISHER_TRUST_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temporary = parent.join(format!(
        ".publisher-trust-{}-{sequence}.tmp",
        std::process::id()
    ));
    let write_result = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(&bytes)?;
        file.sync_all()
    })();
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temporary);
        return Err(invalid_trust_store(error.to_string()));
    }
    match fs::rename(&temporary, &destination) {
        Ok(()) => Ok(()),
        Err(first_error) => match fs::symlink_metadata(&destination) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
                let _ = fs::remove_file(&temporary);
                Err(invalid_trust_store(
                    "existing trust store path is not a regular file",
                ))
            }
            Ok(_) => {
                if let Err(error) = fs::remove_file(&destination) {
                    let _ = fs::remove_file(&temporary);
                    return Err(invalid_trust_store(error.to_string()));
                }
                if let Err(error) = fs::rename(&temporary, &destination) {
                    let _ = fs::remove_file(&temporary);
                    return Err(invalid_trust_store(format!("{first_error}; {error}")));
                }
                Ok(())
            }
            Err(error) => {
                let _ = fs::remove_file(&temporary);
                Err(invalid_trust_store(error.to_string()))
            }
        },
    }
}

/// Read one signed publisher rotation or revocation record from a file.
pub fn read_publisher_trust_record(path: impl AsRef<Path>) -> Result<PublisherTrustRecord> {
    let path = path.as_ref();
    let metadata =
        fs::symlink_metadata(path).map_err(|error| invalid_trust_record(error.to_string()))?;
    if metadata.file_type().is_symlink()
        || !metadata.is_file()
        || metadata.len() > MAX_PUBLISHER_TRUST_RECORD_BYTES
    {
        return Err(invalid_trust_record(
            "expected a regular file within the size limit",
        ));
    }
    let bytes = fs::read(path).map_err(|error| invalid_trust_record(error.to_string()))?;
    let record: PublisherTrustRecord = serde_json::from_slice(&bytes)
        .map_err(|error| invalid_trust_record(format!("invalid JSON: {error}")))?;
    validate_trust_record(&record)?;
    Ok(record)
}

/// Write a signed publisher trust record as a new JSON file.
pub fn write_publisher_trust_record(
    path: impl AsRef<Path>,
    record: &PublisherTrustRecord,
) -> Result<PathBuf> {
    validate_trust_record(record)?;
    let path = path.as_ref();
    let parent = path
        .parent()
        .filter(|value| !value.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|error| invalid_trust_record(error.to_string()))?;
    let parent = parent
        .canonicalize()
        .map_err(|error| invalid_trust_record(error.to_string()))?;
    let file_name = path
        .file_name()
        .ok_or_else(|| invalid_trust_record("record output path must name a file"))?;
    let destination = parent.join(file_name);
    if destination.exists() {
        return Err(invalid_trust_record(
            "record output already exists; refusing to overwrite it",
        ));
    }
    let mut bytes = serde_json::to_vec_pretty(record)
        .map_err(|error| invalid_trust_record(error.to_string()))?;
    bytes.push(b'\n');
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&destination)
        .map_err(|error| invalid_trust_record(error.to_string()))?;
    if let Err(error) = file.write_all(&bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&destination);
        return Err(invalid_trust_record(error.to_string()));
    }
    Ok(destination)
}

/// Create a dual-signed key rotation record from one publisher key to another.
///
/// The previous key authorizes the transition and the next key acknowledges
/// it. The record is offline data; importing it updates only the explicit
/// local publisher trust store and never the plugin store or local signer pin.
pub fn create_key_rotation_record(
    publisher_id: &str,
    previous_key_path: impl AsRef<Path>,
    next_key_path: impl AsRef<Path>,
) -> Result<PublisherTrustRecord> {
    validate_publisher_identifier(publisher_id)?;
    let previous_key = signing::read_developer_key(previous_key_path.as_ref())?;
    let next_key = signing::read_developer_key(next_key_path.as_ref())?;
    let (previous_key_id, previous_public_key) = signing::signing_key_identity(&previous_key);
    let (next_key_id, next_public_key) = signing::signing_key_identity(&next_key);
    if previous_key_id == next_key_id || previous_public_key == next_public_key {
        return Err(invalid_trust_record("rotation keys must be different"));
    }
    let issued_at = now_rfc3339_string();
    let subject = rotation_subject(
        publisher_id,
        &previous_key_id,
        &previous_public_key,
        &next_key_id,
        &next_public_key,
        &issued_at,
    );
    let record = PublisherTrustRecord::KeyRotation(KeyRotationRecord {
        schema_version: PUBLISHER_TRUST_SCHEMA_VERSION.into(),
        publisher_id: publisher_id.into(),
        previous_key_id,
        previous_public_key,
        next_key_id,
        next_public_key,
        issued_at,
        previous_signature: signing::sign_bytes(&previous_key, &subject),
        next_signature: signing::sign_bytes(&next_key, &subject),
    });
    validate_trust_record(&record)?;
    Ok(record)
}

/// Create a signed revocation record for one key in a publisher chain.
///
/// The signer must later be verified against the trusted publisher chain on
/// import; locally this function only proves possession of the signer key.
pub fn create_key_revocation_record(
    publisher_id: &str,
    signer_key_path: impl AsRef<Path>,
    revoked_key_id: &str,
    revoked_public_key: &str,
    reason: &str,
) -> Result<PublisherTrustRecord> {
    validate_publisher_identifier(publisher_id)?;
    validate_revocation_reason(reason)?;
    signing::verify_key_identity(revoked_key_id, revoked_public_key)
        .map_err(|_| invalid_trust_record("revoked key identity is invalid"))?;
    let signer_key = signing::read_developer_key(signer_key_path.as_ref())?;
    let (signer_key_id, signer_public_key) = signing::signing_key_identity(&signer_key);
    let issued_at = now_rfc3339_string();
    let subject = revocation_subject(
        publisher_id,
        revoked_key_id,
        revoked_public_key,
        reason,
        &issued_at,
        &signer_key_id,
        &signer_public_key,
    );
    let record = PublisherTrustRecord::KeyRevocation(KeyRevocationRecord {
        schema_version: PUBLISHER_TRUST_SCHEMA_VERSION.into(),
        publisher_id: publisher_id.into(),
        revoked_key_id: revoked_key_id.into(),
        revoked_public_key: revoked_public_key.into(),
        reason: reason.into(),
        issued_at,
        signer_key_id,
        signer_public_key,
        signature: signing::sign_bytes(&signer_key, &subject),
    });
    validate_trust_record(&record)?;
    Ok(record)
}

/// Explicitly trust a publisher root key in the local trust store.
///
/// The key ID must be derived from the public key. An existing entry is not
/// replaced unless `replace` is true, so root rotation requires a deliberate
/// local decision.
pub fn trust_publisher_root(
    trust_store_path: impl AsRef<Path>,
    publisher_id: &str,
    root_key_id: &str,
    root_public_key: &str,
    replace: bool,
) -> Result<TrustedPublisher> {
    validate_publisher_identifier(publisher_id)?;
    signing::verify_key_identity(root_key_id, root_public_key)
        .map_err(|_| invalid_trust_record("publisher root key identity is invalid"))?;
    let path = trust_store_path.as_ref();
    let mut store = load_trust_store_or_empty(path)?;
    if let Some(index) = store
        .publishers
        .iter()
        .position(|publisher| publisher.publisher_id == publisher_id)
    {
        if !replace {
            return Err(invalid_trust_store(format!(
                "publisher {publisher_id} is already locally trusted; pass --replace to replace its root"
            )));
        }
        store.publishers.remove(index);
    }
    let trusted = TrustedPublisher {
        publisher_id: publisher_id.into(),
        root_key_id: root_key_id.into(),
        root_public_key: root_public_key.into(),
        trusted_at: now_rfc3339_string(),
        records: Vec::new(),
    };
    store.publishers.push(trusted.clone());
    validate_trust_store(&store)?;
    write_publisher_trust_store(path, &store)?;
    Ok(trusted)
}

/// Remove a locally trusted publisher, including its imported records.
pub fn remove_trusted_publisher(
    trust_store_path: impl AsRef<Path>,
    publisher_id: &str,
) -> Result<bool> {
    validate_publisher_identifier(publisher_id)?;
    let path = trust_store_path.as_ref();
    let Some(mut store) = read_publisher_trust_store(path)? else {
        return Ok(false);
    };
    let Some(index) = store
        .publishers
        .iter()
        .position(|publisher| publisher.publisher_id == publisher_id)
    else {
        return Ok(false);
    };
    store.publishers.remove(index);
    validate_trust_store(&store)?;
    write_publisher_trust_store(path, &store)?;
    Ok(true)
}

/// Verify and append a signed rotation or revocation record to an explicitly
/// trusted publisher entry in the local trust store.
pub fn import_publisher_trust_record(
    trust_store_path: impl AsRef<Path>,
    record_path: impl AsRef<Path>,
) -> Result<(PublisherTrustRecord, TrustedPublisher)> {
    let record = read_publisher_trust_record(record_path)?;
    let publisher_id = record_publisher_id(&record).to_string();
    let path = trust_store_path.as_ref();
    let Some(mut store) = read_publisher_trust_store(path)? else {
        return Err(invalid_trust_store(format!(
            "no locally trusted publisher {publisher_id}; trust its root key first"
        )));
    };
    let Some(index) = store
        .publishers
        .iter()
        .position(|publisher| publisher.publisher_id == publisher_id)
    else {
        return Err(invalid_trust_store(format!(
            "publisher {publisher_id} is not locally trusted; trust its root key first"
        )));
    };
    if store.publishers[index].records.len() >= MAX_RECORDS_PER_PUBLISHER {
        return Err(invalid_trust_store(format!(
            "publisher {publisher_id} has reached the trust record limit"
        )));
    }
    store.publishers[index].records.push(record.clone());
    validate_trust_store(&store)?;
    write_publisher_trust_store(path, &store)?;
    Ok((record, store.publishers[index].clone()))
}

/// Summarize locally trusted publishers and evaluated key states.
pub fn publisher_trust_summaries(
    trust_store_path: impl AsRef<Path>,
) -> Result<Vec<PublisherTrustSummary>> {
    let Some(store) = read_publisher_trust_store(trust_store_path)? else {
        return Ok(Vec::new());
    };
    let mut summaries = Vec::with_capacity(store.publishers.len());
    for publisher in &store.publishers {
        let evaluated = evaluate_publisher(publisher)?;
        let mut rotated_key_ids = Vec::new();
        let mut revoked_key_ids = Vec::new();
        for key in &evaluated.keys {
            match key.state {
                EvaluatedKeyState::Rotated => rotated_key_ids.push(key.key_id.clone()),
                EvaluatedKeyState::Revoked => revoked_key_ids.push(key.key_id.clone()),
                EvaluatedKeyState::Active => {}
            }
        }
        summaries.push(PublisherTrustSummary {
            publisher_id: publisher.publisher_id.clone(),
            root_key_id: publisher.root_key_id.clone(),
            trusted_at: publisher.trusted_at.clone(),
            active_key_id: evaluated.active_key_id,
            record_count: publisher.records.len(),
            rotated_key_ids,
            revoked_key_ids,
        });
    }
    Ok(summaries)
}

fn build_trust_status(
    state: PublisherTrustState,
    publisher_id: Option<String>,
    key_id: Option<String>,
    detail: impl Into<String>,
) -> PublisherTrustStatus {
    PublisherTrustStatus {
        state,
        publisher_id,
        key_id,
        detail: Some(detail.into()),
    }
}

fn find_known_key<'a>(
    evaluated: &'a [(String, EvaluatedPublisher)],
    signature: &PluginSignature,
) -> Option<(&'a str, &'a EvaluatedKey)> {
    for (owner, publisher) in evaluated {
        if let Some(key) = publisher
            .keys
            .iter()
            .find(|key| key.key_id == signature.key_id && key.public_key == signature.public_key)
        {
            return Some((owner.as_str(), key));
        }
    }
    None
}

/// Classify a package's publisher trust using only the local trust store.
///
/// A missing or empty store yields `unverified`; this is a display and policy
/// classification, not network discovery or public publisher verification.
/// Malformed trust state returns an error instead of silently degrading.
pub fn publisher_trust_status(
    trust_store_path: impl AsRef<Path>,
    manifest: &PluginManifest,
    signature: Option<&PluginSignature>,
) -> Result<PublisherTrustStatus> {
    let store = load_trust_store_or_empty(trust_store_path.as_ref())?;
    let mut evaluated = Vec::with_capacity(store.publishers.len());
    for publisher in &store.publishers {
        let result = evaluate_publisher(publisher)?;
        evaluated.push((publisher.publisher_id.clone(), result));
    }
    let declared = manifest.publisher_id.as_deref();
    let declared_is_trusted = declared.is_some_and(|declared| {
        evaluated
            .iter()
            .any(|(publisher_id, _)| publisher_id == declared)
    });
    let Some(signature) = signature else {
        if let Some(declared) = declared.filter(|_| declared_is_trusted) {
            return Ok(build_trust_status(
                PublisherTrustState::Untrusted,
                Some(declared.to_string()),
                None,
                format!("Publisher {declared} is locally trusted, but this package is unsigned."),
            ));
        }
        return Ok(build_trust_status(
            PublisherTrustState::Unverified,
            declared.map(str::to_string),
            None,
            "No locally trusted publisher root matches this unsigned package; local side-loading policy applies.",
        ));
    };
    if let Some((owner, key)) = find_known_key(&evaluated, signature) {
        let declared_matches = declared == Some(owner);
        return Ok(match (key.state, declared_matches) {
            (EvaluatedKeyState::Revoked, _) => build_trust_status(
                PublisherTrustState::Revoked,
                Some(owner.to_string()),
                Some(signature.key_id.clone()),
                format!(
                    "Signing key {} for publisher {owner} is revoked.",
                    signature.key_id
                ),
            ),
            (EvaluatedKeyState::Rotated, true) => build_trust_status(
                PublisherTrustState::Rotated,
                Some(owner.to_string()),
                Some(signature.key_id.clone()),
                format!(
                    "Signing key {} for publisher {owner} has been rotated and cannot sign new installs or updates.",
                    signature.key_id
                ),
            ),
            (EvaluatedKeyState::Rotated, false) | (EvaluatedKeyState::Active, false) => {
                let detail = match declared {
                    Some(declared) => format!(
                        "Package declares publisher {declared}, but signing key {} belongs to trusted publisher {owner}.",
                        signature.key_id
                    ),
                    None => format!(
                        "Package does not declare a publisherId, but signing key {} belongs to trusted publisher {owner}.",
                        signature.key_id
                    ),
                };
                build_trust_status(
                    PublisherTrustState::Mismatch,
                    Some(owner.to_string()),
                    Some(signature.key_id.clone()),
                    detail,
                )
            }
            (EvaluatedKeyState::Active, true) => PublisherTrustStatus {
                state: PublisherTrustState::Verified,
                publisher_id: Some(owner.to_string()),
                key_id: Some(signature.key_id.clone()),
                detail: Some(format!(
                    "Publisher {owner} matches its current locally trusted signing key."
                )),
            },
        });
    }
    if let Some(declared) = declared.filter(|_| declared_is_trusted) {
        return Ok(build_trust_status(
            PublisherTrustState::Untrusted,
            Some(declared.to_string()),
            Some(signature.key_id.clone()),
            format!(
                "Publisher {declared} is locally trusted, but signing key {} is not its current trusted key.",
                signature.key_id
            ),
        ));
    }
    Ok(build_trust_status(
        PublisherTrustState::Unverified,
        declared.map(str::to_string),
        Some(signature.key_id.clone()),
        "No locally trusted publisher root matches this signing key; local signature and signer pinning apply only.",
    ))
}

fn enforce_trust_status(
    status: PublisherTrustStatus,
    allow_rotated: bool,
) -> Result<PublisherTrustStatus> {
    let allowed = matches!(
        status.state,
        PublisherTrustState::Verified | PublisherTrustState::Unverified
    ) || (allow_rotated && status.state == PublisherTrustState::Rotated);
    if allowed {
        return Ok(status);
    }
    Err(PluginError::PublisherTrustRejected(
        status
            .detail
            .unwrap_or_else(|| "publisher trust check rejected the package".into()),
    ))
}

/// Enforce publisher trust before a new install or update.
///
/// Untrusted side-loads with no matching trusted publisher remain allowed so
/// local workflows are preserved. Packages from a locally trusted publisher
/// must be signed by its current key and must declare the matching
/// `publisherId`; revoked and rotated keys are rejected.
pub fn verify_publisher_for_install(
    trust_store_path: impl AsRef<Path>,
    manifest: &PluginManifest,
    signature: Option<&PluginSignature>,
) -> Result<PublisherTrustStatus> {
    let status = publisher_trust_status(trust_store_path, manifest, signature)?;
    enforce_trust_status(status, false)
}

/// Enforce publisher trust before running or rolling back an installed package.
///
/// Revocation, publisher mismatch, and packages from a locally trusted
/// publisher that fail its key check are rejected. A rotated predecessor key
/// remains valid for running or rolling back packages already installed.
pub fn verify_publisher_for_execution(
    trust_store_path: impl AsRef<Path>,
    manifest: &PluginManifest,
    signature: Option<&PluginSignature>,
) -> Result<PublisherTrustStatus> {
    let status = publisher_trust_status(trust_store_path, manifest, signature)?;
    enforce_trust_status(status, true)
}
