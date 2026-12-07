use std::sync::Arc;
use tokio::sync::Mutex;
use developaa_common::types::WorkspaceId;
use developaa_protocol::message::Message;
use developaa_storage::Storage;
use developaa_analysis::Analyzer;
use developaa_projects::ProjectManager;
use developaa_diagnostics::DiagnosticsManager;
use developaa_git::GitManager;

pub struct Core {
    storage: Arc<Mutex<Storage>>,
    analyzer: Arc<Mutex<Analyzer>>,
    project_manager: Arc<Mutex<ProjectManager>>,
    diagnostics_manager: Arc<Mutex<DiagnosticsManager>>,
    git_manager: Arc<Mutex<GitManager>>,
}

impl Core {
    pub fn new() -> Self {
        Self {
            storage: Arc::new(Mutex::new(Storage::new())),
            analyzer: Arc::new(Mutex::new(Analyzer::new())),
            project_manager: Arc::new(Mutex::new(ProjectManager::new())),
            diagnostics_manager: Arc::new(Mutex::new(DiagnosticsManager::new())),
            git_manager: Arc::new(Mutex::new(GitManager::new())),
        }
    }

    pub async fn handle_message(&self, message: Message) -> Result<Message, Error> {
        match message {
            Message::WorkspaceRegister(req) => {
                let mut pm = self.project_manager.lock().await;
                pm.register_workspace(req.workspace_id, req.workspace_path).await?;
                Ok(Message::WorkspaceRegistered(req.workspace_id))
            }
            Message::DiagnosticsUpdate(update) => {
                let mut dm = self.diagnostics_manager.lock().await;
                dm.update_diagnostics(&update.workspace_id, update.diagnostics).await?;
                Ok(Message::DiagnosticsAcknowledged(update.workspace_id))
            }
            Message::GitStatusUpdate(update) => {
                let mut gm = self.git_manager.lock().await;
                gm.update_status(&update.workspace_id, update.status).await?;
                Ok(Message::GitStatusAcknowledged(update.workspace_id))
            }
            _ => Err(Error::Internal("Unsupported message type".to_string())),
        }
    }
}
