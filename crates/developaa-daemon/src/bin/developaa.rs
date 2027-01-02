use std::collections::BTreeSet;
use std::fmt;
use std::fmt::Write as _;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, ExitCode};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use clap::{Parser, Subcommand};
use developaa_api::{redact_error as redact_api_error, redact_url, ApiWorkspaceState};
use developaa_common::paths;
use developaa_common::version::{PROTOCOL_VERSION, SERVER_VERSION};
use developaa_core::installed::InstalledReport;
use developaa_core::{Core, DependencyInventory};
use developaa_database::{redact_database_error, DatabaseHistoryStatus, DatabaseWorkspaceState};
use developaa_environment::environment::{EnvironmentSnapshot, EnvironmentTool};
use developaa_environment::ports::ListeningPort;
use developaa_ipc::{Error as IpcError, IpcClient};
use developaa_plugins::{
    append_audit_event, audit_log_path, create_developer_key, create_key_revocation_record,
    create_key_rotation_record, git_status_payload, import_publisher_trust_record,
    install_package_with_grants_and_trust, installed_plugin_versions, invoke_installed_isolated,
    is_plugin_active, is_plugin_enabled, is_plugin_worker_process, list_installed, pack_directory,
    plan_update_grants, project_metadata_payload, publisher_trust_status,
    publisher_trust_summaries, read_active_version, read_audit_log, read_permissions,
    read_publisher_trust_record, remove_trusted_publisher, run_plugin_worker,
    scan_security_extensions, set_active_version, set_plugin_enabled, sign_package,
    trust_plugin_signer, trust_publisher_root, uninstall_package, valid_plugin_id,
    valid_publisher_id, validate_installed_package, validate_package,
    verify_publisher_for_execution, verify_publisher_for_install, write_publisher_trust_record,
    AuditEvent, PluginManifest, PluginPayloads, PluginPermissions, PublisherTrustRecord,
    PublisherTrustState, PublisherTrustStatus, ValidatedPackage,
};
use developaa_protocol::error_codes;
use developaa_protocol::methods::{method, ClientInfo, InitializeResult, Pong};
use developaa_protocol::runtime::RuntimeInfo;
use developaa_protocol::types::{
    DashboardSnapshot, DiagnosticCoverage, DiagnosticCoverageState, ManagedServiceInfo,
    ManagedServiceState, ProjectSnapshot, ProjectSummary, Severity,
};
use developaa_security::{
    assemble_security_report, collect_scan_files, scan_builtin, SecurityScanReport,
    SecuritySeverity, SecuritySourceStatus,
};
use serde::Serialize;
use serde_json::json;

#[derive(Debug, Parser)]
#[command(
    name = "developaa",
    version,
    about = "Developaa developer tools",
    after_help = "Engine commands connect to the running Developaa desktop app or headless engine\n\
through the local runtime handshake file. They never mutate engine data or contact the network.\n\
`open` resolves a registered project over IPC and then launches the local system file manager\n\
for its folder without a shell.\n\
\n\
Exit codes:\n\
  0  success\n\
  1  command failed (including a failed doctor check)\n\
  2  invalid arguments or unsupported option combination\n\
  3  workspace selector was not found or was ambiguous\n\
  4  local engine is unavailable, unreachable, or rejected the runtime handshake"
)]
struct Args {
    /// Override the local plugin store directory.
    #[arg(long, global = true, value_name = "DIRECTORY")]
    plugin_store: Option<PathBuf>,
    /// Override the local publisher trust store file.
    #[arg(long, global = true, value_name = "FILE")]
    publisher_trust_store: Option<PathBuf>,
    /// Override the local application data directory.
    #[arg(long, global = true, value_name = "DIRECTORY")]
    data_dir: Option<PathBuf>,
    /// Print machine-readable JSON for engine read commands.
    #[arg(long, global = true)]
    json: bool,
    /// Override the runtime handshake file used to locate the running engine.
    #[arg(
        long,
        global = true,
        env = "DEVELOPAA_RUNTIME_FILE",
        value_name = "FILE"
    )]
    runtime_file: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Inspect, install, list, or remove local Developaa plugins.
    Plugin {
        #[command(subcommand)]
        command: PluginCommand,
    },
    /// Run local project security scans.
    Security {
        #[command(subcommand)]
        command: SecurityCommand,
    },
    /// Show engine and registered-project summary.
    Status,
    /// List registered projects.
    Projects,
    /// Show one registered project by workspace ID, unique name, or path.
    Project { workspace: String },
    /// List stored diagnostics across projects or for one project.
    Diagnostics {
        /// Workspace ID, unique name, or path. Omit to include all projects.
        workspace: Option<String>,
        /// Only show diagnostics with this severity.
        #[arg(long, value_enum)]
        severity: Option<SeverityFilter>,
    },
    /// Inspect declared and resolved dependencies for one project.
    Dependencies {
        /// Workspace ID, unique name, or path.
        workspace: String,
        /// Also compare direct npm lockfile entries with local node_modules metadata (local only).
        #[arg(long)]
        installed: bool,
    },
    /// List local TCP listening ports.
    Ports,
    /// Inspect local tool versions and declared project tool requirements.
    Environment {
        /// Workspace ID, unique name, or path.
        workspace: String,
    },
    /// Inspect saved API collections, environments, and redacted request history.
    Api {
        /// Workspace ID, unique name, or path.
        workspace: String,
    },
    /// Inspect saved database connection profiles and query history.
    Database {
        /// Workspace ID, unique name, or path.
        workspace: String,
    },
    /// List desktop-managed project tasks (empty when connected to a headless engine).
    Services,
    /// Open a registered project folder in the local system file manager.
    Open {
        /// Workspace ID, unique name, or path.
        workspace: String,
    },
    /// Check engine connectivity, runtime handshake, projects, and local tools.
    Doctor,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
enum SeverityFilter {
    Error,
    Warning,
    Information,
    Hint,
}

impl SeverityFilter {
    fn matches(self, severity: Severity) -> bool {
        matches!(
            (self, severity),
            (SeverityFilter::Error, Severity::Error)
                | (SeverityFilter::Warning, Severity::Warning)
                | (SeverityFilter::Information, Severity::Information)
                | (SeverityFilter::Hint, Severity::Hint)
        )
    }
}

#[derive(Debug, Subcommand)]
enum PublisherTrustCommand {
    /// Explicitly trust a publisher root key in the separate local trust store.
    TrustRoot {
        publisher_id: String,
        /// Key ID derived from the publisher root public key.
        #[arg(long)]
        key_id: String,
        /// Hex-encoded Ed25519 publisher root public key.
        #[arg(long)]
        public_key: String,
        /// Replace an existing local trust entry for this publisher.
        #[arg(long)]
        replace: bool,
    },
    /// List locally trusted publishers, active keys, and recorded key states.
    List,
    /// Remove a locally trusted publisher and its imported records.
    Remove { publisher_id: String },
    /// Create an offline dual-signed key rotation record between two keys.
    Rotate {
        publisher_id: String,
        #[arg(long, value_name = "FILE")]
        previous_key: PathBuf,
        #[arg(long, value_name = "FILE")]
        next_key: PathBuf,
        #[arg(long, value_name = "FILE")]
        output: PathBuf,
    },
    /// Create an offline signed revocation record for a publisher key.
    Revoke {
        publisher_id: String,
        #[arg(long, value_name = "FILE")]
        signer_key: PathBuf,
        #[arg(long)]
        revoked_key_id: String,
        #[arg(long)]
        revoked_public_key: String,
        #[arg(long)]
        reason: String,
        #[arg(long, value_name = "FILE")]
        output: PathBuf,
    },
    /// Verify and import a signed rotation or revocation record.
    Import { record: PathBuf },
}

#[derive(Debug, Subcommand)]
enum SecurityCommand {
    /// Scan one registered workspace with the built-in scanner and active,
    /// granted security extensions. Resolves the workspace through the running
    /// engine when reachable, otherwise through local Core storage.
    Scan {
        /// Workspace ID, unique name, or path.
        workspace: String,
    },
}

