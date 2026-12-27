use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use developaa_analysis::Analyzer;
use developaa_api::{
    push_history, validate_workspace_state, validate_workspace_state_size, ApiCollection,
    ApiEnvironment, ApiExportDocument, ApiHistoryEntry, ApiImportSummary, ApiWorkspaceState,
};
use developaa_database::{
    push_history as push_database_history, validate_workspace_state as validate_database_state,
    validate_workspace_state_size as validate_database_state_size, DatabaseConnectionProfile,
    DatabaseHistoryEntry, DatabaseWorkspaceState,
};
use developaa_diagnostics::DiagnosticsManager;
use developaa_git::GitManager;
use developaa_projects::ProjectManager;
use developaa_protocol::methods::WorkspaceRegisterParams;
use developaa_protocol::types::{
    elapsed_seconds_since, now, AnalysisSummary, DashboardSnapshot, Diagnostic, DiagnosticCoverage,
    DiagnosticCoverageState, EditorActivity, GitStatus, IdeInfo, PriorityIssue, ProjectInfo,
    ProjectSnapshot, ProjectSummary, Severity, WorkspaceId,
};
use developaa_storage::Storage;
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, RwLock};

use crate::activity::ActivityManager;
use crate::error::{Error, Result};
use crate::events::CoreEvent;

/// Diagnostics older than this without a live connector connection are stale.
const DIAGNOSTIC_FRESHNESS_SECONDS: i64 = 15 * 60;

/// Persisted publication metadata. Runtime connection identity is never
/// persisted; after a restart a connector-sourced record is stale until the
/// connector publishes again.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredDiagnosticCoverage {
    #[serde(default)]
    last_published_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    extension_version: Option<String>,
    #[serde(default)]
    via_connector: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectorConnectionInfo {
    pub client_name: String,
    pub extension_version: String,
}

#[derive(Debug, Clone)]
struct ConnectorConnection {
    client_name: String,
    extension_version: String,
}

#[derive(Debug, Clone)]
struct DiagnosticCoverageRecord {
    last_published_at: Option<String>,
    source: Option<String>,
    extension_version: Option<String>,
    via_connector: bool,
    connection_id: Option<String>,
}

impl DiagnosticCoverageRecord {
    /// Diagnostics restored from storage written before coverage tracking
    /// existed. They are real stored findings, but they have no current source.
    fn legacy() -> Self {
        Self {
            last_published_at: None,
            source: None,
            extension_version: None,
            via_connector: true,
            connection_id: None,
        }
    }

    fn from_stored(stored: StoredDiagnosticCoverage) -> Self {
        Self {
            last_published_at: stored.last_published_at,
            source: stored.source,
            extension_version: stored.extension_version,
            via_connector: stored.via_connector,
            connection_id: None,
        }
    }

    fn stored(&self) -> StoredDiagnosticCoverage {
        StoredDiagnosticCoverage {
            last_published_at: self.last_published_at.clone(),
            source: self.source.clone(),
            extension_version: self.extension_version.clone(),
            via_connector: self.via_connector,
        }
    }

    fn view(&self) -> DiagnosticCoverage {
        let state = if self.connection_id.is_some() {
            DiagnosticCoverageState::Connected
        } else if self.via_connector || self.last_published_at.is_none() {
            DiagnosticCoverageState::Stale
        } else if self
            .last_published_at
            .as_deref()
            .and_then(elapsed_seconds_since)
            .is_some_and(|elapsed| elapsed <= DIAGNOSTIC_FRESHNESS_SECONDS)
        {
            DiagnosticCoverageState::Collected
        } else {
            DiagnosticCoverageState::Stale
        };

        DiagnosticCoverage {
            state,
            last_published_at: self.last_published_at.clone(),
            source: self.source.clone(),
            extension_version: self.extension_version.clone(),
        }
    }
}

/// Shared state for the local engine. Cheap to clone behind an `Arc`; all
/// mutable state is internally synchronized.
pub struct Core {
    projects: RwLock<ProjectManager>,
    diagnostics: RwLock<DiagnosticsManager>,
    diagnostic_coverage: RwLock<HashMap<WorkspaceId, DiagnosticCoverageRecord>>,
    connector_connections: RwLock<HashMap<String, ConnectorConnection>>,
    git: RwLock<GitManager>,
    activity: RwLock<ActivityManager>,
    api_states: RwLock<HashMap<WorkspaceId, ApiWorkspaceState>>,
    database_states: RwLock<HashMap<WorkspaceId, DatabaseWorkspaceState>>,
    storage: Storage,
    events: broadcast::Sender<CoreEvent>,
    started_at: Instant,
    data_dir: PathBuf,
}

impl Core {
    pub fn open(data_dir: impl AsRef<Path>) -> Result<Self> {
        let storage = Storage::open(data_dir.as_ref())?;
        let mut projects = ProjectManager::new();
        let mut diagnostics = DiagnosticsManager::new();
        let mut diagnostic_coverage = HashMap::new();
        let mut git = GitManager::new();
        let mut activity = ActivityManager::new();
        let mut api_states = HashMap::new();
        let mut database_states = HashMap::new();

        for id in storage.workspace_ids()? {
            if let Some(project) = storage.get_workspace_data::<ProjectInfo>(&id, "project")? {
                projects.restore([project]);
            }
            let stored_diagnostics =
                storage.get_workspace_data::<Vec<Diagnostic>>(&id, "diagnostics")?;
            let had_diagnostics = stored_diagnostics.is_some();
            if let Some(items) = stored_diagnostics {
                diagnostics.restore([(id.clone(), items)]);
            }
            if let Some(coverage) = storage
                .get_workspace_data::<StoredDiagnosticCoverage>(&id, "diagnostic_coverage")?
            {
                diagnostic_coverage
                    .insert(id.clone(), DiagnosticCoverageRecord::from_stored(coverage));
            } else if had_diagnostics {
                diagnostic_coverage.insert(id.clone(), DiagnosticCoverageRecord::legacy());
            }
            if let Some(status) = storage.get_workspace_data::<GitStatus>(&id, "git")? {
                git.restore([(id.clone(), status)]);
            }
            if let Some(activity_entry) =
                storage.get_workspace_data::<EditorActivity>(&id, "activity")?
            {
                activity.restore([(id.clone(), activity_entry)]);
            }
            if let Some(api_state) = storage.get_workspace_data::<ApiWorkspaceState>(&id, "api")? {
                // Only restore API state that satisfies current validation and
                // size bounds so corrupt records cannot bypass persistence
                // invariants. Invalid records are ignored until overwritten.
                if validate_workspace_state(&api_state).is_ok()
                    && validate_workspace_state_size(&api_state).is_ok()
                {
                    api_states.insert(id.clone(), api_state);
                }
            }
            if let Some(database_state) =
                storage.get_workspace_data::<DatabaseWorkspaceState>(&id, "database")?
            {
                if validate_database_state(&database_state).is_ok()
                    && validate_database_state_size(&database_state).is_ok()
                {
                    database_states.insert(id.clone(), database_state);
                }
            }
        }

        let (events, _) = broadcast::channel(256);

        Ok(Self {
            projects: RwLock::new(projects),
            diagnostics: RwLock::new(diagnostics),
            diagnostic_coverage: RwLock::new(diagnostic_coverage),
            connector_connections: RwLock::new(HashMap::new()),
            git: RwLock::new(git),
            activity: RwLock::new(activity),
            api_states: RwLock::new(api_states),
            database_states: RwLock::new(database_states),
            storage,
            events,
            started_at: Instant::now(),
            data_dir: data_dir.as_ref().to_path_buf(),
        })
    }

