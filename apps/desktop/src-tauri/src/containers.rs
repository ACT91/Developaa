use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::Serialize;

const CONTAINER_INSPECT_TIMEOUT: Duration = Duration::from_secs(10);
const CONTAINER_ACTION_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_CONTAINERS: usize = 100;
const MAX_CONTAINER_STDOUT_BYTES: usize = 1024 * 1024;
const MAX_CONTAINER_STDERR_BYTES: usize = 16 * 1024;
const MAX_CONTAINER_ACTION_STDOUT_BYTES: usize = 16 * 1024;
const MAX_CONTAINER_ACTION_STDERR_BYTES: usize = 8 * 1024;
const MAX_FIELD_CHARS: usize = 512;
const MIN_CONTAINER_ID_CHARS: usize = 12;
const MAX_CONTAINER_ID_CHARS: usize = 64;

// Fixed Go template with tab-separated fields. Docker escapes nothing here, so
// the parser treats any line without exactly nine fields as malformed and skips
// it. Only read-only `docker ps` is ever invoked.
const DOCKER_PS_TEMPLATE: &str = "{{.ID}}\t{{.Names}}\t{{.Image}}\t{{.State}}\t{{.Status}}\t{{.Ports}}\t{{.Label \"com.docker.compose.project\"}}\t{{.Label \"com.docker.compose.service\"}}\t{{.Label \"com.docker.compose.project.working_dir\"}}";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ContainerInfo {
    pub id: String,
    pub name: String,
    pub image: String,
    pub state: String,
    pub status: String,
    pub ports: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compose_project: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compose_service: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
}

