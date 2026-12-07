import type {
  AnalysisSummary,
  DashboardSnapshot,
  Diagnostic,
  EditorActivity,
  GitStatus,
  ProjectInfo,
  PriorityIssue,
  ProjectSnapshot,
  ProjectSummary,
  RuntimeStatus,
} from "./types";

const now = () => new Date().toISOString();
const ago = (minutes: number) =>
  new Date(Date.now() - minutes * 60_000).toISOString();

function analyze(diagnostics: Diagnostic[]): AnalysisSummary {
  const counts = { error: 0, warning: 0, information: 0, hint: 0 };
  const files = new Map<string, number>();
  const rules = new Map<string, number>();

  for (const diagnostic of diagnostics) {
    counts[diagnostic.severity] += 1;
    files.set(diagnostic.file, (files.get(diagnostic.file) ?? 0) + 1);
    const rule = diagnostic.code ?? diagnostic.source;
    if (rule) {
      rules.set(rule, (rules.get(rule) ?? 0) + 1);
    }
  }

  const penalty =
    counts.error * 6 +
    counts.warning * 1.5 +
    counts.information * 0.25 +
    counts.hint * 0.05;

  return {
    totalDiagnostics: diagnostics.length,
    errors: counts.error,
    warnings: counts.warning,
    information: counts.information,
    hints: counts.hint,
    affectedFiles: files.size,
    healthScore: Math.max(0, Math.round(100 - penalty)),
    topFiles: Array.from(files.entries())
      .sort((left, right) => right[1] - left[1])
      .slice(0, 5)
      .map(([file, count]) => ({ file, count })),
    topRules: Array.from(rules.entries())
      .sort((left, right) => right[1] - left[1])
      .slice(0, 5)
      .map(([rule, count]) => ({ rule, count })),
    generatedAt: now(),
  };
}

function diag(
  file: string,
  severity: Diagnostic["severity"],
  message: string,
  line: number,
  code?: string,
  column = 1
): Diagnostic {
  return {
    file,
    severity,
    message,
    line,
    column,
    code,
    source: code?.startsWith("TS")
      ? "typescript"
      : code?.startsWith("eslint") || code?.startsWith("react")
        ? "eslint"
        : "language-server",
  };
}

const atlasDiagnostics: Diagnostic[] = [
  diag(
    "src/features/billing/InvoiceTable.tsx",
    "error",
    "Type 'string' is not assignable to type 'number'.",
    84,
    "TS2322",
    7
  ),
  diag(
    "src/app/(dashboard)/layout.tsx",
    "error",
    "Cannot find module '@/lib/session' or its corresponding type declarations.",
    3,
    "TS2307",
    21
  ),
  diag(
    "src/lib/api-client.ts",
    "error",
    "Property 'retry' does not exist on type 'RequestInit'.",
    41,
    "TS2339",
    18
  ),
  diag(
    "src/components/Sidebar.tsx",
    "warning",
    "'Sparkles' is defined but never used.",
    2,
    "eslint/no-unused-vars",
    10
  ),
  diag(
    "src/features/billing/useInvoices.ts",
    "warning",
    "React Hook useEffect has a missing dependency: 'loadInvoices'.",
    37,
    "react-hooks/exhaustive-deps",
    5
  ),
  diag(
    "src/features/billing/InvoiceTable.tsx",
    "information",
    "Prefer `Number.parseFloat` over `parseFloat`.",
    112,
    "eslint/prefer-number-properties",
    9
  ),
  diag(
    "src/lib/currency.ts",
    "hint",
    "This function could be marked as `const`.",
    9,
    "eslint/prefer-const",
    1
  ),
];

const pulseDiagnostics: Diagnostic[] = [
  diag(
    "app/services/billing.py",
    "error",
    "Undefined name 'charge_id'.",
    128,
    "pyflakes/F821",
    16
  ),
  diag(
    "app/services/billing.py",
    "warning",
    "'os' imported but unused.",
    2,
    "pyflakes/F401",
    8
  ),
  diag(
    "app/api/routes/subscriptions.py",
    "warning",
    "Line too long (94 > 88 characters).",
    47,
    "pycodestyle/E501",
    89
  ),
  diag(
    "app/models/invoice.py",
    "warning",
    "Missing type annotation for 'metadata'.",
    31,
    "mypy/no-untyped-def",
    5
  ),
  diag(
    "app/services/billing.py",
    "warning",
    "Consider using a context manager for the database session.",
    63,
    "ruff/SIM117",
    9
  ),
  diag(
    "tests/test_billing.py",
    "information",
    "Test function name should describe expected behaviour.",
    19,
    "pytest/style",
    1
  ),
];

