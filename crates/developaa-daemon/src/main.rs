use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Parser;
use developaa_common::paths;
use developaa_common::version::{PROTOCOL_VERSION, SERVER_VERSION};
use developaa_core::Core;
use developaa_ipc::{IpcListener, IpcServer, IpcServerConfig};
use developaa_protocol::runtime::RuntimeInfo;
use developaa_protocol::types::now;
use tokio::sync::watch;
use tracing::info;
use tracing_subscriber::EnvFilter;

#[derive(Debug, Parser)]
#[command(
    name = "developaa-daemon",
    version,
    about = "Developaa local intelligence engine"
)]
struct Args {
    /// Override the data directory used for projects and the local database.
    #[arg(long)]
    data_dir: Option<PathBuf>,

    /// Override the IPC endpoint. Uses the platform default when omitted.
    #[arg(long)]
    endpoint: Option<PathBuf>,

    /// Override the runtime handshake file path.
    #[arg(long)]
    runtime_file: Option<PathBuf>,

    /// Use a fixed token instead of generating one. Intended for development.
    #[arg(long, env = "DEVELOPAA_TOKEN")]
    token: Option<String>,

    /// Do not write the runtime handshake file.
    #[arg(long)]
    no_runtime_file: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("developaa=info")),
        )
        .with_target(false)
        .compact()
        .init();

    let args = Args::parse();
    paths::ensure_directories().context("could not create application directories")?;

    let data_dir = args.data_dir.unwrap_or_else(paths::data_dir);
    let endpoint = args.endpoint.unwrap_or_else(paths::default_endpoint);
    let runtime_file = args.runtime_file.unwrap_or_else(paths::runtime_info_path);
    let token = args
        .token
        .unwrap_or_else(|| format!("{}{}", uuid::Uuid::new_v4(), uuid::Uuid::new_v4()));

    let core = std::sync::Arc::new(
        Core::open(&data_dir).context("could not open the Developaa database")?,
    );
    let listener = IpcListener::bind(&endpoint).context("could not bind IPC endpoint")?;

    if !args.no_runtime_file {
        let runtime = RuntimeInfo {
            endpoint: endpoint.to_string_lossy().to_string(),
            token: token.clone(),
            pid: std::process::id(),
            protocol_version: PROTOCOL_VERSION.to_string(),
            server_version: SERVER_VERSION.to_string(),
            started_at: now(),
        };
        runtime
            .write(&runtime_file)
            .with_context(|| format!("could not write {}", runtime_file.display()))?;
    }

    info!("data directory: {}", data_dir.display());
    info!("IPC endpoint: {}", endpoint.display());
    info!(
        "runtime handshake: {}",
        if args.no_runtime_file {
            "disabled".to_string()
        } else {
            runtime_file.display().to_string()
        }
    );

    let server = std::sync::Arc::new(IpcServer::new(
        core,
        IpcServerConfig::new(token),
    ));
    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    let server_task = tokio::spawn(async move { server.serve(listener, shutdown_rx).await });

    tokio::select! {
        result = server_task => {
            match result {
                Ok(Ok(())) => info!("server exited"),
                Ok(Err(error)) => return Err(error).context("IPC server failed"),
                Err(error) => return Err(error).context("IPC server task failed"),
            }
        }
        signal = tokio::signal::ctrl_c() => {
            signal.context("could not listen for shutdown signal")?;
            info!("shutdown requested");
            let _ = shutdown_tx.send(true);
        }
    }

    if !args.no_runtime_file {
        let _ = std::fs::remove_file(&runtime_file);
    }

    Ok(())
}