pub(crate) fn inspect_containers(
    roots: &[(String, PathBuf)],
) -> Result<Vec<ContainerInfo>, String> {
    let mut command = Command::new("docker");
    command.args(["ps", "--last", "100", "--format", DOCKER_PS_TEMPLATE]);
    let output = run_bounded_command(
        &mut command,
        CONTAINER_INSPECT_TIMEOUT,
        MAX_CONTAINER_STDOUT_BYTES,
        MAX_CONTAINER_STDERR_BYTES,
    )
    .map_err(|error| match error {
        CommandRunError::NotFound => {
            "Docker CLI is not available on PATH. Install Docker or make the docker command available to Developaa."
                .to_string()
        }
        CommandRunError::Timeout(duration) => format!(
            "Docker inspection timed out after {} seconds.",
            duration.as_secs()
        ),
        CommandRunError::Spawn(message) => {
            format!("Could not start the Docker CLI: {message}")
        }
        CommandRunError::Wait(message) => format!("Docker inspection failed: {message}"),
    })?;

    if output.stdout_truncated {
        return Err(format!(
            "Docker output exceeded the {} KiB inspection limit.",
            MAX_CONTAINER_STDOUT_BYTES / 1024
        ));
    }

    if !output.success {
        let detail = clip(&String::from_utf8_lossy(&output.stderr), MAX_FIELD_CHARS);
        return Err(if detail.is_empty() {
            match output.code {
                Some(code) => format!("Docker could not list containers (exit code {code})."),
                None => "Docker could not list containers.".to_string(),
            }
        } else {
            format!("Docker could not list containers: {detail}")
        });
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(parse_containers(&stdout, roots))
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ContainerActionResult {
    pub action: String,
    pub container_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContainerAction {
    Start,
    Stop,
    Restart,
}

impl ContainerAction {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "start" => Ok(Self::Start),
            "stop" => Ok(Self::Stop),
            "restart" => Ok(Self::Restart),
            _ => Err("Unsupported container action. Use start, stop, or restart.".into()),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
        }
    }
}

fn validate_container_id(raw: &str) -> Result<&str, String> {
    let id = raw.trim();
    if id.len() < MIN_CONTAINER_ID_CHARS || id.len() > MAX_CONTAINER_ID_CHARS {
        return Err(format!(
            "Container ID must be {MIN_CONTAINER_ID_CHARS} to {MAX_CONTAINER_ID_CHARS} hexadecimal characters."
        ));
    }
    if !id.chars().all(|character| character.is_ascii_hexdigit()) {
        return Err("Container ID must contain only hexadecimal characters.".into());
    }
    Ok(id)
}

fn container_action_args(action: ContainerAction, container_id: &str) -> Vec<String> {
    match action {
        ContainerAction::Start => vec!["start".into(), container_id.to_string()],
        ContainerAction::Stop => vec![
            "stop".into(),
            "--time".into(),
            "10".into(),
            container_id.to_string(),
        ],
        ContainerAction::Restart => vec![
            "restart".into(),
            "--time".into(),
            "10".into(),
            container_id.to_string(),
        ],
    }
}

/// Run one explicit Docker lifecycle action against a validated container ID.
/// Arguments are fixed and contain no shell; Docker contacts its configured
/// daemon/context, which may be remote. Other containers are never addressed.
pub(crate) fn run_container_action(
    action: &str,
    container_id: &str,
) -> Result<ContainerActionResult, String> {
    let action = ContainerAction::parse(action)?;
    let container_id = validate_container_id(container_id)?;
    let args = container_action_args(action, container_id);
    let mut command = Command::new("docker");
    command.args(&args);
    let output = run_bounded_command(
        &mut command,
        CONTAINER_ACTION_TIMEOUT,
        MAX_CONTAINER_ACTION_STDOUT_BYTES,
        MAX_CONTAINER_ACTION_STDERR_BYTES,
    )
    .map_err(|error| match error {
        CommandRunError::NotFound => {
            "Docker CLI is not available on PATH. Install Docker or make the docker command available to Developaa."
                .to_string()
        }
        CommandRunError::Timeout(duration) => format!(
            "Docker did not confirm the {} action within {} seconds. The daemon may have accepted it; refresh containers to check. The Docker CLI was stopped.",
            action.as_str(),
            duration.as_secs()
        ),
        CommandRunError::Spawn(message) => {
            format!("Could not start the Docker CLI: {message}")
        }
        CommandRunError::Wait(message) => format!("Docker {} failed: {message}", action.as_str()),
    })?;

    if !output.success {
        let detail = clip(&String::from_utf8_lossy(&output.stderr), MAX_FIELD_CHARS);
        return Err(if detail.is_empty() {
            match output.code {
                Some(code) => format!(
                    "Docker could not {} the container (exit code {code}).",
                    action.as_str()
                ),
                None => format!("Docker could not {} the container.", action.as_str()),
            }
        } else {
            format!(
                "Docker could not {} the container: {detail}",
                action.as_str()
            )
        });
    }

    Ok(ContainerActionResult {
        action: action.as_str().to_string(),
        container_id: container_id.to_string(),
    })
}

fn parse_containers(output: &str, roots: &[(String, PathBuf)]) -> Vec<ContainerInfo> {
    let normalized_roots: Vec<(String, String)> = roots
        .iter()
        .filter_map(|(id, root)| normalized_path(root).map(|path| (id.clone(), path)))
        .collect();
    output
        .lines()
        .filter_map(|line| parse_container_line(line, &normalized_roots))
        .take(MAX_CONTAINERS)
        .collect()
}

fn parse_container_line(
    line: &str,
    normalized_roots: &[(String, String)],
) -> Option<ContainerInfo> {
    let fields: Vec<&str> = line.split('\t').map(str::trim).collect();
    if fields.len() != 9 {
        return None;
    }
    if fields[0].is_empty()
        || !fields[0]
            .chars()
            .all(|character| character.is_ascii_hexdigit())
    {
        return None;
    }
    let id = clip(fields[0], 64);
    if id.is_empty() {
        return None;
    }
    let name = {
        let value = clip(fields[1], MAX_FIELD_CHARS);
        if value.is_empty() {
            id.clone()
        } else {
            value
        }
    };
    let state = clip(fields[3], 32).to_ascii_lowercase();
    let state = if state.is_empty() {
        "unknown".to_string()
    } else {
        state
    };
    let workspace_id = if fields[8].is_empty() {
        None
    } else {
        normalized_path(Path::new(fields[8])).and_then(|path| {
            normalized_roots
                .iter()
                .find(|(_, root)| *root == path)
                .map(|(id, _)| id.clone())
        })
    };

    Some(ContainerInfo {
        id,
        name,
        image: clip(fields[2], MAX_FIELD_CHARS),
        state,
        status: clip(fields[4], MAX_FIELD_CHARS),
        ports: clip(fields[5], MAX_FIELD_CHARS),
        compose_project: non_empty(fields[6]),
        compose_service: non_empty(fields[7]),
        workspace_id,
    })
}

fn non_empty(value: &str) -> Option<String> {
    let clipped = clip(value, MAX_FIELD_CHARS);
    if clipped.is_empty() {
        None
    } else {
        Some(clipped)
    }
}

fn clip(value: &str, max_chars: usize) -> String {
    let trimmed = value.trim();
    let mut characters = trimmed.chars();
    let mut clipped: String = characters.by_ref().take(max_chars).collect();
    if characters.next().is_some() {
        clipped.pop();
        clipped.push('…');
    }
    clipped
}

fn normalized_path(path: &Path) -> Option<String> {
    let canonical = std::fs::canonicalize(path).ok()?;
    let text = canonical.to_string_lossy().into_owned();
    #[cfg(windows)]
    {
        Some(text.to_lowercase())
    }
    #[cfg(not(windows))]
    {
        Some(text)
    }
}

#[derive(Debug)]
struct BoundedCommandOutput {
    success: bool,
    code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    stdout_truncated: bool,
}

#[derive(Debug)]
enum CommandRunError {
    NotFound,
    Spawn(String),
    Timeout(Duration),
    Wait(String),
}

fn run_bounded_command(
    command: &mut Command,
    timeout: Duration,
    max_stdout_bytes: usize,
    max_stderr_bytes: usize,
) -> Result<BoundedCommandOutput, CommandRunError> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(CommandRunError::NotFound)
        }
        Err(error) => return Err(CommandRunError::Spawn(error.to_string())),
    };
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| CommandRunError::Spawn("stdout pipe is unavailable".to_string()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| CommandRunError::Spawn("stderr pipe is unavailable".to_string()))?;
    let stdout_thread = spawn_bounded_reader(stdout, max_stdout_bytes);
    let stderr_thread = spawn_bounded_reader(stderr, max_stderr_bytes);
    let deadline = Instant::now() + timeout;

    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CommandRunError::Wait(error.to_string()));
            }
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            // Reader threads own the pipe handles and finish once the killed
            // process closes them; do not block the timeout path waiting on a
            // descendant that inherited a pipe.
            drop(stdout_thread);
            drop(stderr_thread);
            return Err(CommandRunError::Timeout(timeout));
        }
        std::thread::sleep(Duration::from_millis(10));
    };

    let stdout = stdout_thread
        .join()
        .map_err(|_| CommandRunError::Wait("stdout reader failed".to_string()))?;
    let stderr = stderr_thread
        .join()
        .map_err(|_| CommandRunError::Wait("stderr reader failed".to_string()))?;

    Ok(BoundedCommandOutput {
        success: status.success(),
        code: status.code(),
        stdout: stdout.bytes,
        stderr: stderr.bytes,
        stdout_truncated: stdout.truncated,
    })
}

