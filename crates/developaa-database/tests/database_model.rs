use developaa_database::*;

fn profile() -> DatabaseConnectionProfile {
    DatabaseConnectionProfile {
        id: "profile_1".to_string(),
        name: "Local development".to_string(),
        driver: DatabaseDriver::PostgreSql,
        url: "postgresql://dev@localhost:5432/app?sslmode=require".to_string(),
    }
}

fn result_snapshot() -> DatabaseQueryResult {
    DatabaseQueryResult {
        columns: vec!["id".to_string(), "name".to_string()],
        rows: vec![
            vec!["1".to_string(), "Ada, \"A\"".to_string()],
            vec!["2".to_string(), "line\nbreak".to_string()],
        ],
        duration_ms: 12,
        truncated: false,
    }
}

#[test]
fn validates_profiles_without_accepting_embedded_credentials() {
    validate_profile(&profile()).expect("valid profile");
    validate_profiles(&[profile()]).expect("valid profiles");

    let mut embedded = profile();
    embedded.url = "postgresql://dev:secret@localhost:5432/app".to_string();
    let error = validate_profile(&embedded).expect_err("embedded password");
    assert!(error.contains("embedded passwords"));

    let mut query_secret = profile();
    query_secret.url = "postgresql://dev@localhost:5432/app?password=secret".to_string();
    let error = validate_profile(&query_secret).expect_err("secret query parameter");
    assert!(error.contains("credential parameter"));

    let mut wrong_scheme = profile();
    wrong_scheme.url = "mysql://dev@localhost:3306/app".to_string();
    let error = validate_profile(&wrong_scheme).expect_err("wrong scheme");
    assert!(error.contains("postgres:// or postgresql://"));

    let mut fragment = profile();
    fragment.url = "postgresql://dev@localhost:5432/app#secret".to_string();
    assert!(validate_profile(&fragment)
        .expect_err("fragment")
        .contains("fragment"));

    let mut no_host = profile();
    no_host.url = "postgresql:///app".to_string();
    assert!(validate_profile(&no_host)
        .expect_err("missing host")
        .contains("host"));

    let mut socket = profile();
    socket.url = "postgresql:///app?host=/var/run/postgresql".to_string();
    validate_profile(&socket).expect("host query parameter is allowed");

    let mut spaced = profile();
    spaced.url = " postgresql://dev@localhost/app".to_string();
    assert!(validate_profile(&spaced)
        .expect_err("whitespace")
        .contains("whitespace"));

    let error = validate_profiles(&[profile(), profile()]).expect_err("duplicate id");
    assert!(error.contains("Duplicate connection profile ID"));
    let mut bad_id = profile();
    bad_id.id = "bad id".to_string();
    assert!(validate_profile(&bad_id)
        .expect_err("invalid id")
        .contains("Connection profile ID"));
}

#[test]
fn resolves_connection_urls_with_stored_passwords_at_connection_time() {
    assert_eq!(
        secret_account("workspace_1", "profile_1").expect("account"),
        "workspace_1:profile_1"
    );
    assert!(secret_account("bad id", "profile_1").is_err());

    let mut special = profile();
    special.url = "postgresql://dev@localhost:5432/app?sslmode=require".to_string();
    let resolved = resolve_connection_url(&special, Some("p@ss:word/?#")).expect("resolved url");
    assert!(resolved.starts_with("postgresql://dev:p%40ss%3Aword%2F%3F%23@localhost:5432/app"));
    assert!(!serde_json::to_string(&special)
        .expect("serialize profile")
        .contains("p@ss"));

    assert_eq!(
        resolve_connection_url(&special, None).expect("no secret"),
        special.url
    );
    assert!(resolve_connection_url(&special, Some(""))
        .expect_err("empty secret")
        .contains("Enter a password"));
    let long_secret = "x".repeat(MAX_SECRET_BYTES + 1);
    assert!(resolve_connection_url(&special, Some(&long_secret))
        .expect_err("oversized secret")
        .contains("cannot exceed"));
    let mut bad = profile();
    bad.url = "postgresql://dev:inline@localhost:5432/app".to_string();
    assert!(resolve_connection_url(&bad, Some("secret")).is_err());
}

