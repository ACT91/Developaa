use developaa_protocol::types::{ProjectSnapshot, ProjectSummary, WorkspaceId};
use serde::Serialize;

/// Events emitted whenever persisted project state changes. IPC connections
/// and the desktop UI subscribe to this single stream.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", content = "payload", rename_all = "camelCase")]
pub enum CoreEvent {
    ProjectUpdated(Box<ProjectSnapshot>),
    ProjectsChanged(Vec<ProjectSummary>),
    ProjectRemoved(WorkspaceId),
}
