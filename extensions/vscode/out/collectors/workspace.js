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
exports.primaryWorkspace = primaryWorkspace;
exports.detectMetadata = detectMetadata;
const fs = __importStar(require("fs"));
const path = __importStar(require("path"));
const vscode = __importStar(require("vscode"));
const util_1 = require("../util");
function primaryWorkspace() {
    const folder = vscode.workspace.workspaceFolders?.[0];
    if (!folder) {
        return undefined;
    }
    const root = folder.uri.fsPath;
    const detected = detectMetadata(root);
    return {
        id: (0, util_1.workspaceIdFor)(root),
        root,
        folder,
        language: detected.language,
        framework: detected.framework,
    };
}
/**
 * Lightweight manifest inspection. Only metadata and dependency names are
 * read; source files are never opened by the extension for analysis.
 */
function detectMetadata(root) {
    const packageJson = path.join(root, "package.json");
    if (isFile(packageJson)) {
        try {
            const manifest = JSON.parse(fs.readFileSync(packageJson, "utf8"));
            const dependencies = {
                ...(manifest.dependencies ?? {}),
                ...(manifest.devDependencies ?? {}),
            };
            const has = (name) => Object.prototype.hasOwnProperty.call(dependencies, name);
            let framework;
            if (has("next")) {
                framework = "Next.js";
            }
            else if (has("nuxt")) {
                framework = "Nuxt";
            }
            else if (has("svelte")) {
                framework = "Svelte";
            }
            else if (has("vue")) {
                framework = "Vue";
            }
            else if (has("@angular/core")) {
                framework = "Angular";
            }
            else if (has("react")) {
                framework = "React";
            }
            else if (has("astro")) {
                framework = "Astro";
            }
            else if (has("electron")) {
                framework = "Electron";
            }
            else if (has("react-native")) {
                framework = "React Native";
            }
            const typescript = has("typescript") || isFile(path.join(root, "tsconfig.json"));
            return {
                language: typescript ? "TypeScript" : "JavaScript",
                framework,
            };
        }
        catch {
            return { language: "JavaScript" };
        }
    }
    if (isFile(path.join(root, "Cargo.toml"))) {
        return { language: "Rust" };
    }
    if (isFile(path.join(root, "pyproject.toml")) ||
        isFile(path.join(root, "requirements.txt")) ||
        isFile(path.join(root, "Pipfile"))) {
        return { language: "Python" };
    }
    if (isFile(path.join(root, "go.mod"))) {
        return { language: "Go" };
    }
    if (isFile(path.join(root, "pom.xml"))) {
        return { language: "Java", framework: "Maven" };
    }
    if (isFile(path.join(root, "build.gradle")) ||
        isFile(path.join(root, "build.gradle.kts"))) {
        return {
            language: isFile(path.join(root, "build.gradle.kts")) ? "Kotlin" : "Java",
            framework: "Gradle",
        };
    }
    if (isFile(path.join(root, "composer.json"))) {
        return { language: "PHP" };
    }
    if (isFile(path.join(root, "Gemfile"))) {
        return { language: "Ruby" };
    }
    return {};
}
function isFile(file) {
    try {
        return fs.statSync(file).isFile();
    }
    catch {
        return false;
    }
}
//# sourceMappingURL=workspace.js.map