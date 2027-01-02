/**
 * Browser UI smoke test for connector installation and status surfaces.
 *
 * Serves the built desktop frontend, injects a mocked Tauri IPC bridge, and
 * drives the real React UI in a headless Chromium-based browser. Covers:
 * - onboarding not-installed -> install -> installed transition
 * - installed editor, live connection, workspace metadata, and project view
 * - failed install shown honestly without flipping to installed
 * - stale coverage shown with reconnect actions in Extensions and Project view
 * - no supported editor CLI: manual VSIX path and reveal/open actions
 * - missing bundled VSIX: honest missing-package state with disabled actions
 * - managed tasks: catalog start/stop/restart, attributed ports, retained logs,
 *   failure visibility, status bar indicator, and global Services view
 * - editor loop: staged/unstaged/untracked/binary/truncated diffs, read-only
 *   Git copy, open-in-editor success/file-manager fallback/clipboard fallback,
 *   and metadata-search labeling/scope
 * - unified security scan: partial coverage from failed/skipped sources and
 *   truncation, source opt-outs (disabled/not-granted) without false partials,
 *   rule metadata, evidence/remediation, and project security tab
 *
 * Run `npm run build` in apps/desktop first, then `node tests/connector-ui-smoke.mjs`.
 */
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  ".."
);
const distDirectory = path.join(repoRoot, "apps", "desktop", "dist");
const indexFile = path.join(distDirectory, "index.html");

const NOW = "2026-12-27T12:00:00.000Z";
const ROOT_PATH = "C:\\work\\demo-project";
const CLI_PATH =
  "C:\\Users\\Test\\AppData\\Local\\Programs\\Microsoft VS Code\\bin\\code.cmd";
const BUNDLED_FOLDER = "C:\\Program Files\\Developaa\\connector";
const BUNDLED_VSIX = `${BUNDLED_FOLDER}\\developaa-vscode-0.1.0.vsix`;
const RECONNECT_MESSAGE =
  "Opened C:\\work\\demo-project in Visual Studio Code. Diagnostics refresh when the Developaa extension connects and publishes.";
const INSTALL_MESSAGE =
  "Installed Developaa 0.1.0 in Visual Studio Code. Open a project in Visual Studio Code to publish diagnostics.";
const INSTALL_ERROR =
  "Visual Studio Code could not install the Developaa extension (exit 7): simulated install failure";

const BUNDLED_AVAILABLE = {
  available: true,
  path: BUNDLED_VSIX,
  folder: BUNDLED_FOLDER,
  fileName: "developaa-vscode-0.1.0.vsix",
  version: "0.1.0",
  extensionId: "developaa.developaa-vscode",
};
const BUNDLED_MISSING = {
  available: false,
  path: null,
  folder: null,
  fileName: null,
  version: null,
  extensionId: null,
};
const EDITOR_INSTALLED = {
  id: "vscode",
  name: "Visual Studio Code",
  cli: CLI_PATH,
  installed: true,
  installedVersion: "0.1.0",
  probeError: null,
};
const EDITOR_NOT_INSTALLED = {
  ...EDITOR_INSTALLED,
  installed: false,
  installedVersion: null,
};
const LIVE_CONNECTION = {
  clientName: "Visual Studio Code",
  extensionVersion: "0.1.0",
};

function connectorStatus(bundled, editors, liveConnections = []) {
  return { bundled, editors, liveConnections };
}

const CONNECTED_COVERAGE = {
  state: "connected",
  lastPublishedAt: "2026-12-27T11:45:00.000Z",
  source: "Visual Studio Code",
  extensionVersion: "0.1.0",
};
const STALE_COVERAGE = {
  state: "stale",
  lastPublishedAt: "2026-12-26T09:15:00.000Z",
  source: "Visual Studio Code",
  extensionVersion: "0.1.0",
};
const NOT_COLLECTED_COVERAGE = { state: "not_collected" };

function analysis(healthScore) {
  return {
    totalDiagnostics: 0,
    errors: 0,
    warnings: 0,
    information: 0,
    hints: 0,
    affectedFiles: 0,
    ...(healthScore === undefined ? {} : { healthScore }),
    topFiles: [],
    topRules: [],
    generatedAt: NOW,
  };
}

const PROJECT_INFO = {
  id: "workspace-1",
  name: "demo-project",
  rootPath: ROOT_PATH,
  language: "TypeScript",
  framework: "Vite",
  ide: { name: "Visual Studio Code", version: "1.96.0" },
  available: true,
  registeredAt: NOW,
  lastSeenAt: NOW,
};
const ACTIVITY = {
  activeFile: "src/App.tsx",
  languageId: "typescript",
  updatedAt: NOW,
};

function projectSummary(coverage, healthScore) {
  return {
    ...PROJECT_INFO,
    analysis: analysis(healthScore),
    diagnosticCoverage: coverage,
    activity: ACTIVITY,
    lastSeenAt: NOW,
    updatedAt: NOW,
  };
}

function projectSnapshot(coverage, healthScore) {
  return {
    project: PROJECT_INFO,
    diagnostics: [],
    activity: ACTIVITY,
    analysis: analysis(healthScore),
    diagnosticCoverage: coverage,
    updatedAt: NOW,
  };
}

function dashboardFor(coverage, healthScore) {
  const projects = coverage
    ? [projectSummary(coverage, healthScore)]
    : [];
  return {
    projects,
    totalProjects: projects.length,
    totalErrors: 0,
    totalWarnings: 0,
    ...(healthScore === undefined ? {} : { averageHealth: healthScore }),
    diagnosticsCoveredProjects: healthScore === undefined ? 0 : 1,
    priorityIssues: [],
    generatedAt: NOW,
  };
}

function runtimeStatus(activeConnections) {
  return {
    endpoint: "\\\\.\\pipe\\developaa-ui-smoke",
    serverVersion: "0.1.0",
    protocolVersion: "1.0",
    startedAt: NOW,
    dataDir: "C:\\Users\\Test\\AppData\\Local\\Developaa",
    connected: true,
    activeConnections,
  };
}

const INSTALLED_STATUS = connectorStatus(
  BUNDLED_AVAILABLE,
  [EDITOR_INSTALLED],
  [LIVE_CONNECTION]
);
const INSTALLED_IDLE_STATUS = connectorStatus(
  BUNDLED_AVAILABLE,
  [EDITOR_INSTALLED],
  []
);

const APP_INFO = {
  version: "0.1.0",
  channel: "preview",
  signingStatus: "unsigned",
  platform: "windows-x86_64",
  platformSupported: true,
  releasesUrl: "https://github.com/ACT91/Developaa/releases",
};
const MAC_APP_INFO = {
  ...APP_INFO,
  platform: "macos-arm64",
  platformSupported: false,
};
const UPDATE_RELEASE = {
  version: "0.2.0",
  tag: "v0.2.0",
  name: "Developaa v0.2.0",
  channel: "preview",
  publishedAt: "2026-12-27T10:00:00Z",
  notes: "Faster diagnostics refresh.\n\nFixed connector reconnect handling.",
  notesTruncated: false,
  releaseNotesUrl: "https://github.com/ACT91/Developaa/releases/tag/v0.2.0",
  checksumsUrl:
    "https://github.com/ACT91/Developaa/releases/download/v0.2.0/SHA256SUMS",
  assetName: "Developaa_0.2.0_x64-setup.exe",
  assetSizeBytes: 8_912_896,
  assetSha256: "a".repeat(64),
};
const UPDATE_AVAILABLE = {
  status: "available",
  currentVersion: "0.1.0",
  currentChannel: "preview",
  latestVersion: "0.2.0",
  latestChannel: "preview",
  latestTag: "v0.2.0",
  latestPublishedAt: "2026-12-27T10:00:00Z",
  signingStatus: "unsigned",
  checkedAt: "2026-12-27T12:00:00Z",
  message:
    "Release v0.2.0 is available for Windows x86_64. Download it and install it manually after the SHA-256 checksum is verified.",
  release: UPDATE_RELEASE,
};
const UPDATE_UP_TO_DATE = {
  status: "up_to_date",
  currentVersion: "0.1.0",
  currentChannel: "preview",
  latestVersion: "0.1.0",
  latestChannel: "preview",
  latestTag: "v0.1.0",
  latestPublishedAt: "2026-12-27T10:00:00Z",
  signingStatus: "unsigned",
  checkedAt: "2026-12-27T12:00:00Z",
  message: "You are running the latest published release (v0.1.0).",
  release: null,
};
const UPDATE_DOWNLOADED = {
  version: "0.2.0",
  tag: "v0.2.0",
  fileName: "Developaa_0.2.0_x64-setup.exe",
  path: "C:\\Users\\Test\\AppData\\Local\\Developaa\\updates\\v0.2.0\\Developaa_0.2.0_x64-setup.exe",
  sizeBytes: 8_912_896,
  sha256: "a".repeat(64),
  sha256Verified: true,
  signatureStatus: "unsigned",
  instructions: [
    'Close Developaa, then run "C:\\Users\\Test\\AppData\\Local\\Developaa\\updates\\v0.2.0\\Developaa_0.2.0_x64-setup.exe".',
    "Reopen Developaa after the installer finishes. Projects, settings, and history stay in your Developaa data folder.",
    "This preview installer is unsigned, so Windows may show an Unknown publisher or SmartScreen warning.",
  ],
};
const UPDATE_DOWNLOAD_ERROR =
  "The downloaded update did not match the SHA-256 checksum in SHA256SUMS. The download was discarded.";
const NO_UPDATE_STATE = { latest: null, ready: null };

const P3_ENVIRONMENT = {
  tools: [
    { name: "Node.js", version: "v22.0.0", available: true },
    { name: "npm", version: "10.0.0", available: true },
  ],
  requirements: [],
  scripts: [
    { name: "dev", command: "vite" },
    { name: "test", command: "vitest run" },
  ],
  tasks: [
    {
      id: "dev",
      label: "dev",
      command: "npm run dev",
      source: "package.json",
      runner: "npm",
      target: "dev",
    },
    {
      id: "test",
      label: "test",
      command: "npm run test",
      source: "package.json",
      runner: "npm",
      target: "test",
    },
    {
      id: "cargo:test",
      label: "cargo test",
      command: "cargo test",
      source: "Cargo.toml",
      runner: "cargo",
      target: "test",
    },
  ],
  manifests: ["package.json", "Cargo.toml"],
};
const EMPTY_ENVIRONMENT = {
  tools: [],
  requirements: [],
  scripts: [],
  tasks: [],
  manifests: [],
};
const P5_ENVIRONMENT = {
  tools: [
    { name: "Node.js", version: "v18.19.0", available: true },
    { name: "Rust", version: "1.70.0", available: true },
  ],
  requirements: [
    {
      tool: "Node.js",
      expected: ">=20",
      actual: null,
      source: "package.json engines.node",
      status: "missing",
      guidance:
        "Node.js was not found on PATH. Install a version that satisfies '>=20' using nvm, fnm, Volta, or your platform package manager, then re-check. Developaa does not install or change tools.",
      versionManager: "nvm, fnm, Volta, or your platform package manager",
      installHint:
        "Install Node.js satisfying '>=20' using nvm, fnm, Volta, or your platform package manager.",
    },
    {
      tool: "Rust",
      expected: ">=1.80",
      actual: "1.70.0",
      source: "Cargo.toml rust-version",
      status: "mismatch",
      guidance:
        "Installed Rust 1.70.0 does not satisfy '>=1.80'. Switch versions with rustup, then re-check. Developaa does not change installed tools.",
      versionManager: "rustup",
      installHint:
        "Switch Rust from 1.70.0 to a version satisfying '>=1.80' using rustup.",
    },
  ],
  scripts: [],
  tasks: [],
  manifests: ["package.json", "Cargo.toml"],
};
const P5_DEPENDENCY_INVENTORY = {
  dependencies: [
    {
      name: "react",
      requirement: "^18.2.0",
      kind: "runtime",
      manifest: "package.json",
    },
  ],
  locked: [
    {
      name: "react",
      version: "18.2.0",
      source: "package-lock.json",
      direct: true,
    },
  ],
  lockfiles: [
    {
      path: "package-lock.json",
      ecosystem: "npm",
      packages: 1,
      truncated: false,
    },
  ],
  manifests: ["package.json"],
  truncated: false,
  coverage: {
    rootOnly: true,
    checkedEcosystems: ["npm"],
    skippedEcosystems: ["Maven (pom.xml)"],
    skippedScopes: [
      "Nested manifests below the project root",
      "npm/yarn workspace packages",
    ],
  },
};
const SEEDED_SERVICE = {
  pid: 4100,
  workspaceId: "workspace-1",
  script: "cargo:test",
  startedAt: NOW,
  state: "running",
};
const SEEDED_PORT = {
  address: "127.0.0.1",
  port: 5173,
  pid: 4100,
  process: "cargo",
  workspaceId: "workspace-1",
  script: "cargo:test",
};