struct BoundedRead {
    bytes: Vec<u8>,
    truncated: bool,
}

fn spawn_bounded_reader<R: Read + Send + 'static>(
    mut reader: R,
    limit: usize,
) -> JoinHandle<BoundedRead> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let mut truncated = false;
        let mut buffer = [0u8; 4096];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    if bytes.len() < limit {
                        let keep = (limit - bytes.len()).min(read);
                        bytes.extend_from_slice(&buffer[..keep]);
                        if keep < read {
                            truncated = true;
                        }
                    } else {
                        truncated = true;
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        BoundedRead { bytes, truncated }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn fixture_command(mode: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().expect("test executable"));
        command
            .args([
                "--exact",
                "containers::tests::container_runner_fixture",
                "--nocapture",
            ])
            .env("DEVELOPAA_CONTAINER_FIXTURE", mode);
        command
    }

    #[test]
    fn container_runner_fixture() {
        match std::env::var("DEVELOPAA_CONTAINER_FIXTURE").as_deref() {
            Ok("print") => println!("hello from fixture"),
            Ok("fail") => {
                eprintln!("fixture failure");
                std::process::exit(3);
            }
            Ok("flood") => {
                let stdout = std::io::stdout();
                let mut lock = stdout.lock();
                let chunk = vec![b'x'; 4096];
                for _ in 0..64 {
                    let _ = lock.write_all(&chunk);
                }
                let _ = lock.flush();
            }
            Ok("sleep") => std::thread::sleep(Duration::from_secs(30)),
            _ => {}
        }
    }

    #[test]
    fn parses_containers_and_maps_compose_working_directory() {
        let root =
            std::env::temp_dir().join(format!("developaa-containers-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create container fixture root");
        let other = std::env::temp_dir().join(format!(
            "developaa-containers-other-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&other).expect("create unregistered fixture root");
        let root_text = root.to_string_lossy().into_owned();
        let other_text = other.to_string_lossy().into_owned();
        let long_image = "x".repeat(MAX_FIELD_CHARS + 20);
        let output = format!(
            "abc123def456\tapi-1\truby:3.3\trunning\tUp 2 minutes\t0.0.0.0:3000->3000/tcp\tfixture-stack\tweb\t{root_text}\r\n\
             def456abc123\tworker-1\truby:3.3\texited\tExited (0) 1 minute ago\t\t\t\t\n\
             fedcba654321\tdb-1\t{long_image}\tpaused\tUp 5 minutes\t5432/tcp\tfixture-stack\tdb\t{other_text}\n\
             malformed line without tabs\n\
             \t\tmissing-id\t\t\t\t\t\t\n\
             zzzzzz\tbad-id\timage\trunning\tUp\t\t\t\t\n"
        );

        let containers = parse_containers(&output, &[("ws-one".to_string(), PathBuf::from(&root))]);

        assert_eq!(containers.len(), 3);
        assert_eq!(containers[0].id, "abc123def456");
        assert_eq!(containers[0].name, "api-1");
        assert_eq!(containers[0].image, "ruby:3.3");
        assert_eq!(containers[0].state, "running");
        assert_eq!(containers[0].status, "Up 2 minutes");
        assert_eq!(containers[0].ports, "0.0.0.0:3000->3000/tcp");
        assert_eq!(
            containers[0].compose_project.as_deref(),
            Some("fixture-stack")
        );
        assert_eq!(containers[0].compose_service.as_deref(), Some("web"));
        assert_eq!(containers[0].workspace_id.as_deref(), Some("ws-one"));

        assert_eq!(containers[1].name, "worker-1");
        assert_eq!(containers[1].state, "exited");
        assert_eq!(containers[1].compose_project, None);
        assert_eq!(containers[1].compose_service, None);
        assert_eq!(containers[1].workspace_id, None);

        assert_eq!(containers[2].name, "db-1");
        assert!(containers[2].image.ends_with('…'));
        assert!(containers[2].image.chars().count() <= MAX_FIELD_CHARS);
        assert_eq!(containers[2].workspace_id, None);

        std::fs::remove_dir_all(root).expect("remove container fixture root");
        std::fs::remove_dir_all(other).expect("remove unregistered fixture root");
    }

    #[test]
    fn bounded_runner_reports_success_failure_truncation_and_timeout() {
        let output = run_bounded_command(
            &mut fixture_command("print"),
            Duration::from_secs(10),
            64 * 1024,
            16 * 1024,
        )
        .expect("fixture should run");
        assert!(output.success);
        assert!(!output.stdout_truncated);
        assert!(String::from_utf8_lossy(&output.stdout).contains("hello from fixture"));

        let output = run_bounded_command(
            &mut fixture_command("fail"),
            Duration::from_secs(10),
            64 * 1024,
            16 * 1024,
        )
        .expect("failing fixture should run");
        assert!(!output.success);
        assert_eq!(output.code, Some(3));
        assert!(String::from_utf8_lossy(&output.stderr).contains("fixture failure"));

        let output = run_bounded_command(
            &mut fixture_command("flood"),
            Duration::from_secs(10),
            1024,
            16 * 1024,
        )
        .expect("flooding fixture should run");
        assert!(output.stdout_truncated);
        assert!(output.stdout.len() <= 1024);

        let started = Instant::now();
        let error = run_bounded_command(
            &mut fixture_command("sleep"),
            Duration::from_millis(300),
            64 * 1024,
            16 * 1024,
        )
        .expect_err("sleeping fixture must time out");
        assert!(matches!(error, CommandRunError::Timeout(_)));
        assert!(started.elapsed() < Duration::from_secs(10));

        let mut missing = Command::new(format!(
            "developaa-missing-command-{}",
            uuid::Uuid::new_v4()
        ));
        let error = run_bounded_command(&mut missing, Duration::from_secs(1), 1024, 1024)
            .expect_err("missing command must fail to spawn");
        assert!(matches!(error, CommandRunError::NotFound));
    }

    #[test]
    fn validates_container_ids_and_builds_fixed_lifecycle_arguments() {
        let id = "abc123def456";
        assert_eq!(
            container_action_args(ContainerAction::Start, id),
            vec!["start".to_string(), id.to_string()]
        );
        assert_eq!(
            container_action_args(ContainerAction::Stop, id),
            vec![
                "stop".to_string(),
                "--time".to_string(),
                "10".to_string(),
                id.to_string()
            ]
        );
        assert_eq!(
            container_action_args(ContainerAction::Restart, id),
            vec![
                "restart".to_string(),
                "--time".to_string(),
                "10".to_string(),
                id.to_string()
            ]
        );

        assert_eq!(validate_container_id(id), Ok(id));
        for invalid in [
            "",
            "abc123",
            "--privileged",
            "abc123def456;rm",
            "abc123def45g",
            "abc123def4567890abc123def4567890abc123def4567890abc123def4567890x",
        ] {
            assert!(validate_container_id(invalid).is_err(), "{invalid:?}");
        }
        assert!(ContainerAction::parse("rm").is_err());
        assert!(ContainerAction::parse("exec").is_err());
        assert!(run_container_action("rm", id).is_err());
        assert!(run_container_action("stop", "--privileged").is_err());
    }
}
