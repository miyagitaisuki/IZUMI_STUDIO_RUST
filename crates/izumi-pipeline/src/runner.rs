use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

use crate::plan::Step;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepRunResult {
    pub label: String,
    pub exit_code: i32,
    pub duration_ms: u64,
    pub timed_out: bool,
    pub log_path: PathBuf,
}

#[derive(Debug, Error)]
pub enum RunnerError {
    #[error("failed to create log directory '{path}': {source}")]
    LogDir {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to spawn step '{label}' ({program}): {source}")]
    Spawn {
        label: String,
        program: String,
        #[source]
        source: std::io::Error,
    },

    #[error("step '{label}' timed out after {timeout_s}s (log: {log_path})")]
    TimedOut {
        label: String,
        timeout_s: u64,
        log_path: PathBuf,
    },

    #[error("step '{label}' failed with exit code {exit_code} (log: {log_path})")]
    NonZeroExit {
        label: String,
        exit_code: i32,
        log_path: PathBuf,
    },

    #[error("I/O error during step '{label}': {source}")]
    Io {
        label: String,
        #[source]
        source: std::io::Error,
    },
}

/// Sanitize a step label into a safe cross-platform log filename.
pub fn sanitize_log_name(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    for ch in label.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "step".to_string()
    } else {
        out
    }
}

/// Terminate a spawned process and its entire child tree safely without `unsafe` FFI.
async fn kill_process_tree(child: &mut tokio::process::Child) {
    #[cfg(windows)]
    if let Some(pid) = child.id() {
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
    }
    let _ = child.kill().await;
    let _ = child.wait().await;
}

/// Execute a single `Step` with per-step timeout, tree kill on timeout, and log streaming
/// into `<lesson_dir>/_logs/<step>.log` (Chặng 1 · Mục 1.2).
pub async fn run_step(step: &Step, lesson_dir: &Path) -> Result<StepRunResult, RunnerError> {
    let logs_dir = lesson_dir.join("_logs");
    fs::create_dir_all(&logs_dir).map_err(|source| RunnerError::LogDir {
        // CLONE_REASON: RunnerError::LogDir sở hữu đường dẫn cho thông báo lỗi
        path: logs_dir.clone(),
        source,
    })?;

    let log_path = logs_dir.join(format!("{}.log", sanitize_log_name(&step.label)));
    let started = Instant::now();

    let mut cmd = Command::new(&step.program);
    cmd.args(&step.args)
        .current_dir(&step.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd.spawn().map_err(|source| RunnerError::Spawn {
        // CLONE_REASON: RunnerError::Spawn sở hữu label & program
        label: step.label.clone(),
        // CLONE_REASON: RunnerError::Spawn sở hữu label & program
        program: step.program.clone(),
        source,
    })?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    // Drain stdout and stderr concurrently to avoid OS pipe buffer deadlocks.
    // tokio::spawn is used here so both pipes drain while wait() is bounded by timeout.
    let stdout_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(mut reader) = stdout {
            let _ = reader.read_to_end(&mut buf).await;
        }
        buf
    });
    let stderr_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(mut reader) = stderr {
            let _ = reader.read_to_end(&mut buf).await;
        }
        buf
    });

    let wait_res = tokio::time::timeout(Duration::from_secs(step.timeout_s), child.wait()).await;

    let (exit_code, timed_out) = match wait_res {
        Ok(Ok(status)) => (status.code().unwrap_or(1), false),
        Ok(Err(source)) => {
            kill_process_tree(&mut child).await;
            return Err(RunnerError::Io {
                // CLONE_REASON: RunnerError::Io sở hữu label
                label: step.label.clone(),
                source,
            });
        }
        Err(_) => {
            kill_process_tree(&mut child).await;
            (124, true)
        }
    };

    let out_bytes = stdout_task.await.unwrap_or_default();
    let err_bytes = stderr_task.await.unwrap_or_default();

    let mut log_file = File::create(&log_path)
        .await
        .map_err(|source| RunnerError::Io {
            // CLONE_REASON: RunnerError::Io sở hữu label
            label: step.label.clone(),
            source,
        })?;
    if !out_bytes.is_empty() {
        let _ = log_file.write_all(&out_bytes).await;
    }
    if !err_bytes.is_empty() {
        let _ = log_file.write_all(b"\n--- STDERR ---\n").await;
        let _ = log_file.write_all(&err_bytes).await;
    }
    let _ = log_file.flush().await;

    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    if timed_out {
        return Err(RunnerError::TimedOut {
            // CLONE_REASON: RunnerError::TimedOut sở hữu label
            label: step.label.clone(),
            timeout_s: step.timeout_s,
            log_path,
        });
    }
    if exit_code != 0 {
        return Err(RunnerError::NonZeroExit {
            // CLONE_REASON: RunnerError::NonZeroExit sở hữu label
            label: step.label.clone(),
            exit_code,
            log_path,
        });
    }

    Ok(StepRunResult {
        // CLONE_REASON: StepRunResult sở hữu label
        label: step.label.clone(),
        exit_code,
        duration_ms,
        timed_out: false,
        log_path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_log_name_strips_path_separators_and_handles_empty() {
        assert_eq!(sanitize_log_name("12. render / mp4"), "12__render___mp4");
        assert_eq!(sanitize_log_name("tts-step_1"), "tts-step_1");
        assert_eq!(sanitize_log_name(""), "step");
    }

    #[tokio::test]
    async fn run_step_executes_and_writes_log_file() {
        let tmp = std::env::temp_dir().join(format!("izumi_runner_ok_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("create temp dir");

        #[cfg(windows)]
        let (prog, args) = (
            "cmd".to_string(),
            vec!["/C".to_string(), "echo hello_izumi".to_string()],
        );
        #[cfg(not(windows))]
        let (prog, args) = ("echo".to_string(), vec!["hello_izumi".to_string()]);

        let step = Step {
            label: "smoke_echo".to_string(),
            program: prog,
            args,
            cwd: tmp.clone(),
            needs_gpu: false,
            timeout_s: 10,
            inputs: Vec::new(),
            outputs: Vec::new(),
        };

        let res = run_step(&step, &tmp).await.expect("step succeeds");
        assert_eq!(res.exit_code, 0);
        assert!(!res.timed_out);
        let content = fs::read_to_string(&res.log_path).expect("read log");
        assert!(content.contains("hello_izumi"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn run_step_enforces_timeout_and_returns_timed_out_error() {
        let tmp = std::env::temp_dir().join(format!("izumi_runner_to_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("create temp dir");

        #[cfg(windows)]
        let (prog, args) = (
            "powershell".to_string(),
            vec![
                "-NoProfile".to_string(),
                "-Command".to_string(),
                "Start-Sleep -Seconds 5".to_string(),
            ],
        );
        #[cfg(not(windows))]
        let (prog, args) = ("sleep".to_string(), vec!["5".to_string()]);

        let step = Step {
            label: "slow_step".to_string(),
            program: prog,
            args,
            cwd: tmp.clone(),
            needs_gpu: false,
            timeout_s: 1,
            inputs: Vec::new(),
            outputs: Vec::new(),
        };

        let err = run_step(&step, &tmp).await.expect_err("must time out");
        assert!(matches!(err, RunnerError::TimedOut { .. }));

        let _ = fs::remove_dir_all(&tmp);
    }
}