const P4_GIT_STATUS = {
  isRepository: true,
  branch: "feature/editor-loop",
  upstream: "origin/feature/editor-loop",
  ahead: 1,
  behind: 0,
  staged: 2,
  modified: 2,
  untracked: 1,
  deleted: 0,
  renamed: 0,
  changedFiles: [
    "assets/logo.png",
    "docs/notes.md",
    "src/App.tsx",
    "src/large.ts",
  ],
  changedFileDetails: [
    {
      path: "assets/logo.png",
      indexStatus: "A",
      worktreeStatus: ".",
      untracked: false,
      conflicted: false,
    },
    {
      path: "docs/notes.md",
      indexStatus: "?",
      worktreeStatus: "?",
      untracked: true,
      conflicted: false,
    },
    {
      path: "src/App.tsx",
      indexStatus: "M",
      worktreeStatus: "M",
      untracked: false,
      conflicted: false,
    },
    {
      path: "src/large.ts",
      indexStatus: ".",
      worktreeStatus: "M",
      untracked: false,
      conflicted: false,
    },
  ],
  recentCommits: [
    {
      hash: "abc1234567890",
      shortHash: "abc1234",
      author: "Ada Lovelace",
      authoredAt: "2026-12-27T11:00:00.000Z",
      summary: "Wire editor loop",
    },
  ],
  collectedAt: NOW,
};
const P4_DIAGNOSTICS = [
  {
    file: "src/App.tsx",
    severity: "error",
    code: "TS2322",
    source: "typescript",
    message: "Type 'string' is not assignable to type 'number'.",
    line: 12,
    column: 4,
  },
  {
    file: "src/large.ts",
    severity: "warning",
    code: "TS6133",
    source: "typescript",
    message: "Type 'number' is not assignable to type 'string'.",
    line: 8,
    column: 2,
  },
];
const P4_PRIORITY_ISSUES = P4_DIAGNOSTICS.map((diagnostic) => ({
  workspaceId: "workspace-1",
  projectName: "demo-project",
  diagnostic,
}));
const P4_ANALYSIS = {
  totalDiagnostics: P4_DIAGNOSTICS.length,
  errors: 1,
  warnings: 1,
  information: 0,
  hints: 0,
  affectedFiles: 2,
  healthScore: 82,
  topFiles: [
    { file: "src/App.tsx", count: 1 },
    { file: "src/large.ts", count: 1 },
  ],
  topRules: [
    { rule: "TS2322", count: 1 },
    { rule: "TS6133", count: 1 },
  ],
  generatedAt: NOW,
};
const P4_PROJECT_SUMMARY = {
  ...projectSummary(CONNECTED_COVERAGE, 82),
  analysis: P4_ANALYSIS,
  git: P4_GIT_STATUS,
};
const P4_PROJECT_SNAPSHOT = {
  ...projectSnapshot(CONNECTED_COVERAGE, 82),
  diagnostics: P4_DIAGNOSTICS,
  analysis: P4_ANALYSIS,
  git: P4_GIT_STATUS,
};
const P4_DASHBOARD = {
  projects: [P4_PROJECT_SUMMARY],
  totalProjects: 1,
  totalErrors: 1,
  totalWarnings: 1,
  averageHealth: 82,
  diagnosticsCoveredProjects: 1,
  priorityIssues: P4_PRIORITY_ISSUES,
  generatedAt: NOW,
};
const P4_DIFFS = {
  "src/App.tsx": {
    path: "src/App.tsx",
    sections: [
      {
        kind: "staged",
        diff: [
          "diff --git a/src/App.tsx b/src/App.tsx",
          "index 1111111..2222222 100644",
          "--- a/src/App.tsx",
          "+++ b/src/App.tsx",
          "@@ -10,7 +10,7 @@ export function App() {",
          " const keep = true;",
          '-const label = "dev";',
          '+const label = "preview";',
          " return <main>{label}</main>;",
          "",
        ].join("\n"),
        truncated: false,
      },
      {
        kind: "unstaged",
        diff: [
          "diff --git a/src/App.tsx b/src/App.tsx",
          "index 2222222..3333333 100644",
          "--- a/src/App.tsx",
          "+++ b/src/App.tsx",
          "@@ -12,7 +12,7 @@ export function App() {",
          ' const label = "preview";',
          "-const count = 1;",
          "+const count = 2;",
          " return <main>{label}{count}</main>;",
          "",
        ].join("\n"),
        truncated: false,
      },
    ],
    binary: false,
  },
  "src/large.ts": {
    path: "src/large.ts",
    sections: [
      {
        kind: "unstaged",
        diff:
          "diff --git a/src/large.ts b/src/large.ts\nindex 4444444..5555555 100644\n--- a/src/large.ts\n+++ b/src/large.ts\n@@ -1,3 +1,3 @@\n-const large = 1;\n+const large = 2;\n",
        truncated: true,
      },
    ],
    binary: false,
  },
  "docs/notes.md": {
    path: "docs/notes.md",
    sections: [
      {
        kind: "untracked",
        diff: [
          "diff --git a/docs/notes.md b/docs/notes.md",
          "new file mode 100644",
          "--- /dev/null",
          "+++ b/docs/notes.md",
          "@@ -0,0 +1,2 @@",
          "+# Notes",
          "+",
          "",
        ].join("\n"),
        truncated: false,
      },
    ],
    binary: false,
  },
  "assets/logo.png": {
    path: "assets/logo.png",
    sections: [
      {
        kind: "staged",
        diff: [
          "diff --git a/assets/logo.png b/assets/logo.png",
          "new file mode 100644",
          "index 0000000..1111111",
          "Binary files /dev/null and b/assets/logo.png differ",
          "",
        ].join("\n"),
        truncated: false,
      },
    ],
    binary: true,
  },
};
const P4_SOURCES = {
  "src/App.tsx": {
    path: "src/App.tsx",
    content: [
      "export function App() {",
      '  const label = "preview";',
      "  return <main>{label}</main>;",
      "}",
      "",
    ].join("\n"),
    size: 86,
  },
};
const P4_WORKSPACE_INDEX = {
  generatedAt: NOW,
  projects: [
    {
      id: "workspace-1",
      name: "demo-project",
      rootPath: ROOT_PATH,
      language: "TypeScript",
      framework: "Vite",
      ideName: "Visual Studio Code",
      ideVersion: "1.96.0",
      available: true,
      branch: "feature/editor-loop",
      healthScore: 82,
      diagnosticCoverage: CONNECTED_COVERAGE,
      errors: 1,
      warnings: 1,
      lastSeenAt: NOW,
    },
  ],
  diagnostics: P4_DIAGNOSTICS.map((diagnostic) => ({
    workspaceId: "workspace-1",
    projectName: "demo-project",
    ...diagnostic,
  })),
  declaredDependencies: [],
  resolvedDependencies: [],
  ports: [],
  totalProjects: 1,
  unavailableProjects: 0,
  snapshotFailures: 0,
  totalDiagnostics: P4_DIAGNOSTICS.length,
  totalDeclaredDependencies: 0,
  totalResolvedDependencies: 0,
  totalPorts: 0,
  dependencyProjectsSkipped: 0,
  dependencyFailures: 0,
  truncated: {
    projects: false,
    diagnostics: false,
    declaredDependencies: false,
    resolvedDependencies: false,
    dependencyInventories: false,
    ports: false,
  },
};

const SECURITY_BUILTIN_RULES = [
  {
    id: "private-key",
    title: "Private key material",
    category: "secret",
    severity: "critical",
    description: "Detects PEM private key blocks in text files.",
    remediation:
      "Remove the key from source control, rotate it, and load secrets from local storage.",
    source: "builtin",
    sourceName: "Built-in scanner",
  },
  {
    id: "aws-key-marker",
    title: "Cloud credential marker",
    category: "secret",
    severity: "high",
    description: "Detects lines that combine an AKIA marker with AWS wording.",
    remediation:
      "Remove the credential, rotate the access key, and use environment credentials.",
    source: "builtin",
    sourceName: "Built-in scanner",
  },
  {
    id: "credential-assignment",
    title: "Hard-coded credential assignment",
    category: "secret",
    severity: "high",
    description:
      "Detects assignments to common credential names with literal values of eight or more characters.",
    remediation:
      "Move credentials to environment variables or a secret manager and rotate exposed values.",
    source: "builtin",
    sourceName: "Built-in scanner",
  },
  {
    id: "weak-transport-config",
    title: "Disabled TLS verification",
    category: "transport",
    severity: "medium",
    description:
      "Detects disabled TLS verification settings such as verify=false and sslmode=disable.",
    remediation: "Enable TLS certificate verification for remote connections.",
    source: "builtin",
    sourceName: "Built-in scanner",
  },
];
const SECURITY_XSS_RULES = [
  {
    id: "xss-dangerous-html-sink",
    title: "Dangerous DOM HTML sink",
    category: "injection",
    severity: "high",
    description:
      "Detects assignments to innerHTML/outerHTML and calls to insertAdjacentHTML, document.write, and document.writeln.",
    remediation:
      "Prefer textContent or DOM APIs, or sanitize markup with a reviewed library before assigning it.",
    source: "dev.developaa.security-xss",
    sourceName: "XSS Patterns",
  },
  {
    id: "xss-react-dangerous-html",
    title: "React raw HTML prop",
    category: "injection",
    severity: "high",
    description:
      "Detects dangerouslySetInnerHTML usage in JavaScript and TypeScript files.",
    remediation:
      "Render text normally or sanitize HTML with a reviewed sanitizer before passing it to dangerouslySetInnerHTML.",
    source: "dev.developaa.security-xss",
    sourceName: "XSS Patterns",
  },
  {
    id: "xss-vue-raw-html",
    title: "Vue v-html directive",
    category: "injection",
    severity: "high",
    description:
      "Detects v-html directives in Vue templates and single-file components.",
    remediation:
      "Use mustache interpolation for text or sanitize the value before rendering it with v-html.",
    source: "dev.developaa.security-xss",
    sourceName: "XSS Patterns",
  },
  {
    id: "xss-angular-bypass-security",
    title: "Angular sanitizer bypass",
    category: "injection",
    severity: "high",
    description:
      "Detects DomSanitizer bypassSecurityTrust* calls that disable Angular HTML sanitization.",
    remediation:
      "Trust only values constructed by the application from constant templates; avoid bypassing sanitization for user input.",
    source: "dev.developaa.security-xss",
    sourceName: "XSS Patterns",
  },
  {
    id: "xss-jquery-html",
    title: "jQuery HTML sink",
    category: "injection",
    severity: "medium",
    description:
      "Detects jQuery .html() calls on the same line as a jQuery selector or reference.",
    remediation:
      "Prefer .text() for untrusted text, or sanitize HTML before inserting it with .html().",
    source: "dev.developaa.security-xss",
    sourceName: "XSS Patterns",
  },
];
const SECURITY_LIMITS = {
  maxFiles: 5000,
  maxFileBytes: 1048576,
  maxFindings: 500,
  maxDepth: 12,
};
const SECURITY_FINDINGS = [
  {
    rule: "xss-dangerous-html-sink",
    title: "Dangerous DOM HTML sink",
    category: "injection",
    severity: "high",
    file: "src/App.tsx",
    line: 12,
    column: 5,
    message:
      "Assigning non-constant markup to innerHTML can execute untrusted HTML.",
    evidence: "el.innerHTML = html;",
    remediation:
      "Prefer textContent or DOM APIs, or sanitize markup with a reviewed library before assigning it.",
    source: "dev.developaa.security-xss",
    fingerprint: "a".repeat(64),
  },
  {
    rule: "credential-assignment",
    title: "Hard-coded credential assignment",
    category: "secret",
    severity: "high",
    file: "config.ts",
    line: 1,
    column: 10,
    message: "Possible hard-coded credential assigned to password.",
    remediation:
      "Move credentials to environment variables or a secret manager and rotate exposed values.",
    source: "builtin",
    fingerprint: "b".repeat(64),
  },
];
const SECURITY_PARTIAL_REPORT = {
  workspaceId: "workspace-1",
  findings: SECURITY_FINDINGS,
  rules: [...SECURITY_BUILTIN_RULES, ...SECURITY_XSS_RULES],
  sources: [
    {
      id: "builtin",
      name: "Built-in scanner",
      kind: "builtin",
      status: "ran",
      findings: 1,
      truncated: false,
    },
    {
      id: "dev.developaa.security-xss",
      name: "XSS Patterns",
      version: "0.1.0",
      kind: "extension",
      status: "ran",
      findings: 1,
      truncated: false,
    },
    {
      id: "dev.example.security-api",
      name: "API Security",
      version: "0.1.0",
      kind: "extension",
      status: "failed",
      findings: 0,
      message: "Worker timed out after 20 seconds.",
      truncated: false,
    },
    {
      id: "dev.example.security-auth",
      name: "Auth Review",
      version: "0.1.0",
      kind: "extension",
      status: "disabled",
      findings: 0,
      truncated: false,
    },
    {
      id: "dev.example.security-admin",
      name: "Admin Checks",
      version: "0.1.0",
      kind: "extension",
      status: "not-granted",
      findings: 0,
      message:
        "Requires security.scan.context, security.files.list, security.file.read, security.findings.report.",
      truncated: false,
    },
    {
      id: "dev.example.security-legacy",
      name: "Legacy Scanner",
      version: "0.0.1",
      kind: "extension",
      status: "skipped",
      findings: 0,
      message: "Package validation failed: unsupported runtime.",
      truncated: false,
    },
  ],
  scannedFiles: 12,
  truncated: true,
  limits: SECURITY_LIMITS,
};
const SECURITY_OPTOUT_REPORT = {
  workspaceId: "workspace-1",
  findings: [],
  rules: [...SECURITY_BUILTIN_RULES, ...SECURITY_XSS_RULES],
  sources: [
    {
      id: "builtin",
      name: "Built-in scanner",
      kind: "builtin",
      status: "ran",
      findings: 0,
      truncated: false,
    },
    {
      id: "dev.developaa.security-xss",
      name: "XSS Patterns",
      version: "0.1.0",
      kind: "extension",
      status: "ran",
      findings: 0,
      truncated: false,
    },
    {
      id: "dev.example.security-auth",
      name: "Auth Review",
      version: "0.1.0",
      kind: "extension",
      status: "disabled",
      findings: 0,
      truncated: false,
    },
    {
      id: "dev.example.security-api",
      name: "API Security",
      version: "0.1.0",
      kind: "extension",
      status: "not-granted",
      findings: 0,
      message:
        "Requires security.scan.context, security.files.list, security.file.read, security.findings.report.",
      truncated: false,
    },
  ],
  scannedFiles: 7,
  truncated: false,
  limits: SECURITY_LIMITS,
};

