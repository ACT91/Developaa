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
exports.defaultRuntimeFile = defaultRuntimeFile;
exports.runtimeFile = runtimeFile;
exports.readRuntimeInfo = readRuntimeInfo;
exports.runtimeDirectory = runtimeDirectory;
const fs = __importStar(require("fs"));
const os = __importStar(require("os"));
const path = __importStar(require("path"));
const vscode = __importStar(require("vscode"));
/**
 * Mirrors developaa-common::paths. Keep these paths in sync with the Rust
 * engine; the handshake file is the only discovery mechanism the extension
 * needs.
 */
function defaultRuntimeFile() {
    if (process.platform === "win32") {
        const local = process.env.LOCALAPPDATA;
        if (local) {
            return path.join(local, "Developaa", "runtime.json");
        }
        const profile = process.env.USERPROFILE;
        if (profile) {
            return path.join(profile, "AppData", "Local", "Developaa", "runtime.json");
        }
        return path.join(os.tmpdir(), "Developaa", "runtime.json");
    }
    const runtimeDir = process.env.XDG_RUNTIME_DIR;
    if (runtimeDir) {
        return path.join(runtimeDir, "developaa", "runtime.json");
    }
    const dataDir = process.env.XDG_DATA_HOME;
    if (dataDir) {
        return path.join(dataDir, "developaa", "runtime.json");
    }
    const home = process.env.HOME;
    if (home) {
        return path.join(home, ".local", "share", "developaa", "runtime.json");
    }
    return path.join(os.tmpdir(), "Developaa", "runtime.json");
}
function runtimeFile() {
    const configured = vscode.workspace
        .getConfiguration("developaa")
        .get("runtimeFile", "")
        .trim();
    return configured.length > 0 ? configured : defaultRuntimeFile();
}
function readRuntimeInfo(file = runtimeFile()) {
    try {
        const raw = fs.readFileSync(file, "utf8");
        const parsed = JSON.parse(raw);
        if (typeof parsed.endpoint !== "string" ||
            typeof parsed.token !== "string" ||
            typeof parsed.protocolVersion !== "string") {
            return undefined;
        }
        return parsed;
    }
    catch {
        return undefined;
    }
}
function runtimeDirectory() {
    return path.dirname(runtimeFile());
}
//# sourceMappingURL=runtime.js.map