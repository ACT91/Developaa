//! Read-only local TCP listening-port inspection.
//!
//! The collector shells out to the platform's fixed-argument listener tools
//! (`netstat`/`tasklist` on Windows, `lsof` or `ss` on Unix) and parses their
//! output. It performs no writes and contacts no network. Results are
//! session-only and carry no service attribution by themselves.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ListeningPort {
    pub address: String,
    pub port: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub process: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
}

#[cfg(windows)]
pub fn collect_listening_ports() -> Result<Vec<ListeningPort>, String> {
    use std::process::Command;

    let output = Command::new("netstat")
        .args(["-ano", "-p", "tcp"])
        .output()
        .map_err(|error| format!("Could not run netstat: {error}"))?;
    if !output.status.success() {
        return Err("netstat could not list local TCP listeners.".into());
    }
    let mut ports = parse_netstat_output(&String::from_utf8_lossy(&output.stdout));

    let names = Command::new("tasklist")
        .args(["/FO", "CSV", "/NH"])
        .output()
        .ok()
        .filter(|result| result.status.success())
        .map(|result| parse_tasklist_output(&String::from_utf8_lossy(&result.stdout)))
        .unwrap_or_default();
    for port in &mut ports {
        port.process = port.pid.and_then(|pid| names.get(&pid).cloned());
    }
    Ok(ports)
}

#[cfg(not(windows))]
pub fn collect_listening_ports() -> Result<Vec<ListeningPort>, String> {
    use std::process::Command;

    let mut tool_succeeded = false;

    if let Ok(output) = Command::new("lsof")
        .args(["-nP", "-iTCP", "-sTCP:LISTEN", "-FpcPn"])
        .output()
    {
        if output.status.success() {
            tool_succeeded = true;
            let ports = parse_lsof_output(&String::from_utf8_lossy(&output.stdout));
            if !ports.is_empty() {
                return Ok(ports);
            }
        }
    }
    if let Ok(output) = Command::new("ss").args(["-ltnp"]).output() {
        if output.status.success() {
            tool_succeeded = true;
            let ports = parse_ss_output(&String::from_utf8_lossy(&output.stdout));
            if !ports.is_empty() {
                return Ok(ports);
            }
        }
    }
    if tool_succeeded {
        Ok(Vec::new())
    } else {
        Err("Port inspection requires the lsof or ss command on this platform.".into())
    }
}

#[cfg(windows)]
fn parse_netstat_output(output: &str) -> Vec<ListeningPort> {
    let mut ports = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for line in output.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 5 || !fields[0].eq_ignore_ascii_case("tcp") {
            continue;
        }
        let listening = fields
            .iter()
            .any(|field| field.eq_ignore_ascii_case("LISTENING"))
            || fields
                .get(2)
                .and_then(|value| value.rsplit_once(':'))
                .is_some_and(|(_, port)| port == "0");
        if !listening {
            continue;
        }
        let Some((address, port)) = parse_socket_address(fields[1]) else {
            continue;
        };
        let pid = fields.last().and_then(|value| value.parse::<u32>().ok());
        if seen.insert((address.clone(), port, pid)) {
            ports.push(ListeningPort {
                address,
                port,
                pid,
                process: None,
                workspace_id: None,
                script: None,
            });
        }
    }
    sort_ports(ports)
}

#[cfg(windows)]
fn parse_tasklist_output(output: &str) -> HashMap<u32, String> {
    let mut processes = HashMap::new();
    for line in output.lines() {
        let fields = parse_csv_fields(line);
        if fields.len() < 2 {
            continue;
        }
        if let Ok(pid) = fields[1].trim().parse::<u32>() {
            processes.insert(pid, fields[0].trim().to_string());
        }
    }
    processes
}

#[cfg(windows)]
fn parse_csv_fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '"' if quoted && characters.peek() == Some(&'"') => {
                current.push('"');
                characters.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => {
                fields.push(std::mem::take(&mut current));
            }
            other => current.push(other),
        }
    }
    fields.push(current);
    fields
}

