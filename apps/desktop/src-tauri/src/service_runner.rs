//! Fixed-argument command construction for managed project tasks.
//!
//! Task ids come from the webview, but commands are always rebuilt from the
//! task catalog freshly discovered in the registered project root. No shell
//! string is assembled from user input: every program is a fixed executable
//! name and every argument is validated against a fixed allow-list or token
//! grammar before it is passed to `Command`.

use std::path::Path;

use developaa_environment::environment::{
    discover_tasks, is_valid_script_name, EnvironmentTask,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
}

pub(crate) fn resolve_task(root: &Path, task_id: &str) -> Result<EnvironmentTask, String> {
    if task_id.is_empty() || task_id.len() > 128 {
        return Err("That task is not defined by this project's manifests.".into());
    }
    discover_tasks(root)
        .into_iter()
        .find(|task| task.id == task_id)
        .ok_or_else(|| {
            "That task is not defined by this project's package.json or other supported manifests."
                .to_string()
        })
}

fn node_manager_command(manager: &str, target: &str, windows: bool) -> Result<CommandSpec, String> {
    if !matches!(manager, "npm" | "pnpm" | "yarn" | "bun") {
        return Err("Unsupported package manager.".into());
    }
    if !is_valid_script_name(target) {
        return Err("That script name contains unsupported characters.".into());
    }
    if windows {
        // Let cmd.exe resolve the manager through PATHEXT: pnpm and Yarn
        // install as .cmd shims, while Bun ships as a native bun.exe.
        Ok(CommandSpec {
            program: "cmd".into(),
            args: vec![
                "/C".into(),
                manager.to_string(),
                "run".into(),
                target.to_string(),
            ],
        })
    } else {
        Ok(CommandSpec {
            program: manager.to_string(),
            args: vec!["run".into(), target.to_string()],
        })
    }
}

fn valid_make_target(target: &str) -> bool {
    let mut chars = target.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    target.len() <= 64
        && (first.is_ascii_alphanumeric() || first == '_')
        && chars.all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.')
        })
}

fn valid_composer_script(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "_:-.".contains(character))
}