#[test]
fn allows_only_bounded_read_only_queries() {
    validate_read_only_query("SELECT 1").expect("select");
    validate_read_only_query("  select current_user;").expect("lowercase select");
    validate_read_only_query("-- comment\nSELECT 1").expect("line comment");
    validate_read_only_query("/* block */\nWITH value AS (SELECT 1) SELECT * FROM value")
        .expect("block comment and with");
    validate_read_only_query("EXPLAIN SELECT 1").expect("explain");
    validate_read_only_query("EXPLAIN ANALYZE SELECT 1").expect("explain analyze");
    // Read-only enforcement happens in the database session; the keyword gate
    // only guards the leading statement class.
    validate_read_only_query(
        "WITH changed AS (DELETE FROM items RETURNING *) SELECT * FROM changed",
    )
    .expect("WITH is passed to the read-only transaction for enforcement");

    for rejected in [
        "DELETE FROM items",
        "UPDATE items SET x = 1",
        "INSERT INTO items VALUES (1)",
        "CREATE TABLE t (id int)",
        "  -- comment\nDROP TABLE items",
        "/* unterminated",
    ] {
        let error = validate_read_only_query(rejected).expect_err("write must be rejected");
        assert!(
            error.contains("Only SELECT, WITH, and EXPLAIN"),
            "unexpected error for {rejected}: {error}"
        );
    }
    assert!(validate_read_only_query("  ")
        .expect_err("empty")
        .contains("Enter"));
    assert!(validate_read_only_query("SELECT 1\0").is_err());
    let oversized = format!("SELECT '{}'", "a".repeat(MAX_QUERY_CHARS));
    assert!(validate_read_only_query(&oversized)
        .expect_err("oversized query")
        .contains("cannot exceed"));
}

#[test]
fn pushes_bounded_history_and_validates_status_fields() {
    let mut state = DatabaseWorkspaceState::default();
    let entry = DatabaseHistoryEntry {
        id: "hist_1".to_string(),
        profile_id: Some("profile_1".to_string()),
        profile_name: "Local development".to_string(),
        driver: DatabaseDriver::PostgreSql,
        query: "SELECT 1".to_string(),
        status: DatabaseHistoryStatus::Succeeded,
        duration_ms: Some(4),
        row_count: Some(1),
        error: None,
        recorded_at: "2026-12-17T10:00:00Z".to_string(),
    };
    validate_history_entry(&entry).expect("valid entry");
    push_history(&mut state, entry.clone()).expect("push");
    assert!(push_history(&mut state, entry.clone())
        .expect_err("duplicate id")
        .contains("Duplicate history entry ID"));

    for index in 2..=55 {
        let mut next = entry.clone();
        next.id = format!("hist_{index}");
        push_history(&mut state, next).expect("push bounded");
    }
    assert_eq!(state.history.len(), MAX_HISTORY_ENTRIES);
    assert_eq!(state.history[0].id, "hist_55");
    validate_workspace_state(&state).expect("valid state");

    let failed = DatabaseHistoryEntry {
        id: "hist_failed".to_string(),
        profile_id: None,
        profile_name: "Local development".to_string(),
        driver: DatabaseDriver::PostgreSql,
        query: "SELECT missing".to_string(),
        status: DatabaseHistoryStatus::Failed,
        duration_ms: Some(12),
        row_count: None,
        error: Some("Query failed: column does not exist".to_string()),
        recorded_at: "2026-12-17T10:01:00Z".to_string(),
    };
    push_history(&mut state, failed).expect("push failed");
    assert_eq!(state.history[0].status, DatabaseHistoryStatus::Failed);

    let cancelled = DatabaseHistoryEntry {
        id: "hist_cancelled".to_string(),
        profile_id: Some("profile_1".to_string()),
        profile_name: "Local development".to_string(),
        driver: DatabaseDriver::PostgreSql,
        query: "SELECT pg_sleep(10)".to_string(),
        status: DatabaseHistoryStatus::Cancelled,
        duration_ms: None,
        row_count: None,
        error: None,
        recorded_at: "2026-12-17T10:01:30Z".to_string(),
    };
    push_history(&mut state, cancelled.clone()).expect("push cancelled");
    assert_eq!(state.history[0].status, DatabaseHistoryStatus::Cancelled);
    assert_eq!(
        serde_json::to_value(&cancelled).expect("serialize cancelled")["status"],
        "cancelled"
    );

    let mut invalid_cancelled = cancelled.clone();
    invalid_cancelled.id = "hist_bad_cancelled".to_string();
    invalid_cancelled.error = Some("cancelled".to_string());
    assert!(validate_history_entry(&invalid_cancelled)
        .expect_err("cancelled with error")
        .contains("cannot include an error"));

    let mut invalid_cancelled_rows = cancelled;
    invalid_cancelled_rows.id = "hist_bad_cancelled_rows".to_string();
    invalid_cancelled_rows.row_count = Some(1);
    assert!(validate_history_entry(&invalid_cancelled_rows)
        .expect_err("cancelled with row count")
        .contains("cannot include a row count"));

    let mut invalid_failed = entry.clone();
    invalid_failed.id = "hist_bad".to_string();
    invalid_failed.status = DatabaseHistoryStatus::Failed;
    invalid_failed.error = None;
    assert!(validate_history_entry(&invalid_failed)
        .expect_err("failed without error")
        .contains("must include an error"));

    let mut invalid_success = entry.clone();
    invalid_success.id = "hist_bad2".to_string();
    invalid_success.error = Some("unexpected".to_string());
    assert!(validate_history_entry(&invalid_success)
        .expect_err("success with error")
        .contains("cannot include an error"));

    let mut invalid_error = entry;
    invalid_error.id = "hist_bad3".to_string();
    invalid_error.status = DatabaseHistoryStatus::Failed;
    invalid_error.error = Some("line\nbreak".to_string());
    assert!(validate_history_entry(&invalid_error).is_err());

    clear_history(&mut state);
    assert!(state.history.is_empty());
}