    pub fn open_default() -> Result<Self> {
        Self::open(developaa_common::paths::data_dir())
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CoreEvent> {
        self.events.subscribe()
    }

    pub fn uptime_seconds(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }

    pub async fn register_workspace(&self, params: WorkspaceRegisterParams) -> Result<ProjectInfo> {
        let project = {
            let mut projects = self.projects.write().await;
            projects.register(params.path, params.ide, params.language, params.framework)?
        };

        self.storage
            .set_workspace_data(&project.id, "project", &project)?;
        // Collect git state in the engine so a project does not depend on an
        // IDE connector being open before it has repository information.
        let _ = self.refresh_git(&project.id).await;
        self.emit(CoreEvent::ProjectsChanged(self.list_projects().await));

        self.project(&project.id).await
    }

    pub async fn unregister_workspace(&self, workspace_id: &WorkspaceId) -> Result<()> {
        {
            let mut projects = self.projects.write().await;
            projects.unregister(workspace_id)?;
        }
        {
            let mut diagnostics = self.diagnostics.write().await;
            diagnostics.remove(workspace_id);
        }
        {
            let mut coverage = self.diagnostic_coverage.write().await;
            coverage.remove(workspace_id);
        }
        {
            let mut git = self.git.write().await;
            git.remove(workspace_id);
        }
        {
            let mut activity = self.activity.write().await;
            activity.remove(workspace_id);
        }
        {
            let mut api_states = self.api_states.write().await;
            api_states.remove(workspace_id);
        }
        {
            let mut database_states = self.database_states.write().await;
            database_states.remove(workspace_id);
        }

        self.storage.delete_workspace(workspace_id)?;
        self.emit(CoreEvent::ProjectRemoved(workspace_id.clone()));
        self.emit(CoreEvent::ProjectsChanged(self.list_projects().await));
        Ok(())
    }

    /// Track an initialized IPC connection so diagnostics it publishes are
    /// attributed to a live connector until that connection closes. The client
    /// name identifies the editor; the client version is the connector version
    /// reported during `initialize`.
    pub async fn register_connector_connection(
        &self,
        connection_id: &str,
        client_name: &str,
        extension_version: &str,
    ) {
        self.connector_connections.write().await.insert(
            connection_id.to_string(),
            ConnectorConnection {
                client_name: client_name.to_string(),
                extension_version: extension_version.to_string(),
            },
        );
    }

    /// Snapshot of currently initialized connector connections for desktop
    /// status surfaces. Connection ids and tokens are not exposed.
    pub async fn active_connector_connections(&self) -> Vec<ConnectorConnectionInfo> {
        let mut connections: Vec<_> = self
            .connector_connections
            .read()
            .await
            .values()
            .map(|connection| ConnectorConnectionInfo {
                client_name: connection.client_name.clone(),
                extension_version: connection.extension_version.clone(),
            })
            .collect();
        connections.sort_by(|left, right| {
            left.client_name
                .cmp(&right.client_name)
                .then_with(|| left.extension_version.cmp(&right.extension_version))
        });
        connections
    }

    /// Mark workspaces whose last diagnostics came from this connection as
    /// stale as soon as the connector disconnects.
    pub async fn disconnect_connector_connection(&self, connection_id: &str) {
        self.connector_connections
            .write()
            .await
            .remove(connection_id);

        let affected = {
            let mut records = self.diagnostic_coverage.write().await;
            let mut affected = Vec::new();
            for (workspace_id, record) in records.iter_mut() {
                if record.connection_id.as_deref() == Some(connection_id) {
                    record.connection_id = None;
                    let _ = self.storage.set_workspace_data(
                        workspace_id,
                        "diagnostic_coverage",
                        &record.stored(),
                    );
                    affected.push(workspace_id.clone());
                }
            }
            affected
        };

        if affected.is_empty() {
            return;
        }
        for workspace_id in &affected {
            if let Ok(snapshot) = self.snapshot(workspace_id).await {
                self.emit(CoreEvent::ProjectUpdated(Box::new(snapshot)));
            }
        }
        self.emit(CoreEvent::ProjectsChanged(self.list_projects().await));
    }

    /// Publish diagnostics without a persistent connector connection. The
    /// collection is fresh for a bounded window and then becomes stale.
    pub async fn publish_diagnostics(
        &self,
        workspace_id: &WorkspaceId,
        diagnostics: Vec<Diagnostic>,
    ) -> Result<ProjectSnapshot> {
        self.store_diagnostics(workspace_id, diagnostics, None)
            .await
    }

    /// Publish diagnostics from an active connector connection. Coverage stays
    /// `connected` until that connection closes or publishes again.
    pub async fn publish_diagnostics_from_connector(
        &self,
        connection_id: &str,
        workspace_id: &WorkspaceId,
        diagnostics: Vec<Diagnostic>,
    ) -> Result<ProjectSnapshot> {
        let source = {
            let connections = self.connector_connections.read().await;
            connections.get(connection_id).cloned()
        };
        let Some(connection) = source else {
            return Err(Error::InvalidRequest(
                "connector connection is not active".to_string(),
            ));
        };
        self.store_diagnostics(
            workspace_id,
            diagnostics,
            Some((connection_id.to_string(), connection)),
        )
        .await
    }

    async fn store_diagnostics(
        &self,
        workspace_id: &WorkspaceId,
        diagnostics: Vec<Diagnostic>,
        connector: Option<(String, ConnectorConnection)>,
    ) -> Result<ProjectSnapshot> {
        let project = self.project(workspace_id).await?;
        let stored = {
            let mut manager = self.diagnostics.write().await;
            manager.publish(
                workspace_id,
                Some(Path::new(&project.root_path)),
                diagnostics,
            )?
        };

        let (source, extension_version, via_connector, connection_id) = match connector {
            Some((connection_id, connection)) => (
                Some(connection.client_name),
                Some(connection.extension_version),
                true,
                Some(connection_id),
            ),
            None => (None, None, false, None),
        };
        let record = DiagnosticCoverageRecord {
            last_published_at: Some(now()),
            source,
            extension_version,
            via_connector,
            connection_id,
        };
        {
            let mut coverage = self.diagnostic_coverage.write().await;
            coverage.insert(workspace_id.clone(), record.clone());
        }
        self.storage
            .set_workspace_data(workspace_id, "diagnostic_coverage", &record.stored())?;
        self.storage
            .set_workspace_data(workspace_id, "diagnostics", &stored)?;
        self.touch(workspace_id).await?;
        let snapshot = self.snapshot(workspace_id).await?;
        self.emit(CoreEvent::ProjectUpdated(Box::new(snapshot.clone())));
        Ok(snapshot)
    }

    async fn diagnostic_coverage(&self, workspace_id: &WorkspaceId) -> DiagnosticCoverage {
        let records = self.diagnostic_coverage.read().await;
        records
            .get(workspace_id)
            .map(DiagnosticCoverageRecord::view)
            .unwrap_or_default()
    }

    pub async fn publish_git(&self, workspace_id: &WorkspaceId, status: GitStatus) -> Result<()> {
        self.store_git(workspace_id, status, false).await
    }

    /// Store connector-provided branch and change counts. The connector does not
    /// collect file-level detail or commit history, so keep the engine's latest
    /// read-only sample instead of clearing it.
    pub async fn publish_git_from_connector(
        &self,
        workspace_id: &WorkspaceId,
        status: GitStatus,
    ) -> Result<()> {
        self.store_git(workspace_id, status, true).await
    }

    async fn store_git(
        &self,
        workspace_id: &WorkspaceId,
        mut status: GitStatus,
        preserve_detail: bool,
    ) -> Result<()> {
        self.project(workspace_id).await?;
        {
            let existing = { self.git.read().await.get(workspace_id).cloned() };
            if preserve_detail && status.is_repository {
                if let Some(existing) = existing {
                    if status.changed_file_details.is_empty() {
                        status.changed_file_details = existing.changed_file_details;
                        if !status.changed_file_details.is_empty() {
                            status.changed_files = status
                                .changed_file_details
                                .iter()
                                .map(|file| file.path.clone())
                                .collect();
                        }
                    }
                    if status.recent_commits.is_empty() {
                        status.recent_commits = existing.recent_commits;
                    }
                }
            }
            let mut manager = self.git.write().await;
            manager.publish(workspace_id, status.clone());
        }
        self.storage
            .set_workspace_data(workspace_id, "git", &status)?;
        self.touch(workspace_id).await?;
        let snapshot = self.snapshot(workspace_id).await?;
        self.emit(CoreEvent::ProjectUpdated(Box::new(snapshot)));
        Ok(())
    }

    /// Collect repository state directly with the developer's local git
    /// executable. The IDE connector can still publish fresher state, but the
    /// engine remains useful when no editor is connected.
    pub async fn refresh_git(&self, workspace_id: &WorkspaceId) -> Result<GitStatus> {
        let project = self.project(workspace_id).await?;
        let root = PathBuf::from(&project.root_path);
        let status = tokio::task::spawn_blocking(move || developaa_git::collect_status(&root))
            .await
            .map_err(|error| Error::Internal(format!("git collector task failed: {error}")))??;
        self.publish_git(workspace_id, status.clone()).await?;
        Ok(status)
    }

    pub async fn dependencies(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<developaa_projects::DependencyInventory> {
        let project = self.project(workspace_id).await?;
        let root = PathBuf::from(&project.root_path);
        tokio::task::spawn_blocking(move || developaa_projects::dependency_inventory(&root))
            .await
            .map_err(|error| Error::Internal(format!("dependency inventory task failed: {error}")))
    }

    /// Read local `node_modules` package metadata for direct
    /// registry-identified npm entries resolved by `package-lock.json`,
    /// `pnpm-lock.yaml`, or `yarn.lock`.
    ///
    /// This explicit action performs no network access and writes nothing.
    pub async fn installed_dependencies(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<developaa_projects::installed::InstalledReport> {
        let project = self.project(workspace_id).await?;
        let root = PathBuf::from(&project.root_path);
        let checked_at = now();
        tokio::task::spawn_blocking(move || {
            let inventory = developaa_projects::dependency_inventory(&root);
            developaa_projects::installed::inspect(&root, &inventory.locked, checked_at)
        })
        .await
        .map_err(|error| {
            Error::Internal(format!("installed dependency check task failed: {error}"))
        })?
        .map_err(Error::Internal)
    }

    pub async fn publish_activity(
        &self,
        workspace_id: &WorkspaceId,
        activity: EditorActivity,
    ) -> Result<ProjectSnapshot> {
        self.project(workspace_id).await?;
        {
            let mut manager = self.activity.write().await;
            manager.publish(workspace_id, activity.clone());
        }
        self.storage
            .set_workspace_data(workspace_id, "activity", &activity)?;
        let snapshot = self.snapshot(workspace_id).await?;
        self.emit(CoreEvent::ProjectUpdated(Box::new(snapshot.clone())));
        Ok(snapshot)
    }

    pub async fn api_state(&self, workspace_id: &WorkspaceId) -> Result<ApiWorkspaceState> {
        self.project(workspace_id).await?;
        let state = self.api_states.read().await;
        Ok(state.get(workspace_id).cloned().unwrap_or_default())
    }

    /// Persist collections and environments while preserving request history.
    /// Secret values live in the OS credential store owned by the desktop
    /// shell, never in this state record.
    pub async fn save_api_workspace(
        &self,
        workspace_id: &WorkspaceId,
        collections: Vec<ApiCollection>,
        environments: Vec<ApiEnvironment>,
    ) -> Result<ApiWorkspaceState> {
        self.project(workspace_id).await?;
        let mut states = self.api_states.write().await;
        let previous = states.get(workspace_id).cloned().unwrap_or_default();
        let state = ApiWorkspaceState {
            collections,
            environments,
            history: previous.history,
        };
        validate_workspace_state(&state).map_err(Error::InvalidRequest)?;
        validate_workspace_state_size(&state).map_err(Error::InvalidRequest)?;
        self.storage
            .set_workspace_data(workspace_id, "api", &state)?;
        states.insert(workspace_id.clone(), state.clone());
        Ok(state)
    }

    pub async fn record_api_history(
        &self,
        workspace_id: &WorkspaceId,
        entry: ApiHistoryEntry,
    ) -> Result<ApiWorkspaceState> {
        self.project(workspace_id).await?;
        let mut states = self.api_states.write().await;
        let mut state = states.get(workspace_id).cloned().unwrap_or_default();
        push_history(&mut state, entry).map_err(Error::InvalidRequest)?;
        validate_workspace_state_size(&state).map_err(Error::InvalidRequest)?;
        self.storage
            .set_workspace_data(workspace_id, "api", &state)?;
        states.insert(workspace_id.clone(), state.clone());
        Ok(state)
    }

    pub async fn clear_api_history(&self, workspace_id: &WorkspaceId) -> Result<ApiWorkspaceState> {
        self.project(workspace_id).await?;
        let mut states = self.api_states.write().await;
        let mut state = states.get(workspace_id).cloned().unwrap_or_default();
        developaa_api::clear_history(&mut state);
        self.storage
            .set_workspace_data(workspace_id, "api", &state)?;
        states.insert(workspace_id.clone(), state.clone());
        Ok(state)
    }

    /// Merge a validated import document into the workspace without
    /// overwriting existing collections or environments.
    pub async fn import_api_workspace(
        &self,
        workspace_id: &WorkspaceId,
        document: &ApiExportDocument,
    ) -> Result<(ApiWorkspaceState, ApiImportSummary)> {
        self.project(workspace_id).await?;
        let mut states = self.api_states.write().await;
        let mut state = states.get(workspace_id).cloned().unwrap_or_default();
        let summary =
            developaa_api::merge_import(&mut state, document).map_err(Error::InvalidRequest)?;
        self.storage
            .set_workspace_data(workspace_id, "api", &state)?;
        states.insert(workspace_id.clone(), state.clone());
        Ok((state, summary))
    }

    pub async fn database_state(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<DatabaseWorkspaceState> {
        self.project(workspace_id).await?;
        let state = self.database_states.read().await;
        Ok(state.get(workspace_id).cloned().unwrap_or_default())
    }

    /// Persist saved connection profiles while preserving query history.
    /// Passwords live in the OS credential store owned by the desktop shell,
    /// never in this state record.
    pub async fn save_database_workspace(
        &self,
        workspace_id: &WorkspaceId,
        profiles: Vec<DatabaseConnectionProfile>,
    ) -> Result<DatabaseWorkspaceState> {
        self.project(workspace_id).await?;
        let mut states = self.database_states.write().await;
        let previous = states.get(workspace_id).cloned().unwrap_or_default();
        let state = DatabaseWorkspaceState {
            profiles,
            history: previous.history,
        };
        validate_database_state(&state).map_err(Error::InvalidRequest)?;
        validate_database_state_size(&state).map_err(Error::InvalidRequest)?;
        self.storage
            .set_workspace_data(workspace_id, "database", &state)?;
        states.insert(workspace_id.clone(), state.clone());
        Ok(state)
    }

    pub async fn record_database_history(
        &self,
        workspace_id: &WorkspaceId,
        entry: DatabaseHistoryEntry,
    ) -> Result<DatabaseWorkspaceState> {
        self.project(workspace_id).await?;
        let mut states = self.database_states.write().await;
        let mut state = states.get(workspace_id).cloned().unwrap_or_default();
        push_database_history(&mut state, entry).map_err(Error::InvalidRequest)?;
        validate_database_state_size(&state).map_err(Error::InvalidRequest)?;
        self.storage
            .set_workspace_data(workspace_id, "database", &state)?;
        states.insert(workspace_id.clone(), state.clone());
        Ok(state)
    }

    pub async fn clear_database_history(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<DatabaseWorkspaceState> {
        self.project(workspace_id).await?;
        let mut states = self.database_states.write().await;
        let mut state = states.get(workspace_id).cloned().unwrap_or_default();
        developaa_database::clear_history(&mut state);
        self.storage
            .set_workspace_data(workspace_id, "database", &state)?;
        states.insert(workspace_id.clone(), state.clone());
        Ok(state)
    }

    pub async fn snapshot(&self, workspace_id: &WorkspaceId) -> Result<ProjectSnapshot> {
        let project = self.project(workspace_id).await?;
        let diagnostics = {
            let manager = self.diagnostics.read().await;
            manager.get(workspace_id).to_vec()
        };
        let git = {
            let manager = self.git.read().await;
            manager.get(workspace_id).cloned()
        };
        let activity = {
            let manager = self.activity.read().await;
            manager.get(workspace_id).cloned()
        };
        let coverage = self.diagnostic_coverage(workspace_id).await;

        Ok(ProjectSnapshot {
            analysis: Analyzer::analyze(&diagnostics, coverage.state),
            diagnostic_coverage: coverage,
            updated_at: project.last_seen_at.clone(),
            project,
            diagnostics,
            git,
            activity,
        })
    }

    pub async fn list_projects(&self) -> Vec<ProjectSummary> {
        let projects = {
            let manager = self.projects.read().await;
            manager.list()
        };

        let mut summaries = Vec::with_capacity(projects.len());
        for mut project in projects {
            project.available = Path::new(&project.root_path).is_dir();
            let diagnostics = {
                let manager = self.diagnostics.read().await;
                manager.get(&project.id).to_vec()
            };
            let git = {
                let manager = self.git.read().await;
                manager.get(&project.id).cloned()
            };
            let activity = {
                let manager = self.activity.read().await;
                manager.get(&project.id).cloned()
            };
            let coverage = self.diagnostic_coverage(&project.id).await;

            summaries.push(ProjectSummary {
                analysis: Analyzer::analyze(&diagnostics, coverage.state),
                diagnostic_coverage: coverage,
                updated_at: project.last_seen_at.clone(),
                id: project.id.clone(),
                name: project.name.clone(),
                root_path: project.root_path.clone(),
                language: project.language.clone(),
                framework: project.framework.clone(),
                ide: project.ide.clone(),
                available: project.available,
                last_seen_at: project.last_seen_at.clone(),
                git,
                activity,
            });
        }

        summaries
    }

    pub async fn dashboard(&self) -> DashboardSnapshot {
        let projects = self.list_projects().await;
        let total_projects = projects.len();
        let total_errors = projects.iter().map(|item| item.analysis.errors).sum();
        let total_warnings = projects.iter().map(|item| item.analysis.warnings).sum();
        let scores: Vec<u8> = projects
            .iter()
            .filter_map(|item| item.analysis.health_score)
            .collect();
        let diagnostics_covered_projects = scores.len();
        let average_health = if scores.is_empty() {
            None
        } else {
            Some(
                (scores.iter().map(|score| u32::from(*score)).sum::<u32>()
                    / diagnostics_covered_projects as u32) as u8,
            )
        };

        let mut priority_issues = Vec::new();
        {
            let diagnostics = self.diagnostics.read().await;
            for project in &projects {
                for diagnostic in diagnostics.get(&project.id) {
                    if diagnostic.severity == Severity::Error
                        || diagnostic.severity == Severity::Warning
                    {
                        priority_issues.push(PriorityIssue {
                            workspace_id: project.id.clone(),
                            project_name: project.name.clone(),
                            diagnostic: diagnostic.clone(),
                        });
                    }
                }
            }
        }
        priority_issues.sort_by(|left, right| {
            severity_rank(left.diagnostic.severity)
                .cmp(&severity_rank(right.diagnostic.severity))
                .then_with(|| left.project_name.cmp(&right.project_name))
                .then_with(|| left.diagnostic.file.cmp(&right.diagnostic.file))
                .then_with(|| left.diagnostic.line.cmp(&right.diagnostic.line))
        });
        priority_issues.truncate(25);

        DashboardSnapshot {
            projects,
            total_projects,
            total_errors,
            total_warnings,
            average_health,
            diagnostics_covered_projects,
            priority_issues,
            generated_at: now(),
        }
    }

    pub async fn project_exists(&self, workspace_id: &WorkspaceId) -> bool {
        self.projects.read().await.get(workspace_id).is_some()
    }

    pub fn emit(&self, event: CoreEvent) {
        let _ = self.events.send(event);
    }

    async fn project(&self, workspace_id: &WorkspaceId) -> Result<ProjectInfo> {
        let projects = self.projects.read().await;
        let mut project = projects
            .get(workspace_id)
            .cloned()
            .ok_or_else(|| Error::NotFound(workspace_id.to_string()))?;
        project.available = Path::new(&project.root_path).is_dir();
        Ok(project)
    }

    async fn touch(&self, workspace_id: &WorkspaceId) -> Result<ProjectInfo> {
        let project = {
            let mut projects = self.projects.write().await;
            projects
                .touch(workspace_id)
                .ok_or_else(|| Error::NotFound(workspace_id.to_string()))?
        };
        self.storage
            .set_workspace_data(workspace_id, "project", &project)?;
        Ok(project)
    }
}

impl std::fmt::Debug for Core {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Core")
            .field("data_dir", &self.data_dir)
            .finish_non_exhaustive()
    }
}

/// Convenience constructor used by the daemon and the desktop shell.
pub fn open_core(data_dir: Option<&Path>) -> Result<Arc<Core>> {
    let core = match data_dir {
        Some(path) => Core::open(path)?,
        None => Core::open_default()?,
    };
    Ok(Arc::new(core))
}

pub fn project_info_with_ide(
    id: WorkspaceId,
    path: String,
    ide: IdeInfo,
) -> WorkspaceRegisterParams {
    WorkspaceRegisterParams {
        workspace_id: id,
        path,
        ide: Some(ide),
        language: None,
        framework: None,
    }
}

pub fn summarize(diagnostics: &[Diagnostic], coverage: DiagnosticCoverageState) -> AnalysisSummary {
    Analyzer::analyze(diagnostics, coverage)
}

fn severity_rank(severity: Severity) -> u8 {
    match severity {
        Severity::Error => 0,
        Severity::Warning => 1,
        Severity::Information => 2,
        Severity::Hint => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use developaa_protocol::types::{GitChangedFile, GitCommit, Severity};
    use std::time::Duration;

    /// Sled releases its database-file lock from cleanup threads, so an
    /// immediate reopen in the same process can briefly observe the previous
    /// handle's lock. Production restarts run in a new process, where the OS
    /// has already released every descriptor. Retry only that transient error.
    fn reopen_core(data_dir: &Path) -> Core {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            match Core::open(data_dir) {
                Ok(core) => return core,
                Err(error)
                    if error.to_string().contains("could not acquire lock")
                        && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(error) => panic!("reopen after drop: {error}"),
            }
        }
    }

    #[tokio::test]
    async fn registers_and_updates_project() {
        let directory = tempfile::tempdir().expect("temp dir");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");
        std::fs::write(
            project_dir.join("package.json"),
            r#"{"dependencies":{"react":"18.0.0"},"devDependencies":{"typescript":"5.0.0"}}"#,
        )
        .expect("manifest");

        let core = Core::open(directory.path().join("data")).expect("core");
        let project = core
            .register_workspace(WorkspaceRegisterParams {
                workspace_id: WorkspaceId::new(),
                path: project_dir.to_string_lossy().to_string(),
                ide: Some(IdeInfo {
                    name: "VS Code".to_string(),
                    version: "1.90.0".to_string(),
                }),
                language: None,
                framework: None,
            })
            .await
            .expect("register");
        assert_eq!(project.language, "TypeScript");
        let id = project.id.clone();

        let snapshot = core
            .publish_diagnostics(
                &id,
                vec![Diagnostic {
                    file: project_dir
                        .join("src/app.tsx")
                        .to_string_lossy()
                        .to_string(),
                    severity: Severity::Error,
                    code: Some("TS2322".to_string()),
                    source: None,
                    message: "Type mismatch".to_string(),
                    line: 4,
                    column: 2,
                }],
            )
            .await
            .expect("publish");
        assert_eq!(snapshot.analysis.errors, 1);
        assert_eq!(snapshot.diagnostics[0].file, "src/app.tsx");
        assert_eq!(
            snapshot.diagnostic_coverage.state,
            DiagnosticCoverageState::Collected
        );
        assert!(snapshot
            .analysis
            .health_score
            .is_some_and(|score| score < 100));

        let dashboard = core.dashboard().await;
        assert_eq!(dashboard.total_projects, 1);
        assert_eq!(dashboard.total_errors, 1);
        assert_eq!(dashboard.diagnostics_covered_projects, 1);
        assert!(dashboard.average_health.is_some_and(|score| score < 100));
    }

    #[tokio::test]
    async fn empty_workspace_without_connector_has_no_health_score() {
        let directory = tempfile::tempdir().expect("temp dir");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");
        let core = Core::open(directory.path().join("data")).expect("core");
        let project = core
            .register_workspace(WorkspaceRegisterParams {
                workspace_id: WorkspaceId::new(),
                path: project_dir.to_string_lossy().to_string(),
                ide: None,
                language: None,
                framework: None,
            })
            .await
            .expect("register");
        let id = project.id.clone();

        let snapshot = core.snapshot(&id).await.expect("snapshot");
        assert_eq!(
            snapshot.diagnostic_coverage.state,
            DiagnosticCoverageState::NotCollected
        );
        assert_eq!(snapshot.diagnostic_coverage.last_published_at, None);
        assert_eq!(snapshot.analysis.health_score, None);
        assert_eq!(snapshot.analysis.total_diagnostics, 0);

        let dashboard = core.dashboard().await;
        assert_eq!(dashboard.total_projects, 1);
        assert_eq!(dashboard.average_health, None);
        assert_eq!(dashboard.diagnostics_covered_projects, 0);
    }

    #[tokio::test]
    async fn connector_diagnostics_are_connected_until_disconnect() {
        let directory = tempfile::tempdir().expect("temp dir");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");
        let core = Core::open(directory.path().join("data")).expect("core");
        let project = core
            .register_workspace(WorkspaceRegisterParams {
                workspace_id: WorkspaceId::new(),
                path: project_dir.to_string_lossy().to_string(),
                ide: None,
                language: None,
                framework: None,
            })
            .await
            .expect("register");
        let id = project.id.clone();

        core.register_connector_connection("conn-1", "Visual Studio Code", "0.1.0")
            .await;
        let snapshot = core
            .publish_diagnostics_from_connector("conn-1", &id, Vec::new())
            .await
            .expect("connector publish");
        assert_eq!(
            snapshot.diagnostic_coverage.state,
            DiagnosticCoverageState::Connected
        );
        assert_eq!(
            snapshot.diagnostic_coverage.source.as_deref(),
            Some("Visual Studio Code")
        );
        assert_eq!(
            snapshot.diagnostic_coverage.extension_version.as_deref(),
            Some("0.1.0")
        );
        assert!(snapshot.diagnostic_coverage.last_published_at.is_some());
        assert_eq!(snapshot.analysis.health_score, Some(100));
        assert_eq!(
            core.active_connector_connections().await,
            vec![ConnectorConnectionInfo {
                client_name: "Visual Studio Code".to_string(),
                extension_version: "0.1.0".to_string(),
            }]
        );

        let dashboard = core.dashboard().await;
        assert_eq!(dashboard.average_health, Some(100));
        assert_eq!(dashboard.diagnostics_covered_projects, 1);

        core.disconnect_connector_connection("conn-1").await;
        assert!(core.active_connector_connections().await.is_empty());
        let stale = core.snapshot(&id).await.expect("snapshot after disconnect");
        assert_eq!(
            stale.diagnostic_coverage.state,
            DiagnosticCoverageState::Stale
        );
        assert_eq!(
            stale.diagnostic_coverage.extension_version.as_deref(),
            Some("0.1.0")
        );
        assert_eq!(stale.analysis.health_score, None);
        assert_eq!(stale.diagnostics.len(), 0);
        let dashboard = core.dashboard().await;
        assert_eq!(dashboard.average_health, None);
        assert_eq!(dashboard.diagnostics_covered_projects, 0);
    }

    #[tokio::test]
    async fn connector_publish_requires_active_connection() {
        let directory = tempfile::tempdir().expect("temp dir");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");
        let core = Core::open(directory.path().join("data")).expect("core");
        let project = core
            .register_workspace(WorkspaceRegisterParams {
                workspace_id: WorkspaceId::new(),
                path: project_dir.to_string_lossy().to_string(),
                ide: None,
                language: None,
                framework: None,
            })
            .await
            .expect("register");
        let error = core
            .publish_diagnostics_from_connector("missing-connection", &project.id, Vec::new())
            .await
            .expect_err("inactive connection must not publish");
        assert!(error.to_string().contains("not active"));
    }

    #[tokio::test]
    async fn connectionless_collection_expires_to_stale() {
        let directory = tempfile::tempdir().expect("temp dir");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");
        let core = Core::open(directory.path().join("data")).expect("core");
        let project = core
            .register_workspace(WorkspaceRegisterParams {
                workspace_id: WorkspaceId::new(),
                path: project_dir.to_string_lossy().to_string(),
                ide: None,
                language: None,
                framework: None,
            })
            .await
            .expect("register");
        let id = project.id.clone();

        let snapshot = core
            .publish_diagnostics(&id, Vec::new())
            .await
            .expect("publish");
        assert_eq!(
            snapshot.diagnostic_coverage.state,
            DiagnosticCoverageState::Collected
        );
        assert_eq!(snapshot.analysis.health_score, Some(100));

        {
            let mut records = core.diagnostic_coverage.write().await;
            let record = records.get_mut(&id).expect("coverage record");
            record.last_published_at = Some("2020-01-01T00:00:00Z".to_string());
        }
        let stale = core.snapshot(&id).await.expect("snapshot");
        assert_eq!(
            stale.diagnostic_coverage.state,
            DiagnosticCoverageState::Stale
        );
        assert_eq!(stale.analysis.health_score, None);
        let dashboard = core.dashboard().await;
        assert_eq!(dashboard.average_health, None);
        assert_eq!(dashboard.diagnostics_covered_projects, 0);
    }

    #[tokio::test]
    async fn restored_connector_diagnostics_are_stale_without_live_connection() {
        let directory = tempfile::tempdir().expect("temp dir");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");
        let data_dir = directory.path().join("data");
        let id;
        {
            let core = Core::open(&data_dir).expect("core");
            let project = core
                .register_workspace(WorkspaceRegisterParams {
                    workspace_id: WorkspaceId::new(),
                    path: project_dir.to_string_lossy().to_string(),
                    ide: None,
                    language: None,
                    framework: None,
                })
                .await
                .expect("register");
            id = project.id.clone();
            core.register_connector_connection("conn-1", "Neovim", "0.2.0")
                .await;
            core.publish_diagnostics_from_connector("conn-1", &id, Vec::new())
                .await
                .expect("publish");
        }

        let core = reopen_core(&data_dir);
        let snapshot = core.snapshot(&id).await.expect("snapshot");
        assert_eq!(
            snapshot.diagnostic_coverage.state,
            DiagnosticCoverageState::Stale
        );
        assert_eq!(
            snapshot.diagnostic_coverage.source.as_deref(),
            Some("Neovim")
        );
        assert_eq!(
            snapshot.diagnostic_coverage.extension_version.as_deref(),
            Some("0.2.0")
        );
        assert!(snapshot.diagnostic_coverage.last_published_at.is_some());
        assert_eq!(snapshot.analysis.health_score, None);
    }

    #[tokio::test]
    async fn legacy_diagnostics_without_coverage_restore_as_stale() {
        let directory = tempfile::tempdir().expect("temp dir");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");
        let data_dir = directory.path().join("data");
        let id;
        {
            let core = Core::open(&data_dir).expect("core");
            let project = core
                .register_workspace(WorkspaceRegisterParams {
                    workspace_id: WorkspaceId::new(),
                    path: project_dir.to_string_lossy().to_string(),
                    ide: None,
                    language: None,
                    framework: None,
                })
                .await
                .expect("register");
            id = project.id.clone();
            core.storage
                .set_workspace_data(
                    &id,
                    "diagnostics",
                    &vec![Diagnostic {
                        file: "src/a.ts".to_string(),
                        severity: Severity::Error,
                        code: Some("TS2322".to_string()),
                        source: None,
                        message: "Type mismatch".to_string(),
                        line: 1,
                        column: 1,
                    }],
                )
                .expect("seed legacy diagnostics");
        }

        let core = reopen_core(&data_dir);
        let snapshot = core.snapshot(&id).await.expect("snapshot");
        assert_eq!(
            snapshot.diagnostic_coverage.state,
            DiagnosticCoverageState::Stale
        );
        assert_eq!(snapshot.diagnostics.len(), 1);
        assert_eq!(snapshot.analysis.errors, 1);
        assert_eq!(snapshot.analysis.health_score, None);
        let dashboard = core.dashboard().await;
        assert_eq!(dashboard.average_health, None);
        assert_eq!(dashboard.diagnostics_covered_projects, 0);
    }

    #[tokio::test]
    async fn persists_projects_across_restarts() {
        let directory = tempfile::tempdir().expect("temp dir");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");
        let data_dir = directory.path().join("data");
        let id;

        {
            let core = Core::open(&data_dir).expect("core");
            let project = core
                .register_workspace(WorkspaceRegisterParams {
                    workspace_id: WorkspaceId::new(),
                    path: project_dir.to_string_lossy().to_string(),
                    ide: None,
                    language: Some("Rust".to_string()),
                    framework: None,
                })
                .await
                .expect("register");
            id = project.id.clone();
            core.diagnostics
                .write()
                .await
                .publish(&id, None, Vec::new())
                .expect("diagnostics");
        }

        let core = reopen_core(&data_dir);
        let dashboard = core.dashboard().await;
        assert_eq!(dashboard.total_projects, 1);
        assert_eq!(dashboard.projects[0].id, id);
    }

    #[tokio::test]
    async fn connector_git_publication_preserves_engine_detail() {
        let directory = tempfile::tempdir().expect("temp dir");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");
        let core = Core::open(directory.path().join("data")).expect("core");
        let project = core
            .register_workspace(WorkspaceRegisterParams {
                workspace_id: WorkspaceId::new(),
                path: project_dir.to_string_lossy().to_string(),
                ide: None,
                language: None,
                framework: None,
            })
            .await
            .expect("register");
        let id = project.id.clone();

        let detailed = GitStatus {
            is_repository: true,
            changed_files: vec!["src/a.ts".into()],
            changed_file_details: vec![GitChangedFile {
                path: "src/a.ts".into(),
                index_status: "M".into(),
                worktree_status: ".".into(),
                ..GitChangedFile::default()
            }],
            recent_commits: vec![GitCommit {
                hash: "abc".into(),
                short_hash: "abc1234".into(),
                author: "Ada".into(),
                authored_at: "2026-12-15T09:00:00Z".into(),
                summary: "Add a.ts".into(),
            }],
            collected_at: now(),
            ..GitStatus::default()
        };
        core.publish_git(&id, detailed)
            .await
            .expect("engine publish");

        let connector = GitStatus {
            is_repository: true,
            collected_at: now(),
            ..GitStatus::default()
        };
        core.publish_git_from_connector(&id, connector)
            .await
            .expect("connector publish");
        let git = core
            .snapshot(&id)
            .await
            .expect("snapshot")
            .git
            .expect("git");
        assert_eq!(git.changed_file_details.len(), 1);
        assert_eq!(git.changed_files, vec!["src/a.ts"]);
        assert_eq!(git.recent_commits.len(), 1);

        // A real engine refresh that observes a clean tree must clear the
        // previous detail instead of preserving it.
        core.publish_git(
            &id,
            GitStatus {
                is_repository: true,
                collected_at: now(),
                ..GitStatus::default()
            },
        )
        .await
        .expect("clean publish");
        let git = core
            .snapshot(&id)
            .await
            .expect("snapshot")
            .git
            .expect("git");
        assert!(git.changed_file_details.is_empty());
        assert!(git.changed_files.is_empty());
        assert!(git.recent_commits.is_empty());
    }

    #[tokio::test]
    async fn reports_a_missing_project_folder_without_dropping_it() {
        let directory = tempfile::tempdir().expect("temp dir");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");

        let core = Core::open(directory.path().join("data")).expect("core");
        let project = core
            .register_workspace(WorkspaceRegisterParams {
                workspace_id: WorkspaceId::new(),
                path: project_dir.to_string_lossy().to_string(),
                ide: None,
                language: Some("Rust".to_string()),
                framework: None,
            })
            .await
            .expect("register");
        assert!(project.available);

        std::fs::remove_dir_all(&project_dir).expect("remove project");
        let snapshot = core.snapshot(&project.id).await.expect("snapshot");
        assert!(!snapshot.project.available);

        let projects = core.list_projects().await;
        assert_eq!(projects.len(), 1);
        assert!(!projects[0].available);

        core.unregister_workspace(&project.id)
            .await
            .expect("remove workspace");
        assert!(core.list_projects().await.is_empty());
    }

    #[tokio::test]
    async fn persists_api_collections_environments_and_history_across_restarts() {
        use developaa_api::{
            ApiAuth, ApiEnvironmentVariable, ApiFolder, ApiHeader, ApiRequestSpec, SavedApiRequest,
        };

        let directory = tempfile::tempdir().expect("temp dir");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");
        let data_dir = directory.path().join("data");
        let id;
        let state = ApiWorkspaceState {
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
                            headers: vec![ApiHeader {
                                name: "Accept".to_string(),
                                value: "application/json".to_string(),
                            }],
                            body: None,
                            auth: ApiAuth::Bearer {
                                variable: "TOKEN".to_string(),
                            },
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
                        value: None,
                        secret: true,
                    },
                ],
            }],
            history: Vec::new(),
        };

        {
            let core = Core::open(&data_dir).expect("core");
            let project = core
                .register_workspace(WorkspaceRegisterParams {
                    workspace_id: WorkspaceId::new(),
                    path: project_dir.to_string_lossy().to_string(),
                    ide: None,
                    language: None,
                    framework: None,
                })
                .await
                .expect("register");
            id = project.id.clone();
            core.save_api_workspace(&id, state.collections.clone(), state.environments.clone())
                .await
                .expect("save API workspace");
            core.record_api_history(
                &id,
                ApiHistoryEntry {
                    id: "hist_1".to_string(),
                    method: "GET".to_string(),
                    url: "https://api.example.com/users/42".to_string(),
                    request_name: Some("List users".to_string()),
                    environment_name: Some("Development".to_string()),
                    status: Some(200),
                    status_text: Some("OK".to_string()),
                    duration_ms: Some(10),
                    error: None,
                    recorded_at: "2026-12-17T00:00:00Z".to_string(),
                },
            )
            .await
            .expect("record history");
        }

        {
            let core = reopen_core(&data_dir);
            let restored = core.api_state(&id).await.expect("restored API state");
            assert_eq!(restored.collections, state.collections);
            assert_eq!(restored.environments, state.environments);
            assert_eq!(restored.history.len(), 1);
            let updated = core
                .save_api_workspace(&id, state.collections.clone(), state.environments.clone())
                .await
                .expect("save again");
            assert_eq!(updated.history.len(), 1);
            let cleared = core.clear_api_history(&id).await.expect("clear history");
            assert!(cleared.history.is_empty());
        }

        let core = reopen_core(&data_dir);
        assert!(core.api_state(&id).await.expect("state").history.is_empty());
        core.unregister_workspace(&id).await.expect("unregister");
        let stored: Option<ApiWorkspaceState> = core
            .storage
            .get_workspace_data(&id, "api")
            .expect("read deleted API key");
        assert!(stored.is_none());
    }

