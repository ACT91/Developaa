//! Parent/worker supervision checks that need a real child process.
//!
//! This integration test uses a custom `main` instead of libtest because it
//! re-executes itself as a scripted worker. The worker mode is selected by the
//! same internal marker the plugin host uses, and the fake worker receives its
//! script through the serialized invocation request.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use developaa_plugins::{
    invoke_installed_isolated_with_options, is_plugin_worker_process, InstalledPackage,
    IsolatedWorkerOptions, PluginError, PluginManifest, PluginPayloads, PluginPermissions,
    MAX_CAPABILITY_PAYLOAD_BYTES,
};
use serde_json::{json, Value};

const EXIT_GRACE: Duration = Duration::from_secs(3);
const WORKER_SLEEP: Duration = Duration::from_secs(4);

fn main() {
    if is_plugin_worker_process() {
        fake_worker();
        return;
    }
    run_parent_checks();
}

fn run_parent_checks() {
    request_and_notifications_are_forwarded();
    worker_error_event_is_reported();
    malformed_and_oversized_events_fail_closed();
    events_after_final_result_fail_closed();
    abnormal_exit_fails_closed();
    timeout_kills_and_reaps_worker();
    callback_failure_kills_and_reaps_worker();
    println!("plugin worker supervision checks passed");
}

fn dummy_package() -> InstalledPackage {
    InstalledPackage {
        manifest: PluginManifest {
            manifest_version: "1".into(),
            id: "dev.example.worker-test".into(),
            name: "Worker Test".into(),
            description: None,
            version: "1.0.0".into(),
            publisher: "CI".into(),
            publisher_id: None,
            api_version: "1".into(),
            runtime: "wasm32-wasip2".into(),
            entrypoint: "plugin.wasm".into(),
            capabilities: vec![],
            files: BTreeMap::new(),
            ui: None,
            security: None,
        },
        install_path: PathBuf::from("unused-install-path"),
        signature: None,
    }
}

fn payloads(mode: &str) -> PluginPayloads {
    PluginPayloads {
        projects: json!({ "mode": mode, "manifestId": "dev.example.worker-test" }),
        diagnostics: json!(["diagnostic"]),
        git_status: json!({ "mode": mode }),
    }
}

fn invoke(mode: &str, timeout: Duration) -> (Result<String, PluginError>, Duration) {
    let package = dummy_package();
    let permissions = PluginPermissions {
        granted_capabilities: BTreeSet::new(),
    };
    let executable = std::env::current_exe().expect("current test executable");
    let options = IsolatedWorkerOptions {
        timeout,
        executable: Some(executable),
    };
    let started = Instant::now();
    let mut notifications = Vec::new();
    let result = invoke_installed_isolated_with_options(
        "unused-store",
        &package,
        &permissions,
        true,
        payloads(mode),
        &options,
        |title, message| {
            notifications.push((title.to_string(), message.to_string()));
            Ok(())
        },
    );
    let elapsed = started.elapsed();
    match mode {
        "notify-result" => {
            drop(notifications);
        }
        _ => assert!(
            notifications.is_empty(),
            "unexpected notification for {mode}"
        ),
    }
    (result, elapsed)
}

fn request_and_notifications_are_forwarded() {
    let package = dummy_package();
    let permissions = PluginPermissions {
        granted_capabilities: BTreeSet::new(),
    };
    let options = IsolatedWorkerOptions {
        timeout: Duration::from_secs(10),
        executable: Some(std::env::current_exe().expect("current test executable")),
    };
    let mut notifications = Vec::new();
    let output = invoke_installed_isolated_with_options(
        "unused-store",
        &package,
        &permissions,
        true,
        payloads("notify-result"),
        &options,
        |title, message| {
            notifications.push((title.to_string(), message.to_string()));
            Ok(())
        },
    )
    .expect("isolated invocation should succeed");
    assert_eq!(output, "request-ok");
    assert_eq!(
        notifications,
        vec![
            ("Worker title".to_string(), "Worker message".to_string()),
            ("Second title".to_string(), "Second message".to_string()),
        ]
    );
}

fn worker_error_event_is_reported() {
    let (result, _) = invoke("error-event", Duration::from_secs(10));
    let error = result.expect_err("worker error event must fail the invocation");
    assert!(
        matches!(error, PluginError::WorkerInvocationFailed(ref message) if message == "guest reported failure"),
        "unexpected error: {error:?}"
    );
}

fn malformed_and_oversized_events_fail_closed() {
    let (result, _) = invoke("malformed", Duration::from_secs(10));
    let error = result.expect_err("malformed worker event must fail");
    assert!(
        error.to_string().contains("protocol error")
            && error.to_string().contains("missing field: output"),
        "unexpected error: {error:?}"
    );

    let (result, elapsed) = invoke("oversized-result", Duration::from_secs(10));
    let error = result.expect_err("oversized worker result must fail");
    assert!(
        error
            .to_string()
            .contains("result event exceeds the 1 MB limit"),
        "unexpected error: {error:?}"
    );
    assert!(elapsed < EXIT_GRACE, "oversized output took {elapsed:?}");
}

