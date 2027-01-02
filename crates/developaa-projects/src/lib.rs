pub mod advisory;
pub mod detect;
pub mod error;
pub mod identity;
pub mod installed;
pub mod inventory;
pub mod lockfile;
pub mod manager;
pub mod outdated;
mod registry;
pub mod sbom;

pub use detect::{detect_project, DetectedProject};
pub use error::{Error, Result};
pub use identity::{display_path, path_key, same_path, stable_workspace_id};
pub use inventory::{
    dependency_inventory, Dependency, DependencyInventory, DependencyKind, InventoryCoverage,
};
pub use lockfile::{LockedDependency, LockfileSummary};
pub use manager::ProjectManager;
pub use sbom::cyclonedx_sbom;
