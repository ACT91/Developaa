use serde::{Deserialize, Serialize};

use crate::types::{
    DashboardSnapshot, Diagnostic, EditorActivity, GitStatus, ProjectSnapshot, ProjectSummary,
    WorkspaceId,
};

pub mod method {
    pub const INITIALIZE: &str = "initialize";
    pub const PING: &str = "ping";

    pub const WORKSPACE_REGISTER: &str = "workspace/register";
    pub const WORKSPACE_UNREGISTER: &str = "workspace/unregister";
    pub const DIAGNOSTICS_PUBLISH: &str = "diagnostics/publish";
    pub const GIT_PUBLISH: &str = "git/publish";
    pub const ACTIVITY_PUBLISH: &str = "activity/publish";

    pub const PROJECT_GET: &str = "project/get";
    pub const PROJECT_LIST: &str = "project/list";
    pub const DASHBOARD_GET: &str = "dashboard/get";
    pub const DEPENDENCIES_GET: &str = "dependencies/get";
    pub const DEPENDENCIES_INSTALLED: &str = "dependencies/installed";
    pub const PORTS_LIST: &str = "ports/list";
    pub const ENVIRONMENT_INSPECT: &str = "environment/inspect";
    pub const ENVIRONMENT_TOOLS: &str = "environment/tools";
    pub const API_GET: &str = "api/get";
    pub const DATABASE_GET: &str = "database/get";
    pub const SERVICES_LIST: &str = "services/list";

    pub const PROJECT_UPDATED: &str = "project/updated";
    pub const PROJECTS_CHANGED: &str = "projects/changed";

    /// Methods an initialized connection can call, advertised in capabilities.
    pub const SUPPORTED: &[&str] = &[
        PING,
        WORKSPACE_REGISTER,
        WORKSPACE_UNREGISTER,
        DIAGNOSTICS_PUBLISH,
        GIT_PUBLISH,
        ACTIVITY_PUBLISH,
        PROJECT_GET,
        PROJECT_LIST,
        DASHBOARD_GET,
        DEPENDENCIES_GET,
        DEPENDENCIES_INSTALLED,
        PORTS_LIST,
        ENVIRONMENT_INSPECT,
        ENVIRONMENT_TOOLS,
        API_GET,
        DATABASE_GET,
        SERVICES_LIST,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClientInfo {
    pub name: String,
    pub version: String,
    /// "ide", "desktop" or "cli".
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitializeParams {
    pub token: String,
    pub protocol_version: String,
    /// Optional ordered list of other protocol versions the client can speak.
    #[serde(default)]
    pub supported_protocol_versions: Vec<String>,
    pub client: ClientInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RateLimitCapability {
    pub burst: u32,
    pub requests_per_second: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerCapabilities {
    pub diagnostics: bool,
    pub git: bool,
    pub activity: bool,
    pub analysis: bool,
    pub live_updates: bool,
    /// Request and notification methods this server dispatches after the
    /// handshake. Older engines may omit this list.
    #[serde(default)]
    pub supported_methods: Vec<String>,
    /// Per-connection token-bucket limit, when the engine advertises one.
    #[serde(default)]
    pub rate_limit: Option<RateLimitCapability>,
}

impl ServerCapabilities {
    pub fn supports_method(&self, method_name: &str) -> bool {
        self.supported_methods.is_empty()
            || self
                .supported_methods
                .iter()
                .any(|supported| supported == method_name)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitializeResult {
    pub protocol_version: String,
    pub server_version: String,
    pub capabilities: ServerCapabilities,
    pub connection_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceRegisterParams {
    pub workspace_id: WorkspaceId,
    pub path: String,
    #[serde(default)]
    pub ide: Option<crate::types::IdeInfo>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub framework: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceUnregisterParams {
    pub workspace_id: WorkspaceId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsPublishParams {
    pub workspace_id: WorkspaceId,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitPublishParams {
    pub workspace_id: WorkspaceId,
    pub status: GitStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityPublishParams {
    pub workspace_id: WorkspaceId,
    pub activity: EditorActivity,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGetParams {
    pub workspace_id: WorkspaceId,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EmptyParams {}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pong {
    pub version: String,
    pub uptime_seconds: u64,
}

pub type ProjectGetResult = ProjectSnapshot;
pub type ProjectListResult = Vec<ProjectSummary>;
pub type DashboardGetResult = DashboardSnapshot;
pub type WorkspaceRegisterResult = crate::types::ProjectInfo;
pub type DiagnosticsPublishResult = crate::types::AnalysisSummary;
pub type GitPublishResult = crate::types::ProjectSnapshot;
pub type ActivityPublishResult = ProjectSnapshot;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectUpdatedParams {
    pub snapshot: ProjectSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectsChangedParams {
    pub projects: Vec<ProjectSummary>,
}
