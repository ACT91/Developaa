use std::collections::BTreeMap;

use developaa_api::*;

fn request_spec() -> ApiRequestSpec {
    ApiRequestSpec {
        method: "GET".to_string(),
        url: "https://api.example.com/users/{{USER_ID}}?token={{TOKEN}}".to_string(),
        headers: vec![ApiHeader {
            name: "Accept".to_string(),
            value: "application/json".to_string(),
        }],
        body: None,
        auth: ApiAuth::Bearer {
            variable: "TOKEN".to_string(),
        },
    }
}

fn collection() -> ApiCollection {
    ApiCollection {
        id: "col_1".to_string(),
        name: "Users".to_string(),
        folders: vec![ApiFolder {
            id: "folder_1".to_string(),
            name: "Read".to_string(),
            requests: vec![SavedApiRequest {
                id: "req_1".to_string(),
                name: "List users".to_string(),
                request: request_spec(),
            }],
        }],
    }
}

fn environment() -> ApiEnvironment {
    ApiEnvironment {
        id: "env_1".to_string(),
        name: "Development".to_string(),
        variables: vec![
            ApiEnvironmentVariable {
                name: "BASE_URL".to_string(),
                value: Some("https://api.example.com".to_string()),
                secret: false,
            },
            ApiEnvironmentVariable {
                name: "TOKEN".to_string(),
                value: None,
                secret: true,
            },
            ApiEnvironmentVariable {
                name: "USER_ID".to_string(),
                value: Some("42".to_string()),
                secret: false,
            },
        ],
    }
}

#[test]
fn validates_and_resolves_request_templates_and_auth() {
    let spec = ApiRequestSpec {
        method: "GET".to_string(),
        url: "{{BASE_URL}}/users/{{USER_ID}}".to_string(),
        headers: vec![ApiHeader {
            name: "Accept".to_string(),
            value: "application/json".to_string(),
        }],
        body: Some("{\"id\":{{USER_ID}}}".to_string()),
        auth: ApiAuth::Bearer {
            variable: "TOKEN".to_string(),
        },
    };
    validate_request_spec(&spec).expect("valid request");
    let names = referenced_variables(&spec).expect("referenced variables");
    assert_eq!(
        names,
        ["BASE_URL", "TOKEN", "USER_ID"]
            .into_iter()
            .map(String::from)
            .collect()
    );

    let variables = BTreeMap::from([
        (
            "BASE_URL".to_string(),
            "https://api.example.com".to_string(),
        ),
        ("USER_ID".to_string(), "42".to_string()),
        ("TOKEN".to_string(), "secret-token".to_string()),
    ]);
    let resolved = resolve_request(&spec, &variables).expect("resolved request");
    assert_eq!(resolved.url, "https://api.example.com/users/42");
    assert_eq!(resolved.body.as_deref(), Some("{\"id\":42}"));
    assert_eq!(resolved.headers.len(), 2);
    assert_eq!(resolved.headers[1].name, "Authorization");
    assert_eq!(resolved.headers[1].value, "Bearer secret-token");
}

#[test]
fn resolves_basic_and_api_key_auth_helpers() {
    let variables = BTreeMap::from([
        ("PASSWORD".to_string(), "s3cret".to_string()),
        ("API_KEY".to_string(), "key-value".to_string()),
    ]);
    let basic = ApiRequestSpec {
        method: "POST".to_string(),
        url: "http://127.0.0.1:8080/login".to_string(),
        headers: vec![],
        body: Some(String::new()),
        auth: ApiAuth::Basic {
            username: "dev".to_string(),
            password_variable: "PASSWORD".to_string(),
        },
    };
    let resolved = resolve_request(&basic, &variables).expect("basic auth");
    // base64("dev:s3cret")
    assert_eq!(resolved.headers[0].value, "Basic ZGV2OnMzY3JldA==");

    let api_key = ApiRequestSpec {
        method: "GET".to_string(),
        url: "https://api.example.com".to_string(),
        headers: vec![],
        body: None,
        auth: ApiAuth::ApiKey {
            header: "X-Api-Key".to_string(),
            variable: "API_KEY".to_string(),
        },
    };
    let resolved = resolve_request(&api_key, &variables).expect("api key auth");
    assert_eq!(resolved.headers[0].name, "X-Api-Key");
    assert_eq!(resolved.headers[0].value, "key-value");
}

