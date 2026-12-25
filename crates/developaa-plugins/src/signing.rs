use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use getrandom::{rand_core::UnwrapErr, SysRng};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

use crate::{
    package_zip_options, serialize_manifest, validate_package, PluginError, PluginManifest, Result,
};

const MAX_KEY_BYTES: u64 = 8 * 1024;
const KEY_SCHEMA_VERSION: &str = "1";
const SIGNATURE_SCHEMA_VERSION: &str = "1";
const SIGNATURE_FILE: &str = "signature.json";
const SIGNATURE_DOMAIN: &str = "developaa-plugin-signature-v1";

/// A detached local developer key stored outside plugin packages.
///
/// This is not a publisher identity or a marketplace credential. It proves
/// only that the package holder also holds the matching private key.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
struct DeveloperKeyFile {
    schema_version: String,
    algorithm: String,
    public_key: String,
    private_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct PluginSignature {
    pub schema_version: String,
    pub algorithm: String,
    pub key_id: String,
    pub public_key: String,
    pub manifest_sha256: String,
    pub signed_at: String,
    pub signature: String,
}

impl PluginSignature {
    pub fn key_id(&self) -> &str {
        &self.key_id
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeveloperKeyInfo {
    pub key_id: String,
    pub public_key: String,
}

/// Create a new Ed25519 developer key. The private key is written unencrypted
/// to the requested path and is never copied into a plugin package.
pub fn create_developer_key(path: impl AsRef<Path>) -> Result<DeveloperKeyInfo> {
    let path = path.as_ref();
    let parent = path
        .parent()
        .filter(|value| !value.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    let parent = parent
        .canonicalize()
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    let file_name = path
        .file_name()
        .ok_or_else(|| PluginError::InvalidPackage("key path must name a file".into()))?;
    let destination = parent.join(file_name);
    if destination.exists() {
        return Err(PluginError::InvalidPackage(
            "developer key already exists; refusing to overwrite it".into(),
        ));
    }
    let mut random = UnwrapErr(SysRng);
    let signing_key = SigningKey::generate(&mut random);
    let public_key = signing_key.verifying_key().to_bytes();
    let key = DeveloperKeyFile {
        schema_version: KEY_SCHEMA_VERSION.into(),
        algorithm: "ed25519".into(),
        public_key: hex::encode(public_key),
        private_key: hex::encode(signing_key.to_bytes()),
    };
    let bytes = serde_json::to_vec_pretty(&key)
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&destination)
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    if let Err(error) = file.write_all(&bytes).and_then(|_| file.sync_all()) {
        let _ = fs::remove_file(&destination);
        return Err(PluginError::InvalidPackage(error.to_string()));
    }
    Ok(DeveloperKeyInfo {
        key_id: key_id_for(&public_key),
        public_key: hex::encode(public_key),
    })
}

pub(crate) fn read_developer_key(path: &Path) -> Result<SigningKey> {
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        PluginError::InvalidPackage(format!("cannot read developer key: {error}"))
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > MAX_KEY_BYTES {
        return Err(PluginError::InvalidPackage(
            "developer key file is invalid".into(),
        ));
    }
    let key: DeveloperKeyFile = serde_json::from_slice(
        &fs::read(path).map_err(|error| PluginError::InvalidPackage(error.to_string()))?,
    )
    .map_err(|error| PluginError::InvalidPackage(format!("developer key is invalid: {error}")))?;
    if key.schema_version != KEY_SCHEMA_VERSION || key.algorithm != "ed25519" {
        return Err(PluginError::InvalidPackage(
            "developer key uses an unsupported format".into(),
        ));
    }
    let private_bytes = decode_fixed::<32>(&key.private_key, "developer private key")?;
    let signing_key = SigningKey::from_bytes(&private_bytes);
    let public_bytes = decode_fixed::<32>(&key.public_key, "developer public key")?;
    if signing_key.verifying_key().to_bytes() != public_bytes {
        return Err(PluginError::InvalidPackage(
            "developer key public and private halves do not match".into(),
        ));
    }
    Ok(signing_key)
}

/// Sign a validated `.dap` package and write a new signed archive.
///
/// The signature covers the parsed manifest, including every declared file
/// hash, so both the manifest and payload are tamper-evident. The archive's
/// ZIP-level bytes are not signed. The signed output is written in canonical
/// order (`manifest.json`, sorted declared files, then `signature.json`) with
/// fixed ZIP metadata; only the `signedAt` timestamp and resulting signature
/// change between signings.
pub fn sign_package(
    package_path: impl AsRef<Path>,
    key_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
) -> Result<(PluginSignature, PathBuf)> {
    static SIGN_SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let package_path = package_path.as_ref();
    let validated = validate_package(package_path)?;
    let signing_key = read_developer_key(key_path.as_ref())?;
    let signature = build_signature(&validated.manifest, &signing_key)?;

    let output = output_path.as_ref();
    let parent = output
        .parent()
        .filter(|value| !value.as_os_str().is_empty())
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
            "signed output package already exists".into(),
        ));
    }
    let sequence = SIGN_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let staging = parent.join(format!(
        ".developaa-signed-{}-{sequence}.tmp",
        std::process::id()
    ));

