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

export type DiagnosticCoverageState =
  | "not_collected"
  | "connected"
  | "collected"
  | "stale";

export interface DiagnosticCoverage {
  state: DiagnosticCoverageState;
  lastPublishedAt?: string;
  source?: string;
  extensionVersion?: string;
}

export interface AnalysisSummary {
  totalDiagnostics: number;
  errors: number;
  warnings: number;
  information: number;
  hints: number;
  affectedFiles: number;
  healthScore?: number;
  topFiles: FileIssueCount[];
  topRules: RuleIssueCount[];
  generatedAt: string;
}

export interface GitChangedFile {
  path: string;
  indexStatus: string;
  worktreeStatus: string;
  untracked: boolean;
  conflicted: boolean;
  previousPath?: string;
}

export interface GitCommit {
  hash: string;
  shortHash: string;
  author: string;
  authoredAt: string;
  summary: string;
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
  changedFileDetails: GitChangedFile[];
  recentCommits: GitCommit[];
  collectedAt: string;
}

export interface GitDiffSection {
  kind: string;
  diff: string;
  truncated: boolean;
}

export interface GitFileDiff {
  path: string;
  previousPath?: string;
  sections: GitDiffSection[];
  binary: boolean;
  collectedAt: string;
}

export interface OpenLocationOutcome {
  mode: string;
  editorName?: string;
  message: string;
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
  available: boolean;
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
  available: boolean;
  analysis: AnalysisSummary;
  diagnosticCoverage: DiagnosticCoverage;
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
  diagnosticCoverage: DiagnosticCoverage;
  updatedAt: string;
}

export interface EnvironmentTool {
  name: string;
  version?: string;
  available: boolean;
}

export interface EnvironmentScript {
  name: string;
  command: string;
}

export type EnvironmentRequirementStatus =
  | "satisfied"
  | "missing"
  | "mismatch"
  | "unknown";

export interface EnvironmentRequirement {
  tool: string;
  expected: string;
  source: string;
  actual?: string;
  status: EnvironmentRequirementStatus;
  guidance: string;
  versionManager: string;
  installHint: string;
}

export interface EnvironmentTask {
  id: string;
  label: string;
  command: string;
  source: string;
  runner: string;
}

export interface EnvironmentSnapshot {
  tools: EnvironmentTool[];
  requirements: EnvironmentRequirement[];
  scripts: EnvironmentScript[];
  tasks: EnvironmentTask[];
  manifests: string[];
}

export type DependencyKind =
  | "runtime"
  | "development"
  | "build"
  | "peer"
  | "optional";

export interface Dependency {
  name: string;
  requirement: string;
  kind: DependencyKind;
  manifest: string;
}

export interface LockedDependency {
  name: string;
  version: string;
  source: string;
  direct: boolean;
  local?: boolean;
  resolved?: string;
  scope?: DependencyKind;
}

export interface LockfileSummary {
  path: string;
  ecosystem: string;
  packages: number;
  truncated: boolean;
  note?: string;
}

export interface InventoryCoverage {
  rootOnly: boolean;
  checkedEcosystems: string[];
  skippedEcosystems: string[];
  skippedScopes: string[];
}

export interface DependencyInventory {
  dependencies: Dependency[];
  locked: LockedDependency[];
  lockfiles: LockfileSummary[];
  manifests: string[];
  truncated: boolean;
  coverage: InventoryCoverage;
}

export interface AdvisoryPackage {
  name: string;
  version: string;
  ecosystem: string;
  source: string;
  direct: boolean;
  scope?: DependencyKind;
  ids: string[];
}

export interface AdvisoryDetail {
  id: string;
  summary?: string;
  severity?: string;
  aliases: string[];
}

export interface AdvisoryReport {
  checkedAt: string;
  checkedPackages: number;
  skippedPackages: number;
  truncated: boolean;
  packages: AdvisoryPackage[];
  details: AdvisoryDetail[];
  detailsTruncated: boolean;
}

export type OutdatedStatus =
  | "current"
  | "updateAvailable"
  | "aheadOfLatest"
  | "incomparable";

export type OutdatedFailureKind = "lookupFailed" | "budgetExceeded";

export interface OutdatedFailure {
  name: string;
  version: string;
  ecosystem: string;
  source: string;
  kind: OutdatedFailureKind;
}

export interface OutdatedPackage {
  name: string;
  version: string;
  latestVersion: string;
  ecosystem: string;
  source: string;
  scope?: DependencyKind;
  status: OutdatedStatus;
}

export interface OutdatedReport {
  checkedAt: string;
  checkedPackages: number;
  skippedPackages: number;
  truncated: boolean;
  packages: OutdatedPackage[];
  failures: OutdatedFailure[];
}

export type InstalledStatus = "match" | "mismatch" | "missing" | "unverified";

