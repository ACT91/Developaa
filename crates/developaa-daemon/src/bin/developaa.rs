use std::collections::BTreeSet;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::Command as ProcessCommand;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use developaa_common::paths;
use developaa_core::Core;
use developaa_plugins::{
    append_audit_event, audit_log_path, create_developer_key, install_package_with_grants,
    installed_plugin_versions, is_plugin_active, is_plugin_enabled, list_installed, pack_directory,
    plan_update_grants, project_metadata_payload, read_active_version, read_audit_log,
    read_permissions, set_active_version, set_plugin_enabled, sign_package, uninstall_package,
    valid_plugin_id, validate_installed_package, validate_package, AuditEvent, CapabilityRouter,
    PluginManifest, PluginPermissions, ValidatedPackage, WasmPluginHost,
};

#[derive(Debug, Parser)]
#[command(name = "developaa", version, about = "Developaa developer tools")]
struct Args {
    /// Override the local plugin store directory.
    #[arg(long, global = true, value_name = "DIRECTORY")]
    plugin_store: Option<PathBuf>,
    /// Override the local application data directory.
    #[arg(long, global = true, value_name = "DIRECTORY")]
    data_dir: Option<PathBuf>,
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

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let data_dir = args.data_dir.unwrap_or_else(paths::data_dir);
    let store = args
        .plugin_store
        .unwrap_or_else(|| data_dir.join("plugins"));
    match args.command {
        Command::Plugin { command } => run_plugin_command(command, &store, &data_dir).await,
    }
}

async fn run_plugin_command(
    command: PluginCommand,
    store: &std::path::Path,
    data_dir: &std::path::Path,
) -> Result<()> {
    match command {
        PluginCommand::New {
            id,
            name,
            destination,
            publisher,
        } => scaffold_plugin(&id, &name, &publisher, &destination)?,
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
            print_signature_status(&validated);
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
        PluginCommand::Install { package, yes } => {
            let validated = validate_package(&package)
                .with_context(|| format!("could not validate {}", package.display()))?;
            print_install_review(&validated);
            if !yes && !confirm("Install this local plugin?")? {
                bail!("installation cancelled");
            }
            let grants = all_requested_grants(&validated.manifest);
            match install_package_with_grants(&package, store, grants) {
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
            print_install_review(&validated);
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
            match install_package_with_grants(&package, store, grants) {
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
                println!(
                    "{} {}  {}  {}  signed: {}  grants: {}",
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
                    if validate_installed_package(&path)?.signature.is_some() {
                        "yes"
                    } else {
                        "no"
                    },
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
            let mut router = create_router(&core, &package.manifest.id, &permissions).await?;
            router.enable_audit(
                store,
                &package.manifest.id,
                &package.manifest.version,
                &package.manifest.publisher,
            );
            let result = WasmPluginHost::new()
                .and_then(|host| host.invoke_installed(&package, router, "run"))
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
    destination: &std::path::Path,
) -> Result<()> {
    if !valid_plugin_id(id)
        || name.trim().is_empty()
        || name.len() > 80
        || publisher.trim().is_empty()
        || publisher.len() > 120
    {
        bail!("plugin ID must be reverse-DNS style, name 1 to 80 characters, and publisher 1 to 120 characters");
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

async fn create_router(
    core: &Core,
    plugin_id: &str,
    permissions: &PluginPermissions,
) -> Result<CapabilityRouter> {
    let dashboard = core.dashboard().await;
    let projects = project_metadata_payload(&serde_json::to_value(&dashboard.projects)?);
    let git_status = serde_json::Value::Array(
        dashboard
            .projects
            .iter()
            .filter_map(|project| {
                project.git.as_ref().map(|git| {
                    serde_json::json!({
                        "workspaceId": project.id,
                        "projectName": project.name,
                        "git": git,
                    })
                })
            })
            .collect(),
    );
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
    let diagnostics = serde_json::Value::Array(diagnostics);
    let mut router = CapabilityRouter::new();
    for capability in &permissions.granted_capabilities {
        router.grant(plugin_id, capability)?;
    }
    router.register_handler("workspace.projects.read", move |_| Ok(projects.clone()))?;
    router.register_handler("diagnostics.read", move |_| Ok(diagnostics.clone()))?;
    router.register_handler("git.status.read", move |_| Ok(git_status.clone()))?;
    let notification_plugin = plugin_id.to_string();
    router.register_handler("notifications.create", move |payload| {
        let title = payload
            .get("title")
            .and_then(serde_json::Value::as_str)
            .filter(|value| !value.trim().is_empty() && value.len() <= 80)
            .ok_or_else(|| {
                developaa_plugins::PluginError::InvalidPackage(
                    "notification title must be 1 to 80 characters".into(),
                )
            })?;
        let message = payload
            .get("message")
            .and_then(serde_json::Value::as_str)
            .filter(|value| value.len() <= 500)
            .ok_or_else(|| {
                developaa_plugins::PluginError::InvalidPackage(
                    "notification message must be at most 500 characters".into(),
                )
            })?;
        eprintln!("[{notification_plugin}] {title}: {message}");
        Ok(serde_json::json!({ "delivered": true }))
    })?;
    Ok(router)
}

fn print_install_review(package: &ValidatedPackage) {
    let manifest = &package.manifest;
    println!("Plugin: {} ({})", manifest.name, manifest.id);
    println!(
        "Version: {}  Publisher: {}",
        manifest.version, manifest.publisher
    );
    println!("Runtime: {}", manifest.runtime);
    print_signature_status(package);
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
}

fn print_signature_status(package: &ValidatedPackage) {
    match &package.signature {
        Some(signature) => {
            println!(
                "Signature: verified local signature by {} at {}",
                signature.key_id(),
                signature.signed_at
            );
            println!("Trust: integrity only; this is not a marketplace publisher-identity check.");
        }
        None => {
            println!("Signature: unsigned local package");
            println!("Trust: side-loaded code; review its source before granting capabilities.");
        }
    }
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