/// Build the fixed program/argument list for a discovered task. `windows`
/// selects the `.cmd`/Composer batch handling without relying on host `cfg`.
pub(crate) fn task_command_spec(
    task: &EnvironmentTask,
    windows: bool,
) -> Result<CommandSpec, String> {
    match task.runner.as_str() {
        manager @ ("npm" | "pnpm" | "yarn" | "bun") => {
            node_manager_command(manager, &task.target, windows)
        }
        "cargo" => {
            if !matches!(task.target.as_str(), "build" | "check" | "test" | "run") {
                return Err("Unsupported Cargo task.".into());
            }
            Ok(CommandSpec {
                program: "cargo".into(),
                args: vec![task.target.clone()],
            })
        }
        "go" => {
            let args: Vec<String> = match task.target.as_str() {
                "build" => vec!["build".into(), "./...".into()],
                "test" => vec!["test".into(), "./...".into()],
                "vet" => vec!["vet".into(), "./...".into()],
                "run" => vec!["run".into(), ".".into()],
                _ => return Err("Unsupported Go task.".into()),
            };
            Ok(CommandSpec {
                program: "go".into(),
                args,
            })
        }
        "make" => {
            if !valid_make_target(&task.target) {
                return Err("Unsupported Make target.".into());
            }
            Ok(CommandSpec {
                program: "make".into(),
                args: vec![task.target.clone()],
            })
        }
        "composer" => {
            if !valid_composer_script(&task.target) {
                return Err("Unsupported Composer script name.".into());
            }
            if windows {
                Ok(CommandSpec {
                    program: "cmd".into(),
                    args: vec![
                        "/C".into(),
                        "composer".into(),
                        "run-script".into(),
                        task.target.clone(),
                    ],
                })
            } else {
                Ok(CommandSpec {
                    program: "composer".into(),
                    args: vec!["run-script".into(), task.target.clone()],
                })
            }
        }
        _ => Err("Unsupported project task runner.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture_root() -> PathBuf {
        std::env::temp_dir().join(format!("developaa-runner-{}", uuid::Uuid::new_v4()))
    }

    fn task(runner: &str, target: &str) -> EnvironmentTask {
        EnvironmentTask {
            id: format!("{runner}:{target}"),
            label: format!("{runner} {target}"),
            command: format!("{runner} {target}"),
            source: "fixture".into(),
            runner: runner.into(),
            target: target.into(),
        }
    }

    #[test]
    fn builds_platform_commands_for_each_node_package_manager() {
        for manager in ["npm", "pnpm", "yarn", "bun"] {
            let item = task(manager, "dev");
            let windows = task_command_spec(&item, true).expect("windows spec");
            assert_eq!(windows.program, "cmd");
            assert_eq!(
                windows.args,
                vec![
                    "/C".to_string(),
                    manager.to_string(),
                    "run".to_string(),
                    "dev".to_string()
                ]
            );
            let unix = task_command_spec(&item, false).expect("unix spec");
            assert_eq!(unix.program, manager);
            assert_eq!(unix.args, vec!["run".to_string(), "dev".to_string()]);
        }
    }

    #[test]
    fn rejects_unsafe_node_script_names() {
        for name in ["dev && whoami", "-rf", "a/b", ""] {
            let item = task("pnpm", name);
            assert!(
                task_command_spec(&item, false).is_err(),
                "script name {name:?} must be rejected"
            );
        }
    }

    #[test]
    fn builds_fixed_commands_for_native_task_runners() {
        let cargo = task_command_spec(&task("cargo", "test"), true).expect("cargo");
        assert_eq!(cargo.program, "cargo");
        assert_eq!(cargo.args, vec!["test".to_string()]);
        assert!(task_command_spec(&task("cargo", "publish"), true).is_err());

        let go = task_command_spec(&task("go", "test"), false).expect("go");
        assert_eq!(go.program, "go");
        assert_eq!(go.args, vec!["test".to_string(), "./...".to_string()]);
        assert!(task_command_spec(&task("go", "generate"), false).is_err());

        let make = task_command_spec(&task("make", "build-all"), true).expect("make");
        assert_eq!(make.program, "make");
        assert_eq!(make.args, vec!["build-all".to_string()]);
        assert!(task_command_spec(&task("make", "../clean"), true).is_err());

        let composer = task_command_spec(&task("composer", "lint:fix"), true).expect("composer");
        assert_eq!(composer.program, "cmd");
        assert_eq!(
            composer.args,
            vec![
                "/C".to_string(),
                "composer".to_string(),
                "run-script".to_string(),
                "lint:fix".to_string()
            ]
        );
        let composer_unix =
            task_command_spec(&task("composer", "lint:fix"), false).expect("composer unix");
        assert_eq!(composer_unix.program, "composer");
        assert_eq!(
            composer_unix.args,
            vec!["run-script".to_string(), "lint:fix".to_string()]
        );
    }

    #[test]
    fn resolves_only_tasks_declared_by_the_project() {
        let root = fixture_root();
        std::fs::create_dir_all(&root).expect("fixture root");
        std::fs::write(
            root.join("package.json"),
            r#"{"scripts":{"dev":"node -e \"console.log('dev')\""}}"#,
        )
        .expect("package.json");
        std::fs::write(root.join("pnpm-lock.yaml"), "").expect("lockfile");

        let found = resolve_task(&root, "dev").expect("known task");
        assert_eq!(found.command, "pnpm run dev");
        assert!(resolve_task(&root, "dev;whoami").is_err());
        assert!(resolve_task(&root, "missing").is_err());

        std::fs::remove_dir_all(root).expect("remove fixture");
    }

    #[cfg(windows)]
    fn tool_available(name: &str, args: &[&str]) -> bool {
        std::process::Command::new("cmd")
            .args(["/C", name])
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    #[cfg(not(windows))]
    fn tool_available(name: &str, args: &[&str]) -> bool {
        std::process::Command::new(name)
            .args(args)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    fn executable_available(name: &str) -> bool {
        tool_available(name, &["--version"])
    }

    /// Launch smoke test against fake manager shims so every package manager
    /// path is exercised even when pnpm, Yarn, or Bun is not installed. The
    /// shim output proves the selected manager (never npm) was invoked with
    /// `run <script>`.
    #[test]
    fn launches_declared_script_through_selected_package_manager_shims() {
        let root = fixture_root();
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).expect("fixture bin");
        std::fs::write(root.join("package.json"), r#"{"scripts":{"smoke":"echo ok"}}"#)
            .expect("package.json");
        let mut expected = Vec::new();
        for manager in ["pnpm", "yarn", "bun"] {
            #[cfg(windows)]
            {
                let shim = bin.join(format!("{manager}.cmd"));
                std::fs::write(
                    &shim,
                    format!("@echo off\r\necho shim-{manager} %*\r\nexit /b 0\r\n"),
                )
                .expect("write shim");
            }
            #[cfg(not(windows))]
            {
                use std::os::unix::fs::PermissionsExt;
                let shim = bin.join(manager);
                std::fs::write(&shim, format!("#!/bin/sh\necho \"shim-{manager} $*\"\n"))
                    .expect("write shim");
                let mut permissions = std::fs::metadata(&shim).expect("shim metadata").permissions();
                permissions.set_mode(0o755);
                std::fs::set_permissions(&shim, permissions).expect("make shim executable");
            }
            expected.push(manager);
        }
        let path_var = match std::env::var_os("PATH") {
            Some(existing) => {
                let mut paths = vec![bin.clone()];
                paths.extend(std::env::split_paths(&existing));
                std::env::join_paths(paths).expect("join PATH")
            }
            None => bin.as_os_str().to_os_string(),
        };

        for manager in expected {
            let item = task(manager, "smoke");
            let spec = task_command_spec(&item, cfg!(windows)).expect("command spec");
            let output = std::process::Command::new(&spec.program)
                .args(&spec.args)
                .current_dir(&root)
                .env("PATH", &path_var)
                .output()
                .unwrap_or_else(|error| panic!("launch {manager} shim: {error}"));
            assert!(
                output.status.success(),
                "{manager} shim failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                stdout.contains(&format!("shim-{manager} run smoke")),
                "unexpected {manager} shim output: {stdout}"
            );
            assert!(
                !stdout.contains("shim-npm"),
                "{manager} must not invoke npm: {stdout}"
            );
        }
        std::fs::remove_dir_all(root).expect("remove fixture");
    }

    #[test]
    fn runs_a_real_cargo_check_task_when_cargo_is_available() {
        #[cfg(windows)]
        let available = std::process::Command::new("cargo")
            .arg("--version")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        #[cfg(not(windows))]
        let available = executable_available("cargo");
        if !available {
            eprintln!("cargo unavailable; skipping real Cargo task smoke");
            return;
        }

        let root = fixture_root();
        let src = root.join("src");
        std::fs::create_dir_all(&src).expect("cargo fixture src");
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"runner-smoke\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
        )
        .expect("Cargo.toml");
        std::fs::write(src.join("main.rs"), "fn main() { println!(\"cargo-smoke-ok\"); }\n")
            .expect("main.rs");
        let target_dir = root.join("target");
        let found = resolve_task(&root, "cargo:check").expect("cargo check task");
        assert_eq!(found.runner, "cargo");
        assert_eq!(found.target, "check");
        let spec = task_command_spec(&found, cfg!(windows)).expect("cargo command spec");
        let output = std::process::Command::new(&spec.program)
            .args(&spec.args)
            .current_dir(&root)
            .env("CARGO_TARGET_DIR", &target_dir)
            .output()
            .unwrap_or_else(|error| panic!("launch cargo check: {error}"));
        assert!(
            output.status.success(),
            "cargo check failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        std::fs::remove_dir_all(root).expect("remove cargo fixture");
    }

    /// Real launch smoke test: for every package manager installed on this
    /// machine, run a validated task through the same command spec used by
    /// the service runner. Missing managers are skipped; npm is always
    /// present in Node-based environments and is asserted when available.
    #[test]
    fn launches_declared_script_with_available_package_managers() {
        let root = fixture_root();
        std::fs::create_dir_all(&root).expect("fixture root");
        std::fs::write(
            root.join("package.json"),
            r#"{"name":"runner-smoke","private":true,"scripts":{"smoke":"node -e \"console.log('runner-smoke-ok')\""}}"#,
        )
        .expect("package.json");
        let mut exercised = Vec::new();
        for manager in ["npm", "pnpm", "yarn", "bun"] {
            if !executable_available(manager) {
                continue;
            }
            let task = EnvironmentTask {
                id: "smoke".into(),
                label: "smoke".into(),
                command: format!("{manager} run smoke"),
                source: "package.json".into(),
                runner: manager.into(),
                target: "smoke".into(),
            };
            let spec = task_command_spec(&task, cfg!(windows)).expect("command spec");
            let output = std::process::Command::new(&spec.program)
                .args(&spec.args)
                .current_dir(&root)
                .output()
                .unwrap_or_else(|error| panic!("launch {manager}: {error}"));
            assert!(
                output.status.success(),
                "{manager} smoke script failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                stdout.contains("runner-smoke-ok"),
                "{manager} output did not contain marker: {stdout}"
            );
            exercised.push(manager);
        }
        std::fs::remove_dir_all(root).expect("remove fixture");
        if exercised.is_empty() {
            eprintln!("no Node package manager available; command construction tests still ran");
        } else {
            eprintln!(
                "real Node package manager smoke exercised: {}",
                exercised.join(", ")
            );
        }
    }

    /// Real launch smoke test for the non-Node manifest adapters. Discovery
    /// and task-id resolution always run against the fixture; each installed
    /// toolchain is launched through the same fixed command spec the service
    /// runner uses and must print its own marker. Missing tools are skipped.
    #[test]
    fn runs_real_go_make_and_composer_tasks_when_available() {
        let root = fixture_root();
        std::fs::create_dir_all(&root).expect("fixture root");
        std::fs::write(
            root.join("go.mod"),
            "module developaa-runner-smoke\n\ngo 1.22\n",
        )
        .expect("go.mod");
        std::fs::write(
            root.join("main.go"),
            "package main\n\nimport \"fmt\"\n\nfunc main() {\n    fmt.Println(\"runner-go-ok\")\n}\n",
        )
        .expect("main.go");
        std::fs::write(
            root.join("Makefile"),
            if cfg!(windows) {
                "smoke:\r\n\t@echo runner-make-ok\r\n"
            } else {
                "smoke:\n\t@echo runner-make-ok\n"
            },
        )
        .expect("Makefile");
        std::fs::write(
            root.join("composer.json"),
            r#"{"name":"developaa/runner-smoke","scripts":{"smoke":"php smoke.php"}}"#,
        )
        .expect("composer.json");
        std::fs::write(
            root.join("smoke.php"),
            "<?php echo \"runner-composer-ok\\n\";",
        )
        .expect("smoke.php");

        let mut exercised = Vec::new();

        if tool_available("go", &["version"]) {
            let found = resolve_task(&root, "go:run").expect("go run task");
            assert_eq!((found.runner.as_str(), found.target.as_str()), ("go", "run"));
            let spec = task_command_spec(&found, cfg!(windows)).expect("go command spec");
            let output = std::process::Command::new(&spec.program)
                .args(&spec.args)
                .current_dir(&root)
                .env("GOCACHE", root.join(".gocache"))
                .env("GOTOOLCHAIN", "local")
                .output()
                .unwrap_or_else(|error| panic!("launch go run: {error}"));
            assert!(
                output.status.success(),
                "go run failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                stdout.contains("runner-go-ok"),
                "unexpected go output: {stdout}"
            );
            exercised.push("go");
        } else {
            eprintln!("go unavailable; skipping real Go task smoke");
        }

        if tool_available("make", &["--version"]) {
            let found = resolve_task(&root, "make:smoke").expect("make task");
            assert_eq!((found.runner.as_str(), found.target.as_str()), ("make", "smoke"));
            let spec = task_command_spec(&found, cfg!(windows)).expect("make command spec");
            let output = std::process::Command::new(&spec.program)
                .args(&spec.args)
                .current_dir(&root)
                .output()
                .unwrap_or_else(|error| panic!("launch make smoke: {error}"));
            assert!(
                output.status.success(),
                "make smoke failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                stdout.contains("runner-make-ok"),
                "unexpected make output: {stdout}"
            );
            exercised.push("make");
        } else {
            eprintln!("make unavailable; skipping real Make task smoke");
        }

        if tool_available("composer", &["--version"]) {
            let found = resolve_task(&root, "composer:smoke").expect("composer task");
            assert_eq!(
                (found.runner.as_str(), found.target.as_str()),
                ("composer", "smoke")
            );
            let spec = task_command_spec(&found, cfg!(windows)).expect("composer command spec");
            let output = std::process::Command::new(&spec.program)
                .args(&spec.args)
                .current_dir(&root)
                .output()
                .unwrap_or_else(|error| panic!("launch composer smoke: {error}"));
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                output.status.success(),
                "composer smoke failed: stdout={stdout} stderr={stderr}"
            );
            let combined = format!("{stdout}{stderr}");
            assert!(
                combined.contains("runner-composer-ok"),
                "unexpected composer output: {combined}"
            );
            exercised.push("composer");
        } else {
            eprintln!("composer unavailable; skipping real Composer task smoke");
        }

        std::fs::remove_dir_all(root).expect("remove fixture");
        if exercised.is_empty() {
            eprintln!("no Go/Make/Composer toolchain available; command construction tests still ran");
        } else {
            eprintln!("real native task smoke exercised: {}", exercised.join(", "));
        }
    }
}
