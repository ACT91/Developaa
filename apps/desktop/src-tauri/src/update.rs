use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use futures_util::StreamExt;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use developaa_protocol::types::now;

pub(crate) const RELEASES_PAGE_URL: &str = "https://github.com/ACT91/Developaa/releases";
pub(crate) const RELEASE_CHANNEL: &str = "preview";
pub(crate) const SIGNING_STATUS: &str = "unsigned";

const PRODUCTION_RELEASES_API_URL: &str =
    "https://api.github.com/repos/ACT91/Developaa/releases?per_page=20";
const PRODUCTION_RELEASE_PAGE_PREFIX: &str = "https://github.com/ACT91/Developaa/releases/tag/";
const PRODUCTION_DOWNLOAD_PREFIX: &str =
    "https://github.com/ACT91/Developaa/releases/download/";
const PRODUCTION_ORIGINS: &[&str] = &[
    "https://github.com",
    "https://api.github.com",
    "https://objects.githubusercontent.com",
    "https://release-assets.githubusercontent.com",
    "https://github-releases.githubusercontent.com",
];

const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(900);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_RELEASES_RESPONSE_BYTES: usize = 1_048_576;
const MAX_CHECKSUMS_BYTES: usize = 256 * 1024;
const MAX_ARTIFACT_BYTES: u64 = 512 * 1024 * 1024;
const MAX_RELEASE_NOTES_CHARS: usize = 6_000;
const MAX_URL_CHARS: usize = 2_048;
const CHECKSUMS_ASSET_NAME: &str = "SHA256SUMS";

pub(crate) const UPDATE_PROGRESS_EVENT: &str = "developaa://update-progress";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UpdateSource {
    releases_url: String,
    release_page_prefix: String,
    download_prefix: String,
    allowed_origins: Vec<String>,
}

impl UpdateSource {
    fn production() -> Self {
        Self {
            releases_url: PRODUCTION_RELEASES_API_URL.to_string(),
            release_page_prefix: PRODUCTION_RELEASE_PAGE_PREFIX.to_string(),
            download_prefix: PRODUCTION_DOWNLOAD_PREFIX.to_string(),
            allowed_origins: PRODUCTION_ORIGINS
                .iter()
                .map(|origin| (*origin).to_string())
                .collect(),
        }
    }

    fn for_origin(origin: &str) -> Self {
        let origin = origin.trim_end_matches('/').to_string();
        Self {
            releases_url: format!("{origin}/releases"),
            release_page_prefix: format!("{origin}/releases/tag/"),
            download_prefix: format!("{origin}/releases/download/"),
            allowed_origins: vec![origin],
        }
    }

    pub(crate) fn current() -> Self {
        #[cfg(debug_assertions)]
        if let Ok(base) = std::env::var("DEVELOPAA_UPDATE_TEST_BASE") {
            if let Some(source) = Self::loopback_fixture(&base) {
                return source;
            }
        }
        Self::production()
    }

    /// Debug-only override used by local UI verification. It accepts only a
    /// loopback HTTP origin so it can never redirect a release build or a debug
    /// build pointed at a non-local host. Release builds ignore the env var.
    #[cfg(debug_assertions)]
    fn loopback_fixture(base: &str) -> Option<Self> {
        let url = reqwest::Url::parse(base.trim()).ok()?;
        if url.scheme() != "http"
            || url.host_str() != Some("127.0.0.1")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return None;
        }
        if !matches!(url.path(), "" | "/") {
            return None;
        }
        let port = url.port()?;
        Some(Self::for_origin(&format!("http://127.0.0.1:{port}")))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UpdatePlatform {
    WindowsX64,
    LinuxX64,
    MacOs,
    Unsupported,
}

impl UpdatePlatform {
    fn current() -> Self {
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            Self::WindowsX64
        } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            Self::LinuxX64
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Unsupported
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::WindowsX64 => "windows-x86_64",
            Self::LinuxX64 => "linux-x86_64",
            Self::MacOs => {
                if cfg!(target_arch = "aarch64") {
                    "macos-arm64"
                } else {
                    "macos-x86_64"
                }
            }
            Self::Unsupported => "unsupported",
        }
    }

    fn supported(self) -> bool {
        matches!(self, Self::WindowsX64 | Self::LinuxX64)
    }

    fn description(self) -> &'static str {
        match self {
            Self::WindowsX64 => "Windows x86_64",
            Self::LinuxX64 => "Linux x86_64",
            Self::MacOs => "macOS",
            Self::Unsupported => "this platform",
        }
    }

    fn asset_rank(self, file_name: &str) -> Option<u8> {
        let lower = file_name.to_ascii_lowercase();
        match self {
            Self::WindowsX64 => {
                if lower.ends_with("-setup.exe") || lower.ends_with("_setup.exe") {
                    Some(2)
                } else if lower.ends_with(".msi") {
                    Some(1)
                } else {
                    None
                }
            }
            Self::LinuxX64 => lower.ends_with(".deb").then_some(1),
            Self::MacOs | Self::Unsupported => None,
        }
    }
}

pub(crate) fn platform_id() -> &'static str {
    UpdatePlatform::current().id()
}

pub(crate) fn platform_supported() -> bool {
    UpdatePlatform::current().supported()
}