const coreDiagnostics: Diagnostic[] = [
  diag(
    "crates/developaa-ipc/src/server.rs",
    "warning",
    "unused variable: `activity`",
    48,
    "rustc/unused_variables",
    9
  ),
  diag(
    "crates/developaa-storage/src/storage.rs",
    "hint",
    "consider importing `Path` directly",
    12,
    "clippy/needless_imports",
    5
  ),
  diag(
    "apps/desktop/src/lib/api.ts",
    "information",
    "Prefer `unknown` over `any` for untyped IPC payloads.",
    22,
    "typescript/no-explicit-any",
    14
  ),
];

const mobileDiagnostics: Diagnostic[] = [
  diag(
    "src/screens/CheckoutScreen.tsx",
    "warning",
    "Inline style value should be extracted to a stylesheet.",
    56,
    "react-native/no-inline-styles",
    19
  ),
  diag(
    "src/navigation/index.tsx",
    "warning",
    "'TabParamList' is defined but never used.",
    14,
    "typescript/no-unused-vars",
    7
  ),
  diag(
    "src/components/PriceTag.tsx",
    "information",
    "Use a memoized selector to avoid unnecessary re-renders.",
    33,
    "react-native/perf",
    3
  ),
  diag(
    "src/lib/analytics.ts",
    "hint",
    "Prefer optional chaining for nullable session.",
    88,
    "eslint/prefer-optional-chain",
    11
  ),
];

const atlasGit: GitStatus = {
  isRepository: true,
  branch: "feature/billing-overhaul",
  upstream: "origin/feature/billing-overhaul",
  ahead: 3,
  behind: 1,
  staged: 2,
  modified: 5,
  untracked: 2,
  deleted: 0,
  renamed: 1,
  changedFiles: [
    "src/features/billing/InvoiceTable.tsx",
    "src/lib/api-client.ts",
    "src/app/(dashboard)/layout.tsx",
    "src/features/billing/useInvoices.ts",
    "src/components/Sidebar.tsx",
    "src/lib/currency.ts",
    "src/features/billing/types.ts",
    "notes/billing-rollout.md",
  ],
  collectedAt: ago(1),
};

const pulseGit: GitStatus = {
  isRepository: true,
  branch: "main",
  upstream: "origin/main",
  ahead: 0,
  behind: 2,
  staged: 0,
  modified: 3,
  untracked: 1,
  deleted: 1,
  renamed: 0,
  changedFiles: [
    "app/services/billing.py",
    "app/api/routes/subscriptions.py",
    "app/models/invoice.py",
    "tests/test_billing.py",
  ],
  collectedAt: ago(2),
};

const coreGit: GitStatus = {
  isRepository: true,
  branch: "main",
  upstream: "origin/main",
  ahead: 1,
  behind: 0,
  staged: 1,
  modified: 2,
  untracked: 0,
  deleted: 0,
  renamed: 0,
  changedFiles: [
    "crates/developaa-ipc/src/server.rs",
    "crates/developaa-storage/src/storage.rs",
  ],
  collectedAt: ago(4),
};

const mobileGit: GitStatus = {
  isRepository: true,
  branch: "release/2.4",
  upstream: "origin/release/2.4",
  ahead: 0,
  behind: 0,
  staged: 0,
  modified: 1,
  untracked: 1,
  deleted: 0,
  renamed: 0,
  changedFiles: ["src/screens/CheckoutScreen.tsx", "src/navigation/index.tsx"],
  collectedAt: ago(8),
};

const atlasActivity: EditorActivity = {
  activeFile: "src/features/billing/InvoiceTable.tsx",
  languageId: "typescriptreact",
  updatedAt: ago(1),
};

const pulseActivity: EditorActivity = {
  activeFile: "app/services/billing.py",
  languageId: "python",
  updatedAt: ago(6),
};

const coreActivity: EditorActivity = {
  activeFile: "crates/developaa-ipc/src/server.rs",
  languageId: "rust",
  updatedAt: ago(4),
};

const mobileActivity: EditorActivity = {
  activeFile: "src/screens/CheckoutScreen.tsx",
  languageId: "typescriptreact",
  updatedAt: ago(19),
};

