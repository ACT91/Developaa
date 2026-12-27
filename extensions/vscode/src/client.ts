import * as net from "net";

import { defaultRuntimeFile, readRuntimeInfo } from "./runtime-info";
import {
  InitializeResult,
  PROTOCOL_VERSION,
  RateLimitCapability,
  RpcErrorData,
  RpcErrorPayload,
  RpcNotification,
  RpcResponse,
  RuntimeInfo,
  ServerCapabilities,
  SUPPORTED_PROTOCOL_VERSIONS,
} from "./types";
import { errorMessage } from "./util";

export type ConnectionState =
  | "disabled"
  | "waiting"
  | "connecting"
  | "connected"
  | "error";

export interface ConnectionStatus {
  state: ConnectionState;
  detail: string;
  endpoint?: string;
  serverVersion?: string;
  protocolVersion?: string;
}

export interface ClientOptions {
  runtimeFile?: () => string;
  /** Editor application name sent in `initialize`; defaults for tests. */
  clientName?: string;
  /** Extension/connector version sent in `initialize`. */
  clientVersion?: string;
  handshakeTimeoutMs?: number;
  requestTimeoutMs?: number;
  pingIntervalMs?: number;
  pingTimeoutMs?: number;
  retryBaseMs?: number;
  retryMaxMs?: number;
}

interface PendingRequest {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
  timer: NodeJS.Timeout;
}

const MAX_FRAME_BYTES = 8 * 1024 * 1024;
const MAX_WRITE_BUFFER_BYTES = 8 * 1024 * 1024;
const MAX_RATE_LIMIT_RETRIES = 2;
const MIN_RETRY_AFTER_MS = 10;
const MAX_RETRY_AFTER_MS = 5_000;
const REQUIRED_SERVER_METHODS = [
  "workspace/register",
  "workspace/unregister",
  "diagnostics/publish",
  "git/publish",
  "activity/publish",
];

/** A structured JSON-RPC error returned by the engine. */
export class RpcRequestError extends Error {
  readonly code: number;
  readonly kind?: string;
  readonly retryable: boolean;
  readonly retryAfterMs?: number;
  readonly data?: RpcErrorData;

  constructor(payload: RpcErrorPayload) {
    super(`${payload.message} (${payload.code})`);
    this.name = "RpcRequestError";
    this.code = payload.code;
    const data =
      payload.data && typeof payload.data === "object"
        ? payload.data
        : undefined;
    this.data = data;
    this.kind = typeof data?.kind === "string" ? data.kind : undefined;
    this.retryable = data?.retryable === true;
    this.retryAfterMs =
      typeof data?.retryAfterMs === "number" &&
      Number.isFinite(data.retryAfterMs)
        ? data.retryAfterMs
        : undefined;
  }
}

export function describeCapabilities(
  capabilities: ServerCapabilities
): string {
  const features = [
    capabilities.diagnostics ? "diagnostics" : undefined,
    capabilities.git ? "git" : undefined,
    capabilities.activity ? "activity" : undefined,
    capabilities.analysis ? "analysis" : undefined,
    capabilities.liveUpdates ? "liveUpdates" : undefined,
  ].filter((value): value is string => value !== undefined);
  const rateLimit = capabilities.rateLimit
    ? `; rateLimit ${capabilities.rateLimit.requestsPerSecond}/s burst ${capabilities.rateLimit.burst}`
    : "";
  return `${
    features.join(", ") || "no feature flags"
  }; ${capabilities.supportedMethods.length} advertised methods${rateLimit}`;
}

export class DevelopaaClient {
  private socket?: net.Socket;
  private buffer = "";
  private pending = new Map<number, PendingRequest>();
  private nextId = 1;
  private retryTimer?: NodeJS.Timeout;
  private pingTimer?: NodeJS.Timeout;
  private stopped = true;
  private connecting = false;
  private connected = false;
  private retryDelayMs: number;
  private runtime?: RuntimeInfo;
  private initialized?: InitializeResult;

  private readonly handshakeTimeoutMs: number;
  private readonly requestTimeoutMs: number;
  private readonly pingIntervalMs: number;
  private readonly pingTimeoutMs: number;
  private readonly retryBaseMs: number;
  private readonly retryMaxMs: number;

  constructor(
    private readonly log: (line: string) => void,
    private readonly onStatus: (status: ConnectionStatus) => void,
    private readonly options: ClientOptions = {}
  ) {
    this.handshakeTimeoutMs = options.handshakeTimeoutMs ?? 8_000;
    this.requestTimeoutMs = options.requestTimeoutMs ?? 8_000;
    this.pingIntervalMs = options.pingIntervalMs ?? 30_000;
    this.pingTimeoutMs = options.pingTimeoutMs ?? 5_000;
    this.retryBaseMs = options.retryBaseMs ?? 2_000;
    this.retryMaxMs = options.retryMaxMs ?? 10_000;
    this.retryDelayMs = this.retryBaseMs;
  }

