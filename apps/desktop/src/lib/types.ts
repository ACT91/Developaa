export type Severity = "error" | "warning" | "information" | "hint";

export interface IdeInfo {
  name: string;
  version: string;
}

export interface Diagnostic {
  file: string;
  severity: Severity;
  code?: string;
  source?: string;
  message: string;
  line: number;
  column: number;
}

export interface FileIssueCount {
  file: string;
  count: number;
}

export interface RuleIssueCount {
  rule: string;
  count: number;
}

export interface AnalysisSummary {
  totalDiagnostics: number;
  errors: number;
  warnings: number;
  information: number;
  hints: number;
  affectedFiles: number;
  healthScore: number;
  topFiles: FileIssueCount[];
  topRules: RuleIssueCount[];
  generatedAt: string;
}

export interface GitStatus {
  isRepository: boolean;
  branch?: string;
  upstream?: string;
  ahead: number;
  behind: number;
  staged: number;
  modified: number;
  untracked: number;
  deleted: number;
  renamed: number;
  changedFiles: string[];
  collectedAt: string;
}

export interface EditorActivity {
  activeFile?: string;
  languageId?: string;
  updatedAt: string;
}

export interface ProjectInfo {
  id: string;
  name: string;
  rootPath: string;
  language: string;
  framework?: string;
  packageManager?: string;
  ide: IdeInfo;
  registeredAt: string;
  lastSeenAt: string;
}

export interface ProjectSummary {
  id: string;
  name: string;
  rootPath: string;
  language: string;
  framework?: string;
  ide: IdeInfo;
  analysis: AnalysisSummary;
  git?: GitStatus;
  activity?: EditorActivity;
  lastSeenAt: string;
  updatedAt: string;
}

export interface ProjectSnapshot {
  project: ProjectInfo;
  diagnostics: Diagnostic[];
  git?: GitStatus;
  activity?: EditorActivity;
  analysis: AnalysisSummary;
  updatedAt: string;
}

export interface EnvironmentSnapshot {
  tools: { name: string; version?: string; available: boolean }[];
  scripts: { name: string; command: string }[];
  manifests: string[];
}

export interface HttpResponseSnapshot {
  status: number;
  statusText: string;
  durationMs: number;
  headers: [string, string][];
  body: string;
}

export interface SecurityFinding {
  file: string;
  line: number;
  rule: string;
  severity: string;
  message: string;
}

export interface DatabaseResultSnapshot {
  columns: string[];
  rows: string[][];
  durationMs: number;
}

export interface PriorityIssue {
  workspaceId: string;
  projectName: string;
  diagnostic: Diagnostic;
}

export interface SourceFile {
  path: string;
  content: string;
  size: number;
}

export interface DashboardSnapshot {
  projects: ProjectSummary[];
  totalProjects: number;
  totalErrors: number;
  totalWarnings: number;
  averageHealth: number;
  priorityIssues: PriorityIssue[];
  generatedAt: string;
}

export interface RuntimeStatus {
  endpoint: string;
  serverVersion: string;
  protocolVersion: string;
  startedAt: string;
  dataDir: string;
  connected: boolean;
  activeConnections?: number;
}

export type CoreEventPayload =
  | { type: "projectUpdated"; payload: ProjectSnapshot }
  | { type: "projectsChanged"; payload: ProjectSummary[] }
  | { type: "projectRemoved"; payload: string };

export type ExtensionsSection =
  | "discover"
  | "installed"
  | "updates"
  | "mine"
  | "categories"
  | "developer";

export type View =
  | { name: "dashboard" }
  | { name: "projects" }
  | { name: "project"; id: string }
  | { name: "diagnostics" }
  | { name: "git" }
  | { name: "api" }
  | { name: "database" }
  | { name: "extensions"; section?: ExtensionsSection }
  | { name: "settings" };