#[test]
fn exports_results_as_csv_and_versioned_json_without_connection_metadata() {
    let result = result_snapshot();
    validate_query_result(&result).expect("valid result");

    let csv = export_result(&result, DatabaseResultFormat::Csv, "2026-12-17T10:02:00Z")
        .expect("csv export");
    assert_eq!(
        csv,
        "id,name\r\n1,\"Ada, \"\"A\"\"\"\r\n2,\"line\nbreak\"\r\n"
    );

    let json = export_result(&result, DatabaseResultFormat::Json, "2026-12-17T10:02:00Z")
        .expect("json export");
    let value: serde_json::Value = serde_json::from_str(&json).expect("valid json");
    assert_eq!(value["format"], DATABASE_RESULT_EXPORT_FORMAT);
    assert_eq!(value["version"], DATABASE_RESULT_EXPORT_VERSION);
    assert_eq!(value["exportedAt"], "2026-12-17T10:02:00Z");
    assert_eq!(value["truncated"], false);
    assert_eq!(value["columns"][0], "id");
    assert_eq!(value["rows"][0][1], "Ada, \"A\"");
    assert!(!json.contains("postgresql://"));
    assert!(!json.contains("profile_1"));
    assert_eq!(
        parse_result_format("CSV").expect("format"),
        DatabaseResultFormat::Csv
    );
    assert!(parse_result_format("xlsx").is_err());

    let mut truncated = result.clone();
    truncated.truncated = true;
    let json = export_result(
        &truncated,
        DatabaseResultFormat::Json,
        "2026-12-17T10:02:00Z",
    )
    .expect("truncated export");
    assert!(json.contains("\"truncated\": true"));

    let mut mismatched = result.clone();
    mismatched.rows[0].pop();
    assert!(validate_query_result(&mismatched)
        .expect_err("row width mismatch")
        .contains("column count"));
    let mut nul = result.clone();
    nul.rows[0][0] = "bad\0cell".to_string();
    assert!(validate_query_result(&nul)
        .expect_err("nul cell")
        .contains("NUL"));
    let mut too_many = result;
    too_many.rows = vec![vec!["x".to_string(); 2]; MAX_RESULT_ROWS + 1];
    assert!(validate_query_result(&too_many)
        .expect_err("row cap")
        .contains("500 rows"));
    let column_count = MAX_RESULT_COLUMNS + 1;
    let too_wide = DatabaseQueryResult {
        columns: (0..column_count).map(|index| format!("c{index}")).collect(),
        rows: vec![vec!["x".to_string(); column_count]],
        duration_ms: 1,
        truncated: false,
    };
    assert!(validate_query_result(&too_wide)
        .expect_err("column cap")
        .contains("256 columns"));
    assert!(
        export_result(&result_snapshot(), DatabaseResultFormat::Csv, "")
            .expect_err("empty timestamp")
            .contains("timestamp")
    );
}

#[test]
fn redacts_secrets_and_connection_credentials_from_errors() {
    let message = "connect postgresql://dev:inline@localhost:5432/app?password=inline&sslmode=require failed for secret-value\nline two";
    let redacted = redact_database_error(message, &["secret-value".to_string()]);
    assert!(!redacted.contains("inline"));
    assert!(!redacted.contains("secret-value"));
    assert!(redacted.contains("postgresql://[REDACTED]@localhost:5432/app"));
    assert!(redacted.contains("password=[REDACTED]"));
    assert!(redacted.contains("sslmode=require"));
    assert!(!redacted.contains('\n'));
    assert!(redacted.chars().count() <= MAX_HISTORY_ERROR_CHARS);

    let long = "x".repeat(MAX_HISTORY_ERROR_CHARS + 50);
    assert_eq!(
        redact_database_error(&long, &[]).chars().count(),
        MAX_HISTORY_ERROR_CHARS
    );
    let url = redact_connection_url(
        "postgres://dev:pass@db.example:5432/app?token=abc&application_name=developaa",
        &[],
    );
    assert_eq!(
        url,
        "postgres://[REDACTED]@db.example:5432/app?token=[REDACTED]&application_name=developaa"
    );
}

#[test]
fn bounds_oversized_display_cells() {
    let text = "a".repeat(MAX_CELL_CHARS + 10);
    let bounded = bound_cell(text);
    assert!(bounded.ends_with(TRUNCATED_CELL_SUFFIX));
    assert_eq!(
        bounded.chars().count(),
        MAX_CELL_CHARS + TRUNCATED_CELL_SUFFIX.chars().count()
    );
    assert_eq!(bound_cell("short".to_string()), "short");
}
