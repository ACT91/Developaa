use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

use crate::signing;
use crate::{valid_plugin_id, PluginError, PluginManifest, PluginSignature, Result};

const TRUSTED_SIGNER_SCHEMA_VERSION: &str = "1";
const TRUSTED_SIGNER_FILE: &str = "trusted-signer.json";
const MAX_TRUSTED_SIGNER_BYTES: u64 = 4 * 1024;
static TRUST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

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
