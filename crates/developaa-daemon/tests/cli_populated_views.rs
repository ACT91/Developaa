//! End-to-end checks for the CLI's populated API, database, and services views.
//!
//! The headless daemon has no mutation IPC methods, so this test seeds a real
//! `Core`, serves the real authenticated IPC server on a private endpoint, and
//! runs the compiled `developaa` binary against it. It verifies human and JSON
//! output, redaction, and runtime-token non-disclosure.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use developaa_api::{
    ApiAuth, ApiCollection, ApiEnvironment, ApiEnvironmentVariable, ApiFolder, ApiHistoryEntry,
    ApiRequestSpec, SavedApiRequest,
};
use developaa_common::version::{PROTOCOL_VERSION, SERVER_VERSION};
use developaa_core::Core;
use developaa_database::{
    DatabaseConnectionProfile, DatabaseDriver, DatabaseHistoryEntry, DatabaseHistoryStatus,
};
use developaa_ipc::{IpcListener, IpcServer, IpcServerConfig};
use developaa_protocol::methods::WorkspaceRegisterParams;
use developaa_protocol::runtime::RuntimeInfo;
use developaa_protocol::types::{now, ManagedServiceInfo, ManagedServiceState, WorkspaceId};
use serde_json::Value;
use tokio::sync::watch;

const TOKEN: &str = "cli-populated-views-runtime-token";

fn run_cli(runtime_file: &std::path::Path, args: &[&str], json: bool) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_developaa"));
    command.args(args);
    command.args([
        "--runtime-file",
        runtime_file.to_str().expect("runtime path"),
    ]);
    if json {
        command.arg("--json");
    }
    command.env_remove("DEVELOPAA_RUNTIME_FILE");
    command.output().expect("run developaa CLI")
}

