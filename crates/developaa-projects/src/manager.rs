use std::collections::HashMap;
use std::path::Path;

use developaa_protocol::types::{now, IdeInfo, ProjectInfo, WorkspaceId};

use crate::detect::{detect_project, DetectedProject};
use crate::error::{Error, Result};
use crate::identity::{display_path, same_path, stable_workspace_id};

pub struct ProjectManager {
    projects: HashMap<WorkspaceId, ProjectInfo>,
}

impl ProjectManager {
    pub fn new() -> Self {
        Self {
            projects: HashMap::new(),
        }
    }

    pub fn restore(&mut self, projects: impl IntoIterator<Item = ProjectInfo>) {
        for mut project in projects {
            // A registered folder can be moved or disconnected between runs.
            // Report that state instead of assuming a restored record is usable.
            project.available = Path::new(&project.root_path).is_dir();
            self.projects.insert(project.id.clone(), project);
        }
    }

    pub fn register(
        &mut self,
        path: String,
        ide: Option<IdeInfo>,
        language: Option<String>,
        framework: Option<String>,
    ) -> Result<ProjectInfo> {
        let path = display_path(&path);
        let root = Path::new(&path);
        if !root.is_dir() {
            return Err(Error::InvalidPath(path));
        }

        // The path is the identity of a project. A connector and the desktop
        // shell can both register the same folder; reuse the existing record
        // instead of creating a second project with a different identifier.
        if let Some(existing_id) = self
            .projects
            .values()
            .find(|project| same_path(&project.root_path, &path))
            .map(|project| project.id.clone())
        {
            let detected = if self
                .projects
                .get(&existing_id)
                .is_some_and(|project| project.language == "Unknown")
            {
                Some(detect_project(root))
            } else {
                None
            };
            if let Some(existing) = self.projects.get_mut(&existing_id) {
                existing.root_path = path;
                existing.available = true;
                existing.last_seen_at = now();
                if let Some(ide) = ide {
                    existing.ide = ide;
                }
                if let Some(language) = language.filter(|value| !value.trim().is_empty()) {
                    existing.language = language;
                }
                if let Some(framework) = framework.filter(|value| !value.trim().is_empty()) {
                    existing.framework = Some(framework);
                }
                if let Some(detected) = detected.as_ref() {
                    apply_detection(existing, detected);
                }
                return Ok(existing.clone());
            }
        }

        let detected = detect_project(root);
        let timestamp = now();
        let name = root
            .file_name()
            .map(|value| value.to_string_lossy().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "Untitled project".to_string());
        let id = WorkspaceId::from_string(stable_workspace_id(&path));

        let mut project = ProjectInfo {
            id: id.clone(),
            name,
            root_path: path,
            language: "Unknown".to_string(),
            framework: None,
            package_manager: None,
            ide: ide.unwrap_or(IdeInfo {
                name: "Developaa Core".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
            }),
            available: true,
            registered_at: timestamp.clone(),
            last_seen_at: timestamp,
        };

        if let Some(language) = language.filter(|value| !value.trim().is_empty()) {
            project.language = language;
        }
        if let Some(framework) = framework.filter(|value| !value.trim().is_empty()) {
            project.framework = Some(framework);
        }
        apply_detection(&mut project, &detected);

        self.projects.insert(id, project.clone());
        Ok(project)
    }

    pub fn unregister(&mut self, id: &WorkspaceId) -> Result<ProjectInfo> {
        self.projects
            .remove(id)
            .ok_or_else(|| Error::NotFound(id.clone()))
    }

    pub fn touch(&mut self, id: &WorkspaceId) -> Option<ProjectInfo> {
        let project = self.projects.get_mut(id)?;
        project.last_seen_at = now();
        project.available = Path::new(&project.root_path).is_dir();
        Some(project.clone())
    }

    pub fn get(&self, id: &WorkspaceId) -> Option<&ProjectInfo> {
        self.projects.get(id)
    }

    pub fn list(&self) -> Vec<ProjectInfo> {
        let mut projects: Vec<_> = self.projects.values().cloned().collect();
        projects.sort_by(|left, right| right.last_seen_at.cmp(&left.last_seen_at));
        projects
    }

    pub fn is_empty(&self) -> bool {
        self.projects.is_empty()
    }
}

fn apply_detection(project: &mut ProjectInfo, detected: &DetectedProject) {
    if project.language == "Unknown" {
        project.language = detected.language.clone();
    }
    if project.framework.is_none() {
        project.framework = detected.framework.clone();
    }
    if project.package_manager.is_none() {
        project.package_manager = detected.package_manager.clone();
    }
}

impl Default for ProjectManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_and_touches_project() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("package.json"),
            r#"{"dependencies":{"react":"18.0.0"},"devDependencies":{"typescript":"5.0.0"}}"#,
        )
        .expect("write manifest");

        let mut manager = ProjectManager::new();
        let project = manager
            .register(
                directory.path().to_string_lossy().to_string(),
                Some(IdeInfo {
                    name: "VS Code".to_string(),
                    version: "1.90.0".to_string(),
                }),
                None,
                None,
            )
            .expect("register");

        assert!(project.id.as_str().starts_with("ws-"));
        assert_eq!(project.language, "TypeScript");
        assert_eq!(project.framework.as_deref(), Some("React"));
        assert!(manager.touch(&project.id).is_some());
        assert_eq!(manager.list().len(), 1);
    }

    #[test]
    fn reuses_the_existing_project_for_the_same_path() {
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().to_string_lossy().to_string();

        let mut manager = ProjectManager::new();
        let first = manager
            .register(path.clone(), None, None, None)
            .expect("first");
        let second = manager
            .register(
                format!("{path}{}", std::path::MAIN_SEPARATOR),
                Some(IdeInfo {
                    name: "Visual Studio Code".to_string(),
                    version: "1.95.0".to_string(),
                }),
                Some("Rust".to_string()),
                None,
            )
            .expect("second");

        assert_eq!(first.id, second.id);
        assert_eq!(second.language, "Rust");
        assert_eq!(second.ide.name, "Visual Studio Code");
        assert_eq!(manager.list().len(), 1);
    }

    #[test]
    fn rejects_missing_directory() {
        let mut manager = ProjectManager::new();
        let result = manager.register("definitely/not/a/real/path".to_string(), None, None, None);
        assert!(result.is_err());
    }
}
