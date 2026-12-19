export const PROTOCOL_VERSION = "1.0";

/** Protocol versions this connector can speak, in preference order. */
export const SUPPORTED_PROTOCOL_VERSIONS: string[] = [PROTOCOL_VERSION];

export interface IdeInfo {
  name: string;
  version: string;
}

export interface DiagnosticPayload {
  file: string;
  severity: "error" | "warning" | "information" | "hint";
  code?: string;
  source?: string;
  message: string;
  line: number;
  column: number;
}

export interface GitStatusPayload {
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

export interface EditorActivityPayload {
  activeFile?: string;
  languageId?: string;
  updatedAt: string;
}

export interface RuntimeInfo {
  endpoint: string;
  token: string;
  pid: number;
  protocolVersion: string;
  serverVersion: string;
  startedAt: string;
}

export interface RateLimitCapability {
  burst: number;
  requestsPerSecond: number;
}

export interface ServerCapabilities {
  diagnostics: boolean;
  git: boolean;
  activity: boolean;
  analysis: boolean;
  liveUpdates: boolean;
  /** Methods dispatchable after initialize. Empty means "not advertised". */
  supportedMethods: string[];
  rateLimit?: RateLimitCapability;
}

export interface InitializeResult {
  protocolVersion: string;
  serverVersion: string;
  capabilities: ServerCapabilities;
  connectionId: string;
}

export interface RpcErrorData {
  kind?: string;
  retryable?: boolean;
  retryAfterMs?: number;
  supportedVersions?: string[];
  requestedVersion?: string;
  details?: string;
  [key: string]: unknown;
}

export interface RpcErrorPayload {
  code: number;
  message: string;
  data?: RpcErrorData;
}

export interface RpcResponse {
  jsonrpc: "2.0";
  id: number | string | null;
  result?: unknown;
  error?: RpcErrorPayload;
}

export interface RpcNotification {
  jsonrpc: "2.0";
  method: string;
  params?: unknown;
}

export interface WorkspaceRegistration {
  workspaceId: string;
  path: string;
  ide?: IdeInfo;
  language?: string;
  framework?: string;
}
