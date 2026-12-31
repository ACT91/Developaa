use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use developaa_security::{
    finding_fingerprint, rule_summary, validate_finding_input, SecurityExtensionResult,
    SecurityFinding, SecurityFindingInput, SecurityRuleDefinition, SecurityRuleSummary,
    SecurityScanRequest, SecuritySourceStatus, MAX_FINDING_MESSAGE_BYTES, MAX_SCAN_FINDINGS,
};

use crate::{
    append_audit_event, invoke_installed_scan, is_plugin_active, is_plugin_enabled, list_installed,
    read_permissions, validate_installed_package, verify_publisher_for_execution, AuditEvent,
    InstalledPackage, PluginError, PluginManifest, PluginPermissions, SECURITY_CAPABILITIES,
};

enum ScanCandidate {
    Valid(InstalledPackage),
    Invalid {
        manifest: PluginManifest,
        message: String,
    },
}

/// Run all installed security extensions for one bounded workspace scan.
///
/// Each source is evaluated independently: missing grants, disabled or
/// inactive versions, publisher trust rejection, and invocation failures are
/// reported on that source instead of failing the whole scan. Findings are
/// attributed to their extension and returned only for sources that ran.
pub fn scan_security_extensions(
    store_path: &Path,
    publisher_trust_store: &Path,
    workspace_id: &str,
    workspace_name: &str,
    workspace_root: &Path,
    files: &[String],
    files_truncated: bool,
) -> Vec<SecurityExtensionResult> {
    let installed = match list_installed(store_path) {
        Ok(installed) => installed,
        Err(_) => return Vec::new(),
    };
    let mut candidates = Vec::new();
    for path in installed {
        // Only the active installed version is a scan source. Older versions
        // kept for rollback must not make a scan appear partial.
        if matches!(is_plugin_active(&path, store_path), Ok(false)) {
            continue;
        }
        match validate_installed_package(&path) {
            Ok(package) => {
                if declares_security_source(&package.manifest) {
                    candidates.push(ScanCandidate::Valid(package));
                }
            }
            Err(error) => {
                if let Ok(bytes) = std::fs::read(path.join("manifest.json")) {
                    if let Ok(manifest) = serde_json::from_slice::<PluginManifest>(&bytes) {
                        if declares_security_source(&manifest) {
                            candidates.push(ScanCandidate::Invalid {
                                manifest,
                                message: bounded_message(&format!(
                                    "installed package validation failed: {error}"
                                )),
                            });
                        }
                    }
                }
            }
        }
    }
    candidates.sort_by_key(|candidate| match candidate {
        ScanCandidate::Valid(package) => (
            package.manifest.id.clone(),
            package.manifest.version.clone(),
            package.install_path.clone(),
        ),
        ScanCandidate::Invalid { manifest, .. } => (
            manifest.id.clone(),
            manifest.version.clone(),
            PathBuf::new(),
        ),
    });
    let request = SecurityScanRequest {
        workspace_id: workspace_id.to_string(),
        workspace_name: workspace_name.to_string(),
        workspace_root: workspace_root.to_path_buf(),
        files: files.to_vec(),
        files_truncated,
    };
    candidates
        .into_iter()
        .map(|candidate| match candidate {
            ScanCandidate::Invalid { manifest, message } => {
                failed_audited_result(store_path, &manifest, message)
            }
            ScanCandidate::Valid(package) => {
                scan_package(store_path, publisher_trust_store, &request, package)
            }
        })
        .collect()
}