export interface InstalledPackage {
  name: string;
  resolvedVersion: string;
  installedVersion?: string;
  source: string;
  scope?: DependencyKind;
  status: InstalledStatus;
}

export interface InstalledReport {
  checkedAt: string;
  checkedPackages: number;
  skippedPackages: number;
  truncated: boolean;
  packages: InstalledPackage[];
}

export interface ListeningPort {
  address: string;
  port: number;
  pid?: number;
  process?: string;
  workspaceId?: string;
  script?: string;
}

export interface IndexedProject {
  id: string;
  name: string;
  rootPath: string;
  language: string;
  framework?: string;
  ideName: string;
  ideVersion: string;
  available: boolean;
  branch?: string;
  healthScore?: number;
  diagnosticCoverage: DiagnosticCoverage;
  errors: number;
  warnings: number;
  lastSeenAt: string;
}

export interface IndexedDiagnostic {
  workspaceId: string;
  projectName: string;
  file: string;
  severity: Severity;
  code?: string;
  source?: string;
  message: string;
  line: number;
  column: number;
}

export interface IndexedDeclaredDependency {
  workspaceId: string;
  projectName: string;
  name: string;
  requirement: string;
  kind: DependencyKind | string;
  manifest: string;
}

export interface IndexedResolvedDependency {
  workspaceId: string;
  projectName: string;
  name: string;
  version: string;
  source: string;
  direct: boolean;
  local: boolean;
  resolved?: string;
  scope?: DependencyKind;
}

export interface IndexedPort {
  address: string;
  port: number;
  pid?: number;
  process?: string;
  workspaceId?: string;
  projectName?: string;
  script?: string;
}

export interface IndexTruncation {
  projects: boolean;
  diagnostics: boolean;
  declaredDependencies: boolean;
  resolvedDependencies: boolean;
  dependencyInventories: boolean;
  ports: boolean;
}

export interface WorkspaceIndex {
  generatedAt: string;
  projects: IndexedProject[];
  diagnostics: IndexedDiagnostic[];
  declaredDependencies: IndexedDeclaredDependency[];
  resolvedDependencies: IndexedResolvedDependency[];
  ports: IndexedPort[];
  totalProjects: number;
  unavailableProjects: number;
  snapshotFailures: number;
  totalDiagnostics: number;
  totalDeclaredDependencies: number;
  totalResolvedDependencies: number;
  totalPorts: number;
  dependencyProjectsSkipped: number;
  dependencyFailures: number;
  portsError?: string;
  truncated: IndexTruncation;
}

export interface ContainerInfo {
  id: string;
  name: string;
  image: string;
  state: string;
  status: string;
  ports: string;
  composeProject?: string;
  composeService?: string;
  workspaceId?: string;
}

export type ContainerAction = "start" | "stop" | "restart";

export interface ContainerActionResult {
  action: ContainerAction;
  containerId: string;
}

export interface HttpHealthResult {
  status: number;
  statusText: string;
  healthy: boolean;
  durationMs: number;
  checkedAt: string;
}

export interface ManagedService {
  pid: number;
  workspaceId: string;
  script: string;
  startedAt: string;
  state: "running" | "orphaned";
}

export interface ServiceLogLine {
  pid: number;
  workspaceId: string;
  script?: string;
  stream: "stdout" | "stderr";
  line: string;
  at: string;
}

export interface ServiceLogSettings {
  enabled: boolean;
  maxLinesPerWorkspace: number;
  maxBytesPerWorkspace: number;
  maxLineBytes: number;
}

export interface PersistedServiceLogLine {
  at: string;
  workspaceId: string;
  pid: number;
  script: string;
  stream: "stdout" | "stderr";
  line: string;
}

export interface ServiceExit {
  pid: number;
  workspaceId: string;
  script: string;
  startedAt: string;
  finishedAt: string;
  success: boolean;
  code: number | null;
  signal: number | null;
}

export type ServiceEvent =
  | {
      type: "started";
      pid: number;
      workspaceId: string;
      script: string;
      startedAt: string;
    }
  | {
      type: "output";
      pid: number;
      workspaceId: string;
      script?: string;
      stream: "stdout" | "stderr";
      line: string;
    }
  | ({ type: "exited" } & ServiceExit);

export interface HttpResponseSnapshot {
  status: number;
  statusText: string;
  durationMs: number;
  headers: [string, string][];
  body: string;
}

export interface ApiHeader {
  name: string;
  value: string;
}

export type ApiAuth =
  | { type: "none" }
  | { type: "bearer"; variable: string }
  | { type: "basic"; username: string; passwordVariable: string }
  | { type: "apiKey"; header: string; variable: string };

export interface ApiRequestSpec {
  method: string;
  url: string;
  headers: ApiHeader[];
  body?: string;
  auth: ApiAuth;
}

