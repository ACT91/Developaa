import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";

import { workspaceIdFor } from "../util";

export interface WorkspaceContext {
  id: string;
  root: string;
  folder: vscode.WorkspaceFolder;
  language?: string;
  framework?: string;
}

export interface DetectedMetadata {
  language?: string;
  framework?: string;
}

export function primaryWorkspace(): WorkspaceContext | undefined {
  const folder = vscode.workspace.workspaceFolders?.[0];
  if (!folder) {
    return undefined;
  }
  const root = folder.uri.fsPath;
  const detected = detectMetadata(root);
  return {
    id: workspaceIdFor(root),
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
export function detectMetadata(root: string): DetectedMetadata {
  const packageJson = path.join(root, "package.json");
  if (isFile(packageJson)) {
    try {
      const manifest = JSON.parse(fs.readFileSync(packageJson, "utf8")) as {
        dependencies?: Record<string, string>;
        devDependencies?: Record<string, string>;
      };
      const dependencies = {
        ...(manifest.dependencies ?? {}),
        ...(manifest.devDependencies ?? {}),
      };
      const has = (name: string) => Object.prototype.hasOwnProperty.call(dependencies, name);

      let framework: string | undefined;
      if (has("next")) {
        framework = "Next.js";
      } else if (has("nuxt")) {
        framework = "Nuxt";
      } else if (has("svelte")) {
        framework = "Svelte";
      } else if (has("vue")) {
        framework = "Vue";
      } else if (has("@angular/core")) {
        framework = "Angular";
      } else if (has("astro")) {
        framework = "Astro";
      } else if (has("react-native")) {
        framework = "React Native";
      } else if (has("electron")) {
        framework = "Electron";
      } else if (has("react")) {
        framework = "React";
      }

      const typescript =
        has("typescript") || isFile(path.join(root, "tsconfig.json"));
      return {
        language: typescript ? "TypeScript" : "JavaScript",
        framework,
      };
    } catch {
      return { language: "JavaScript" };
    }
  }

  if (isFile(path.join(root, "Cargo.toml"))) {
    return { language: "Rust" };
  }
  if (
    isFile(path.join(root, "pyproject.toml")) ||
    isFile(path.join(root, "requirements.txt")) ||
    isFile(path.join(root, "Pipfile"))
  ) {
    return { language: "Python" };
  }
  if (isFile(path.join(root, "go.mod"))) {
    return { language: "Go" };
  }
  if (isFile(path.join(root, "pom.xml"))) {
    return { language: "Java", framework: "Maven" };
  }
  if (
    isFile(path.join(root, "build.gradle")) ||
    isFile(path.join(root, "build.gradle.kts"))
  ) {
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

function isFile(file: string): boolean {
  try {
    return fs.statSync(file).isFile();
  } catch {
    return false;
  }
}
