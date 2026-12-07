use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedProject {
    pub language: String,
    pub framework: Option<String>,
    pub package_manager: Option<String>,
}

impl Default for DetectedProject {
    fn default() -> Self {
        Self {
            language: "Unknown".to_string(),
            framework: None,
            package_manager: None,
        }
    }
}

/// Detect project metadata from small manifest files. This never reads source
/// files and is intentionally cheap enough to run whenever a workspace is
/// registered.
pub fn detect_project(root: &Path) -> DetectedProject {
    if let Some(detected) = detect_node(root) {
        return detected;
    }
    if root.join("Cargo.toml").exists() {
        return detect_rust(root);
    }
    if root.join("pyproject.toml").exists()
        || root.join("requirements.txt").exists()
        || root.join("Pipfile").exists()
    {
        return detect_python(root);
    }
    if root.join("go.mod").exists() {
        return DetectedProject {
            language: "Go".to_string(),
            framework: None,
            package_manager: Some("go modules".to_string()),
        };
    }
    if root.join("pom.xml").exists() {
        return DetectedProject {
            language: "Java".to_string(),
            framework: Some("Maven".to_string()),
            package_manager: Some("Maven".to_string()),
        };
    }
    if root.join("build.gradle").exists() || root.join("build.gradle.kts").exists() {
        let kotlin = root.join("build.gradle.kts").exists();
        return DetectedProject {
            language: if kotlin { "Kotlin" } else { "Java" }.to_string(),
            framework: None,
            package_manager: Some("Gradle".to_string()),
        };
    }
    if let Some(csproj) = first_with_extension(root, "csproj") {
        return DetectedProject {
            language: "C#".to_string(),
            framework: Some(
                if csproj.contains("Web") {
                    "ASP.NET"
                } else {
                    ".NET"
                }
                .to_string(),
            ),
            package_manager: Some("NuGet".to_string()),
        };
    }
    if root.join("composer.json").exists() {
        return DetectedProject {
            language: "PHP".to_string(),
            framework: Some("Composer".to_string()),
            package_manager: Some("Composer".to_string()),
        };
    }
    if root.join("Gemfile").exists() {
        return DetectedProject {
            language: "Ruby".to_string(),
            framework: Some("Bundler".to_string()),
            package_manager: Some("Bundler".to_string()),
        };
    }
    if root.join("mix.exs").exists() {
        return DetectedProject {
            language: "Elixir".to_string(),
            framework: Some("Mix".to_string()),
            package_manager: Some("Mix".to_string()),
        };
    }
    if root.join("Package.swift").exists() {
        return DetectedProject {
            language: "Swift".to_string(),
            framework: Some("SwiftPM".to_string()),
            package_manager: Some("SwiftPM".to_string()),
        };
    }
    if root.join("CMakeLists.txt").exists() {
        return DetectedProject {
            language: "C/C++".to_string(),
            framework: Some("CMake".to_string()),
            package_manager: Some("CMake".to_string()),
        };
    }

    DetectedProject::default()
}