#[cfg(not(windows))]
fn parse_lsof_output(output: &str) -> Vec<ListeningPort> {
    let mut ports = Vec::new();
    let mut pid = None;
    let mut process = None;
    for line in output.lines() {
        let mut characters = line.chars();
        let Some(tag) = characters.next() else {
            continue;
        };
        let value = characters.as_str();
        match tag {
            'p' => {
                pid = value.parse::<u32>().ok();
                process = None;
            }
            'c' => process = Some(value.to_string()),
            'n' => {
                if let Some((address, port)) = parse_socket_address(value) {
                    ports.push(ListeningPort {
                        address,
                        port,
                        pid,
                        process: process.clone(),
                        workspace_id: None,
                        script: None,
                    });
                }
            }
            _ => {}
        }
    }
    sort_ports(ports)
}

#[cfg(not(windows))]
fn parse_ss_output(output: &str) -> Vec<ListeningPort> {
    let mut ports = Vec::new();
    for line in output.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 4 || !fields[0].eq_ignore_ascii_case("LISTEN") {
            continue;
        }
        let Some((address, port)) = parse_socket_address(fields[3]) else {
            continue;
        };
        let details = fields[4..].join(" ");
        let pid = details.find("pid=").and_then(|index| {
            details[index + 4..]
                .split(|character: char| !character.is_ascii_digit())
                .next()
                .and_then(|value| value.parse::<u32>().ok())
        });
        let process = details
            .split('"')
            .nth(1)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        ports.push(ListeningPort {
            address,
            port,
            pid,
            process,
            workspace_id: None,
            script: None,
        });
    }
    sort_ports(ports)
}

fn parse_socket_address(value: &str) -> Option<(String, u16)> {
    let value = value.trim();
    let (host, port) = value.rsplit_once(':')?;
    let port = port.parse::<u16>().ok()?;
    if port == 0 {
        return None;
    }
    let host = host.trim_start_matches('[').trim_end_matches(']');
    Some((
        if host.is_empty() || host == "::" {
            "*".to_string()
        } else {
            host.to_string()
        },
        port,
    ))
}

/// Read the parent-process relation for local processes so listener
/// attribution can follow the process tree started by a managed task (for
/// example `cmd -> npm -> node`). Fixed arguments only; failures return an
/// empty map and leave attribution at exact-PID matching.
pub fn collect_process_parents() -> HashMap<u32, u32> {
    #[cfg(windows)]
    let output = command_stdout_with_timeout(
        "powershell",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-CimInstance Win32_Process | ForEach-Object { \"$($_.ProcessId) $($_.ParentProcessId)\" }",
        ],
        std::time::Duration::from_secs(4),
    );
    #[cfg(not(windows))]
    let output = command_stdout_with_timeout(
        "ps",
        &["-eo", "pid=,ppid="],
        std::time::Duration::from_secs(4),
    );
    output
        .as_deref()
        .map(parse_process_parents)
        .unwrap_or_default()
}

fn parse_process_parents(output: &str) -> HashMap<u32, u32> {
    let mut parents = HashMap::new();
    for line in output.lines() {
        let mut fields = line.split_whitespace();
        let (Some(pid), Some(ppid)) = (fields.next(), fields.next()) else {
            continue;
        };
        if let (Ok(pid), Ok(ppid)) = (pid.parse::<u32>(), ppid.parse::<u32>()) {
            if pid != ppid && ppid != 0 {
                parents.insert(pid, ppid);
            }
        }
    }
    parents
}

fn command_stdout_with_timeout(
    program: &str,
    args: &[&str],
    timeout: std::time::Duration,
) -> Option<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::Instant;

    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().ok()?;
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let mut stdout = Vec::new();
                child.stdout.take()?.read_to_end(&mut stdout).ok()?;
                return Some(String::from_utf8_lossy(&stdout).into_owned());
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