fn scan_package(
    store_path: &Path,
    publisher_trust_store: &Path,
    request: &SecurityScanRequest,
    package: InstalledPackage,
) -> SecurityExtensionResult {
    let manifest = package.manifest.clone();
    let Some(security) = manifest.security.as_ref() else {
        return failed_audited_result(
            store_path,
            &manifest,
            "plugin does not declare security rules".into(),
        );
    };
    let rules: HashMap<&str, &SecurityRuleDefinition> = security
        .rules
        .iter()
        .map(|rule| (rule.id.as_str(), rule))
        .collect();
    let rule_summaries: Vec<SecurityRuleSummary> = security
        .rules
        .iter()
        .map(|rule| rule_summary(rule, &manifest.id, &manifest.name))
        .collect();

    match is_plugin_active(&package.install_path, store_path) {
        Ok(true) => {}
        Ok(false) => {
            return status_result(
                &manifest,
                SecuritySourceStatus::Skipped,
                Some("Not the active installed version.".into()),
            );
        }
        Err(error) => {
            return failed_audited_result(
                store_path,
                &manifest,
                format!("could not read active version: {error}"),
            );
        }
    }
    match is_plugin_enabled(&package.install_path, store_path) {
        Ok(true) => {}
        Ok(false) => {
            return status_result(&manifest, SecuritySourceStatus::Disabled, None);
        }
        Err(error) => {
            return failed_audited_result(
                store_path,
                &manifest,
                format!("could not read enabled state: {error}"),
            );
        }
    }
    let permissions = match read_permissions(&package.install_path) {
        Ok(permissions) => permissions,
        Err(error) => {
            return failed_audited_result(
                store_path,
                &manifest,
                format!("could not read saved grants: {error}"),
            );
        }
    };
    if let Err(detail) = verify_saved_grants(&manifest, &permissions) {
        return failed_audited_result(store_path, &manifest, detail);
    }
    let missing: Vec<&str> = SECURITY_CAPABILITIES
        .iter()
        .copied()
        .filter(|capability| !permissions.granted_capabilities.contains(*capability))
        .collect();
    if !missing.is_empty() {
        return status_result(
            &manifest,
            SecuritySourceStatus::NotGranted,
            Some(format!("Missing required grants: {}", missing.join(", "))),
        );
    }
    if let Err(error) =
        verify_publisher_for_execution(publisher_trust_store, &manifest, package.signature.as_ref())
    {
        return failed_audited_result(store_path, &manifest, error.to_string());
    }

    let allowed: HashSet<&str> = request.files.iter().map(String::as_str).collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut findings: Vec<SecurityFinding> = Vec::new();
    let mut truncated = false;
    let source_id = manifest.id.clone();
    let result = invoke_installed_scan(
        store_path,
        &package,
        &permissions,
        true,
        request.clone(),
        |input: &SecurityFindingInput| {
            validate_finding_input(input).map_err(|detail| PluginError::HandlerFailed {
                capability: "security.findings.report".into(),
                detail,
            })?;
            let Some(rule) = rules.get(input.rule.as_str()) else {
                return Err(PluginError::HandlerFailed {
                    capability: "security.findings.report".into(),
                    detail: format!("finding references unknown rule: {}", input.rule),
                });
            };
            if !allowed.contains(input.file.as_str()) {
                return Err(PluginError::HandlerFailed {
                    capability: "security.findings.report".into(),
                    detail: format!(
                        "finding references a file outside the allowed scan list: {}",
                        input.file
                    ),
                });
            }
            let fingerprint = finding_fingerprint(
                &input.rule,
                &input.file,
                input.line,
                input.column,
                &input.message,
            );
            if !seen.insert(fingerprint.clone()) {
                return Ok(());
            }
            if findings.len() >= MAX_SCAN_FINDINGS {
                truncated = true;
                return Ok(());
            }
            findings.push(SecurityFinding {
                rule: rule.id.clone(),
                title: rule.title.clone(),
                category: rule.category,
                severity: rule.severity,
                file: input.file.clone(),
                line: input.line,
                column: input.column,
                message: input.message.clone(),
                evidence: input.evidence.clone(),
                remediation: rule.remediation.clone(),
                source: source_id.clone(),
                fingerprint,
            });
            Ok(())
        },
    );

    match result {
        Ok(outcome) => {
            truncated |= outcome.truncated;
            record_scan_audit(store_path, &manifest, "success", None);
            SecurityExtensionResult {
                id: manifest.id.clone(),
                name: manifest.name.clone(),
                version: manifest.version.clone(),
                status: SecuritySourceStatus::Ran,
                message: if truncated {
                    Some("Results were truncated.".into())
                } else {
                    None
                },
                truncated,
                rules: rule_summaries,
                findings,
            }
        }
        Err(error) => failed_audited_result(store_path, &manifest, error.to_string()),
    }
}

fn declares_security_source(manifest: &PluginManifest) -> bool {
    manifest.security.is_some()
        || manifest
            .capabilities
            .iter()
            .any(|capability| SECURITY_CAPABILITIES.contains(&capability.id.as_str()))
}

fn verify_saved_grants(
    manifest: &PluginManifest,
    permissions: &PluginPermissions,
) -> Result<(), String> {
    let requested: BTreeSet<&str> = manifest
        .capabilities
        .iter()
        .map(|capability| capability.id.as_str())
        .collect();
    if permissions
        .granted_capabilities
        .iter()
        .any(|capability| !requested.contains(capability.as_str()))
    {
        return Err("saved plugin grants do not match its requested capabilities".into());
    }
    Ok(())
}

