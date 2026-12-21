//! Conservative registry identity and package-name checks shared by
//! dependency verification actions.

use crate::lockfile::{valid_lock_version, LockedDependency};

pub(crate) const MAX_NPM_NAME_CHARS: usize = 214;
pub(crate) const MAX_PYPI_NAME_CHARS: usize = 200;
pub(crate) const MAX_COMPOSER_NAME_CHARS: usize = 200;
pub(crate) const MAX_VERSION_CHARS: usize = 100;

pub(crate) const PYPI_SIMPLE_URL: &str = "https://pypi.org/simple";
pub(crate) const PACKAGIST_NOTIFICATION_URL: &str = "https://packagist.org/downloads/";

/// Return the registry ecosystem only when the lockfile entry has a confirmed
/// registry identity. Local, git, custom-registry, and unconfirmed alias
/// entries return `None`.
pub(crate) fn registry_ecosystem(entry: &LockedDependency) -> Option<&'static str> {
    if entry.local {
        return None;
    }
    match entry.source.as_str() {
        "package-lock.json" if npm_resolved_from_registry(entry) => Some("npm"),
        "yarn.lock" if yarn_registry_identity(entry) => Some("npm"),
        "pnpm-lock.yaml" if pnpm_registry_identity(entry) => Some("npm"),
        "Cargo.lock" if entry.resolved.as_deref().is_some_and(is_crates_io) => Some("crates.io"),
        "poetry.lock" if pypi_registry_identity(entry) => Some("PyPI"),
        "Pipfile.lock" if pypi_registry_identity(entry) => Some("PyPI"),
        "composer.lock" if packagist_registry_identity(entry) => Some("Packagist"),
        _ => None,
    }
}

fn pypi_registry_identity(entry: &LockedDependency) -> bool {
    if !valid_pypi_name(&entry.name) || !valid_python_version(&entry.version) {
        return false;
    }
    match entry.source.as_str() {
        // Poetry records no `[package.source]` block for packages resolved
        // from the default PyPI index. An explicit source is only accepted
        // when it names the public PyPI simple index.
        "poetry.lock" => match entry.resolved.as_deref() {
            None => true,
            Some(url) => is_pypi_simple_url(url),
        },
        // Pipfile.lock entries are confirmed only when the lockfile records
        // the public PyPI simple index for the selected source.
        "Pipfile.lock" => entry.resolved.as_deref().is_some_and(is_pypi_simple_url),
        _ => false,
    }
}

fn packagist_registry_identity(entry: &LockedDependency) -> bool {
    valid_composer_name(&entry.name)
        && valid_composer_version(&entry.version)
        && entry.resolved.as_deref() == Some(PACKAGIST_NOTIFICATION_URL)
}

fn pnpm_registry_identity(entry: &LockedDependency) -> bool {
    if !valid_npm_name(&entry.name) || !valid_lock_version(&entry.version) {
        return false;
    }
    // Registry entries may omit the tarball URL (integrity-only resolution), in
    // which case the validated `<name>@<version>` key is the only source. If a
    // URL or other resolution is recorded, require it to identify the registry
    // tarball for this exact name and version so git and custom tarballs stay
    // unconfirmed.
    match entry.resolved.as_deref() {
        Some(_) => npm_resolved_from_registry(entry),
        None => true,
    }
}

fn yarn_registry_identity(entry: &LockedDependency) -> bool {
    if !valid_npm_name(&entry.name) || !valid_lock_version(&entry.version) {
        return false;
    }
    if npm_resolved_from_registry(entry) {
        return true;
    }
    // Yarn Berry records registry resolutions without a tarball URL, such as
    // `react@npm:18.3.1`. Patched, workspace, git, and alias resolutions do not
    // start with `<name>@npm:<version>` and stay unconfirmed.
    let Some(resolved) = entry.resolved.as_deref() else {
        return false;
    };
    resolved
        .strip_prefix(entry.name.as_str())
        .and_then(|rest| rest.strip_prefix("@npm:"))
        .is_some_and(|version| version == entry.version)
}

fn is_crates_io(source: &str) -> bool {
    source == "registry+https://github.com/rust-lang/crates.io-index"
}

