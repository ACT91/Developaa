use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub(crate) const DEFAULT_EXTENSION_ID: &str = "developaa.developaa-vscode";
const CONNECTOR_DESCRIPTOR_FILE: &str = "connector.json";
const LIST_EXTENSIONS_TIMEOUT: Duration = Duration::from_secs(15);
const INSTALL_EXTENSION_TIMEOUT: Duration = Duration::from_secs(120);
const OPEN_WORKSPACE_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Platform {
    Windows,
    MacOs,
    Linux,
}

impl Platform {
    fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct EditorSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub command: &'static str,
}

/// Supported VS Code-family editors, in display and default-selection order.
pub(crate) const EDITORS: &[EditorSpec] = &[
    EditorSpec {
        id: "vscode",
        name: "Visual Studio Code",
        command: "code",
    },
    EditorSpec {
        id: "vscode-insiders",
        name: "Visual Studio Code - Insiders",
        command: "code-insiders",
    },
    EditorSpec {
        id: "cursor",
        name: "Cursor",
        command: "cursor",
    },
    EditorSpec {
        id: "vscodium",
        name: "VSCodium",
        command: "codium",
    },
    EditorSpec {
        id: "windsurf",
        name: "Windsurf",
        command: "windsurf",
    },
    EditorSpec {
        id: "code-oss",
        name: "Code - OSS",
        command: "code-oss",
    },
];

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BundledConnector {
    pub available: bool,
    pub path: Option<String>,
    pub folder: Option<String>,
    pub file_name: Option<String>,
    pub version: Option<String>,
    pub extension_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConnectorEditorStatus {
    pub id: String,
    pub name: String,
    pub cli: String,
    pub installed: bool,
    pub installed_version: Option<String>,
    pub probe_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LiveConnectorConnection {
    pub client_name: String,
    pub extension_version: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConnectorStatus {
    pub bundled: BundledConnector,
    pub editors: Vec<ConnectorEditorStatus>,
    pub live_connections: Vec<LiveConnectorConnection>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConnectorInstallResult {
    pub editor_id: String,
    pub editor_name: String,
    pub version: String,
    pub message: String,
    pub status: ConnectorStatus,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConnectorReconnectResult {
    pub editor_id: String,
    pub editor_name: String,
    pub workspace_root: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OpenLocationOutcome {
    /// `editor` when a VS Code-family CLI launched, or `file-manager` when the
    /// operating system file manager was asked to reveal the location instead.
    pub mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editor_name: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BundledConnectorDescriptor {
    extension_id: String,
    version: String,
    vsix: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CliOutput {
    success: bool,
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn cli_file_names(command: &str, platform: Platform) -> Vec<String> {
    match platform {
        Platform::Windows => vec![
            format!("{command}.cmd"),
            format!("{command}.exe"),
            format!("{command}.bat"),
        ],
        Platform::MacOs | Platform::Linux => vec![command.to_string()],
    }
}

fn is_executable_file(path: &Path, platform: Platform) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    if platform != Platform::Windows {
        use std::os::unix::fs::PermissionsExt;
        return metadata.permissions().mode() & 0o111 != 0;
    }
    let _ = platform;
    true
}

/// Finds an editor CLI by walking PATH and then explicit standard install
/// locations. Fixed file-name candidates are always used; no shell lookup runs.
pub(crate) fn find_executable(
    command: &str,
    path_var: Option<&OsStr>,
    extra_paths: &[PathBuf],
    platform: Platform,
) -> Option<PathBuf> {
    let file_names = cli_file_names(command, platform);
    if let Some(path_var) = path_var {
        for directory in std::env::split_paths(path_var) {
            if directory.as_os_str().is_empty() {
                continue;
            }
            for file_name in &file_names {
                let candidate = directory.join(file_name);
                if is_executable_file(&candidate, platform) {
                    return Some(candidate);
                }
            }
        }
    }
    for candidate in extra_paths {
        if is_executable_file(candidate, platform) {
            return Some(candidate.clone());
        }
    }
    None
}

fn standard_extra_paths(command: &str, platform: Platform) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    match platform {
        Platform::Windows => {
            let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
            let program_files = std::env::var_os("ProgramFiles").map(PathBuf::from);
            let program_files_x86 = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from);
            match command {
                "code" => {
                    if let Some(root) = &local {
                        paths.push(root.join("Programs/Microsoft VS Code/bin/code.cmd"));
                    }
                    for root in program_files.iter().chain(program_files_x86.iter()) {
                        paths.push(root.join("Microsoft VS Code/bin/code.cmd"));
                    }
                }
                "code-insiders" => {
                    if let Some(root) = &local {
                        paths.push(
                            root.join("Programs/Microsoft VS Code Insiders/bin/code-insiders.cmd"),
                        );
                    }
                    for root in program_files.iter().chain(program_files_x86.iter()) {
                        paths.push(root.join("Microsoft VS Code Insiders/bin/code-insiders.cmd"));
                    }
                }
                "cursor" => {
                    if let Some(root) = &local {
                        paths.push(root.join("Programs/cursor/resources/app/bin/cursor.cmd"));
                        paths.push(root.join("Programs/Cursor/resources/app/bin/cursor.cmd"));
                    }
                    for root in program_files.iter().chain(program_files_x86.iter()) {
                        paths.push(root.join("Cursor/resources/app/bin/cursor.cmd"));
                    }
                }
                "codium" => {
                    if let Some(root) = &local {
                        paths.push(root.join("Programs/VSCodium/bin/codium.cmd"));
                    }
                    for root in program_files.iter().chain(program_files_x86.iter()) {
                        paths.push(root.join("VSCodium/bin/codium.cmd"));
                    }
                }
                "windsurf" => {
                    if let Some(root) = &local {
                        paths.push(root.join("Programs/Windsurf/bin/windsurf.cmd"));
                    }
                    for root in program_files.iter().chain(program_files_x86.iter()) {
                        paths.push(root.join("Windsurf/bin/windsurf.cmd"));
                    }
                }
                "code-oss" => {
                    for root in program_files.iter().chain(program_files_x86.iter()) {
                        paths.push(root.join("Code OSS/bin/code-oss.cmd"));
                    }
                }
                _ => {}
            }
        }
        Platform::MacOs => {
            let mut roots = vec![PathBuf::from("/Applications")];
            if let Some(home) = std::env::var_os("HOME") {
                roots.push(PathBuf::from(home).join("Applications"));
            }
            let app = match command {
                "code" => Some(("Visual Studio Code.app", "code")),
                "code-insiders" => Some(("Visual Studio Code - Insiders.app", "code-insiders")),
                "cursor" => Some(("Cursor.app", "cursor")),
                "codium" => Some(("VSCodium.app", "codium")),
                "windsurf" => Some(("Windsurf.app", "windsurf")),
                "code-oss" => Some(("Code - OSS.app", "code-oss")),
                _ => None,
            };
            if let Some((bundle, binary)) = app {
                for root in roots {
                    paths.push(root.join(bundle).join("Contents/Resources/app/bin").join(binary));
                }
            }
        }
        Platform::Linux => match command {
            "code" => {
                paths.push(PathBuf::from("/usr/share/code/bin/code"));
                paths.push(PathBuf::from("/usr/bin/code"));
                paths.push(PathBuf::from("/snap/bin/code"));
            }
            "code-insiders" => {
                paths.push(PathBuf::from("/usr/share/code-insiders/bin/code-insiders"));
                paths.push(PathBuf::from("/usr/bin/code-insiders"));
            }
            "codium" => {
                paths.push(PathBuf::from("/usr/share/codium/bin/codium"));
                paths.push(PathBuf::from("/usr/bin/codium"));
            }
            "cursor" => {
                paths.push(PathBuf::from("/usr/share/cursor/resources/app/bin/cursor"));
                paths.push(PathBuf::from("/opt/cursor/resources/app/bin/cursor"));
            }
            "windsurf" => {
                paths.push(PathBuf::from("/usr/share/windsurf/bin/windsurf"));
                paths.push(PathBuf::from("/opt/windsurf/bin/windsurf"));
            }
            _ => {}
        },
    }
    paths
}

struct LocatedEditor {
    spec: &'static EditorSpec,
    cli: PathBuf,
}

fn locate_editors(platform: Platform) -> Vec<LocatedEditor> {
    let path_var = std::env::var_os("PATH");
    let mut found = Vec::new();
    for spec in EDITORS {
        let extra = standard_extra_paths(spec.command, platform);
        if let Some(cli) = find_executable(spec.command, path_var.as_deref(), &extra, platform) {
            found.push(LocatedEditor { spec, cli });
        }
    }
    found
}

fn configure_hidden_console(_command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        _command.creation_flags(CREATE_NO_WINDOW);
    }
}

fn run_cli(cli: &Path, args: &[OsString], timeout: Duration) -> Result<CliOutput, String> {
    let mut command = Command::new(cli);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_hidden_console(&mut command);
    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not run {}: {error}", cli.display()))?;
    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| "Could not read editor CLI output.".to_string())?;
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| "Could not read editor CLI errors.".to_string())?;
    let (stdout_tx, stdout_rx) = mpsc::channel();
    let (stderr_tx, stderr_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = stdout_pipe.read_to_end(&mut buffer);
        let _ = stdout_tx.send(buffer);
    });
    std::thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = stderr_pipe.read_to_end(&mut buffer);
        let _ = stderr_tx.send(buffer);
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "{} did not finish within {} seconds.",
                        cli.display(),
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Could not wait for {}: {error}", cli.display()));
            }
        }
    };
    let stdout = stdout_rx
        .recv_timeout(Duration::from_secs(2))
        .unwrap_or_default();
    let stderr = stderr_rx
        .recv_timeout(Duration::from_secs(2))
        .unwrap_or_default();
    Ok(CliOutput {
        success: status.success(),
        code: status.code(),
        stdout: String::from_utf8_lossy(&stdout).trim().to_string(),
        stderr: String::from_utf8_lossy(&stderr).trim().to_string(),
    })
}