function settingsScenario(extra = {}) {
  return {
    dashboard: dashboardFor(NOT_COLLECTED_COVERAGE, undefined),
    project: projectSnapshot(NOT_COLLECTED_COVERAGE, undefined),
    runtime: runtimeStatus(0),
    status: INSTALLED_IDLE_STATUS,
    appInfo: APP_INFO,
    updateState: NO_UPDATE_STATE,
    ...extra,
  };
}

const scenarios = {
  "onboarding-install": {
    dashboard: dashboardFor(null, undefined),
    project: projectSnapshot(NOT_COLLECTED_COVERAGE, undefined),
    runtime: runtimeStatus(0),
    status: connectorStatus(BUNDLED_AVAILABLE, [EDITOR_NOT_INSTALLED]),
    installResult: {
      editorId: "vscode",
      editorName: "Visual Studio Code",
      version: "0.1.0",
      message: INSTALL_MESSAGE,
      status: INSTALLED_IDLE_STATUS,
    },
  },
  installed: {
    dashboard: dashboardFor(CONNECTED_COVERAGE, 100),
    project: projectSnapshot(CONNECTED_COVERAGE, 100),
    runtime: runtimeStatus(1),
    status: INSTALLED_STATUS,
  },
  "install-failed": {
    dashboard: dashboardFor(NOT_COLLECTED_COVERAGE, undefined),
    project: projectSnapshot(NOT_COLLECTED_COVERAGE, undefined),
    runtime: runtimeStatus(0),
    status: connectorStatus(BUNDLED_AVAILABLE, [EDITOR_NOT_INSTALLED]),
    installError: INSTALL_ERROR,
  },
  "stale-reconnect": {
    dashboard: dashboardFor(STALE_COVERAGE, undefined),
    project: projectSnapshot(STALE_COVERAGE, undefined),
    runtime: runtimeStatus(0),
    status: INSTALLED_IDLE_STATUS,
  },
  "no-editor": {
    dashboard: dashboardFor(NOT_COLLECTED_COVERAGE, undefined),
    project: projectSnapshot(NOT_COLLECTED_COVERAGE, undefined),
    runtime: runtimeStatus(0),
    status: connectorStatus(BUNDLED_AVAILABLE, []),
  },
  "missing-bundle": {
    dashboard: dashboardFor(NOT_COLLECTED_COVERAGE, undefined),
    project: projectSnapshot(NOT_COLLECTED_COVERAGE, undefined),
    runtime: runtimeStatus(0),
    status: connectorStatus(BUNDLED_MISSING, [EDITOR_NOT_INSTALLED]),
  },
  "settings-up-to-date": settingsScenario({ updateCheck: UPDATE_UP_TO_DATE }),
  "settings-update-available": settingsScenario({
    updateCheck: UPDATE_AVAILABLE,
    updateDownload: UPDATE_DOWNLOADED,
    updateDownloadDelayMs: 400,
  }),
  "settings-download-failed": settingsScenario({
    updateCheck: UPDATE_AVAILABLE,
    updateDownloadError: UPDATE_DOWNLOAD_ERROR,
  }),
  "settings-check-failed": settingsScenario({
    updateCheckError:
      "The update check could not connect to the update host.",
  }),
  "settings-update-ready": settingsScenario({
    updateState: { latest: UPDATE_RELEASE, ready: UPDATE_DOWNLOADED },
  }),
  "settings-unsupported": settingsScenario({ appInfo: MAC_APP_INFO }),
  "services-run": {
    dashboard: dashboardFor(CONNECTED_COVERAGE, 100),
    project: projectSnapshot(CONNECTED_COVERAGE, 100),
    runtime: runtimeStatus(1),
    status: INSTALLED_STATUS,
    environment: P3_ENVIRONMENT,
    services: [SEEDED_SERVICE],
    ports: [SEEDED_PORT],
    nextPid: 4101,
    portOnStart: {
      dev: { address: "127.0.0.1", port: 5174, process: "node" },
    },
    serviceEventsOnStart: {
      dev: [
        {
          delay: 20,
          payload: {
            type: "output",
            stream: "stdout",
            line: "VITE ready on http://localhost:5174",
          },
        },
      ],
      test: [
        {
          delay: 20,
          payload: {
            type: "output",
            stream: "stderr",
            line: "FAIL src/app.test.ts",
          },
        },
        {
          delay: 60,
          payload: {
            type: "exited",
            startedAt: NOW,
            finishedAt: NOW,
            success: false,
            code: 2,
            signal: null,
          },
        },
      ],
    },
  },
  "p4-editor-loop": {
    dashboard: P4_DASHBOARD,
    project: P4_PROJECT_SNAPSHOT,
    runtime: runtimeStatus(1),
    status: INSTALLED_STATUS,
    diffs: P4_DIFFS,
    sources: P4_SOURCES,
    workspaceIndex: P4_WORKSPACE_INDEX,
    openErrorPaths: ["docs/notes.md", "src/large.ts"],
    openErrorMessage: "Could not launch code.cmd: spawn ENOENT",
    fileManagerPaths: ["assets/logo.png"],
  },
  "p5-guidance": settingsScenario({ environment: P5_ENVIRONMENT }),
  "p5-dependencies": settingsScenario({
    dependencyInventory: P5_DEPENDENCY_INVENTORY,
  }),
  "p5-settings-errors": settingsScenario({
    logSettingsError: "Could not read service log settings from the local core.",
    folderError: "Could not open the data folder in the file manager.",
  }),
  "security-partial": settingsScenario({
    securityReport: SECURITY_PARTIAL_REPORT,
  }),
  "security-optout": settingsScenario({
    securityReport: SECURITY_OPTOUT_REPORT,
  }),
};