#[derive(Debug, Clone, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Clone, Deserialize)]
struct GithubAsset {
    name: String,
    size: u64,
    browser_download_url: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateReleaseInfo {
    pub version: String,
    pub tag: String,
    pub name: String,
    pub channel: String,
    pub published_at: String,
    pub notes: String,
    pub notes_truncated: bool,
    pub release_notes_url: String,
    pub checksums_url: String,
    pub asset_name: String,
    pub asset_size_bytes: u64,
    pub asset_sha256: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum UpdateCheckStatus {
    UpToDate,
    Available,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateCheckOutcome {
    pub status: UpdateCheckStatus,
    pub current_version: String,
    pub current_channel: String,
    pub latest_version: Option<String>,
    pub latest_channel: Option<String>,
    pub latest_tag: Option<String>,
    pub latest_published_at: Option<String>,
    pub signing_status: String,
    pub checked_at: String,
    pub message: String,
    pub release: Option<UpdateReleaseInfo>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateProgress {
    pub file_name: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateDownloadOutcome {
    pub version: String,
    pub tag: String,
    pub file_name: String,
    pub path: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub sha256_verified: bool,
    pub signature_status: String,
    pub instructions: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct PendingRelease {
    info: UpdateReleaseInfo,
    download_url: String,
    platform: UpdatePlatform,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateStatusSnapshot {
    pub latest: Option<UpdateReleaseInfo>,
    pub ready: Option<UpdateDownloadOutcome>,
}

#[derive(Default)]
pub(crate) struct UpdateState {
    pending: Option<PendingRelease>,
    ready: Option<UpdateDownloadOutcome>,
    latest: Option<UpdateReleaseInfo>,
}

impl UpdateState {
    pub(crate) fn pending(&self) -> Option<&PendingRelease> {
        self.pending.as_ref()
    }

    pub(crate) fn ready(&self) -> Option<&UpdateDownloadOutcome> {
        self.ready.as_ref()
    }

    pub(crate) fn set_ready(&mut self, outcome: UpdateDownloadOutcome) {
        self.ready = Some(outcome);
    }

    pub(crate) fn snapshot(&self) -> UpdateStatusSnapshot {
        UpdateStatusSnapshot {
            latest: self.latest.clone(),
            ready: self.ready.clone(),
        }
    }
}

fn validate_http_url(raw: &str, prefix: &str, label: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_URL_CHARS {
        return Err(format!("The release metadata has an invalid {label} URL."));
    }
    if trimmed.chars().any(|character| character.is_control() || character.is_whitespace()) {
        return Err(format!("The release metadata has an invalid {label} URL."));
    }
    let url = reqwest::Url::parse(trimmed)
        .map_err(|_| format!("The release metadata has an invalid {label} URL."))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(format!(
            "The release metadata {label} URL must not contain credentials."
        ));
    }
    if !trimmed.starts_with(prefix) {
        return Err(format!(
            "The release metadata {label} URL does not point at the Developaa release host."
        ));
    }
    Ok(trimmed.to_string())
}

fn parse_tag_version(tag: &str) -> Option<Version> {
    let trimmed = tag.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '+'))
        || trimmed.contains("..")
    {
        return None;
    }
    let without_prefix = trimmed.strip_prefix('v').unwrap_or(trimmed);
    Version::parse(without_prefix).ok()
}

fn channel_for(version: &Version, prerelease: bool) -> String {
    if prerelease || !version.pre.is_empty() {
        "preview".to_string()
    } else {
        "stable".to_string()
    }
}

fn clean_release_text(value: &str, max_chars: usize) -> (String, bool) {
    let filtered: String = value
        .chars()
        .map(|character| {
            if character == '\n' || character == '\t' || !character.is_control() {
                character
            } else {
                ' '
            }
        })
        .collect();
    let trimmed = filtered.trim();
    let mut result = String::new();
    for (index, character) in trimmed.chars().enumerate() {
        if index >= max_chars {
            return (result, true);
        }
        result.push(character);
    }
    (result, false)
}

fn build_client(source: &UpdateSource, timeout: Duration) -> Result<reqwest::Client, String> {
    let allowed_origins = source.allowed_origins.clone();
    reqwest::Client::builder()
        .timeout(timeout)
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error("too many redirects");
            }
            let origin = attempt.url().origin().ascii_serialization();
            if allowed_origins.iter().any(|allowed| allowed == &origin) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .user_agent(concat!("Developaa/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| format!("Could not prepare the update request: {error}"))
}

fn safe_request_error(context: &str, error: &reqwest::Error) -> String {
    if error.is_timeout() {
        format!("{context} timed out.")
    } else if error.is_connect() {
        format!("{context} could not connect to the update host.")
    } else if error.is_redirect() {
        format!("{context} was redirected outside the allowed release hosts.")
    } else {
        format!("{context} failed.")
    }
}

async fn read_limited_body(
    response: reqwest::Response,
    limit: usize,
    label: &str,
) -> Result<Vec<u8>, String> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(format!("The {label} response exceeds its size limit."));
    }
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| format!("Could not read the {label} response."))?;
        if bytes.len().saturating_add(chunk.len()) > limit {
            return Err(format!("The {label} response exceeds its size limit."));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

async fn fetch_releases(
    client: &reqwest::Client,
    source: &UpdateSource,
) -> Result<Vec<GithubRelease>, String> {
    let response = client
        .get(&source.releases_url)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|error| safe_request_error("The update check", &error))?;
    let status = response.status();
    if status.is_redirection() {
        return Err("The update check was redirected outside the allowed release hosts.".into());
    }
    if !status.is_success() {
        return Err(format!(
            "The update host returned HTTP {} for the release list.",
            status.as_u16()
        ));
    }
    let bytes = read_limited_body(response, MAX_RELEASES_RESPONSE_BYTES, "release list").await?;
    serde_json::from_slice(&bytes)
        .map_err(|_| "The update host returned an unreadable release list.".to_string())
}

async fn fetch_checksums(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| safe_request_error("The checksum download", &error))?;
    let status = response.status();
    if status.is_redirection() {
        return Err("The checksum download was redirected outside the allowed release hosts.".into());
    }
    if !status.is_success() {
        return Err(format!(
            "The update host returned HTTP {} for SHA256SUMS.",
            status.as_u16()
        ));
    }
    let bytes = read_limited_body(response, MAX_CHECKSUMS_BYTES, "SHA256SUMS").await?;
    String::from_utf8(bytes).map_err(|_| "SHA256SUMS is not valid UTF-8.".to_string())
}

fn checksum_for_file(content: &str, file_name: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let digest = parts.next()?.trim();
        let remainder = parts.next()?.trim_start();
        let listed_name = remainder.strip_prefix('*').unwrap_or(remainder).trim();
        if digest.len() == 64
            && digest.chars().all(|character| character.is_ascii_hexdigit())
            && listed_name == file_name
        {
            return Some(digest.to_ascii_lowercase());
        }
    }
    None
}

fn select_latest_release(releases: Vec<GithubRelease>) -> Option<(Version, GithubRelease)> {
    releases
        .into_iter()
        .filter(|release| !release.draft)
        .filter_map(|release| parse_tag_version(&release.tag_name).map(|version| (version, release)))
        .max_by(|left, right| left.0.cmp(&right.0))
}

fn select_asset(
    assets: &[GithubAsset],
    platform: UpdatePlatform,
) -> Option<&GithubAsset> {
    let mut selected: Option<(u8, &GithubAsset)> = None;
    for asset in assets {
        let Some(rank) = platform.asset_rank(&asset.name) else {
            continue;
        };
        if selected.is_none_or(|(best_rank, _)| rank > best_rank) {
            selected = Some((rank, asset));
        }
    }
    selected.map(|(_, asset)| asset)
}

fn build_release_info(
    source: &UpdateSource,
    version: &Version,
    release: &GithubRelease,
    asset: &GithubAsset,
    checksum: String,
    checksums_url: String,
) -> Result<UpdateReleaseInfo, String> {
    let notes_source = release.body.as_deref().unwrap_or("");
    let (notes, notes_truncated) = clean_release_text(notes_source, MAX_RELEASE_NOTES_CHARS);
    let name_source = release
        .name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(&release.tag_name);
    let (name, _) = clean_release_text(name_source, 200);
    let (published_at, _) = clean_release_text(release.published_at.as_deref().unwrap_or(""), 64);
    Ok(UpdateReleaseInfo {
        version: version.to_string(),
        tag: release.tag_name.clone(),
        name,
        channel: channel_for(version, release.prerelease),
        published_at,
        notes,
        notes_truncated,
        release_notes_url: format!("{}{}", source.release_page_prefix, release.tag_name),
        checksums_url,
        asset_name: asset.name.clone(),
        asset_size_bytes: asset.size,
        asset_sha256: checksum,
    })
}

async fn check_release(
    current_version: &str,
    source: &UpdateSource,
    platform: UpdatePlatform,
    client: &reqwest::Client,
) -> Result<(UpdateCheckOutcome, Option<PendingRelease>), String> {
    let current = Version::parse(current_version.trim_start_matches('v'))
        .map_err(|_| format!("The installed version \"{current_version}\" is not valid SemVer."))?;
    let releases = fetch_releases(client, source).await?;
    let Some((latest_version, release)) = select_latest_release(releases) else {
        return Ok((
            UpdateCheckOutcome {
                status: UpdateCheckStatus::UpToDate,
                current_version: current_version.to_string(),
                current_channel: RELEASE_CHANNEL.to_string(),
                latest_version: None,
                latest_channel: None,
                latest_tag: None,
                latest_published_at: None,
                signing_status: SIGNING_STATUS.to_string(),
                checked_at: now(),
                message: "No published releases were found to compare against.".to_string(),
                release: None,
            },
            None,
        ));
    };

    if latest_version <= current {
        let compare = if latest_version == current {
            format!(
                "You are running the latest published release ({}).",
                release.tag_name
            )
        } else {
            format!(
                "You are running {current_version}, which is newer than the latest published release {}.",
                release.tag_name
            )
        };
        return Ok((
            UpdateCheckOutcome {
                status: UpdateCheckStatus::UpToDate,
                current_version: current_version.to_string(),
                current_channel: RELEASE_CHANNEL.to_string(),
                latest_version: Some(latest_version.to_string()),
                latest_channel: Some(channel_for(&latest_version, release.prerelease)),
                latest_tag: Some(release.tag_name.clone()),
                latest_published_at: release.published_at.clone(),
                signing_status: SIGNING_STATUS.to_string(),
                checked_at: now(),
                message: compare,
                release: None,
            },
            None,
        ));
    }

    if !platform.supported() {
        return Err(format!(
            "Release {} is available, but in-app update checks are only supported on Windows x86_64 and Linux x86_64 preview builds. This {} build is not a normal-install target; download a supported preview or build from source.",
            release.tag_name,
            platform.description()
        ));
    }

    let asset = select_asset(&release.assets, platform).ok_or_else(|| {
        format!(
            "Release {} does not include a {} installer.",
            release.tag_name,
            platform.description()
        )
    })?;
    if asset.size == 0 || asset.size > MAX_ARTIFACT_BYTES {
        return Err(format!(
            "Release {} has an invalid installer size for {}.",
            release.tag_name, asset.name
        ));
    }
    let download_url =
        validate_http_url(&asset.browser_download_url, &source.download_prefix, "installer")?;
    let checksums_asset = release
        .assets
        .iter()
        .find(|candidate| candidate.name.eq_ignore_ascii_case(CHECKSUMS_ASSET_NAME))
        .ok_or_else(|| {
            format!(
                "Release {} does not publish a SHA256SUMS asset, so the download cannot be verified.",
                release.tag_name
            )
        })?;
    let checksums_url = validate_http_url(
        &checksums_asset.browser_download_url,
        &source.download_prefix,
        "SHA256SUMS",
    )?;
    let checksums = fetch_checksums(client, &checksums_url).await?;
    let checksum = checksum_for_file(&checksums, &asset.name).ok_or_else(|| {
        format!(
            "SHA256SUMS for release {} does not list {}.",
            release.tag_name, asset.name
        )
    })?;
    let info = build_release_info(
        source,
        &latest_version,
        &release,
        asset,
        checksum,
        checksums_url,
    )?;
    let outcome = UpdateCheckOutcome {
        status: UpdateCheckStatus::Available,
        current_version: current_version.to_string(),
        current_channel: RELEASE_CHANNEL.to_string(),
        latest_version: Some(latest_version.to_string()),
        latest_channel: Some(info.channel.clone()),
        latest_tag: Some(release.tag_name.clone()),
        latest_published_at: release.published_at.clone(),
        signing_status: SIGNING_STATUS.to_string(),
        checked_at: now(),
        message: format!(
            "Release {} is available for {}. Download it and install it manually after the SHA-256 checksum is verified.",
            release.tag_name,
            platform.description()
        ),
        release: Some(info.clone()),
    };
    Ok((
        outcome,
        Some(PendingRelease {
            info,
            download_url,
            platform,
        }),
    ))
}

/// Explicit, manual-only update check. Performs one HTTPS GET to the fixed
/// release list and, only when a newer release exists, one GET for SHA256SUMS.
pub(crate) async fn check_for_updates(
    current_version: &str,
    source: &UpdateSource,
    state: &mut UpdateState,
) -> Result<UpdateCheckOutcome, String> {
    state.pending = None;
    let client = build_client(source, CHECK_TIMEOUT)?;
    match check_release(current_version, source, UpdatePlatform::current(), &client).await {
        Ok((outcome, pending)) => {
            let keep_ready = match (&state.ready, &pending) {
                (Some(ready), Some(pending)) => ready.tag == pending.info.tag,
                _ => false,
            };
            if !keep_ready {
                state.ready = None;
            }
            state.latest = outcome.release.clone();
            state.pending = pending;
            Ok(outcome)
        }
        Err(error) => Err(error),
    }
}

fn validate_file_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.len() > 200
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains("..")
        || name
            .chars()
            .any(|character| character.is_control() || character == ':' || character == '"')
    {
        return Err("The release metadata has an invalid installer file name.".into());
    }
    Ok(())
}

