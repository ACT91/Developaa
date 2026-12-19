//! Conservative registry identity and package-name checks shared by
//! dependency verification actions.

use crate::lockfile::LockedDependency;

pub(crate) const MAX_NPM_NAME_CHARS: usize = 214;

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

pub(crate) fn valid_npm_name(name: &str) -> bool {
    if name.is_empty() || name.len() > MAX_NPM_NAME_CHARS {
        return false;
    }
    if let Some(rest) = name.strip_prefix('@') {
        let Some((scope, package)) = rest.split_once('/') else {
            return false;
        };
        !package.contains('/') && valid_npm_segment(scope) && valid_npm_segment(package)
    } else {
        !name.contains('/') && valid_npm_segment(name)
    }
}

fn valid_npm_segment(segment: &str) -> bool {
    !segment.is_empty()
        && !segment.starts_with('.')
        && !segment.starts_with('_')
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~'))
}
