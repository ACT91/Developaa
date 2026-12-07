use std::path::PathBuf;

/// Human-facing application name. Used for platform directories.
pub const APP_NAME: &str = "Developaa";

/// Windows named pipe name. Must stay in sync with the VS Code extension.
#[cfg(windows)]
pub const PIPE_NAME: &str = r"\\.\pipe\developaa";

/// Posix socket file name.
#[cfg(unix)]
pub const SOCKET_NAME: &str = "developaa.sock";

/// Returns the directory where durable application data lives.
pub fn data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            if !local.is_empty() {
                return PathBuf::from(local).join(APP_NAME);
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            if !profile.is_empty() {
                return PathBuf::from(profile)
                    .join("AppData")
                    .join("Local")
                    .join(APP_NAME);
            }
        }
    }

    #[cfg(unix)]
    {
        if let Ok(data) = std::env::var("XDG_DATA_HOME") {
            if !data.is_empty() {
                return PathBuf::from(data).join("developaa");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.is_empty() {
                return PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("developaa");
            }
        }
    }

    std::env::temp_dir().join(APP_NAME)
}

/// Directory used for ephemeral runtime files (socket, token, pid).
pub fn runtime_dir() -> PathBuf {
    #[cfg(windows)]
    {
        // Named pipes do not live on disk. Token and pid share the data
        // directory so the extension can discover them with normal file APIs.
        return data_dir();
    }

    #[cfg(unix)]
    {
        if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
            if !runtime.is_empty() {
                return PathBuf::from(runtime).join("developaa");
            }
        }
        data_dir()
    }
}

/// Location of the runtime handshake file read by IDE extensions.
pub fn runtime_info_path() -> PathBuf {
    runtime_dir().join("runtime.json")
}

/// Endpoint the IPC listener binds to.
pub fn default_endpoint() -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(PIPE_NAME)
    }

    #[cfg(unix)]
    {
        runtime_dir().join(SOCKET_NAME)
    }
}

/// Best-effort directory creation for data and runtime paths.
pub fn ensure_directories() -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir())?;
    let runtime = runtime_dir();
    if runtime != data_dir() {
        std::fs::create_dir_all(runtime)?;
    }
    Ok(())
}