fn validate_tag_directory(tag: &str) -> Result<(), String> {
    if tag.is_empty()
        || tag.len() > 64
        || tag == "."
        || tag == ".."
        || tag.contains("..")
        || tag.contains('/')
        || tag.contains('\\')
        || !tag
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '+'))
    {
        return Err("The release metadata has an invalid release tag.".into());
    }
    Ok(())
}

fn install_instructions(platform: UpdatePlatform, path: &Path) -> Vec<String> {
    let display = path.display();
    match platform {
        UpdatePlatform::WindowsX64 => vec![
            format!("Close Developaa, then run \"{display}\"."),
            "Reopen Developaa after the installer finishes. Projects, settings, and history stay in your Developaa data folder.".into(),
            "This preview installer is unsigned, so Windows may show an Unknown publisher or SmartScreen warning.".into(),
        ],
        UpdatePlatform::LinuxX64 => vec![
            format!("Close Developaa, then install the package with: sudo apt install \"{display}\""),
            "Reopen Developaa after installation. Projects, settings, and history stay in your Developaa data folder.".into(),
            "This preview package is unsigned. Verify it against SHA256SUMS on the GitHub release page before installing.".into(),
        ],
        UpdatePlatform::MacOs | UpdatePlatform::Unsupported => vec![
            "Install the downloaded package with your platform tooling, then reopen Developaa.".into(),
        ],
    }
}

