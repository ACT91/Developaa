use developaa_database::*;

fn profile() -> DatabaseConnectionProfile {
    DatabaseConnectionProfile {
        id: "profile_1".to_string(),
        name: "Local development".to_string(),
        driver: DatabaseDriver::PostgreSql,
        url: "postgresql://dev@localhost:5432/app?sslmode=require".to_string(),
    }
}

fn mysql_profile() -> DatabaseConnectionProfile {
    DatabaseConnectionProfile {
        id: "profile_mysql".to_string(),
        name: "MySQL development".to_string(),
        driver: DatabaseDriver::MySql,
        url: "mysql://dev@localhost:3306/app?sslmode=required&charset=utf8mb4".to_string(),
    }
}

fn sqlite_profile(url: &str) -> DatabaseConnectionProfile {
    DatabaseConnectionProfile {
        id: "profile_sqlite".to_string(),
        name: "SQLite development".to_string(),
        driver: DatabaseDriver::Sqlite,
        url: url.to_string(),
    }
}

fn sample_sqlite_url(query: &str) -> String {
    let base = if cfg!(windows) {
        "sqlite:///C:/data/app.db"
    } else {
        "sqlite:///home/me/app.db"
    };
    if query.is_empty() {
        base.to_string()
    } else {
        format!("{base}?{query}")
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
fn validates_mysql_profiles_and_query_options() {
    validate_profile(&mysql_profile()).expect("valid mysql profile");
    validate_profiles(&[profile(), mysql_profile()]).expect("valid mixed profiles");

    let mut alias = mysql_profile();
    alias.url = "mysql://dev@localhost:3306/app?ssl-mode=verify_ca&timezone=Europe/Berlin&statement-cache-capacity=1000&tls-sni-servername=db.example.com".to_string();
    validate_profile(&alias).expect("valid alias and supported options");

    let mut zero_capacity = mysql_profile();
    zero_capacity.url =
        "mysql://dev@localhost:3306/app?statement-cache-capacity=0&encoding=utf8".to_string();
    assert!(validate_profile(&zero_capacity)
        .expect_err("unknown encoding parameter")
        .contains("Unsupported MySQL connection parameter"));

    let mut duplicated = mysql_profile();
    duplicated.url =
        "mysql://dev@localhost:3306/app?sslmode=required&ssl-mode=required".to_string();
    assert!(validate_profile(&duplicated)
        .expect_err("duplicate canonical parameter")
        .contains("may only appear once"));

    for url in [
        "mysql://dev@localhost:3306/app?sslmode=require",
        "mysql://dev@localhost:3306/app?sslmode=verify_identity_extra",
        "mysql://dev@localhost:3306/app?charset=utf8mb4%3BDROP",
        "mysql://dev@localhost:3306/app?collation=utf8mb4-bin",
        "mysql://dev@localhost:3306/app?timezone=UTC%27",
        "mysql://dev@localhost:3306/app?statement-cache-capacity=1001",
        "mysql://dev@localhost:3306/app?statement-cache-capacity=many",
        "mysql://dev@localhost:3306/app?tls-sni-servername=bad_host",
        "mysql://dev@localhost:3306/app?socket=%2Ftmp%2Fmysql.sock",
        "mysql://dev@localhost:3306/app?sslca=%2Fetc%2Fca.pem",
        "mysql://dev@localhost:3306/app?ssl-ca=%2Fetc%2Fca.pem",
        "mysql://dev@localhost:3306/app?sslcert=cert.pem",
        "mysql://dev@localhost:3306/app?ssl-cert=cert.pem",
        "mysql://dev@localhost:3306/app?sslkey=key.pem",
        "mysql://dev@localhost:3306/app?ssl-key=key.pem",
        "mysql://dev@localhost:3306/app?unknown=value",
        "mysql://dev@localhost:3306/app?password=secret",
        "mysql://dev@localhost:3306/app#fragment",
    ] {
        let mut invalid = mysql_profile();
        invalid.url = url.to_string();
        assert!(
            validate_profile(&invalid).is_err(),
            "expected rejection for {url}"
        );
    }

    let mut no_host = mysql_profile();
    no_host.url = "mysql:///app".to_string();
    assert!(validate_profile(&no_host)
        .expect_err("missing host")
        .contains("host"));

    let mut wrong_scheme = mysql_profile();
    wrong_scheme.url = "postgresql://dev@localhost:5432/app".to_string();
    assert!(validate_profile(&wrong_scheme)
        .expect_err("wrong scheme")
        .contains("mysql://"));

    let mut embedded = mysql_profile();
    embedded.url = "mysql://dev:secret@localhost:3306/app".to_string();
    assert!(validate_profile(&embedded)
        .expect_err("embedded password")
        .contains("embedded passwords"));
}

#[test]
fn validates_sqlite_profiles_and_rejects_unsafe_locations() {
    validate_profile(&sqlite_profile(&sample_sqlite_url(
        "mode=ro&immutable=true&cache=shared",
    )))
    .expect("valid sqlite profile");
    validate_profile(&sqlite_profile(&sample_sqlite_url(
        "immutable=0&cache=private",
    )))
    .expect("valid false options");
    validate_profiles(&[
        profile(),
        mysql_profile(),
        sqlite_profile(&sample_sqlite_url("")),
    ])
    .expect("valid mixed drivers");

    for url in [
        "sqlite::memory:",
        "sqlite:relative.db",
        "sqlite://relative.db/app.db",
        "sqlite://user@localhost/app.db",
        "sqlite://dev:secret@localhost/app.db",
        "sqlite://localhost:1234/app.db",
        "sqlite:///C:/data/app.db#fragment",
        "sqlite:file:/tmp/app.db",
        "sqlite:///home/me/app%2fdb",
        "sqlite:///home/me/app%5cdb",
        "sqlite:///home/me/app%3fdb",
        "sqlite:///home/me/app%23db",
        "sqlite:///home/me/app%00db",
        "sqlite:///home/me/app%zz.db",
        "sqlite:///home/me/app.db?mode=rw",
        "sqlite:///home/me/app.db?mode=ro&mode=ro",
        "sqlite:///home/me/app.db?immutable=maybe",
        "sqlite:///home/me/app.db?cache=global",
        "sqlite:///home/me/app.db?vfs=unix-dotfile",
        "sqlite:///home/me/app.db?unknown=value",
        "sqlite:///home/me/app.db?password=secret",
        "postgresql://dev@localhost:5432/app",
    ] {
        assert!(
            resolve_sqlite_location(url).is_err(),
            "expected SQLite rejection for {url}"
        );
    }
    assert!(resolve_sqlite_location("sqlite:///home/me/app.db?mode=RO").is_err()); // only valid when the path is absolute on this platform
    assert!(validate_profile(&sqlite_profile("sqlite::memory:"))
        .expect_err("in-memory database")
        .contains("in-memory"));

    let mut sqlite_with_secret = sqlite_profile(&sample_sqlite_url(""));
    sqlite_with_secret.url = sample_sqlite_url("");
    let error = resolve_connection_url(&sqlite_with_secret, Some("secret"))
        .expect_err("sqlite profile cannot use a stored password");
    assert!(error.contains("do not use stored passwords"));
    assert_eq!(
        resolve_connection_url(&sqlite_with_secret, None).expect("sqlite resolves without secret"),
        sqlite_with_secret.url
    );
}

#[cfg(not(windows))]
#[test]
fn resolves_unix_sqlite_paths_and_read_only_options() {
    let location =
        resolve_sqlite_location("sqlite:///home/me/app.db?mode=ro&immutable=true&cache=shared")
            .expect("valid unix sqlite URL");
    assert_eq!(location.path, std::path::PathBuf::from("/home/me/app.db"));
    assert!(location.immutable);
    assert!(location.shared_cache);

    let location = resolve_sqlite_location("sqlite:///home/me/app%20db.sqlite?mode=RO")
        .expect("percent-decoded and case-insensitive mode");
    assert_eq!(
        location.path,
        std::path::PathBuf::from("/home/me/app db.sqlite")
    );
    assert!(!location.immutable);
    assert!(!location.shared_cache);

    assert!(resolve_sqlite_location("sqlite:///:memory:").is_err());
}

#[cfg(windows)]
#[test]
fn resolves_windows_sqlite_paths_and_normalizes_drive_paths() {
    let location =
        resolve_sqlite_location("sqlite:///C:/data/app.db?mode=ro&immutable=true&cache=shared")
            .expect("valid windows sqlite URL");
    assert_eq!(
        location.path.to_string_lossy().replace('\\', "/"),
        "C:/data/app.db"
    );
    assert!(location.path.is_absolute());
    assert!(location.immutable);
    assert!(location.shared_cache);

    let location = resolve_sqlite_location("sqlite:///D:/My%20Data/app.sqlite")
        .expect("percent-decoded windows path");
    assert_eq!(
        location.path.to_string_lossy().replace('\\', "/"),
        "D:/My Data/app.sqlite"
    );
    assert!(!location.immutable);
    assert!(!location.shared_cache);

    assert!(resolve_sqlite_location("sqlite:///tmp/app.db").is_err());
    assert!(resolve_sqlite_location("sqlite:///:memory:").is_err());
}

#[test]
fn validates_single_statements_with_driver_dialects() {
    for driver in [
        DatabaseDriver::PostgreSql,
        DatabaseDriver::MySql,
        DatabaseDriver::Sqlite,
    ] {
        validate_single_statement("SELECT 1", driver).expect("plain select");
        validate_single_statement("SELECT 1;", driver).expect("trailing semicolon");
        validate_single_statement("SELECT 1; -- trailing comment", driver)
            .expect("trailing comment");
        validate_single_statement("/* leading */ SELECT 'a;b'", driver)
            .expect("semicolon in string literal");
        assert!(validate_single_statement("SELECT 1; SELECT 2", driver)
            .expect_err("multiple statements")
            .contains("one SQL statement"));
        assert!(validate_single_statement("SELECT 1; DELETE FROM items", driver).is_err());
        assert!(validate_single_statement("; SELECT 1", driver).is_err());
        assert!(validate_single_statement("", driver).is_err());
        assert!(validate_single_statement("   -- just a comment", driver).is_err());
        assert!(validate_single_statement("/* only comment */", driver).is_err());
        assert!(validate_single_statement("SELECT 'unterminated", driver).is_err());
        assert!(validate_single_statement("SELECT /* unterminated", driver).is_err());
    }

    validate_single_statement("SELECT $tag$a;b$tag$", DatabaseDriver::PostgreSql)
        .expect("dollar-quoted semicolon");
    validate_single_statement("SELECT $$a;b$$", DatabaseDriver::PostgreSql)
        .expect("anonymous dollar quote");
    validate_single_statement("SELECT E'it\\'s; fine'", DatabaseDriver::PostgreSql)
        .expect("postgres escape string");
    validate_single_statement(
        "SELECT /* outer /* inner */ tail */ 1",
        DatabaseDriver::PostgreSql,
    )
    .expect("nested postgres comments");
    assert!(
        validate_single_statement("SELECT E'it\\'; DELETE FROM t", DatabaseDriver::PostgreSql)
            .is_err()
    );
    assert!(
        validate_single_statement("SELECT $$unterminated", DatabaseDriver::PostgreSql).is_err()
    );
    assert!(
        validate_single_statement("SELECT 1--x; DELETE FROM t", DatabaseDriver::PostgreSql).is_ok()
    );

    validate_single_statement("SELECT 'a\\';b'", DatabaseDriver::MySql)
        .expect("mysql backslash escape keeps the semicolon in the string");
    validate_single_statement("SELECT \"a;b\"", DatabaseDriver::MySql)
        .expect("mysql double-quoted string");
    validate_single_statement("SELECT `a;b`", DatabaseDriver::MySql)
        .expect("mysql backtick identifier");
    validate_single_statement("SELECT 1 # ; DELETE FROM t\n", DatabaseDriver::MySql)
        .expect("mysql hash comment");
    validate_single_statement("SELECT 1--2", DatabaseDriver::MySql)
        .expect("mysql double dash without whitespace is not a comment");
    assert!(
        validate_single_statement("SELECT 1--x; DELETE FROM t", DatabaseDriver::MySql).is_err()
    );
    assert!(validate_single_statement(
        "SELECT 1 # comment\n; DELETE FROM t",
        DatabaseDriver::MySql
    )
    .is_err());
    assert!(
        validate_single_statement("SELECT /*! 1 */", DatabaseDriver::MySql)
            .expect_err("mysql executable comment")
            .contains("executable comments")
    );
    assert!(validate_single_statement(
        "SELECT * FROM items INTO OUTFILE '/tmp/out'",
        DatabaseDriver::MySql
    )
    .expect_err("outfile write")
    .contains("INTO OUTFILE"));
    assert!(validate_single_statement(
        "SELECT * FROM items INTO /* gap */ DUMPFILE '/tmp/out'",
        DatabaseDriver::MySql
    )
    .expect_err("dumpfile write")
    .contains("INTO DUMPFILE"));
    validate_single_statement("SELECT 'INTO OUTFILE' AS label", DatabaseDriver::MySql)
        .expect("string literal mentioning outfile is not a write");

    validate_single_statement("SELECT \"a;b\"", DatabaseDriver::Sqlite)
        .expect("sqlite double-quoted identifier");
    validate_single_statement("SELECT `a;b`", DatabaseDriver::Sqlite)
        .expect("sqlite backtick identifier");
    validate_single_statement("SELECT [a;b]", DatabaseDriver::Sqlite)
        .expect("sqlite bracket identifier");
    validate_single_statement("SELECT 'a'';b'", DatabaseDriver::Sqlite)
        .expect("sqlite doubled quote");
    validate_single_statement("SELECT 1 -- ; DELETE FROM t", DatabaseDriver::Sqlite)
        .expect("sqlite line comment consumes the semicolon");
    assert!(validate_single_statement("SELECT [unterminated", DatabaseDriver::Sqlite).is_err());
}

#[test]
fn redacts_mysql_and_sqlite_connection_urls_from_errors() {
    let message = "connect mysql://dev:inline@localhost:3306/app?password=inline&sslmode=required failed for secret-value";
    let redacted = redact_database_error(message, &["secret-value".to_string()]);
    assert!(!redacted.contains("inline"));
    assert!(!redacted.contains("secret-value"));
    assert!(redacted.contains("mysql://[REDACTED]@localhost:3306/app"));
    assert!(redacted.contains("password=[REDACTED]"));
    assert!(redacted.contains("sslmode=required"));

    assert_eq!(
        redact_connection_url("sqlite:///C:/data/app.db?password=inline&mode=ro", &[]),
        "sqlite:///C:/data/app.db?password=[REDACTED]&mode=ro"
    );
    assert_eq!(
        redact_connection_url(
            "mysql://dev:inline@localhost:3306/app?ssl-mode=required",
            &[]
        ),
        "mysql://[REDACTED]@localhost:3306/app?ssl-mode=required"
    );
}

#[test]
fn serializes_driver_metadata_honestly() {
    assert_eq!(DatabaseDriver::PostgreSql.as_str(), "postgresql");
    assert_eq!(DatabaseDriver::MySql.as_str(), "mysql");
    assert_eq!(DatabaseDriver::Sqlite.as_str(), "sqlite");
    assert_eq!(DatabaseDriver::MySql.display_name(), "MySQL");
    assert!(DatabaseDriver::PostgreSql.supports_password());
    assert!(DatabaseDriver::MySql.supports_password());
    assert!(!DatabaseDriver::Sqlite.supports_password());
    assert_eq!(
        serde_json::to_value(sqlite_profile("sqlite:///home/me/app.db")).expect("serialize")
            ["driver"],
        "sqlite"
    );
    assert_eq!(
        serde_json::to_value(mysql_profile()).expect("serialize")["driver"],
        "mysql"
    );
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
