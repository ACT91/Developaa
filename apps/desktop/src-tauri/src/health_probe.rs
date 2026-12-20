use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde::Serialize;

use developaa_protocol::types::now;

const HEALTH_PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const HEALTH_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_HEALTH_URL_CHARS: usize = 2_048;
const MAX_HEALTH_BODY_BYTES: usize = 64 * 1024;

/// Result of one explicit HTTP health probe. The response body is never
/// returned or persisted; only status metadata and timing are exposed.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HttpHealthResult {
    pub status: u16,
    pub status_text: String,
    pub healthy: bool,
    pub duration_ms: u64,
    pub checked_at: String,
}

fn validate_health_url(raw: &str) -> Result<reqwest::Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter an HTTP or HTTPS health URL.".into());
    }
    if trimmed.chars().count() > MAX_HEALTH_URL_CHARS {
        return Err(format!(
            "Health URL exceeds the {MAX_HEALTH_URL_CHARS}-character limit."
        ));
    }
    let url = reqwest::Url::parse(trimmed)
        .map_err(|_| "Enter a valid absolute HTTP or HTTPS health URL.".to_string())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Only HTTP and HTTPS health URLs are supported.".into());
    }
    if url.host_str().is_none() {
        return Err("Health URL must include a host.".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Health URL must not contain embedded credentials.".into());
    }
    Ok(url)
}

fn safe_probe_error(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        format!(
            "HTTP health probe timed out after {} seconds.",
            HEALTH_PROBE_TIMEOUT.as_secs()
        )
    } else if error.is_connect() {
        "Could not connect to the health URL.".into()
    } else if error.is_redirect() {
        "Health probe redirects are not followed.".into()
    } else if error.is_body() || error.is_decode() {
        "Could not read the HTTP health response.".into()
    } else {
        "HTTP health probe failed.".into()
    }
}

pub(crate) async fn probe_http_health(url: &str) -> Result<HttpHealthResult, String> {
    let url = validate_health_url(url)?;
    let client = reqwest::Client::builder()
        .timeout(HEALTH_PROBE_TIMEOUT)
        .connect_timeout(HEALTH_CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("Developaa/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| "Could not initialize the HTTP health probe client.".to_string())?;

    let started = Instant::now();
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| safe_probe_error(&error))?;
    let status = response.status();
    let status_text = status.canonical_reason().unwrap_or("").to_string();

    // Drain only a bounded prefix of the response body. The body is discarded
    // and never returned to the UI, persisted, or logged.
    let mut stream = response.bytes_stream();
    let mut read_bytes = 0usize;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| safe_probe_error(&error))?;
        read_bytes = read_bytes.saturating_add(chunk.len());
        if read_bytes >= MAX_HEALTH_BODY_BYTES {
            break;
        }
    }

    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    Ok(HttpHealthResult {
        status: status.as_u16(),
        status_text,
        healthy: status.is_success(),
        duration_ms,
        checked_at: now(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn serve_once(response: String) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind health fixture");
        let address = listener.local_addr().expect("read health fixture address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept health request");
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("set health fixture timeout");
            let mut request = Vec::new();
            let mut byte = [0u8; 1];
            while !request.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).expect("read health headers");
                request.push(byte[0]);
            }
            stream
                .write_all(response.as_bytes())
                .expect("write health fixture response");
            String::from_utf8(request).expect("health request is UTF-8")
        });
        (format!("http://{address}/health?probe=explicit"), server)
    }

    #[tokio::test(flavor = "current_thread")]
    async fn sends_one_get_and_reports_status_without_returning_the_body() {
        let (url, server) = serve_once(
            "HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string(),
        );
        let result = probe_http_health(&url)
            .await
            .expect("probe local health fixture");
        assert_eq!(result.status, 204);
        assert_eq!(result.status_text, "No Content");
        assert!(result.healthy);
        assert!(!result.checked_at.is_empty());
        let request = server.join().expect("health fixture thread");
        assert!(request.starts_with("GET /health?probe=explicit HTTP/1.1\r\n"));
        assert!(request.contains("user-agent: Developaa/"));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn reports_non_success_status_and_does_not_follow_redirects() {
        let (url, server) = serve_once(
            "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 4\r\nConnection: close\r\n\r\nbusy"
                .to_string(),
        );
        let result = probe_http_health(&url)
            .await
            .expect("probe local failure fixture");
        assert_eq!(result.status, 503);
        assert!(!result.healthy);
        let _ = server.join().expect("health fixture thread");

        let (redirect_url, server) = serve_once(
            "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/redirected\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_string(),
        );
        let result = probe_http_health(&redirect_url)
            .await
            .expect("probe redirect fixture without following it");
        assert_eq!(result.status, 302);
        assert!(!result.healthy);
        let _ = server.join().expect("health fixture thread");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn rejects_unsupported_targets_and_embedded_credentials() {
        for (url, expected) in [
            ("", "Enter an HTTP or HTTPS health URL."),
            ("file:///etc/passwd", "Only HTTP and HTTPS"),
            (
                "http://user:secret@127.0.0.1:1/health",
                "embedded credentials",
            ),
            ("not a url", "valid absolute HTTP or HTTPS"),
        ] {
            let error = probe_http_health(url)
                .await
                .expect_err("invalid health URL must be rejected before connecting");
            assert!(error.contains(expected), "{url:?} -> {error}");
        }
        let too_long = format!("http://127.0.0.1/{}", "x".repeat(MAX_HEALTH_URL_CHARS));
        let error = probe_http_health(&too_long)
            .await
            .expect_err("overlong health URL must be rejected");
        assert!(error.contains("2,048-character") || error.contains("2048-character"));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn timeout_errors_omit_the_target_url() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind stalled health fixture");
        let address = listener.local_addr().expect("read health fixture address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept stalled health request");
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("set stalled health fixture timeout");
            let mut request = Vec::new();
            let mut byte = [0u8; 1];
            while !request.ends_with(b"\r\n\r\n") {
                if stream.read_exact(&mut byte).is_err() {
                    return;
                }
                request.push(byte[0]);
            }
            // Hold the accepted connection open until the client times out and
            // drops the request.
            let mut wait = [0u8; 1];
            let _ = stream.read(&mut wait);
        });

        let url = format!("http://{address}/health?token=do-not-echo");
        let probe = tokio::time::timeout(Duration::from_secs(8), probe_http_health(&url))
            .await
            .expect("health probe timeout must be bounded");
        let error = probe.expect_err("stalled fixture must time out");
        assert!(error.contains("timed out"), "{error}");
        assert!(!error.contains("do-not-echo"), "{error}");
        assert!(!error.contains(&address.to_string()), "{error}");
        let _ = server.join();
    }
}
