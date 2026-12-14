use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::time::Duration;

use serde::Serialize;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt};

use crate::error::{Error, Result};

pub const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;

/// A connection stream. Named pipes and Unix sockets are boxed behind the
/// same async traits so the server logic stays platform independent.
pub trait AsyncStream: AsyncRead + AsyncWrite + Unpin + Send {}

impl<T> AsyncStream for T where T: AsyncRead + AsyncWrite + Unpin + Send {}

pub type IpcStream = Box<dyn AsyncStream>;

pub struct IpcListener {
    endpoint: PathBuf,
    #[cfg(unix)]
    listener: tokio::net::UnixListener,
}

impl IpcListener {
    /// Bind the local endpoint. Windows named pipes have no bind step; Unix
    /// sockets are created here with owner-only permissions.
    pub fn bind(endpoint: impl Into<PathBuf>) -> Result<Self> {
        let endpoint = endpoint.into();

        #[cfg(windows)]
        {
            let value = endpoint.to_string_lossy();
            if !value.starts_with(r"\\.\pipe\") {
                return Err(Error::Transport(format!(
                    "invalid named pipe path: {value}"
                )));
            }
            Ok(Self { endpoint })
        }

        #[cfg(unix)]
        {
            // Tokio's Unix listener registers with the runtime reactor and
            // panics when no runtime is active. Fail with a normal startup
            // error instead so a misconfigured caller does not abort the app.
            if tokio::runtime::Handle::try_current().is_err() {
                return Err(Error::Transport(
                    "IPC listener must be bound inside a Tokio runtime".to_string(),
                ));
            }
            if let Some(parent) = endpoint.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let _ = std::fs::remove_file(&endpoint);
            let listener = tokio::net::UnixListener::bind(&endpoint)?;
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&endpoint, std::fs::Permissions::from_mode(0o600))?;
            Ok(Self { endpoint, listener })
        }
    }

    pub fn endpoint(&self) -> &Path {
        &self.endpoint
    }

    pub async fn accept(&self) -> Result<IpcStream> {
        #[cfg(windows)]
        {
            use tokio::net::windows::named_pipe::ServerOptions;

            let name = self.endpoint.to_string_lossy().to_string();
            loop {
                let instance = match ServerOptions::new()
                    .first_pipe_instance(false)
                    .create(&name)
                {
                    Ok(instance) => instance,
                    Err(error) if error.raw_os_error() == Some(2) => {
                        // No instance currently exists. Become the first.
                        ServerOptions::new()
                            .first_pipe_instance(true)
                            .create(&name)?
                    }
                    Err(error) if error.raw_os_error() == Some(231) => {
                        // ERROR_PIPE_BUSY: retry shortly.
                        tokio::time::sleep(Duration::from_millis(25)).await;
                        continue;
                    }
                    Err(error) => return Err(Error::Io(error)),
                };

                instance.connect().await?;
                return Ok(Box::new(instance));
            }
        }

        #[cfg(unix)]
        {
            let (stream, _) = self.listener.accept().await?;
            Ok(Box::new(stream))
        }
    }
}

impl Drop for IpcListener {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            let _ = std::fs::remove_file(&self.endpoint);
        }
    }
}

/// Connect to a running local server. Named pipe clients retry while the
/// desktop or daemon is still starting.
pub async fn connect(endpoint: impl Into<PathBuf>) -> Result<IpcStream> {
    let endpoint = endpoint.into();

    #[cfg(windows)]
    {
        use tokio::net::windows::named_pipe::ClientOptions;

        let name = endpoint.to_string_lossy().to_string();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);

        loop {
            match ClientOptions::new().open(&name) {
                Ok(client) => return Ok(Box::new(client)),
                Err(error)
                    if matches!(error.raw_os_error(), Some(2) | Some(231))
                        && tokio::time::Instant::now() < deadline =>
                {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                Err(error) => return Err(Error::Io(error)),
            }
        }
    }

    #[cfg(unix)]
    {
        let stream = tokio::net::UnixStream::connect(&endpoint).await?;
        Ok(Box::new(stream))
    }
}

/// Read one newline-delimited frame. Returns `None` on a clean EOF.
pub async fn read_frame<R>(reader: &mut R) -> Result<Option<String>>
where
    R: AsyncBufRead + Unpin,
{
    let mut buffer = Vec::with_capacity(256);
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            break;
        }

        let newline = available.iter().position(|byte| *byte == b'\n');
        let consumed = newline.map_or(available.len(), |index| index + 1);
        if buffer.len() + consumed > MAX_FRAME_BYTES {
            return Err(Error::FrameTooLarge {
                limit: MAX_FRAME_BYTES,
            });
        }
        buffer.extend_from_slice(&available[..consumed]);
        reader.consume(consumed);
        if newline.is_some() {
            break;
        }
    }

    if buffer.is_empty() {
        return Ok(None);
    }

    while buffer
        .last()
        .is_some_and(|byte| matches!(byte, b'\n' | b'\r'))
    {
        buffer.pop();
    }

    String::from_utf8(buffer)
        .map(Some)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error).into())
}