fn stdout(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn assert_clean_output(output: &std::process::Output, label: &str) {
    assert_eq!(
        output.status.code(),
        Some(0),
        "{label} failed: {}",
        stderr(output)
    );
    assert!(
        stderr(output).is_empty(),
        "{label} wrote unexpected stderr: {}",
        stderr(output)
    );
    let stdout = stdout(output);
    for forbidden in [
        TOKEN,
        "api-token-value",
        "api-password",
        "db-password",
        "super-secret-value",
    ] {
        assert!(
            !stdout.contains(forbidden),
            "{label} leaked {forbidden}: {stdout}"
        );
        assert!(
            !stderr(output).contains(forbidden),
            "{label} leaked {forbidden} on stderr: {}",
            stderr(output)
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn populated_api_database_and_services_views_are_redacted_and_truthful() {
    let directory = tempfile::tempdir().expect("temp dir");
    let project_dir = directory.path().join("demo-app");
    std::fs::create_dir_all(&project_dir).expect("project dir");
    let runtime_file = directory.path().join("runtime.json");
    let endpoint: PathBuf = if cfg!(windows) {
        PathBuf::from(format!(
            r"\\.\pipe\developaa-cli-populated-{}",
            uuid::Uuid::new_v4()
        ))
    } else {
        directory.path().join("developaa.sock")
    };

    let core = Arc::new(Core::open(directory.path().join("data")).expect("core"));
    let project = core
        .register_workspace(WorkspaceRegisterParams {
            workspace_id: WorkspaceId::new(),
            path: project_dir.to_string_lossy().to_string(),
            ide: None,
            language: None,
            framework: None,
        })
        .await
        .expect("register project");
    let workspace_id = project.id;

    core.save_api_workspace(
        &workspace_id,
        vec![ApiCollection {
            id: "col_users".to_string(),
            name: "Users".to_string(),
            folders: vec![ApiFolder {
                id: "folder_read".to_string(),
                name: "Read".to_string(),
                requests: vec![SavedApiRequest {
                    id: "req_list".to_string(),
                    name: "List users".to_string(),
                    request: ApiRequestSpec {
                        method: "GET".to_string(),
                        url: "https://api.example.com/users/{{USER_ID}}".to_string(),
                        headers: vec![],
                        body: None,
                        auth: ApiAuth::None,
                    },
                }],
            }],
        }],
        vec![ApiEnvironment {
            id: "env_dev".to_string(),
            name: "Development".to_string(),
            variables: vec![
                ApiEnvironmentVariable {
                    name: "USER_ID".to_string(),
                    value: Some("42".to_string()),
                    secret: false,
                },
                ApiEnvironmentVariable {
                    name: "TOKEN".to_string(),
                    value: None,
                    secret: true,
                },
            ],
        }],
    )
    .await
    .expect("save API workspace");
    core.record_api_history(
        &workspace_id,
        ApiHistoryEntry {
            id: "api_hist_ok".to_string(),
            method: "GET".to_string(),
            url: "https://dev:api-password@api.example.com/users?token=api-token-value&page=1"
                .to_string(),
            request_name: Some("List users".to_string()),
            environment_name: Some("Development".to_string()),
            status: Some(200),
            status_text: Some("OK".to_string()),
            duration_ms: Some(12),
            error: None,
            recorded_at: "2026-12-17T00:00:00Z".to_string(),
        },
    )
    .await
    .expect("record API success history");
    core.record_api_history(
        &workspace_id,
        ApiHistoryEntry {
            id: "api_hist_error".to_string(),
            method: "POST".to_string(),
            url: "https://api.example.com/users?token=api-token-value".to_string(),
            request_name: None,
            environment_name: None,
            status: None,
            status_text: None,
            duration_ms: Some(5),
            error: Some(
                "request failed for https://api.example.com/users?token=api-token-value"
                    .to_string(),
            ),
            recorded_at: "2026-12-17T00:01:00Z".to_string(),
        },
    )
    .await
    .expect("record API error history");
    core.save_database_workspace(
        &workspace_id,
        vec![DatabaseConnectionProfile {
            id: "profile_local".to_string(),
            name: "Local development".to_string(),
            driver: DatabaseDriver::PostgreSql,
            url: "postgresql://dev@localhost:5432/app".to_string(),
        }],
    )
    .await
    .expect("save database profile");
    core.record_database_history(
        &workspace_id,
        DatabaseHistoryEntry {
            id: "db_hist_ok".to_string(),
            profile_id: Some("profile_local".to_string()),
            profile_name: "Local development".to_string(),
            driver: DatabaseDriver::PostgreSql,
            query: "SELECT id, email FROM users".to_string(),
            status: DatabaseHistoryStatus::Succeeded,
            duration_ms: Some(4),
            row_count: Some(2),
            error: None,
            recorded_at: "2026-12-17T00:02:00Z".to_string(),
        },
    )
    .await
    .expect("record database success history");
    core.record_database_history(
        &workspace_id,
        DatabaseHistoryEntry {
            id: "db_hist_failed".to_string(),
            profile_id: Some("profile_local".to_string()),
            profile_name: "Local development".to_string(),
            driver: DatabaseDriver::PostgreSql,
            query: "SELECT pg_sleep(1)".to_string(),
            status: DatabaseHistoryStatus::Failed,
            duration_ms: Some(3),
            row_count: None,
            error: Some(
                "could not connect to postgresql://dev:db-password@localhost:5432/app".to_string(),
            ),
            recorded_at: "2026-12-17T00:03:00Z".to_string(),
        },
    )
    .await
    .expect("record database failure history");

    let managed_services = vec![
        ManagedServiceInfo {
            pid: 4242,
            workspace_id: workspace_id.to_string(),
            script: "dev".to_string(),
            started_at: "2026-12-17T00:04:00Z".to_string(),
            state: ManagedServiceState::Running,
        },
        ManagedServiceInfo {
            pid: 4343,
            workspace_id: workspace_id.to_string(),
            script: "worker".to_string(),
            started_at: "2026-12-17T00:05:00Z".to_string(),
            state: ManagedServiceState::Orphaned,
        },
    ];
    let listener = IpcListener::bind(&endpoint).expect("bind IPC endpoint");
    RuntimeInfo {
        endpoint: endpoint.to_string_lossy().to_string(),
        token: TOKEN.to_string(),
        pid: std::process::id(),
        protocol_version: PROTOCOL_VERSION.to_string(),
        server_version: SERVER_VERSION.to_string(),
        started_at: now(),
    }
    .write(&runtime_file)
    .expect("write runtime file");

    let server = Arc::new(IpcServer::new(
        Arc::clone(&core),
        IpcServerConfig::new(TOKEN).with_managed_services(move || managed_services.clone()),
    ));
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let server_task = tokio::spawn(async move { server.serve(listener, shutdown_rx).await });

    let api_json = run_cli(&runtime_file, &["api", "demo-app"], true);
    assert_clean_output(&api_json, "api --json");
    let api: Value = serde_json::from_str(&stdout(&api_json)).expect("parse api JSON");
    assert_eq!(api["workspaceId"], workspace_id.to_string());
    assert_eq!(api["projectName"], "demo-app");
    assert_eq!(api["collections"][0]["name"], "Users");
    assert_eq!(
        api["collections"][0]["folders"][0]["requests"][0]["method"],
        "GET"
    );
    assert_eq!(
        api["collections"][0]["folders"][0]["requests"][0]["url"],
        "https://api.example.com/users/{{USER_ID}}"
    );
    let variables = api["environments"][0]["variables"]
        .as_array()
        .expect("variables array");
    let token_variable = variables
        .iter()
        .find(|variable| variable["name"] == "TOKEN")
        .expect("secret variable");
    assert_eq!(token_variable["secret"], true);
    assert!(
        token_variable.get("value").is_none(),
        "secret variable must not serialize a value: {token_variable}"
    );
    let api_history = api["history"].as_array().expect("api history");
    assert_eq!(api_history.len(), 2);
    assert_eq!(api_history[0]["method"], "POST");
    assert_eq!(
        api_history[0]["url"],
        "https://api.example.com/users?token=[REDACTED]"
    );
    assert!(api_history[0]["error"]
        .as_str()
        .expect("redacted error")
        .contains("token=[REDACTED]"));
    assert_eq!(
        api_history[1]["url"],
        "https://[REDACTED]@api.example.com/users?token=[REDACTED]&page=1"
    );

    let api_text = run_cli(&runtime_file, &["api", "demo-app"], false);
    assert_clean_output(&api_text, "api");
    let api_text = stdout(&api_text);
    for expected in [
        "Project: demo-app",
        "Collections: 1",
        "GET https://api.example.com/users/{{USER_ID}} - List users",
        "TOKEN (secret; value in OS credential store)",
        "USER_ID=42",
        "GET https://[REDACTED]@api.example.com/users?token=[REDACTED]&page=1 in 12ms - 200 OK (List users; Development)",
        "error: request failed for https://api.example.com/users?token=[REDACTED]",
    ] {
        assert!(
            api_text.contains(expected),
            "api human output missing {expected:?}: {api_text}"
        );
    }

    let database_json = run_cli(&runtime_file, &["database", "demo-app"], true);
    assert_clean_output(&database_json, "database --json");
    let database: Value =
        serde_json::from_str(&stdout(&database_json)).expect("parse database JSON");
    assert_eq!(database["workspaceId"], workspace_id.to_string());
    assert_eq!(database["profiles"][0]["name"], "Local development");
    assert_eq!(database["profiles"][0]["driver"], "postgresql");
    assert_eq!(
        database["profiles"][0]["url"],
        "postgresql://dev@localhost:5432/app"
    );
    assert_eq!(database["history"].as_array().expect("db history").len(), 2);
    assert_eq!(database["history"][0]["status"], "failed");
    assert_eq!(
        database["history"][0]["error"],
        "could not connect to postgresql://[REDACTED]@localhost:5432/app"
    );
    assert_eq!(
        database["history"][1]["query"],
        "SELECT id, email FROM users"
    );
    assert_eq!(database["history"][1]["status"], "succeeded");

    let database_text = run_cli(&runtime_file, &["database", "demo-app"], false);
    assert_clean_output(&database_text, "database");
    let database_text = stdout(&database_text);
    for expected in [
        "Profiles: 1",
        "Local development (profile_local) - postgresql - postgresql://dev@localhost:5432/app",
        "Query history: 2",
        "[succeeded] Local development - 2026-12-17T00:02:00Z (postgresql, 4ms, 2 row(s))",
        "    SELECT id, email FROM users",
        "[failed] Local development - 2026-12-17T00:03:00Z (postgresql, 3ms)",
        "    error: could not connect to postgresql://[REDACTED]@localhost:5432/app",
    ] {
        assert!(
            database_text.contains(expected),
            "database human output missing {expected:?}: {database_text}"
        );
    }

    let services_json = run_cli(&runtime_file, &["services"], true);
    assert_clean_output(&services_json, "services --json");
    let services: Value = serde_json::from_str(&stdout(&services_json)).expect("parse services");
    assert_eq!(services.as_array().expect("services array").len(), 2);
    assert_eq!(services[0]["pid"], 4242);
    assert_eq!(services[0]["workspaceId"], workspace_id.to_string());
    assert_eq!(services[0]["script"], "dev");
    assert_eq!(services[0]["state"], "running");
    assert_eq!(services[1]["pid"], 4343);
    assert_eq!(services[1]["state"], "orphaned");

    let services_text = run_cli(&runtime_file, &["services"], false);
    assert_clean_output(&services_text, "services");
    let services_text = stdout(&services_text);
    assert!(services_text.contains("4242\trunning\t"));
    assert!(services_text.contains("4343\torphaned\t"));
    assert!(services_text.contains("\tdev\t2026-12-17T00:04:00Z"));
    assert!(services_text.contains("\tworker\t2026-12-17T00:05:00Z"));

    let missing = run_cli(&runtime_file, &["api", "does-not-exist"], true);
    assert_eq!(missing.status.code(), Some(3), "{}", stderr(&missing));
    assert!(stderr(&missing).contains("no registered project matches"));
    assert!(!stderr(&missing).contains(TOKEN));

    let _ = shutdown_tx.send(true);
    let _ = tokio::time::timeout(Duration::from_secs(5), server_task).await;
    drop(core);
}
