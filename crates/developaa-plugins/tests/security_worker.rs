//! Real isolated-worker checks for security extensions.
//!
//! This integration test uses a custom `main` instead of libtest because the
//! worker is the same executable re-executed by the plugin host. Parent checks
//! build small WAT components, install them as packages, and run a real scan
//! worker through `scan_security_extensions`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use developaa_plugins::{
    default_publisher_trust_store_path, install_package_with_grants, is_plugin_worker_process,
    pack_directory, run_plugin_worker, scan_security_extensions, SECURITY_CAPABILITIES,
};
use developaa_security::{SecurityExtensionResult, SecuritySourceStatus};
use serde_json::json;

fn main() {
    if is_plugin_worker_process() {
        std::process::exit(i32::from(run_plugin_worker()));
    }
    run_parent_checks();
    println!("plugin security worker checks passed");
}

fn run_parent_checks() {
    reports_valid_findings_and_truncation();
    rejects_unknown_rules_and_files_outside_the_scan_list();
}

fn escape_wat(value: &str) -> String {
    let mut escaped = String::new();
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            character if character.is_ascii() && !character.is_control() => escaped.push(character),
            character => {
                let mut buffer = [0_u8; 4];
                for byte in character.encode_utf8(&mut buffer).as_bytes() {
                    escaped.push_str(&format!("\\{byte:02x}"));
                }
            }
        }
    }
    escaped
}

/// Build a component that calls the four security capabilities in scan order
/// and traps if any host call returns an error.
fn scan_component(report_payload: &str) -> Vec<u8> {
    let capability_context = "security.scan.context";
    let capability_files = "security.files.list";
    let capability_read = "security.file.read";
    let capability_report = "security.findings.report";
    let read_payload = r#"{"path":"src/app.ts"}"#;
    let source = format!(
        r#"(component
            (type $host-type (instance
                (export "call" (func (param "capability" string) (param "payload-json" string)
                    (result (result string (error string)))))))
            (import "developaa:plugin/host@1.0.0" (instance $host (type $host-type)))
            (alias export $host "call" (func $host-call))
            (core module $main
                (import "developaa:plugin/host@1.0.0" "call"
                    (func $call (param i32 i32 i32 i32 i32)))
                (memory (export "memory") 1)
                (global $bump (mut i32) (i32.const 4096))
                (func (export "cabi_realloc") (param i32 i32 i32 i32) (result i32)
                    (local $result i32)
                    global.get $bump
                    local.tee $result
                    local.get 3
                    i32.add
                    global.set $bump
                    local.get $result)
                (data (i32.const 32) "{capability_context}")
                (data (i32.const 64) "{{}}")
                (data (i32.const 80) "{capability_files}")
                (data (i32.const 112) "{{}}")
                (data (i32.const 128) "{capability_read}")
                (data (i32.const 160) "{read_payload}")
                (data (i32.const 224) "{capability_report}")
                (data (i32.const 256) "{report_payload}")
                (data (i32.const 1100) "ok")
                (func $invoke (param $capability i32) (param $capability_len i32)
                    (param $payload i32) (param $payload_len i32)
                    local.get $capability
                    local.get $capability_len
                    local.get $payload
                    local.get $payload_len
                    i32.const 1024
                    call $call
                    i32.const 1024
                    i32.load8_u
                    if
                        unreachable
                    end)
                (func (export "run") (result i32)
                    i32.const 32
                    i32.const {context_len}
                    i32.const 64
                    i32.const 2
                    call $invoke
                    i32.const 80
                    i32.const {files_len}
                    i32.const 112
                    i32.const 2
                    call $invoke
                    i32.const 128
                    i32.const {read_len}
                    i32.const 160
                    i32.const {read_payload_len}
                    call $invoke
                    i32.const 224
                    i32.const {report_len}
                    i32.const 256
                    i32.const {report_payload_len}
                    call $invoke
                    i32.const 0
                    i32.const 1100
                    i32.store
                    i32.const 4
                    i32.const 2
                    i32.store
                    i32.const 0))
            (core module $shim
                (type $call-type (func (param i32 i32 i32 i32 i32)))
                (table (export "$imports") 1 1 funcref)
                (func (export "call") (type $call-type)
                    local.get 0
                    local.get 1
                    local.get 2
                    local.get 3
                    local.get 4
                    i32.const 0
                    call_indirect (type $call-type)))
            (core instance $shim-instance (instantiate $shim))
            (alias core export $shim-instance "call" (core func $shim-call))
            (core instance $host-instance (export "call" (func $shim-call)))
            (core instance $main-instance (instantiate $main
                (with "developaa:plugin/host@1.0.0" (instance $host-instance))))
            (alias core export $main-instance "memory" (core memory $memory))
            (alias core export $main-instance "cabi_realloc" (core func $realloc))
            (alias core export $main-instance "run" (core func $run))
            (core func $lowered-call (canon lower (func $host-call)
                (memory $memory) (realloc $realloc) string-encoding=utf8))
            (core instance $actual (export "0" (func $lowered-call)))
            (core module $fixup
                (type $call-type (func (param i32 i32 i32 i32 i32)))
                (import "actual" "0" (func $actual (type $call-type)))
                (import "shim" "$imports" (table 1 1 funcref))
                (elem (i32.const 0) $actual))
            (core instance $fixup-instance (instantiate $fixup
                (with "actual" (instance $actual))
                (with "shim" (instance $shim-instance))))
            (func (export "run") (result string)
                (canon lift (core func $run) (memory $memory) string-encoding=utf8)))"#,
        read_payload = escape_wat(read_payload),
        report_payload = escape_wat(report_payload),
        context_len = capability_context.len(),
        files_len = capability_files.len(),
        read_len = capability_read.len(),
        report_len = capability_report.len(),
        read_payload_len = read_payload.len(),
        report_payload_len = report_payload.len(),
    );
    wat::parse_str(source).expect("parse scan component")
}