export interface SavedApiRequest extends ApiRequestSpec {
  id: string;
  name: string;
}

export interface ApiFolder {
  id: string;
  name: string;
  requests: SavedApiRequest[];
}

export interface ApiCollection {
  id: string;
  name: string;
  folders: ApiFolder[];
}

export interface ApiEnvironmentVariable {
  name: string;
  value?: string;
  secret: boolean;
}

export interface ApiEnvironment {
  id: string;
  name: string;
  variables: ApiEnvironmentVariable[];
}

export interface ApiHistoryEntry {
  id: string;
  method: string;
  url: string;
  requestName?: string;
  environmentName?: string;
  status?: number;
  statusText?: string;
  durationMs?: number;
  error?: string;
  recordedAt: string;
}

export interface ApiWorkspaceState {
  collections: ApiCollection[];
  environments: ApiEnvironment[];
  history: ApiHistoryEntry[];
}

export interface ApiSecretStatus {
  environmentId: string;
  name: string;
  present: boolean;
}

export interface ApiSendResult {
  response: HttpResponseSnapshot | null;
  error: string | null;
  state: ApiWorkspaceState;
}

export interface ApiImportResult {
  state: ApiWorkspaceState;
  collections: number;
  environments: number;
}

export interface ApiExportSummary {
  collections: number;
  environments: number;
}

export type SecuritySeverity = "critical" | "high" | "medium" | "low";

export type SecurityCategory =
  | "secret"
  | "injection"
  | "transport"
  | "authentication"
  | "configuration";

export type SecuritySourceKind = "builtin" | "extension";

export type SecuritySourceStatus =
  | "ran"
  | "disabled"
  | "not-granted"
  | "failed"
  | "skipped";

export interface SecurityFinding {
  rule: string;
  title: string;
  category: SecurityCategory;
  severity: SecuritySeverity;
  file: string;
  line: number;
  column: number;
  message: string;
  evidence?: string;
  remediation: string;
  source: string;
  fingerprint: string;
}

export interface SecurityRuleSummary {
  id: string;
  title: string;
  category: SecurityCategory;
  severity: SecuritySeverity;
  description: string;
  remediation: string;
  source: string;
  sourceName: string;
}

export interface SecuritySourceReport {
  id: string;
  name: string;
  version?: string;
  kind: SecuritySourceKind;
  status: SecuritySourceStatus;
  findings: number;
  message?: string;
  truncated: boolean;
}

export interface SecurityScanLimits {
  maxFiles: number;
  maxFileBytes: number;
  maxFindings: number;
  maxDepth: number;
}

export interface SecurityScanReport {
  workspaceId: string;
  findings: SecurityFinding[];
  rules: SecurityRuleSummary[];
  sources: SecuritySourceReport[];
  scannedFiles: number;
  truncated: boolean;
  limits: SecurityScanLimits;
}

export type DatabaseDriver = "postgresql" | "mysql" | "sqlite";

export interface DatabaseConnectionProfile {
  id: string;
  name: string;
  driver: DatabaseDriver;
  url: string;
}

export interface DatabaseSecretStatus {
  profileId: string;
  present: boolean;
}

export interface DatabaseHistoryEntry {
  id: string;
  profileId?: string;
  profileName: string;
  driver: DatabaseDriver;
  query: string;
  status: "succeeded" | "failed" | "cancelled";
  durationMs?: number;
  rowCount?: number;
  error?: string;
  recordedAt: string;
}

export interface DatabaseWorkspaceState {
  profiles: DatabaseConnectionProfile[];
  history: DatabaseHistoryEntry[];
}

export interface DatabaseQueryResult {
  columns: string[];
  rows: string[][];
  durationMs: number;
  truncated: boolean;
}

export interface DatabaseSchemaColumn {
  name: string;
  dataType: string;
  nullable: boolean;
}

export interface DatabaseSchemaTable {
  name: string;
  kind: string;
  columns: DatabaseSchemaColumn[];
}

export interface DatabaseSchemaNamespace {
  name: string;
  tables: DatabaseSchemaTable[];
}

export interface DatabaseSchemaSnapshot {
  fetchedAt: string;
  durationMs: number;
  namespaces: DatabaseSchemaNamespace[];
  truncated: boolean;
}

export interface DatabaseQueryOutcome {
  result: DatabaseQueryResult | null;
  error: string | null;
  cancelled: boolean;
  state: DatabaseWorkspaceState;
}

export interface DatabaseCancelOutcome {
  requested: boolean;
}