#[derive(Debug, Subcommand)]
enum PluginCommand {
    /// Create a Rust WASM plugin project from the SDK template.
    New {
        id: String,
        name: String,
        destination: PathBuf,
        #[arg(long, default_value = "Your Name")]
        publisher: String,
        /// Optional stable reverse-DNS publisher identity recorded as publisherId.
        #[arg(long, value_name = "ID")]
        publisher_id: Option<String>,
    },
    /// Build a plugin for wasm32-wasip2 and package it as a .dap file.
    Build {
        directory: PathBuf,
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Build a .dap archive from a plugin directory and update its file hashes.
    Pack {
        source_directory: PathBuf,
        output_package: PathBuf,
    },
    /// Validate a package and print its manifest and signature status.
    Validate { package: PathBuf },
    /// Create an Ed25519 developer key for signing local plugin packages.
    Keygen { output: PathBuf },
    /// Sign a validated package as a new .dap archive.
    Sign {
        package: PathBuf,
        /// Developer key created by `plugin keygen`.
        #[arg(long, value_name = "FILE")]
        key: PathBuf,
        /// Signed archive destination. Defaults to `<name>-signed.dap`.
        #[arg(long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
    /// Pin or replace the trusted signing key for a plugin from a signed package.
    TrustSigner { package: PathBuf },
    /// Manage explicit local publisher roots, key rotations, and revocations.
    PublisherTrust {
        #[command(subcommand)]
        command: PublisherTrustCommand,
    },
    /// Install a local package after reviewing and approving its requested capabilities.
    Install {
        package: PathBuf,
        /// Approve every capability declared by this package.
        #[arg(long)]
        yes: bool,
    },
    /// Install a newer signed package as the active version.
    Update {
        package: PathBuf,
        /// Approve every capability declared by this package.
        #[arg(long)]
        yes: bool,
    },
    /// Select an installed version as active, keeping the previous version available.
    Rollback {
        id: String,
        /// Version to activate. Defaults to the newest installed version that is not active.
        #[arg(long)]
        to: Option<String>,
    },
    /// List installed plugin versions and their saved capability grants.
    List,
    /// Run the active or explicitly selected installed plugin version.
    Run {
        id: String,
        /// Installed version. Defaults to the active version.
        version: Option<String>,
    },
    /// Enable a previously disabled installed plugin version.
    Enable { id: String, version: String },
    /// Disable an installed plugin version without removing its files or grants.
    Disable { id: String, version: String },
    /// Remove one installed plugin version and its permission grants.
    Uninstall {
        id: String,
        version: String,
        /// Confirm removal without an interactive prompt.
        #[arg(long)]
        yes: bool,
    },
    /// Inspect or export the local plugin lifecycle and capability-denial log.
    Audit {
        /// Maximum number of newest events to show.
        #[arg(long, default_value_t = 50)]
        limit: usize,
        /// Write the selected events as JSON Lines instead of printing them.
        #[arg(long, value_name = "FILE")]
        export: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    // The internal worker mode must be dispatched before argument parsing,
    // app setup, or Tokio runtime construction. The worker protocol owns
    // stdin/stdout and this process exits as soon as its final event is sent,
    // terminating any detached capability-handler thread with it.
    if is_plugin_worker_process() {
        return ExitCode::from(run_plugin_worker());
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to initialize the Tokio runtime");
    runtime.block_on(async_main())
}

async fn async_main() -> ExitCode {
    let args = Args::parse();
    match run(args).await {
        Ok(code) => code,
        Err(failure) => {
            eprintln!("error: {failure}");
            ExitCode::from(failure.exit_code())
        }
    }
}

async fn run(args: Args) -> std::result::Result<ExitCode, CliFailure> {
    let json = args.json;
    let runtime_file = args.runtime_file;
    let data_dir = args.data_dir.unwrap_or_else(paths::data_dir);
    let store = args
        .plugin_store
        .unwrap_or_else(|| data_dir.join("plugins"));
    let publisher_trust_store = args
        .publisher_trust_store
        .unwrap_or_else(|| data_dir.join("publisher-trust.json"));
    match args.command {
        Command::Plugin { command } => {
            if json {
                return Err(CliFailure::Usage(
                    "--json is not supported for plugin commands".to_string(),
                ));
            }
            run_plugin_command(command, &store, &publisher_trust_store, &data_dir)
                .await
                .map_err(CliFailure::Failed)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Security { command } => {
            run_security_command(
                command,
                json,
                runtime_file,
                &data_dir,
                &store,
                &publisher_trust_store,
            )
            .await
        }
        command => run_engine_command(command, json, runtime_file).await,
    }
}

#[derive(Debug)]
enum CliFailure {
    Usage(String),
    NotFound(String),
    EngineUnavailable(String),
    Failed(anyhow::Error),
}

impl CliFailure {
    fn exit_code(&self) -> u8 {
        match self {
            CliFailure::Usage(_) => 2,
            CliFailure::NotFound(_) => 3,
            CliFailure::EngineUnavailable(_) => 4,
            CliFailure::Failed(_) => 1,
        }
    }
}

impl fmt::Display for CliFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CliFailure::Usage(message)
            | CliFailure::NotFound(message)
            | CliFailure::EngineUnavailable(message) => f.write_str(message),
            CliFailure::Failed(error) => write!(f, "{error:#}"),
        }
    }
}

impl From<anyhow::Error> for CliFailure {
    fn from(error: anyhow::Error) -> Self {
        CliFailure::Failed(error)
    }
}

struct Engine {
    client: IpcClient,
    initialized: InitializeResult,
    runtime: RuntimeInfo,
    endpoint: String,
}

impl Engine {
    async fn request<T: serde::de::DeserializeOwned>(
        &mut self,
        method_name: &str,
        params: serde_json::Value,
    ) -> std::result::Result<T, CliFailure> {
        self.client
            .request(method_name, params)
            .await
            .map_err(|error| match error {
                IpcError::Rpc { code, .. } if code == error_codes::METHOD_NOT_FOUND => {
                    CliFailure::Failed(anyhow!(
                        "the running engine does not support '{method_name}'; restart or update the engine"
                    ))
                }
                other => map_request_error(other),
            })
    }
}

fn map_request_error(error: IpcError) -> CliFailure {
    match error {
        IpcError::Rpc { code, message, .. } if code == error_codes::NOT_FOUND => {
            CliFailure::NotFound(message)
        }
        other => CliFailure::Failed(anyhow!("engine request failed: {other}")),
    }
}

async fn connect_engine(runtime_file: Option<PathBuf>) -> std::result::Result<Engine, CliFailure> {
    let runtime_path = runtime_file.unwrap_or_else(paths::runtime_info_path);
    let runtime = RuntimeInfo::read(&runtime_path).map_err(|error| {
        CliFailure::EngineUnavailable(format!(
            "could not read runtime handshake at {}: {error}. Start the Developaa desktop app or headless engine first, or pass --runtime-file.",
            runtime_path.display()
        ))
    })?;
    let endpoint = runtime.endpoint.clone();
    let client_info = ClientInfo {
        name: "developaa-cli".to_string(),
        version: SERVER_VERSION.to_string(),
        kind: "cli".to_string(),
    };
    let connected = tokio::time::timeout(
        Duration::from_secs(25),
        IpcClient::connect(endpoint.clone(), &runtime.token, client_info),
    )
    .await
    .map_err(|_| {
        CliFailure::EngineUnavailable(format!(
            "timed out connecting to the local engine at {endpoint}"
        ))
    })?
    .map_err(|error| engine_connect_failure(error, &endpoint))?;
    let (client, initialized) = connected;
    Ok(Engine {
        client,
        initialized,
        runtime,
        endpoint,
    })
}

fn engine_connect_failure(error: IpcError, endpoint: &str) -> CliFailure {
    match error {
        IpcError::Rpc { code, .. } if code == error_codes::UNAUTHORIZED => {
            CliFailure::EngineUnavailable(format!(
                "the engine at {endpoint} rejected the runtime token; the runtime handshake may be stale or from another run"
            ))
        }
        IpcError::Rpc {
            code,
            message,
            data,
        } if code == error_codes::UNSUPPORTED_VERSION => {
            let supported = data
                .as_ref()
                .and_then(|value| value.get("supportedVersions"))
                .and_then(|value| value.as_array())
                .map(|versions| {
                    versions
                        .iter()
                        .filter_map(|version| version.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .filter(|versions| !versions.is_empty());
            let detail = match supported {
                Some(supported) => {
                    format!("{message}; engine supports protocol {supported}")
                }
                None => message,
            };
            CliFailure::EngineUnavailable(format!(
                "the engine at {endpoint} does not support this CLI protocol version: {detail}"
            ))
        }
        other => CliFailure::EngineUnavailable(format!(
            "could not connect to the local engine at {endpoint}: {other}. Start the Developaa desktop app or headless engine first."
        )),
    }
}

async fn run_engine_command(
    command: Command,
    json_output: bool,
    runtime_file: Option<PathBuf>,
) -> std::result::Result<ExitCode, CliFailure> {
    match command {
        Command::Status => {
            let mut engine = connect_engine(runtime_file).await?;
            status_command(&mut engine, json_output).await?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Projects => {
            let mut engine = connect_engine(runtime_file).await?;
            projects_command(&mut engine, json_output).await?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Project { workspace } => {
            let mut engine = connect_engine(runtime_file).await?;
            project_command(&mut engine, &workspace, json_output).await?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Diagnostics {
            workspace,
            severity,
        } => {
            let mut engine = connect_engine(runtime_file).await?;
            diagnostics_command(&mut engine, workspace.as_deref(), severity, json_output).await?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Dependencies {
            workspace,
            installed,
        } => {
            let mut engine = connect_engine(runtime_file).await?;
            dependencies_command(&mut engine, &workspace, installed, json_output).await?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Ports => {
            let mut engine = connect_engine(runtime_file).await?;
            ports_command(&mut engine, json_output).await?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Environment { workspace } => {
            let mut engine = connect_engine(runtime_file).await?;
            environment_command(&mut engine, &workspace, json_output).await?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Api { workspace } => {
            let mut engine = connect_engine(runtime_file).await?;
            api_command(&mut engine, &workspace, json_output).await?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Database { workspace } => {
            let mut engine = connect_engine(runtime_file).await?;
            database_command(&mut engine, &workspace, json_output).await?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Services => {
            let mut engine = connect_engine(runtime_file).await?;
            services_command(&mut engine, json_output).await?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Open { workspace } => {
            let mut engine = connect_engine(runtime_file).await?;
            open_command(&mut engine, &workspace, json_output).await?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Doctor => doctor_command(runtime_file, json_output).await,
        Command::Plugin { .. } | Command::Security { .. } => Err(CliFailure::Usage(
            "local commands do not use the engine connection".to_string(),
        )),
    }
}

async fn run_security_command(
    command: SecurityCommand,
    json_output: bool,
    runtime_file: Option<PathBuf>,
    data_dir: &Path,
    store: &Path,
    publisher_trust_store: &Path,
) -> std::result::Result<ExitCode, CliFailure> {
    match command {
        SecurityCommand::Scan { workspace } => {
            let project = match connect_engine(runtime_file).await {
                Ok(mut engine) => resolve_workspace(&mut engine, &workspace).await?,
                Err(engine_error) => {
                    let core = Core::open(data_dir).map_err(|error| {
                        CliFailure::Failed(anyhow!(error).context(format!(
                            "could not open Developaa data at {} and no running engine was reachable ({engine_error})",
                            data_dir.display()
                        )))
                    })?;
                    let dashboard = core.dashboard().await;
                    select_workspace(&dashboard.projects, &workspace)?
                }
            };
            let root = Path::new(&project.root_path)
                .canonicalize()
                .map_err(|error| {
                    CliFailure::Failed(anyhow!(
                        "could not resolve project root {}: {error}",
                        project.root_path
                    ))
                })?;
            let collection =
                collect_scan_files(&root).map_err(|error| CliFailure::Failed(anyhow!(error)))?;
            let builtin = scan_builtin(&collection);
            let extensions = scan_security_extensions(
                store,
                publisher_trust_store,
                project.id.as_str(),
                &project.name,
                &collection.root,
                &collection.files,
                collection.truncated,
            );
            let report =
                assemble_security_report(project.id.to_string(), &collection, builtin, extensions);
            if json_output {
                print_json(&report)?;
            } else {
                print_security_report(&report, &project.name);
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn severity_label(severity: SecuritySeverity) -> &'static str {
    match severity {
        SecuritySeverity::Critical => "critical",
        SecuritySeverity::High => "high",
        SecuritySeverity::Medium => "medium",
        SecuritySeverity::Low => "low",
    }
}

fn print_security_report(report: &SecurityScanReport, workspace_name: &str) {
    println!(
        "Security scan: {} ({})",
        workspace_name, report.workspace_id
    );
    println!(
        "Scanned {} file(s); {} finding(s)",
        report.scanned_files,
        report.findings.len()
    );
    let mut gaps = Vec::new();
    if report.truncated {
        gaps.push("results truncated".to_string());
    }
    let failed = report
        .sources
        .iter()
        .filter(|source| source.status == SecuritySourceStatus::Failed)
        .count();
    if failed > 0 {
        gaps.push(format!(
            "{failed} source{} failed",
            if failed == 1 { "" } else { "s" }
        ));
    }
    let skipped = report
        .sources
        .iter()
        .filter(|source| source.status == SecuritySourceStatus::Skipped)
        .count();
    if skipped > 0 {
        gaps.push(format!(
            "{skipped} source{} skipped",
            if skipped == 1 { "" } else { "s" }
        ));
    }
    if gaps.is_empty() {
        println!("Coverage: complete");
    } else {
        println!("Coverage: partial ({})", gaps.join("; "));
    }
    for source in &report.sources {
        let version = source
            .version
            .as_deref()
            .map(|version| format!(" {version}"))
            .unwrap_or_default();
        let message = source
            .message
            .as_deref()
            .map(|message| format!(" - {message}"))
            .unwrap_or_default();
        println!(
            "  {}{}: {} - {} finding(s){}{}",
            source.id,
            version,
            source.status.as_str(),
            source.findings,
            message,
            if source.truncated { " (truncated)" } else { "" }
        );
    }
    if report.findings.is_empty() {
        println!("No findings.");
        return;
    }
    for finding in &report.findings {
        println!(
            "[{}] {} ({}) {}:{}:{}",
            severity_label(finding.severity),
            finding.title,
            finding.rule,
            finding.file,
            finding.line,
            finding.column
        );
        println!("  {}", finding.message);
        if let Some(evidence) = &finding.evidence {
            println!("  evidence: {evidence}");
        }
        println!("  remediation: {}", finding.remediation);
        println!("  source: {}", finding.source);
    }
}

fn print_json<T: Serialize>(value: &T) -> std::result::Result<(), CliFailure> {
    let encoded = serde_json::to_string_pretty(value)
        .map_err(|error| CliFailure::Failed(anyhow!("could not encode JSON output: {error}")))?;
    println!("{encoded}");
    Ok(())
}

async fn resolve_workspace(
    engine: &mut Engine,
    selector: &str,
) -> std::result::Result<ProjectSummary, CliFailure> {
    let projects: Vec<ProjectSummary> = engine.request(method::PROJECT_LIST, json!({})).await?;
    select_workspace(&projects, selector)
}

fn select_workspace(
    projects: &[ProjectSummary],
    selector: &str,
) -> std::result::Result<ProjectSummary, CliFailure> {
    if let Some(project) = projects
        .iter()
        .find(|project| project.id.as_str() == selector)
    {
        return Ok(project.clone());
    }

    let path_matches: Vec<&ProjectSummary> = projects
        .iter()
        .filter(|project| selector_matches_path(selector, &project.root_path))
        .collect();
    if path_matches.len() == 1 {
        return Ok(path_matches[0].clone());
    }
    if path_matches.len() > 1 {
        return Err(CliFailure::NotFound(format!(
            "workspace path '{selector}' matches more than one registered project; use a workspace ID"
        )));
    }

    let name_matches: Vec<&ProjectSummary> = projects
        .iter()
        .filter(|project| project.name.eq_ignore_ascii_case(selector))
        .collect();
    match name_matches.len() {
        1 => Ok(name_matches[0].clone()),
        0 => Err(CliFailure::NotFound(format!(
            "no registered project matches '{selector}'; run `developaa projects` to list workspace IDs"
        ))),
        _ => Err(CliFailure::NotFound(format!(
            "project name '{selector}' is ambiguous; use a workspace ID: {}",
            name_matches
                .iter()
                .map(|project| project.id.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

fn selector_matches_path(selector: &str, root_path: &str) -> bool {
    if developaa_projects::same_path(selector, root_path) {
        return true;
    }
    match (
        std::fs::canonicalize(selector),
        std::fs::canonicalize(root_path),
    ) {
        (Ok(selected), Ok(root)) => {
            developaa_projects::same_path(&selected.to_string_lossy(), &root.to_string_lossy())
        }
        _ => false,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EngineReport {
    server_version: String,
    protocol_version: String,
    uptime_seconds: u64,
    endpoint: String,
    pid: u32,
    started_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusSummary {
    total_projects: usize,
    available_projects: usize,
    unavailable_projects: usize,
    total_errors: usize,
    total_warnings: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    average_health: Option<u8>,
    diagnostics_covered_projects: usize,
    generated_at: String,
}

fn coverage_label(state: DiagnosticCoverageState) -> &'static str {
    match state {
        DiagnosticCoverageState::NotCollected => "not collected",
        DiagnosticCoverageState::Connected => "connected",
        DiagnosticCoverageState::Collected => "recent collection",
        DiagnosticCoverageState::Stale => "stale",
    }
}

fn coverage_description(coverage: &DiagnosticCoverage) -> String {
    let label = coverage_label(coverage.state);
    match (&coverage.source, &coverage.last_published_at) {
        (Some(source), Some(at)) => format!("{label} via {source} at {at}"),
        (None, Some(at)) => format!("{label} at {at}"),
        (Some(source), None) => format!("{label} via {source}"),
        (None, None) => label.to_string(),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusReport {
    engine: EngineReport,
    summary: StatusSummary,
}

async fn status_command(
    engine: &mut Engine,
    json_output: bool,
) -> std::result::Result<(), CliFailure> {
    let pong: Pong = engine.request(method::PING, json!({})).await?;
    let dashboard: DashboardSnapshot = engine.request(method::DASHBOARD_GET, json!({})).await?;
    let available_projects = dashboard
        .projects
        .iter()
        .filter(|project| project.available)
        .count();
    let report = StatusReport {
        engine: EngineReport {
            server_version: engine.initialized.server_version.clone(),
            protocol_version: engine.initialized.protocol_version.clone(),
            uptime_seconds: pong.uptime_seconds,
            endpoint: engine.endpoint.clone(),
            pid: engine.runtime.pid,
            started_at: engine.runtime.started_at.clone(),
        },
        summary: StatusSummary {
            total_projects: dashboard.total_projects,
            available_projects,
            unavailable_projects: dashboard.total_projects.saturating_sub(available_projects),
            total_errors: dashboard.total_errors,
            total_warnings: dashboard.total_warnings,
            average_health: dashboard.average_health,
            diagnostics_covered_projects: dashboard.diagnostics_covered_projects,
            generated_at: dashboard.generated_at.clone(),
        },
    };
    if json_output {
        return print_json(&report);
    }
    println!(
        "Engine: connected (Developaa {}, protocol {})",
        report.engine.server_version, report.engine.protocol_version
    );
    println!("Endpoint: {}", report.engine.endpoint);
    println!(
        "Uptime: {}s (pid {}, started {})",
        report.engine.uptime_seconds, report.engine.pid, report.engine.started_at
    );
    println!(
        "Projects: {} ({} available, {} unavailable)",
        report.summary.total_projects,
        report.summary.available_projects,
        report.summary.unavailable_projects
    );
    match report.summary.average_health {
        Some(average) => println!(
            "Diagnostics: {} errors, {} warnings, average health {}/100 ({} of {} projects with current diagnostics)",
            report.summary.total_errors,
            report.summary.total_warnings,
            average,
            report.summary.diagnostics_covered_projects,
            report.summary.total_projects
        ),
        None => println!(
            "Diagnostics: {} errors, {} warnings, no current health score ({} of {} projects with current diagnostics)",
            report.summary.total_errors,
            report.summary.total_warnings,
            report.summary.diagnostics_covered_projects,
            report.summary.total_projects
        ),
    }
    Ok(())
}

async fn projects_command(
    engine: &mut Engine,
    json_output: bool,
) -> std::result::Result<(), CliFailure> {
    let projects: Vec<ProjectSummary> = engine.request(method::PROJECT_LIST, json!({})).await?;
    if json_output {
        return print_json(&projects);
    }
    if projects.is_empty() {
        println!("No projects registered.");
        return Ok(());
    }
    for project in projects {
        let framework = project
            .framework
            .as_deref()
            .map(|framework| format!(" / {framework}"))
            .unwrap_or_default();
        let branch = project
            .git
            .as_ref()
            .filter(|git| git.is_repository)
            .and_then(|git| git.branch.as_deref())
            .map(|branch| format!("  branch {branch}"))
            .unwrap_or_default();
        let health = match project.analysis.health_score {
            Some(score) => format!("health {score}/100"),
            None => format!(
                "no health score ({})",
                coverage_label(project.diagnostic_coverage.state)
            ),
        };
        let diagnostics = match project.diagnostic_coverage.state {
            DiagnosticCoverageState::NotCollected => "no diagnostics collected".to_string(),
            DiagnosticCoverageState::Stale => format!(
                "stored {} errors, {} warnings (stale)",
                project.analysis.errors, project.analysis.warnings
            ),
            _ => format!(
                "{} errors, {} warnings",
                project.analysis.errors, project.analysis.warnings
            ),
        };
        println!(
            "{}  {}  {}{}  {}  {}  {}  {}{}",
            project.id,
            project.name,
            project.language,
            framework,
            health,
            diagnostics,
            if project.available {
                "available"
            } else {
                "path unavailable"
            },
            project.root_path,
            branch
        );
    }
    Ok(())
}

async fn project_command(
    engine: &mut Engine,
    selector: &str,
    json_output: bool,
) -> std::result::Result<(), CliFailure> {
    let summary = resolve_workspace(engine, selector).await?;
    let snapshot: ProjectSnapshot = engine
        .request(
            method::PROJECT_GET,
            json!({ "workspaceId": summary.id.as_str() }),
        )
        .await?;
    if json_output {
        return print_json(&snapshot);
    }
    let project = &snapshot.project;
    println!("Project: {}", project.name);
    println!("ID: {}", project.id);
    println!("Path: {}", project.root_path);
    println!(
        "Status: {}",
        if project.available {
            "available"
        } else {
            "path unavailable"
        }
    );
    let framework = project
        .framework
        .as_deref()
        .map(|framework| format!(" ({framework})"))
        .unwrap_or_default();
    println!("Language: {}{}", project.language, framework);
    match snapshot.analysis.health_score {
        Some(score) => println!(
            "Health: {}/100  {} errors, {} warnings, {} information, {} hints ({} diagnostics)  coverage: {}",
            score,
            snapshot.analysis.errors,
            snapshot.analysis.warnings,
            snapshot.analysis.information,
            snapshot.analysis.hints,
            snapshot.analysis.total_diagnostics,
            coverage_description(&snapshot.diagnostic_coverage)
        ),
        None =>
            if snapshot.diagnostic_coverage.state == DiagnosticCoverageState::NotCollected {
                println!(
                    "Health: not scored  coverage: {}",
                    coverage_description(&snapshot.diagnostic_coverage)
                );
            } else {
                println!(
                    "Health: not scored  stored {} errors, {} warnings, {} information, {} hints ({} diagnostics)  coverage: {}",
                    snapshot.analysis.errors,
                    snapshot.analysis.warnings,
                    snapshot.analysis.information,
                    snapshot.analysis.hints,
                    snapshot.analysis.total_diagnostics,
                    coverage_description(&snapshot.diagnostic_coverage)
                );
            },
    }
    if let Some(git) = snapshot.git.as_ref().filter(|git| git.is_repository) {
        println!(
            "Git: branch {}  ahead {}, behind {}, staged {}, modified {}, untracked {}, deleted {}, renamed {}",
            git.branch.as_deref().unwrap_or("(detached)"),
            git.ahead,
            git.behind,
            git.staged,
            git.modified,
            git.untracked,
            git.deleted,
            git.renamed
        );
    }
    if let Some(activity) = &snapshot.activity {
        if let Some(active_file) = &activity.active_file {
            println!("Active file: {active_file}");
        }
    }
    println!("Updated: {}", snapshot.updated_at);
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagnosticEntry {
    workspace_id: String,
    project_name: String,
    file: String,
    severity: Severity,
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    message: String,
    line: usize,
    column: usize,
}

async fn diagnostics_command(
    engine: &mut Engine,
    workspace: Option<&str>,
    severity: Option<SeverityFilter>,
    json_output: bool,
) -> std::result::Result<(), CliFailure> {
    let mut entries = Vec::new();
    let snapshots: Vec<ProjectSnapshot> = match workspace {
        Some(selector) => {
            let summary = resolve_workspace(engine, selector).await?;
            let snapshot: ProjectSnapshot = engine
                .request(
                    method::PROJECT_GET,
                    json!({ "workspaceId": summary.id.as_str() }),
                )
                .await?;
            vec![snapshot]
        }
        None => {
            let projects: Vec<ProjectSummary> =
                engine.request(method::PROJECT_LIST, json!({})).await?;
            let mut collected = Vec::with_capacity(projects.len());
            for project in projects {
                let snapshot: ProjectSnapshot = engine
                    .request(
                        method::PROJECT_GET,
                        json!({ "workspaceId": project.id.as_str() }),
                    )
                    .await?;
                collected.push(snapshot);
            }
            collected
        }
    };
    let total_projects = snapshots.len();
    let had_stored_diagnostics = snapshots
        .iter()
        .any(|snapshot| !snapshot.diagnostics.is_empty());
    let coverage_states: Vec<DiagnosticCoverageState> = snapshots
        .iter()
        .map(|snapshot| snapshot.diagnostic_coverage.state)
        .collect();
    for snapshot in snapshots {
        for diagnostic in snapshot.diagnostics {
            if let Some(filter) = severity {
                if !filter.matches(diagnostic.severity) {
                    continue;
                }
            }
            entries.push(DiagnosticEntry {
                workspace_id: snapshot.project.id.to_string(),
                project_name: snapshot.project.name.clone(),
                file: diagnostic.file,
                severity: diagnostic.severity,
                code: diagnostic.code,
                source: diagnostic.source,
                message: diagnostic.message,
                line: diagnostic.line,
                column: diagnostic.column,
            });
        }
    }
    entries.sort_by(|left, right| {
        left.severity
            .cmp(&right.severity)
            .then_with(|| left.project_name.cmp(&right.project_name))
            .then_with(|| left.file.cmp(&right.file))
            .then_with(|| left.line.cmp(&right.line))
            .then_with(|| left.column.cmp(&right.column))
            .then_with(|| left.message.cmp(&right.message))
    });
    if json_output {
        return print_json(&entries);
    }
    if entries.is_empty() {
        if had_stored_diagnostics {
            println!("No diagnostics match this filter.");
            return Ok(());
        }
        if total_projects == 0 {
            println!("No projects registered.");
            return Ok(());
        }
        let current = coverage_states
            .iter()
            .filter(|state| {
                matches!(
                    state,
                    DiagnosticCoverageState::Connected | DiagnosticCoverageState::Collected
                )
            })
            .count();
        let stale = coverage_states
            .iter()
            .filter(|state| **state == DiagnosticCoverageState::Stale)
            .count();
        if current == 0 {
            if stale > 0 {
                println!(
                    "No current diagnostics. Stored diagnostics are stale for {stale} of {total_projects} projects; reconnect an editor."
                );
            } else {
                println!(
                    "No diagnostics collected yet. Connect an editor connector to publish diagnostics."
                );
            }
        } else if current < total_projects {
            println!(
                "No diagnostics reported for {current} of {total_projects} projects with current diagnostics; {} projects are stale or not collected.",
                total_projects - current
            );
        } else {
            println!(
                "No diagnostics reported. Current diagnostics were collected for {total_projects} of {total_projects} projects."
            );
        }
        return Ok(());
    }
    for entry in entries {
        let code = entry
            .code
            .as_deref()
            .map(|code| format!(" [{code}]"))
            .unwrap_or_default();
        println!(
            "{}  {}  {}:{}:{}  {}{}",
            entry.severity.as_str(),
            entry.project_name,
            entry.file,
            entry.line,
            entry.column,
            entry.message,
            code
        );
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DependenciesReport {
    workspace_id: String,
    project_name: String,
    inventory: DependencyInventory,
    #[serde(skip_serializing_if = "Option::is_none")]
    installed: Option<InstalledReport>,
}

async fn dependencies_command(
    engine: &mut Engine,
    selector: &str,
    include_installed: bool,
    json_output: bool,
) -> std::result::Result<(), CliFailure> {
    let summary = resolve_workspace(engine, selector).await?;
    let workspace_id = summary.id.as_str().to_string();
    let inventory: DependencyInventory = engine
        .request(
            method::DEPENDENCIES_GET,
            json!({ "workspaceId": workspace_id }),
        )
        .await?;
    let installed: Option<InstalledReport> = if include_installed {
        Some(
            engine
                .request(
                    method::DEPENDENCIES_INSTALLED,
                    json!({ "workspaceId": workspace_id }),
                )
                .await?,
        )
    } else {
        None
    };
    let report = DependenciesReport {
        workspace_id,
        project_name: summary.name.clone(),
        inventory,
        installed,
    };
    if json_output {
        return print_json(&report);
    }
    println!("Project: {} ({})", report.project_name, report.workspace_id);
    println!("Manifests: {}", join_or_none(&report.inventory.manifests));
    println!(
        "Coverage: root only; checked ecosystems: {}; skipped ecosystems: {}; skipped scopes: {}",
        join_or_none(&report.inventory.coverage.checked_ecosystems),
        join_or_none(&report.inventory.coverage.skipped_ecosystems),
        join_or_none(&report.inventory.coverage.skipped_scopes)
    );
    if report.inventory.dependencies.is_empty() {
        println!("Declared dependencies: none");
    } else {
        println!("Declared dependencies:");
        for dependency in &report.inventory.dependencies {
            println!(
                "  {} {} {} ({})",
                dependency.kind.as_str(),
                dependency.name,
                dependency.requirement,
                dependency.manifest
            );
        }
    }
    if report.inventory.locked.is_empty() {
        println!("Resolved versions: none");
    } else {
        println!("Resolved versions:");
        for entry in &report.inventory.locked {
            let mut tags = vec![if entry.direct { "direct" } else { "transitive" }];
            if entry.local {
                tags.push("local");
            }
            let scope = entry
                .scope
                .map(|scope| format!(" {}", scope.as_str()))
                .unwrap_or_default();
            println!(
                "  {} {} {}{} ({})",
                tags.join("/"),
                entry.name,
                entry.version,
                scope,
                entry.source
            );
        }
    }
    if !report.inventory.lockfiles.is_empty() {
        println!("Lockfiles:");
        for lockfile in &report.inventory.lockfiles {
            let note = lockfile
                .note
                .as_deref()
                .map(|note| format!(" — {note}"))
                .unwrap_or_default();
            println!(
                "  {} ({}, {} packages{}){}",
                lockfile.path,
                lockfile.ecosystem,
                lockfile.packages,
                if lockfile.truncated {
                    ", truncated"
                } else {
                    ""
                },
                note
            );
        }
    }
    if report.inventory.truncated {
        println!("Inventory truncated at a safety limit.");
    }
    if let Some(installed) = &report.installed {
        println!(
            "Installed state (local npm metadata only; Cargo, Python, and Composer installed state and declared-range compatibility are not checked):"
        );
        if installed.packages.is_empty() {
            println!("  No direct npm packages were checked.");
        }
        for package in &installed.packages {
            let installed_version = package
                .installed_version
                .as_deref()
                .map(|version| format!(" (installed {version})"))
                .unwrap_or_default();
            println!(
                "  {} {} {}{} ({})",
                installed_status_label(package.status),
                package.name,
                package.resolved_version,
                installed_version,
                package.source
            );
        }
        println!(
            "  Checked {} package(s), skipped {} direct entry/entries{}",
            installed.checked_packages,
            installed.skipped_packages,
            if installed.truncated {
                ", truncated"
            } else {
                ""
            }
        );
    }
    Ok(())
}

fn installed_status_label(status: developaa_core::installed::InstalledStatus) -> &'static str {
    match status {
        developaa_core::installed::InstalledStatus::Match => "match",
        developaa_core::installed::InstalledStatus::Mismatch => "mismatch",
        developaa_core::installed::InstalledStatus::Missing => "missing",
        developaa_core::installed::InstalledStatus::Unverified => "unverified",
    }
}

fn join_or_none(items: &[String]) -> String {
    if items.is_empty() {
        "none".to_string()
    } else {
        items.join(", ")
    }
}

async fn ports_command(
    engine: &mut Engine,
    json_output: bool,
) -> std::result::Result<(), CliFailure> {
    let ports: Vec<ListeningPort> = engine.request(method::PORTS_LIST, json!({})).await?;
    if json_output {
        return print_json(&ports);
    }
    if ports.is_empty() {
        println!("No local TCP listeners reported.");
        return Ok(());
    }
    for port in ports {
        println!(
            "{}\t{}\t{}\t{}",
            port.port,
            port.address,
            port.pid
                .map(|pid| pid.to_string())
                .unwrap_or_else(|| "-".to_string()),
            port.process.as_deref().unwrap_or("-")
        );
    }
    Ok(())
}

async fn environment_command(
    engine: &mut Engine,
    selector: &str,
    json_output: bool,
) -> std::result::Result<(), CliFailure> {
    let summary = resolve_workspace(engine, selector).await?;
    let snapshot: EnvironmentSnapshot = engine
        .request(
            method::ENVIRONMENT_INSPECT,
            json!({ "workspaceId": summary.id.as_str() }),
        )
        .await?;
    if json_output {
        return print_json(&snapshot);
    }
    println!("Project: {} ({})", summary.name, summary.id);
    println!("Tools:");
    for tool in &snapshot.tools {
        match &tool.version {
            Some(version) => println!("  {}: {}", tool.name, version),
            None => println!("  {}: unavailable", tool.name),
        }
    }
    if snapshot.requirements.is_empty() {
        println!("Requirements: none declared");
    } else {
        println!("Requirements:");
        for requirement in &snapshot.requirements {
            let actual = requirement
                .actual
                .as_deref()
                .map(|actual| format!(" (actual {actual})"))
                .unwrap_or_default();
            println!(
                "  {} {} {}{} [{}]",
                requirement_status_label(requirement.status),
                requirement.tool,
                requirement.expected,
                actual,
                requirement.source
            );
            if !requirement.guidance.is_empty() {
                println!("    {}", requirement.guidance);
            }
        }
    }
    if snapshot.scripts.is_empty() {
        println!("Scripts: none declared");
    } else {
        println!("Scripts:");
        for script in &snapshot.scripts {
            println!("  {}: {}", script.name, script.command);
        }
    }
    println!("Manifests: {}", join_or_none(&snapshot.manifests));
    Ok(())
}

fn requirement_status_label(
    status: developaa_environment::environment::RequirementStatus,
) -> &'static str {
    use developaa_environment::environment::RequirementStatus;
    match status {
        RequirementStatus::Satisfied => "satisfied",
        RequirementStatus::Missing => "missing",
        RequirementStatus::Mismatch => "mismatch",
        RequirementStatus::Unknown => "unknown",
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ApiReport {
    workspace_id: String,
    project_name: String,
    #[serde(flatten)]
    state: ApiWorkspaceState,
}

fn sanitized_api_state(mut state: ApiWorkspaceState) -> ApiWorkspaceState {
    for environment in &mut state.environments {
        for variable in &mut environment.variables {
            if variable.secret {
                variable.value = None;
            }
        }
    }
    for entry in &mut state.history {
        entry.url = redact_url(&entry.url, &[]);
        if let Some(error) = &entry.error {
            entry.error = Some(redact_api_error(error, &[]));
        }
    }
    state
}

async fn api_command(
    engine: &mut Engine,
    selector: &str,
    json_output: bool,
) -> std::result::Result<(), CliFailure> {
    let summary = resolve_workspace(engine, selector).await?;
    let state: ApiWorkspaceState = engine
        .request(
            method::API_GET,
            json!({ "workspaceId": summary.id.as_str() }),
        )
        .await?;
    let report = ApiReport {
        workspace_id: summary.id.to_string(),
        project_name: summary.name,
        state: sanitized_api_state(state),
    };
    if json_output {
        return print_json(&report);
    }
    print!("{}", render_api_report(&report));
    Ok(())
}

fn render_api_report(report: &ApiReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Project: {} ({})",
        report.project_name, report.workspace_id
    );
    if report.state.collections.is_empty() {
        let _ = writeln!(out, "Collections: none");
    } else {
        let _ = writeln!(out, "Collections: {}", report.state.collections.len());
        for collection in &report.state.collections {
            let requests: usize = collection.folders.iter().map(|f| f.requests.len()).sum();
            let _ = writeln!(
                out,
                "  {} ({}) - {} folder(s), {} request(s)",
                collection.name,
                collection.id,
                collection.folders.len(),
                requests
            );
            for folder in &collection.folders {
                let _ = writeln!(
                    out,
                    "    {} ({}) - {} request(s)",
                    folder.name,
                    folder.id,
                    folder.requests.len()
                );
                for request in &folder.requests {
                    let _ = writeln!(
                        out,
                        "      {} {} - {}",
                        request.request.method, request.request.url, request.name
                    );
                }
            }
        }
    }
    if report.state.environments.is_empty() {
        let _ = writeln!(out, "Environments: none");
    } else {
        let _ = writeln!(out, "Environments: {}", report.state.environments.len());
        for environment in &report.state.environments {
            let _ = writeln!(out, "  {} ({})", environment.name, environment.id);
            if environment.variables.is_empty() {
                let _ = writeln!(out, "    (no variables)");
            }
            for variable in &environment.variables {
                if variable.secret {
                    let _ = writeln!(
                        out,
                        "    {} (secret; value in OS credential store)",
                        variable.name
                    );
                } else if let Some(value) = &variable.value {
                    let _ = writeln!(out, "    {}={value}", variable.name);
                } else {
                    let _ = writeln!(out, "    {} (empty)", variable.name);
                }
            }
        }
    }
    if report.state.history.is_empty() {
        let _ = writeln!(out, "Request history: none");
    } else {
        let _ = writeln!(out, "Request history: {}", report.state.history.len());
        for entry in &report.state.history {
            let mut context = Vec::new();
            if let Some(name) = &entry.request_name {
                context.push(name.clone());
            }
            if let Some(name) = &entry.environment_name {
                context.push(name.clone());
            }
            let context = if context.is_empty() {
                String::new()
            } else {
                format!(" ({})", context.join("; "))
            };
            let timing = entry
                .duration_ms
                .map(|duration| format!(" in {duration}ms"))
                .unwrap_or_default();
            let outcome = if let Some(error) = &entry.error {
                format!("error: {error}")
            } else if let Some(status) = entry.status {
                match entry
                    .status_text
                    .as_deref()
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                {
                    Some(text) => format!("{status} {text}"),
                    None => status.to_string(),
                }
            } else {
                "no response".to_string()
            };
            let _ = writeln!(
                out,
                "  {} {}{timing} - {outcome}{context}",
                entry.method, entry.url
            );
        }
    }
    out
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DatabaseReport {
    workspace_id: String,
    project_name: String,
    #[serde(flatten)]
    state: DatabaseWorkspaceState,
}

fn sanitized_database_state(mut state: DatabaseWorkspaceState) -> DatabaseWorkspaceState {
    for entry in &mut state.history {
        if let Some(error) = &entry.error {
            entry.error = Some(redact_database_error(error, &[]));
        }
    }
    state
}

async fn database_command(
    engine: &mut Engine,
    selector: &str,
    json_output: bool,
) -> std::result::Result<(), CliFailure> {
    let summary = resolve_workspace(engine, selector).await?;
    let state: DatabaseWorkspaceState = engine
        .request(
            method::DATABASE_GET,
            json!({ "workspaceId": summary.id.as_str() }),
        )
        .await?;
    let report = DatabaseReport {
        workspace_id: summary.id.to_string(),
        project_name: summary.name,
        state: sanitized_database_state(state),
    };
    if json_output {
        return print_json(&report);
    }
    print!("{}", render_database_report(&report));
    Ok(())
}

fn render_database_report(report: &DatabaseReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Project: {} ({})",
        report.project_name, report.workspace_id
    );
    if report.state.profiles.is_empty() {
        let _ = writeln!(out, "Profiles: none");
    } else {
        let _ = writeln!(out, "Profiles: {}", report.state.profiles.len());
        for profile in &report.state.profiles {
            let _ = writeln!(
                out,
                "  {} ({}) - {} - {}",
                profile.name,
                profile.id,
                profile.driver.as_str(),
                profile.url
            );
        }
    }
    if report.state.history.is_empty() {
        let _ = writeln!(out, "Query history: none");
    } else {
        let _ = writeln!(out, "Query history: {}", report.state.history.len());
        for entry in &report.state.history {
            let status = match entry.status {
                DatabaseHistoryStatus::Succeeded => "succeeded",
                DatabaseHistoryStatus::Failed => "failed",
                DatabaseHistoryStatus::Cancelled => "cancelled",
            };
            let mut details = vec![entry.driver.as_str().to_string()];
            if let Some(duration) = entry.duration_ms {
                details.push(format!("{duration}ms"));
            }
            if let Some(rows) = entry.row_count {
                details.push(format!("{rows} row(s)"));
            }
            let _ = writeln!(
                out,
                "  [{status}] {} - {} ({})",
                entry.profile_name,
                entry.recorded_at,
                details.join(", ")
            );
            for line in entry.query.lines() {
                let _ = writeln!(out, "    {line}");
            }
            if let Some(error) = &entry.error {
                let _ = writeln!(out, "    error: {error}");
            }
        }
    }
    out
}

async fn services_command(
    engine: &mut Engine,
    json_output: bool,
) -> std::result::Result<(), CliFailure> {
    let services: Vec<ManagedServiceInfo> =
        engine.request(method::SERVICES_LIST, json!({})).await?;
    if json_output {
        return print_json(&services);
    }
    print!("{}", render_services(&services));
    Ok(())
}

fn render_services(services: &[ManagedServiceInfo]) -> String {
    if services.is_empty() {
        return "No managed services reported.\n".to_string();
    }
    let mut out = String::new();
    for service in services {
        let state = match service.state {
            ManagedServiceState::Running => "running",
            ManagedServiceState::Orphaned => "orphaned",
        };
        let _ = writeln!(
            out,
            "{}\t{}\t{}\t{}\t{}",
            service.pid, state, service.workspace_id, service.script, service.started_at
        );
    }
    out
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenReport {
    workspace_id: String,
    project_name: String,
    path: String,
}

async fn open_command(
    engine: &mut Engine,
    selector: &str,
    json_output: bool,
) -> std::result::Result<(), CliFailure> {
    let summary = resolve_workspace(engine, selector).await?;
    let path = Path::new(&summary.root_path);
    if !path.is_dir() {
        return Err(CliFailure::Failed(anyhow!(
            "project path {} is unavailable; restore the folder before opening it",
            summary.root_path
        )));
    }
    launch_file_manager(path).map_err(|error| {
        CliFailure::Failed(anyhow!(
            "could not open {} in the local file manager: {error}",
            summary.root_path
        ))
    })?;
    let report = OpenReport {
        workspace_id: summary.id.to_string(),
        project_name: summary.name,
        path: summary.root_path,
    };
    if json_output {
        return print_json(&report);
    }
    println!("Opened {} in the local system file manager.", report.path);
    Ok(())
}

fn launch_file_manager(path: &Path) -> io::Result<()> {
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = ProcessCommand::new("explorer.exe");
        command.arg(path);
        command
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = ProcessCommand::new("open");
        command.arg(path);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = ProcessCommand::new("xdg-open");
        command.arg(path);
        command
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos", unix)))]
    {
        let _ = path;
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "opening a file manager is not supported on this platform",
        ));
    }
    #[cfg(any(target_os = "windows", target_os = "macos", unix))]
    {
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DoctorCheck {
    name: &'static str,
    status: &'static str,
    detail: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DoctorReport {
    status: &'static str,
    checks: Vec<DoctorCheck>,
}

async fn doctor_command(
    runtime_file: Option<PathBuf>,
    json_output: bool,
) -> std::result::Result<ExitCode, CliFailure> {
    let mut engine = connect_engine(runtime_file).await?;
    let mut checks = Vec::new();

    let ping: Pong = engine.request(method::PING, json!({})).await?;
    checks.push(DoctorCheck {
        name: "engine",
        status: "ok",
        detail: format!(
            "connected to Developaa {} at {} (uptime {}s)",
            ping.version, engine.endpoint, ping.uptime_seconds
        ),
    });

    let runtime_matches = engine.runtime.protocol_version == engine.initialized.protocol_version
        && engine.runtime.server_version == engine.initialized.server_version;
    checks.push(if runtime_matches {
        DoctorCheck {
            name: "runtime",
            status: "ok",
            detail: format!(
                "runtime handshake matches the running engine (pid {})",
                engine.runtime.pid
            ),
        }
    } else {
        DoctorCheck {
            name: "runtime",
            status: "failed",
            detail: format!(
                "runtime handshake reports server {} protocol {}, engine reports server {} protocol {}; it may be stale",
                engine.runtime.server_version,
                engine.runtime.protocol_version,
                engine.initialized.server_version,
                engine.initialized.protocol_version
            ),
        }
    });

    let protocol_matches = engine.initialized.protocol_version == PROTOCOL_VERSION;
    checks.push(if protocol_matches {
        DoctorCheck {
            name: "protocol",
            status: "ok",
            detail: format!(
                "protocol {} is compatible with this CLI",
                engine.initialized.protocol_version
            ),
        }
    } else {
        DoctorCheck {
            name: "protocol",
            status: "failed",
            detail: format!(
                "engine protocol {} does not match CLI protocol {}",
                engine.initialized.protocol_version, PROTOCOL_VERSION
            ),
        }
    });

    let projects: Vec<ProjectSummary> = engine.request(method::PROJECT_LIST, json!({})).await?;
    let unavailable: Vec<&ProjectSummary> = projects
        .iter()
        .filter(|project| !project.available)
        .collect();
    checks.push(if unavailable.is_empty() {
        DoctorCheck {
            name: "projects",
            status: "ok",
            detail: format!("{} registered project(s) available", projects.len()),
        }
    } else {
        DoctorCheck {
            name: "projects",
            status: "warning",
            detail: format!(
                "{} of {} project path(s) unavailable: {}",
                unavailable.len(),
                projects.len(),
                unavailable
                    .iter()
                    .map(|project| project.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    });

    let tools: Vec<EnvironmentTool> = engine.request(method::ENVIRONMENT_TOOLS, json!({})).await?;
    let missing: Vec<&EnvironmentTool> = tools.iter().filter(|tool| !tool.available).collect();
    checks.push(if missing.is_empty() {
        DoctorCheck {
            name: "tools",
            status: "ok",
            detail: format!("all {} default tools are available", tools.len()),
        }
    } else {
        DoctorCheck {
            name: "tools",
            status: "warning",
            detail: format!(
                "{}/{} default tools available; missing: {}",
                tools.len() - missing.len(),
                tools.len(),
                missing
                    .iter()
                    .map(|tool| tool.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    });

    match engine
        .request::<Vec<ListeningPort>>(method::PORTS_LIST, json!({}))
        .await
    {
        Ok(ports) => checks.push(DoctorCheck {
            name: "ports",
            status: "ok",
            detail: format!("{} local TCP listener(s) reported", ports.len()),
        }),
        Err(error) => checks.push(DoctorCheck {
            name: "ports",
            status: "warning",
            detail: format!("listener inspection unavailable: {error}"),
        }),
    }

    let status = if checks.iter().any(|check| check.status == "failed") {
        "failed"
    } else if checks.iter().any(|check| check.status == "warning") {
        "warning"
    } else {
        "ok"
    };
    let report = DoctorReport { status, checks };
    if json_output {
        print_json(&report)?;
    } else {
        println!("Overall: {}", report.status);
        for check in &report.checks {
            println!("[{}] {}: {}", check.status, check.name, check.detail);
        }
    }
    Ok(if status == "failed" {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

async fn run_plugin_command(
    command: PluginCommand,
    store: &std::path::Path,
    publisher_trust_store: &std::path::Path,
    data_dir: &std::path::Path,
) -> Result<()> {
    match command {
        PluginCommand::New {
            id,
            name,
            destination,
            publisher,
            publisher_id,
        } => scaffold_plugin(
            &id,
            &name,
            &publisher,
            publisher_id.as_deref(),
            &destination,
        )?,
        PluginCommand::Build { directory, output } => {
            let package = build_plugin(&directory, output.as_deref())?;
            println!("Built {}", package.display());
        }
        PluginCommand::Pack {
            source_directory,
            output_package,
        } => {
            let package =
                pack_directory(&source_directory, &output_package).with_context(|| {
                    format!(
                        "could not package plugin from {}",
                        source_directory.display()
                    )
                })?;
            println!(
                "Created {} {} at {}",
                package.manifest.id,
                package.manifest.version,
                package.archive_path.display()
            );
        }
        PluginCommand::Validate { package } => {
            let validated = validate_package(&package)
                .with_context(|| format!("could not validate {}", package.display()))?;
            println!("{}", serde_json::to_string_pretty(&validated.manifest)?);
            print_signature_status(&validated, publisher_trust_store)?;
        }
        PluginCommand::Keygen { output } => {
            let key = create_developer_key(&output)
                .with_context(|| format!("could not create developer key {}", output.display()))?;
            println!("Created developer key {}", output.display());
            println!("Key ID: {}", key.key_id);
            println!("Public key: {}", key.public_key);
            println!("The private key is not encrypted. Keep this file local and back it up.");
        }
        PluginCommand::Sign {
            package,
            key,
            output,
        } => {
            let output = output.unwrap_or_else(|| {
                let stem = package
                    .file_stem()
                    .and_then(|value| value.to_str())
                    .unwrap_or("plugin");
                package.with_file_name(format!("{stem}-signed.dap"))
            });
            let (signature, destination) = sign_package(&package, &key, &output)
                .with_context(|| format!("could not sign {}", package.display()))?;
            println!(
                "Signed {} with {} at {}",
                package.display(),
                signature.key_id,
                destination.display()
            );
            println!(
                "Signature verifies the manifest and declared file hashes, not publisher identity."
            );
        }
        PluginCommand::TrustSigner { package } => {
            let validated = validate_package(&package)
                .with_context(|| format!("could not validate {}", package.display()))?;
            if validated.signature.is_none() {
                bail!("trusting a signer requires a signed package; run `plugin sign` first");
            }
            match trust_plugin_signer(&package, store) {
                Ok(pinned) => {
                    record_audit(
                        store,
                        "trust-signer",
                        &validated.manifest,
                        "success",
                        Some(format!("pinned signer {}", pinned.key_id)),
                    )?;
                    println!("Pinned signer {} for {}", pinned.key_id, pinned.plugin_id);
                    println!(
                        "Future installs and updates for this plugin must be signed by {}. Re-run `plugin trust-signer` only to trust a replacement key you intend to use.",
                        pinned.key_id
                    );
                    println!("This is a local key pin, not publisher identity verification.");
                }
                Err(error) => {
                    record_audit(
                        store,
                        "trust-signer",
                        &validated.manifest,
                        "failed",
                        Some(error.to_string()),
                    )?;
                    return Err(anyhow::anyhow!(error.to_string()).context(format!(
                        "could not pin signer for plugin {}",
                        validated.manifest.id
                    )));
                }
            }
        }
        PluginCommand::PublisherTrust { command } => {
            run_publisher_trust_command(command, store, publisher_trust_store)?
        }
        PluginCommand::Install { package, yes } => {
            let validated = validate_package(&package)
                .with_context(|| format!("could not validate {}", package.display()))?;
            if let Err(error) = print_install_review(&validated, publisher_trust_store) {
                record_audit(
                    store,
                    "install",
                    &validated.manifest,
                    "failed",
                    Some(error.to_string()),
                )?;
                return Err(error);
            }
            if !yes && !confirm("Install this local plugin?")? {
                bail!("installation cancelled");
            }
            let grants = all_requested_grants(&validated.manifest);
            match install_package_with_grants_and_trust(
                &package,
                store,
                publisher_trust_store,
                grants,
            ) {
                Ok(installed) => {
                    record_audit(store, "install", &validated.manifest, "success", None)?;
                    println!(
                        "Installed {} {} at {}",
                        validated.manifest.id,
                        validated.manifest.version,
                        installed.display()
                    );
                }
                Err(error) => {
                    record_audit(
                        store,
                        "install",
                        &validated.manifest,
                        "failed",
                        Some(error.to_string()),
                    )?;
                    return Err(anyhow::anyhow!(error.to_string()).context(format!(
                        "could not install plugin {}",
                        validated.manifest.id
                    )));
                }
            }
        }
        PluginCommand::Update { package, yes } => {
            let validated = validate_package(&package)
                .with_context(|| format!("could not validate {}", package.display()))?;
            if validated.signature.is_none() {
                bail!("updates require a signed package; run `plugin sign` first");
            }
            let plugin_id = &validated.manifest.id;
            let active = active_or_latest_version(store, plugin_id)?;
            let Some(active) = active else {
                bail!(
                    "plugin {plugin_id} is not installed; use `plugin install` for the first version"
                );
            };
            let next = semver::Version::parse(&validated.manifest.version)
                .with_context(|| "update package has an invalid version")?;
            let current = semver::Version::parse(&active)
                .with_context(|| format!("active version {active} is not valid SemVer"))?;
            if next <= current {
                bail!(
                    "update version {} must be newer than active version {active}; use `plugin rollback` to activate an older installed version",
                    validated.manifest.version
                );
            }
            if let Err(error) = print_install_review(&validated, publisher_trust_store) {
                record_audit(
                    store,
                    "update",
                    &validated.manifest,
                    "failed",
                    Some(error.to_string()),
                )?;
                return Err(error);
            }
            let active_path = find_installed(store, plugin_id, &active)?;
            let previous_package = validate_installed_package(&active_path)
                .with_context(|| format!("active plugin {plugin_id} {active} is invalid"))?;
            let previous_permissions = read_permissions(&active_path)
                .context("could not read saved plugin permission grants")?;
            let plan = plan_update_grants(
                &previous_package.manifest,
                &previous_permissions.granted_capabilities,
                &validated.manifest,
            );
            if !plan.declined_capabilities.is_empty() {
                println!(
                    "Previously declined permissions remain declined: {}",
                    plan.declined_capabilities
                        .iter()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            let approved = if plan.new_capabilities.is_empty() {
                yes || confirm("Install this signed update as the active version?")?
            } else {
                println!("New permissions requested by this version:");
                for capability in &plan.new_capabilities {
                    let reason = validated
                        .manifest
                        .capabilities
                        .iter()
                        .find(|request| &request.id == capability)
                        .and_then(|request| request.reason.as_deref())
                        .unwrap_or("no reason supplied");
                    println!("  {capability} — {reason}");
                }
                yes || confirm("Approve these additional permissions and install the update?")?
            };
            if !approved {
                bail!("update cancelled");
            }
            let mut grants = plan.grants;
            grants.extend(plan.new_capabilities);
            match install_package_with_grants_and_trust(
                &package,
                store,
                publisher_trust_store,
                grants,
            ) {
                Ok(installed) => {
                    record_audit(store, "update", &validated.manifest, "success", None)?;
                    println!(
                        "Updated {} from {} to {} at {}",
                        validated.manifest.id,
                        active,
                        validated.manifest.version,
                        installed.display()
                    );
                }
                Err(error) => {
                    record_audit(
                        store,
                        "update",
                        &validated.manifest,
                        "failed",
                        Some(error.to_string()),
                    )?;
                    return Err(anyhow::anyhow!(error.to_string())
                        .context(format!("could not update plugin {}", validated.manifest.id)));
                }
            }
        }
        PluginCommand::Rollback { id, to } => {
            let target = match to {
                Some(version) => version,
                None => {
                    let active = active_or_latest_version(store, &id)?;
                    let mut candidates = installed_plugin_versions(store, &id)?;
                    candidates.reverse();
                    candidates
                        .into_iter()
                        .find(|version| active.as_deref() != Some(version.as_str()))
                        .ok_or_else(|| {
                            anyhow::anyhow!(
                                "no other installed version is available to roll back to"
                            )
                        })?
                }
            };
            let installed = find_installed(store, &id, &target)?;
            let package = validate_installed_package(&installed)
                .with_context(|| format!("installed plugin {id} {target} is invalid"))?;
            if let Err(error) = verify_publisher_for_execution(
                publisher_trust_store,
                &package.manifest,
                package.signature.as_ref(),
            ) {
                record_audit(
                    store,
                    "rollback",
                    &package.manifest,
                    "failed",
                    Some(error.to_string()),
                )?;
                return Err(anyhow::anyhow!(error.to_string()).context(format!(
                    "publisher trust rejected rollback of plugin {id} to {target}"
                )));
            }
            set_active_version(store, &id, &target)?;
            set_plugin_enabled(&installed, store, true)?;
            record_audit(
                store,
                "rollback",
                &package.manifest,
                "success",
                Some(format!("activated version {target}")),
            )?;
            println!("Rolled back {id} to {target} and made it the active version");
        }
        PluginCommand::List => {
            let installed = list_installed(store)
                .with_context(|| format!("could not list plugins in {}", store.display()))?;
            if installed.is_empty() {
                println!("No plugins installed.");
            }
            for path in installed {
                let manifest: PluginManifest = serde_json::from_slice(
                    &std::fs::read(path.join("manifest.json"))
                        .with_context(|| format!("could not read {}", path.display()))?,
                )
                .with_context(|| format!("invalid installed manifest at {}", path.display()))?;
                let grants = read_permissions(&path)
                    .with_context(|| format!("invalid permission record at {}", path.display()))?
                    .granted_capabilities;
                let package = validate_installed_package(&path).with_context(|| {
                    format!("installed plugin at {} is invalid", path.display())
                })?;
                let publisher_trust = publisher_trust_status(
                    publisher_trust_store,
                    &package.manifest,
                    package.signature.as_ref(),
                )
                .context("could not evaluate local publisher trust")?;
                println!(
                    "{} {}  {}  {}  signed: {}  publisher trust: {}  grants: {}",
                    manifest.id,
                    manifest.version,
                    if is_plugin_active(&path, store)? {
                        "active"
                    } else {
                        "inactive"
                    },
                    if is_plugin_enabled(&path, store)? {
                        "enabled"
                    } else {
                        "disabled"
                    },
                    if package.signature.is_some() {
                        "yes"
                    } else {
                        "no"
                    },
                    publisher_trust_state_label(publisher_trust.state),
                    if grants.is_empty() {
                        "none".to_string()
                    } else {
                        grants.into_iter().collect::<Vec<_>>().join(", ")
                    }
                );
            }
        }
        PluginCommand::Run { id, version } => {
            let version = match version {
                Some(version) => version,
                None => active_or_latest_version(store, &id)?.ok_or_else(|| {
                    anyhow::anyhow!("plugin {id} has no active version; pass a version explicitly")
                })?,
            };
            let installed_path = find_installed(store, &id, &version)?;
            let package = validate_installed_package(&installed_path)
                .with_context(|| format!("installed plugin {id} {version} is invalid"))?;
            if let Err(error) = verify_publisher_for_execution(
                publisher_trust_store,
                &package.manifest,
                package.signature.as_ref(),
            ) {
                record_audit(
                    store,
                    "run",
                    &package.manifest,
                    "failed",
                    Some(error.to_string()),
                )?;
                return Err(anyhow::anyhow!(error.to_string()).context(format!(
                    "publisher trust rejected running plugin {id} {version}"
                )));
            }
            let permissions = read_permissions(&installed_path)
                .context("could not read saved plugin permission grants")?;
            verify_grants(&package.manifest, &permissions)?;
            if !is_plugin_enabled(&installed_path, store)? {
                record_audit(
                    store,
                    "run",
                    &package.manifest,
                    "failed",
                    Some("plugin is disabled".into()),
                )?;
                bail!("plugin {id} {version} is disabled");
            }
            let core = Core::open(data_dir).with_context(|| {
                format!("could not open Developaa data at {}", data_dir.display())
            })?;
            let payloads = plugin_payloads(&core).await?;
            let notification_plugin = package.manifest.id.clone();
            let result = invoke_installed_isolated(
                store,
                &package,
                &permissions,
                true,
                payloads,
                move |title, message| {
                    eprintln!("[{notification_plugin}] {title}: {message}");
                    Ok(())
                },
            )
            .map_err(|error| anyhow::anyhow!(error.to_string()));
            match result {
                Ok(output) => {
                    record_audit(store, "run", &package.manifest, "success", None)?;
                    println!("{output}");
                }
                Err(error) => {
                    record_audit(
                        store,
                        "run",
                        &package.manifest,
                        "failed",
                        Some(error.to_string()),
                    )?;
                    return Err(error);
                }
            }
        }
        PluginCommand::Enable { id, version } => {
            let installed = find_installed(store, &id, &version)?;
            let package = validate_installed_package(&installed)?;
            set_plugin_enabled(&installed, store, true)?;
            record_audit(
                store,
                "enable",
                &package.manifest,
                "success",
                Some(format!("enabled version {version}")),
            )?;
            println!("Enabled {id} {version}");
        }
        PluginCommand::Disable { id, version } => {
            let installed = find_installed(store, &id, &version)?;
            let package = validate_installed_package(&installed)?;
            set_plugin_enabled(&installed, store, false)?;
            record_audit(
                store,
                "disable",
                &package.manifest,
                "success",
                Some(format!("disabled version {version}")),
            )?;
            println!("Disabled {id} {version}");
        }
        PluginCommand::Uninstall { id, version, yes } => {
            let installed = find_installed(store, &id, &version)?;
            // Removal must remain possible when an installed package is corrupt.
            let package = validate_installed_package(&installed).ok();
            if !yes && !confirm(&format!("Remove {id} {version} and its grants?"))? {
                bail!("uninstall cancelled");
            }
            uninstall_package(&installed, store)
                .with_context(|| format!("could not remove plugin {id} {version}"))?;
            if let Some(package) = package {
                record_audit(
                    store,
                    "uninstall",
                    &package.manifest,
                    "success",
                    Some(format!("removed version {version}")),
                )?;
            }
            println!("Removed {id} {version}");
        }
        PluginCommand::Audit { limit, export } => {
            let limit = limit.clamp(1, 1_000);
            let events = read_audit_log(store, limit).with_context(|| {
                format!("could not read plugin audit log in {}", store.display())
            })?;
            if let Some(path) = export {
                let mut output = Vec::new();
                for event in &events {
                    output.extend_from_slice(&serde_json::to_vec(event)?);
                    output.push(b'\n');
                }
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&path, output)
                    .with_context(|| format!("could not export audit log to {}", path.display()))?;
                println!("Exported {} events to {}", events.len(), path.display());
            } else if events.is_empty() {
                println!("No plugin audit events recorded.");
                println!("Audit log: {}", audit_log_path(store)?.display());
            } else {
                for event in events {
                    println!(
                        "{}  {}  {}  {} {}  {}{}",
                        event.timestamp,
                        event.action,
                        event.outcome,
                        event.plugin_id,
                        event.version,
                        event.publisher,
                        event
                            .detail
                            .as_deref()
                            .map(|detail| format!("  {detail}"))
                            .unwrap_or_default()
                    );
                }
            }
        }
    }
    Ok(())
}

fn publisher_trust_state_label(state: PublisherTrustState) -> &'static str {
    match state {
        PublisherTrustState::Verified => "verified",
        PublisherTrustState::Unverified => "unverified",
        PublisherTrustState::Untrusted => "untrusted",
        PublisherTrustState::Rotated => "rotated",
        PublisherTrustState::Revoked => "revoked",
        PublisherTrustState::Mismatch => "mismatch",
    }
}

fn record_publisher_audit(
    store: &std::path::Path,
    action: &str,
    publisher_id: &str,
    outcome: &str,
    detail: Option<String>,
) -> Result<()> {
    append_audit_event(
        store,
        &AuditEvent::new(action, publisher_id, "-", publisher_id, outcome, detail),
    )
    .with_context(|| format!("could not append plugin audit event for {action}"))
}

fn run_publisher_trust_command(
    command: PublisherTrustCommand,
    store: &std::path::Path,
    trust_store: &std::path::Path,
) -> Result<()> {
    match command {
        PublisherTrustCommand::TrustRoot {
            publisher_id,
            key_id,
            public_key,
            replace,
        } => {
            match trust_publisher_root(trust_store, &publisher_id, &key_id, &public_key, replace) {
                Ok(record) => {
                    record_publisher_audit(
                        store,
                        "trust-publisher-root",
                        &record.publisher_id,
                        "success",
                        Some(format!(
                            "trusted root key {} in {}",
                            record.root_key_id,
                            trust_store.display()
                        )),
                    )?;
                    println!(
                        "Trusted publisher {} root key {}",
                        record.publisher_id, record.root_key_id
                    );
                    println!("Publisher trust store: {}", trust_store.display());
                    println!(
                    "This is an explicit local trust root decision, not public or marketplace publisher verification."
                );
                }
                Err(error) => {
                    record_publisher_audit(
                        store,
                        "trust-publisher-root",
                        &publisher_id,
                        "failed",
                        Some(error.to_string()),
                    )?;
                    return Err(anyhow::anyhow!(error.to_string())
                        .context(format!("could not trust publisher {publisher_id}")));
                }
            }
        }
        PublisherTrustCommand::List => {
            let summaries = publisher_trust_summaries(trust_store)
                .context("could not read publisher trust store")?;
            println!("Publisher trust store: {}", trust_store.display());
            if summaries.is_empty() {
                println!("No publishers are locally trusted.");
            }
            for summary in summaries {
                println!(
                    "{}  root: {}  active: {}  records: {}",
                    summary.publisher_id,
                    summary.root_key_id,
                    summary.active_key_id.as_deref().unwrap_or("none"),
                    summary.record_count
                );
                if !summary.rotated_key_ids.is_empty() {
                    println!("  rotated keys: {}", summary.rotated_key_ids.join(", "));
                }
                if !summary.revoked_key_ids.is_empty() {
                    println!("  revoked keys: {}", summary.revoked_key_ids.join(", "));
                }
            }
        }
        PublisherTrustCommand::Remove { publisher_id } => {
            match remove_trusted_publisher(trust_store, &publisher_id) {
                Ok(true) => {
                    record_publisher_audit(
                        store,
                        "remove-trusted-publisher",
                        &publisher_id,
                        "success",
                        Some(format!("removed from {}", trust_store.display())),
                    )?;
                    println!(
                        "Removed local trust for publisher {publisher_id} from {}",
                        trust_store.display()
                    );
                }
                Ok(false) => {
                    println!("Publisher {publisher_id} is not locally trusted.");
                }
                Err(error) => {
                    record_publisher_audit(
                        store,
                        "remove-trusted-publisher",
                        &publisher_id,
                        "failed",
                        Some(error.to_string()),
                    )?;
                    return Err(anyhow::anyhow!(error.to_string()).context(format!(
                        "could not remove local trust for publisher {publisher_id}"
                    )));
                }
            }
        }
        PublisherTrustCommand::Rotate {
            publisher_id,
            previous_key,
            next_key,
            output,
        } => match create_key_rotation_record(&publisher_id, &previous_key, &next_key) {
            Ok(record) => {
                let destination = match write_publisher_trust_record(&output, &record) {
                    Ok(destination) => destination,
                    Err(error) => {
                        record_publisher_audit(
                            store,
                            "create-publisher-rotation",
                            &publisher_id,
                            "failed",
                            Some(error.to_string()),
                        )?;
                        return Err(anyhow::anyhow!(error.to_string())
                            .context("could not write publisher key rotation record"));
                    }
                };
                let PublisherTrustRecord::KeyRotation(rotation) = &record else {
                    unreachable!("rotation creation returns a key rotation record");
                };
                record_publisher_audit(
                    store,
                    "create-publisher-rotation",
                    &publisher_id,
                    "success",
                    Some(format!(
                        "{} -> {} at {}",
                        rotation.previous_key_id,
                        rotation.next_key_id,
                        destination.display()
                    )),
                )?;
                println!(
                    "Wrote dual-signed key rotation record {} -> {} for publisher {} at {}",
                    rotation.previous_key_id,
                    rotation.next_key_id,
                    publisher_id,
                    destination.display()
                );
                println!(
                    "Import it with `developaa plugin publisher-trust import {}` after reviewing both keys; creating the record does not change local trust.",
                    destination.display()
                );
            }
            Err(error) => {
                record_publisher_audit(
                    store,
                    "create-publisher-rotation",
                    &publisher_id,
                    "failed",
                    Some(error.to_string()),
                )?;
                return Err(anyhow::anyhow!(error.to_string()).context(format!(
                    "could not create rotation record for {publisher_id}"
                )));
            }
        },
        PublisherTrustCommand::Revoke {
            publisher_id,
            signer_key,
            revoked_key_id,
            revoked_public_key,
            reason,
            output,
        } => match create_key_revocation_record(
            &publisher_id,
            &signer_key,
            &revoked_key_id,
            &revoked_public_key,
            &reason,
        ) {
            Ok(record) => {
                let destination = match write_publisher_trust_record(&output, &record) {
                    Ok(destination) => destination,
                    Err(error) => {
                        record_publisher_audit(
                            store,
                            "create-publisher-revocation",
                            &publisher_id,
                            "failed",
                            Some(error.to_string()),
                        )?;
                        return Err(anyhow::anyhow!(error.to_string())
                            .context("could not write publisher key revocation record"));
                    }
                };
                let PublisherTrustRecord::KeyRevocation(revocation) = &record else {
                    unreachable!("revocation creation returns a key revocation record");
                };
                record_publisher_audit(
                    store,
                    "create-publisher-revocation",
                    &publisher_id,
                    "success",
                    Some(format!(
                        "revoked key {} signed by {} at {}",
                        revocation.revoked_key_id,
                        revocation.signer_key_id,
                        destination.display()
                    )),
                )?;
                println!(
                    "Wrote signed revocation record for key {} (signed by {}) for publisher {} at {}",
                    revocation.revoked_key_id,
                    revocation.signer_key_id,
                    publisher_id,
                    destination.display()
                );
                println!(
                    "Import it with `developaa plugin publisher-trust import {}` to apply the revocation; creating the record does not change local trust.",
                    destination.display()
                );
            }
            Err(error) => {
                record_publisher_audit(
                    store,
                    "create-publisher-revocation",
                    &publisher_id,
                    "failed",
                    Some(error.to_string()),
                )?;
                return Err(anyhow::anyhow!(error.to_string()).context(format!(
                    "could not create revocation record for {publisher_id}"
                )));
            }
        },
        PublisherTrustCommand::Import { record } => {
            let parsed = match read_publisher_trust_record(&record) {
                Ok(record) => record,
                Err(error) => {
                    record_publisher_audit(
                        store,
                        "import-publisher-record",
                        "-",
                        "failed",
                        Some(error.to_string()),
                    )?;
                    return Err(anyhow::anyhow!(error.to_string())
                        .context("could not read publisher trust record"));
                }
            };
            let publisher_id = parsed.publisher_id().to_string();
            match import_publisher_trust_record(trust_store, &record) {
                Ok((record, publisher)) => {
                    record_publisher_audit(
                        store,
                        "import-publisher-record",
                        &publisher_id,
                        "success",
                        Some(format!(
                            "imported {} record into {}",
                            record.record_type(),
                            trust_store.display()
                        )),
                    )?;
                    let active_key = publisher_trust_summaries(trust_store)
                        .ok()
                        .and_then(|summaries| {
                            summaries
                                .into_iter()
                                .find(|summary| summary.publisher_id == publisher_id)
                        })
                        .and_then(|summary| summary.active_key_id)
                        .unwrap_or_else(|| "none".into());
                    println!(
                        "Imported {} record for publisher {}; active key: {}; stored records: {}",
                        record.record_type(),
                        publisher_id,
                        active_key,
                        publisher.records.len()
                    );
                    println!("Publisher trust store: {}", trust_store.display());
                }
                Err(error) => {
                    record_publisher_audit(
                        store,
                        "import-publisher-record",
                        &publisher_id,
                        "failed",
                        Some(error.to_string()),
                    )?;
                    return Err(anyhow::anyhow!(error.to_string()).context(format!(
                        "could not import {} record for publisher {publisher_id}",
                        parsed.record_type()
                    )));
                }
            }
        }
    }
    Ok(())
}

fn all_requested_grants(manifest: &PluginManifest) -> BTreeSet<String> {
    manifest
        .capabilities
        .iter()
        .map(|capability| capability.id.clone())
        .collect()
}

fn record_audit(
    store: &std::path::Path,
    action: &str,
    manifest: &PluginManifest,
    outcome: &str,
    detail: Option<String>,
) -> Result<()> {
    append_audit_event(
        store,
        &AuditEvent::new(
            action,
            &manifest.id,
            &manifest.version,
            &manifest.publisher,
            outcome,
            detail,
        ),
    )
    .with_context(|| format!("could not append plugin audit event for {action}"))
}

fn active_or_latest_version(store: &std::path::Path, id: &str) -> Result<Option<String>> {
    if let Some(active) = read_active_version(store, id)? {
        return Ok(Some(active));
    }
    // Installs created before the active-version marker existed are treated as
    // active. Prefer their newest version so default run/update keeps working.
    Ok(installed_plugin_versions(store, id)?.pop())
}

fn scaffold_plugin(
    id: &str,
    name: &str,
    publisher: &str,
    publisher_id: Option<&str>,
    destination: &std::path::Path,
) -> Result<()> {
    if !valid_plugin_id(id)
        || name.trim().is_empty()
        || name.len() > 80
        || publisher.trim().is_empty()
        || publisher.len() > 120
        || publisher_id.is_some_and(|value| !valid_publisher_id(value))
    {
        bail!("plugin ID must be reverse-DNS style, name 1 to 80 characters, publisher 1 to 120 characters, and publisher ID (if supplied) reverse-DNS style");
    }
    if destination.exists() {
        bail!("destination already exists: {}", destination.display());
    }
    let parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    std::fs::create_dir_all(parent)?;
    static SCAFFOLD_SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let sequence = SCAFFOLD_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let staging = parent.join(format!(
        ".developaa-plugin-{}-{sequence}.tmp",
        std::process::id()
    ));
    std::fs::create_dir(&staging).with_context(|| {
        format!(
            "could not create temporary plugin project at {}",
            staging.display()
        )
    })?;
    let populate: Result<()> = (|| {
        let mut crate_name = id
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() {
                    character.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect::<String>();
        while crate_name.contains("__") {
            crate_name = crate_name.replace("__", "_");
        }
        if crate_name.as_bytes()[0].is_ascii_digit() {
            crate_name.insert_str(0, "plugin_");
        }
        write_template_file(
            &staging,
            "Cargo.toml",
            include_str!("../../../../templates/plugin-rust/Cargo.toml")
                .replace("{{crate_name}}", &crate_name),
        )?;
        write_template_file(
            &staging,
            "src/lib.rs",
            include_str!("../../../../templates/plugin-rust/src/lib.rs")
                .replace("{{plugin_id}}", id),
        )?;
        write_template_file(
            &staging,
            "sdk/Cargo.toml",
            include_str!("../../../../templates/plugin-rust/sdk/Cargo.toml").to_string(),
        )?;
        write_template_file(
            &staging,
            "sdk/src/lib.rs",
            include_str!("../../../../templates/plugin-rust/sdk/src/lib.rs").to_string(),
        )?;
        write_template_file(
            &staging,
            "wit/plugin.wit",
            include_str!("../../../../templates/plugin-rust/wit/plugin.wit").to_string(),
        )?;
        write_template_file(
            &staging,
            ".gitignore",
            include_str!("../../../../templates/plugin-rust/.gitignore").to_string(),
        )?;
        let mut manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../templates/plugin-rust/package/manifest.json"
        ))?;
        manifest["id"] = serde_json::Value::String(id.to_string());
        manifest["name"] = serde_json::Value::String(name.to_string());
        manifest["publisher"] = serde_json::Value::String(publisher.to_string());
        if let Some(publisher_id) = publisher_id {
            manifest["publisherId"] = serde_json::Value::String(publisher_id.to_string());
        }
        write_template_file(
            &staging,
            "package/manifest.json",
            serde_json::to_string_pretty(&manifest)?,
        )?;
        Ok(())
    })();
    if let Err(error) = populate {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(error);
    }
    if let Err(error) = std::fs::rename(&staging, destination) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(error).with_context(|| {
            format!(
                "could not finalize plugin project at {}",
                destination.display()
            )
        });
    }
    println!(
        "Created plugin project at {}. Build with `developaa plugin build {}`.",
        destination.display(),
        destination.display()
    );
    Ok(())
}

fn write_template_file(root: &std::path::Path, relative: &str, contents: String) -> Result<()> {
    let destination = root.join(relative);
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(destination, contents)?;
    Ok(())
}

fn build_plugin(directory: &std::path::Path, output: Option<&std::path::Path>) -> Result<PathBuf> {
    let manifest_path = directory.join("package/manifest.json");
    let manifest: PluginManifest = serde_json::from_slice(
        &std::fs::read(&manifest_path)
            .with_context(|| format!("could not read {}", manifest_path.display()))?,
    )?;
    let status = ProcessCommand::new("cargo")
        .args([
            "build",
            "--release",
            "--target",
            "wasm32-wasip2",
            "--manifest-path",
        ])
        .arg(directory.join("Cargo.toml"))
        .arg("-j")
        .arg("1")
        .status()
        .context("could not start Cargo; install the Rust toolchain first")?;
    if !status.success() {
        bail!("plugin build failed with {status}");
    }
    let crate_name = manifest
        .id
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .to_string();
    let component = directory
        .join("target/wasm32-wasip2/release")
        .join(format!("{crate_name}.wasm"));
    if !component.is_file() {
        bail!(
            "Cargo built successfully but the component was not found at {}",
            component.display()
        );
    }
    let package_directory = directory.join("package");
    std::fs::copy(component, package_directory.join(&manifest.entrypoint))?;
    let output = output.map(PathBuf::from).unwrap_or_else(|| {
        directory.join("dist").join(format!(
            "{}-{}.dap",
            manifest.id.replace('.', "-"),
            manifest.version
        ))
    });
    Ok(pack_directory(&package_directory, output)?.archive_path)
}

fn verify_grants(manifest: &PluginManifest, permissions: &PluginPermissions) -> Result<()> {
    let requested: BTreeSet<_> = manifest
        .capabilities
        .iter()
        .map(|capability| capability.id.clone())
        .collect();
    if !permissions.granted_capabilities.is_subset(&requested) {
        bail!("saved grants do not match the plugin's requested capabilities");
    }
    Ok(())
}

async fn plugin_payloads(core: &Core) -> Result<PluginPayloads> {
    let dashboard = core.dashboard().await;
    let dashboard_projects = serde_json::to_value(&dashboard.projects)?;
    let projects = project_metadata_payload(&dashboard_projects);
    let git_status = git_status_payload(&dashboard_projects);
    let mut diagnostics = Vec::new();
    for project in &dashboard.projects {
        let snapshot = core.snapshot(&project.id).await?;
        diagnostics.extend(snapshot.diagnostics.into_iter().map(|diagnostic| {
            serde_json::json!({
                "workspaceId": project.id,
                "projectName": project.name,
                "diagnostic": diagnostic,
            })
        }));
    }
    Ok(PluginPayloads {
        projects,
        diagnostics: serde_json::Value::Array(diagnostics),
        git_status,
    })
}

fn print_install_review(package: &ValidatedPackage, trust_store: &std::path::Path) -> Result<()> {
    let manifest = &package.manifest;
    println!("Plugin: {} ({})", manifest.name, manifest.id);
    println!(
        "Version: {}  Publisher: {}",
        manifest.version, manifest.publisher
    );
    if let Some(publisher_id) = &manifest.publisher_id {
        println!("Publisher ID: {publisher_id}");
    } else {
        println!("Publisher ID: not declared");
    }
    println!("Runtime: {}", manifest.runtime);
    print_signature_status(package, trust_store)?;
    verify_publisher_for_install(trust_store, manifest, package.signature.as_ref())
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    println!("Requested capabilities:");
    if manifest.capabilities.is_empty() {
        println!("  none");
    }
    for capability in &manifest.capabilities {
        println!(
            "  {} — {}",
            capability.id,
            capability.reason.as_deref().unwrap_or("no reason supplied")
        );
    }
    Ok(())
}

fn print_signature_status(
    package: &ValidatedPackage,
    trust_store: &std::path::Path,
) -> Result<PublisherTrustStatus> {
    match &package.signature {
        Some(signature) => {
            println!(
                "Signature: verified local signature by {} at {}",
                signature.key_id(),
                signature.signed_at
            );
            println!("Public key: {}", signature.public_key);
            println!(
                "Trust: signature integrity only; local publisher trust is evaluated separately below."
            );
        }
        None => {
            println!("Signature: unsigned local package");
            println!("Trust: side-loaded code; review its source before granting capabilities.");
        }
    }
    let publisher_trust =
        publisher_trust_status(trust_store, &package.manifest, package.signature.as_ref())
            .context("could not evaluate local publisher trust")?;
    println!(
        "Publisher trust (local store {}): {} — {}",
        trust_store.display(),
        publisher_trust_state_label(publisher_trust.state),
        publisher_trust
            .detail
            .as_deref()
            .unwrap_or("no publisher trust detail")
    );
    Ok(publisher_trust)
}

fn confirm(prompt: &str) -> Result<bool> {
    if !io::stdin().is_terminal() {
        bail!("interactive approval is unavailable; review the package and pass --yes explicitly");
    }
    print!("{prompt} [y/N] ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(matches!(
        answer.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

fn find_installed(store: &std::path::Path, id: &str, version: &str) -> Result<PathBuf> {
    for path in list_installed(store)
        .with_context(|| format!("could not list plugins in {}", store.display()))?
    {
        let manifest: PluginManifest = serde_json::from_slice(
            &std::fs::read(path.join("manifest.json"))
                .with_context(|| format!("could not read {}", path.display()))?,
        )
        .with_context(|| format!("invalid installed manifest at {}", path.display()))?;
        if manifest.id == id && manifest.version == version {
            return Ok(path);
        }
    }
    bail!("plugin {id} {version} is not installed")
}

#[cfg(test)]
mod tests {
    use super::*;
    use developaa_api::{
        ApiAuth, ApiCollection, ApiEnvironment, ApiEnvironmentVariable, ApiFolder, ApiHistoryEntry,
        ApiRequestSpec, SavedApiRequest,
    };
    use developaa_database::{
        DatabaseConnectionProfile, DatabaseDriver, DatabaseHistoryEntry, DatabaseHistoryStatus,
    };

    #[test]
    fn api_report_sanitizes_secrets_and_renders_metadata() {
        let raw = ApiWorkspaceState {
            collections: vec![ApiCollection {
                id: "col_1".to_string(),
                name: "Users".to_string(),
                folders: vec![ApiFolder {
                    id: "folder_1".to_string(),
                    name: "Read".to_string(),
                    requests: vec![SavedApiRequest {
                        id: "req_1".to_string(),
                        name: "List users".to_string(),
                        request: ApiRequestSpec {
                            method: "GET".to_string(),
                            url: "https://api.example.com/users/{{USER_ID}}".to_string(),
                            headers: vec![],
                            body: None,
                            auth: ApiAuth::None,
                        },
                    }],
                }],
            }],
            environments: vec![ApiEnvironment {
                id: "env_1".to_string(),
                name: "Development".to_string(),
                variables: vec![
                    ApiEnvironmentVariable {
                        name: "USER_ID".to_string(),
                        value: Some("42".to_string()),
                        secret: false,
                    },
                    ApiEnvironmentVariable {
                        name: "TOKEN".to_string(),
                        value: Some("super-secret-token".to_string()),
                        secret: true,
                    },
                ],
            }],
            history: vec![ApiHistoryEntry {
                id: "hist_1".to_string(),
                method: "GET".to_string(),
                url: "https://user:pass@api.example.com/users?token=topsecret&ok=1".to_string(),
                request_name: Some("List users".to_string()),
                environment_name: Some("Development".to_string()),
                status: Some(200),
                status_text: Some("OK".to_string()),
                duration_ms: Some(12),
                error: None,
                recorded_at: "2026-12-17T00:00:00Z".to_string(),
            }],
        };
        let state = sanitized_api_state(raw);
        assert_eq!(state.environments[0].variables[1].value, None);
        assert_eq!(
            state.history[0].url,
            "https://[REDACTED]@api.example.com/users?token=[REDACTED]&ok=1"
        );
        let report = ApiReport {
            workspace_id: "ws-test".to_string(),
            project_name: "demo-app".to_string(),
            state,
        };
        let rendered = render_api_report(&report);
        assert!(rendered.contains("Collections: 1"));
        assert!(rendered.contains("GET https://api.example.com/users/{{USER_ID}} - List users"));
        assert!(rendered.contains("USER_ID=42"));
        assert!(rendered.contains("TOKEN (secret; value in OS credential store)"));
        assert!(rendered.contains(
            "GET https://[REDACTED]@api.example.com/users?token=[REDACTED]&ok=1 in 12ms - 200 OK (List users; Development)"
        ));
        assert!(!rendered.contains("super-secret-token"));
        assert!(!rendered.contains("topsecret"));
        assert!(!rendered.contains("user:pass"));
        let encoded = serde_json::to_string(&report).expect("serialize report");
        assert!(!encoded.contains("super-secret-token"));
        assert!(!encoded.contains("topsecret"));
        assert!(encoded.contains("\"secret\":true"));
    }

    #[test]
    fn database_report_renders_profiles_and_redacted_history() {
        let raw = DatabaseWorkspaceState {
            profiles: vec![DatabaseConnectionProfile {
                id: "profile_1".to_string(),
                name: "Local development".to_string(),
                driver: DatabaseDriver::PostgreSql,
                url: "postgresql://dev@localhost:5432/app".to_string(),
            }],
            history: vec![DatabaseHistoryEntry {
                id: "hist_1".to_string(),
                profile_id: Some("profile_1".to_string()),
                profile_name: "Local development".to_string(),
                driver: DatabaseDriver::PostgreSql,
                query: "SELECT 1".to_string(),
                status: DatabaseHistoryStatus::Failed,
                duration_ms: Some(4),
                row_count: None,
                error: Some(
                    "could not connect to postgresql://dev:inline@localhost:5432/app".to_string(),
                ),
                recorded_at: "2026-12-17T00:00:00Z".to_string(),
            }],
        };
        let state = sanitized_database_state(raw);
        let report = DatabaseReport {
            workspace_id: "ws-test".to_string(),
            project_name: "demo-app".to_string(),
            state,
        };
        let rendered = render_database_report(&report);
        assert!(rendered.contains("Profiles: 1"));
        assert!(rendered.contains(
            "Local development (profile_1) - postgresql - postgresql://dev@localhost:5432/app"
        ));
        assert!(rendered
            .contains("[failed] Local development - 2026-12-17T00:00:00Z (postgresql, 4ms)"));
        assert!(rendered.contains("    SELECT 1"));
        assert!(rendered
            .contains("error: could not connect to postgresql://[REDACTED]@localhost:5432/app"));
        assert!(!rendered.contains("dev:inline"));
    }

    #[test]
    fn services_report_lists_process_state() {
        let services = vec![ManagedServiceInfo {
            pid: 4242,
            workspace_id: "ws-test".to_string(),
            script: "dev".to_string(),
            started_at: "2026-12-17T00:00:00Z".to_string(),
            state: ManagedServiceState::Running,
        }];
        let rendered = render_services(&services);
        assert!(rendered.contains("4242\trunning\tws-test\tdev\t2026-12-17T00:00:00Z"));
        assert_eq!(render_services(&[]), "No managed services reported.\n");
    }
}
