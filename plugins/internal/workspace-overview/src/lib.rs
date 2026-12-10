use developaa_plugin_sdk::call_json;
use serde_json::{json, Value};
wit_bindgen::generate!({
    path: "../../../crates/developaa-plugins/wit",
    world: "plugin",
});

struct WorkspaceOverview;

impl Guest for WorkspaceOverview {
    fn run() -> String {
        match build_report() {
            Ok(report) => report.to_string(),
            Err(error) => json!({ "error": error }).to_string(),
        }
    }
}

fn build_report() -> Result<Value, String> {
    let projects = call_json(
        developaa::plugin::host::call,
        "workspace.projects.read",
        &json!({}),
    )?;
    let diagnostics = call_json(
        developaa::plugin::host::call,
        "diagnostics.read",
        &json!({}),
    )?;
    let project_count = projects.as_array().map_or(0, Vec::len);
    let mut errors = 0;
    let mut warnings = 0;
    if let Some(items) = diagnostics.as_array() {
        for item in items {
            match item
                .get("diagnostic")
                .and_then(|diagnostic| diagnostic.get("severity"))
                .and_then(Value::as_str)
            {
                Some("error") => errors += 1,
                Some("warning") => warnings += 1,
                _ => {}
            }
        }
    }
    Ok(json!({
        "plugin": "workspace-overview",
        "projects": project_count,
        "errors": errors,
        "warnings": warnings,
        "items": projects,
    }))
}

export!(WorkspaceOverview);
