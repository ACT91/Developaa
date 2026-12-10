use developaa_plugin_sdk::call_json;
use serde_json::json;

wit_bindgen::generate!({
    path: "wit",
    world: "plugin",
});

struct Plugin;

impl Guest for Plugin {
    fn run() -> String {
        match call_json(
            developaa::plugin::host::call,
            "workspace.projects.read",
            &json!({}),
        ) {
            Ok(projects) => json!({
                "plugin": "{{plugin_id}}",
                "projectCount": projects.as_array().map_or(0, Vec::len),
            })
            .to_string(),
            Err(error) => json!({ "error": error }).to_string(),
        }
    }
}

export!(Plugin);
