import * as net from "net";

import { readRuntimeInfo, runtimeFile } from "./runtime";
import {
  PROTOCOL_VERSION,
  RpcNotification,
  RpcResponse,
  RuntimeInfo,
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
}

interface PendingRequest {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
  timer: NodeJS.Timeout;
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
  private retryDelayMs = 2_000;
  private runtime?: RuntimeInfo;

  constructor(
    private readonly log: (line: string) => void,
    private readonly onStatus: (status: ConnectionStatus) => void
  ) {}

  get isConnected(): boolean {
    return (
      this.connected &&
      this.socket !== undefined &&
      !this.socket.destroyed
    );
  }

  get endpoint(): string | undefined {
    return this.runtime?.endpoint;
  }

  get connectedServerVersion(): string | undefined {
    return this.runtime?.serverVersion;
  }

  get runtimeFilePath(): string {
    return runtimeFile();
  }

  start(): void {
    if (!this.stopped) {
      return;
    }
    this.stopped = false;
    this.retryDelayMs = 2_000;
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
    this.retryDelayMs = 2_000;
    this.clearRetry();
    this.clearPing();
    this.destroySocket();
    this.connect();
  }

  async request<T>(
    method: string,
    params: unknown,
    timeoutMs = 8_000
  ): Promise<T> {
    if (!this.isConnected) {
      throw new Error("Not connected to Developaa");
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

    this.write({
      jsonrpc: "2.0",
      id,
      method,
      params: params ?? {},
    });

    return response;
  }

  notify(method: string, params: unknown): void {
    if (!this.isConnected) {
      return;
    }
    this.write({
      jsonrpc: "2.0",
      method,
      params: params ?? {},
    });
  }

  private connect(): void {
    if (this.stopped || this.connecting) {
      return;
    }

    const runtime = readRuntimeInfo();
    if (!runtime) {
      this.setStatus(
        "waiting",
        "Waiting for Developaa Desktop to start"
      );
      this.scheduleRetry(3_000);
      return;
    }

    this.runtime = runtime;
    this.connecting = true;
    this.setStatus("connecting", "Connecting…", runtime.endpoint);

    let settled = false;
    const socket = net.createConnection({ path: runtime.endpoint });
    this.socket = socket;
    socket.setNoDelay(true);

    socket.once("connect", () => {
      settled = true;
      this.connecting = false;
      this.log(`Connected to ${runtime.endpoint}`);
      this.sendInitialize(runtime);
    });

    socket.on("data", (chunk: Buffer) => this.onData(chunk));

    socket.on("error", (error) => {
      this.connecting = false;
      this.log(`Connection error: ${errorMessage(error)}`);
      if (!settled) {
        this.setStatus(
          "waiting",
          "Developaa Desktop is not accepting connections yet",
          runtime.endpoint
        );
      }
    });

    socket.on("close", () => {
      const wasConnected = this.connected;
      this.connected = false;
      this.connecting = false;
      this.clearPing();
      this.rejectPending(new Error("Developaa connection closed"));
      if (this.socket === socket) {
        this.socket = undefined;
      }
      if (!this.stopped) {
        this.setStatus(
          "waiting",
          wasConnected
            ? "Disconnected from Developaa Desktop"
            : "Waiting for Developaa Desktop",
          runtime.endpoint
        );
        this.scheduleRetry(this.retryDelayMs);
        this.retryDelayMs = Math.min(this.retryDelayMs + 1_000, 10_000);
      }
    });
  }

  private sendInitialize(runtime: RuntimeInfo): void {
    const id = this.nextId++;
    const timer = setTimeout(() => {
      this.pending.delete(id);
      this.log("Developaa handshake timed out");
      this.destroySocket();
    }, 8_000);

    this.pending.set(id, {
      resolve: () => {
        this.connected = true;
        this.retryDelayMs = 2_000;
        this.setStatus(
          "connected",
          "Connected",
          runtime.endpoint,
          runtime.serverVersion
        );
        this.startPing();
        this.log(
          `Handshake complete (protocol ${runtime.protocolVersion}, server ${runtime.serverVersion})`
        );
      },
      reject: (error) => {
        this.connected = false;
        this.log(`Handshake rejected: ${error.message}`);
        this.setStatus("error", error.message, runtime.endpoint);
        this.destroySocket();
        if (!this.stopped) {
          this.scheduleRetry(5_000);
        }
      },
      timer,
    });

    this.write({
      jsonrpc: "2.0",
      id,
      method: "initialize",
      params: {
        token: runtime.token,
        protocolVersion: PROTOCOL_VERSION,
        client: {
          name: "Visual Studio Code",
          version: "0.1.0",
          kind: "ide",
        },
      },
    });
  }

  private onData(chunk: Buffer): void {
    this.buffer += chunk.toString("utf8");
    if (this.buffer.length > 16 * 1024 * 1024) {
      this.log("Dropping oversized server frame");
      this.destroySocket();
      return;
    }

    let newline = this.buffer.indexOf("\n");
    while (newline >= 0) {
      const frame = this.buffer.slice(0, newline).trim();
      this.buffer = this.buffer.slice(newline + 1);
      if (frame.length > 0) {
        this.handleFrame(frame);
      }
      newline = this.buffer.indexOf("\n");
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

    if ("id" in message && message.id !== null && message.id !== undefined) {
      const pending = this.pending.get(Number(message.id));
      if (!pending) {
        return;
      }
      this.pending.delete(Number(message.id));
      clearTimeout(pending.timer);
      const response = message as RpcResponse;
      if (response.error) {
        pending.reject(
          new Error(`${response.error.message} (${response.error.code})`)
        );
      } else {
        pending.resolve(response.result);
      }
      return;
    }

    const notification = message as RpcNotification;
    if (notification.method === "project/updated") {
      this.log("Desktop updated project analysis");
    } else if (notification.method === "projects/changed") {
      this.log("Desktop project list changed");
    }
  }

  private startPing(): void {
    this.clearPing();
    this.pingTimer = setInterval(() => {
      this.request("ping", {}, 5_000).catch(() => {
        // A failed ping is handled by the socket close event.
      });
    }, 30_000);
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

  private clearRetry(): void {
    if (this.retryTimer) {
      clearTimeout(this.retryTimer);
      this.retryTimer = undefined;
    }
  }

  private write(value: unknown): void {
    if (!this.socket || this.socket.destroyed) {
      return;
    }
    this.socket.write(`${JSON.stringify(value)}\n`);
  }

  private destroySocket(): void {
    const socket = this.socket;
    this.socket = undefined;
    this.buffer = "";
    this.connected = false;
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
    serverVersion?: string
  ): void {
    this.onStatus({
      state,
      detail,
      endpoint: endpoint ?? this.runtime?.endpoint,
      serverVersion: serverVersion ?? this.runtime?.serverVersion,
    });
  }
}
