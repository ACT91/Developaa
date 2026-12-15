use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use developaa_protocol::types::{now, GitChangedFile, GitCommit, GitStatus};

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
    let mut status = parse_status(&stdout);
    status.recent_commits = collect_commits(path).unwrap_or_default();
    Ok(status)
}

fn collect_commits(path: &Path) -> Result<Vec<GitCommit>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(path)
        .args([
            "log",
            "-n",
            "20",
            "-z",
            "--pretty=format:%H%x1f%h%x1f%an%x1f%aI%x1f%s",
        ])
        .output()?;

    if !output.status.success() {
        // A repository with no commits has no history to show.
        return Ok(Vec::new());
    }

    Ok(parse_commits(&String::from_utf8_lossy(&output.stdout)))
}

pub fn parse_commits(output: &str) -> Vec<GitCommit> {
    output
        .split('\0')
        .filter_map(|record| {
            let record = record.trim_matches('\n');
            if record.is_empty() {
                return None;
            }
            let mut fields = record.splitn(5, '\u{1f}');
            let hash = fields.next()?.trim().to_string();
            let short_hash = fields.next()?.trim().to_string();
            let author = fields.next()?.trim().to_string();
            let authored_at = fields.next()?.trim().to_string();
            let summary = fields.next().unwrap_or_default().trim().to_string();
            if hash.is_empty() {
                return None;
            }
            Some(GitCommit {
                hash,
                short_hash,
                author,
                authored_at,
                summary,
            })
        })
        .collect()
}

pub fn parse_status(output: &str) -> GitStatus {
    let mut status = GitStatus {
        is_repository: true,
        collected_at: now(),
        ..GitStatus::default()
    };
    let mut changed = BTreeMap::<String, GitChangedFile>::new();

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
            changed.insert(
                path.to_string(),
                GitChangedFile {
                    path: path.to_string(),
                    index_status: ".".into(),
                    worktree_status: "?".into(),
                    untracked: true,
                    ..GitChangedFile::default()
                },
            );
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

        if let Some(detail) = changed_detail(kind, &fields, line, staged, unstaged) {
            changed.insert(detail.path.clone(), detail);
        }
    }

    status.changed_file_details = changed.into_values().collect();
    status.changed_files = status
        .changed_file_details
        .iter()
        .map(|file| file.path.clone())
        .collect();
    status
}

fn changed_detail(
    kind: &str,
    fields: &[&str],
    line: &str,
    index: char,
    worktree: char,
) -> Option<GitChangedFile> {
    let (path, previous_path) = if kind == "2" {
        let tail = fields.get(9..)?.join(" ");
        let mut parts = tail.splitn(2, '\t');
        (parts.next()?.to_string(), parts.next().map(str::to_string))
    } else {
        (changed_path(kind, fields, line)?, None)
    };
    if path.is_empty() {
        return None;
    }
    Some(GitChangedFile {
        path,
        index_status: index.to_string(),
        worktree_status: worktree.to_string(),
        untracked: false,
        conflicted: kind == "u",
        previous_path,
    })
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
2 R. N... 100644 100644 100644 abc abc R100 src/new.ts\tsrc/old.ts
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

        let app = status
            .changed_file_details
            .iter()
            .find(|file| file.path == "src/app.ts")
            .expect("app.ts detail");
        assert_eq!(app.index_status, "M");
        assert_eq!(app.worktree_status, ".");
        let api = status
            .changed_file_details
            .iter()
            .find(|file| file.path == "src/api.ts")
            .expect("api.ts detail");
        assert_eq!(api.index_status, ".");
        assert_eq!(api.worktree_status, "M");
        let renamed = status
            .changed_file_details
            .iter()
            .find(|file| file.path == "src/new.ts")
            .expect("renamed detail");
        assert_eq!(renamed.index_status, "R");
        assert_eq!(renamed.previous_path.as_deref(), Some("src/old.ts"));
        let notes = status
            .changed_file_details
            .iter()
            .find(|file| file.path == "notes.md")
            .expect("untracked detail");
        assert!(notes.untracked);
        assert_eq!(notes.worktree_status, "?");
    }

    #[test]
    fn parses_recent_commits() {
        let output = "abc123\u{1f}abc1234\u{1f}Ada Lovelace\u{1f}2026-12-15T09:00:00+02:00\u{1f}Add feature\0def456\u{1f}def4567\u{1f}Grace Hopper\u{1f}2026-12-14T18:30:00Z\u{1f}Fix parser\0";
        let commits = parse_commits(output);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].hash, "abc123");
        assert_eq!(commits[0].short_hash, "abc1234");
        assert_eq!(commits[0].author, "Ada Lovelace");
        assert_eq!(commits[0].summary, "Add feature");
        assert_eq!(commits[1].short_hash, "def4567");
        assert_eq!(commits[1].summary, "Fix parser");
    }

    #[test]
    fn ignores_empty_commit_output() {
        assert!(parse_commits("").is_empty());
    }

    #[test]
    fn handles_detached_head() {
        let status = parse_status("# branch.head (detached)\n");
        assert!(status.branch.is_none());
    }
}