export interface DatabaseExportSummary {
  format: string;
  rows: number;
  columns: number;
  bytes: number;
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
  averageHealth?: number;
  diagnosticsCoveredProjects: number;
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

export interface AppInfo {
  version: string;
  channel: string;
  signingStatus: string;
  platform: string;
  platformSupported: boolean;
  releasesUrl: string;
}

export interface UpdateReleaseInfo {
  version: string;
  tag: string;
  name: string;
  channel: string;
  publishedAt: string;
  notes: string;
  notesTruncated: boolean;
  releaseNotesUrl: string;
  checksumsUrl: string;
  assetName: string;
  assetSizeBytes: number;
  assetSha256: string;
}

export interface UpdateCheckOutcome {
  status: "up_to_date" | "available";
  currentVersion: string;
  currentChannel: string;
  latestVersion: string | null;
  latestChannel: string | null;
  latestTag: string | null;
  latestPublishedAt: string | null;
  signingStatus: string;
  checkedAt: string;
  message: string;
  release: UpdateReleaseInfo | null;
}

export interface UpdateProgress {
  fileName: string;
  downloadedBytes: number;
  totalBytes: number;
}

export interface UpdateDownloadOutcome {
  version: string;
  tag: string;
  fileName: string;
  path: string;
  sizeBytes: number;
  sha256: string;
  sha256Verified: boolean;
  signatureStatus: string;
  instructions: string[];
}

export interface UpdateStatusSnapshot {
  latest: UpdateReleaseInfo | null;
  ready: UpdateDownloadOutcome | null;
}

export interface BundledConnector {
  available: boolean;
  path: string | null;
  folder: string | null;
  fileName: string | null;
  version: string | null;
  extensionId: string | null;
}

export interface ConnectorEditorStatus {
  id: string;
  name: string;
  cli: string;
  installed: boolean;
  installedVersion: string | null;
  probeError: string | null;
}

export interface LiveConnectorConnection {
  clientName: string;
  extensionVersion: string;
}

export interface ConnectorStatus {
  bundled: BundledConnector;
  editors: ConnectorEditorStatus[];
  liveConnections: LiveConnectorConnection[];
}

export interface ConnectorInstallResult {
  editorId: string;
  editorName: string;
  version: string;
  message: string;
  status: ConnectorStatus;
}

export interface ConnectorReconnectResult {
  editorId: string;
  editorName: string;
  workspaceRoot: string;
  message: string;
}

export interface PluginCapabilityRequest {
  id: string;
  version: string;
  reason?: string;
}

export interface PluginManifest {
  manifestVersion: string;
  id: string;
  name: string;
  description?: string;
  version: string;
  publisher: string;
  publisherId?: string;
  apiVersion: string;
  runtime: string;
  entrypoint: string;
  capabilities: PluginCapabilityRequest[];
  files: Record<string, string>;
  ui?: {
    panels: { id: string; title: string; capability?: string }[];
    commands: { id: string; title: string; capability?: string }[];
  };
}

export interface PluginSignature {
  schemaVersion: string;
  algorithm: string;
  keyId: string;
  publicKey: string;
  manifestSha256: string;
  signedAt: string;
  signature: string;
}

export type PublisherTrustState =
  | "verified"
  | "unverified"
  | "untrusted"
  | "rotated"
  | "revoked"
  | "mismatch";

export interface PublisherTrustStatus {
  state: PublisherTrustState;
  publisherId?: string;
  keyId?: string;
  detail?: string;
}

export interface PublisherTrustSummary {
  publisherId: string;
  rootKeyId: string;
  trustedAt: string;
  activeKeyId?: string;
  recordCount: number;
  rotatedKeyIds: string[];
  revokedKeyIds: string[];
}

export interface PluginPackagePreview {
  manifest: PluginManifest;
  signature?: PluginSignature;
  publisherTrust: PublisherTrustStatus;
}

export interface InstalledPlugin {
  manifest: PluginManifest;
  grantedCapabilities: string[];
  enabled: boolean;
  active: boolean;
  signature?: PluginSignature;
  publisherTrust: PublisherTrustStatus;
}

export interface PluginAuditEvent {
  timestamp: string;
  action: string;
  pluginId: string;
  version: string;
  publisher: string;
  outcome: string;
  detail?: string;
}

export type CoreEventPayload =
  | { type: "projectUpdated"; payload: ProjectSnapshot }
  | { type: "projectsChanged"; payload: ProjectSummary[] }
  | { type: "projectRemoved"; payload: string }
  | { type: "pluginNotification"; payload: { pluginId: string; title: string; message: string } };

export type View =
  | { name: "dashboard" }
  | { name: "projects" }
  | { name: "search" }
  | { name: "project"; id: string }
  | { name: "environment" }
  | { name: "services" }
  | { name: "diagnostics" }
  | { name: "git" }
  | { name: "api" }
  | { name: "database" }
  | { name: "security" }
  | { name: "extensions" }
  | { name: "settings" }
  | { name: "onboarding" };