function mockDocumentScript(allScenarios, defaultAppInfo) {
  return `(() => {
  const scenarios = ${JSON.stringify(allScenarios)};
  const defaultAppInfo = ${JSON.stringify(defaultAppInfo)};
  const scenarioName = new URLSearchParams(location.search).get("scenario") || "onboarding-install";
  const scenario = {
    appInfo: defaultAppInfo,
    updateState: { latest: null, ready: null },
    ...(scenarios[scenarioName] || scenarios["onboarding-install"]),
  };
  const clone = (value) => JSON.parse(JSON.stringify(value));
  if (scenario.logSettings) scenario.logSettings = clone(scenario.logSettings);
  let currentStatus = clone(scenario.status);
  let currentServices = clone(scenario.services || []);
  let currentPorts = clone(scenario.ports || []);
  let nextPid = scenario.nextPid || 5000;
  const callbacks = new Map();
  const eventHandlers = new Map();
  let nextCallback = 1;
  const log = [];
  const emitServiceEvent = (payload) => {
    if (payload.type === "exited") {
      currentServices = currentServices.filter((service) => service.pid !== payload.pid);
      currentPorts = currentPorts.filter((port) => port.pid !== payload.pid);
    }
    const handlers = eventHandlers.get("developaa://service");
    if (!handlers) return;
    for (const handlerId of Array.from(handlers)) {
      const entry = callbacks.get(handlerId);
      if (entry) {
        entry.callback({
          event: "developaa://service",
          id: 0,
          payload: clone(payload),
        });
      }
    }
  };
  const mock = { log, emitServiceEvent, copiedText: "" };
  window.__TAURI_MOCK__ = mock;
  try {
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: {
        async writeText(text) {
          mock.copiedText = String(text);
        },
      },
    });
  } catch {
    // The hidden-copy fallback still runs when clipboard override is blocked.
  }
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener() {},
  };
  window.__TAURI_INTERNALS__ = {
    metadata: {
      currentWindow: { label: "main" },
      currentWebview: { windowLabel: "main", label: "main" },
    },
    transformCallback(callback, once = false) {
      const id = nextCallback++;
      callbacks.set(id, { callback, once });
      return id;
    },
    unregisterCallback(id) {
      callbacks.delete(id);
    },
    runCallback(id, data) {
      const entry = callbacks.get(id);
      if (!entry) return;
      if (entry.once) callbacks.delete(id);
      entry.callback(data);
    },
    convertFileSrc(filePath, protocol = "asset") {
      return protocol + "://localhost/" + encodeURIComponent(filePath);
    },
    callbacks,
    async invoke(command, args = {}) {
      log.push({ cmd: command, args: clone(args ?? {}) });
      switch (command) {
        case "get_dashboard":
          return clone(scenario.dashboard);
        case "get_runtime_status":
          return clone(scenario.runtime);
        case "get_connector_status":
          return clone(currentStatus);
        case "get_project":
          return clone(scenario.project);
        case "read_project_source": {
          const source = scenario.sources && scenario.sources[args.path];
          if (!source) {
            throw new Error("Source preview is not available for this path in the mock.");
          }
          return clone(source);
        }
        case "read_project_diff": {
          const diff = scenario.diffs && scenario.diffs[args.path];
          if (!diff) {
            return {
              path: args.path,
              sections: [],
              binary: false,
              collectedAt: new Date().toISOString(),
            };
          }
          return clone({
            path: args.path,
            binary: false,
            collectedAt: new Date().toISOString(),
            ...diff,
          });
        }
        case "open_project_location": {
          if ((scenario.openErrorPaths || []).includes(args.path)) {
            throw new Error(scenario.openErrorMessage || "The editor could not be launched.");
          }
          if ((scenario.fileManagerPaths || []).includes(args.path)) {
            return {
              mode: "file-manager",
              message: "No supported VS Code-family editor CLI was detected. Opened the location of " + args.path + " in your system file manager.",
            };
          }
          const location = args.line == null ? args.path : args.path + ":" + args.line + ":" + (args.column ?? 1);
          return {
            mode: "editor",
            editorName: "Visual Studio Code",
            message: "Opened " + location + " in Visual Studio Code.",
          };
        }
        case "build_workspace_index":
          return clone(scenario.workspaceIndex || null);
        case "inspect_environment":
          return clone(scenario.environment || ${JSON.stringify(EMPTY_ENVIRONMENT)});
        case "inspect_dependencies":
          if (scenario.dependencyError) {
            throw new Error(scenario.dependencyError);
          }
          return clone(scenario.dependencyInventory || {
            dependencies: [],
            locked: [],
            lockfiles: [],
            manifests: [],
            truncated: false,
            coverage: {
              rootOnly: true,
              checkedEcosystems: [],
              skippedEcosystems: [],
              skippedScopes: [],
            },
          });
        case "list_managed_services":
          return clone(currentServices);
        case "list_listening_ports":
          return clone(currentPorts);
        case "start_project_script": {
          const available = (scenario.environment || ${JSON.stringify(EMPTY_ENVIRONMENT)}).tasks || [];
          if (!available.some((task) => task.id === args.script)) {
            throw new Error("That task is not defined by this project's manifests.");
          }
          if (currentServices.some((service) => service.workspaceId === args.workspaceId && service.script === args.script)) {
            throw new Error("That task already has a managed process.");
          }
          const pid = nextPid++;
          currentServices.push({
            pid,
            workspaceId: args.workspaceId,
            script: args.script,
            startedAt: new Date().toISOString(),
            state: "running",
          });
          const startedPort = scenario.portOnStart && scenario.portOnStart[args.script];
          if (startedPort) {
            currentPorts.push({
              ...startedPort,
              pid,
              workspaceId: args.workspaceId,
              script: args.script,
            });
          }
          const events = (scenario.serviceEventsOnStart && scenario.serviceEventsOnStart[args.script]) || [];
          for (const event of events) {
            setTimeout(() => {
              emitServiceEvent({
                pid,
                workspaceId: args.workspaceId,
                script: args.script,
                ...event.payload,
              });
            }, event.delay);
          }
          return pid;
        }
        case "restart_project_script": {
          const index = currentServices.findIndex((service) => service.pid === args.pid);
          if (index < 0) {
            throw new Error("That managed process is no longer running.");
          }
          const previous = currentServices[index];
          const pid = nextPid++;
          currentServices[index] = { ...previous, pid, startedAt: new Date().toISOString(), state: "running" };
          for (const port of currentPorts) {
            if (port.pid === args.pid) port.pid = pid;
          }
          return pid;
        }
        case "stop_project_script":
          currentServices = currentServices.filter((service) => service.pid !== args.pid);
          currentPorts = currentPorts.filter((port) => port.pid !== args.pid);
          return null;
        case "dismiss_orphaned_service":
          currentServices = currentServices.filter((service) => service.pid !== args.pid);
          return null;
        case "open_service_url":
          return null;
        case "get_service_log_settings":
          if (scenario.logSettingsError) {
            throw new Error(scenario.logSettingsError);
          }
          return clone(scenario.logSettings || {
            enabled: false,
            maxLinesPerWorkspace: 500,
            maxBytesPerWorkspace: 262144,
            maxLineBytes: 8192,
          });
        case "list_persisted_service_logs":
          return [];
        case "set_service_log_persistence": {
          if (scenario.setLogSettingsError) {
            throw new Error(scenario.setLogSettingsError);
          }
          const next = {
            ...(scenario.logSettings || {
              maxLinesPerWorkspace: 500,
              maxBytesPerWorkspace: 262144,
              maxLineBytes: 8192,
            }),
            enabled: Boolean(args.enabled),
          };
          scenario.logSettings = next;
          return clone(next);
        }
        case "open_data_directory":
        case "open_logs_directory":
          if (scenario.folderError) {
            throw new Error(scenario.folderError);
          }
          return null;
        case "list_installed_plugins":
        case "list_plugin_audit":
        case "list_publisher_trust":
          return [];
        case "scan_project_security": {
          if (scenario.securityError) {
            throw new Error(scenario.securityError);
          }
          const report =
            (scenario.securityReports && scenario.securityReports[args.workspaceId]) ||
            scenario.securityReport;
          if (!report) {
            throw new Error("No security report is configured for this scenario.");
          }
          return clone(report);
        }
        case "install_connector_extension": {
          if (scenario.installError) {
            throw new Error(scenario.installError);
          }
          currentStatus = clone(scenario.installResult.status);
          return clone(scenario.installResult);
        }
        case "reconnect_connector":
          return {
            editorId: "vscode",
            editorName: "Visual Studio Code",
            workspaceRoot: scenario.project.project.rootPath,
            message: ${JSON.stringify(RECONNECT_MESSAGE)},
          };
        case "open_connector_location":
          return null;
        case "get_app_info":
          return clone(scenario.appInfo);
        case "get_update_state":
          return clone(scenario.updateState);
        case "check_for_updates":
          if (scenario.updateCheckError) throw new Error(scenario.updateCheckError);
          return clone(scenario.updateCheck);
        case "download_update": {
          if (scenario.updateDownloadError) {
            throw new Error(scenario.updateDownloadError);
          }
          const handlers = eventHandlers.get("developaa://update-progress");
          if (handlers && scenario.updateDownload) {
            const totalBytes = scenario.updateDownload.sizeBytes;
            const progress = [
              { fileName: scenario.updateDownload.fileName, downloadedBytes: Math.floor(totalBytes * 0.4), totalBytes },
              { fileName: scenario.updateDownload.fileName, downloadedBytes: totalBytes, totalBytes },
            ];
            for (let index = 0; index < progress.length; index += 1) {
              for (const handlerId of handlers) {
                const entry = callbacks.get(handlerId);
                if (entry) {
                  entry.callback({ event: "developaa://update-progress", id: 0, payload: clone(progress[index]) });
                }
              }
              if (index === 0 && scenario.updateDownloadDelayMs) {
                await new Promise((resolve) => setTimeout(resolve, scenario.updateDownloadDelayMs));
              }
            }
          }
          if (!scenario.updateDownload) throw new Error("No update download configured");
          return clone(scenario.updateDownload);
        }
        case "reveal_downloaded_update":
        case "open_release_link":
          return null;
        case "plugin:event|listen": {
          if (typeof args.handler === "number" && typeof args.event === "string") {
            if (!eventHandlers.has(args.event)) eventHandlers.set(args.event, new Set());
            eventHandlers.get(args.event).add(args.handler);
          }
          return args.handler ?? 1;
        }
        case "plugin:event|unlisten":
          if (typeof args.event === "string" && eventHandlers.has(args.event)) {
            eventHandlers.delete(args.event);
          }
          return null;
        case "plugin:window|set_theme":
          return null;
        default:
          return null;
      }
    },
  };
})();`;
}

const MIME_TYPES = {
  ".css": "text/css; charset=utf-8",
  ".html": "text/html; charset=utf-8",
  ".ico": "image/x-icon",
  ".js": "text/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".map": "application/json; charset=utf-8",
  ".png": "image/png",
  ".svg": "image/svg+xml",
  ".ttf": "font/ttf",
  ".woff": "font/woff",
  ".woff2": "font/woff2",
};

const sleep = (milliseconds) =>
  new Promise((resolve) => setTimeout(resolve, milliseconds));

function normalizeText(value) {
  return String(value ?? "").replace(/\s+/g, " ").trim();
}

function assertIncludes(text, expected, label = "UI text") {
  const normalized = normalizeText(text);
  assert.ok(
    normalized.includes(normalizeText(expected)),
    `${label} should include ${JSON.stringify(expected)}\n--- actual ---\n${normalized}`
  );
}

function assertExcludes(text, expected, label = "UI text") {
  const normalized = normalizeText(text);
  assert.equal(
    normalized.includes(normalizeText(expected)),
    false,
    `${label} must not include ${JSON.stringify(expected)}\n--- actual ---\n${normalized}`
  );
}

async function startStaticServer() {
  const server = http.createServer(async (request, response) => {
    try {
      const url = new URL(request.url ?? "/", "http://127.0.0.1");
      const pathname =
        url.pathname === "/" ? "/index.html" : decodeURIComponent(url.pathname);
      const filePath = path.resolve(
        distDirectory,
        `.${pathname.startsWith("/") ? pathname : `/${pathname}`}`
      );
      if (
        filePath !== distDirectory &&
        !filePath.startsWith(`${distDirectory}${path.sep}`)
      ) {
        response.writeHead(403);
        response.end("forbidden");
        return;
      }
      const data = await readFile(filePath);
      response.writeHead(200, {
        "content-type":
          MIME_TYPES[path.extname(filePath).toLowerCase()] ??
          "application/octet-stream",
        "cache-control": "no-store",
      });
      response.end(data);
    } catch {
      response.writeHead(404);
      response.end("not found");
    }
  });
  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", resolve);
  });
  const address = server.address();
  assert.ok(address && typeof address === "object");
  return {
    server,
    origin: `http://127.0.0.1:${address.port}`,
  };
}

async function getFreePort() {
  const probe = net.createServer();
  await new Promise((resolve, reject) => {
    probe.once("error", reject);
    probe.listen(0, "127.0.0.1", resolve);
  });
  const address = probe.address();
  assert.ok(address && typeof address === "object");
  const port = address.port;
  await new Promise((resolve) => probe.close(resolve));
  return port;
}

function findBrowser() {
  const candidates = [
    process.env.DEVELOPAA_BROWSER_PATH,
    process.env.CHROME_PATH,
    process.env.EDGE_PATH,
  ];
  if (process.platform === "win32") {
    candidates.push(
      "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
      "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
      "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
      "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
      process.env.LOCALAPPDATA
        ? path.join(
            process.env.LOCALAPPDATA,
            "Google",
            "Chrome",
            "Application",
            "chrome.exe"
          )
        : undefined
    );
  } else if (process.platform === "darwin") {
    candidates.push(
      "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
      "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
      "/Applications/Chromium.app/Contents/MacOS/Chromium"
    );
  } else {
    candidates.push(
      "/usr/bin/google-chrome",
      "/usr/bin/google-chrome-stable",
      "/usr/bin/chromium",
      "/usr/bin/chromium-browser",
      "/usr/bin/microsoft-edge",
      "/snap/bin/chromium"
    );
  }
  return candidates.find(
    (candidate) =>
      typeof candidate === "string" &&
      candidate.length > 0 &&
      existsSync(candidate)
  );
}

function connectCdp(webSocketUrl) {
  return new Promise((resolve, reject) => {
    const socket = new WebSocket(webSocketUrl);
    const pending = new Map();
    const listeners = new Map();
    let nextId = 0;
    let opened = false;
    socket.addEventListener("open", () => {
      opened = true;
      resolve({
        send(method, params = {}) {
          const id = ++nextId;
          return new Promise((resolveCommand, rejectCommand) => {
            pending.set(id, {
              resolve: resolveCommand,
              reject: rejectCommand,
            });
            try {
              socket.send(JSON.stringify({ id, method, params }));
            } catch (error) {
              pending.delete(id);
              rejectCommand(error);
            }
          });
        },
        on(method, handler) {
          if (!listeners.has(method)) {
            listeners.set(method, new Set());
          }
          listeners.get(method).add(handler);
        },
        close() {
          try {
            socket.close();
          } catch {
            // Closing an already closed socket is harmless in cleanup.
          }
        },
      });
    });
    socket.addEventListener("error", () => {
      if (!opened) {
        reject(new Error("Could not connect to the browser CDP endpoint"));
      }
    });
    socket.addEventListener("close", () => {
      if (!opened) {
        reject(new Error("Browser CDP endpoint closed before connecting"));
      }
    });
    socket.addEventListener("message", (event) => {
      let message;
      try {
        message = JSON.parse(String(event.data));
      } catch {
        return;
      }
      if (message.id !== undefined) {
        const waiter = pending.get(message.id);
        if (!waiter) return;
        pending.delete(message.id);
        if (message.error) {
          waiter.reject(
            new Error(`${message.error.message} (${message.error.code})`)
          );
        } else {
          waiter.resolve(message.result ?? {});
        }
        return;
      }
      if (message.method) {
        for (const handler of listeners.get(message.method) ?? []) {
          handler(message.params ?? {});
        }
      }
    });
  });
}

async function openScenario({ cdp, origin, name }) {
  const url = `${origin}/?scenario=${encodeURIComponent(name)}`;
  await cdp.send("Page.navigate", { url });
  await waitFor(
    cdp,
    `location.search.includes(${JSON.stringify(`scenario=${name}`)}) && document.readyState === "complete" && Boolean(document.body)`,
    `document for scenario ${name}`
  );
  await sleep(120);
}

async function evaluate(cdp, expression) {
  const response = await cdp.send("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
  });
  if (response.exceptionDetails) {
    const description =
      response.exceptionDetails.exception?.description ??
      response.exceptionDetails.text ??
      "unknown page exception";
    throw new Error(`Page evaluation failed: ${description}`);
  }
  return response.result?.value;
}

async function waitFor(cdp, expression, description, timeoutMs = 20_000) {
  const deadline = Date.now() + timeoutMs;
  let lastError;
  while (Date.now() < deadline) {
    try {
      if (await evaluate(cdp, `Boolean(${expression})`)) {
        return;
      }
    } catch (error) {
      lastError = error;
    }
    await sleep(100);
  }
  throw new Error(
    `Timed out waiting for ${description}${lastError ? `: ${lastError.message}` : ""}`
  );
}

async function bodyText(cdp) {
  const text = await evaluate(
    cdp,
    `(document.body ? document.body.innerText : "").replace(/\\s+/g, " ").trim()`
  );
  return normalizeText(text);
}