#[test]
fn rejects_missing_variables_sensitive_raw_headers_and_bad_templates() {
    let missing = resolve_request(&request_spec(), &BTreeMap::new()).expect_err("missing vars");
    assert!(missing.contains("Missing environment variable"));

    let raw_header = ApiRequestSpec {
        method: "GET".to_string(),
        url: "https://api.example.com".to_string(),
        headers: vec![ApiHeader {
            name: "Authorization".to_string(),
            value: "Bearer hard-coded".to_string(),
        }],
        body: None,
        auth: ApiAuth::None,
    };
    let error = validate_request_spec(&raw_header).expect_err("raw auth header");
    assert!(error.contains("cannot store a raw Authorization header"));

    let templated_header = ApiRequestSpec {
        headers: vec![ApiHeader {
            name: "Authorization".to_string(),
            value: "Bearer {{TOKEN}}".to_string(),
        }],
        ..raw_header
    };
    validate_request_spec(&templated_header).expect("templated auth header allowed");

    let invalid_scheme = ApiRequestSpec {
        method: "GET".to_string(),
        url: "{{BASE_URL}}/path".to_string(),
        headers: vec![],
        body: None,
        auth: ApiAuth::None,
    };
    let variables = BTreeMap::from([("BASE_URL".to_string(), "file:///etc/passwd".to_string())]);
    let error = resolve_request(&invalid_scheme, &variables).expect_err("scheme rejected");
    assert!(error.contains("Only HTTP and HTTPS"));

    let userinfo = ApiRequestSpec {
        url: "https://developer:secret@api.example.com".to_string(),
        ..invalid_scheme
    };
    let error = validate_request_spec(&userinfo).expect_err("userinfo rejected");
    assert!(error.contains("embedded credentials"));

    let bad_template = validate_template("https://example.com/{{bad-name}}").expect_err("bad var");
    assert!(bad_template.contains("Invalid environment variable name"));
    let unclosed = validate_template("https://example.com/{{TOKEN").expect_err("unclosed");
    assert!(unclosed.contains("unclosed"));
}

#[test]
fn env_secret_metadata_never_holds_secret_values() {
    let valid = environment();
    validate_environment(&valid).expect("valid environment");
    let mut invalid = valid.clone();
    invalid.variables[1].value = Some("leaked".to_string());
    let error = validate_environment(&invalid).expect_err("secret value rejected");
    assert!(error.contains("must not include a stored value"));

    validate_secret_input(&valid, "TOKEN", "secret-token").expect("valid secret input");
    let error = validate_secret_input(&valid, "BASE_URL", "value").expect_err("non-secret target");
    assert!(error.contains("not a secret variable"));
    let error = validate_secret_input(&valid, "TOKEN", "").expect_err("empty secret");
    assert!(error.contains("cannot be empty"));

    let account = secret_account("ws-1", "env_1", "TOKEN").expect("account");
    assert_eq!(account, "ws-1:env_1:TOKEN");
    assert!(secret_account("ws:1", "env_1", "TOKEN").is_err());
}

#[test]
fn redacts_secret_values_userinfo_and_sensitive_query_parameters() {
    assert_eq!(
        redact_secret_values("token=abc123 and abc123", &["abc123".to_string()]),
        "token=[REDACTED] and [REDACTED]"
    );
    let url = redact_url(
        "https://developer:pass@api.example.com/users?access_token=abc&page=2&id=secret-value#key=abc",
        &["secret-value".to_string()],
    );
    assert!(!url.contains("developer"));
    assert!(!url.contains("pass"));
    assert!(!url.contains("abc"));
    assert!(!url.contains("secret-value"));
    assert!(url.contains("page=2"));
    assert!(url.contains("api.example.com/users"));

    let error = redact_error(
        "request failed for token supersecret\r\nand secret-value",
        &["supersecret".to_string(), "secret-value".to_string()],
    );
    assert!(!error.contains("supersecret"));
    assert!(!error.contains("secret-value"));
    assert!(!error.contains('\n'));
    let long = redact_error(&"x".repeat(1_000), &[]);
    assert_eq!(long.chars().count(), MAX_HISTORY_ERROR_CHARS);
    let embedded = redact_error(
        "send failed (https://api.example.com/login?auth_token=plain-value&page=2)",
        &[],
    );
    assert!(!embedded.contains("plain-value"));
    assert!(embedded.contains("auth_token=[REDACTED]"));
    assert!(embedded.contains("page=2"));
}