    /// Persist a bounded database profile and history state across restarts
    /// and clear it when a workspace is removed.
    #[tokio::test]
    async fn persists_bounded_database_profiles_and_history() {
        use developaa_database::{DatabaseDriver, DatabaseHistoryStatus, DatabaseWorkspaceState};

        let directory = tempfile::tempdir().expect("temp dir");
        let data_dir = directory.path().join("data");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");
        let profile = DatabaseConnectionProfile {
            id: "profile_1".to_string(),
            name: "Local development".to_string(),
            driver: DatabaseDriver::PostgreSql,
            url: "postgresql://dev@localhost:5432/app".to_string(),
        };
        let history = DatabaseHistoryEntry {
            id: "hist_1".to_string(),
            profile_id: Some("profile_1".to_string()),
            profile_name: "Local development".to_string(),
            driver: DatabaseDriver::PostgreSql,
            query: "SELECT 1".to_string(),
            status: DatabaseHistoryStatus::Succeeded,
            duration_ms: Some(4),
            row_count: Some(1),
            error: None,
            recorded_at: "2026-12-17T00:00:00Z".to_string(),
        };

        let id = {
            let core = Core::open(&data_dir).expect("core");
            let project = core
                .register_workspace(WorkspaceRegisterParams {
                    workspace_id: WorkspaceId::new(),
                    path: project_dir.to_string_lossy().to_string(),
                    ide: None,
                    language: None,
                    framework: None,
                })
                .await
                .expect("register");
            core.save_database_workspace(&project.id, vec![profile.clone()])
                .await
                .expect("save database workspace");
            core.record_database_history(&project.id, history.clone())
                .await
                .expect("record database history");
            let mut invalid = profile.clone();
            invalid.url = "postgresql://dev:inline@localhost:5432/app".to_string();
            assert!(core
                .save_database_workspace(&project.id, vec![invalid])
                .await
                .expect_err("embedded password must fail")
                .to_string()
                .contains("embedded passwords"));
            project.id
        };

        {
            let core = reopen_core(&data_dir);
            let restored = core
                .database_state(&id)
                .await
                .expect("restored database state");
            assert_eq!(restored.profiles, vec![profile.clone()]);
            assert_eq!(restored.history, vec![history]);
            let updated = core
                .save_database_workspace(&id, vec![profile])
                .await
                .expect("save profiles again");
            assert_eq!(updated.history.len(), 1);
            let cleared = core
                .clear_database_history(&id)
                .await
                .expect("clear database history");
            assert!(cleared.history.is_empty());
        }

        let core = reopen_core(&data_dir);
        let state = core.database_state(&id).await.expect("state");
        assert!(state.history.is_empty());
        core.unregister_workspace(&id).await.expect("unregister");
        let stored: Option<DatabaseWorkspaceState> = core
            .storage
            .get_workspace_data(&id, "database")
            .expect("read deleted database key");
        assert!(stored.is_none());
    }