/// Downloads the pending release to the user's Developaa update directory,
/// enforces the declared byte size, and verifies the SHA-256 digest from
/// SHA256SUMS. Nothing is executed or installed automatically.
pub(crate) async fn download_release<F>(
    pending: &PendingRelease,
    updates_root: &Path,
    source: &UpdateSource,
    mut on_progress: F,
) -> Result<UpdateDownloadOutcome, String>
where
    F: FnMut(UpdateProgress),
{
    validate_tag_directory(&pending.info.tag)?;
    validate_file_name(&pending.info.asset_name)?;
    let platform = pending.platform;
    if !platform.supported() {
        return Err(format!(
            "In-app update downloads are only supported on Windows x86_64 and Linux x86_64 preview builds. This {} build is not a normal-install target.",
            platform.description()
        ));
    }
    let client = build_client(source, DOWNLOAD_TIMEOUT)?;
    let response = client
        .get(&pending.download_url)
        .send()
        .await
        .map_err(|error| safe_request_error("The update download", &error))?;
    let status = response.status();
    if status.is_redirection() {
        return Err("The update download was redirected outside the allowed release hosts.".into());
    }
    if !status.is_success() {
        return Err(format!(
            "The update host returned HTTP {} for {}.",
            status.as_u16(),
            pending.info.asset_name
        ));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_ARTIFACT_BYTES)
    {
        return Err("The update download exceeds the 512 MB limit.".into());
    }

    let directory = updates_root.join(&pending.info.tag);
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create the update download directory: {error}"))?;
    let final_path = directory.join(&pending.info.asset_name);
    let part_path = directory.join(format!("{}.part", pending.info.asset_name));
    let _ = fs::remove_file(&part_path);
    let mut file = File::create(&part_path)
        .map_err(|error| format!("Could not create the update download file: {error}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut stream = response.bytes_stream();
    let expected_size = pending.info.asset_size_bytes;
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(chunk) => chunk,
            Err(_) => {
                let _ = fs::remove_file(&part_path);
                return Err("The update download was interrupted. Check your connection and try again.".into());
            }
        };
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > expected_size {
            drop(file);
            let _ = fs::remove_file(&part_path);
            return Err(format!(
                "The downloaded update is larger than the {} bytes declared by release {}.",
                expected_size, pending.info.tag
            ));
        }
        hasher.update(&chunk);
        if let Err(error) = file.write_all(&chunk) {
            drop(file);
            let _ = fs::remove_file(&part_path);
            return Err(format!("Could not save the update download: {error}"));
        }
        on_progress(UpdateProgress {
            file_name: pending.info.asset_name.clone(),
            downloaded_bytes: downloaded,
            total_bytes: expected_size,
        });
    }
    if let Err(error) = file.sync_all() {
        drop(file);
        let _ = fs::remove_file(&part_path);
        return Err(format!("Could not finish writing the update download: {error}"));
    }
    drop(file);
    if downloaded != expected_size {
        let _ = fs::remove_file(&part_path);
        return Err(format!(
            "The downloaded update is {downloaded} bytes, but release {} declared {expected_size} bytes. The download was discarded.",
            pending.info.tag
        ));
    }
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if digest != pending.info.asset_sha256 {
        let _ = fs::remove_file(&part_path);
        return Err(
            "The downloaded update did not match the SHA-256 checksum in SHA256SUMS. The download was discarded."
                .into(),
        );
    }
    let _ = fs::remove_file(&final_path);
    fs::rename(&part_path, &final_path)
        .map_err(|error| format!("Could not finalize the verified update download: {error}"))?;
    Ok(UpdateDownloadOutcome {
        version: pending.info.version.clone(),
        tag: pending.info.tag.clone(),
        file_name: pending.info.asset_name.clone(),
        path: final_path.to_string_lossy().to_string(),
        size_bytes: downloaded,
        sha256: digest,
        sha256_verified: true,
        signature_status: SIGNING_STATUS.to_string(),
        instructions: install_instructions(platform, &final_path),
    })
}

