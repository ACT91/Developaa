use std::collections::BTreeSet;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::Command as ProcessCommand;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use developaa_common::paths;
use developaa_core::Core;
use developaa_plugins::{
    install_package_with_grants, is_plugin_enabled, list_installed, pack_directory,
    read_permissions, set_plugin_enabled, uninstall_package, valid_plugin_id,
    validate_installed_package, validate_package, CapabilityRouter, PluginManifest,
    PluginPermissions, WasmPluginHost,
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
    /// Validate a package and print its manifest.
    Validate { package: PathBuf },
    /// Install a local package after reviewing and approving its requested capabilities.
    Install {
        package: PathBuf,
        /// Approve every capability declared by this package.
        #[arg(long)]
        yes: bool,
    },
    /// List installed plugin versions and their saved capability grants.
    List,
    /// Run an installed plugin against the local Developaa project data.
    Run { id: String, version: String },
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
        }
        PluginCommand::Install { package, yes } => {
            let validated = validate_package(&package)
                .with_context(|| format!("could not validate {}", package.display()))?;
            print_install_review(&validated.manifest);
            if !yes && !confirm("Install this local plugin?")? {
                bail!("installation cancelled");
            }
            let grants = validated
                .manifest
                .capabilities
                .iter()
                .map(|capability| capability.id.clone())
                .collect::<BTreeSet<_>>();
            let installed = install_package_with_grants(&package, store, grants)
                .with_context(|| format!("could not install plugin {}", validated.manifest.id))?;
            println!(
                "Installed {} {} at {}",
                validated.manifest.id,
                validated.manifest.version,
                installed.display()
            );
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
                    "{} {}  {}  grants: {}",
                    manifest.id,
                    manifest.version,
                    if is_plugin_enabled(&path, store)? {
                        "enabled"
                    } else {
                        "disabled"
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
            let installed_path = find_installed(store, &id, &version)?;
            let package = validate_installed_package(&installed_path)
                .with_context(|| format!("installed plugin {id} {version} is invalid"))?;
            let permissions = read_permissions(&installed_path)
                .context("could not read saved plugin permission grants")?;
            verify_grants(&package.manifest, &permissions)?;
            if !is_plugin_enabled(&installed_path, store)? {
                bail!("plugin {id} {version} is disabled");
            }
            let core = Core::open(data_dir).with_context(|| {
                format!("could not open Developaa data at {}", data_dir.display())
            })?;
            let router = create_router(&core, &package.manifest.id, &permissions).await?;
            let output = WasmPluginHost::new()
                .and_then(|host| host.invoke_installed(&package, router, "run"))
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
            println!("{output}");
        }
        PluginCommand::Enable { id, version } => {
            let installed = find_installed(store, &id, &version)?;
            set_plugin_enabled(&installed, store, true)?;
            println!("Enabled {id} {version}");
        }
        PluginCommand::Disable { id, version } => {
            let installed = find_installed(store, &id, &version)?;
            set_plugin_enabled(&installed, store, false)?;
            println!("Disabled {id} {version}");
        }
        PluginCommand::Uninstall { id, version, yes } => {
            let installed = find_installed(store, &id, &version)?;
            if !yes && !confirm(&format!("Remove {id} {version} and its grants?"))? {
                bail!("uninstall cancelled");
            }
            uninstall_package(&installed, store)
                .with_context(|| format!("could not remove plugin {id} {version}"))?;
            println!("Removed {id} {version}");
        }
    }
    Ok(())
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
    let projects = serde_json::to_value(&dashboard.projects)?;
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

fn print_install_review(manifest: &PluginManifest) {
    println!("Plugin: {} ({})", manifest.name, manifest.id);
    println!(
        "Version: {}  Publisher: {}",
        manifest.version, manifest.publisher
    );
    println!(
        "Runtime: {}  Package signature: unsigned local package",
        manifest.runtime
    );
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
