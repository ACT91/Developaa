/// Encode a JSON capability request, invoke the generated Developaa host
/// function, and decode its JSON response.
pub fn call_json<F>(
    call_host: F,
    capability: &str,
    payload: &serde_json::Value,
) -> std::result::Result<serde_json::Value, String>
where
    F: FnOnce(&str, &str) -> std::result::Result<String, String>,
{
    let payload_json = payload.to_string();
    let response = call_host(capability, &payload_json)?;
    serde_json::from_str(&response).map_err(|error| format!("host returned invalid JSON: {error}"))
}