    #[tokio::test]
    async fn rejects_invalid_api_state_and_merges_imports_without_overwrites() {
        use developaa_api::{
            export_document, parse_import, ApiAuth, ApiFolder, ApiRequestSpec, SavedApiRequest,
        };

        let directory = tempfile::tempdir().expect("temp dir");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");
        let core = Core::open(directory.path().join("data")).expect("core");
        let project = core
            .register_workspace(WorkspaceRegisterParams {
                workspace_id: WorkspaceId::new(),
                path: project_dir.to_string_lossy().to_string(),
                ide: None,
                language: None,
                framework: None,
            })
            .await
            .expect("register");
        let id = project.id.clone();

        let invalid = ApiCollection {
            id: "col_1".to_string(),
            name: "Users".to_string(),
            folders: vec![ApiFolder {
                id: "folder_1".to_string(),
                name: "Read".to_string(),
                requests: vec![
                    SavedApiRequest {
                        id: "req_1".to_string(),
                        name: "One".to_string(),
                        request: ApiRequestSpec {
                            method: "GET".to_string(),
                            url: "https://api.example.com".to_string(),
                            headers: vec![],
                            body: None,
                            auth: ApiAuth::None,
                        },
                    },
                    SavedApiRequest {
                        id: "req_1".to_string(),
                        name: "Two".to_string(),
                        request: ApiRequestSpec {
                            method: "GET".to_string(),
                            url: "https://api.example.com".to_string(),
                            headers: vec![],
                            body: None,
                            auth: ApiAuth::None,
                        },
                    },
                ],
            }],
        };
        assert!(core
            .save_api_workspace(&id, vec![invalid], vec![])
            .await
            .expect_err("duplicate request ID must fail")
            .to_string()
            .contains("Duplicate saved request ID"));

        let valid_collection = ApiCollection {
            id: "col_1".to_string(),
            name: "Users".to_string(),
            folders: vec![],
        };
        core.save_api_workspace(&id, vec![valid_collection.clone()], vec![])
            .await
            .expect("save valid collection");
        let source = ApiWorkspaceState {
            collections: vec![valid_collection.clone()],
            environments: vec![],
            history: vec![],
        };
        let exported = export_document(&source, "2026-12-17T00:00:00Z").expect("export");
        let document = parse_import(exported.as_bytes()).expect("parse import");
        let error = core
            .import_api_workspace(&id, &document)
            .await
            .expect_err("existing collection ID must not be overwritten");
        assert!(error.to_string().contains("already exists"));
        assert_eq!(
            core.api_state(&id).await.expect("state").collections.len(),
            1
        );

        let source = ApiWorkspaceState {
            collections: vec![ApiCollection {
                id: "col_2".to_string(),
                name: "Orders".to_string(),
                folders: vec![],
            }],
            environments: vec![],
            history: vec![],
        };
        let exported = export_document(&source, "2026-12-17T00:00:00Z").expect("export");
        let document = parse_import(exported.as_bytes()).expect("parse import");
        let (merged, summary) = core
            .import_api_workspace(&id, &document)
            .await
            .expect("merge import");
        assert_eq!(summary.collections, 1);
        assert_eq!(merged.collections.len(), 2);
    }