#[test]
fn exports_collections_and_environments_without_secrets_or_history() {
    let state = ApiWorkspaceState {
        collections: vec![collection()],
        environments: vec![environment()],
        history: vec![ApiHistoryEntry {
            id: "hist_1".to_string(),
            method: "GET".to_string(),
            url: "https://api.example.com/users/42".to_string(),
            request_name: Some("History only".to_string()),
            environment_name: Some("Development".to_string()),
            status: Some(200),
            status_text: Some("OK".to_string()),
            duration_ms: Some(12),
            error: None,
            recorded_at: "2026-12-17T00:00:00Z".to_string(),
        }],
    };
    validate_workspace_state(&state).expect("valid workspace state");
    let exported = export_document(&state, "2026-12-17T00:00:00Z").expect("export");
    assert!(!exported.contains("History only"));
    assert!(!exported.contains("recordedAt"));
    let value: serde_json::Value = serde_json::from_str(&exported).expect("json");
    assert_eq!(value["format"], API_EXPORT_FORMAT);
    assert_eq!(value["version"], API_EXPORT_VERSION);
    let token = &value["environments"][0]["variables"][1];
    assert_eq!(token["name"], "TOKEN");
    assert_eq!(token["secret"], true);
    assert!(token.get("value").is_none());

    let document = parse_import(exported.as_bytes()).expect("parse import");
    let mut target = ApiWorkspaceState::default();
    let summary = merge_import(&mut target, &document).expect("merge");
    assert_eq!(
        summary,
        ApiImportSummary {
            collections: 1,
            environments: 1
        }
    );
    assert_eq!(target.collections, state.collections);
    assert_eq!(target.environments, state.environments);
    assert!(target.history.is_empty());

    let duplicate = merge_import(&mut target, &document).expect_err("duplicate rejected");
    assert!(duplicate.contains("already exists"));
    assert_eq!(target.collections.len(), 1);

    let mut tampered = serde_json::to_value(&document).expect("value");
    tampered["environments"][0]["variables"][1]["value"] = serde_json::json!("leaked");
    let bytes = serde_json::to_vec(&tampered).expect("bytes");
    let error = parse_import(&bytes).expect_err("secret value in import rejected");
    assert!(error.contains("must not include a stored value"));

    let mut wrong_version = serde_json::to_value(&document).expect("value");
    wrong_version["version"] = serde_json::json!(2);
    let bytes = serde_json::to_vec(&wrong_version).expect("bytes");
    assert!(parse_import(&bytes)
        .expect_err("unsupported version")
        .contains("Unsupported API export version"));
}

#[test]
fn bounds_history_and_deduplicates_entries() {
    let mut state = ApiWorkspaceState::default();
    for index in 0..(MAX_HISTORY_ENTRIES + 5) {
        push_history(
            &mut state,
            ApiHistoryEntry {
                id: format!("hist_{index}"),
                method: "GET".to_string(),
                url: "https://api.example.com".to_string(),
                request_name: None,
                environment_name: None,
                status: Some(200),
                status_text: Some("OK".to_string()),
                duration_ms: Some(1),
                error: None,
                recorded_at: "2026-12-17T00:00:00Z".to_string(),
            },
        )
        .expect("push history");
    }
    assert_eq!(state.history.len(), MAX_HISTORY_ENTRIES);
    assert_eq!(
        state.history[0].id,
        format!("hist_{}", MAX_HISTORY_ENTRIES + 4)
    );
    assert_eq!(state.history[MAX_HISTORY_ENTRIES - 1].id, "hist_5");
    let duplicate_entry = state.history[0].clone();
    let duplicate = push_history(&mut state, duplicate_entry).expect_err("duplicate");
    assert!(duplicate.contains("Duplicate history entry ID"));
    clear_history(&mut state);
    assert!(state.history.is_empty());
}

#[test]
fn validates_collection_and_environment_bounds_and_ids() {
    let mut state = ApiWorkspaceState {
        collections: vec![collection(), collection()],
        environments: vec![],
        history: vec![],
    };
    let error = validate_workspace_state(&state).expect_err("duplicate collection");
    assert!(error.contains("Duplicate collection ID"));
    state.collections[1].id = "col_2".to_string();
    state.collections[1].folders[0].requests[0].id = "req_1".to_string();
    // Duplicate request IDs are rejected within a collection.
    state.collections[1].folders[0].requests[0].id = "req_2".to_string();
    validate_collections(&state.collections).expect("distinct ids");
    state.environments = vec![environment(), environment()];
    assert!(validate_environments(&state.environments)
        .expect_err("duplicate environment")
        .contains("Duplicate environment ID"));
}
