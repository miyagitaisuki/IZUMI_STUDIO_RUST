use std::process::Stdio;
use std::time::{Duration, Instant};

use tokio::process::Command;

use super::{elapsed_ms, CheckItem, CheckStatus};

#[cfg(windows)]
const NPM_BIN: &str = "npm.cmd";
#[cfg(not(windows))]
const NPM_BIN: &str = "npm";

pub fn parse_node_major_version(version_line: &str) -> Option<u32> {
    let trimmed = version_line.trim().trim_start_matches('v');
    let major_str = trimmed.split('.').next()?;
    major_str.parse::<u32>().ok()
}

pub fn failure_status_for(required: bool) -> CheckStatus {
    if required {
        CheckStatus::Fail
    } else {
        CheckStatus::Warn
    }
}

pub async fn run_command_with_timeout(
    program: &str,
    args: &[&str],
    timeout_ms: u64,
) -> Result<std::io::Result<std::process::Output>, tokio::time::error::Elapsed> {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).kill_on_drop(true);
    tokio::time::timeout(Duration::from_millis(timeout_ms), cmd.output()).await
}

async fn check_tool(
    name: &str,
    program: &str,
    arg: &str,
    required: bool,
    timeout_ms: u64,
    min_node_major: Option<u32>,
) -> CheckItem {
    let started = Instant::now();
    let timed = run_command_with_timeout(program, &[arg], timeout_ms).await;
    let latency_ms = elapsed_ms(started);

    let (status, detail) = match timed {
        Ok(Ok(output)) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let first_line = stdout
                .lines()
                .find(|line| !line.trim().is_empty())
                .or_else(|| stderr.lines().find(|line| !line.trim().is_empty()))
                .unwrap_or("no version output")
                .trim()
                .to_string();

            if output.status.success() {
                if let Some(min_major) = min_node_major {
                    match parse_node_major_version(&first_line) {
                        Some(major) if major < min_major => (
                            CheckStatus::Warn,
                            format!("{first_line} (recommended Node >= {min_major})"),
                        ),
                        _ => (CheckStatus::Ok, first_line),
                    }
                } else {
                    (CheckStatus::Ok, first_line)
                }
            } else {
                (
                    failure_status_for(required),
                    format!("exited with {}: {first_line}", output.status),
                )
            }
        }
        Ok(Err(err)) => (
            failure_status_for(required),
            format!("not found or failed to spawn: {err}"),
        ),
        Err(_) => (
            failure_status_for(required),
            format!("timed out after {timeout_ms} ms"),
        ),
    };

    CheckItem {
        category: "tool".to_string(),
        name: name.to_string(),
        status,
        required,
        detail,
        latency_ms,
    }
}

pub async fn check_all(timeout_ms: u64) -> Vec<CheckItem> {
    let (ffmpeg, ffprobe, bun, node, npm, git, blender) = tokio::join!(
        check_tool("ffmpeg", "ffmpeg", "-version", true, timeout_ms, None),
        check_tool("ffprobe", "ffprobe", "-version", true, timeout_ms, None),
        check_tool("bun", "bun", "--version", true, timeout_ms, None),
        check_tool("node", "node", "--version", true, timeout_ms, Some(18)),
        check_tool("npm", NPM_BIN, "--version", true, timeout_ms, None),
        check_tool("git", "git", "--version", true, timeout_ms, None),
        check_tool("blender", "blender", "--version", false, timeout_ms, None),
    );

    vec![ffmpeg, ffprobe, bun, node, npm, git, blender]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_node_major_version() {
        assert_eq!(parse_node_major_version("v20.11.1"), Some(20));
        assert_eq!(parse_node_major_version("v18.0.0\r\n"), Some(18));
        assert_eq!(parse_node_major_version("16.20.2"), Some(16));
        assert_eq!(parse_node_major_version("unknown"), None);
    }

    #[test]
    fn optional_tool_failure_maps_to_warn() {
        assert_eq!(failure_status_for(false), CheckStatus::Warn);
        assert_eq!(failure_status_for(true), CheckStatus::Fail);
    }

    #[tokio::test]
    async fn subprocess_timeout_triggers_cleanly() {
        #[cfg(windows)]
        let res = run_command_with_timeout(
            "powershell",
            &["-NoProfile", "-Command", "Start-Sleep -Seconds 2"],
            50,
        )
        .await;

        #[cfg(not(windows))]
        let res = run_command_with_timeout("sleep", &["2"], 50).await;

        assert!(res.is_err(), "expected command to time out");
    }

    #[tokio::test]
    async fn check_all_includes_required_release_tools() {
        let items = check_all(500).await;
        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        for expected in ["ffmpeg", "ffprobe", "bun", "node", "npm", "git", "blender"] {
            assert!(names.contains(&expected), "missing doctor tool: {expected}");
        }
    }
}