pub(crate) fn list_extensions_args() -> Vec<OsString> {
    vec![
        OsString::from("--list-extensions"),
        OsString::from("--show-versions"),
    ]
}

pub(crate) fn install_extension_args(vsix: &Path) -> Vec<OsString> {
    vec![
        OsString::from("--install-extension"),
        vsix.as_os_str().to_os_string(),
        OsString::from("--force"),
    ]
}

pub(crate) fn open_workspace_args(root: &Path) -> Vec<OsString> {
    vec!["--reuse-window".into(), root.as_os_str().to_os_string()]
}

pub(crate) fn editor_location_args(
    path: &Path,
    line: Option<u32>,
    column: Option<u32>,
) -> Vec<OsString> {
    match line {
        Some(line) => {
            let line = line.max(1);
            let column = column.unwrap_or(1).max(1);
            vec![
                OsString::from("--reuse-window"),
                OsString::from("--goto"),
                OsString::from(format!("{}:{line}:{column}", path.to_string_lossy())),
            ]
        }
        None => open_workspace_args(path),
    }
}

pub(crate) fn parse_installed_extension_version(
    output: &str,
    extension_id: &str,
) -> Option<String> {
    output
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let (id, version) = line.rsplit_once('@')?;
            if id.eq_ignore_ascii_case(extension_id) && !version.trim().is_empty() {
                Some(version.trim().to_string())
            } else {
                None
            }
        })
        .next_back()
}

fn summarize_process_output(output: &CliOutput) -> String {
    let combined = if !output.stderr.is_empty() {
        output.stderr.clone()
    } else {
        output.stdout.clone()
    };
    let single_line = combined.split_whitespace().collect::<Vec<_>>().join(" ");
    if single_line.chars().count() > 400 {
        let mut truncated: String = single_line.chars().take(400).collect();
        truncated.push_str("...");
        truncated
    } else {
        single_line
    }
}

fn probe_extension(
    cli: &Path,
    extension_id: &str,
) -> Result<Option<String>, String> {
    let output = run_cli(cli, &list_extensions_args(), LIST_EXTENSIONS_TIMEOUT)?;
    if !output.success {
        let detail = summarize_process_output(&output);
        return Err(if detail.is_empty() {
            format!("{} exited with status {:?}", cli.display(), output.code)
        } else {
            detail
        });
    }
    Ok(parse_installed_extension_version(
        &output.stdout,
        extension_id,
    ))
}

