use std::collections::HashMap;

use developaa_protocol::types::{GitStatus, WorkspaceId};

pub struct GitManager {
    statuses: HashMap<WorkspaceId, GitStatus>,
}

impl GitManager {
    pub fn new() -> Self {
        Self {
            statuses: HashMap::new(),
        }
    }

    pub fn restore(&mut self, statuses: impl IntoIterator<Item = (WorkspaceId, GitStatus)>) {
        for (workspace_id, status) in statuses {
            self.statuses.insert(workspace_id, status);
        }
    }

    pub fn publish(&mut self, workspace_id: &WorkspaceId, status: GitStatus) {
        self.statuses.insert(workspace_id.clone(), status);
    }

    pub fn get(&self, workspace_id: &WorkspaceId) -> Option<&GitStatus> {
        self.statuses.get(workspace_id)
    }

    pub fn remove(&mut self, workspace_id: &WorkspaceId) {
        self.statuses.remove(workspace_id);
    }

    pub fn all(&self) -> Vec<(WorkspaceId, GitStatus)> {
        self.statuses
            .iter()
            .map(|(id, status)| (id.clone(), status.clone()))
            .collect()
    }
}

impl Default for GitManager {
    fn default() -> Self {
        Self::new()
    }
}
