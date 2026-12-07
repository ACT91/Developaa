export const PROTOCOL_VERSION = "1.0";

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

export interface RpcResponse {
  jsonrpc: "2.0";
  id: number | string | null;
  result?: unknown;
  error?: {
    code: number;
    message: string;
    data?: unknown;
  };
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