async function waitForText(cdp, expected) {
  const normalized = normalizeText(expected);
  await waitFor(
    cdp,
    `(document.body ? document.body.innerText : "").replace(/\\s+/g, " ").trim().includes(${JSON.stringify(normalized)})`,
    `text ${JSON.stringify(expected)}`
  );
}

async function buttonCount(cdp, label) {
  return evaluate(
    cdp,
    `Array.from(document.querySelectorAll("button")).filter((button) => (button.innerText || "").replace(/\\s+/g, " ").trim() === ${JSON.stringify(label)}).length`
  );
}

async function waitForButton(cdp, label) {
  await waitFor(
    cdp,
    `Array.from(document.querySelectorAll("button")).some((button) => (button.innerText || "").replace(/\\s+/g, " ").trim() === ${JSON.stringify(label)})`,
    `button ${JSON.stringify(label)}`
  );
}

async function clickButton(cdp, label) {
  const outcome = await evaluate(
    cdp,
    `(() => {
      const target = ${JSON.stringify(label)};
      const button = Array.from(document.querySelectorAll("button")).find(
        (candidate) => (candidate.innerText || "").replace(/\\s+/g, " ").trim() === target
      );
      if (!button) return "missing";
      if (button.disabled) return "disabled";
      button.click();
      return "clicked";
    })()`
  );
  assert.equal(outcome, "clicked", `click button ${JSON.stringify(label)}`);
}

async function clickTab(cdp, label) {
  const outcome = await evaluate(
    cdp,
    `(() => {
      const target = ${JSON.stringify(label)};
      const normalize = (value) => String(value || "").replace(/\\s+/g, " ").trim();
      const tab = Array.from(document.querySelectorAll('[role="tab"]')).find(
        (candidate) => normalize(candidate.innerText).startsWith(target)
      );
      if (!tab) return "missing";
      if (tab.disabled) return "disabled";
      tab.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
      return "clicked";
    })()`
  );
  assert.equal(outcome, "clicked", `click tab ${JSON.stringify(label)}`);
}

async function clickProjectTab(cdp, label) {
  const outcome = await evaluate(
    cdp,
    `(() => {
      const target = ${JSON.stringify(label)};
      const normalize = (value) => String(value || "").replace(/\\s+/g, " ").trim();
      const list = document.querySelector('[role="tablist"][aria-label="Project views"]');
      if (!list) return "missing-list";
      const tab = Array.from(list.querySelectorAll('[role="tab"]')).find((candidate) =>
        normalize(candidate.innerText).startsWith(target)
      );
      if (!tab) return "missing";
      if (tab.disabled) return "disabled";
      tab.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
      return "clicked";
    })()`
  );
  assert.equal(outcome, "clicked", `click project tab ${JSON.stringify(label)}`);
}

async function clickButtonByTitle(cdp, title) {
  const outcome = await evaluate(
    cdp,
    `(() => {
      const target = ${JSON.stringify(title)};
      const button = Array.from(document.querySelectorAll("button")).find(
        (candidate) => candidate.getAttribute("title") === target
      );
      if (!button) return "missing";
      if (button.disabled) return "disabled";
      button.click();
      return "clicked";
    })()`
  );
  assert.equal(outcome, "clicked", `click button titled ${JSON.stringify(title)}`);
}

async function clickByAriaLabel(cdp, label) {
  await waitFor(
    cdp,
    `Boolean(document.querySelector('button[aria-label=' + ${JSON.stringify(JSON.stringify(label))} + ']'))`,
    `button labelled ${label}`
  );
  const outcome = await evaluate(
    cdp,
    `(() => {
      const button = document.querySelector('button[aria-label=' + ${JSON.stringify(JSON.stringify(label))} + ']');
      if (!button) return "missing";
      if (button.disabled) return "disabled";
      button.click();
      return "clicked";
    })()`
  );
  assert.equal(outcome, "clicked", `click button labelled ${JSON.stringify(label)}`);
}

async function clickButtonInRow(cdp, rowText, label) {
  const outcome = await evaluate(
    cdp,
    `(() => {
      const normalize = (value) => String(value || "").replace(/\\s+/g, " ").trim();
      const row = normalize(${JSON.stringify(rowText)});
      const label = normalize(${JSON.stringify(label)});
      const buttons = Array.from(document.querySelectorAll("button")).filter(
        (candidate) => normalize(candidate.innerText) === label
      );
      let best = null;
      for (const button of buttons) {
        let node = button.parentElement;
        while (node && node !== document.body) {
          const text = normalize(node.innerText);
          if (text.includes(row)) {
            if (!best || text.length < best.length) {
              best = { button, length: text.length };
            }
            break;
          }
          node = node.parentElement;
        }
      }
      if (!best) return "missing";
      if (best.button.disabled) return "disabled";
      best.button.click();
      return "clicked";
    })()`
  );
  assert.equal(
    outcome,
    "clicked",
    `click ${JSON.stringify(label)} in row containing ${JSON.stringify(rowText)}`
  );
}

async function clickActivity(cdp, selector, label) {
  await waitFor(
    cdp,
    `Boolean(document.querySelector(${JSON.stringify(selector)}))`,
    `${label} activity button`
  );
  const clicked = await evaluate(
    cdp,
    `(() => {
      const button = document.querySelector(${JSON.stringify(selector)});
      if (!button) return false;
      button.click();
      return true;
    })()`
  );
  assert.equal(clicked, true, `click ${label} navigation`);
}

async function clickExtensions(cdp) {
  await clickActivity(
    cdp,
    'button[aria-label="Extensions & Integrations"]',
    "Extensions"
  );
}

async function clickSettings(cdp) {
  await clickActivity(cdp, 'button[aria-label="Settings"]', "Settings");
}

async function clickSecurity(cdp) {
  await clickActivity(
    cdp,
    'button[aria-label="Security Inspection"]',
    "Security"
  );
}

async function mockLog(cdp) {
  return evaluate(
    cdp,
    "window.__TAURI_MOCK__ ? window.__TAURI_MOCK__.log : []"
  );
}

function callsFor(log, command) {
  return log.filter((entry) => entry.cmd === command);
}

assert.ok(
  existsSync(indexFile),
  `Built desktop frontend is missing at ${indexFile}. Run npm run build in apps/desktop first.`
);

const browserPath = findBrowser();
assert.ok(
  browserPath,
  "No Chromium-based browser found for UI smoke. Set DEVELOPAA_BROWSER_PATH or CHROME_PATH."
);

const { server, origin } = await startStaticServer();
const browserPort = await getFreePort();
const userDataDirectory = await mkdtemp(
  path.join(os.tmpdir(), "developaa-ui-smoke-browser-")
);
let browserStderr = "";
let browserExited = false;
const browser = spawn(
  browserPath,
  [
    "--headless=new",
    "--disable-gpu",
    "--disable-extensions",
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-sync",
    "--metrics-recording-only",
    "--mute-audio",
    "--no-first-run",
    "--no-default-browser-check",
    "--hide-scrollbars",
    "--window-size=1440,1000",
    "--remote-allow-origins=*",
    `--remote-debugging-port=${browserPort}`,
    `--user-data-dir=${userDataDirectory}`,
    "about:blank",
  ],
  { stdio: ["ignore", "ignore", "pipe"], windowsHide: true }
);
browser.stderr.on("data", (chunk) => {
  browserStderr = `${browserStderr}${chunk}`.slice(-4000);
});
browser.once("exit", () => {
  browserExited = true;
});

