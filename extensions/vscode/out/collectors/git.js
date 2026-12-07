"use strict";
Object.defineProperty(exports, "__esModule", { value: true });
exports.collectGitStatus = collectGitStatus;
exports.parseGitStatus = parseGitStatus;
const child_process_1 = require("child_process");
const util_1 = require("util");
const execFileAsync = (0, util_1.promisify)(child_process_1.execFile);
const MAX_CHANGED_FILES = 200;
async function collectGitStatus(root) {
    const collectedAt = new Date().toISOString();
    try {
        const { stdout } = await execFileAsync("git", [
            "-C",
            root,
            "status",
            "--porcelain=v2",
            "--branch",
            "--untracked-files=normal",
        ], {
            timeout: 8_000,
            maxBuffer: 4 * 1024 * 1024,
            windowsHide: true,
        });
        return parseGitStatus(stdout, collectedAt);
    }
    catch (error) {
        const candidate = error;
        if (candidate.stdout &&
            !candidate.stderr?.includes("not a git repository")) {
            return parseGitStatus(candidate.stdout, collectedAt);
        }
        return emptyStatus(collectedAt);
    }
}
function parseGitStatus(output, collectedAt = new Date().toISOString()) {
    const status = emptyStatus(collectedAt);
    status.isRepository = true;
    const changed = new Set();
    for (const line of output.split(/\r?\n/)) {
        if (line.startsWith("# branch.head ")) {
            const branch = line.slice("# branch.head ".length);
            if (branch !== "(detached)") {
                status.branch = branch;
            }
            continue;
        }
        if (line.startsWith("# branch.upstream ")) {
            const upstream = line.slice("# branch.upstream ".length);
            if (upstream !== "(gone)") {
                status.upstream = upstream;
            }
            continue;
        }
        if (line.startsWith("# branch.ab ")) {
            for (const part of line.slice("# branch.ab ".length).split(/\s+/)) {
                if (part.startsWith("+")) {
                    status.ahead = Number.parseInt(part.slice(1), 10) || 0;
                }
                else if (part.startsWith("-")) {
                    status.behind = Number.parseInt(part.slice(1), 10) || 0;
                }
            }
            continue;
        }
        if (line.startsWith("#")) {
            continue;
        }
        if (line.startsWith("? ")) {
            status.untracked += 1;
            changed.add(line.slice(2));
            continue;
        }
        if (line.startsWith("! ") || line.length === 0) {
            continue;
        }
        const fields = line.split(" ");
        const kind = fields[0];
        const xy = fields[1] ?? "..";
        const staged = xy.charAt(0) || ".";
        const unstaged = xy.charAt(1) || ".";
        if (staged !== ".") {
            status.staged += 1;
            if (staged === "R") {
                status.renamed += 1;
            }
        }
        if (unstaged === "M" || unstaged === "T") {
            status.modified += 1;
        }
        else if (unstaged === "D") {
            status.deleted += 1;
        }
        else if (unstaged === "R") {
            status.renamed += 1;
        }
        if (kind === "u") {
            status.modified += 1;
        }
        const file = changedPath(kind, fields, line);
        if (file) {
            changed.add(file);
        }
    }
    status.changedFiles = Array.from(changed).slice(0, MAX_CHANGED_FILES);
    return status;
}
function changedPath(kind, fields, line) {
    if (kind === "1") {
        return fields.slice(8).join(" ") || undefined;
    }
    if (kind === "2") {
        return fields.slice(9).join(" ").split("\t")[0] || undefined;
    }
    if (kind === "u") {
        return fields.slice(10).join(" ") || undefined;
    }
    return line.slice(2).trim() || undefined;
}
function emptyStatus(collectedAt) {
    return {
        isRepository: false,
        ahead: 0,
        behind: 0,
        staged: 0,
        modified: 0,
        untracked: 0,
        deleted: 0,
        renamed: 0,
        changedFiles: [],
        collectedAt,
    };
}
//# sourceMappingURL=git.js.map