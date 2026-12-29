use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Component, Path};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use developaa_protocol::types::{
    now, GitChangedFile, GitCommit, GitDiffSection, GitFileDiff, GitStatus,
};

use crate::error::{Error, Result};

/// Upper bound for each staged, unstaged, or untracked diff section.
pub const MAX_DIFF_BYTES: usize = 256 * 1024;
const DIFF_TIMEOUT: Duration = Duration::from_secs(15);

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

/// Normalize and validate a relative path inside a repository before passing
/// it to git or exposing it to the UI. Paths with parent traversal, absolute
/// prefixes, drive prefixes, or NUL bytes are rejected.
pub fn validate_diff_path(relative: &str) -> Result<String> {
    let trimmed = relative.trim();
    let invalid = || Error::InvalidPath("path must stay inside the repository root".into());
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err(invalid());
    }
    let path = Path::new(trimmed);
    if path.is_absolute() {
        return Err(invalid());
    }
    for component in path.components() {
        if !matches!(component, Component::Normal(_)) {
            return Err(invalid());
        }
    }
    Ok(trimmed.replace('\\', "/"))
}

fn ensure_contained(root: &Path, relative: &str) -> Result<()> {
    let canonical_root = root.canonicalize()?;
    let candidate = canonical_root.join(relative);
    let mut existing = Some(candidate.as_path());
    while let Some(path) = existing {
        if path.exists() {
            let canonical = path.canonicalize()?;
            if !canonical.starts_with(&canonical_root) {
                return Err(Error::InvalidPath(
                    "path resolves outside the repository root".into(),
                ));
            }
            return Ok(());
        }
        if path == canonical_root {
            break;
        }
        existing = path.parent();
    }
    Err(Error::InvalidPath(
        "path could not be resolved inside the repository root".into(),
    ))
}

struct GitProcessOutput {
    code: Option<i32>,
    success: bool,
    stdout: Vec<u8>,
    stdout_truncated: bool,
    stderr: Vec<u8>,
    timed_out: bool,
}

fn run_git_bounded(root: &Path, args: &[&str], limit: usize) -> Result<GitProcessOutput> {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(root)
        .arg("--no-pager")
        .arg("--literal-pathspecs")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;
    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| Error::Command("git did not expose stdout".into()))?;
    let stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| Error::Command("git did not expose stderr".into()))?;

    let (stdout_tx, stdout_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buffer = Vec::new();
        let mut truncated = false;
        let mut chunk = [0u8; 8192];
        loop {
            match stdout_pipe.read(&mut chunk) {
                Ok(0) => break,
                Ok(read) => {
                    let remaining = limit.saturating_sub(buffer.len());
                    if read > remaining {
                        buffer.extend_from_slice(&chunk[..remaining]);
                        truncated = true;
                        break;
                    }
                    buffer.extend_from_slice(&chunk[..read]);
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        let _ = stdout_tx.send((buffer, truncated));
    });
    let (stderr_tx, stderr_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = stderr_pipe.take(64 * 1024).read_to_end(&mut buffer);
        let _ = stderr_tx.send(buffer);
    });

    let deadline = Instant::now() + DIFF_TIMEOUT;
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    timed_out = true;
                    break None;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let (stdout, stdout_truncated) = stdout_rx
        .recv_timeout(Duration::from_secs(2))
        .unwrap_or_default();
    let stderr = stderr_rx
        .recv_timeout(Duration::from_secs(2))
        .unwrap_or_default();
    Ok(GitProcessOutput {
        code: status.and_then(|status| status.code()),
        success: status.is_some_and(|status| status.success()),
        stdout,
        stdout_truncated,
        stderr,
        timed_out,
    })
}

fn git_diff_output(root: &Path, args: &[&str], allow_diff_exit: bool) -> Result<(String, bool)> {
    let output = run_git_bounded(root, args, MAX_DIFF_BYTES)?;
    if output.timed_out {
        return Err(Error::Command(
            "git timed out while collecting a diff".into(),
        ));
    }
    let accepted = output.success || (allow_diff_exit && output.code == Some(1));
    if !accepted && !output.stdout_truncated {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr.trim();
        return Err(Error::Command(if detail.is_empty() {
            format!("git diff exited with status {:?}", output.code)
        } else {
            detail.to_string()
        }));
    }
    Ok((
        String::from_utf8_lossy(&output.stdout).into_owned(),
        output.stdout_truncated,
    ))
}