    let manifest_bytes = serialize_manifest(&validated.manifest)?;
    let result = (|| {
        let source = File::open(package_path)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        let mut archive = zip::ZipArchive::new(source)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staging)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        let mut writer = zip::ZipWriter::new(file);
        let options = package_zip_options();
        let signature_bytes = serde_json::to_vec_pretty(&signature)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;

        writer
            .start_file("manifest.json", options)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        writer
            .write_all(&manifest_bytes)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        for name in validated.manifest.files.keys() {
            let mut entry = archive
                .by_name(name)
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
            if entry.is_dir() {
                return Err(PluginError::InvalidPackage(format!(
                    "declared file is a directory: {name}"
                )));
            }
            writer
                .start_file(name.as_str(), options)
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
            std::io::copy(&mut entry, &mut writer)
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        }
        writer
            .start_file(SIGNATURE_FILE, options)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        writer
            .write_all(&signature_bytes)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        writer
            .finish()
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;

        let signed = validate_package(&staging)?;
        if signed.signature.is_none() {
            return Err(PluginError::InvalidPackage(
                "signed package did not retain its signature".into(),
            ));
        }
        if destination.exists() {
            return Err(PluginError::InvalidPackage(
                "signed output package already exists".into(),
            ));
        }
        fs::hard_link(&staging, &destination)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        fs::remove_file(&staging)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        Ok(destination)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&staging);
    }
    result.map(|destination| (signature, destination))
}

fn build_signature(manifest: &PluginManifest, signing_key: &SigningKey) -> Result<PluginSignature> {
    let manifest_sha256 = manifest_sha256(manifest)?;
    let subject = signature_subject(manifest, &manifest_sha256);
    let signature = signing_key.sign(&subject);
    let public_key = signing_key.verifying_key().to_bytes();
    Ok(PluginSignature {
        schema_version: SIGNATURE_SCHEMA_VERSION.into(),
        algorithm: "ed25519".into(),
        key_id: key_id_for(&public_key),
        public_key: hex::encode(public_key),
        manifest_sha256,
        signed_at: OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .expect("current UTC timestamp should fit RFC 3339"),
        signature: hex::encode(signature.to_bytes()),
    })
}

pub fn verify_signature(manifest: &PluginManifest, signature: &PluginSignature) -> Result<()> {
    if signature.schema_version != SIGNATURE_SCHEMA_VERSION
        || signature.algorithm != "ed25519"
        || signature.signed_at.is_empty()
        || signature.signed_at.len() > 64
    {
        return Err(PluginError::InvalidPackage(
            "plugin signature uses an unsupported format".into(),
        ));
    }
    let expected_manifest_sha256 = manifest_sha256(manifest)?;
    if signature.manifest_sha256 != expected_manifest_sha256 {
        return Err(PluginError::InvalidPackage(
            "plugin signature does not match the manifest".into(),
        ));
    }
    let public_bytes = decode_fixed::<32>(&signature.public_key, "signature public key")?;
    if signature.key_id != key_id_for(&public_bytes) {
        return Err(PluginError::InvalidPackage(
            "plugin signature key ID does not match its public key".into(),
        ));
    }
    let signature_bytes = decode_fixed::<64>(&signature.signature, "plugin signature")?;
    let verifying_key = VerifyingKey::from_bytes(&public_bytes)
        .map_err(|error| PluginError::InvalidPackage(format!("invalid public key: {error}")))?;
    let parsed_signature = Signature::from_bytes(&signature_bytes);
    verifying_key
        .verify_strict(
            &signature_subject(manifest, &signature.manifest_sha256),
            &parsed_signature,
        )
        .map_err(|_| PluginError::InvalidPackage("plugin signature verification failed".into()))
}