function project(
  id: string,
  name: string,
  rootPath: string,
  language: string,
  framework: string,
  ide: string,
  registeredAt: string,
  lastSeenAt: string,
  diagnostics: Diagnostic[],
  git: GitStatus,
  activity: EditorActivity,
  packageManager?: string
): { info: ProjectInfo; diagnostics: Diagnostic[]; git: GitStatus; activity: EditorActivity } {
  return {
    info: {
      id,
      name,
      rootPath,
      language,
      framework,
      packageManager,
      ide: { name: ide, version: ide === "VS Code" ? "1.96.2" : "2024.3" },
      registeredAt,
      lastSeenAt,
    },
    diagnostics,
    git,
    activity,
  };
}

const atlas = project(
  "ws-demo-atlas",
  "atlas-web",
  "D:/work/atlas-web",
  "TypeScript",
  "Next.js",
  "VS Code",
  ago(240),
  ago(1),
  atlasDiagnostics,
  atlasGit,
  atlasActivity,
  "pnpm"
);
const pulse = project(
  "ws-demo-pulse",
  "pulse-api",
  "D:/work/pulse-api",
  "Python",
  "FastAPI",
  "VS Code",
  ago(180),
  ago(6),
  pulseDiagnostics,
  pulseGit,
  pulseActivity,
  "Poetry"
);
const core = project(
  "ws-demo-core",
  "developaa",
  "D:/Projects/Tools/Developaa",
  "Rust",
  "Tauri",
  "VS Code",
  ago(90),
  ago(4),
  coreDiagnostics,
  coreGit,
  coreActivity,
  "Cargo"
);
const mobile = project(
  "ws-demo-mobile",
  "orbit-mobile",
  "D:/work/orbit-mobile",
  "TypeScript",
  "React Native",
  "WebStorm",
  ago(320),
  ago(19),
  mobileDiagnostics,
  mobileGit,
  mobileActivity,
  "yarn"
);

const projects = [atlas, pulse, core, mobile];

const summaries: ProjectSummary[] = projects.map((item) => ({
  id: item.info.id,
  name: item.info.name,
  rootPath: item.info.rootPath,
  language: item.info.language,
  framework: item.info.framework,
  ide: item.info.ide,
  analysis: analyze(item.diagnostics),
  git: item.git,
  activity: item.activity,
  lastSeenAt: item.info.lastSeenAt,
  updatedAt: item.info.lastSeenAt,
}));

const order = new Map(projects.map((item, index) => [item.info.id, index]));
summaries.sort(
  (left, right) => (order.get(left.id) ?? 0) - (order.get(right.id) ?? 0)
);

const priorityIssues: PriorityIssue[] = projects
  .flatMap((item) =>
    item.diagnostics
      .filter(
        (diagnostic) =>
          diagnostic.severity === "error" ||
          diagnostic.severity === "warning"
      )
      .map((diagnostic) => ({
        workspaceId: item.info.id,
        projectName: item.info.name,
        diagnostic,
      }))
  )
  .sort((left, right) => {
    const rank = { error: 0, warning: 1, information: 2, hint: 3 };
    return (
      rank[left.diagnostic.severity] - rank[right.diagnostic.severity] ||
      left.projectName.localeCompare(right.projectName) ||
      left.diagnostic.file.localeCompare(right.diagnostic.file) ||
      left.diagnostic.line - right.diagnostic.line
    );
  })
  .slice(0, 25);

const dashboard: DashboardSnapshot = {
  projects: summaries,
  totalProjects: summaries.length,
  totalErrors: summaries.reduce((sum, item) => sum + item.analysis.errors, 0),
  totalWarnings: summaries.reduce((sum, item) => sum + item.analysis.warnings, 0),
  averageHealth: Math.round(
    summaries.reduce((sum, item) => sum + item.analysis.healthScore, 0) /
      Math.max(1, summaries.length)
  ),
  priorityIssues,
  generatedAt: now(),
};

export const demoRuntime: RuntimeStatus = {
  endpoint: "\\\\.\\pipe\\developaa (demo)",
  serverVersion: "0.1.0",
  protocolVersion: "1.0",
  startedAt: ago(42),
  dataDir: "C:/Users/you/AppData/Local/Developaa",
  connected: true,
  simulated: true,
  activeConnections: 1,
};

export async function demoDashboard(): Promise<DashboardSnapshot> {
  return {
    ...dashboard,
    generatedAt: now(),
  };
}

export async function demoProject(id: string): Promise<ProjectSnapshot> {
  const item = projects.find((candidate) => candidate.info.id === id);
  if (!item) {
    throw new Error(`Demo project not found: ${id}`);
  }
  return {
    project: item.info,
    diagnostics: item.diagnostics,
    git: item.git,
    activity: item.activity,
    analysis: analyze(item.diagnostics),
    updatedAt: item.info.lastSeenAt,
  };
}

export async function wait(ms = 350): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, ms));
}
