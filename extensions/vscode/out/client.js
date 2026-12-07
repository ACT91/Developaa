"use strict";
var __createBinding = (this && this.__createBinding) || (Object.create ? (function(o, m, k, k2) {
    if (k2 === undefined) k2 = k;
    var desc = Object.getOwnPropertyDescriptor(m, k);
    if (!desc || ("get" in desc ? !m.__esModule : desc.writable || desc.configurable)) {
      desc = { enumerable: true, get: function() { return m[k]; } };
    }
    Object.defineProperty(o, k2, desc);
}) : (function(o, m, k, k2) {
    if (k2 === undefined) k2 = k;
    o[k2] = m[k];
}));
var __setModuleDefault = (this && this.__setModuleDefault) || (Object.create ? (function(o, v) {
    Object.defineProperty(o, "default", { enumerable: true, value: v });
}) : function(o, v) {
    o["default"] = v;
});
var __importStar = (this && this.__importStar) || (function () {
    var ownKeys = function(o) {
        ownKeys = Object.getOwnPropertyNames || function (o) {
            var ar = [];
            for (var k in o) if (Object.prototype.hasOwnProperty.call(o, k)) ar[ar.length] = k;
            return ar;
        };
        return ownKeys(o);
    };
    return function (mod) {
        if (mod && mod.__esModule) return mod;
        var result = {};
        if (mod != null) for (var k = ownKeys(mod), i = 0; i < k.length; i++) if (k[i] !== "default") __createBinding(result, mod, k[i]);
        __setModuleDefault(result, mod);
        return result;
    };
})();
Object.defineProperty(exports, "__esModule", { value: true });
exports.DevelopaaClient = void 0;
const net = __importStar(require("net"));
const runtime_1 = require("./runtime");
const types_1 = require("./types");
const util_1 = require("./util");
class DevelopaaClient {
    log;
    onStatus;
    socket;
    buffer = "";
    pending = new Map();
    nextId = 1;
    retryTimer;
    pingTimer;
    stopped = true;
    connecting = false;
    connected = false;
    retryDelayMs = 2_000;
    runtime;
    constructor(log, onStatus) {
        this.log = log;
        this.onStatus = onStatus;
    }
    get isConnected() {
        return (this.connected &&
            this.socket !== undefined &&
            !this.socket.destroyed);
    }
    get endpoint() {
        return this.runtime?.endpoint;
    }
    get connectedServerVersion() {
        return this.runtime?.serverVersion;
    }
    get runtimeFilePath() {
        return (0, runtime_1.runtimeFile)();
    }
    start() {
        if (!this.stopped) {
            return;
        }
        this.stopped = false;
        this.retryDelayMs = 2_000;
        this.connect();
    }
    stop() {
        this.stopped = true;
        this.clearRetry();
        this.clearPing();
        this.destroySocket();
        this.rejectPending(new Error("Developaa connection stopped"));
        this.setStatus("disabled", "Disconnected");
    }
    reconnect() {
        this.stopped = false;
        this.retryDelayMs = 2_000;
        this.clearRetry();
        this.clearPing();
        this.destroySocket();
        this.connect();
    }
    async request(method, params, timeoutMs = 8_000) {
        if (!this.isConnected) {
            throw new Error("Not connected to Developaa");
        }
        const id = this.nextId++;
        const response = new Promise((resolve, reject) => {
            const timer = setTimeout(() => {
                this.pending.delete(id);
                reject(new Error(`Developaa request timed out: ${method}`));
            }, timeoutMs);
            this.pending.set(id, {
                resolve: (value) => resolve(value),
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
    notify(method, params) {
        if (!this.isConnected) {
            return;
        }
        this.write({
            jsonrpc: "2.0",
            method,
            params: params ?? {},
        });
    }
    connect() {
        if (this.stopped || this.connecting) {
            return;
        }
        const runtime = (0, runtime_1.readRuntimeInfo)();
        if (!runtime) {
            this.setStatus("waiting", "Waiting for Developaa Desktop to start");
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
        socket.on("data", (chunk) => this.onData(chunk));
        socket.on("error", (error) => {
            this.connecting = false;
            this.log(`Connection error: ${(0, util_1.errorMessage)(error)}`);
            if (!settled) {
                this.setStatus("waiting", "Developaa Desktop is not accepting connections yet", runtime.endpoint);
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
                this.setStatus("waiting", wasConnected
                    ? "Disconnected from Developaa Desktop"
                    : "Waiting for Developaa Desktop", runtime.endpoint);
                this.scheduleRetry(this.retryDelayMs);
                this.retryDelayMs = Math.min(this.retryDelayMs + 1_000, 10_000);
            }
        });
    }
    sendInitialize(runtime) {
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
                this.setStatus("connected", "Connected", runtime.endpoint, runtime.serverVersion);
                this.startPing();
                this.log(`Handshake complete (protocol ${runtime.protocolVersion}, server ${runtime.serverVersion})`);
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
                protocolVersion: types_1.PROTOCOL_VERSION,
                client: {
                    name: "Visual Studio Code",
                    version: "0.1.0",
                    kind: "ide",
                },
            },
        });
    }
    onData(chunk) {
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
    handleFrame(frame) {
        let message;
        try {
            message = JSON.parse(frame);
        }
        catch (error) {
            this.log(`Ignoring malformed server frame: ${(0, util_1.errorMessage)(error)}`);
            return;
        }
        if ("id" in message && message.id !== null && message.id !== undefined) {
            const pending = this.pending.get(Number(message.id));
            if (!pending) {
                return;
            }
            this.pending.delete(Number(message.id));
            clearTimeout(pending.timer);
            const response = message;
            if (response.error) {
                pending.reject(new Error(`${response.error.message} (${response.error.code})`));
            }
            else {
                pending.resolve(response.result);
            }
            return;
        }
        const notification = message;
        if (notification.method === "project/updated") {
            this.log("Desktop updated project analysis");
        }
        else if (notification.method === "projects/changed") {
            this.log("Desktop project list changed");
        }
    }
    startPing() {
        this.clearPing();
        this.pingTimer = setInterval(() => {
            this.request("ping", {}, 5_000).catch(() => {
                // A failed ping is handled by the socket close event.
            });
        }, 30_000);
    }
    clearPing() {
        if (this.pingTimer) {
            clearInterval(this.pingTimer);
            this.pingTimer = undefined;
        }
    }
    scheduleRetry(delayMs) {
        if (this.stopped || this.retryTimer) {
            return;
        }
        this.retryTimer = setTimeout(() => {
            this.retryTimer = undefined;
            this.connect();
        }, delayMs);
    }
    clearRetry() {
        if (this.retryTimer) {
            clearTimeout(this.retryTimer);
            this.retryTimer = undefined;
        }
    }
    write(value) {
        if (!this.socket || this.socket.destroyed) {
            return;
        }
        this.socket.write(`${JSON.stringify(value)}\n`);
    }
    destroySocket() {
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
    rejectPending(error) {
        for (const pending of this.pending.values()) {
            clearTimeout(pending.timer);
            pending.reject(error);
        }
        this.pending.clear();
    }
    setStatus(state, detail, endpoint, serverVersion) {
        this.onStatus({
            state,
            detail,
            endpoint: endpoint ?? this.runtime?.endpoint,
            serverVersion: serverVersion ?? this.runtime?.serverVersion,
        });
    }
}
exports.DevelopaaClient = DevelopaaClient;
//# sourceMappingURL=client.js.map