pub(crate) fn is_pypi_simple_url(url: &str) -> bool {
    url == PYPI_SIMPLE_URL || url == "https://pypi.org/simple/"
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

/// Validate a PyPI project name using the PEP 508 name character set.
pub(crate) fn valid_pypi_name(name: &str) -> bool {
    if name.is_empty() || name.len() > MAX_PYPI_NAME_CHARS {
        return false;
    }
    let bytes = name.as_bytes();
    bytes[0].is_ascii_alphanumeric()
        && bytes[bytes.len() - 1].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// Normalize a Python project name per PEP 503.
pub(crate) fn pypi_normalize(name: &str) -> String {
    let mut normalized = String::with_capacity(name.len());
    let mut separator = false;
    for character in name.chars() {
        if matches!(character, '-' | '_' | '.') {
            separator = true;
        } else {
            if separator && !normalized.is_empty() {
                normalized.push('-');
            }
            separator = false;
            normalized.push(character.to_ascii_lowercase());
        }
    }
    normalized
}

/// Validate a Composer package name as lowercase `vendor/package`.
pub(crate) fn valid_composer_name(name: &str) -> bool {
    if name.is_empty() || name.len() > MAX_COMPOSER_NAME_CHARS {
        return false;
    }
    let Some((vendor, package)) = name.split_once('/') else {
        return false;
    };
    !package.contains('/') && valid_composer_segment(vendor) && valid_composer_segment(package)
}

fn valid_composer_segment(segment: &str) -> bool {
    if segment.is_empty() {
        return false;
    }
    let bytes = segment.as_bytes();
    let alphanumeric = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    alphanumeric(bytes[0])
        && alphanumeric(bytes[bytes.len() - 1])
        && bytes
            .iter()
            .all(|byte| alphanumeric(*byte) || matches!(byte, b'-' | b'_' | b'.'))
}

pub(crate) fn valid_python_version(version: &str) -> bool {
    let mut chars = version.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_digit())
        && version.len() <= MAX_VERSION_CHARS
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '+' | '!'))
}

pub(crate) fn valid_composer_version(version: &str) -> bool {
    let trimmed = version
        .strip_prefix('v')
        .or_else(|| version.strip_prefix('V'))
        .unwrap_or(version);
    let mut chars = trimmed.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_digit())
        && version.len() <= MAX_VERSION_CHARS
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '+' | '_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, version: &str, source: &str, resolved: Option<&str>) -> LockedDependency {
        LockedDependency {
            name: name.to_string(),
            version: version.to_string(),
            source: source.to_string(),
            direct: false,
            local: false,
            resolved: resolved.map(str::to_string),
            scope: None,
        }
    }

    #[test]
    fn normalizes_python_project_names_per_pep_503() {
        assert_eq!(pypi_normalize("Flask-SQLAlchemy"), "flask-sqlalchemy");
        assert_eq!(pypi_normalize("typing_extensions"), "typing-extensions");
        assert_eq!(pypi_normalize("zope.interface"), "zope-interface");
        assert_eq!(pypi_normalize("a---b___c"), "a-b-c");
        assert!(valid_pypi_name("Flask_SQLAlchemy"));
        assert!(!valid_pypi_name("-bad"));
        assert!(!valid_pypi_name("bad/name"));
    }

    #[test]
    fn validates_composer_names_and_versions() {
        assert!(valid_composer_name("monolog/monolog"));
        assert!(valid_composer_name("symfony/http-foundation"));
        assert!(!valid_composer_name("Monolog/Monolog"));
        assert!(!valid_composer_name("monolog"));
        assert!(!valid_composer_name("monolog/monolog/extra"));
        assert!(!valid_composer_name("../escape"));
        assert!(valid_composer_version("3.14.0"));
        assert!(valid_composer_version("v3.0.3"));
        assert!(valid_composer_version("2.0"));
        assert!(!valid_composer_version("dev-main"));
        assert!(!valid_composer_version("v"));
    }

    #[test]
    fn identifies_only_confirmed_pypi_and_packagist_entries() {
        assert_eq!(
            registry_ecosystem(&entry("requests", "2.31.0", "poetry.lock", None)),
            Some("PyPI")
        );
        assert_eq!(
            registry_ecosystem(&entry(
                "requests",
                "2.31.0",
                "poetry.lock",
                Some("https://pypi.org/simple")
            )),
            Some("PyPI")
        );
        assert_eq!(
            registry_ecosystem(&entry(
                "requests",
                "2.31.0",
                "poetry.lock",
                Some("https://internal.example/simple")
            )),
            None
        );
        assert_eq!(
            registry_ecosystem(&entry("flask", "3.0.2", "Pipfile.lock", None)),
            None
        );
        assert_eq!(
            registry_ecosystem(&entry(
                "flask",
                "3.0.2",
                "Pipfile.lock",
                Some("https://pypi.org/simple")
            )),
            Some("PyPI")
        );
        assert_eq!(
            registry_ecosystem(&entry(
                "monolog/monolog",
                "3.14.0",
                "composer.lock",
                Some("https://packagist.org/downloads/")
            )),
            Some("Packagist")
        );
        assert_eq!(
            registry_ecosystem(&entry(
                "monolog/monolog",
                "3.14.0",
                "composer.lock",
                Some("https://github.com/Seldaek/monolog.git")
            )),
            None
        );
        let mut local = entry(
            "monolog/monolog",
            "3.14.0",
            "composer.lock",
            Some("https://packagist.org/downloads/"),
        );
        local.local = true;
        assert_eq!(registry_ecosystem(&local), None);
    }
}