  get isConnected(): boolean {
    return (
      this.connected &&
      this.socket !== undefined &&
      !this.socket.destroyed &&
      this.initialized !== undefined
    );
  }

  get endpoint(): string | undefined {
    return this.runtime?.endpoint;
  }

  get connectedServerVersion(): string | undefined {
    return this.initialized?.serverVersion ?? this.runtime?.serverVersion;
  }

  get negotiatedProtocol(): string | undefined {
    return this.initialized?.protocolVersion;
  }

  get serverCapabilities(): ServerCapabilities | undefined {
    return this.initialized?.capabilities;
  }

  get connectionId(): string | undefined {
    return this.initialized?.connectionId;
  }

  get connectorVersion(): string {
    return this.options.clientVersion ?? "unknown";
  }

  get runtimeFilePath(): string {
    return this.options.runtimeFile?.() ?? defaultRuntimeFile();
  }

  start(): void {
    if (!this.stopped) {
      return;
    }
    this.stopped = false;
    this.retryDelayMs = this.retryBaseMs;
    this.connect();
  }

  stop(): void {
    this.stopped = true;
    this.clearRetry();
    this.clearPing();
    this.destroySocket();
    this.rejectPending(new Error("Developaa connection stopped"));
    this.setStatus("disabled", "Disconnected");
  }

  reconnect(): void {
    this.stopped = false;
    this.retryDelayMs = this.retryBaseMs;
    this.clearRetry();
    this.clearPing();
    this.destroySocket();
    this.rejectPending(new Error("Developaa reconnect requested"));
    this.connect();
  }

  async request<T>(
    method: string,
    params: unknown,
    timeoutMs = this.requestTimeoutMs
  ): Promise<T> {
    return this.requestWithRetry<T>(method, params, timeoutMs, 0);
  }

  notify(method: string, params: unknown): void {
    if (!this.isConnected) {
      return;
    }
    try {
      this.assertMethodSupported(method);
    } catch (error) {
      this.log(errorMessage(error));
      return;
    }
    this.write({
      jsonrpc: "2.0",
      method,
      params: params ?? {},
    });
  }

  private async requestWithRetry<T>(
    method: string,
    params: unknown,
    timeoutMs: number,
    attempt: number
  ): Promise<T> {
    try {
      return await this.sendRequest<T>(method, params, timeoutMs);
    } catch (error) {
      if (
        attempt < MAX_RATE_LIMIT_RETRIES &&
        error instanceof RpcRequestError &&
        error.kind === "rate_limited" &&
        error.retryable &&
        !this.stopped
      ) {
        const retryAfterMs = error.retryAfterMs ?? MIN_RETRY_AFTER_MS * 10;
        const delayMs = Math.min(
          Math.max(retryAfterMs, MIN_RETRY_AFTER_MS),
          MAX_RETRY_AFTER_MS
        );
        this.log(
          `Rate limited on ${method}; retrying in ${delayMs} ms (retry ${
            attempt + 1
          }/${MAX_RATE_LIMIT_RETRIES})`
        );
        await sleep(delayMs);
        if (this.stopped) {
          throw new Error("Developaa connection stopped");
        }
        if (!this.isConnected) {
          throw new Error("Not connected to Developaa");
        }
        return this.requestWithRetry<T>(
          method,
          params,
          timeoutMs,
          attempt + 1
        );
      }
      throw error;
    }
  }