pub fn encode_frame<T: Serialize>(value: &T) -> Result<String> {
    let mut encoded = serde_json::to_string(value)?;
    encoded.push('\n');
    Ok(encoded)
}

pub async fn write_frame<W>(writer: &mut W, value: &str) -> Result<()>
where
    W: AsyncWrite + Unpin,
{
    writer.write_all(value.as_bytes()).await?;
    writer.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn round_trips_frames() {
        // `duplex` exposes two connected endpoints: write into one and read
        // from the other, mirroring a real client/server pair.
        let (reader, mut writer) = tokio::io::duplex(1024);
        let mut reader = tokio::io::BufReader::new(reader);

        let encoded = encode_frame(&serde_json::json!({"method": "ping"})).expect("encode");
        write_frame(&mut writer, &encoded).await.expect("write");

        let frame = read_frame(&mut reader).await.expect("read").expect("frame");
        assert_eq!(frame, r#"{"method":"ping"}"#);
    }

    #[tokio::test]
    async fn rejects_oversized_frame_before_receiving_a_newline() {
        let (mut writer, reader) = tokio::io::duplex(1024);
        let mut reader = tokio::io::BufReader::new(reader);
        let writer_task = tokio::spawn(async move {
            let bytes = vec![b'x'; MAX_FRAME_BYTES + 1];
            writer.write_all(&bytes).await
        });

        let error = read_frame(&mut reader)
            .await
            .expect_err("oversized frame must be rejected while streaming");
        assert!(matches!(error, Error::FrameTooLarge { limit } if limit == MAX_FRAME_BYTES));
        writer_task.abort();
    }

    #[tokio::test]
    async fn platform_transport_connects_and_round_trips_frames() {
        let endpoint = test_endpoint();
        let listener = IpcListener::bind(&endpoint).expect("bind platform IPC endpoint");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&endpoint)
                .expect("inspect Unix socket")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600, "Unix socket must be owner-only");
        }

        let server = tokio::spawn(async move {
            let stream = listener.accept().await.expect("accept client");
            let mut reader = tokio::io::BufReader::new(stream);
            let request = read_frame(&mut reader)
                .await
                .expect("read client frame")
                .expect("client frame");
            let request: serde_json::Value =
                serde_json::from_str(&request).expect("decode request JSON");
            let reply =
                encode_frame(&serde_json::json!({"echo": request})).expect("encode response");
            write_frame(reader.get_mut(), &reply)
                .await
                .expect("write response");
        });

        let mut client = connect(&endpoint)
            .await
            .expect("connect platform transport");
        let request = encode_frame(&serde_json::json!({"method": "ping"})).expect("encode request");
        write_frame(&mut client, &request)
            .await
            .expect("write request");
        let mut reader = tokio::io::BufReader::new(client);
        let response = read_frame(&mut reader)
            .await
            .expect("read response")
            .expect("response frame");
        let response: serde_json::Value =
            serde_json::from_str(&response).expect("decode response JSON");
        assert_eq!(response["echo"], serde_json::json!({"method": "ping"}));
        server.await.expect("server task");

        #[cfg(unix)]
        assert!(
            !endpoint.exists(),
            "dropping the listener removes its socket"
        );
    }

    #[cfg(unix)]
    #[test]
    fn binding_outside_a_runtime_reports_an_error_instead_of_panicking() {
        let endpoint = test_endpoint();
        let error = match IpcListener::bind(&endpoint) {
            Ok(_) => panic!("binding outside a Tokio runtime must fail"),
            Err(error) => error,
        };
        assert!(matches!(error, Error::Transport(message) if message.contains("Tokio runtime")));
        assert!(
            !endpoint.exists(),
            "a rejected bind must not leave a socket behind"
        );
    }

    fn test_endpoint() -> PathBuf {
        let id = uuid::Uuid::new_v4();
        #[cfg(windows)]
        {
            PathBuf::from(format!(r"\\.\pipe\developaa-test-{id}"))
        }
        #[cfg(target_os = "macos")]
        {
            // macOS's sockaddr_un path limit is shorter than the long
            // per-user temporary-directory paths used by hosted runners.
            PathBuf::from(format!("/tmp/dv-{id}.sock"))
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            std::env::temp_dir()
                .join(format!("developaa-ipc-test-{id}"))
                .join("runtime.sock")
        }
    }
}
