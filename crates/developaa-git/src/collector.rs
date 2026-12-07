use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use developaa_protocol::types::{now, GitStatus};

use crate::error::{Error, Result};

/// Collect git status using the developer's installed git binary. This keeps
/// Developaa aligned with the repository state the developer actually sees
/// (including worktrees and submodules) without embedding a second git
/// implementation.
pub fn collect_status(path: &Path) -> Result<GitStatus> {
    let output = Command::new("git")
        .arg("-C")
        .arg(path)
        .args([
            "status",
            "--porcelain=v2",
            "--branch",
            "--untracked-files=normal",
        ])
        .output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("not a git repository") {
            return Ok(GitStatus {
                is_repository: false,
                collected_at: now(),
                ..GitStatus::default()
            });
        }
        return Err(Error::Command(stderr.trim().to_string()));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(parse_status(&stdout))
}

pub fn parse_status(output: &str) -> GitStatus {
    let mut status = GitStatus {
        is_repository: true,
        collected_at: now(),
        ..GitStatus::default()
    };
    let mut changed = BTreeSet::new();

    for line in output.lines() {
        if let Some(header) = line.strip_prefix("# branch.head ") {
            if header != "(detached)" {
                status.branch = Some(header.to_string());
            }
            continue;
        }
        if let Some(header) = line.strip_prefix("# branch.upstream ") {
            if header != "(gone)" {
                status.upstream = Some(header.to_string());
            }
            continue;
        }
        if let Some(header) = line.strip_prefix("# branch.ab ") {
            for part in header.split_whitespace() {
                if let Some(value) = part.strip_prefix('+') {
                    status.ahead = value.parse().unwrap_or(0);
                } else if let Some(value) = part.strip_prefix('-') {
                    status.behind = value.parse().unwrap_or(0);
                }
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if let Some(path) = line.strip_prefix("? ") {
            status.untracked += 1;
            changed.insert(path.to_string());
            continue;
        }
        if line.starts_with("! ") {
            continue;
        }

        let fields: Vec<&str> = line.split(' ').collect();
        let kind = fields.first().copied().unwrap_or_default();
        let xy = fields.get(1).copied().unwrap_or("..");
        let mut chars = xy.chars();
        let staged = chars.next().unwrap_or('.');
        let unstaged = chars.next().unwrap_or('.');

        if staged != '.' {
            status.staged += 1;
            if staged == 'R' {
                status.renamed += 1;
            }
        }

        match unstaged {
            'M' => status.modified += 1,
            'D' => status.deleted += 1,
            'R' => status.renamed += 1,
            'T' => status.modified += 1,
            _ => {}
        }

        if kind == "u" {
            status.modified += 1;
        }

        if let Some(path) = changed_path(kind, &fields, line) {
            changed.insert(path);
        }
    }

    status.changed_files = changed.into_iter().collect();
    status
}

fn changed_path(kind: &str, fields: &[&str], line: &str) -> Option<String> {
    let path = match kind {
        "1" => fields.get(8..)?.join(" "),
        "2" => {
            let tail = fields.get(9..)?.join(" ");
            tail.split('\t').next()?.to_string()
        }
        "u" => fields.get(10..)?.join(" "),
        _ => line.get(2..)?.trim().to_string(),
    };
    if path.is_empty() {
        None
    } else {
        Some(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_branch_and_changes() {
        let output = "\
# branch.oid 1234567
# branch.head feature/dashboard
# branch.upstream origin/feature/dashboard
# branch.ab +2 -1
1 M. N... 100644 100644 100644 abc abc src/app.ts
1 .M N... 100644 100644 100644 abc abc src/api.ts
2 R. N... 100644 100644 100644 abc abc src/new.ts\tsrc/old.ts
? notes.md
";
        let status = parse_status(output);
        assert!(status.is_repository);
        assert_eq!(status.branch.as_deref(), Some("feature/dashboard"));
        assert_eq!(status.upstream.as_deref(), Some("origin/feature/dashboard"));
        assert_eq!(status.ahead, 2);
        assert_eq!(status.behind, 1);
        assert_eq!(status.staged, 2);
        assert_eq!(status.modified, 1);
        assert_eq!(status.renamed, 1);
        assert_eq!(status.untracked, 1);
        assert!(status.changed_files.contains(&"src/app.ts".to_string()));
        assert!(status.changed_files.contains(&"notes.md".to_string()));
    }

    #[test]
    fn handles_detached_head() {
        let status = parse_status("# branch.head (detached)\n");
        assert!(status.branch.is_none());
    }
}
