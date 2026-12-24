//! Asking the darkRGB that is running on this computer to do something,
//! from another program of ours.

use std::time::Duration;

/// Sends JSON to a path of the engine on this computer and returns what
/// it answered, whatever the status. An error means nothing answered.
pub fn ask(port: u16, path: &str, body: &str, timeout: Duration) -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .timeout_connect(Some(Duration::from_secs(2)))
        // Never leaves this computer, whatever the system's proxy.
        .proxy(None)
        .http_status_as_error(false)
        .build()
        .into();
    agent
        .post(format!("http://127.0.0.1:{port}{path}"))
        .header("content-type", "application/json")
        .send(body)
        .map_err(|e| e.to_string())?
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| e.to_string())
}