fn validate_downloaded_path(path: &Path, updates_root: &Path) -> Result<PathBuf, String> {
    let canonical_root = updates_root
        .canonicalize()
        .map_err(|_| "The update download folder is unavailable.".to_string())?;
    let canonical = path
        .canonicalize()
        .map_err(|_| "The downloaded update file is no longer available. Download it again.".to_string())?;
    if !canonical.starts_with(&canonical_root) || !canonical.is_file() {
        return Err("The downloaded update file is outside the Developaa update folder.".into());
    }
    Ok(canonical)
}

struct LaunchSpec {
    program: String,
    args: Vec<String>,
    raw_args: bool,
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

pub(crate) fn reveal_downloaded(path: &Path, updates_root: &Path) -> Result<(), String> {
    let canonical = validate_downloaded_path(path, updates_root)?;
    let display = canonical.to_string_lossy().into_owned();
    let spec = match UpdatePlatform::current() {
        UpdatePlatform::WindowsX64 => {
            if display.contains('"') || display.chars().any(char::is_control) {
                return Err("The downloaded update path cannot be revealed by Explorer.".into());
            }
            LaunchSpec {
                program: "explorer.exe".into(),
                args: vec![format!("/select,\"{display}\"")],
                raw_args: true,
            }
        }
        UpdatePlatform::MacOs => LaunchSpec {
            program: "open".into(),
            args: vec!["-R".into(), canonical.to_string_lossy().into_owned()],
            raw_args: false,
        },
        _ => {
            let folder = canonical
                .parent()
                .ok_or_else(|| "The downloaded update has no containing folder.".to_string())?;
            LaunchSpec {
                program: "xdg-open".into(),
                args: vec![folder.to_string_lossy().into_owned()],
                raw_args: false,
            }
        }
    };
    spawn_detached(&spec)
}

fn validate_release_link(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_URL_CHARS {
        return Err("The release link is invalid.".into());
    }
    if trimmed
        .chars()
        .any(|character| character.is_control() || character.is_whitespace())
    {
        return Err("The release link is invalid.".into());
    }
    let url = reqwest::Url::parse(trimmed).map_err(|_| "The release link is invalid.".to_string())?;
    if url.scheme() != "https"
        || url.host_str() != Some("github.com")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return Err("Only Developaa release links on github.com can be opened.".into());
    }
    let path = url.path();
    if path != "/ACT91/Developaa/releases"
        && !path.starts_with("/ACT91/Developaa/releases/")
    {
        return Err("Only Developaa release links on github.com can be opened.".into());
    }
    Ok(trimmed.to_string())
}

pub(crate) fn open_release_link(raw: &str) -> Result<(), String> {
    let url = validate_release_link(raw)?;
    let spec = match UpdatePlatform::current() {
        UpdatePlatform::WindowsX64 => LaunchSpec {
            program: "explorer.exe".into(),
            args: vec![url],
            raw_args: false,
        },
        UpdatePlatform::MacOs => LaunchSpec {
            program: "open".into(),
            args: vec![url],
            raw_args: false,
        },
        _ => LaunchSpec {
            program: "xdg-open".into(),
            args: vec![url],
            raw_args: false,
        },
    };
    spawn_detached(&spec)
}

/// Build an HTTP URL for a local TCP listener. Only loopback and unspecified
/// bind addresses are accepted; wildcard binds are opened through loopback.
fn local_service_url(address: &str, port: u16) -> Result<String, String> {
    if port == 0 {
        return Err("Only listening ports can be opened in the browser.".into());
    }
    let address = address
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']');
    let host = if address.eq_ignore_ascii_case("localhost") || address == "*" {
        "127.0.0.1".to_string()
    } else {
        match address.parse::<std::net::IpAddr>() {
            Ok(ip) if ip.is_loopback() => match ip {
                std::net::IpAddr::V6(_) => format!("[{ip}]"),
                std::net::IpAddr::V4(_) => ip.to_string(),
            },
            Ok(ip) if ip.is_unspecified() => "127.0.0.1".to_string(),
            _ => {
                return Err(
                    "Only local loopback listener addresses can be opened in the browser.".into(),
                )
            }
        }
    };
    Ok(format!("http://{host}:{port}/"))
}