fn diff_looks_binary(text: &str) -> bool {
    text.lines()
        .any(|line| line.starts_with("Binary files ") || line == "GIT binary patch")
}

/// Collect bounded read-only unified diffs for one changed file. Staged and
/// unstaged changes are collected separately, and untracked files are compared
/// against the platform null device. Only fixed git arguments are used and
/// paths are validated and confined to the repository root.
pub fn collect_file_diff(root: &Path, relative: &str) -> Result<GitFileDiff> {
    let path = validate_diff_path(relative)?;
    ensure_contained(root, &path)?;
    let status = collect_status(root)?;
    if !status.is_repository {
        return Err(Error::Command(
            "this workspace is not a git repository".into(),
        ));
    }
    let detail = status
        .changed_file_details
        .iter()
        .find(|file| file.path == path)
        .cloned();
    let previous_path = detail.as_ref().and_then(|file| file.previous_path.clone());
    let mut sections = Vec::new();
    let mut binary = false;

    if let Some(detail) = detail.as_ref() {
        if detail.untracked {
            let null_device = if cfg!(windows) { "NUL" } else { "/dev/null" };
            let args = [
                "diff",
                "--no-index",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                "--unified=3",
                "--",
                null_device,
                path.as_str(),
            ];
            let (diff, truncated) = git_diff_output(root, &args, true)?;
            binary |= diff_looks_binary(&diff);
            sections.push(GitDiffSection {
                kind: "untracked".into(),
                diff,
                truncated,
            });
        } else {
            let previous = previous_path.as_deref().filter(|value| !value.is_empty());
            if detail.index_status != "." {
                let mut args = vec![
                    "diff",
                    "--cached",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--unified=3",
                    "--",
                ];
                if let Some(previous) = previous {
                    if previous != path {
                        args.push(previous);
                    }
                }
                args.push(path.as_str());
                let (diff, truncated) = git_diff_output(root, &args, false)?;
                binary |= diff_looks_binary(&diff);
                sections.push(GitDiffSection {
                    kind: "staged".into(),
                    diff,
                    truncated,
                });
            }
            if detail.worktree_status != "." {
                let mut args = vec![
                    "diff",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--unified=3",
                    "--",
                ];
                if let Some(previous) = previous {
                    if previous != path {
                        args.push(previous);
                    }
                }
                args.push(path.as_str());
                let (diff, truncated) = git_diff_output(root, &args, false)?;
                binary |= diff_looks_binary(&diff);
                sections.push(GitDiffSection {
                    kind: "unstaged".into(),
                    diff,
                    truncated,
                });
            }
        }
    }

    Ok(GitFileDiff {
        path,
        previous_path,
        sections,
        binary,
        collected_at: now(),
    })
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

    fn git_available() -> bool {
        Command::new("git")
            .arg("--version")
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false)
    }

    fn run_git(root: &Path, args: &[&str]) -> bool {
        Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false)
    }

    fn init_repo(root: &Path) {
        assert!(run_git(root, &["init", "-q"]));
        assert!(run_git(root, &["config", "user.email", "test@example.com"]));
        assert!(run_git(root, &["config", "user.name", "Developaa Test"]));
        assert!(run_git(root, &["config", "core.autocrlf", "false"]));
    }

    #[test]
    fn validates_relative_diff_paths() {
        assert!(validate_diff_path("").is_err());
        assert!(validate_diff_path("../outside.txt").is_err());
        assert!(validate_diff_path("src/../escape.ts").is_err());
        assert!(validate_diff_path("src/\0bad.ts").is_err());
        assert!(validate_diff_path("/etc/passwd").is_err());
        assert_eq!(validate_diff_path("src/app.ts").unwrap(), "src/app.ts");
        assert_eq!(validate_diff_path("src\\app.ts").unwrap(), "src/app.ts");
        #[cfg(windows)]
        assert!(validate_diff_path("C:\\Windows\\win.ini").is_err());
    }

    #[test]
    fn collects_staged_and_unstaged_diffs() {
        if !git_available() {
            return;
        }
        let directory = tempfile::tempdir().expect("tempdir");
        let root = directory.path();
        init_repo(root);
        std::fs::create_dir_all(root.join("src")).expect("create src");
        std::fs::write(
            root.join("src/app.ts"),
            "const value = 1;\nconst other = 2;\n",
        )
        .expect("write base file");
        assert!(run_git(root, &["add", "."]));
        assert!(run_git(root, &["commit", "-qm", "initial"]));

        std::fs::write(
            root.join("src/app.ts"),
            "const value = 10;\nconst other = 2;\n",
        )
        .expect("write staged change");
        assert!(run_git(root, &["add", "src/app.ts"]));
        std::fs::write(
            root.join("src/app.ts"),
            "const value = 10;\nconst other = 20;\n",
        )
        .expect("write unstaged change");

        let diff = collect_file_diff(root, "src/app.ts").expect("collect diff");
        assert_eq!(diff.path, "src/app.ts");
        assert!(!diff.binary);
        assert_eq!(diff.sections.len(), 2);
        let staged = diff
            .sections
            .iter()
            .find(|section| section.kind == "staged")
            .expect("staged section");
        assert!(staged.diff.contains("-const value = 1;"));
        assert!(staged.diff.contains("+const value = 10;"));
        assert!(!staged.truncated);
        let unstaged = diff
            .sections
            .iter()
            .find(|section| section.kind == "unstaged")
            .expect("unstaged section");
        assert!(unstaged.diff.contains("-const other = 2;"));
        assert!(unstaged.diff.contains("+const other = 20;"));
        assert!(!unstaged.truncated);

        for unsafe_path in ["../outside.txt", "/etc/passwd", "src/../../escape.ts"] {
            assert!(
                collect_file_diff(root, unsafe_path).is_err(),
                "unsafe path should be rejected: {unsafe_path}"
            );
        }
    }

    #[test]
    fn collects_untracked_and_binary_diffs() {
        if !git_available() {
            return;
        }
        let directory = tempfile::tempdir().expect("tempdir");
        let root = directory.path();
        init_repo(root);
        std::fs::write(root.join("notes.txt"), "hello\nworld\n").expect("write untracked");
        let diff = collect_file_diff(root, "notes.txt").expect("untracked diff");
        assert_eq!(diff.sections.len(), 1);
        assert_eq!(diff.sections[0].kind, "untracked");
        assert!(diff.sections[0].diff.contains("+hello"));
        assert!(diff.sections[0].diff.contains("+world"));
        assert!(!diff.sections[0].truncated);
        assert!(!diff.binary);

        std::fs::write(root.join("image.bin"), b"\0\x01\x02binary").expect("write binary");
        let binary = collect_file_diff(root, "image.bin").expect("binary diff");
        assert!(binary.binary);
        assert_eq!(binary.sections.len(), 1);
        assert_eq!(binary.sections[0].kind, "untracked");
    }

    #[test]
    fn truncates_large_diffs_at_the_section_limit() {
        if !git_available() {
            return;
        }
        let directory = tempfile::tempdir().expect("tempdir");
        let root = directory.path();
        init_repo(root);
        let mut content = String::with_capacity(MAX_DIFF_BYTES + 4_096);
        while content.len() < MAX_DIFF_BYTES + 4_096 {
            content.push_str("0123456789abcdef0123456789abcdef\n");
        }
        std::fs::write(root.join("large.txt"), content).expect("write large file");
        let diff = collect_file_diff(root, "large.txt").expect("large diff");
        let section = &diff.sections[0];
        assert!(section.truncated);
        assert!(!section.diff.is_empty());
        assert!(section.diff.len() <= MAX_DIFF_BYTES);
    }
}
