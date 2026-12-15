//! Conservative registry identity checks shared by SBOM and advisory queries.

use crate::lockfile::LockedDependency;

/// Return the registry ecosystem only when the lockfile entry has a confirmed
/// registry identity. Local, git, and unconfirmed alias entries return `None`.
pub(crate) fn registry_ecosystem(entry: &LockedDependency) -> Option<&'static str> {
    if entry.local {
        return None;
    }
    match entry.source.as_str() {
        "package-lock.json" if npm_resolved_from_registry(entry) => Some("npm"),
        "Cargo.lock" if entry.resolved.as_deref().is_some_and(is_crates_io) => Some("crates.io"),
        _ => None,
    }
}

fn is_crates_io(source: &str) -> bool {
    source == "registry+https://github.com/rust-lang/crates.io-index"
}

fn npm_resolved_from_registry(entry: &LockedDependency) -> bool {
    let Some(resolved) = entry.resolved.as_deref() else {
        return false;
    };
    if !resolved.starts_with("http://") && !resolved.starts_with("https://") {
        return false;
    }
    let Some(file) = resolved
        .split(['?', '#'])
        .next()
        .and_then(|path| path.rsplit('/').next())
    else {
        return false;
    };
    let package = entry.name.rsplit('/').next().unwrap_or(&entry.name);
    file == format!("{package}-{}.tgz", entry.version)
}