fn setup_scenario(report_payload: &str) -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("source");
    fs::create_dir_all(&source).unwrap();
    let wasm = scan_component(report_payload);
    fs::write(source.join("plugin.wasm"), wasm).unwrap();
    let manifest = json!({
        "manifestVersion": "1",
        "id": "dev.example.security-worker-test",
        "name": "Security Worker Test",
        "version": "1.0.0",
        "publisher": "Developaa",
        "apiVersion": "1",
        "runtime": "wasm32-wasip2",
        "entrypoint": "plugin.wasm",
        "capabilities": SECURITY_CAPABILITIES.iter().map(|id| json!({
            "id": id,
            "version": "1",
            "reason": "Security scan test."
        })).collect::<Vec<_>>(),
        "security": {
            "rules": [{
                "id": "test-rule",
                "title": "Test rule",
                "category": "injection",
                "severity": "high",
                "description": "Detects a test pattern.",
                "remediation": "Use a safe alternative."
            }]
        },
        "files": { "plugin.wasm": "0".repeat(64) }
    });
    fs::write(
        source.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
    let package = directory.path().join("security-test.dap");
    pack_directory(&source, &package).unwrap();
    let store = directory.path().join("plugins");
    let grants: BTreeSet<String> = SECURITY_CAPABILITIES
        .iter()
        .map(|capability| capability.to_string())
        .collect();
    let installed = install_package_with_grants(&package, &store, grants).unwrap();
    assert!(installed.exists());
    let trust_store = default_publisher_trust_store_path(&store).unwrap();
    let workspace = directory.path().join("workspace");
    fs::create_dir_all(workspace.join("src")).unwrap();
    fs::write(workspace.join("src/app.ts"), "const node = el.innerHTML;\n").unwrap();
    (directory, store, trust_store, workspace)
}

fn scan(store: &Path, trust_store: &Path, workspace: &Path) -> Vec<SecurityExtensionResult> {
    scan_security_extensions(
        store,
        trust_store,
        "ws-1",
        "Example",
        workspace,
        &["src/app.ts".to_string()],
        false,
    )
}

fn reports_valid_findings_and_truncation() {
    let finding = json!({
        "rule": "test-rule",
        "file": "src/app.ts",
        "line": 1,
        "column": 18,
        "message": "Unsafe test pattern",
        "evidence": "el.innerHTML = value"
    });
    let payload = json!({ "findings": [finding], "truncated": true }).to_string();
    let (_directory, store, trust_store, workspace) = setup_scenario(&payload);
    let results = scan(&store, &trust_store, &workspace);
    assert_eq!(results.len(), 1, "{results:?}");
    let result = &results[0];
    assert_eq!(result.status, SecuritySourceStatus::Ran, "{result:?}");
    assert_eq!(result.id, "dev.example.security-worker-test");
    assert_eq!(result.version, "1.0.0");
    assert!(result.truncated);
    assert_eq!(result.message.as_deref(), Some("Results were truncated."));
    assert_eq!(result.rules.len(), 1);
    assert_eq!(result.rules[0].id, "test-rule");
    assert_eq!(result.findings.len(), 1);
    let reported = &result.findings[0];
    assert_eq!(reported.rule, "test-rule");
    assert_eq!(reported.file, "src/app.ts");
    assert_eq!(reported.line, 1);
    assert_eq!(reported.column, 18);
    assert_eq!(reported.message, "Unsafe test pattern");
    assert_eq!(reported.evidence.as_deref(), Some("el.innerHTML = value"));
    assert_eq!(reported.source, "dev.example.security-worker-test");
    assert_eq!(reported.remediation, "Use a safe alternative.");
    assert_eq!(reported.fingerprint.len(), 64);
    assert_eq!(
        reported.severity,
        developaa_security::SecuritySeverity::High
    );
}

fn rejects_unknown_rules_and_files_outside_the_scan_list() {
    for (label, finding) in [
        (
            "unknown rule",
            json!({
                "rule": "other-rule",
                "file": "src/app.ts",
                "line": 1,
                "message": "Rule not declared by this extension"
            }),
        ),
        (
            "file outside scan list",
            json!({
                "rule": "test-rule",
                "file": "src/other.ts",
                "line": 1,
                "message": "File not in the allowed scan list"
            }),
        ),
    ] {
        let payload = json!({ "findings": [finding], "truncated": false }).to_string();
        let (_directory, store, trust_store, workspace) = setup_scenario(&payload);
        let results = scan(&store, &trust_store, &workspace);
        assert_eq!(results.len(), 1, "{label}: {results:?}");
        let result = &results[0];
        assert_eq!(
            result.status,
            SecuritySourceStatus::Failed,
            "{label}: {result:?}"
        );
        assert!(
            result.findings.is_empty(),
            "{label}: rejected findings must not be returned"
        );
        let message = result.message.as_deref().unwrap_or_default();
        assert!(
            !message.trim().is_empty(),
            "{label}: failure should carry a bounded detail"
        );
    }
}