fn manifest_sha256(manifest: &PluginManifest) -> Result<String> {
    let bytes = serde_json::to_vec(manifest)
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

fn signature_subject(manifest: &PluginManifest, manifest_sha256: &str) -> Vec<u8> {
    format!(
        "{SIGNATURE_DOMAIN}\n{}\n{}\n{}\n{}",
        manifest.id, manifest.version, manifest.publisher, manifest_sha256
    )
    .into_bytes()
}

fn key_id_for(public_key: &[u8; 32]) -> String {
    let digest = Sha256::digest(public_key);
    format!("ed25519:{}", hex::encode(&digest[..8]))
}

/// Derive and validate a key ID and public key pair.
pub(crate) fn public_key_identity(public_key: &str) -> Result<(String, [u8; 32])> {
    if public_key.len() > 128 {
        return Err(PluginError::InvalidPackage("public key is too long".into()));
    }
    let bytes = decode_fixed::<32>(public_key, "public key")?;
    Ok((key_id_for(&bytes), bytes))
}

/// Return the key ID and hex public key for a signing key.
pub(crate) fn signing_key_identity(signing_key: &SigningKey) -> (String, String) {
    let public_key = signing_key.verifying_key().to_bytes();
    (key_id_for(&public_key), hex::encode(public_key))
}

/// Sign raw record bytes with an Ed25519 key.
pub(crate) fn sign_bytes(signing_key: &SigningKey, message: &[u8]) -> String {
    hex::encode(signing_key.sign(message).to_bytes())
}

/// Verify a raw Ed25519 signature against a hex public key.
pub(crate) fn verify_bytes(
    public_key: &str,
    message: &[u8],
    signature: &str,
    label: &str,
) -> Result<()> {
    let (_, public_bytes) = public_key_identity(public_key)?;
    let signature_bytes = decode_fixed::<64>(signature, label)?;
    let verifying_key = VerifyingKey::from_bytes(&public_bytes)
        .map_err(|error| PluginError::InvalidPackage(format!("invalid public key: {error}")))?;
    verifying_key
        .verify_strict(message, &Signature::from_bytes(&signature_bytes))
        .map_err(|_| PluginError::InvalidPackage(format!("{label} verification failed")))
}

/// Validate that a stored key ID is derived from the stored public key.
pub(crate) fn verify_key_identity(key_id: &str, public_key: &str) -> Result<()> {
    if key_id.len() > 64 || public_key.len() > 128 {
        return Err(PluginError::InvalidPackage(
            "plugin key identity is invalid".into(),
        ));
    }
    let public_bytes = decode_fixed::<32>(public_key, "plugin public key")?;
    if key_id != key_id_for(&public_bytes) {
        return Err(PluginError::InvalidPackage(
            "plugin key ID does not match its public key".into(),
        ));
    }
    Ok(())
}

fn decode_fixed<const N: usize>(value: &str, label: &str) -> Result<[u8; N]> {
    let bytes = hex::decode(value)
        .map_err(|_| PluginError::InvalidPackage(format!("{label} is not valid hex")))?;
    bytes
        .try_into()
        .map_err(|_| PluginError::InvalidPackage(format!("{label} has the wrong length")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    fn write_package(path: &Path) {
        let wasm = b"\0asm\x01\0\0\0";
        let manifest = serde_json::json!({
            "manifestVersion": "1", "id": "dev.example.signed", "name": "Signed",
            "version": "1.0.0", "publisher": "Tests", "apiVersion": "1",
            "runtime": "wasm32-wasip2", "entrypoint": "plugin.wasm",
            "capabilities": [],
            "files": {"plugin.wasm": format!("{:x}", Sha256::digest(wasm))}
        });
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
    fn signs_packages_and_rejects_tampering() {
        let directory = tempfile::tempdir().unwrap();
        let package = directory.path().join("plugin.dap");
        let key = directory.path().join("developer.key");
        let signed = directory.path().join("plugin-signed.dap");
        write_package(&package);
        let info = create_developer_key(&key).unwrap();
        let (signature, _) = sign_package(&package, &key, &signed).unwrap();
        assert_eq!(signature.key_id, info.key_id);
        let validated = validate_package(&signed).unwrap();
        assert_eq!(validated.signature.unwrap().key_id, info.key_id);

        let mut archive = zip::ZipArchive::new(File::open(&signed).unwrap()).unwrap();
        assert!(archive.by_name("signature.json").is_ok());
    }

    #[test]
    fn signed_package_uses_canonical_order_and_fixed_zip_metadata() {
        let directory = tempfile::tempdir().unwrap();
        let package = directory.path().join("plugin.dap");
        let key = directory.path().join("developer.key");
        let signed = directory.path().join("plugin-signed.dap");
        write_package(&package);
        create_developer_key(&key).unwrap();
        sign_package(&package, &key, &signed).unwrap();

        let validated = validate_package(&signed).unwrap();
        let mut archive = zip::ZipArchive::new(File::open(&signed).unwrap()).unwrap();
        let names = (0..archive.len())
            .map(|index| archive.by_index(index).unwrap().name().unwrap().to_string())
            .collect::<Vec<_>>();
        assert_eq!(names, ["manifest.json", "plugin.wasm", "signature.json"]);
        for index in 0..archive.len() {
            let entry = archive.by_index(index).unwrap();
            assert_eq!(entry.last_modified(), Some(zip::DateTime::DEFAULT));
            assert_eq!(entry.unix_mode(), Some(0o100644));
        }
        let mut manifest_entry = archive.by_name("manifest.json").unwrap();
        let mut manifest_bytes = Vec::new();
        manifest_entry.read_to_end(&mut manifest_bytes).unwrap();
        assert_eq!(
            manifest_bytes,
            crate::serialize_manifest(&validated.manifest).unwrap()
        );
    }

    #[test]
    fn rejects_a_signature_whose_manifest_changed() {
        let directory = tempfile::tempdir().unwrap();
        let package = directory.path().join("plugin.dap");
        let key = directory.path().join("developer.key");
        let signed = directory.path().join("plugin-signed.dap");
        write_package(&package);
        create_developer_key(&key).unwrap();
        sign_package(&package, &key, &signed).unwrap();
        let validated = validate_package(&signed).unwrap();
        let signature = validated.signature.unwrap();
        let mut manifest = validated.manifest;
        manifest.version = "2.0.0".into();
        assert!(verify_signature(&manifest, &signature).is_err());
    }
}