pub(crate) fn open_local_service_url(address: &str, port: u16) -> Result<(), String> {
    let url = local_service_url(address, port)?;
    let spec = match UpdatePlatform::current() {
        UpdatePlatform::WindowsX64 => LaunchSpec {
            program: "explorer.exe".into(),
            args: vec![url],
            raw_args: false,
        },
        UpdatePlatform::MacOs => LaunchSpec {
            program: "open".into(),
            args: vec![url],
            raw_args: false,
        },
        _ => LaunchSpec {
            program: "xdg-open".into(),
            args: vec![url],
            raw_args: false,
        },
    };
    spawn_detached(&spec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;

    fn release_json(origin: &str, tag: &str, asset_name: &str, size: usize, _sha: &str) -> String {
        format!(
            r#"[{{"tag_name":"{tag}","name":"Developaa {tag}","draft":false,"prerelease":true,"body":"Fixes and improvements.","published_at":"2026-12-27T10:00:00Z","assets":[{{"name":"{asset_name}","size":{size},"browser_download_url":"{origin}/releases/download/{tag}/{asset_name}"}},{{"name":"SHA256SUMS","size":128,"browser_download_url":"{origin}/releases/download/{tag}/SHA256SUMS"}}]}}]"#
        )
    }

    #[test]
    fn parses_release_tags_and_orders_versions() {
        assert_eq!(parse_tag_version("v0.2.0").unwrap().to_string(), "0.2.0");
        assert_eq!(
            parse_tag_version("v0.1.0-preview.2").unwrap().to_string(),
            "0.1.0-preview.2"
        );
        assert!(parse_tag_version("../0.2.0").is_none());
        assert!(parse_tag_version("not-a-version").is_none());
        let releases = vec![
            GithubRelease {
                tag_name: "v0.1.0-preview.2".into(),
                name: None,
                draft: false,
                prerelease: true,
                body: None,
                published_at: None,
                assets: vec![],
            },
            GithubRelease {
                tag_name: "v0.2.0".into(),
                name: None,
                draft: false,
                prerelease: false,
                body: None,
                published_at: None,
                assets: vec![],
            },
            GithubRelease {
                tag_name: "v0.3.0".into(),
                name: None,
                draft: true,
                prerelease: false,
                body: None,
                published_at: None,
                assets: vec![],
            },
        ];
        let (version, release) = select_latest_release(releases).expect("latest release");
        assert_eq!(version.to_string(), "0.2.0");
        assert_eq!(release.tag_name, "v0.2.0");
    }

    #[test]
    fn chooses_platform_installer_and_prefers_windows_setup() {
        let assets = vec![
            GithubAsset {
                name: "Developaa_0.2.0_x64_en-US.msi".into(),
                size: 10,
                browser_download_url: "https://example.invalid/a.msi".into(),
            },
            GithubAsset {
                name: "Developaa_0.2.0_x64-setup.exe".into(),
                size: 10,
                browser_download_url: "https://example.invalid/setup.exe".into(),
            },
            GithubAsset {
                name: "Developaa_0.2.0_amd64.deb".into(),
                size: 10,
                browser_download_url: "https://example.invalid/a.deb".into(),
            },
        ];
        assert_eq!(
            select_asset(&assets, UpdatePlatform::WindowsX64)
                .unwrap()
                .name,
            "Developaa_0.2.0_x64-setup.exe"
        );
        assert_eq!(
            select_asset(&assets, UpdatePlatform::LinuxX64)
                .unwrap()
                .name,
            "Developaa_0.2.0_amd64.deb"
        );
        assert!(select_asset(&assets, UpdatePlatform::MacOs).is_none());
    }

    #[test]
    fn parses_sha256sums_strictly() {
        let content = format!(
            "{}  Developaa_0.2.0_x64-setup.exe\r\n{} *other.deb\n",
            "a".repeat(64),
            "b".repeat(64)
        );
        assert_eq!(
            checksum_for_file(content.as_str(), "Developaa_0.2.0_x64-setup.exe"),
            Some("a".repeat(64))
        );
        assert_eq!(
            checksum_for_file(content.as_str(), "other.deb"),
            Some("b".repeat(64))
        );
        assert_eq!(checksum_for_file(content.as_str(), "missing.deb"), None);
        assert_eq!(
            checksum_for_file("nothex  file.exe\n", "file.exe"),
            None
        );
    }

    #[test]
    fn validates_release_urls_and_link_allowlist() {
        let source = UpdateSource::production();
        assert!(validate_http_url(
            "https://github.com/ACT91/Developaa/releases/download/v0.2.0/a.exe",
            &source.download_prefix,
            "installer"
        )
        .is_ok());
        assert!(validate_http_url(
            "https://evil.example/ACT91/Developaa/releases/download/v0.2.0/a.exe",
            &source.download_prefix,
            "installer"
        )
        .is_err());
        assert!(validate_http_url(
            "http://github.com/ACT91/Developaa/releases/download/v0.2.0/a.exe",
            &source.download_prefix,
            "installer"
        )
        .is_err());
        assert!(validate_release_link(RELEASES_PAGE_URL).is_ok());
        assert!(validate_release_link(
            "https://github.com/ACT91/Developaa/releases/tag/v0.2.0"
        )
        .is_ok());
        assert!(validate_release_link("https://github.com/ACT91/Developaa/issues").is_err());
        assert!(validate_release_link("https://github.com/other/repo/releases").is_err());
        assert!(validate_release_link("file:///tmp/evil").is_err());
        assert!(validate_release_link("https://github.com@evil.example/releases").is_err());

        assert_eq!(
            local_service_url("127.0.0.1", 3000).as_deref(),
            Ok("http://127.0.0.1:3000/")
        );
        assert_eq!(
            local_service_url("localhost", 5173).as_deref(),
            Ok("http://127.0.0.1:5173/")
        );
        assert_eq!(
            local_service_url("*", 8080).as_deref(),
            Ok("http://127.0.0.1:8080/")
        );
        assert_eq!(
            local_service_url("0.0.0.0", 8080).as_deref(),
            Ok("http://127.0.0.1:8080/")
        );
        assert_eq!(
            local_service_url("::1", 4173).as_deref(),
            Ok("http://[::1]:4173/")
        );
        assert_eq!(
            local_service_url("::", 4173).as_deref(),
            Ok("http://127.0.0.1:4173/")
        );
        assert!(local_service_url("192.168.1.20", 3000).is_err());
        assert!(local_service_url("example.com", 3000).is_err());
        assert!(local_service_url("127.0.0.1", 0).is_err());
    }

    #[test]
    fn rejects_unsafe_file_and_tag_names() {
        assert!(validate_file_name("Developaa_0.2.0_x64-setup.exe").is_ok());
        assert!(validate_file_name("../evil.exe").is_err());
        assert!(validate_file_name("sub/evil.exe").is_err());
        assert!(validate_file_name("evil.exe").is_ok());
        assert!(validate_tag_directory("v0.2.0-preview.1").is_ok());
        assert!(validate_tag_directory("../v0.2.0").is_err());
        assert!(validate_tag_directory("v0.2.0/../x").is_err());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn checks_available_release_and_downloads_verified_artifact() {
        let asset_name = "Developaa_0.2.0_x64-setup.exe";
        let bytes = b"verified preview installer fixture".to_vec();
        let digest: String = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let hits = Arc::new(AtomicUsize::new(0));
        // Bind first so the release JSON can contain the real fixture origin.
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind update fixture");
        let address = listener.local_addr().expect("fixture address");
        let origin = format!("http://{address}");
        let release_body = release_json(&origin, "v0.2.0", asset_name, bytes.len(), &digest);
        let checksums = format!("{digest}  {asset_name}\n");
        let asset_bytes = bytes.clone();
        let asset_path = format!("/releases/download/v0.2.0/{asset_name}");
        let checksum_path = "/releases/download/v0.2.0/SHA256SUMS".to_string();
        let hit_counter = hits.clone();
        let server = thread::spawn(move || {
            let routes: Vec<(String, Vec<u8>, &'static str)> = vec![
                ("/releases".into(), release_body.clone().into_bytes(), "application/json"),
                (checksum_path, checksums.into_bytes(), "text/plain"),
                (asset_path, asset_bytes.clone(), "application/octet-stream"),
            ];
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                hit_counter.fetch_add(1, Ordering::SeqCst);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut request = Vec::new();
                let mut buffer = [0u8; 1024];
                loop {
                    match stream.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(count) => {
                            request.extend_from_slice(&buffer[..count]);
                            if request.windows(4).any(|window| window == b"\r\n\r\n") {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let request_line = String::from_utf8_lossy(&request)
                    .lines()
                    .next()
                    .unwrap_or("")
                    .to_string();
                let path = request_line.split_whitespace().nth(1).unwrap_or("");
                let Some((_, body, content_type)) =
                    routes.iter().find(|(route, _, _)| route == path)
                else {
                    let _ = stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    continue;
                };
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body);
                let _ = stream.flush();
            }
        });
        let source = UpdateSource::for_origin(&origin);
        let client = build_client(&source, Duration::from_secs(10)).expect("fixture client");
        let (outcome, pending) =
            check_release("0.1.0", &source, UpdatePlatform::WindowsX64, &client)
                .await
                .expect("check fixture release");
        assert_eq!(outcome.status, UpdateCheckStatus::Available);
        assert!(outcome.message.contains("Windows x86_64"));
        let release = outcome.release.expect("release details");
        assert_eq!(release.version, "0.2.0");
        assert_eq!(release.channel, "preview");
        assert_eq!(release.asset_name, asset_name);
        assert_eq!(release.asset_sha256, digest);
        assert_eq!(
            release.release_notes_url,
            format!("{origin}/releases/tag/v0.2.0")
        );
        let pending = pending.expect("pending update");
        assert_eq!(pending.download_url, format!("{origin}/releases/download/v0.2.0/{asset_name}"));

        let updates_root = std::env::temp_dir().join(format!(
            "developaa-update-test-{}",
            uuid::Uuid::new_v4()
        ));
        let progress = Arc::new(Mutex::new(Vec::new()));
        let progress_sink = progress.clone();
        let downloaded = download_release(&pending, &updates_root, &source, move |event| {
            progress_sink.lock().unwrap().push(event);
        })
        .await
        .expect("download verified fixture");
        assert!(downloaded.sha256_verified);
        assert_eq!(downloaded.sha256, digest);
        assert_eq!(downloaded.size_bytes, bytes.len() as u64);
        assert_eq!(fs::read(&downloaded.path).expect("downloaded bytes"), bytes);
        assert_eq!(
            progress.lock().unwrap().last().unwrap().downloaded_bytes,
            bytes.len() as u64
        );
        assert!(validate_downloaded_path(Path::new(&downloaded.path), &updates_root).is_ok());
        let _ = fs::remove_dir_all(&updates_root);
        drop(server);
        assert!(hits.load(Ordering::SeqCst) >= 3);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn reports_up_to_date_and_does_not_download_checksums() {
        let hits = Arc::new(AtomicUsize::new(0));
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind update fixture");
        let address = listener.local_addr().expect("fixture address");
        let origin = format!("http://{address}");
        let body = r#"[{"tag_name":"v0.1.0-preview.1","name":"Preview 1","draft":false,"prerelease":true,"body":"Preview notes","published_at":"2026-12-14T10:00:00Z","assets":[]}]"#;
        let hit_counter = hits.clone();
        let server = thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                hit_counter.fetch_add(1, Ordering::SeqCst);
                let mut request = Vec::new();
                let mut buffer = [0u8; 1024];
                loop {
                    match stream.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(count) => {
                            request.extend_from_slice(&buffer[..count]);
                            if request.windows(4).any(|window| window == b"\r\n\r\n") {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body.as_bytes());
                let _ = stream.flush();
            }
        });
        let source = UpdateSource::for_origin(&origin);
        let client = build_client(&source, Duration::from_secs(10)).expect("fixture client");
        let (outcome, pending) =
            check_release("0.1.0", &source, UpdatePlatform::WindowsX64, &client)
                .await
                .expect("up-to-date check");
        assert_eq!(outcome.status, UpdateCheckStatus::UpToDate);
        assert!(pending.is_none());
        assert!(outcome.message.contains("newer than the latest published release"));
        assert!(outcome.release.is_none());
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        drop(server);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn rejects_tampered_artifact() {
        let asset_name = "Developaa_0.2.0_x64-setup.exe";
        let bytes = b"tampered installer".to_vec();
        let declared = "0".repeat(64);
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind tamper fixture");
        let address = listener.local_addr().expect("tamper address");
        let origin = format!("http://{address}");
        let release_body = release_json(&origin, "v0.2.0", asset_name, bytes.len(), &declared);
        let checksums = format!("{declared}  {asset_name}\n");
        let asset_bytes = bytes.clone();
        let asset_path = format!("/releases/download/v0.2.0/{asset_name}");
        let server = thread::spawn(move || {
            let routes: Vec<(String, Vec<u8>, &'static str)> = vec![
                ("/releases".into(), release_body.into_bytes(), "application/json"),
                ("/releases/download/v0.2.0/SHA256SUMS".into(), checksums.into_bytes(), "text/plain"),
                (asset_path, asset_bytes, "application/octet-stream"),
            ];
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut request = Vec::new();
                let mut buffer = [0u8; 1024];
                loop {
                    match stream.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(count) => {
                            request.extend_from_slice(&buffer[..count]);
                            if request.windows(4).any(|window| window == b"\r\n\r\n") {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let request_line = String::from_utf8_lossy(&request)
                    .lines()
                    .next()
                    .unwrap_or("")
                    .to_string();
                let path = request_line.split_whitespace().nth(1).unwrap_or("");
                let Some((_, body, content_type)) =
                    routes.iter().find(|(route, _, _)| route == path)
                else {
                    let _ = stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    continue;
                };
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body);
                let _ = stream.flush();
            }
        });
        let source = UpdateSource::for_origin(&origin);
        let client = build_client(&source, Duration::from_secs(10)).expect("fixture client");
        let (outcome, pending) =
            check_release("0.1.0", &source, UpdatePlatform::WindowsX64, &client)
                .await
                .expect("check tamper fixture");
        assert_eq!(outcome.status, UpdateCheckStatus::Available);
        let pending = pending.expect("pending tamper fixture");
        let updates_root = std::env::temp_dir().join(format!(
            "developaa-update-tamper-{}",
            uuid::Uuid::new_v4()
        ));
        let error = download_release(&pending, &updates_root, &source, |_| {})
            .await
            .expect_err("tampered artifact must be rejected");
        assert!(error.contains("did not match the SHA-256 checksum"));
        assert!(!updates_root
            .join("v0.2.0")
            .join(asset_name)
            .exists());
        let _ = fs::remove_dir_all(&updates_root);
        drop(server);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn reports_unsupported_platform_for_newer_release() {
        let hits = Arc::new(AtomicUsize::new(0));
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind platform fixture");
        let address = listener.local_addr().expect("platform fixture address");
        let origin = format!("http://{address}");
        let body = release_json(
            &origin,
            "v0.2.0",
            "Developaa_0.2.0_x64-setup.exe",
            128,
            &"0".repeat(64),
        );
        let hit_counter = hits.clone();
        let server = thread::spawn(move || {
            let Some(Ok(mut stream)) = listener.incoming().next() else {
                return;
            };
            hit_counter.fetch_add(1, Ordering::SeqCst);
            let mut request = Vec::new();
            let mut buffer = [0u8; 1024];
            loop {
                match stream.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(count) => {
                        request.extend_from_slice(&buffer[..count]);
                        if request.windows(4).any(|window| window == b"\r\n\r\n") {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body.as_bytes());
            let _ = stream.flush();
        });
        let source = UpdateSource::for_origin(&origin);
        let client = build_client(&source, Duration::from_secs(10)).expect("fixture client");
        let error = check_release("0.1.0", &source, UpdatePlatform::MacOs, &client)
            .await
            .expect_err("macOS must be reported unsupported");
        assert!(error.contains("Windows x86_64 and Linux x86_64"));
        assert!(error.contains("macOS"));
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        drop(server);
    }

    #[test]
    fn debug_loopback_override_only_accepts_local_origins() {
        #[cfg(debug_assertions)]
        {
            assert!(UpdateSource::loopback_fixture("http://127.0.0.1:9876").is_some());
            assert!(UpdateSource::loopback_fixture("http://127.0.0.1:9876/").is_some());
            assert!(UpdateSource::loopback_fixture("https://127.0.0.1:9876").is_none());
            assert!(UpdateSource::loopback_fixture("http://example.com:9876").is_none());
            assert!(UpdateSource::loopback_fixture("http://127.0.0.1:9876/path").is_none());
            assert!(UpdateSource::loopback_fixture("http://127.0.0.1:9876?x=1").is_none());
            assert!(UpdateSource::loopback_fixture("http://127.0.0.1").is_none());
        }
    }

}
