use sha1::{Digest, Sha1};

/// Normalize a project path for display and storage.
///
/// Windows paths are converted to native separators and stripped of the
/// extended-length prefix that `canonicalize` can introduce. POSIX paths keep
/// their native separators. Trailing separators are removed except for a root.
pub fn display_path(path: &str) -> String {
    let mut value = path.to_string();
    #[cfg(windows)]
    {
        value = strip_verbatim(&value);
        value = value.replace('/', "\\");
        while value.len() > 3 && value.ends_with('\\') {
            value.pop();
        }
    }
    #[cfg(not(windows))]
    {
        while value.len() > 1 && value.ends_with('/') {
            value.pop();
        }
    }
    value
}

/// Stable comparison key for a project path.
///
/// Windows paths are case-insensitive, so the key is lowercased there. The
/// same normalization is used by the IDE connector when it derives workspace
/// IDs, which lets the desktop and the connector address the same project.
pub fn path_key(path: &str) -> String {
    let value = display_path(path);
    #[cfg(windows)]
    {
        value.to_lowercase()
    }
    #[cfg(not(windows))]
    {
        value
    }
}

/// Derive the same stable workspace ID as the VS Code connector.
///
/// The identifier is `ws-` followed by the first 20 hex characters of the
/// SHA-1 digest of the normalized path.
pub fn stable_workspace_id(path: &str) -> String {
    let key = path_key(path);
    let digest = Sha1::digest(key.as_bytes());
    let mut hex = String::with_capacity(40);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(hex, "{byte:02x}");
    }
    format!("ws-{}", &hex[..20])
}

pub fn same_path(left: &str, right: &str) -> bool {
    path_key(left) == path_key(right)
}

#[cfg(windows)]
fn strip_verbatim(value: &str) -> String {
    if let Some(rest) = value.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = value.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_id_is_short_and_prefixed() {
        let id = stable_workspace_id("C:/Projects/Example");
        assert!(id.starts_with("ws-"));
        assert_eq!(id.len(), 23);
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths_are_case_insensitive_and_normalized() {
        let left = stable_workspace_id(r"C:\Projects\Example\");
        let right = stable_workspace_id(r"\\?\c:/projects/example");
        assert_eq!(left, right);
        assert_eq!(
            display_path(r"\\?\C:\Projects\Example\"),
            r"C:\Projects\Example"
        );
        assert_eq!(display_path(r"C:\"), r"C:\");
        assert_eq!(
            display_path(r"\\?\UNC\BuildHost\Share\Project\"),
            r"\\BuildHost\Share\Project"
        );
        assert!(same_path(
            r"\\?\UNC\BuildHost\Share\Project\",
            r"\\buildhost\share\project"
        ));
    }

    #[cfg(not(windows))]
    #[test]
    fn posix_paths_keep_case_and_trim_trailing_separator() {
        assert_eq!(display_path("/Projects/Example/"), "/Projects/Example");
        assert_eq!(display_path("/"), "/");
        assert_ne!(
            stable_workspace_id("/Projects/Example"),
            stable_workspace_id("/projects/example")
        );
    }
}