fn probe_editors(
    located: Vec<LocatedEditor>,
    extension_id: &str,
) -> Vec<ConnectorEditorStatus> {
    located
        .into_iter()
        .map(|located| {
            let (installed_version, probe_error) = match probe_extension(&located.cli, extension_id) {
                Ok(version) => (version, None),
                Err(error) => (None, Some(error)),
            };
            ConnectorEditorStatus {
                id: located.spec.id.to_string(),
                name: located.spec.name.to_string(),
                cli: located.cli.to_string_lossy().into_owned(),
                installed: installed_version.is_some(),
                installed_version,
                probe_error,
            }
        })
        .collect()
}

fn detect_editors(extension_id: &str, platform: Platform) -> Vec<ConnectorEditorStatus> {
    probe_editors(locate_editors(platform), extension_id)
}

fn is_safe_file_name(name: &str) -> bool {
    let mut components = Path::new(name).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

pub(crate) fn bundled_connector(resource_dir: &Path) -> BundledConnector {
    let folder = resource_dir.is_dir().then(|| resource_dir.to_string_lossy().into_owned());
    let unavailable = |folder: Option<String>| BundledConnector {
        available: false,
        path: None,
        folder,
        file_name: None,
        version: None,
        extension_id: None,
    };

    let descriptor_path = resource_dir.join(CONNECTOR_DESCRIPTOR_FILE);
    let Ok(contents) = std::fs::read_to_string(&descriptor_path) else {
        return unavailable(folder);
    };
    let Ok(descriptor) = serde_json::from_str::<BundledConnectorDescriptor>(&contents) else {
        return unavailable(folder);
    };
    if descriptor.extension_id.trim().is_empty()
        || descriptor.version.trim().is_empty()
        || !is_safe_file_name(&descriptor.vsix)
    {
        return unavailable(folder);
    }
    let vsix_path = resource_dir.join(&descriptor.vsix);
    let Ok(metadata) = std::fs::metadata(&vsix_path) else {
        return unavailable(folder);
    };
    if !metadata.is_file() || metadata.len() == 0 {
        return unavailable(folder);
    }
    BundledConnector {
        available: true,
        path: Some(vsix_path.to_string_lossy().into_owned()),
        folder,
        file_name: Some(descriptor.vsix),
        version: Some(descriptor.version),
        extension_id: Some(descriptor.extension_id),
    }
}

fn extension_id_for(bundled: &BundledConnector) -> &str {
    bundled
        .extension_id
        .as_deref()
        .unwrap_or(DEFAULT_EXTENSION_ID)
}

fn missing_bundled_error() -> String {
    "No bundled Developaa VS Code extension package was found in this build. The connector package must be generated before building the desktop app.".to_string()
}

fn no_editors_error() -> String {
    "No supported VS Code-family editor CLI was detected on PATH (checked code, code-insiders, cursor, codium, windsurf, and code-oss). Install VS Code or a compatible editor, or use the bundled extension file manually.".to_string()
}

pub(crate) fn status(
    resource_dir: &Path,
    live_connections: Vec<LiveConnectorConnection>,
) -> ConnectorStatus {
    let platform = Platform::current();
    let bundled = bundled_connector(resource_dir);
    let editors = detect_editors(extension_id_for(&bundled), platform);
    ConnectorStatus {
        bundled,
        editors,
        live_connections,
    }
}

fn resolve_editor_index(
    editors: &[ConnectorEditorStatus],
    requested_id: Option<&str>,
    preferred_name: Option<&str>,
) -> Option<usize> {
    if let Some(requested) = requested_id {
        return editors.iter().position(|editor| editor.id == requested);
    }
    if let Some(preferred) = preferred_name {
        if let Some(index) = editors
            .iter()
            .position(|editor| editor.name.eq_ignore_ascii_case(preferred.trim()))
        {
            return Some(index);
        }
    }
    editors
        .iter()
        .position(|editor| editor.installed)
        .or_else(|| (!editors.is_empty()).then_some(0))
}

pub(crate) fn install(
    resource_dir: &Path,
    editor_id: Option<&str>,
    live_connections: Vec<LiveConnectorConnection>,
) -> Result<ConnectorInstallResult, String> {
    let platform = Platform::current();
    install_with_located(
        resource_dir,
        editor_id,
        live_connections,
        locate_editors(platform),
    )
}

fn install_with_located(
    resource_dir: &Path,
    editor_id: Option<&str>,
    live_connections: Vec<LiveConnectorConnection>,
    located: Vec<LocatedEditor>,
) -> Result<ConnectorInstallResult, String> {
    let bundled = bundled_connector(resource_dir);
    if !bundled.available {
        return Err(missing_bundled_error());
    }
    let vsix_path = PathBuf::from(
        bundled
            .path
            .as_deref()
            .ok_or_else(missing_bundled_error)?,
    );
    let version = bundled
        .version
        .clone()
        .ok_or_else(missing_bundled_error)?;
    let mut editors = probe_editors(located, extension_id_for(&bundled));
    if editors.is_empty() {
        return Err(no_editors_error());
    }
    let index = resolve_editor_index(&editors, editor_id, None).ok_or_else(|| {
        format!(
            "The selected editor {} is not available. Choose one of the detected editors instead.",
            editor_id.unwrap_or("(none)")
        )
    })?;
    let target = editors[index].clone();
    let cli = PathBuf::from(&target.cli);
    let output = run_cli(
        &cli,
        &install_extension_args(&vsix_path),
        INSTALL_EXTENSION_TIMEOUT,
    )?;
    if !output.success {
        let detail = summarize_process_output(&output);
        return Err(format!(
            "{} could not install the Developaa extension (exit {}). {}",
            target.name,
            output
                .code
                .map(|code| code.to_string())
                .unwrap_or_else(|| "terminated".to_string()),
            if detail.is_empty() {
                "No error output was returned."
            } else {
                detail.as_str()
            }
        ));
    }

    let (installed_version, probe_error) =
        match probe_extension(&cli, extension_id_for(&bundled)) {
            Ok(version) => (version, None),
            Err(error) => (None, Some(error)),
        };
    if let Some(editor) = editors.iter_mut().find(|editor| editor.id == target.id) {
        editor.installed = installed_version.is_some();
        editor.installed_version = installed_version;
        editor.probe_error = probe_error.clone();
    }
    let refreshed = editors.iter().find(|editor| editor.id == target.id);
    let message = match refreshed {
        Some(editor) if editor.installed => format!(
            "Installed Developaa {} in {}. Open a project in {} to publish diagnostics.",
            version, target.name, target.name
        ),
        Some(editor) if editor.probe_error.is_some() => format!(
            "{} reported a successful install, but the installed extension list could not be confirmed: {}",
            target.name,
            editor.probe_error.as_deref().unwrap_or("unknown probe error")
        ),
        _ => format!(
            "{} reported a successful install command, but Developaa {} is not listed as installed yet. Reload {} and refresh.",
            target.name, version, target.name
        ),
    };
    Ok(ConnectorInstallResult {
        editor_id: target.id.clone(),
        editor_name: target.name.clone(),
        version,
        message,
        status: ConnectorStatus {
            bundled,
            editors,
            live_connections,
        },
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LaunchSpec {
    pub program: String,
    pub args: Vec<String>,
    pub raw_args: bool,
}

pub(crate) fn opener_launch_spec(
    platform: Platform,
    kind: &str,
    vsix_path: &Path,
) -> Result<LaunchSpec, String> {
    let vsix = vsix_path.to_string_lossy().into_owned();
    match kind {
        "folder" => {
            let folder = vsix_path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .ok_or_else(|| "The file has no parent folder to open.".to_string())?
                .to_string_lossy()
                .into_owned();
            Ok(match platform {
                Platform::Windows => LaunchSpec {
                    program: "explorer.exe".to_string(),
                    args: vec![folder],
                    raw_args: false,
                },
                Platform::MacOs => LaunchSpec {
                    program: "open".to_string(),
                    args: vec![folder],
                    raw_args: false,
                },
                Platform::Linux => LaunchSpec {
                    program: "xdg-open".to_string(),
                    args: vec![folder],
                    raw_args: false,
                },
            })
        }
        "package" => {
            if platform == Platform::Windows && vsix.contains('"') {
                return Err("The path cannot be revealed by Explorer.".into());
            }
            Ok(match platform {
                Platform::Windows => LaunchSpec {
                    program: "explorer.exe".to_string(),
                    args: vec![format!("/select,\"{vsix}\"")],
                    raw_args: true,
                },
                Platform::MacOs => LaunchSpec {
                    program: "open".to_string(),
                    args: vec!["-R".to_string(), vsix],
                    raw_args: false,
                },
                // Generic Linux desktop environments do not share a reveal-in-file-manager
                // command; open the containing folder instead.
                Platform::Linux => {
                    let folder = vsix_path
                        .parent()
                        .filter(|parent| !parent.as_os_str().is_empty())
                        .ok_or_else(|| "The file has no parent folder to open.".to_string())?
                        .to_string_lossy()
                        .into_owned();
                    LaunchSpec {
                        program: "xdg-open".to_string(),
                        args: vec![folder],
                        raw_args: false,
                    }
                }
            })
        }
        _ => Err(format!(
            "Unknown connector location target \"{kind}\". Use \"package\" or \"folder\"."
        )),
    }
}

pub(crate) fn directory_launch_spec(
    platform: Platform,
    directory: &Path,
) -> Result<LaunchSpec, String> {
    if directory.as_os_str().is_empty() {
        return Err("The directory path is empty.".to_string());
    }
    let folder = directory.to_string_lossy().into_owned();
    Ok(match platform {
        Platform::Windows => LaunchSpec {
            program: "explorer.exe".to_string(),
            args: vec![folder],
            raw_args: false,
        },
        Platform::MacOs => LaunchSpec {
            program: "open".to_string(),
            args: vec![folder],
            raw_args: false,
        },
        Platform::Linux => LaunchSpec {
            program: "xdg-open".to_string(),
            args: vec![folder],
            raw_args: false,
        },
    })
}

/// Open a fixed application directory (data, logs) in the platform file
/// manager. Callers only pass paths derived from the app data directory, never
/// webview input.
pub(crate) fn open_directory(directory: &Path) -> Result<(), String> {
    if !directory.is_dir() {
        return Err(format!(
            "The directory does not exist: {}",
            directory.display()
        ));
    }
    let spec = directory_launch_spec(Platform::current(), directory)?;
    spawn_detached(&spec)
}

fn spawn_detached(spec: &LaunchSpec) -> Result<(), String> {
    let mut command = Command::new(&spec.program);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if spec.raw_args {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            for argument in &spec.args {
                command.raw_arg(argument);
            }
        }
        #[cfg(not(windows))]
        {
            command.args(&spec.args);
        }
    } else {
        command.args(&spec.args);
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not launch {}: {error}", spec.program))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub(crate) fn open_location(resource_dir: &Path, kind: &str) -> Result<(), String> {
    let bundled = bundled_connector(resource_dir);
    if !bundled.available {
        return Err(missing_bundled_error());
    }
    let path = Path::new(bundled.path.as_deref().ok_or_else(missing_bundled_error)?);
    let spec = opener_launch_spec(Platform::current(), kind, path)?;
    spawn_detached(&spec)
}

fn select_located_editor<'a>(
    editors: &'a [LocatedEditor],
    preferred_name: Option<&str>,
) -> Option<&'a LocatedEditor> {
    if let Some(preferred) = preferred_name {
        let preferred = preferred.trim();
        if !preferred.is_empty() {
            if let Some(found) = editors
                .iter()
                .find(|editor| editor.spec.name.eq_ignore_ascii_case(preferred))
            {
                return Some(found);
            }
        }
    }
    editors.first()
}

struct OpenLocationTarget<'a> {
    absolute: &'a Path,
    relative: &'a str,
    line: Option<u32>,
    column: Option<u32>,
    preferred_editor_name: Option<&'a str>,
}

fn open_location_with<F>(
    platform: Platform,
    target: &OpenLocationTarget<'_>,
    located: &[LocatedEditor],
    mut launch: F,
) -> Result<OpenLocationOutcome, String>
where
    F: FnMut(&LaunchSpec) -> Result<(), String>,
{
    let mut editor_failure: Option<String> = None;
    if let Some(editor) = select_located_editor(located, target.preferred_editor_name) {
        let args = editor_location_args(target.absolute, target.line, target.column);
        let spec = LaunchSpec {
            program: editor.cli.to_string_lossy().into_owned(),
            args: args
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect(),
            raw_args: false,
        };
        match launch(&spec) {
            Ok(()) => {
                let location = match target.line {
                    Some(line) => format!(
                        "{}:{}:{}",
                        target.relative,
                        line.max(1),
                        target.column.unwrap_or(1).max(1)
                    ),
                    None => target.relative.to_string(),
                };
                return Ok(OpenLocationOutcome {
                    mode: "editor".to_string(),
                    editor_name: Some(editor.spec.name.to_string()),
                    message: format!("Opened {location} in {}.", editor.spec.name),
                });
            }
            Err(error) => {
                editor_failure = Some(format!(
                    "Could not open {} in {}: {error}",
                    target.relative, editor.spec.name
                ));
            }
        }
    }

    // No editor CLI was available, or its launch failed. Fall back to revealing
    // the location with the operating system file manager. The frontend copies
    // the absolute path:line:column to the clipboard if this also fails.
    let spec = opener_launch_spec(platform, "package", target.absolute)?;
    match launch(&spec) {
        Ok(()) => Ok(OpenLocationOutcome {
            mode: "file-manager".to_string(),
            editor_name: None,
            message: match editor_failure {
                Some(reason) => format!(
                    "{reason} Opened the location of {} in your system file manager instead.",
                    target.relative
                ),
                None => format!(
                    "No supported VS Code-family editor CLI was detected. Opened the location of {} in your system file manager.",
                    target.relative
                ),
            },
        }),
        Err(fallback_error) => Err(match editor_failure {
            Some(reason) => format!(
                "{reason} The file manager fallback also failed: {fallback_error}"
            ),
            None => format!(
                "Could not open the location in your system file manager: {fallback_error}"
            ),
        }),
    }
}

pub(crate) fn open_location_in_editor(
    absolute: &Path,
    relative: &str,
    line: Option<u32>,
    column: Option<u32>,
    preferred_editor_name: Option<&str>,
) -> Result<OpenLocationOutcome, String> {
    let platform = Platform::current();
    let located = locate_editors(platform);
    let target = OpenLocationTarget {
        absolute,
        relative,
        line,
        column,
        preferred_editor_name,
    };
    open_location_with(platform, &target, &located, spawn_detached)
}

pub(crate) fn reconnect(
    resource_dir: &Path,
    workspace_root: &Path,
    editor_id: Option<&str>,
    preferred_editor_name: Option<&str>,
) -> Result<ConnectorReconnectResult, String> {
    if !workspace_root.is_dir() {
        return Err(format!(
            "The workspace folder {} is unavailable. Restore the folder before reconnecting.",
            workspace_root.display()
        ));
    }
    let bundled = bundled_connector(resource_dir);
    let extension_id = extension_id_for(&bundled);
    let platform = Platform::current();
    let mut editors = detect_editors(extension_id, platform);
    if editors.is_empty() {
        return Err(format!(
            "{} Open the workspace manually in your editor after installing the Developaa extension.",
            no_editors_error()
        ));
    }
    if let Some(requested) = editor_id {
        if !editors.iter().any(|editor| editor.id == requested) {
            return Err(format!(
                "The selected editor {} is not available. Choose one of the detected editors instead.",
                requested
            ));
        }
    }
    let index = resolve_editor_index(&editors, editor_id, preferred_editor_name)
        .ok_or_else(no_editors_error)?;
    let target = editors.swap_remove(index);
    let output = run_cli(
        Path::new(&target.cli),
        &open_workspace_args(workspace_root),
        OPEN_WORKSPACE_TIMEOUT,
    )?;
    if !output.success {
        let detail = summarize_process_output(&output);
        return Err(format!(
            "{} could not open {}. {}",
            target.name,
            workspace_root.display(),
            if detail.is_empty() {
                "No error output was returned."
            } else {
                detail.as_str()
            }
        ));
    }
    Ok(ConnectorReconnectResult {
        editor_id: target.id,
        editor_name: target.name.clone(),
        workspace_root: workspace_root.to_string_lossy().into_owned(),
        message: format!(
            "Opened {} in {}. Diagnostics refresh when the Developaa extension connects and publishes.",
            workspace_root.display(),
            target.name
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn write_file(path: &Path, contents: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create fixture directory");
        }
        std::fs::write(path, contents).expect("write fixture file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
                .expect("mark fixture executable");
        }
    }

    #[test]
    fn detects_windows_cli_candidates_in_order_without_a_shell() {
        let directory = tempdir().expect("temp dir");
        write_file(&directory.path().join("code.cmd"), "@echo off\r\n");
        write_file(&directory.path().join("code.exe"), "");
        write_file(&directory.path().join("cursor.cmd"), "@echo off\r\n");

        let path_var = std::env::join_paths([directory.path()]).expect("join path");
        let code = find_executable("code", Some(&path_var), &[], Platform::Windows)
            .expect("code CLI detected");
        assert_eq!(code, directory.path().join("code.cmd"));
        let cursor = find_executable("cursor", Some(&path_var), &[], Platform::Windows)
            .expect("cursor CLI detected");
        assert_eq!(cursor, directory.path().join("cursor.cmd"));
        assert!(find_executable("code-insiders", Some(&path_var), &[], Platform::Windows).is_none());
    }

    #[test]
    fn detects_unix_cli_only_when_executable() {
        let directory = tempdir().expect("temp dir");
        let cli = directory.path().join("code");
        write_file(&cli, "#!/bin/sh\nexit 0\n");
        let path_var = std::env::join_paths([directory.path()]).expect("join path");
        assert_eq!(
            find_executable("code", Some(&path_var), &[], Platform::Linux),
            Some(cli.clone())
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o644))
                .expect("remove executable bit");
            assert_eq!(
                find_executable("code", Some(&path_var), &[], Platform::Linux),
                None
            );
        }
    }

    #[test]
    fn falls_back_to_standard_install_locations() {
        let directory = tempdir().expect("temp dir");
        let standard = directory.path().join("Programs/Microsoft VS Code/bin/code.cmd");
        write_file(&standard, "@echo off\r\n");
        let path_var = std::env::join_paths([directory.path().join("empty")]).expect("join path");
        let detected = find_executable(
            "code",
            Some(&path_var),
            std::slice::from_ref(&standard),
            Platform::Windows,
        )
        .expect("standard location detected");
        assert_eq!(detected, standard);
    }

    #[test]
    fn constructs_fixed_install_list_and_open_arguments() {
        let vsix = Path::new(r"C:\Program Files\Developaa\connector\developaa-vscode-9.8.7.vsix");
        let install = install_extension_args(vsix);
        assert_eq!(
            install,
            vec![
                OsString::from("--install-extension"),
                OsString::from(r"C:\Program Files\Developaa\connector\developaa-vscode-9.8.7.vsix"),
                OsString::from("--force"),
            ]
        );
        assert_eq!(
            list_extensions_args(),
            vec![
                OsString::from("--list-extensions"),
                OsString::from("--show-versions"),
            ]
        );
        let root = Path::new(r"D:\Work\Project With Spaces");
        assert_eq!(
            open_workspace_args(root),
            vec![
                OsString::from("--reuse-window"),
                OsString::from(r"D:\Work\Project With Spaces"),
            ]
        );
    }

    #[test]
    fn constructs_platform_specific_opener_commands() {
        // Build the fixture with the host separator so `parent()` resolves on every platform
        // while still exercising spaces in the path.
        let vsix = std::env::temp_dir()
            .join("Developaa Connector")
            .join("developaa-vscode-0.2.1.vsix");
        let vsix = vsix.as_path();
        let windows_package =
            opener_launch_spec(Platform::Windows, "package", vsix).expect("windows package");
        assert_eq!(windows_package.program, "explorer.exe");
        assert!(windows_package.raw_args);
        assert_eq!(
            windows_package.args,
            vec![format!("/select,\"{}\"", vsix.display())]
        );
        let windows_folder =
            opener_launch_spec(Platform::Windows, "folder", vsix).expect("windows folder");
        assert_eq!(windows_folder.program, "explorer.exe");
        assert!(!windows_folder.raw_args);
        assert_eq!(
            windows_folder.args,
            vec![vsix.parent().expect("parent").display().to_string()]
        );

        let mac_package = opener_launch_spec(Platform::MacOs, "package", vsix).expect("mac package");
        assert_eq!(mac_package.program, "open");
        assert_eq!(mac_package.args, vec!["-R".to_string(), vsix.display().to_string()]);
        let mac_folder = opener_launch_spec(Platform::MacOs, "folder", vsix).expect("mac folder");
        assert_eq!(mac_folder.args, vec![vsix.parent().expect("parent").display().to_string()]);

        let linux_package =
            opener_launch_spec(Platform::Linux, "package", vsix).expect("linux package");
        assert_eq!(linux_package.program, "xdg-open");
        assert_eq!(
            linux_package.args,
            vec![vsix.parent().expect("parent").display().to_string()]
        );
        assert!(opener_launch_spec(Platform::Linux, "shell", vsix).is_err());
    }

    #[test]
    fn builds_validated_directory_launch_specs_for_each_platform() {
        let directory = Path::new("/tmp/developaa-data");
        let windows = directory_launch_spec(Platform::Windows, directory).expect("windows");
        assert_eq!(windows.program, "explorer.exe");
        assert_eq!(windows.args, vec!["/tmp/developaa-data".to_string()]);
        let mac = directory_launch_spec(Platform::MacOs, directory).expect("mac");
        assert_eq!(mac.program, "open");
        let linux = directory_launch_spec(Platform::Linux, directory).expect("linux");
        assert_eq!(linux.program, "xdg-open");
        assert!(directory_launch_spec(Platform::Linux, Path::new("")).is_err());

        let missing = tempdir().expect("temp dir").path().join("does-not-exist");
        assert!(open_directory(&missing)
            .expect_err("missing directory must not launch an opener")
            .contains("does not exist"));
    }

    #[test]
    fn parses_installed_extension_versions_case_insensitively() {
        let output = "ms-python.python@2024.1.0\ndevelopaa.developaa-vscode@0.2.1\nrust-lang.rust-analyzer@0.3.0\n";
        assert_eq!(
            parse_installed_extension_version(output, "developaa.developaa-vscode"),
            Some("0.2.1".to_string())
        );
        assert_eq!(
            parse_installed_extension_version(output, "DEVELOPAA.DEVELOPAA-VSCODE"),
            Some("0.2.1".to_string())
        );
        assert_eq!(
            parse_installed_extension_version(output, "someone.else"),
            None
        );
    }

    #[test]
    fn reads_bundled_connector_descriptor_and_rejects_missing_or_unsafe_files() {
        let directory = tempdir().expect("temp dir");
        let missing = bundled_connector(directory.path());
        assert!(!missing.available);
        assert!(missing.path.is_none());

        let vsix = directory.path().join("developaa-vscode-3.2.1.vsix");
        write_file(&vsix, "fake vsix bytes");
        write_file(
            &directory.path().join("connector.json"),
            r#"{"schemaVersion":1,"extensionId":"developaa.developaa-vscode","version":"3.2.1","vsix":"developaa-vscode-3.2.1.vsix"}"#,
        );
        let bundled = bundled_connector(directory.path());
        assert!(bundled.available);
        assert_eq!(bundled.version.as_deref(), Some("3.2.1"));
        assert_eq!(
            bundled.file_name.as_deref(),
            Some("developaa-vscode-3.2.1.vsix")
        );
        assert_eq!(bundled.extension_id.as_deref(), Some("developaa.developaa-vscode"));
        assert_eq!(bundled.path.as_deref(), Some(vsix.to_string_lossy().as_ref()));

        write_file(
            &directory.path().join("connector.json"),
            r#"{"schemaVersion":1,"extensionId":"developaa.developaa-vscode","version":"3.2.1","vsix":"../developaa-vscode-3.2.1.vsix"}"#,
        );
        assert!(!bundled_connector(directory.path()).available);
    }

    #[test]
    fn install_reports_missing_bundle_and_missing_editor_honestly() {
        let empty = tempdir().expect("temp dir");
        let error = install(empty.path(), None, Vec::new()).expect_err("missing bundle");
        assert!(error.contains("No bundled Developaa VS Code extension package"));

        let bundle = tempdir().expect("temp dir");
        write_file(&bundle.path().join("developaa-vscode-0.1.0.vsix"), "vsix");
        write_file(
            &bundle.path().join("connector.json"),
            r#"{"schemaVersion":1,"extensionId":"developaa.developaa-vscode","version":"0.1.0","vsix":"developaa-vscode-0.1.0.vsix"}"#,
        );
        let error = install_with_located(bundle.path(), None, Vec::new(), Vec::new())
            .expect_err("no editor");
        assert!(error.contains("No supported VS Code-family editor CLI"));
    }

    #[test]
    fn selects_requested_preferred_or_installed_editor() {
        let editor = |id: &str, name: &str, installed: bool| ConnectorEditorStatus {
            id: id.to_string(),
            name: name.to_string(),
            cli: format!("/bin/{id}"),
            installed,
            installed_version: installed.then(|| "0.1.0".to_string()),
            probe_error: None,
        };
        let editors = vec![
            editor("vscode", "Visual Studio Code", false),
            editor("cursor", "Cursor", true),
        ];
        assert_eq!(resolve_editor_index(&editors, None, None), Some(1));
        assert_eq!(
            resolve_editor_index(&editors, None, Some("Visual Studio Code")),
            Some(0)
        );
        assert_eq!(resolve_editor_index(&editors, Some("cursor"), None), Some(1));
        assert_eq!(resolve_editor_index(&editors, Some("missing"), None), None);
    }

    #[test]
    fn runs_fixture_cli_and_reads_output_or_failure() {
        let directory = tempdir().expect("temp dir");
        #[cfg(windows)]
        let cli = {
            let path = directory.path().join("fake-editor.cmd");
            write_file(
                &path,
                "@echo off\r\nif \"%1\"==\"--fail\" exit /b 3\r\necho developaa.developaa-vscode@0.4.0\r\n",
            );
            path
        };
        #[cfg(not(windows))]
        let cli = {
            let path = directory.path().join("fake-editor");
            write_file(
                &path,
                "#!/bin/sh\nif [ \"$1\" = \"--fail\" ]; then exit 3; fi\necho developaa.developaa-vscode@0.4.0\n",
            );
            path
        };

        let found = probe_extension(&cli, "developaa.developaa-vscode").expect("probe fixture");
        assert_eq!(found, Some("0.4.0".to_string()));

        let output = run_cli(&cli, &[OsString::from("--fail")], Duration::from_secs(5))
            .expect("run fixture");
        assert!(!output.success);
        assert_eq!(output.code, Some(3));
    }

    fn write_bundle(directory: &Path) {
        write_file(&directory.join("developaa-vscode-0.1.0.vsix"), "vsix");
        write_file(
            &directory.join("connector.json"),
            r#"{"schemaVersion":1,"extensionId":"developaa.developaa-vscode","version":"0.1.0","vsix":"developaa-vscode-0.1.0.vsix"}"#,
        );
    }

    fn install_fixture(
        directory: &Path,
        marker: &Path,
        fail_install: bool,
    ) -> LocatedEditor {
        #[cfg(windows)]
        let cli = {
            let path = directory.join("fake-editor.cmd");
            let action = if fail_install {
                "echo simulated install failure 1>&2\r\nexit /b 7".to_string()
            } else {
                format!("echo ok> \"{}\"\r\nexit /b 0", marker.display())
            };
            write_file(
                &path,
                &format!(
                    "@echo off\r\nif \"%1\"==\"--list-extensions\" (\r\n  if exist \"{}\" echo developaa.developaa-vscode@0.1.0\r\n  exit /b 0\r\n)\r\nif \"%1\"==\"--install-extension\" (\r\n  {}\r\n)\r\nexit /b 1\r\n",
                    marker.display(),
                    action
                ),
            );
            path
        };
        #[cfg(not(windows))]
        let cli = {
            let path = directory.join("fake-editor");
            let script = if fail_install {
                "#!/bin/sh\nif [ \"$1\" = \"--list-extensions\" ]; then\n  if [ -f \"MARKER\" ]; then echo developaa.developaa-vscode@0.1.0; fi\n  exit 0\nfi\nif [ \"$1\" = \"--install-extension\" ]; then\n  echo simulated install failure >&2\n  exit 7\nfi\nexit 1\n"
                    .to_string()
            } else {
                format!(
                    "#!/bin/sh\nif [ \"$1\" = \"--list-extensions\" ]; then\n  if [ -f \"{}\" ]; then echo developaa.developaa-vscode@0.1.0; fi\n  exit 0\nfi\nif [ \"$1\" = \"--install-extension\" ]; then\n  : > \"{}\"\n  exit 0\nfi\nexit 1\n",
                    marker.display(),
                    marker.display()
                )
            }
            .replace("MARKER", &marker.display().to_string());
            write_file(&path, &script);
            path
        };
        LocatedEditor {
            spec: &EDITORS[0],
            cli,
        }
    }

    #[test]
    fn install_reports_cli_failure_without_claiming_success() {
        let bundle = tempdir().expect("bundle dir");
        write_bundle(bundle.path());
        let cli_dir = tempdir().expect("cli dir");
        let editor = install_fixture(cli_dir.path(), &cli_dir.path().join("marker"), true);
        let error = install_with_located(bundle.path(), Some("vscode"), Vec::new(), vec![editor])
            .expect_err("install failure");
        assert!(error.contains("Visual Studio Code could not install the Developaa extension (exit 7)"));
        assert!(error.contains("simulated install failure"));
    }

    #[test]
    fn install_marks_editor_installed_only_after_probe_confirms_it() {
        let bundle = tempdir().expect("bundle dir");
        write_bundle(bundle.path());
        let cli_dir = tempdir().expect("cli dir");
        let marker = cli_dir.path().join("installed-marker");
        let editor = install_fixture(cli_dir.path(), &marker, false);
        let result = install_with_located(bundle.path(), None, Vec::new(), vec![editor])
            .expect("install success");
        assert_eq!(result.editor_id, "vscode");
        assert_eq!(result.version, "0.1.0");
        assert!(marker.exists());
        let refreshed = result
            .status
            .editors
            .iter()
            .find(|editor| editor.id == "vscode")
            .expect("editor status");
        assert!(refreshed.installed);
        assert_eq!(refreshed.installed_version.as_deref(), Some("0.1.0"));
        assert!(result.message.contains("Installed Developaa 0.1.0 in Visual Studio Code"));
    }

    #[test]
    fn constructs_fixed_editor_location_arguments() {
        let file = Path::new(r"D:\Work\Project With Spaces\src\main.ts");
        assert_eq!(
            editor_location_args(file, Some(12), Some(4)),
            vec![
                OsString::from("--reuse-window"),
                OsString::from("--goto"),
                OsString::from(r"D:\Work\Project With Spaces\src\main.ts:12:4"),
            ]
        );
        assert_eq!(
            editor_location_args(file, Some(0), Some(0)),
            vec![
                OsString::from("--reuse-window"),
                OsString::from("--goto"),
                OsString::from(r"D:\Work\Project With Spaces\src\main.ts:1:1"),
            ]
        );
        assert_eq!(
            editor_location_args(file, None, None),
            vec![
                OsString::from("--reuse-window"),
                OsString::from(r"D:\Work\Project With Spaces\src\main.ts"),
            ]
        );
    }

    #[test]
    fn selects_preferred_editor_and_falls_back_to_file_manager() {
        let directory = tempdir().expect("temp dir");
        let file = directory.path().join("Project With Spaces").join("src").join("main.ts");
        let located = vec![
            LocatedEditor {
                spec: &EDITORS[0],
                cli: PathBuf::from("/bin/code"),
            },
            LocatedEditor {
                spec: &EDITORS[2],
                cli: PathBuf::from("/bin/cursor"),
            },
        ];
        assert_eq!(
            select_located_editor(&located, Some("cursor"))
                .expect("cursor selected")
                .spec
                .id,
            "cursor"
        );
        assert_eq!(
            select_located_editor(&located, Some("Unknown Editor"))
                .expect("first editor selected")
                .spec
                .id,
            "vscode"
        );
        assert!(select_located_editor(&[], Some("Visual Studio Code")).is_none());

        let mut launched = Vec::new();
        let outcome = open_location_with(
            Platform::Windows,
            &OpenLocationTarget {
                absolute: &file,
                relative: "src/main.ts",
                line: Some(12),
                column: Some(4),
                preferred_editor_name: Some("Cursor"),
            },
            &located,
            |spec| {
                launched.push(spec.clone());
                Ok(())
            },
        )
        .expect("open in editor");
        assert_eq!(outcome.mode, "editor");
        assert_eq!(outcome.editor_name.as_deref(), Some("Cursor"));
        assert!(outcome.message.contains("src/main.ts:12:4"));
        assert!(outcome.message.contains("Cursor"));
        assert_eq!(launched.len(), 1);
        assert_eq!(launched[0].program, "/bin/cursor");
        assert_eq!(
            launched[0].args,
            vec![
                "--reuse-window".to_string(),
                "--goto".to_string(),
                format!("{}:12:4", file.to_string_lossy()),
            ]
        );
        assert!(!launched[0].raw_args);

        let mut fallback = Vec::new();
        let outcome = open_location_with(
            Platform::Windows,
            &OpenLocationTarget {
                absolute: &file,
                relative: "src/main.ts",
                line: Some(12),
                column: Some(4),
                preferred_editor_name: Some("Visual Studio Code"),
            },
            &[],
            |spec| {
                fallback.push(spec.clone());
                Ok(())
            },
        )
        .expect("file manager fallback");
        assert_eq!(outcome.mode, "file-manager");
        assert!(outcome.editor_name.is_none());
        assert!(outcome.message.contains("No supported VS Code-family editor CLI"));
        assert_eq!(fallback.len(), 1);
        assert_eq!(fallback[0].program, "explorer.exe");
        assert!(fallback[0].raw_args);
        assert!(fallback[0].args[0].starts_with("/select,\""));

        let mut attempts = Vec::new();
        let recovered = open_location_with(
            Platform::Windows,
            &OpenLocationTarget {
                absolute: &file,
                relative: "src/main.ts",
                line: Some(12),
                column: Some(4),
                preferred_editor_name: Some("Cursor"),
            },
            &located,
            |spec| {
                attempts.push(spec.program.clone());
                if spec.program == "/bin/cursor" {
                    Err("launch refused".to_string())
                } else {
                    Ok(())
                }
            },
        )
        .expect("file manager fallback after editor failure");
        assert_eq!(recovered.mode, "file-manager");
        assert!(recovered
            .message
            .contains("Could not open src/main.ts in Cursor: launch refused"));
        assert!(recovered.message.contains("file manager instead"));
        assert_eq!(attempts, vec!["/bin/cursor", "explorer.exe"]);

        let failure = open_location_with(
            Platform::Linux,
            &OpenLocationTarget {
                absolute: &file,
                relative: "src/main.ts",
                line: None,
                column: None,
                preferred_editor_name: None,
            },
            &located,
            |_| Err("launch refused".to_string()),
        )
        .expect_err("launch error");
        assert!(failure.contains("Could not open src/main.ts in Visual Studio Code: launch refused"));
        assert!(failure.contains("file manager fallback also failed: launch refused"));
    }

    #[test]
    fn launches_editor_fixture_with_location_arguments() {
        let directory = tempdir().expect("temp dir");
        let root = directory.path().join("Project With Spaces");
        let source = root.join("src");
        std::fs::create_dir_all(&source).expect("create source directory");
        let file = source.join("main.ts");
        write_file(&file, "export const value = 1;\n");
        let seen = directory.path().join("seen.txt");
        #[cfg(windows)]
        let cli = {
            let path = directory.path().join("fake-code.cmd");
            write_file(
                &path,
                "@echo off\r\n>\"%~dp0seen.txt\" echo %*\r\n",
            );
            path
        };
        #[cfg(not(windows))]
        let cli = {
            let path = directory.path().join("fake-code");
            write_file(
                &path,
                "#!/bin/sh\nprintf '%s\\n' \"$*\" > \"$(dirname \"$0\")/seen.txt\"\n",
            );
            path
        };
        let located = vec![LocatedEditor {
            spec: &EDITORS[0],
            cli,
        }];
        let outcome = open_location_with(
            Platform::current(),
            &OpenLocationTarget {
                absolute: &file,
                relative: "src/main.ts",
                line: Some(7),
                column: Some(3),
                preferred_editor_name: None,
            },
            &located,
            spawn_detached,
        )
        .expect("launch fixture editor");
        assert_eq!(outcome.mode, "editor");

        let deadline = Instant::now() + Duration::from_secs(10);
        let mut contents = String::new();
        while Instant::now() < deadline {
            if let Ok(text) = std::fs::read_to_string(&seen) {
                if !text.trim().is_empty() {
                    contents = text;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(contents.contains("--reuse-window"), "args: {contents}");
        assert!(contents.contains("--goto"), "args: {contents}");
        assert!(contents.contains(":7:3"), "args: {contents}");
        assert!(contents.contains("main.ts"), "args: {contents}");
    }
}