  private sendRequest<T>(
    method: string,
    params: unknown,
    timeoutMs: number
  ): Promise<T> {
    if (!this.isConnected) {
      return Promise.reject(new Error("Not connected to Developaa"));
    }
    try {
      this.assertMethodSupported(method);
    } catch (error) {
      return Promise.reject(error);
    }

    const id = this.nextId++;
    const response = new Promise<T>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`Developaa request timed out: ${method}`));
      }, timeoutMs);
      this.pending.set(id, {
        resolve: (value) => resolve(value as T),
        reject,
        timer,
      });
    });

    const sent = this.write({
      jsonrpc: "2.0",
      id,
      method,
      params: params ?? {},
    });
    if (!sent) {
      const pending = this.pending.get(id);
      if (pending) {
        this.pending.delete(id);
        clearTimeout(pending.timer);
        pending.reject(new Error("Developaa connection is not writable"));
      }
    }

    return response;
  }

  private assertMethodSupported(method: string): void {
    if (method === "initialize") {
      return;
    }
    const supported = this.initialized?.capabilities.supportedMethods ?? [];
    if (supported.length > 0 && !supported.includes(method)) {
      throw new Error(`Connected engine does not support method: ${method}`);
    }
  }

  private connect(): void {
    if (this.stopped || this.connecting || this.socket) {
      return;
    }

    const runtime = readRuntimeInfo(this.runtimeFilePath);
    if (!runtime) {
      this.setStatus("waiting", "Waiting for Developaa Desktop to start");
      this.scheduleRetry(this.retryDelayMs);
      return;
    }

    this.runtime = runtime;
    this.connecting = true;
    this.setStatus("connecting", "Connecting…", runtime.endpoint);

    const socket = net.createConnection({ path: runtime.endpoint });
    this.socket = socket;
    socket.setNoDelay(true);

    socket.once("connect", () => {
      if (this.socket !== socket) {
        return;
      }
      this.connecting = false;
      this.log(`Connected to ${runtime.endpoint}`);
      this.sendInitialize(socket, runtime);
    });

    socket.on("data", (chunk: Buffer) => {
      if (this.socket !== socket) {
        return;
      }
      this.onData(socket, chunk);
    });

    socket.on("error", (error) => {
      if (this.socket !== socket) {
        return;
      }
      this.log(`Connection error: ${errorMessage(error)}`);
    });

    socket.on("close", () => {
      if (this.socket !== socket) {
        return;
      }
      this.handleSocketClosed();
    });
  }

  private handleSocketClosed(): void {
    const wasConnected = this.connected;
    this.socket = undefined;
    this.buffer = "";
    this.connected = false;
    this.connecting = false;
    this.initialized = undefined;
    this.clearPing();
    this.rejectPending(new Error("Developaa connection closed"));
    if (this.stopped) {
      return;
    }
    this.setStatus(
      "waiting",
      wasConnected
        ? "Disconnected from Developaa Desktop"
        : "Waiting for Developaa Desktop",
      this.runtime?.endpoint
    );
    this.scheduleRetryAndBackoff();
  }

  private abortConnection(socket: net.Socket, detail: string): void {
    if (this.socket !== socket) {
      return;
    }
    this.destroySocket();
    this.rejectPending(new Error(detail));
    if (this.stopped) {
      return;
    }
    this.setStatus("waiting", detail, this.runtime?.endpoint);
    this.scheduleRetryAndBackoff();
  }

  private sendInitialize(socket: net.Socket, runtime: RuntimeInfo): void {
    const id = this.nextId++;
    const timer = setTimeout(() => {
      if (!this.pending.delete(id)) {
        return;
      }
      this.log("Developaa handshake timed out");
      this.failHandshake(socket, "Handshake timed out");
    }, this.handshakeTimeoutMs);

    this.pending.set(id, {
      resolve: (value) => {
        try {
          const result = this.parseInitializeResult(value);
          this.initialized = result;
          this.connected = true;
          this.retryDelayMs = this.retryBaseMs;
          this.setStatus(
            "connected",
            "Connected",
            runtime.endpoint,
            result.serverVersion,
            result.protocolVersion
          );
          this.startPing();
          this.log(
            `Handshake complete (protocol ${result.protocolVersion}, server ${result.serverVersion}, ${describeCapabilities(
              result.capabilities
            )})`
          );
        } catch (error) {
          this.failHandshake(
            socket,
            `Engine handshake rejected: ${errorMessage(error)}`
          );
        }
      },
      reject: (error) => {
        this.failHandshake(socket, describeRpcError("Handshake rejected", error));
      },
      timer,
    });

    const sent = this.write({
      jsonrpc: "2.0",
      id,
      method: "initialize",
      params: {
        token: runtime.token,
        protocolVersion: PROTOCOL_VERSION,
        supportedProtocolVersions: SUPPORTED_PROTOCOL_VERSIONS,
        client: {
          name: this.options.clientName ?? "Visual Studio Code",
          version: this.options.clientVersion ?? "unknown",
          kind: "ide",
        },
      },
    });
    if (!sent) {
      const pending = this.pending.get(id);
      if (pending) {
        this.pending.delete(id);
        clearTimeout(pending.timer);
        this.failHandshake(socket, "Handshake could not be sent");
      }
    }
  }

  private failHandshake(socket: net.Socket, detail: string): void {
    if (this.socket !== socket) {
      return;
    }
    this.log(detail);
    this.destroySocket();
    if (this.stopped) {
      return;
    }
    this.setStatus("error", detail, this.runtime?.endpoint);
    this.scheduleRetryAndBackoff();
  }

  private parseInitializeResult(value: unknown): InitializeResult {
    if (!isRecord(value)) {
      throw new Error("initialize result was not an object");
    }
    const protocolVersion = value.protocolVersion;
    if (
      typeof protocolVersion !== "string" ||
      !SUPPORTED_PROTOCOL_VERSIONS.includes(protocolVersion)
    ) {
      throw new Error(
        `Incompatible engine protocol version ${String(
          protocolVersion
        )}; connector supports ${SUPPORTED_PROTOCOL_VERSIONS.join(", ")}`
      );
    }
    const serverVersion = value.serverVersion;
    if (typeof serverVersion !== "string" || serverVersion.length === 0) {
      throw new Error("initialize result is missing serverVersion");
    }
    const connectionId = value.connectionId;
    if (typeof connectionId !== "string" || connectionId.length === 0) {
      throw new Error("initialize result is missing connectionId");
    }
    const rawCapabilities = value.capabilities;
    if (!isRecord(rawCapabilities)) {
      throw new Error("initialize result is missing capabilities");
    }

    const capabilities: ServerCapabilities = {
      diagnostics: rawCapabilities.diagnostics === true,
      git: rawCapabilities.git === true,
      activity: rawCapabilities.activity === true,
      analysis: rawCapabilities.analysis === true,
      liveUpdates: rawCapabilities.liveUpdates === true,
      supportedMethods: Array.isArray(rawCapabilities.supportedMethods)
        ? rawCapabilities.supportedMethods.filter(
            (name): name is string => typeof name === "string"
          )
        : [],
    };
    const rawRateLimit = rawCapabilities.rateLimit;
    if (
      isRecord(rawRateLimit) &&
      typeof rawRateLimit.burst === "number" &&
      typeof rawRateLimit.requestsPerSecond === "number"
    ) {
      const rateLimit: RateLimitCapability = {
        burst: rawRateLimit.burst,
        requestsPerSecond: rawRateLimit.requestsPerSecond,
      };
      capabilities.rateLimit = rateLimit;
    }

    if (capabilities.supportedMethods.length > 0) {
      const missing = REQUIRED_SERVER_METHODS.filter(
        (method) => !capabilities.supportedMethods.includes(method)
      );
      if (missing.length > 0) {
        throw new Error(
          `Engine does not support required connector method(s): ${missing.join(
            ", "
          )}`
        );
      }
    }

    const missingCapabilities: string[] = [];
    if (!capabilities.diagnostics) {
      missingCapabilities.push("diagnostics");
    }
    if (!capabilities.git) {
      missingCapabilities.push("git");
    }
    if (!capabilities.activity) {
      missingCapabilities.push("activity");
    }
    if (missingCapabilities.length > 0) {
      throw new Error(
        `Engine does not advertise required capabilities: ${missingCapabilities.join(
          ", "
        )}`
      );
    }

    return {
      protocolVersion,
      serverVersion,
      capabilities,
      connectionId,
    };
  }

  private onData(socket: net.Socket, chunk: Buffer): void {
    this.buffer += chunk.toString("utf8");

    let newline = this.buffer.indexOf("\n");
    while (newline >= 0) {
      const frame = this.buffer.slice(0, newline).trim();
      this.buffer = this.buffer.slice(newline + 1);
      if (Buffer.byteLength(frame, "utf8") > MAX_FRAME_BYTES) {
        this.log("Dropping connection: server frame exceeded the 8 MiB limit");
        this.abortConnection(
          socket,
          "Server frame exceeded the frame limit; reconnecting"
        );
        return;
      }
      if (frame.length > 0) {
        this.handleFrame(frame);
      }
      if (this.socket !== socket) {
        return;
      }
      newline = this.buffer.indexOf("\n");
    }

    if (Buffer.byteLength(this.buffer, "utf8") > MAX_FRAME_BYTES) {
      this.log(
        "Dropping connection: unterminated server frame exceeded the 8 MiB limit"
      );
      this.abortConnection(
        socket,
        "Server frame exceeded the frame limit; reconnecting"
      );
    }
  }

  private handleFrame(frame: string): void {
    let message: RpcResponse | RpcNotification;
    try {
      message = JSON.parse(frame) as RpcResponse | RpcNotification;
    } catch (error) {
      this.log(`Ignoring malformed server frame: ${errorMessage(error)}`);
      return;
    }
    if (!isRecord(message)) {
      this.log("Ignoring non-object server frame");
      return;
    }

    if ("id" in message && message.id !== null && message.id !== undefined) {
      const id = Number(message.id);
      const pending = this.pending.get(id);
      if (!pending) {
        return;
      }
      this.pending.delete(id);
      clearTimeout(pending.timer);
      const response = message as RpcResponse;
      if (response.error) {
        pending.reject(new RpcRequestError(response.error));
      } else {
        pending.resolve(response.result);
      }
      return;
    }

    if ("error" in message && message.error) {
      const error = message.error as RpcErrorPayload;
      this.log(
        `Server returned an error without a request id: ${error.message} (${error.code})`
      );
      return;
    }

    const notification = message as RpcNotification;
    if (notification.method === "project/updated") {
      this.log("Desktop updated project analysis");
    } else if (notification.method === "projects/changed") {
      this.log("Desktop project list changed");
    } else {
      this.log(
        `Ignoring unknown server notification: ${String(notification.method)}`
      );
    }
  }

  private startPing(): void {
    this.clearPing();
    this.pingTimer = setInterval(() => {
      const socket = this.socket;
      if (!socket || !this.isConnected) {
        return;
      }
      this.request("ping", {}, this.pingTimeoutMs).catch((error) => {
        if (this.socket !== socket || this.stopped) {
          return;
        }
        this.log(`Heartbeat failed: ${errorMessage(error)}`);
        this.abortConnection(socket, "Heartbeat failed; reconnecting");
      });
    }, this.pingIntervalMs);
  }

  private clearPing(): void {
    if (this.pingTimer) {
      clearInterval(this.pingTimer);
      this.pingTimer = undefined;
    }
  }

  private scheduleRetry(delayMs: number): void {
    if (this.stopped || this.retryTimer) {
      return;
    }
    this.retryTimer = setTimeout(() => {
      this.retryTimer = undefined;
      this.connect();
    }, delayMs);
  }

  private scheduleRetryAndBackoff(): void {
    if (this.stopped) {
      return;
    }
    this.scheduleRetry(this.retryDelayMs);
    this.retryDelayMs = Math.min(this.retryDelayMs * 2, this.retryMaxMs);
  }

  private clearRetry(): void {
    if (this.retryTimer) {
      clearTimeout(this.retryTimer);
      this.retryTimer = undefined;
    }
  }

  private write(value: unknown): boolean {
    const socket = this.socket;
    if (!socket || socket.destroyed) {
      return false;
    }
    const frame = `${JSON.stringify(value)}\n`;
    const frameBytes = Buffer.byteLength(frame, "utf8");
    if (frameBytes > MAX_FRAME_BYTES) {
      this.log("Dropping connection: outgoing frame exceeds the 8 MiB limit");
      this.abortConnection(
        socket,
        "Outgoing frame exceeded the frame limit; reconnecting"
      );
      return false;
    }
    if (socket.writableLength + frameBytes > MAX_WRITE_BUFFER_BYTES) {
      this.log("Dropping connection: outgoing buffer exceeded the 8 MiB limit");
      this.abortConnection(
        socket,
        "Connection backpressure limit exceeded; reconnecting"
      );
      return false;
    }
    socket.write(frame);
    return true;
  }

  private destroySocket(): void {
    const socket = this.socket;
    this.socket = undefined;
    this.buffer = "";
    this.connected = false;
    this.connecting = false;
    this.initialized = undefined;
    this.clearPing();
    if (!socket) {
      return;
    }
    socket.removeAllListeners();
    socket.on("error", () => undefined);
    socket.destroy();
  }

  private rejectPending(error: Error): void {
    for (const pending of this.pending.values()) {
      clearTimeout(pending.timer);
      pending.reject(error);
    }
    this.pending.clear();
  }

  private setStatus(
    state: ConnectionState,
    detail: string,
    endpoint?: string,
    serverVersion?: string,
    protocolVersion?: string
  ): void {
    this.onStatus({
      state,
      detail,
      endpoint: endpoint ?? this.runtime?.endpoint,
      serverVersion:
        serverVersion ??
        this.initialized?.serverVersion ??
        this.runtime?.serverVersion,
      protocolVersion:
        protocolVersion ?? this.initialized?.protocolVersion,
    });
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function describeRpcError(context: string, error: Error): string {
  if (error instanceof RpcRequestError && error.kind === "unsupported_version") {
    const rawSupported = error.data?.supportedVersions;
    const engineSupported = Array.isArray(rawSupported)
      ? rawSupported
          .filter((version): version is string => typeof version === "string")
          .join(", ")
      : "";
    return `${context}: incompatible protocol version (engine supports ${
      engineSupported || "none advertised"
    }; connector supports ${SUPPORTED_PROTOCOL_VERSIONS.join(", ")})`;
  }
  return `${context}: ${error.message}`;
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}
