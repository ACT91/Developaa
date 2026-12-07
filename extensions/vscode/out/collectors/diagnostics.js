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
exports.collectDiagnostics = collectDiagnostics;
const path = __importStar(require("path"));
const vscode = __importStar(require("vscode"));
const util_1 = require("../util");
const SEVERITY_RANK = {
    error: 0,
    warning: 1,
    information: 2,
    hint: 3,
};
function collectDiagnostics(root, maxDiagnostics) {
    const items = [];
    for (const [uri, diagnostics] of vscode.languages.getDiagnostics()) {
        if (uri.scheme !== "file" || !isInside(root, uri.fsPath)) {
            continue;
        }
        const file = (0, util_1.toRelative)(root, uri.fsPath);
        if (!file) {
            continue;
        }
        for (const diagnostic of diagnostics) {
            const message = diagnostic.message.trim();
            if (!message) {
                continue;
            }
            items.push({
                file: (0, util_1.clampString)(file, 1_024),
                severity: mapSeverity(diagnostic.severity),
                code: diagnostic.code === undefined ? undefined : codeToString(diagnostic.code),
                source: diagnostic.source
                    ? (0, util_1.clampString)(diagnostic.source, 200)
                    : undefined,
                message: (0, util_1.clampString)(message, 2_000),
                line: Math.max(1, diagnostic.range.start.line + 1),
                column: Math.max(1, diagnostic.range.start.character + 1),
            });
        }
    }
    items.sort((left, right) => {
        const severity = SEVERITY_RANK[left.severity] - SEVERITY_RANK[right.severity];
        return (severity ||
            left.file.localeCompare(right.file) ||
            left.line - right.line ||
            left.column - right.column);
    });
    return items.slice(0, Math.max(1, maxDiagnostics));
}
function mapSeverity(severity) {
    switch (severity) {
        case vscode.DiagnosticSeverity.Error:
            return "error";
        case vscode.DiagnosticSeverity.Warning:
            return "warning";
        case vscode.DiagnosticSeverity.Information:
            return "information";
        default:
            return "hint";
    }
}
function codeToString(code) {
    const value = typeof code === "object" ? code.value : code;
    if (value === undefined || value === null) {
        return undefined;
    }
    return (0, util_1.clampString)(String(value), 200);
}
function isInside(root, file) {
    const normalize = (value) => process.platform === "win32" ? value.toLowerCase() : value;
    const relative = path.relative(normalize(root), normalize(file));
    return (relative.length > 0 &&
        !relative.startsWith("..") &&
        !path.isAbsolute(relative));
}
//# sourceMappingURL=diagnostics.js.map