pub fn sort_ports(mut ports: Vec<ListeningPort>) -> Vec<ListeningPort> {
    ports.sort_by(|left, right| {
        left.port
            .cmp(&right.port)
            .then_with(|| left.address.cmp(&right.address))
            .then_with(|| left.pid.cmp(&right.pid))
    });
    ports.dedup_by(|left, right| {
        left.address == right.address && left.port == right.port && left.pid == right.pid
    });
    ports
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn parses_socket_addresses() {
        assert_eq!(
            parse_socket_address("127.0.0.1:3000"),
            Some(("127.0.0.1".to_string(), 3000))
        );
        assert_eq!(
            parse_socket_address("[::1]:5173"),
            Some(("::1".to_string(), 5173))
        );
        assert_eq!(
            parse_socket_address("[::]:8080"),
            Some(("*".to_string(), 8080))
        );
        assert_eq!(parse_socket_address("0.0.0.0:0"), None);
        assert_eq!(parse_socket_address("not-a-socket"), None);
    }

    #[test]
    fn finds_a_live_loopback_listener_within_the_port_refresh_budget() {
        let listener =
            std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind controlled TCP listener");
        let port = listener.local_addr().expect("read test port").port();
        let started = Instant::now();
        let ports = collect_listening_ports().expect("collect listening ports");
        let elapsed = started.elapsed();

        assert!(
            ports.iter().any(|item| item.port == port),
            "collector did not report the live listener on port {port}"
        );
        assert!(
            elapsed < std::time::Duration::from_secs(10),
            "port refresh exceeded the 10 second budget: {elapsed:?}"
        );
        eprintln!("M1 port refresh: {} ms", elapsed.as_millis());
    }

    #[cfg(windows)]
    #[test]
    fn parses_netstat_and_tasklist_output() {
        let ports = parse_netstat_output(
            "  TCP    0.0.0.0:3000           0.0.0.0:0              LISTENING       4321\n\
             \x20 TCP    [::]:3000              [::]:0                 LISTENING       4321\n\
             \x20 TCP    127.0.0.1:5173         0.0.0.0:0              LISTENING       9876\n\
             \x20 TCP    127.0.0.1:55000        127.0.0.1:3000         ESTABLISHED     4321\n\
             \x20 TCP    0.0.0.0:8080           0.0.0.0:0              ABHÖREN         1111\n",
        );
        assert_eq!(ports.len(), 4);
        assert!(ports.iter().any(|port| port.port == 8080));
        let ipv4 = ports
            .iter()
            .find(|port| port.address == "0.0.0.0")
            .expect("ipv4 listener");
        assert_eq!(ipv4.port, 3000);
        assert_eq!(ipv4.pid, Some(4321));
        let ipv6 = ports
            .iter()
            .find(|port| port.address == "*")
            .expect("ipv6 listener");
        assert_eq!(ipv6.port, 3000);
        assert!(ports.iter().any(|port| port.port == 5173));

        let processes = parse_tasklist_output(
            "\"node.exe\",\"4321\",\"Console\",\"1\",\"120,000 K\"\n\
             \"vite.exe\",\"9876\",\"Console\",\"1\",\"80,000 K\"\n",
        );
        assert_eq!(processes.get(&4321).map(String::as_str), Some("node.exe"));
        assert_eq!(processes.get(&9876).map(String::as_str), Some("vite.exe"));
    }

    #[cfg(not(windows))]
    #[test]
    fn parses_lsof_and_ss_output() {
        let lsof = parse_lsof_output(
            "p4321\ncnode\nPTCP\nn127.0.0.1:3000\nn[::1]:5173\np9876\ncvite\nn*:8080\n",
        );
        assert_eq!(lsof.len(), 3);
        assert!(lsof.iter().any(|item| {
            item.port == 3000 && item.pid == Some(4321) && item.process.as_deref() == Some("node")
        }));
        assert!(lsof
            .iter()
            .any(|item| item.address == "::1" && item.port == 5173));
        assert!(lsof
            .iter()
            .any(|item| item.address == "*" && item.port == 8080));

        let ss = parse_ss_output(
            "State Recv-Q Send-Q Local Address:Port Peer Address:Port Process\n\
             LISTEN 0 128 127.0.0.1:3000 0.0.0.0:* users:((\"node\",pid=4321,fd=18))\n\
             LISTEN 0 128 [::1]:5173 [::]:* users:((\"vite\",pid=9876,fd=19))\n\
             ESTAB 0 0 127.0.0.1:40000 127.0.0.1:3000 users:((\"node\",pid=4321,fd=20))\n",
        );
        assert_eq!(ss.len(), 2);
        assert!(ss.iter().any(|item| {
            item.port == 3000 && item.pid == Some(4321) && item.process.as_deref() == Some("node")
        }));
        assert!(ss
            .iter()
            .any(|item| item.address == "::1" && item.port == 5173));
    }

    #[test]
    fn parses_parent_process_pairs() {
        let parents = parse_process_parents(
            "  123   1\r\n  456   123\r\nnot a pair\r\n  789 789\r\n  790 0\r\n",
        );
        assert_eq!(parents.get(&123), Some(&1));
        assert_eq!(parents.get(&456), Some(&123));
        assert!(!parents.contains_key(&789));
        assert!(!parents.contains_key(&790));
    }
}
