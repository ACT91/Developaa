use developaa_plugin_sdk::call_json;
use serde_json::{json, Value};
wit_bindgen::generate!({
    path: "../../../crates/developaa-plugins/wit",
    world: "plugin",
});

struct GitHygiene;

impl Guest for GitHygiene {
    fn run() -> String {
        match inspect_repositories() {
            Ok(report) => report.to_string(),
            Err(error) => json!({ "error": error }).to_string(),
        }
    }
}

fn inspect_repositories() -> Result<Value, String> {
    let statuses = call_json(developaa::plugin::host::call, "git.status.read", &json!({}))?;
    let mut dirty = Vec::new();
    if let Some(items) = statuses.as_array() {
        for item in items {
            let git = item.get("git").unwrap_or(&Value::Null);
            let changed = ["staged", "modified", "untracked", "deleted", "renamed"]
                .iter()
                .map(|field| git.get(field).and_then(Value::as_u64).unwrap_or(0))
                .sum::<u64>();
            if changed > 0 {
                dirty.push(json!({
                    "project": item.get("projectName").cloned().unwrap_or(Value::Null),
                    "branch": git.get("branch").cloned().unwrap_or(Value::Null),
                    "changedFiles": changed,
                }));
            }
        }
    }
    if !dirty.is_empty() {
        let message = format!(
            "{} registered repositories have uncommitted changes.",
            dirty.len()
        );
        call_json(
            developaa::plugin::host::call,
            "notifications.create",
            &json!({ "title": "Git workspace check", "message": message }),
        )?;
    }
    Ok(json!({
        "plugin": "git-hygiene",
        "dirtyRepositories": dirty.len(),
        "repositories": dirty,
        "notificationSent": !dirty.is_empty(),
    }))
}

export!(GitHygiene);
