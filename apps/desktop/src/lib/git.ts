import type { GitChangedFile, GitStatus } from "./types";

const STATUS_LABELS: Record<string, string> = {
  M: "modified",
  A: "added",
  D: "deleted",
  R: "renamed",
  C: "copied",
  T: "type changed",
  U: "conflict",
};

export interface GitFileBadge {
  label: string;
  tone: string;
  title: string;
}

/**
 * Older snapshots and connector publications may only carry paths. Fall back to
 * those without inventing a status for them.
 */
export function changedFileDetails(git: GitStatus): GitChangedFile[] {
  if (git.changedFileDetails.length > 0) {
    return git.changedFileDetails;
  }
  return git.changedFiles.map((path) => ({
    path,
    indexStatus: ".",
    worktreeStatus: ".",
    untracked: false,
    conflicted: false,
  }));
}

export function changedFileBadges(file: GitChangedFile): GitFileBadge[] {
  if (file.conflicted) {
    return [
      {
        label: "conflict",
        tone: "border-destructive/30 bg-destructive/10 text-destructive",
        title: "Unmerged conflict",
      },
    ];
  }
  if (file.untracked) {
    return [
      {
        label: "untracked",
        tone: "border-warning/30 bg-warning/10 text-warning",
        title: "Untracked file",
      },
    ];
  }

  const badges: GitFileBadge[] = [];
  if (file.indexStatus && file.indexStatus !== ".") {
    badges.push({
      label: `staged ${STATUS_LABELS[file.indexStatus] ?? "changed"}`,
      tone: "border-success/30 bg-success/10 text-success",
      title: `Index status ${file.indexStatus}`,
    });
  }
  if (file.worktreeStatus && file.worktreeStatus !== ".") {
    badges.push({
      label: `unstaged ${STATUS_LABELS[file.worktreeStatus] ?? "changed"}`,
      tone: "border-warning/30 bg-warning/10 text-warning",
      title: `Worktree status ${file.worktreeStatus}`,
    });
  }
  if (badges.length === 0) {
    badges.push({
      label: "changed",
      tone: "border-line bg-raised text-muted-foreground",
      title: "Changed file",
    });
  }
  return badges;
}

export function changedFileTitle(file: GitChangedFile): string {
  return file.previousPath ? `${file.previousPath} → ${file.path}` : file.path;
}
