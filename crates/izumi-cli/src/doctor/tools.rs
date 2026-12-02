use crate::doctor::{CheckItem, CheckStatus};
use std::io::ErrorKind;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::process::Command;

struct ToolSpec {
    name: &'static str,
    program: &'static str,
    args: &'static [&'static str],
    required: bool,
}

const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "ffmpeg",
        program: "ffmpeg",
        args: &["-version"],
        required: true,
    },
    ToolSpec {
        name: "ffprobe",
        program: "ffprobe",
        args: &["-version"],
        required: true,
    },
    ToolSpec {
        name: "node",
        program: "node",
        args: &["--version"],
        required: true,
    },
    ToolSpec {
        name: "npm",
        program: "npm",
        args: &["--version"],
        required: true,
    },
    ToolSpec {
        name: "git",
        program: "git",
        args: &["--version"],
        required: true,
    },
    ToolSpec {
        name: "blender",
        program: "blender",
        args: &["--version"],
        required: false,
    },
];

pub async fn run_command_with_timeout(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<std::process::Output, String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let result = tokio::time::timeout(timeout, cmd.output()).await;
    match result {
        Ok(Ok(output)) => Ok(output),
        Ok(Err(err))
            if cfg!(windows) && err.kind() == ErrorKind::NotFound && !program.ends_with(".cmd") =>
        {
            let cmd_program = format!("{program}.cmd");
            let mut retry = Command::new(&cmd_program);
            retry
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            match tokio::time::timeout(timeout, retry.output()).await {
                Ok(Ok(out)) => Ok(out),
                Ok(Err(retry_err)) => Err(retry_err.to_string()),
                Err(_) => Err(format!("timed out after {} ms", timeout.as_millis())),
            }
        }
        Ok(Err(err)) => Err(err.to_string()),
        Err(_) => Err(format!("timed out after {} ms", timeout.as_millis())),
    }
}

fn first_non_empty_line(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .to_string()
}

fn parse_node_major(version_str: &str) -> Option<u32> {
    let trimmed = version_str.trim().trim_start_matches('v');
    let major = trimmed.split('.').next()?;
    major.parse::<u32>().ok()
}

fn failure_status(required: bool) -> CheckStatus {
    if required {
        CheckStatus::Fail
    } else {
        CheckStatus::Warn
    }
}

async fn check_tool(spec: &ToolSpec, timeout: Duration) -> CheckItem {
    let start = Instant::now();
    let (status, detail) = match run_command_with_timeout(spec.program, spec.args, timeout).await {
        Ok(output) if output.status.success() => {
            let line = first_non_empty_line(&output.stdout);
            let detail = if line.is_empty() {
                first_non_empty_line(&output.stderr)
            } else {
                line
            };
            if spec.name == "node" {
                match parse_node_major(&detail) {
                    Some(major) if major < 18 => (
                        CheckStatus::Warn,
                        format!("{detail} (recommended Node >= 18 for Remotion)"),
                    ),
                    _ => (CheckStatus::Ok, detail),
                }
            } else {
                (CheckStatus::Ok, detail)
            }
        }
        Ok(output) => {
            let err_line = first_non_empty_line(&output.stderr);
            let msg = if err_line.is_empty() {
                format!("exited with status {}", output.status)
            } else {
                err_line
            };
            (failure_status(spec.required), msg)
        }
        Err(err) => (failure_status(spec.required), err),
    };

    CheckItem {
        category: "tool".to_string(),
        name: spec.name.to_string(),
        status,
        required: spec.required,
        detail,
        latency_ms: start.elapsed().as_millis() as u64,
    }
}

pub async fn check_all_tools(timeout: Duration) -> Vec<CheckItem> {
    let (ffmpeg, ffprobe, node, npm, git, blender) = tokio::join!(
        check_tool(&TOOLS[0], timeout),
        check_tool(&TOOLS[1], timeout),
        check_tool(&TOOLS[2], timeout),
        check_tool(&TOOLS[3], timeout),
        check_tool(&TOOLS[4], timeout),
        check_tool(&TOOLS[5], timeout),
    );
    vec![ffmpeg, ffprobe, node, npm, git, blender]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_tool_failure_maps_to_warn_and_required_maps_to_fail() {
        assert_eq!(failure_status(false), CheckStatus::Warn);
        assert_eq!(failure_status(true), CheckStatus::Fail);
    }

    #[test]
    fn node_major_version_parsing() {
        assert_eq!(parse_node_major("v22.11.0"), Some(22));
        assert_eq!(parse_node_major("v16.20.2"), Some(16));
        assert_eq!(parse_node_major("invalid"), None);
    }

    #[tokio::test]
    async fn missing_optional_tool_returns_warn() {
        let spec = ToolSpec {
            name: "missing_optional",
            program: "__izumi_definitely_missing_binary__",
            args: &["--version"],
            required: false,
        };
        let item = check_tool(&spec, Duration::from_millis(200)).await;
        assert_eq!(item.status, CheckStatus::Warn);
        assert!(!item.required);
    }

    #[tokio::test]
    async fn subprocess_timeout_triggers_and_does_not_hang() {
        #[cfg(windows)]
        let (prog, args): (&str, &[&str]) = (
            "powershell",
            &["-NoProfile", "-Command", "Start-Sleep -Seconds 3"],
        );
        #[cfg(not(windows))]
        let (prog, args): (&str, &[&str]) = ("sleep", &["3"]);

        let res = run_command_with_timeout(prog, args, Duration::from_millis(80)).await;
        assert!(res.is_err());
        let msg = res.unwrap_err();
        assert!(msg.contains("timed out"), "unexpected error: {msg}");
    }
}