fn events_after_final_result_fail_closed() {
    let (result, _) = invoke("after-final", Duration::from_secs(10));
    let error = result.expect_err("events after a final event must fail");
    assert!(
        error
            .to_string()
            .contains("emitted an event after its final event"),
        "unexpected error: {error:?}"
    );
}

fn abnormal_exit_fails_closed() {
    let (result, _) = invoke("nonzero-exit", Duration::from_secs(10));
    let error = result.expect_err("an empty abnormal exit must fail");
    assert!(
        error
            .to_string()
            .contains("closed its output without reporting a result"),
        "unexpected error: {error:?}"
    );
}

fn timeout_kills_and_reaps_worker() {
    let (result, elapsed) = invoke("hang", Duration::from_millis(150));
    let error = result.expect_err("a hung worker must time out");
    assert!(
        matches!(error, PluginError::WorkerTimeout { .. }),
        "unexpected error: {error:?}"
    );
    assert!(
        elapsed >= Duration::from_millis(100) && elapsed < EXIT_GRACE,
        "worker timeout should kill and reap promptly, took {elapsed:?}"
    );
}

fn callback_failure_kills_and_reaps_worker() {
    let package = dummy_package();
    let permissions = PluginPermissions {
        granted_capabilities: BTreeSet::new(),
    };
    let options = IsolatedWorkerOptions {
        timeout: Duration::from_secs(10),
        executable: Some(std::env::current_exe().expect("current test executable")),
    };
    let started = Instant::now();
    let result = invoke_installed_isolated_with_options(
        "unused-store",
        &package,
        &permissions,
        true,
        payloads("notify-then-hang"),
        &options,
        |_title, _message| {
            Err(PluginError::WorkerFailed {
                detail: "notification sink failed".into(),
            })
        },
    );
    let elapsed = started.elapsed();
    let error = result.expect_err("callback failure must abort the invocation");
    assert!(
        error.to_string().contains("notification sink failed"),
        "unexpected error: {error:?}"
    );
    assert!(
        elapsed < EXIT_GRACE,
        "callback failure should kill and reap promptly, took {elapsed:?}"
    );
}

fn fake_worker() {
    let mut input = Vec::new();
    std::io::stdin()
        .read_to_end(&mut input)
        .expect("read worker request");
    let request: Value = serde_json::from_slice(&input).expect("parse worker request");
    assert_eq!(request["protocolVersion"], "1");
    assert_eq!(request["manifest"]["id"], "dev.example.worker-test");
    assert_eq!(request["enabled"], true);
    let projects = &request["payloads"]["projects"];
    assert_eq!(projects["manifestId"], "dev.example.worker-test");
    assert_eq!(request["payloads"]["diagnostics"], json!(["diagnostic"]));
    let mode = projects["mode"].as_str().expect("fake worker mode");
    match mode {
        "notify-result" => {
            emit(json!({
                "protocolVersion": "1",
                "event": "notification",
                "title": "Worker title",
                "message": "Worker message"
            }));
            emit(json!({
                "protocolVersion": "1",
                "event": "notification",
                "title": "Second title",
                "message": "Second message"
            }));
            emit_result("request-ok");
        }
        "error-event" => emit(json!({
            "protocolVersion": "1",
            "event": "error",
            "message": "guest reported failure"
        })),
        "malformed" => write_line(r#"{"protocolVersion":"1","event":"result"}"#),
        "oversized-result" => {
            emit_result(&"x".repeat(MAX_CAPABILITY_PAYLOAD_BYTES + 1));
        }
        "after-final" => {
            emit_result("first");
            emit(json!({
                "protocolVersion": "1",
                "event": "notification",
                "title": "Late",
                "message": "Too late"
            }));
        }
        "nonzero-exit" => {
            std::process::exit(7);
        }
        "hang" => {
            std::thread::sleep(WORKER_SLEEP);
            std::process::exit(0);
        }
        "notify-then-hang" => {
            emit(json!({
                "protocolVersion": "1",
                "event": "notification",
                "title": "Callback",
                "message": "Will fail"
            }));
            std::thread::sleep(WORKER_SLEEP);
            std::process::exit(0);
        }
        other => panic!("unknown fake worker mode: {other}"),
    }
}

fn emit_result(output: &str) {
    emit(json!({
        "protocolVersion": "1",
        "event": "result",
        "output": output
    }));
}

fn emit(value: Value) {
    let line = serde_json::to_string(&value).expect("serialize fake worker event");
    write_line(&line);
}

fn write_line(line: &str) {
    let mut stdout = std::io::stdout().lock();
    stdout.write_all(line.as_bytes()).expect("write event");
    stdout.write_all(b"\n").expect("write newline");
    stdout.flush().expect("flush event");
}