let cdp;
const runtimeExceptions = [];
try {
  let target;
  const targetDeadline = Date.now() + 20_000;
  while (Date.now() < targetDeadline) {
    if (browserExited) {
      throw new Error(
        `Browser exited before DevTools was ready: ${browserStderr}`
      );
    }
    try {
      const response = await fetch(
        `http://127.0.0.1:${browserPort}/json/list`
      );
      const targets = await response.json();
      target = targets.find((entry) => entry.type === "page");
      if (target?.webSocketDebuggerUrl) {
        break;
      }
    } catch {
      // DevTools endpoint is not listening yet.
    }
    await sleep(150);
  }
  assert.ok(
    target?.webSocketDebuggerUrl,
    `Browser DevTools target did not become ready: ${browserStderr}`
  );

  cdp = await connectCdp(target.webSocketDebuggerUrl);
  cdp.on("Runtime.exceptionThrown", (params) => {
    runtimeExceptions.push(
      params.exceptionDetails?.exception?.description ??
        params.exceptionDetails?.text ??
        "unknown runtime exception"
    );
  });
  await cdp.send("Page.enable");
  await cdp.send("Runtime.enable");
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width: 1440,
    height: 1000,
    deviceScaleFactor: 1,
    mobile: false,
  });

  // 1. Not installed in onboarding -> install -> installed in the same view.
  await cdp.send("Page.addScriptToEvaluateOnNewDocument", {
    source: mockDocumentScript(scenarios, APP_INFO),
  });
  await openScenario({ cdp, origin, name: "onboarding-install" });
  await waitForText(cdp, "Welcome to Developaa");
  await waitForText(cdp, "Connect your editor");
  await waitForButton(cdp, "Install v0.1.0");
  let text = await bodyText(cdp);
  assertIncludes(text, "Bundled VS Code extension v0.1.0");
  assertIncludes(text, "Visual Studio Code");
  assertIncludes(text, "Not installed");
  assertIncludes(
    text,
    "JetBrains and Neovim connectors are build-from-source only."
  );
  assertExcludes(text, "not bundled in this preview");
  assertExcludes(text, "still pending");
  assertExcludes(text, "code --install-extension");
  assertExcludes(text, "developaa-vscode-0.1.0.vsix");

  await clickButton(cdp, "Install v0.1.0");
  await waitForText(cdp, "Installed v0.1.0");
  await waitForText(cdp, INSTALL_MESSAGE);
  await waitForButton(cdp, "Reinstall v0.1.0");
  text = await bodyText(cdp);
  assertIncludes(text, "Installed v0.1.0");
  assertExcludes(text, "Not installed");
  let log = await mockLog(cdp);
  let installCalls = callsFor(log, "install_connector_extension");
  assert.ok(installCalls.length >= 1, "install command was invoked");
  assert.deepEqual(installCalls.at(-1).args, { editorId: "vscode" });

  // 2. Installed editor with a live connection and connected project.
  await openScenario({ cdp, origin, name: "installed" });
  await clickExtensions(cdp);
  await waitForText(cdp, "Editor connectors");
  await waitForText(
    cdp,
    "Connected now: Visual Studio Code (extension v0.1.0)"
  );
  await waitForButton(cdp, "Reinstall v0.1.0");
  text = await bodyText(cdp);
  assertIncludes(text, "Bundled VS Code extension v0.1.0");
  assertIncludes(text, BUNDLED_VSIX);
  assertIncludes(text, "Visual Studio Code");
  assertIncludes(text, "Installed v0.1.0");
  assertIncludes(text, "Connected now: Visual Studio Code (extension v0.1.0)");
  assertIncludes(text, "Installation state");
  assertIncludes(text, "1 of 1 editors");
  assertIncludes(text, "demo-project");
  assertIncludes(text, ROOT_PATH);
  assertIncludes(text, "Last publication");
  assertExcludes(text, "No supported VS Code-family editor CLI");
  assertExcludes(text, "No bundled VS Code extension package");

  await clickButton(cdp, "Open project");
  await waitForText(cdp, "Editor activity");
  await waitForText(cdp, "Last diagnostic publication");
  text = await bodyText(cdp);
  assertIncludes(text, "Connected editor");
  assertIncludes(text, "Visual Studio Code");
  assertIncludes(text, "Extension version");
  assertIncludes(text, "v0.1.0");
  assertIncludes(text, "Workspace");
  assertIncludes(text, ROOT_PATH);
  assertIncludes(text, "Connected · Visual Studio Code");
  assert.equal(await buttonCount(cdp, "Reconnect editor"), 0);

  // 3. Install failure is shown honestly and does not mark the editor installed.
  await openScenario({ cdp, origin, name: "install-failed" });
  await clickExtensions(cdp);
  await waitForText(cdp, "Bundled VS Code extension v0.1.0");
  await waitForButton(cdp, "Install v0.1.0");
  text = await bodyText(cdp);
  assertIncludes(text, "Not installed");
  assertExcludes(text, "Installed v0.1.0");
  await clickButton(cdp, "Install v0.1.0");
  await waitForText(cdp, INSTALL_ERROR);
  await waitForText(cdp, "Not installed");
  await waitForButton(cdp, "Install v0.1.0");
  text = await bodyText(cdp);
  assertIncludes(text, "could not install the Developaa extension (exit 7)");
  assertExcludes(text, "Installed v0.1.0");
  assertExcludes(text, "Installed Developaa");
  assert.equal(await buttonCount(cdp, "Reinstall v0.1.0"), 0);
  log = await mockLog(cdp);
  installCalls = callsFor(log, "install_connector_extension");
  assert.ok(installCalls.length >= 1);
  assert.deepEqual(installCalls.at(-1).args, { editorId: "vscode" });

  // 4. Stale coverage after editor disconnect exposes reconnect actions.
  await openScenario({ cdp, origin, name: "stale-reconnect" });
  await clickExtensions(cdp);
  await waitForText(cdp, "Stale");
  await waitForButton(cdp, "Reconnect editor");
  await waitForText(cdp, "Bundled VS Code extension v0.1.0");
  text = await bodyText(cdp);
  assertIncludes(text, "1 of 1 detected editor has the extension installed");
  assertIncludes(text, "demo-project");
  assertIncludes(text, "Last publication");
  assertExcludes(text, "Connected now:");

  await clickButton(cdp, "Reconnect editor");
  await waitForText(cdp, RECONNECT_MESSAGE);
  log = await mockLog(cdp);
  let reconnectCalls = callsFor(log, "reconnect_connector");
  assert.ok(reconnectCalls.length >= 1);
  assert.deepEqual(reconnectCalls.at(-1).args, {
    workspaceId: "workspace-1",
    editorId: null,
    preferredEditorName: "Visual Studio Code",
  });

  await clickButton(cdp, "Open project");
  await waitForText(cdp, "Editor activity");
  await waitForText(
    cdp,
    "Stored diagnostics are stale. Reconnect an editor and reopen this workspace to publish current diagnostics."
  );
  await waitForButton(cdp, "Reconnect editor");
  text = await bodyText(cdp);
  assertIncludes(text, "Stale · Visual Studio Code");
  assertIncludes(text, "Extension version");
  assertIncludes(text, "v0.1.0");
  assertIncludes(text, ROOT_PATH);
  assertIncludes(text, "Last diagnostic publication");
  await clickButton(cdp, "Reconnect editor");
  await waitForText(cdp, RECONNECT_MESSAGE);
  log = await mockLog(cdp);
  reconnectCalls = callsFor(log, "reconnect_connector");
  assert.ok(reconnectCalls.length >= 2);
  assert.deepEqual(reconnectCalls.at(-1).args, {
    workspaceId: "workspace-1",
    editorId: null,
    preferredEditorName: "Visual Studio Code",
  });

  // 5. No editor CLI: accurate manual instructions and reveal/open actions.
  await openScenario({ cdp, origin, name: "no-editor" });
  await clickExtensions(cdp);
  await waitForText(
    cdp,
    "No supported VS Code-family editor CLI was detected"
  );
  await waitForText(cdp, "Manual install:");
  await waitForText(cdp, BUNDLED_VSIX);
  await waitForButton(cdp, "Show bundled package");
  text = await bodyText(cdp);
  assertIncludes(text, "Bundled VS Code extension v0.1.0");
  assertIncludes(text, "Install from VSIX");
  assertIncludes(text, "Open package folder");
  assert.equal(await buttonCount(cdp, "Install v0.1.0"), 0);

  await clickButton(cdp, "Show bundled package");
  await waitForText(
    cdp,
    "Opened the bundled extension package in your file manager."
  );
  log = await mockLog(cdp);
  let openCalls = callsFor(log, "open_connector_location");
  assert.ok(openCalls.length >= 1);
  assert.deepEqual(openCalls.at(-1).args, { kind: "package" });

  await clickButton(cdp, "Open package folder");
  await waitForText(
    cdp,
    "Opened the bundled extension folder in your file manager."
  );
  log = await mockLog(cdp);
  openCalls = callsFor(log, "open_connector_location");
  assert.ok(openCalls.length >= 2);
  assert.deepEqual(openCalls.at(-1).args, { kind: "folder" });

  // 6. Missing bundle: honest missing state, no reveal buttons, disabled install.
  await openScenario({ cdp, origin, name: "missing-bundle" });
  await clickExtensions(cdp);
  await waitForText(cdp, "No bundled VS Code extension package");
  await waitForText(cdp, "Missing");
  text = await bodyText(cdp);
  assertIncludes(text, "node scripts/package-vscode-extension.mjs");
  assertExcludes(text, "Bundled VS Code extension v0.1.0");
  assert.equal(await buttonCount(cdp, "Show bundled package"), 0);
  assert.equal(await buttonCount(cdp, "Open package folder"), 0);
  const installDisabled = await evaluate(
    cdp,
    `(() => {
      const button = Array.from(document.querySelectorAll("button")).find(
        (candidate) => (candidate.innerText || "").replace(/\\s+/g, " ").trim() === "Install extension"
      );
      return button ? button.disabled : null;
    })()`
  );
  assert.equal(installDisabled, true);

  // 7. Settings: real app version, release labels, and manual update check.
  await openScenario({ cdp, origin, name: "settings-up-to-date" });
  await clickSettings(cdp);
  await waitForText(cdp, "APP UPDATES");
  text = await bodyText(cdp);
  assertIncludes(text, "Version 0.1.0");
  assertIncludes(text, "Preview - unsigned");
  assertIncludes(text, "Windows x86_64");
  assertIncludes(text, "Manual check only.");
  assertIncludes(text, "No update check has been run in this session.");
  assertExcludes(text, "macOS");
  assertIncludes(text, "EDITOR CONNECTORS");
  assertIncludes(text, "PREFERENCES");
  assertIncludes(text, "DATA AND LOGS");
  assertIncludes(text, "Bundled VS Code extension v0.1.0");
  assertIncludes(text, "Persist service logs");
  assertIncludes(text, "Bounded to 500 lines or 256 KB per workspace.");
  assertIncludes(text, "C:\\Users\\Test\\AppData\\Local\\Developaa");
  assertIncludes(text, "C:\\Users\\Test\\AppData\\Local\\Developaa\\logs");
  await clickByAriaLabel(cdp, "Copy Data folder");
  await waitFor(
    cdp,
    `window.__TAURI_MOCK__.copiedText === "C:\\\\Users\\\\Test\\\\AppData\\\\Local\\\\Developaa"`,
    "data folder copied"
  );
  await clickByAriaLabel(cdp, "Copy Logs folder");
  await waitFor(
    cdp,
    `window.__TAURI_MOCK__.copiedText === "C:\\\\Users\\\\Test\\\\AppData\\\\Local\\\\Developaa\\\\logs"`,
    "logs folder copied"
  );
  await clickButton(cdp, "Open data folder");
  await waitForText(cdp, "Opened the data folder in your file manager.");
  await clickButton(cdp, "Open logs folder");
  await waitForText(cdp, "Opened the logs folder in your file manager.");
  log = await mockLog(cdp);
  assert.ok(
    callsFor(log, "open_data_directory").length >= 1,
    "open_data_directory invoked"
  );
  assert.ok(
    callsFor(log, "open_logs_directory").length >= 1,
    "open_logs_directory invoked"
  );
  const toggleOutcome = await evaluate(
    cdp,
    `(() => {
      const control = document.getElementById("preference-persist-service-logs");
      if (!control) return "missing";
      if (control.disabled) return "disabled";
      control.click();
      return "clicked";
    })()`
  );
  assert.equal(toggleOutcome, "clicked");
  await waitFor(
    cdp,
    `document.getElementById("preference-persist-service-logs")?.getAttribute("aria-checked") === "true"`,
    "persist service logs enabled"
  );
  log = await mockLog(cdp);
  assert.deepEqual(
    callsFor(log, "set_service_log_persistence").at(-1)?.args,
    { enabled: true }
  );
  await clickButton(cdp, "Check for updates");
  await waitForText(
    cdp,
    "You are running the latest published release (v0.1.0)."
  );
  text = await bodyText(cdp);
  assertIncludes(text, "Preview - unsigned");
  assertExcludes(text, "Ready to install");
  log = await mockLog(cdp);
  let updateChecks = callsFor(log, "check_for_updates");
  assert.ok(updateChecks.length >= 1, "check_for_updates invoked");
  assert.deepEqual(updateChecks.at(-1).args, {});

  // 8. Available update: release details, notes/checksum links, download, ready state, reveal.
  await openScenario({ cdp, origin, name: "settings-update-available" });
  await clickSettings(cdp);
  await waitForText(cdp, "APP UPDATES");
  await clickButton(cdp, "Check for updates");
  await waitForText(cdp, "Version 0.2.0 is available");
  text = await bodyText(cdp);
  assertIncludes(text, "Preview - unsigned");
  assertIncludes(text, "Faster diagnostics refresh.");
  assertIncludes(text, "Fixed connector reconnect handling.");
  assertIncludes(text, "Download size: 8.5 MB");
  assertIncludes(text, "Developaa_0.2.0_x64-setup.exe");
  assertIncludes(text, "a".repeat(64));
  assertIncludes(text, "Release notes");
  assertIncludes(text, "SHA256SUMS");
  await clickButton(cdp, "Release notes");
  await clickButton(cdp, "SHA256SUMS");
  log = await mockLog(cdp);
  let linkCalls = callsFor(log, "open_release_link");
  assert.ok(linkCalls.length >= 2, "release note and checksum links opened");
  assert.deepEqual(linkCalls.at(-2).args, {
    url: UPDATE_RELEASE.releaseNotesUrl,
  });
  assert.deepEqual(linkCalls.at(-1).args, {
    url: UPDATE_RELEASE.checksumsUrl,
  });

  await clickButton(cdp, "Download update 0.2.0");
  await waitForText(
    cdp,
    "Downloading Developaa_0.2.0_x64-setup.exe: 3.4 MB of 8.5 MB (40%)"
  );
  await waitForText(cdp, "Ready to install v0.2.0 manually");
  await waitForText(cdp, "SHA-256 verified · unsigned preview");
  text = await bodyText(cdp);
  assertIncludes(text, UPDATE_DOWNLOADED.path);
  assertIncludes(text, "Nothing was installed or executed automatically.");
  assertIncludes(text, "Close Developaa, then run");
  assertIncludes(text, "Unknown publisher or SmartScreen warning");
  assertExcludes(text, "Version 0.2.0 is available");
  log = await mockLog(cdp);
  let downloadCalls = callsFor(log, "download_update");
  assert.ok(downloadCalls.length >= 1, "download_update invoked");
  assert.deepEqual(downloadCalls.at(-1).args, {});

  await clickButton(cdp, "Show downloaded file");
  await waitForText(
    cdp,
    "Opened the downloaded update in your file manager."
  );
  log = await mockLog(cdp);
  let revealCalls = callsFor(log, "reveal_downloaded_update");
  assert.ok(revealCalls.length >= 1, "reveal_downloaded_update invoked");
  assert.deepEqual(revealCalls.at(-1).args, {});

  // 9. Checksum/verification failure never becomes a ready-to-install state.
  await openScenario({ cdp, origin, name: "settings-download-failed" });
  await clickSettings(cdp);
  await waitForText(cdp, "APP UPDATES");
  await clickButton(cdp, "Check for updates");
  await waitForText(cdp, "Version 0.2.0 is available");
  await clickButton(cdp, "Download update 0.2.0");
  await waitForText(cdp, UPDATE_DOWNLOAD_ERROR);
  text = await bodyText(cdp);
  assertIncludes(text, UPDATE_DOWNLOAD_ERROR);
  assertExcludes(text, "Ready to install");
  assertExcludes(text, "Show downloaded file");

  // 9b. Failed update checks report honestly and leave the UI usable.
  await openScenario({ cdp, origin, name: "settings-check-failed" });
  await clickSettings(cdp);
  await waitForText(cdp, "APP UPDATES");
  await clickButton(cdp, "Check for updates");
  await waitForText(
    cdp,
    "The update check could not connect to the update host."
  );
  text = await bodyText(cdp);
  assertIncludes(text, "The update check could not connect to the update host.");
  assertExcludes(text, "is available");
  assertExcludes(text, "Ready to install");
  await waitForButton(cdp, "Check for updates");

  // 10. Verified download state is restored when returning to Settings.
  await openScenario({ cdp, origin, name: "settings-update-ready" });
  await clickSettings(cdp);
  await waitForText(cdp, "Ready to install v0.2.0 manually");
  text = await bodyText(cdp);
  assertIncludes(text, UPDATE_DOWNLOADED.path);
  assertIncludes(text, "Show downloaded file");
  log = await mockLog(cdp);
  assert.ok(
    callsFor(log, "get_update_state").length >= 1,
    "get_update_state invoked on Settings mount"
  );

  // 11. Unsupported platforms are not claimed as supported for in-app updates.
  await openScenario({ cdp, origin, name: "settings-unsupported" });
  await clickSettings(cdp);
  await waitForText(cdp, "APP UPDATES");
  text = await bodyText(cdp);
  assertIncludes(text, "Version 0.1.0");
  assertIncludes(text, "Preview - unsigned");
  assertIncludes(text, "macOS Apple Silicon");
  assertIncludes(
    text,
    "In-app update checks and downloads are only supported on Windows x86_64 and Linux x86_64 preview builds."
  );
  const checkDisabled = await evaluate(
    cdp,
    `(() => {
      const button = Array.from(document.querySelectorAll("button")).find(
        (candidate) => (candidate.innerText || "").replace(/\\s+/g, " ").trim() === "Check for updates"
      );
      return button ? button.disabled : null;
    })()`
  );
  assert.equal(checkDisabled, true);
  await clickButton(cdp, "Releases page");
  log = await mockLog(cdp);
  linkCalls = callsFor(log, "open_release_link");
  assert.ok(linkCalls.length >= 1, "open_release_link invoked for releases page");
  assert.deepEqual(linkCalls.at(-1).args, { url: APP_INFO.releasesUrl });

  // 12. P3: managed task catalog, attributed port, retained logs, failures,
  // stop/restart, status bar indicators, and global Services view.
  await openScenario({ cdp, origin, name: "services-run" });
  await clickExtensions(cdp);
  await waitForButton(cdp, "Open project");
  await clickButton(cdp, "Open project");
  await waitForText(cdp, "Editor activity");
  await clickTab(cdp, "Services");
  await waitForText(cdp, "Project tasks");
  await waitForText(cdp, "npm run dev");
  text = await bodyText(cdp);
  assertIncludes(text, "cargo test");
  assertIncludes(text, "Cargo.toml");
  assertIncludes(text, "3 runnable");
  assertIncludes(text, "PID 4100");
  await waitForButton(cdp, ":5173");
  await clickButton(cdp, ":5173");
  log = await mockLog(cdp);
  let serviceUrlCalls = callsFor(log, "open_service_url");
  assert.ok(serviceUrlCalls.length >= 1, "open_service_url invoked from project task port");
  assert.deepEqual(serviceUrlCalls.at(-1).args, {
    address: "127.0.0.1",
    port: 5173,
  });

  await clickButtonByTitle(cdp, "Start dev");
  await waitForText(cdp, "VITE ready on http://localhost:5174");
  await waitForText(cdp, "PID 4101");
  await waitForText(cdp, ":5174");
  log = await mockLog(cdp);
  let startCalls = callsFor(log, "start_project_script");
  assert.ok(startCalls.length >= 1, "start_project_script invoked");
  assert.deepEqual(startCalls.at(-1).args, {
    workspaceId: "workspace-1",
    script: "dev",
  });
  await waitFor(
    cdp,
    `(document.querySelector(".status-services-label")?.innerText || "").includes("2 running")`,
    "status bar 2 running"
  );

  // Logs survive switching tabs and show a clear action.
  await clickTab(cdp, "Overview");
  await waitForText(cdp, "Editor activity");
  await clickTab(cdp, "Services");
  await waitForText(cdp, "Project tasks");
  text = await bodyText(cdp);
  assertIncludes(text, "VITE ready on http://localhost:5174");

  // Non-zero exit is visible in the failure alert, exit list, and status bar.
  await clickButtonByTitle(cdp, "Start test");
  await waitForText(cdp, "FAIL src/app.test.ts");
  await waitForText(cdp, "Output remains in the session log below.");
  await waitForText(cdp, "exit code 2");
  await waitFor(
    cdp,
    `(() => {
      const label = document.querySelector(".status-services-label")?.innerText || "";
      return label.includes("1 failed") && label.includes("2 running");
    })()`,
    "status bar failure and running indicators"
  );

  await clickButtonInRow(cdp, "PID 4101", "Stop");
  log = await mockLog(cdp);
  const stopCalls = callsFor(log, "stop_project_script");
  assert.ok(stopCalls.length >= 1, "stop_project_script invoked");
  assert.deepEqual(stopCalls.at(-1).args, { pid: 4101 });
  await waitFor(
    cdp,
    `(() => {
      const label = document.querySelector(".status-services-label")?.innerText || "";
      return label.includes("1 failed") && label.includes("1 running");
    })()`,
    "status bar after stopping dev task"
  );

  await clickButtonInRow(cdp, "PID 4100", "Restart");
  log = await mockLog(cdp);
  const restartCalls = callsFor(log, "restart_project_script");
  assert.ok(restartCalls.length >= 1, "restart_project_script invoked");
  assert.deepEqual(restartCalls.at(-1).args, { pid: 4100 });
  await waitForText(cdp, "PID 4103");

  await clickButton(cdp, "Dismiss");
  await waitFor(
    cdp,
    `!(document.querySelector(".status-services-label")?.innerText || "").includes("failed")`,
    "status bar failure dismissed"
  );
  await clickButton(cdp, "Clear");
  await waitForText(cdp, "Process output appears here when a task starts.");
  text = await bodyText(cdp);
  assertExcludes(text, "VITE ready on http://localhost:5174");
  assertExcludes(text, "FAIL src/app.test.ts");

  // Global Services view aggregates task catalog, managed process, ports.
  await clickActivity(
    cdp,
    'button[aria-label="Services & Logs"]',
    "Services"
  );
  await waitForText(cdp, "Services and process output");
  await waitForText(cdp, "npm run dev");
  await waitForText(cdp, "cargo test");
  text = await bodyText(cdp);
  assertIncludes(text, "PID 4103");
  assertIncludes(text, "Open :5173");
  await clickButton(cdp, "Open :5173");
  log = await mockLog(cdp);
  serviceUrlCalls = callsFor(log, "open_service_url");
  assert.ok(serviceUrlCalls.length >= 2, "open_service_url invoked from global services");
  assert.deepEqual(serviceUrlCalls.at(-1).args, {
    address: "127.0.0.1",
    port: 5173,
  });

  await clickActivity(cdp, 'button[aria-label="Environment"]', "Environment");
  await waitForText(cdp, "Development environment");
  await waitForText(cdp, "npm run dev");
  text = await bodyText(cdp);
  assertIncludes(text, "cargo test");
  assertIncludes(text, "Cargo.toml");
  assertIncludes(text, "Runnable tasks");

  // 13. P4: staged/unstaged/untracked/binary/truncated diffs, open-in-editor
  // success, file-manager fallback, clipboard fallback, Git read-only copy,
  // and metadata-search scope.
  await openScenario({ cdp, origin, name: "p4-editor-loop" });
  await waitForText(cdp, "Type 'string' is not assignable to type 'number'.");
  await waitForText(cdp, "Type 'number' is not assignable to type 'string'.");
  text = await bodyText(cdp);
  assertExcludes(text, "Cross-Project Search");
  assertExcludes(text, "Cross-project");
  await waitFor(
    cdp,
    `Boolean(document.querySelector('button[aria-label="Metadata Search"]'))`,
    "metadata search activity label"
  );

  await clickByAriaLabel(cdp, "Open src/App.tsx:12:4 in editor");
  await waitForText(cdp, "Opened src/App.tsx:12:4 in Visual Studio Code.");
  log = await mockLog(cdp);
  let openEditorCalls = callsFor(log, "open_project_location");
  assert.deepEqual(openEditorCalls.at(-1).args, {
    workspaceId: "workspace-1",
    path: "src/App.tsx",
    line: 12,
    column: 4,
    preferredEditorName: null,
  });

  await clickActivity(cdp, 'button[aria-label="Metadata Search"]', "Metadata Search");
  await waitForText(cdp, "Workspace metadata search");
  await waitForText(
    cdp,
    "Source files are not indexed; this is not full-text source search."
  );
  await waitForText(cdp, "Type 'string' is not assignable to type 'number'.");
  text = await bodyText(cdp);
  assertIncludes(text, "Local-only snapshot.");
  assertIncludes(text, "demo-project");
  assertExcludes(text, "Cross-Project");
  assertExcludes(text, "cross-project");

  await clickActivity(cdp, 'button[aria-label="Git Activity"]', "Git Activity");
  await waitForText(cdp, "Inspection only.");
  text = await bodyText(cdp);
  assertIncludes(
    text,
    "Open a repository to inspect changed files and their diffs. Staging, committing, switching branches, and pushing stay in your IDE or terminal."
  );
  assertIncludes(text, "feature/editor-loop");

  await clickExtensions(cdp);
  await waitForButton(cdp, "Open project");
  await clickButton(cdp, "Open project");
  await waitForText(cdp, "Editor activity");

  await waitFor(
    cdp,
    `Boolean(document.querySelector('button[title="Open diff for src/App.tsx"]'))`,
    "overview changed row"
  );
  await clickButtonByTitle(cdp, "Open diff for src/App.tsx");
  await waitForText(cdp, "Staged changes (index)");
  await waitForText(cdp, "Unstaged changes (working tree)");
  const diffLines = await evaluate(
    cdp,
    `Array.from(document.querySelectorAll('.diff-line-text')).map((node) => node.innerText)`
  );
  assert.ok(
    diffLines.includes('const label = "preview";'),
    "staged added line rendered in diff"
  );
  assert.ok(
    diffLines.includes("const count = 2;"),
    "unstaged added line rendered in diff"
  );
  text = await bodyText(cdp);
  assertIncludes(text, "staged modified");
  assertIncludes(text, "unstaged modified");
  assertIncludes(text, "Diffs are read-only and collected locally on demand.");
  log = await mockLog(cdp);
  let diffCalls = callsFor(log, "read_project_diff");
  assert.deepEqual(diffCalls.at(-1).args, {
    workspaceId: "workspace-1",
    path: "src/App.tsx",
  });

  await clickButton(cdp, "Source");
  await waitFor(
    cdp,
    `Boolean(document.querySelector('.monaco-editor'))`,
    "read-only source preview"
  );
  log = await mockLog(cdp);
  let sourceCalls = callsFor(log, "read_project_source");
  assert.deepEqual(sourceCalls.at(-1).args, {
    workspaceId: "workspace-1",
    path: "src/App.tsx",
  });
  await clickButton(cdp, "Back");
  await waitFor(
    cdp,
    `!document.querySelector('.source-preview')`,
    "preview closed from Back"
  );

  await clickButtonByTitle(cdp, "Open diff for src/App.tsx");
  await waitForText(cdp, "Staged changes (index)");
  await clickButton(cdp, "Open in editor");
  await waitForText(cdp, "Opened src/App.tsx in Visual Studio Code.");
  log = await mockLog(cdp);
  openEditorCalls = callsFor(log, "open_project_location");
  assert.deepEqual(openEditorCalls.at(-1).args, {
    workspaceId: "workspace-1",
    path: "src/App.tsx",
    line: null,
    column: null,
    preferredEditorName: null,
  });
  await clickButton(cdp, "Back");
  await waitFor(
    cdp,
    `!document.querySelector('.source-preview')`,
    "preview closed after editor action"
  );

  await clickButtonByTitle(cdp, "Open diff for assets/logo.png");
  await waitForText(cdp, "Binary diff");
  await waitForText(cdp, "Binary files /dev/null and b/assets/logo.png differ");
  await waitForText(cdp, "Staged changes (index)");
  await clickButton(cdp, "Back");
  await waitFor(
    cdp,
    `!document.querySelector('.source-preview')`,
    "binary preview closed"
  );

  await clickButtonByTitle(cdp, "Open diff for src/large.ts");
  await waitForText(cdp, "Truncated at 256 KB");
  await waitForText(cdp, "Unstaged changes (working tree)");
  await clickButton(cdp, "Back");
  await waitFor(
    cdp,
    `!document.querySelector('.source-preview')`,
    "truncated preview closed"
  );
  diffCalls = callsFor(await mockLog(cdp), "read_project_diff");
  assert.deepEqual(
    diffCalls.slice(-3).map((call) => call.args.path),
    ["src/App.tsx", "assets/logo.png", "src/large.ts"]
  );

  await clickTab(cdp, "Git state");
  await waitForText(cdp, "Changed paths");
  text = await bodyText(cdp);
  assertIncludes(
    text,
    "Inspection only: Developaa shows diffs and never stages, commits, switches branches, or pushes."
  );
  assertIncludes(text, "staged added");
  assertIncludes(text, "staged modified");
  assertIncludes(text, "unstaged modified");
  assertIncludes(text, "untracked");

  await clickByAriaLabel(cdp, "Open assets/logo.png in editor");
  await waitForText(
    cdp,
    "No supported VS Code-family editor CLI was detected. Opened the location of assets/logo.png in your system file manager."
  );
  log = await mockLog(cdp);
  openEditorCalls = callsFor(log, "open_project_location");
  assert.deepEqual(openEditorCalls.at(-1).args, {
    workspaceId: "workspace-1",
    path: "assets/logo.png",
    line: null,
    column: null,
    preferredEditorName: null,
  });

  await clickByAriaLabel(cdp, "Open docs/notes.md in editor");
  await waitForText(cdp, "Could not open in editor");
  await waitForText(
    cdp,
    "Copied C:\\work\\demo-project\\docs\\notes.md to the clipboard."
  );
  let copiedText = await evaluate(cdp, "window.__TAURI_MOCK__.copiedText");
  assert.equal(copiedText, "C:\\work\\demo-project\\docs\\notes.md");

  await clickTab(cdp, "Diagnostics");
  await waitForText(cdp, "Type 'number' is not assignable to type 'string'.");
  await clickByAriaLabel(cdp, "Open src/large.ts:8:2 in editor");
  await waitForText(
    cdp,
    "Copied C:\\work\\demo-project\\src\\large.ts:8:2 to the clipboard."
  );
  copiedText = await evaluate(cdp, "window.__TAURI_MOCK__.copiedText");
  assert.equal(copiedText, "C:\\work\\demo-project\\src\\large.ts:8:2");
  log = await mockLog(cdp);
  openEditorCalls = callsFor(log, "open_project_location");
  assert.deepEqual(openEditorCalls.at(-1).args, {
    workspaceId: "workspace-1",
    path: "src/large.ts",
    line: 8,
    column: 2,
    preferredEditorName: null,
  });

  // 14. Unified security scan: partial coverage, source statuses, rules,
  // evidence/remediation, and disabled/not-granted opt-outs.
  await openScenario({ cdp, origin, name: "security-partial" });
  await clickSecurity(cdp);
  await waitForText(cdp, "Security inspection");
  await waitForText(cdp, "Not scanned in this session");
  text = await bodyText(cdp);
  assertIncludes(text, "Scan all workspaces");
  await clickButton(cdp, "Scan");
  await waitForText(cdp, "Dangerous DOM HTML sink");
  await waitForText(cdp, "Hard-coded credential assignment");
  text = await bodyText(cdp);
  assertIncludes(text, "2 findings \u00b7 12 files \u00b7 truncated");
  assertIncludes(text, "1 partial");
  assertIncludes(text, "Assigning non-constant markup to innerHTML can execute untrusted HTML.");
  assertIncludes(text, "src/App.tsx:12:5");
  assertIncludes(text, "xss-dangerous-html-sink");
  assertIncludes(text, "el.innerHTML = html;");
  assertIncludes(
    text,
    "Prefer textContent or DOM APIs, or sanitize markup with a reviewed library before assigning it."
  );
  assertIncludes(text, "2/6 ran");
  assertIncludes(text, "failed");
  assertIncludes(text, "Worker timed out after 20 seconds.");
  assertIncludes(text, "disabled");
  assertIncludes(text, "not granted");
  assertIncludes(
    text,
    "Requires security.scan.context, security.files.list, security.file.read, security.findings.report."
  );
  assertIncludes(text, "skipped");
  assertIncludes(text, "Package validation failed: unsupported runtime.");
  assertIncludes(text, "Rules applied");
  assertIncludes(text, "9 rules");
  assertIncludes(text, "Built-in scanner");
  assertIncludes(text, "XSS Patterns");
  log = await mockLog(cdp);
  let securityCalls = callsFor(log, "scan_project_security");
  assert.ok(securityCalls.length >= 1, "scan_project_security invoked");
  assert.deepEqual(securityCalls.at(-1).args, { workspaceId: "workspace-1" });

  await clickButton(cdp, "Open project");
  await waitForText(cdp, "Editor activity");
  await clickProjectTab(cdp, "Security");
  await waitForText(cdp, "Local security scan");
  await waitForText(cdp, "Not scanned in this session.");
  await clickButton(cdp, "Scan project");
  await waitForText(
    cdp,
    "Assigning non-constant markup to innerHTML can execute untrusted HTML."
  );
  text = await bodyText(cdp);
  assertIncludes(text, "results truncated");
  assertIncludes(text, "failed API Security (0)");
  assertIncludes(text, "disabled Auth Review (0)");
  assertIncludes(text, "not-granted Admin Checks (0)");
  assertIncludes(text, "skipped Legacy Scanner (0)");
  assertIncludes(text, "el.innerHTML = html;");
  assertIncludes(
    text,
    "Prefer textContent or DOM APIs, or sanitize markup with a reviewed library before assigning it."
  );
  log = await mockLog(cdp);
  securityCalls = callsFor(log, "scan_project_security");
  assert.equal(securityCalls.length, 2, "project security scan invoked");

  await openScenario({ cdp, origin, name: "security-optout" });
  await clickSecurity(cdp);
  await waitForText(cdp, "Not scanned in this session");
  await clickButton(cdp, "Scan");
  await waitForText(cdp, "No findings");
  text = await bodyText(cdp);
  assertIncludes(text, "0 findings \u00b7 7 files");
  assertIncludes(text, "The scanned files matched no active rules.");
  assertIncludes(text, "2/4 ran");
  assertIncludes(text, "disabled");
  assertIncludes(text, "not granted");
  assertIncludes(
    text,
    "Requires security.scan.context, security.files.list, security.file.read, security.findings.report."
  );
  assertIncludes(text, "9 rules");
  assertIncludes(text, "clean");
  assertExcludes(text, "partial");
  assertExcludes(text, "failed");
  assertExcludes(text, "skipped");

  // P5: actionable environment guidance and copyable install hints.
  await openScenario({ cdp, origin, name: "p5-guidance" });
  await clickActivity(cdp, 'button[aria-label="Environment"]', "Environment");
  await waitForText(cdp, "Runtime requirements");
  await waitForText(cdp, "Install Node.js satisfying");
  text = await bodyText(cdp);
  assertIncludes(text, "not found on PATH");
  assertIncludes(text, "expected >=20");
  assertIncludes(text, "expected >=1.80");
  assertIncludes(text, "found 1.70.0");
  assertIncludes(
    text,
    "Checked only executables on PATH. Shell version-manager overrides are not activated by this probe."
  );
  assertIncludes(
    text,
    "Install Node.js satisfying '>=20' using nvm, fnm, Volta, or your platform package manager."
  );
  assertIncludes(
    text,
    "Switch Rust from 1.70.0 to a version satisfying '>=1.80' using rustup."
  );
  assertIncludes(text, "Version managers: rustup");
  assertIncludes(
    text,
    "Developaa does not install, upgrade, or switch tools."
  );
  await clickByAriaLabel(cdp, "Copy install guidance for Rust");
  await waitFor(
    cdp,
    `window.__TAURI_MOCK__.copiedText === "Switch Rust from 1.70.0 to a version satisfying '>=1.80' using rustup."`,
    "install guidance copied"
  );
  const environmentA11y = await evaluate(
    cdp,
    `(() => ({
      headings: Array.from(document.querySelectorAll("h1")).map((element) => (element.textContent || "").trim()),
      hiddenIcons: Array.from(document.querySelectorAll("svg.lucide")).every((icon) => icon.getAttribute("aria-hidden") === "true"),
      liveRegions: document.querySelectorAll("[aria-live]").length,
    }))()`
  );
  assert.ok(
    environmentA11y.headings.some((heading) =>
      heading.includes("Development environment")
    ),
    "environment page has a page heading"
  );
  assert.equal(environmentA11y.hiddenIcons, true, "decorative icons are hidden");
  assert.ok(environmentA11y.liveRegions > 0, "environment has live status regions");

  // P5: dependency inventory reports its root-only coverage limits.
  await openScenario({ cdp, origin, name: "p5-dependencies" });
  await clickExtensions(cdp);
  await waitForButton(cdp, "Open project");
  await clickButton(cdp, "Open project");
  await waitForText(cdp, "Editor activity");
  await clickTab(cdp, "Dependencies");
  await waitForText(cdp, "Inventory coverage");
  text = await bodyText(cdp);
  assertIncludes(text, "Project root only");
  assertIncludes(text, "CHECKED AT ROOT");
  assertIncludes(text, "npm");
  assertIncludes(text, "SKIPPED ECOSYSTEMS");
  assertIncludes(text, "Maven (pom.xml)");
  assertIncludes(text, "SKIPPED SCOPES");
  assertIncludes(text, "npm/yarn workspace packages");
  assertIncludes(
    text,
    "Only manifest and lockfile files directly in the project root are read; monorepo packages are not scanned."
  );
  assertIncludes(
    text,
    "Install and upgrade actions are not supported: Developaa reports declarations and lockfiles and never changes dependency files."
  );
  assertIncludes(text, "react");
  log = await mockLog(cdp);
  assert.ok(
    callsFor(log, "inspect_dependencies").length >= 1,
    "inspect_dependencies invoked"
  );

  // P5: Settings surfaces actionable errors for log preferences and folders.
  await openScenario({ cdp, origin, name: "p5-settings-errors" });
  await clickSettings(cdp);
  await waitForText(
    cdp,
    "Could not read service log settings from the local core."
  );
  const switchDisabled = await evaluate(
    cdp,
    `(() => {
      const control = document.getElementById("preference-persist-service-logs");
      return control ? control.disabled : null;
    })()`
  );
  assert.equal(switchDisabled, true);
  await clickButton(cdp, "Open data folder");
  await waitForText(
    cdp,
    "Could not open the data folder in the file manager."
  );

  // P5: keyboard shortcuts are ignored while typing and guarded by dialogs.
  await openScenario({ cdp, origin, name: "p5-guidance" });
  await clickActivity(cdp, 'button[aria-label="Metadata Search"]', "Search");
  await waitFor(
    cdp,
    `Boolean(document.querySelector('input[aria-label="Filter metadata index"]'))`,
    "search filter input"
  );
  const shortcutPreventedWhileTyping = await evaluate(
    cdp,
    `(() => {
      const input = document.querySelector('input[aria-label="Filter metadata index"]');
      input.focus();
      const event = new KeyboardEvent("keydown", {
        key: "p",
        code: "KeyP",
        ctrlKey: true,
        bubbles: true,
        cancelable: true,
      });
      input.dispatchEvent(event);
      return event.defaultPrevented;
    })()`
  );
  assert.equal(
    shortcutPreventedWhileTyping,
    false,
    "palette shortcut is ignored while typing"
  );
  await sleep(120);
  const paletteOpenedWhileTyping = await evaluate(
    cdp,
    `Boolean(document.querySelector('input[aria-label="Command palette input"]'))`
  );
  assert.equal(paletteOpenedWhileTyping, false, "palette stays closed in inputs");
  const shortcutHandled = await evaluate(
    cdp,
    `(() => {
      if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
      const event = new KeyboardEvent("keydown", {
        key: "p",
        code: "KeyP",
        ctrlKey: true,
        bubbles: true,
        cancelable: true,
      });
      window.dispatchEvent(event);
      return event.defaultPrevented;
    })()`
  );
  assert.equal(shortcutHandled, true, "global palette shortcut is handled");
  await waitFor(
    cdp,
    `Boolean(document.querySelector('input[aria-label="Command palette input"]'))`,
    "command palette open"
  );
  await cdp.send("Input.dispatchKeyEvent", {
    type: "keyDown",
    key: "Escape",
    code: "Escape",
    windowsVirtualKeyCode: 27,
    nativeVirtualKeyCode: 27,
  });
  await cdp.send("Input.dispatchKeyEvent", {
    type: "keyUp",
    key: "Escape",
    code: "Escape",
    windowsVirtualKeyCode: 27,
    nativeVirtualKeyCode: 27,
  });
  await waitFor(
    cdp,
    `!document.querySelector('input[aria-label="Command palette input"]')`,
    "command palette closed by Escape"
  );

  assert.deepEqual(
    runtimeExceptions,
    [],
    `Uncaught runtime exceptions during UI smoke:\n${runtimeExceptions.join("\n")}`
  );
  console.log(
    "\u2713 Connector, P3 services, P4 editor loop, security scan, and update UI smoke passed (onboarding install, installed/live, install failed, stale reconnect, no editor CLI, missing bundle, settings version/updates, checksum failure, restored ready state, unsupported platform, task catalog/start/stop/restart/ports/logs/failures/status bar/global services, diffs/open-in-editor/fallbacks/Git read-only/metadata search scope, security partial/opt-out coverage and project security tab)"
  );
} finally {
  if (cdp) {
    try {
      await cdp.send("Browser.close");
    } catch {
      // Fall back to terminating the browser process below.
    }
    cdp.close();
  }
  if (!browserExited) {
    browser.kill();
    await Promise.race([
      new Promise((resolve) => browser.once("exit", resolve)),
      sleep(3_000),
    ]);
  }
  await new Promise((resolve) => server.close(resolve));
  await rm(userDataDirectory, {
    recursive: true,
    force: true,
    maxRetries: 5,
    retryDelay: 200,
  }).catch(() => undefined);
}