fn status_result(
    manifest: &PluginManifest,
    status: SecuritySourceStatus,
    message: Option<String>,
) -> SecurityExtensionResult {
    SecurityExtensionResult {
        id: manifest.id.clone(),
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        status,
        message,
        truncated: false,
        rules: Vec::new(),
        findings: Vec::new(),
    }
}

fn failed_result(manifest: &PluginManifest, message: String) -> SecurityExtensionResult {
    status_result(manifest, SecuritySourceStatus::Failed, Some(message))
}

fn failed_audited_result(
    store: &Path,
    manifest: &PluginManifest,
    message: String,
) -> SecurityExtensionResult {
    let message = bounded_message(&message);
    record_scan_audit(store, manifest, "failed", Some(message.clone()));
    failed_result(manifest, message)
}

fn record_scan_audit(
    store: &Path,
    manifest: &PluginManifest,
    outcome: &str,
    detail: Option<String>,
) {
    let _ = append_audit_event(
        store,
        &AuditEvent::new(
            "scan",
            &manifest.id,
            &manifest.version,
            &manifest.publisher,
            outcome,
            detail,
        ),
    );
}

fn bounded_message(message: &str) -> String {
    if message.len() <= MAX_FINDING_MESSAGE_BYTES {
        return message.to_string();
    }
    let mut end = MAX_FINDING_MESSAGE_BYTES - 3;
    while !message.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &message[..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        default_publisher_trust_store_path, install_package_with_grants, pack_directory,
        read_audit_log, set_plugin_enabled,
    };
    use std::fs;

    const PLUGIN_ID: &str = "dev.example.security-status-test";

    fn all_security_grants() -> BTreeSet<String> {
        SECURITY_CAPABILITIES
            .iter()
            .map(|capability| capability.to_string())
            .collect()
    }

    fn install_security_package(
        directory: &Path,
        grants: BTreeSet<String>,
    ) -> (PathBuf, PathBuf, PathBuf) {
        let source = directory.join("package-source");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("plugin.wasm"), b"not instantiated in this test").unwrap();
        let manifest = serde_json::json!({
            "manifestVersion": "1",
            "id": PLUGIN_ID,
            "name": "Security Status Test",
            "version": "1.0.0",
            "publisher": "Developaa",
            "apiVersion": "1",
            "runtime": "wasm32-wasip2",
            "entrypoint": "plugin.wasm",
            "capabilities": SECURITY_CAPABILITIES.iter().map(|id| serde_json::json!({
                "id": id,
                "version": "1"
            })).collect::<Vec<_>>(),
            "security": {
                "rules": [{
                    "id": "status-test-rule",
                    "title": "Status test rule",
                    "category": "injection",
                    "severity": "high",
                    "description": "Rule used for orchestration status tests.",
                    "remediation": "Fix the test pattern."
                }]
            },
            "files": { "plugin.wasm": "0".repeat(64) }
        });
        fs::write(
            source.join("manifest.json"),
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();
        let package = directory.join("security-status.dap");
        pack_directory(&source, &package).unwrap();
        let store = directory.join("plugins");
        let installed = install_package_with_grants(&package, &store, grants).unwrap();
        let trust_store = default_publisher_trust_store_path(&store).unwrap();
        let workspace = directory.join("workspace");
        fs::create_dir_all(&workspace).unwrap();
        let _ = installed;
        (store, trust_store, workspace)
    }

    fn scan_store(
        store: &Path,
        trust_store: &Path,
        workspace: &Path,
        files: &[&str],
    ) -> Vec<SecurityExtensionResult> {
        scan_security_extensions(
            store,
            trust_store,
            "ws-1",
            "Example",
            workspace,
            &files
                .iter()
                .map(|file| (*file).to_string())
                .collect::<Vec<_>>(),
            false,
        )
    }

    #[test]
    fn missing_grants_and_disabled_sources_are_reported_without_failing_the_scan() {
        let directory = tempfile::tempdir().unwrap();
        let (store, trust_store, workspace) = install_security_package(
            directory.path(),
            all_security_grants()
                .into_iter()
                .filter(|capability| capability != "security.file.read")
                .collect(),
        );
        let results = scan_store(&store, &trust_store, &workspace, &["src/app.ts"]);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].status, SecuritySourceStatus::NotGranted);
        assert_eq!(results[0].id, PLUGIN_ID);
        assert!(
            results[0]
                .message
                .as_deref()
                .unwrap()
                .contains("security.file.read"),
            "{:?}",
            results[0].message
        );
        assert!(results[0].rules.is_empty());
        assert!(results[0].findings.is_empty());

        let installed = list_installed(&store).unwrap().remove(0);
        set_plugin_enabled(&installed, &store, false).unwrap();
        let results = scan_store(&store, &trust_store, &workspace, &["src/app.ts"]);
        assert_eq!(results[0].status, SecuritySourceStatus::Disabled);
        assert!(results[0].message.is_none());
        assert!(
            read_audit_log(&store, 100)
                .unwrap()
                .iter()
                .all(|event| event.action != "scan"),
            "disabled and not-granted sources must not write scan audit events"
        );
    }

    #[test]
    fn mismatched_saved_grants_and_invalid_packages_are_failed_sources() {
        let directory = tempfile::tempdir().unwrap();
        let (store, trust_store, workspace) =
            install_security_package(directory.path(), all_security_grants());
        let installed = list_installed(&store).unwrap().remove(0);

        fs::write(
            installed.join("permissions.json"),
            serde_json::json!({ "grantedCapabilities": ["diagnostics.read"] }).to_string(),
        )
        .unwrap();
        let results = scan_store(&store, &trust_store, &workspace, &["src/app.ts"]);
        assert_eq!(results[0].status, SecuritySourceStatus::Failed);
        assert!(
            results[0]
                .message
                .as_deref()
                .unwrap()
                .contains("saved plugin grants do not match"),
            "{:?}",
            results[0].message
        );
        let audit = read_audit_log(&store, 100).unwrap();
        let failed = audit
            .iter()
            .filter(|event| event.action == "scan")
            .collect::<Vec<_>>();
        assert_eq!(failed.len(), 1, "{failed:?}");
        assert_eq!(failed[0].outcome, "failed");
        assert!(failed[0]
            .detail
            .as_deref()
            .unwrap()
            .contains("saved plugin grants do not match"));

        let directory = tempfile::tempdir().unwrap();
        let (store, trust_store, workspace) =
            install_security_package(directory.path(), all_security_grants());
        let installed = list_installed(&store).unwrap().remove(0);
        fs::write(installed.join("plugin.wasm"), b"tampered").unwrap();
        let results = scan_store(&store, &trust_store, &workspace, &["src/app.ts"]);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].status, SecuritySourceStatus::Failed);
        assert_eq!(results[0].id, PLUGIN_ID);
        assert!(
            results[0]
                .message
                .as_deref()
                .unwrap()
                .contains("installed package validation failed"),
            "{:?}",
            results[0].message
        );
        let audit = read_audit_log(&store, 100).unwrap();
        let failed = audit
            .iter()
            .filter(|event| event.action == "scan")
            .collect::<Vec<_>>();
        assert_eq!(failed.len(), 1, "{failed:?}");
        assert_eq!(failed[0].outcome, "failed");
        let detail = failed[0].detail.as_deref().unwrap();
        assert!(detail.contains("installed package validation failed"));
        assert!(detail.len() <= 500);
    }

    #[test]
    fn invalid_manifests_that_request_security_capabilities_are_failed_sources() {
        let directory = tempfile::tempdir().unwrap();
        let (store, trust_store, workspace) =
            install_security_package(directory.path(), all_security_grants());
        let installed = list_installed(&store).unwrap().remove(0);
        let manifest_path = installed.join("manifest.json");
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        manifest.as_object_mut().unwrap().remove("security");
        fs::write(
            &manifest_path,
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();
        let results = scan_store(&store, &trust_store, &workspace, &["src/app.ts"]);
        assert_eq!(results.len(), 1, "{results:?}");
        assert_eq!(results[0].status, SecuritySourceStatus::Failed);
        assert_eq!(results[0].id, PLUGIN_ID);
        assert!(
            results[0]
                .message
                .as_deref()
                .unwrap()
                .contains("installed package validation failed"),
            "{:?}",
            results[0].message
        );
    }

    #[test]
    fn inactive_rollback_versions_are_not_scan_sources() {
        let directory = tempfile::tempdir().unwrap();
        let (store, trust_store, workspace) =
            install_security_package(directory.path(), all_security_grants());
        let installed = list_installed(&store).unwrap().remove(0);
        let inactive = installed.parent().unwrap().join("2.0.0");
        fs::create_dir(&inactive).unwrap();
        for file in ["manifest.json", "permissions.json", "plugin.wasm"] {
            fs::copy(installed.join(file), inactive.join(file)).unwrap();
        }
        let results = scan_store(&store, &trust_store, &workspace, &["src/app.ts"]);
        assert_eq!(results.len(), 1, "{results:?}");
        assert_eq!(results[0].version, "1.0.0");
        assert!(results
            .iter()
            .all(|source| source.status != SecuritySourceStatus::Skipped));
    }
}