fn detect_node(root: &Path) -> Option<DetectedProject> {
    let manifest = root.join("package.json");
    if !manifest.exists() {
        return None;
    }

    let text = read_limited(&manifest)?;
    let manifest: serde_json::Value = serde_json::from_str(&text).ok()?;
    let dependencies = manifest
        .get("dependencies")
        .and_then(serde_json::Value::as_object);
    let dev_dependencies = manifest
        .get("devDependencies")
        .and_then(serde_json::Value::as_object);

    let has = |name: &str| {
        dependencies.is_some_and(|map| map.contains_key(name))
            || dev_dependencies.is_some_and(|map| map.contains_key(name))
    };

    let framework = if has("next") {
        Some("Next.js")
    } else if has("nuxt") {
        Some("Nuxt")
    } else if has("svelte") {
        Some("Svelte")
    } else if has("vue") {
        Some("Vue")
    } else if has("@angular/core") {
        Some("Angular")
    } else if has("react") {
        Some("React")
    } else if has("astro") {
        Some("Astro")
    } else if has("electron") {
        Some("Electron")
    } else if has("react-native") {
        Some("React Native")
    } else if has("express") {
        Some("Express")
    } else if has("@nestjs/core") {
        Some("NestJS")
    } else {
        None
    };

    let typescript = has("typescript") || root.join("tsconfig.json").exists();
    let package_manager = if root.join("pnpm-lock.yaml").exists() {
        Some("pnpm")
    } else if root.join("yarn.lock").exists() {
        Some("yarn")
    } else if root.join("bun.lockb").exists() || root.join("bun.lock").exists() {
        Some("bun")
    } else {
        Some("npm")
    };

    Some(DetectedProject {
        language: if typescript {
            "TypeScript"
        } else {
            "JavaScript"
        }
        .to_string(),
        framework: framework.map(str::to_string),
        package_manager: package_manager.map(str::to_string),
    })
}

fn detect_rust(root: &Path) -> DetectedProject {
    let text = read_limited(&root.join("Cargo.toml")).unwrap_or_default();
    let framework = if text.contains("tauri") {
        Some("Tauri")
    } else if text.contains("leptos") {
        Some("Leptos")
    } else if text.contains("yew") {
        Some("Yew")
    } else if text.contains("axum") {
        Some("Axum")
    } else if text.contains("actix-web") {
        Some("Actix")
    } else if text.contains("rocket") {
        Some("Rocket")
    } else {
        None
    };

    DetectedProject {
        language: "Rust".to_string(),
        framework: framework.map(str::to_string),
        package_manager: Some("Cargo".to_string()),
    }
}

fn detect_python(root: &Path) -> DetectedProject {
    let mut text = String::new();
    for file in ["pyproject.toml", "requirements.txt", "Pipfile"] {
        if let Some(contents) = read_limited(&root.join(file)) {
            text.push_str(&contents.to_lowercase());
            text.push('\n');
        }
    }

    let framework = if text.contains("fastapi") {
        Some("FastAPI")
    } else if text.contains("django") {
        Some("Django")
    } else if text.contains("flask") {
        Some("Flask")
    } else {
        None
    };

    DetectedProject {
        language: "Python".to_string(),
        framework: framework.map(str::to_string),
        package_manager: Some(
            if root.join("poetry.lock").exists() {
                "Poetry"
            } else {
                "pip"
            }
            .to_string(),
        ),
    }
}

fn first_with_extension(root: &Path, extension: &str) -> Option<String> {
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) == Some(extension) {
            return path
                .file_name()
                .map(|value| value.to_string_lossy().to_string());
        }
    }
    None
}

fn read_limited(path: &Path) -> Option<String> {
    let metadata = fs::metadata(path).ok()?;
    if metadata.len() > 512 * 1024 {
        return None;
    }
    fs::read_to_string(path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_next_typescript_project() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("package.json"),
            r#"{"dependencies":{"next":"14.0.0","react":"18.0.0"},"devDependencies":{"typescript":"5.0.0"}}"#,
        )
        .expect("write package.json");
        std::fs::write(directory.path().join("pnpm-lock.yaml"), "").expect("write lockfile");

        let detected = detect_project(directory.path());
        assert_eq!(detected.language, "TypeScript");
        assert_eq!(detected.framework.as_deref(), Some("Next.js"));
        assert_eq!(detected.package_manager.as_deref(), Some("pnpm"));
    }

    #[test]
    fn detects_cargo_project() {
        let directory = tempfile::tempdir().expect("temp dir");
        std::fs::write(
            directory.path().join("Cargo.toml"),
            "[package]\nname = \"demo\"\n\n[dependencies]\ntauri = \"2\"\n",
        )
        .expect("write Cargo.toml");

        let detected = detect_project(directory.path());
        assert_eq!(detected.language, "Rust");
        assert_eq!(detected.framework.as_deref(), Some("Tauri"));
    }
}