    #[test]
    #[ignore = "repeatable M1 performance gate; run explicitly in the CI matrix"]
    fn m1_performance_budget() {
        use developaa_diagnostics::MAX_DIAGNOSTICS;

        const PROJECT_COUNT: usize = 500;
        const RESIDENT_MEMORY_BUDGET: u64 = 256 * 1024 * 1024;
        const STARTUP_BUDGET: Duration = Duration::from_secs(10);
        const DASHBOARD_BUDGET: Duration = Duration::from_secs(2);
        const DIAGNOSTIC_PUBLISH_BUDGET: Duration = Duration::from_secs(2);

        let directory = tempfile::tempdir().expect("performance fixture directory");
        let data_dir = directory.path().join("data");
        let storage = Storage::open(&data_dir).expect("open benchmark storage");
        let registered_at = now();

        for index in 0..PROJECT_COUNT {
            let id = WorkspaceId::from_string(format!("performance-workspace-{index:04}"));
            let project = ProjectInfo {
                id: id.clone(),
                name: format!("project-{index:04}"),
                root_path: directory
                    .path()
                    .join("projects")
                    .join(format!("project-{index:04}"))
                    .to_string_lossy()
                    .into_owned(),
                language: "Rust".into(),
                framework: None,
                package_manager: None,
                ide: IdeInfo {
                    name: "performance-fixture".into(),
                    version: "1".into(),
                },
                available: false,
                registered_at: registered_at.clone(),
                last_seen_at: registered_at.clone(),
            };
            storage
                .set_workspace_data(&id, "project", &project)
                .expect("seed project record");
            if index == 0 {
                storage
                    .set_workspace_data(
                        &id,
                        "diagnostics",
                        &performance_diagnostics(MAX_DIAGNOSTICS),
                    )
                    .expect("seed diagnostics at the configured limit");
            }
        }
        storage.flush().expect("flush performance fixture");
        drop(storage);

        let startup_started = Instant::now();
        let core = reopen_core(&data_dir);
        let startup_elapsed = startup_started.elapsed();

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("create benchmark runtime");
        let dashboard_started = Instant::now();
        let dashboard = runtime.block_on(core.dashboard());
        let dashboard_elapsed = dashboard_started.elapsed();
        assert_eq!(dashboard.total_projects, PROJECT_COUNT);
        let dashboard_bytes = serde_json::to_vec(&dashboard)
            .expect("serialize dashboard fixture")
            .len();

        let diagnostics_started = Instant::now();
        let published = runtime
            .block_on(core.publish_diagnostics(
                &WorkspaceId::from_string("performance-workspace-0000"),
                performance_diagnostics(MAX_DIAGNOSTICS),
            ))
            .expect("publish diagnostics at the configured limit");
        let diagnostics_elapsed = diagnostics_started.elapsed();
        assert_eq!(published.diagnostics.len(), MAX_DIAGNOSTICS);

        let resident_bytes = current_resident_bytes().expect("measure process resident memory");
        eprintln!(
            "M1 performance: restore_500_projects_and_5000_diagnostics_ms={}, dashboard_500_projects_ms={}, publish_5000_diagnostics_ms={}, dashboard_json_bytes={}, resident_bytes={}",
            startup_elapsed.as_millis(),
            dashboard_elapsed.as_millis(),
            diagnostics_elapsed.as_millis(),
            dashboard_bytes,
            resident_bytes,
        );

        assert!(
            startup_elapsed <= STARTUP_BUDGET,
            "restoring 500 projects and 5,000 diagnostics took {startup_elapsed:?}; budget {STARTUP_BUDGET:?}"
        );
        assert!(
            dashboard_elapsed <= DASHBOARD_BUDGET,
            "building a 500-project dashboard took {dashboard_elapsed:?}; budget {DASHBOARD_BUDGET:?}"
        );
        assert!(
            diagnostics_elapsed <= DIAGNOSTIC_PUBLISH_BUDGET,
            "publishing 5,000 diagnostics took {diagnostics_elapsed:?}; budget {DIAGNOSTIC_PUBLISH_BUDGET:?}"
        );
        assert!(
            resident_bytes <= RESIDENT_MEMORY_BUDGET,
            "core benchmark resident memory was {resident_bytes} bytes; budget {RESIDENT_MEMORY_BUDGET} bytes"
        );
    }

