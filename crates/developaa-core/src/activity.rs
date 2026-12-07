use std::collections::HashMap;

use developaa_protocol::types::{EditorActivity, WorkspaceId};

#[derive(Default)]
pub struct ActivityManager {
    activities: HashMap<WorkspaceId, EditorActivity>,
}

impl ActivityManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn restore(&mut self, activities: impl IntoIterator<Item = (WorkspaceId, EditorActivity)>) {
        for (workspace_id, activity) in activities {
            self.activities.insert(workspace_id, activity);
        }
    }

    pub fn publish(&mut self, workspace_id: &WorkspaceId, activity: EditorActivity) {
        self.activities.insert(workspace_id.clone(), activity);
    }

    pub fn get(&self, workspace_id: &WorkspaceId) -> Option<&EditorActivity> {
        self.activities.get(workspace_id)
    }

    pub fn remove(&mut self, workspace_id: &WorkspaceId) {
        self.activities.remove(workspace_id);
    }

    pub fn all(&self) -> Vec<(WorkspaceId, EditorActivity)> {
        self.activities
            .iter()
            .map(|(id, activity)| (id.clone(), activity.clone()))
            .collect()
    }
}
