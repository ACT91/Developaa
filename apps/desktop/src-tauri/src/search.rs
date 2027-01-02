//! Bounded metadata search index over local metadata (labeled "Metadata
//! Search" in the UI).
//!
//! The index is assembled on explicit request from the core's in-memory
//! workspace metadata and diagnostics, the bounded dependency inventory
//! (supported manifests and root lockfiles only), and a local TCP listener
//! snapshot. It never reads source files, never persists anything, and never
//! contacts a network service.

use std::collections::HashMap;

use developaa_core::{Core, DependencyInventory};
use developaa_protocol::types::{
    now, Diagnostic, DiagnosticCoverage, ProjectSummary, Severity, WorkspaceId,
};
use futures_util::{stream, StreamExt};
use serde::Serialize;

use developaa_environment::ports::{sort_ports, ListeningPort};

pub(crate) const MAX_INDEX_PROJECTS: usize = 200;
pub(crate) const MAX_INDEX_DIAGNOSTICS: usize = 2_000;
pub(crate) const MAX_INDEX_DECLARED_DEPENDENCIES: usize = 1_500;
pub(crate) const MAX_INDEX_RESOLVED_DEPENDENCIES: usize = 2_500;
pub(crate) const MAX_INDEX_PORTS: usize = 500;
pub(crate) const MAX_DEPENDENCY_PROJECTS: usize = 50;
pub(crate) const MAX_FIELD_CHARS: usize = 512;
const DEPENDENCY_SCAN_CONCURRENCY: usize = 4;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IndexedProject {
    pub id: String,
    pub name: String,
    pub root_path: String,
    pub language: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub framework: Option<String>,
    pub ide_name: String,
    pub ide_version: String,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health_score: Option<u8>,
    pub diagnostic_coverage: DiagnosticCoverage,
    pub errors: usize,
    pub warnings: usize,
    pub last_seen_at: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IndexedDiagnostic {
    pub workspace_id: String,
    pub project_name: String,
    pub file: String,
    pub severity: Severity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub message: String,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IndexedDeclaredDependency {
    pub workspace_id: String,
    pub project_name: String,
    pub name: String,
    pub requirement: String,
    pub kind: String,
    pub manifest: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IndexedResolvedDependency {
    pub workspace_id: String,
    pub project_name: String,
    pub name: String,
    pub version: String,
    pub source: String,
    pub direct: bool,
    pub local: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IndexedPort {
    pub address: String,
    pub port: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub process: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IndexTruncation {
    pub projects: bool,
    pub diagnostics: bool,
    pub declared_dependencies: bool,
    pub resolved_dependencies: bool,
    pub dependency_inventories: bool,
    pub ports: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkspaceIndex {
    pub generated_at: String,
    pub projects: Vec<IndexedProject>,
    pub diagnostics: Vec<IndexedDiagnostic>,
    pub declared_dependencies: Vec<IndexedDeclaredDependency>,
    pub resolved_dependencies: Vec<IndexedResolvedDependency>,
    pub ports: Vec<IndexedPort>,
    pub total_projects: usize,
    pub unavailable_projects: usize,
    pub snapshot_failures: usize,
    pub total_diagnostics: usize,
    pub total_declared_dependencies: usize,
    pub total_resolved_dependencies: usize,
    pub total_ports: usize,
    pub dependency_projects_skipped: usize,
    pub dependency_failures: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ports_error: Option<String>,
    pub truncated: IndexTruncation,
}

pub(crate) struct DependencyScan {
    pub workspace_id: String,
    pub project_name: String,
    pub result: Result<DependencyInventory, String>,
}

pub(crate) struct IndexSources {
    pub generated_at: String,
    pub summaries: Vec<ProjectSummary>,
    pub diagnostics_by_workspace: HashMap<String, Vec<Diagnostic>>,
    pub snapshot_failures: usize,
    pub inventories: Vec<DependencyScan>,
    pub dependency_projects_skipped: usize,
    pub ports: Result<Vec<ListeningPort>, String>,
}

/// Gather a fresh index from local project metadata, manifests, lockfiles, and
/// the local TCP listener table. Every stage is bounded and failures are
/// reported in the index rather than hidden.
pub(crate) async fn build_workspace_index(
    core: &Core,
    ports: Result<Vec<ListeningPort>, String>,
) -> WorkspaceIndex {
    let mut summaries = core.list_projects().await;
    sort_summaries(&mut summaries);

    let mut diagnostics_by_workspace = HashMap::new();
    let mut snapshot_failures = 0usize;
    for project in summaries.iter().take(MAX_INDEX_PROJECTS) {
        match core.snapshot(&project.id).await {
            Ok(snapshot) => {
                diagnostics_by_workspace.insert(project.id.to_string(), snapshot.diagnostics);
            }
            Err(_) => snapshot_failures += 1,
        }
    }

    let eligible_projects = summaries.iter().filter(|project| project.available).count();
    let dependency_targets: Vec<(WorkspaceId, String)> = summaries
        .iter()
        .filter(|project| project.available)
        .take(MAX_DEPENDENCY_PROJECTS)
        .map(|project| (project.id.clone(), project.name.clone()))
        .collect();
    let dependency_projects_skipped = eligible_projects.saturating_sub(dependency_targets.len());
    let inventories: Vec<DependencyScan> =
        stream::iter(dependency_targets.into_iter().map(|(id, name)| async move {
            let workspace_id = id.to_string();
            let project_name = name;
            let result = core
                .dependencies(&id)
                .await
                .map_err(|error| error.to_string());
            DependencyScan {
                workspace_id,
                project_name,
                result,
            }
        }))
        .buffer_unordered(DEPENDENCY_SCAN_CONCURRENCY)
        .collect()
        .await;

    compile_index(IndexSources {
        generated_at: now(),
        summaries,
        diagnostics_by_workspace,
        snapshot_failures,
        inventories,
        dependency_projects_skipped,
        ports,
    })
}

fn sort_summaries(summaries: &mut [ProjectSummary]) {
    summaries.sort_by(|left, right| {
        right
            .last_seen_at
            .cmp(&left.last_seen_at)
            .then_with(|| {
                left.name
                    .to_ascii_lowercase()
                    .cmp(&right.name.to_ascii_lowercase())
            })
            .then_with(|| left.id.to_string().cmp(&right.id.to_string()))
    });
}

fn severity_rank(severity: Severity) -> u8 {
    match severity {
        Severity::Error => 0,
        Severity::Warning => 1,
        Severity::Information => 2,
        Severity::Hint => 3,
    }
}

fn clip(value: &str, max_chars: usize) -> String {
    let trimmed = value.trim();
    let mut characters = trimmed.chars();
    let mut clipped: String = characters.by_ref().take(max_chars).collect();
    if characters.next().is_some() {
        clipped.pop();
        clipped.push('…');
    }
    clipped
}

fn optional_clip(value: Option<&str>, max_chars: usize) -> Option<String> {
    value
        .map(|value| clip(value, max_chars))
        .filter(|value| !value.is_empty())
}

pub(crate) fn compile_index(sources: IndexSources) -> WorkspaceIndex {
    let mut summaries = sources.summaries;
    sort_summaries(&mut summaries);

    let total_projects = summaries.len();
    let unavailable_projects = summaries
        .iter()
        .filter(|project| !project.available)
        .count();
    let workspace_names: HashMap<String, String> = summaries
        .iter()
        .map(|project| (project.id.to_string(), clip(&project.name, MAX_FIELD_CHARS)))
        .collect();

    let included_count = total_projects.min(MAX_INDEX_PROJECTS);
    let included = &summaries[..included_count];
    let projects: Vec<IndexedProject> = included
        .iter()
        .map(|project| IndexedProject {
            id: project.id.to_string(),
            name: clip(&project.name, MAX_FIELD_CHARS),
            root_path: clip(&project.root_path, MAX_FIELD_CHARS),
            language: clip(&project.language, MAX_FIELD_CHARS),
            framework: optional_clip(project.framework.as_deref(), MAX_FIELD_CHARS),
            ide_name: clip(&project.ide.name, MAX_FIELD_CHARS),
            ide_version: clip(&project.ide.version, MAX_FIELD_CHARS),
            available: project.available,
            branch: optional_clip(
                project.git.as_ref().and_then(|git| git.branch.as_deref()),
                MAX_FIELD_CHARS,
            ),
            health_score: project.analysis.health_score,
            diagnostic_coverage: project.diagnostic_coverage.clone(),
            errors: project.analysis.errors,
            warnings: project.analysis.warnings,
            last_seen_at: project.last_seen_at.clone(),
        })
        .collect();

    let mut diagnostics: Vec<IndexedDiagnostic> = Vec::new();
    for project in included {
        let Some(items) = sources.diagnostics_by_workspace.get(project.id.as_str()) else {
            continue;
        };
        for diagnostic in items {
            diagnostics.push(IndexedDiagnostic {
                workspace_id: project.id.to_string(),
                project_name: clip(&project.name, MAX_FIELD_CHARS),
                file: clip(&diagnostic.file, MAX_FIELD_CHARS),
                severity: diagnostic.severity,
                code: optional_clip(diagnostic.code.as_deref(), MAX_FIELD_CHARS),
                source: optional_clip(diagnostic.source.as_deref(), MAX_FIELD_CHARS),
                message: clip(&diagnostic.message, MAX_FIELD_CHARS),
                line: diagnostic.line,
                column: diagnostic.column,
            });
        }
    }
    let total_diagnostics = diagnostics.len();
    diagnostics.sort_by(|left, right| {
        severity_rank(left.severity)
            .cmp(&severity_rank(right.severity))
            .then_with(|| {
                left.project_name
                    .to_ascii_lowercase()
                    .cmp(&right.project_name.to_ascii_lowercase())
            })
            .then_with(|| left.file.cmp(&right.file))
            .then_with(|| left.line.cmp(&right.line))
            .then_with(|| left.column.cmp(&right.column))
            .then_with(|| left.message.cmp(&right.message))
    });
    diagnostics.truncate(MAX_INDEX_DIAGNOSTICS);

    let mut inventories = sources.inventories;
    inventories.sort_by(|left, right| {
        left.project_name
            .to_ascii_lowercase()
            .cmp(&right.project_name.to_ascii_lowercase())
            .then_with(|| left.workspace_id.cmp(&right.workspace_id))
    });
    let mut declared_dependencies = Vec::new();
    let mut resolved_dependencies = Vec::new();
    let mut total_declared_dependencies = 0usize;
    let mut total_resolved_dependencies = 0usize;
    let mut dependency_failures = 0usize;
    let mut dependency_inventories_truncated = false;
    for scan in inventories {
        let Ok(inventory) = scan.result else {
            dependency_failures += 1;
            continue;
        };
        if inventory.truncated {
            dependency_inventories_truncated = true;
        }
        for dependency in inventory.dependencies {
            total_declared_dependencies += 1;
            if declared_dependencies.len() < MAX_INDEX_DECLARED_DEPENDENCIES {
                declared_dependencies.push(IndexedDeclaredDependency {
                    workspace_id: scan.workspace_id.clone(),
                    project_name: scan.project_name.clone(),
                    name: clip(&dependency.name, MAX_FIELD_CHARS),
                    requirement: clip(&dependency.requirement, MAX_FIELD_CHARS),
                    kind: dependency.kind.as_str().to_string(),
                    manifest: clip(&dependency.manifest, MAX_FIELD_CHARS),
                });
            }
        }
        for dependency in inventory.locked {
            total_resolved_dependencies += 1;
            if resolved_dependencies.len() < MAX_INDEX_RESOLVED_DEPENDENCIES {
                resolved_dependencies.push(IndexedResolvedDependency {
                    workspace_id: scan.workspace_id.clone(),
                    project_name: scan.project_name.clone(),
                    name: clip(&dependency.name, MAX_FIELD_CHARS),
                    version: clip(&dependency.version, MAX_FIELD_CHARS),
                    source: clip(&dependency.source, MAX_FIELD_CHARS),
                    direct: dependency.direct,
                    local: dependency.local,
                    resolved: dependency
                        .resolved
                        .as_deref()
                        .map(|value| clip(value, MAX_FIELD_CHARS)),
                    scope: dependency.scope.map(|scope| scope.as_str().to_string()),
                });
            }
        }
    }
    declared_dependencies.sort_by(|left, right| {
        left.project_name
            .to_ascii_lowercase()
            .cmp(&right.project_name.to_ascii_lowercase())
            .then_with(|| {
                left.name
                    .to_ascii_lowercase()
                    .cmp(&right.name.to_ascii_lowercase())
            })
            .then_with(|| left.manifest.cmp(&right.manifest))
            .then_with(|| left.kind.cmp(&right.kind))
            .then_with(|| left.requirement.cmp(&right.requirement))
    });
    resolved_dependencies.sort_by(|left, right| {
        left.project_name
            .to_ascii_lowercase()
            .cmp(&right.project_name.to_ascii_lowercase())
            .then_with(|| {
                left.name
                    .to_ascii_lowercase()
                    .cmp(&right.name.to_ascii_lowercase())
            })
            .then_with(|| left.version.cmp(&right.version))
            .then_with(|| left.source.cmp(&right.source))
    });

    let mut ports_truncated = false;
    let mut ports_error = None;
    let total_ports;
    let ports: Vec<IndexedPort> = match sources.ports {
        Ok(listeners) => {
            let mut listeners = sort_ports(listeners);
            total_ports = listeners.len();
            ports_truncated = listeners.len() > MAX_INDEX_PORTS;
            listeners.truncate(MAX_INDEX_PORTS);
            listeners
                .into_iter()
                .map(|port| {
                    let project_name = port
                        .workspace_id
                        .as_deref()
                        .and_then(|id| workspace_names.get(id).cloned());
                    IndexedPort {
                        address: clip(&port.address, MAX_FIELD_CHARS),
                        port: port.port,
                        pid: port.pid,
                        process: optional_clip(port.process.as_deref(), MAX_FIELD_CHARS),
                        workspace_id: port.workspace_id,
                        project_name,
                        script: optional_clip(port.script.as_deref(), MAX_FIELD_CHARS),
                    }
                })
                .collect()
        }
        Err(message) => {
            total_ports = 0;
            ports_error = Some(clip(&message, MAX_FIELD_CHARS));
            Vec::new()
        }
    };

    WorkspaceIndex {
        generated_at: sources.generated_at,
        truncated: IndexTruncation {
            projects: total_projects > included_count,
            diagnostics: total_diagnostics > diagnostics.len(),
            declared_dependencies: total_declared_dependencies > declared_dependencies.len()
                || dependency_inventories_truncated,
            resolved_dependencies: total_resolved_dependencies > resolved_dependencies.len()
                || dependency_inventories_truncated,
            dependency_inventories: dependency_inventories_truncated,
            ports: ports_truncated,
        },
        projects,
        diagnostics,
        declared_dependencies,
        resolved_dependencies,
        ports,
        total_projects,
        unavailable_projects,
        snapshot_failures: sources.snapshot_failures,
        total_diagnostics,
        total_declared_dependencies,
        total_resolved_dependencies,
        total_ports,
        dependency_projects_skipped: sources.dependency_projects_skipped,
        dependency_failures,
        ports_error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use developaa_core::{Dependency, DependencyKind, LockedDependency};
    use developaa_protocol::types::{
        AnalysisSummary, Diagnostic, IdeInfo, ProjectSummary, Severity, WorkspaceId,
    };

    fn summary(
        id: &str,
        name: &str,
        last_seen_at: &str,
        available: bool,
        branch: Option<&str>,
    ) -> ProjectSummary {
        ProjectSummary {
            id: WorkspaceId::from_string(id),
            name: name.to_string(),
            root_path: format!("C:/projects/{name}"),
            language: "TypeScript".to_string(),
            framework: Some("React".to_string()),
            ide: IdeInfo {
                name: "VS Code".to_string(),
                version: "1.100.0".to_string(),
            },
            available,
            analysis: AnalysisSummary {
                errors: 1,
                warnings: 2,
                health_score: Some(75),
                ..AnalysisSummary::default()
            },
            diagnostic_coverage: DiagnosticCoverage {
                state: developaa_protocol::types::DiagnosticCoverageState::Connected,
                ..DiagnosticCoverage::default()
            },
            git: branch.map(|branch| developaa_protocol::types::GitStatus {
                is_repository: true,
                branch: Some(branch.to_string()),
                ..Default::default()
            }),
            activity: None,
            last_seen_at: last_seen_at.to_string(),
            updated_at: last_seen_at.to_string(),
        }
    }

    fn diagnostic(file: &str, severity: Severity, message: &str, line: usize) -> Diagnostic {
        Diagnostic {
            file: file.to_string(),
            severity,
            code: Some("TS2322".to_string()),
            source: Some("typescript".to_string()),
            message: message.to_string(),
            line,
            column: 4,
        }
    }

    fn inventory(declared: Vec<Dependency>, locked: Vec<LockedDependency>) -> DependencyInventory {
        DependencyInventory {
            dependencies: declared,
            locked,
            lockfiles: Vec::new(),
            manifests: vec!["package.json".to_string()],
            truncated: false,
            coverage: Default::default(),
        }
    }

    fn declared(name: &str, requirement: &str, kind: DependencyKind, manifest: &str) -> Dependency {
        Dependency {
            name: name.to_string(),
            requirement: requirement.to_string(),
            kind,
            manifest: manifest.to_string(),
        }
    }

    fn locked(name: &str, version: &str, direct: bool, local: bool) -> LockedDependency {
        LockedDependency {
            name: name.to_string(),
            version: version.to_string(),
            source: "package-lock.json".to_string(),
            direct,
            local,
            resolved: Some(format!(
                "https://registry.npmjs.org/{name}/-/{name}-{version}.tgz"
            )),
            scope: None,
        }
    }

    fn port(port: u16, pid: u32, workspace_id: Option<&str>) -> ListeningPort {
        ListeningPort {
            address: "127.0.0.1".to_string(),
            port,
            pid: Some(pid),
            process: Some("node".to_string()),
            workspace_id: workspace_id.map(str::to_string),
            script: workspace_id.map(|_| "dev".to_string()),
        }
    }

    #[test]
    fn compiles_metadata_diagnostics_dependencies_and_ports_honestly() {
        let index = compile_index(IndexSources {
            generated_at: "2026-12-18T10:00:00Z".to_string(),
            summaries: vec![
                summary(
                    "ws-old",
                    "Old App",
                    "2026-12-10T10:00:00Z",
                    true,
                    Some("main"),
                ),
                summary("ws-new", "New App", "2026-12-18T09:00:00Z", true, None),
                summary("ws-gone", "Gone App", "2026-12-01T10:00:00Z", false, None),
            ],
            diagnostics_by_workspace: HashMap::from([
                (
                    "ws-new".to_string(),
                    vec![
                        diagnostic("src/b.ts", Severity::Warning, "unused value", 7),
                        diagnostic("src/a.ts", Severity::Error, "type mismatch", 3),
                    ],
                ),
                (
                    "ws-old".to_string(),
                    vec![diagnostic("src/c.ts", Severity::Hint, "prefer const", 1)],
                ),
            ]),
            snapshot_failures: 1,
            inventories: vec![
                DependencyScan {
                    workspace_id: "ws-new".to_string(),
                    project_name: "New App".to_string(),
                    result: Ok(inventory(
                        vec![
                            declared("react", "^18.2.0", DependencyKind::Runtime, "package.json"),
                            declared(
                                "typescript",
                                "^5.0.0",
                                DependencyKind::Development,
                                "package.json",
                            ),
                        ],
                        vec![
                            locked("react", "18.3.1", true, false),
                            locked("scheduler", "0.23.0", false, false),
                            locked("local-lib", "0.1.0", false, true),
                        ],
                    )),
                },
                DependencyScan {
                    workspace_id: "ws-gone".to_string(),
                    project_name: "Gone App".to_string(),
                    result: Err("manifest read failed".to_string()),
                },
            ],
            dependency_projects_skipped: 2,
            ports: Ok(vec![port(3000, 4242, Some("ws-new")), port(5432, 77, None)]),
        });

        assert_eq!(index.generated_at, "2026-12-18T10:00:00Z");
        assert_eq!(index.projects.len(), 3);
        assert_eq!(index.projects[0].name, "New App");
        assert!(index.projects[0].branch.is_none());
        assert_eq!(index.projects[1].branch.as_deref(), Some("main"));
        assert_eq!(index.projects[2].id, "ws-gone");
        assert!(!index.projects[2].available);
        assert_eq!(index.unavailable_projects, 1);
        assert_eq!(index.snapshot_failures, 1);
        assert_eq!(index.total_projects, 3);
        assert!(!index.truncated.projects);

        assert_eq!(index.total_diagnostics, 3);
        assert_eq!(index.diagnostics[0].severity, Severity::Error);
        assert_eq!(index.diagnostics[0].project_name, "New App");
        assert_eq!(index.diagnostics[1].severity, Severity::Warning);
        assert_eq!(index.diagnostics[2].severity, Severity::Hint);
        assert!(!index.truncated.diagnostics);

        assert_eq!(index.total_declared_dependencies, 2);
        assert_eq!(index.declared_dependencies.len(), 2);
        assert_eq!(index.declared_dependencies[0].name, "react");
        assert_eq!(index.declared_dependencies[0].kind, "runtime");
        assert_eq!(index.total_resolved_dependencies, 3);
        assert_eq!(index.resolved_dependencies.len(), 3);
        let local = index
            .resolved_dependencies
            .iter()
            .find(|entry| entry.name == "local-lib")
            .expect("local dependency");
        assert!(local.local);
        assert!(!local.direct);
        assert_eq!(index.dependency_projects_skipped, 2);
        assert_eq!(index.dependency_failures, 1);
        assert!(!index.truncated.declared_dependencies);
        assert!(!index.truncated.resolved_dependencies);
        assert!(!index.truncated.dependency_inventories);

        assert_eq!(index.total_ports, 2);
        assert_eq!(index.ports.len(), 2);
        let managed = index
            .ports
            .iter()
            .find(|entry| entry.port == 3000)
            .expect("managed port");
        assert_eq!(managed.project_name.as_deref(), Some("New App"));
        assert_eq!(managed.script.as_deref(), Some("dev"));
        let system = index
            .ports
            .iter()
            .find(|entry| entry.port == 5432)
            .expect("system port");
        assert!(system.project_name.is_none());
        assert!(index.ports_error.is_none());
        assert!(!index.truncated.ports);

        let json = serde_json::to_value(&index).expect("serialized index");
        assert_eq!(json["generatedAt"], "2026-12-18T10:00:00Z");
        assert_eq!(json["projects"][0]["rootPath"], "C:/projects/New App");
        assert_eq!(json["projects"][0]["ideName"], "VS Code");
        assert_eq!(json["diagnostics"][0]["workspaceId"], "ws-new");
        assert_eq!(json["declaredDependencies"][0]["kind"], "runtime");
        assert_eq!(json["resolvedDependencies"][0]["name"], "local-lib");
        assert_eq!(json["resolvedDependencies"][0]["local"], true);
        assert_eq!(json["ports"][0]["projectName"], "New App");
        assert_eq!(json["totalProjects"], 3);
        assert_eq!(json["snapshotFailures"], 1);
        assert_eq!(json["portsError"], serde_json::Value::Null);
        assert_eq!(json["truncated"]["declaredDependencies"], false);
        assert!(json["projects"][0].get("branch").is_none());
    }

    #[test]
    fn reports_port_collection_failures_without_failing_the_index() {
        let index = compile_index(IndexSources {
            generated_at: now(),
            summaries: vec![summary("ws-1", "App", "2026-12-18T09:00:00Z", true, None)],
            diagnostics_by_workspace: HashMap::new(),
            snapshot_failures: 0,
            inventories: Vec::new(),
            dependency_projects_skipped: 0,
            ports: Err(
                "Port inspection requires the lsof or ss command on this platform.".to_string(),
            ),
        });

        assert!(index.ports.is_empty());
        assert_eq!(index.total_ports, 0);
        assert_eq!(
            index.ports_error.as_deref(),
            Some("Port inspection requires the lsof or ss command on this platform.")
        );
        assert_eq!(index.projects.len(), 1);
    }

    #[test]
    fn enforces_index_limits_and_clips_oversized_fields() {
        let mut summaries: Vec<ProjectSummary> = (0..=MAX_INDEX_PROJECTS)
            .map(|index| {
                summary(
                    &format!("ws-{index:03}"),
                    &format!("app-{index:03}"),
                    "2026-12-18T09:00:00Z",
                    true,
                    None,
                )
            })
            .collect();
        summaries[0].root_path = "x".repeat(MAX_FIELD_CHARS + 40);

        let mut diagnostics = Vec::new();
        for index in 0..=MAX_INDEX_DIAGNOSTICS {
            diagnostics.push(diagnostic(
                "src/main.ts",
                Severity::Information,
                &format!("message-{index}-{}", "y".repeat(MAX_FIELD_CHARS + 20)),
                index,
            ));
        }

        let declared_items: Vec<Dependency> = (0..=MAX_INDEX_DECLARED_DEPENDENCIES)
            .map(|index| {
                declared(
                    &format!("declared-{index}"),
                    "^1.0.0",
                    DependencyKind::Runtime,
                    "package.json",
                )
            })
            .collect();
        let locked_items: Vec<LockedDependency> = (0..=MAX_INDEX_RESOLVED_DEPENDENCIES)
            .map(|index| locked(&format!("locked-{index}"), "1.0.0", false, false))
            .collect();
        let mut oversized_inventory = inventory(declared_items, locked_items);
        oversized_inventory.truncated = true;

        let ports: Vec<ListeningPort> = (0..=MAX_INDEX_PORTS)
            .map(|index| port(10_000 + index as u16, 1000 + index as u32, None))
            .collect();

        let index = compile_index(IndexSources {
            generated_at: now(),
            summaries,
            diagnostics_by_workspace: HashMap::from([("ws-000".to_string(), diagnostics)]),
            snapshot_failures: 0,
            inventories: vec![DependencyScan {
                workspace_id: "ws-000".to_string(),
                project_name: "app-000".to_string(),
                result: Ok(oversized_inventory),
            }],
            dependency_projects_skipped: 74,
            ports: Ok(ports),
        });

        assert_eq!(index.total_projects, MAX_INDEX_PROJECTS + 1);
        assert_eq!(index.projects.len(), MAX_INDEX_PROJECTS);
        assert!(index.truncated.projects);
        assert!(index.projects.iter().all(|project| project.id != "ws-200"));

        assert_eq!(index.total_diagnostics, MAX_INDEX_DIAGNOSTICS + 1);
        assert_eq!(index.diagnostics.len(), MAX_INDEX_DIAGNOSTICS);
        assert!(index.truncated.diagnostics);
        assert!(index
            .diagnostics
            .iter()
            .all(|item| item.message.chars().count() <= MAX_FIELD_CHARS));
        assert!(index
            .projects
            .iter()
            .all(|project| project.root_path.chars().count() <= MAX_FIELD_CHARS));

        assert_eq!(
            index.total_declared_dependencies,
            MAX_INDEX_DECLARED_DEPENDENCIES + 1
        );
        assert_eq!(
            index.declared_dependencies.len(),
            MAX_INDEX_DECLARED_DEPENDENCIES
        );
        assert!(index.truncated.declared_dependencies);
        assert_eq!(
            index.total_resolved_dependencies,
            MAX_INDEX_RESOLVED_DEPENDENCIES + 1
        );
        assert_eq!(
            index.resolved_dependencies.len(),
            MAX_INDEX_RESOLVED_DEPENDENCIES
        );
        assert!(index.truncated.resolved_dependencies);
        assert!(index.truncated.dependency_inventories);
        assert_eq!(index.dependency_projects_skipped, 74);

        assert_eq!(index.total_ports, MAX_INDEX_PORTS + 1);
        assert_eq!(index.ports.len(), MAX_INDEX_PORTS);
        assert!(index.truncated.ports);
    }
}