    fn performance_diagnostics(count: usize) -> Vec<Diagnostic> {
        (0..count)
            .map(|index| Diagnostic {
                file: format!("src/module_{:04}.rs", index % 250),
                severity: match index % 4 {
                    0 => Severity::Error,
                    1 => Severity::Warning,
                    2 => Severity::Information,
                    _ => Severity::Hint,
                },
                code: Some(format!("PERF{index}")),
                source: Some("performance-fixture".into()),
                message: format!("controlled diagnostic fixture {index}"),
                line: index + 1,
                column: 1,
            })
            .collect()
    }

    #[cfg(target_os = "linux")]
    fn current_resident_bytes() -> std::result::Result<u64, String> {
        let status = std::fs::read_to_string("/proc/self/status")
            .map_err(|error| format!("read process status: {error}"))?;
        let kilobytes = status
            .lines()
            .find_map(|line| line.strip_prefix("VmRSS:")?.split_whitespace().next())
            .ok_or_else(|| "VmRSS was not present in /proc/self/status".to_string())?
            .parse::<u64>()
            .map_err(|error| format!("parse VmRSS: {error}"))?;
        Ok(kilobytes * 1024)
    }

    #[cfg(target_os = "macos")]
    fn current_resident_bytes() -> std::result::Result<u64, String> {
        let output = std::process::Command::new("ps")
            .args(["-o", "rss=", "-p", &std::process::id().to_string()])
            .output()
            .map_err(|error| format!("run ps for resident memory: {error}"))?;
        if !output.status.success() {
            return Err("ps could not report resident memory".into());
        }
        let kilobytes = String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse::<u64>()
            .map_err(|error| format!("parse ps resident memory: {error}"))?;
        Ok(kilobytes * 1024)
    }

    #[cfg(windows)]
    fn current_resident_bytes() -> std::result::Result<u64, String> {
        let script = format!(
            "[Console]::Write((Get-Process -Id {}).WorkingSet64)",
            std::process::id()
        );
        let output = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .output()
            .map_err(|error| format!("run PowerShell for resident memory: {error}"))?;
        if !output.status.success() {
            return Err("PowerShell could not report resident memory".into());
        }
        String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse::<u64>()
            .map_err(|error| format!("parse PowerShell resident memory: {error}"))
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    fn current_resident_bytes() -> std::result::Result<u64, String> {
        Err("resident memory measurement is not implemented on this OS".into())
    }
}
