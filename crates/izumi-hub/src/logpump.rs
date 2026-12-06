//! Size-rotating log writer, bounded async log pump, and fast backward-seeking log tail
//! (ported from `hub/izumi/logpump.py` and `tail_file`, Chặng 6.2b).
//!
//! Keeping a single owner (`RotatingWriter`) for the open log handle avoids Windows file-locking
//! errors during rotation (`log` -> `log.1` -> ... -> `log.<keep>`).

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use thiserror::Error;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

/// Default maximum size of a single log file before rotation (`10 MiB`).
pub const DEFAULT_MAX_BYTES: u64 = 10 * 1024 * 1024;

/// Minimum allowed rotation threshold (`1 KiB`), matching `hub/izumi/logpump.py`.
pub const MIN_MAX_BYTES: u64 = 1024;

/// Default number of rotated backup files to keep (`log.1` .. `log.5`).
pub const DEFAULT_KEEP: usize = 5;

/// Exit code returned when the target program cannot be spawned (POSIX/Python convention).
pub const SPAWN_FAILED_EXIT_CODE: i32 = 127;

const LOG_CHANNEL_CAPACITY: usize = 256;
const TAIL_CHUNK_BYTES: u64 = 8 * 1024;

/// Errors returned by [`RotatingWriter`], [`run_logpump`], or [`tail_file`].
#[derive(Debug, Error)]
pub enum LogpumpError {
    /// Underlying filesystem or process I/O error.
    #[error("logpump i/o error at {path}: {source}")]
    Io {
        /// File or target path involved in the error.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: io::Error,
    },

    /// Command list was empty when invoking [`run_logpump`].
    #[error("logpump requires a non-empty command")]
    EmptyCommand,
}

/// Computes the rotated sibling path `<name>.<i>` for `path` (e.g. `a.log` -> `a.log.1`).
#[must_use]
pub fn rotated_path(path: &Path, index: usize) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    path.with_file_name(format!("{name}.{index}"))
}

/// Append-only byte writer that rotates `path` -> `path.1` -> ... -> `path.<keep>` when exceeding
/// `max_bytes`.
#[derive(Debug)]
pub struct RotatingWriter {
    path: PathBuf,
    max_bytes: u64,
    keep: usize,
    file: Option<File>,
    size: u64,
}

impl RotatingWriter {
    /// Opens (or creates) `path` for appending and initializes size tracking.
    ///
    /// `max_bytes` is clamped to at least [`MIN_MAX_BYTES`] (`1024`) and `keep` to at least `1`.
    ///
    /// # Errors
    ///
    /// Returns [`LogpumpError::Io`] if creating parent directories or opening `path` fails.
    pub fn open(path: PathBuf, max_bytes: u64, keep: usize) -> Result<Self, LogpumpError> {
        let clamped_max = max_bytes.max(MIN_MAX_BYTES);
        let clamped_keep = keep.max(1);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|source| LogpumpError::Io {
                    path: parent.to_path_buf(),
                    source,
                })?;
            }
        }
        let mut file = open_append(&path)?;
        let size = file
            .seek(SeekFrom::End(0))
            .map_err(|source| LogpumpError::Io {
                // CLONE_REASON: attach path to I/O error context
                path: path.clone(),
                source,
            })?;
        Ok(Self {
            path,
            max_bytes: clamped_max,
            keep: clamped_keep,
            file: Some(file),
            size,
        })
    }

    /// Writes `data` to the active log file, rotating first if `size + data.len() > max_bytes`
    /// while `size > 0`.
    ///
    /// # Errors
    ///
    /// Returns [`LogpumpError::Io`] if rotation, writing, or flushing fails.
    pub fn write_bytes(&mut self, data: &[u8]) -> Result<(), LogpumpError> {
        let next_size = self.size.saturating_add(data.len() as u64);
        if next_size > self.max_bytes && self.size > 0 {
            self.rotate()?;
        }
        let file = match self.file.as_mut() {
            Some(f) => f,
            None => {
                let reopened = open_append(&self.path)?;
                self.file = Some(reopened);
                self.file.as_mut().ok_or_else(|| LogpumpError::Io {
                    // CLONE_REASON: attach path to I/O error context
                    path: self.path.clone(),
                    source: io::Error::other("log file handle unavailable"),
                })?
            }
        };
        file.write_all(data).map_err(|source| LogpumpError::Io {
            // CLONE_REASON: attach path to I/O error context
            path: self.path.clone(),
            source,
        })?;
        file.flush().map_err(|source| LogpumpError::Io {
            // CLONE_REASON: attach path to I/O error context
            path: self.path.clone(),
            source,
        })?;
        self.size = self.size.saturating_add(data.len() as u64);
        Ok(())
    }

    /// Closes the active file, shifts `log.<i-1>` -> `log.<i>`, renames `log` -> `log.1`, and
    /// opens a fresh empty `log`.
    ///
    /// # Errors
    ///
    /// Returns [`LogpumpError::Io`] if any remove, rename, or reopen step fails.
    pub fn rotate(&mut self) -> Result<(), LogpumpError> {
        // Close handle before renaming so Windows does not reject rename with sharing violation.
        if let Some(mut f) = self.file.take() {
            let _ = f.flush();
        }

        let oldest = rotated_path(&self.path, self.keep);
        remove_if_exists(&oldest)?;

        for i in (1..self.keep).rev() {
            let src = rotated_path(&self.path, i);
            if src.exists() {
                let dst = rotated_path(&self.path, i + 1);
                replace_file(&src, &dst)?;
            }
        }

        if self.path.exists() {
            let first = rotated_path(&self.path, 1);
            replace_file(&self.path, &first)?;
        }

        let fresh = open_append(&self.path)?;
        self.file = Some(fresh);
        self.size = 0;
        Ok(())
    }

    /// Flushes and closes the underlying log file.
    pub fn close(mut self) {
        if let Some(mut f) = self.file.take() {
            let _ = f.flush();
        }
    }

    /// Returns the active log file path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the current byte length of the active log file.
    #[must_use]
    pub const fn size(&self) -> u64 {
        self.size
    }
}

/// Configuration for running a child command under [`run_logpump`].
#[derive(Debug, Clone)]
pub struct LogpumpConfig {
    /// Destination log file path.
    pub log_path: PathBuf,
    /// Rotation threshold in bytes (clamped to [`MIN_MAX_BYTES`]).
    pub max_bytes: u64,
    /// Number of rotated backup files to retain (clamped to `>= 1`).
    pub keep: usize,
    /// Optional working directory for the child process.
    pub cwd: Option<PathBuf>,
    /// Optional explicit environment variables for the child process.
    pub env: Option<BTreeMap<String, String>>,
}

impl LogpumpConfig {
    /// Creates a [`LogpumpConfig`] with default rotation (`10 MiB`, keep `5`).
    #[must_use]
    pub fn new(log_path: PathBuf) -> Self {
        Self {
            log_path,
            max_bytes: DEFAULT_MAX_BYTES,
            keep: DEFAULT_KEEP,
            cwd: None,
            env: None,
        }
    }
}

/// Spawns `command[0]` with `command[1..]`, pumps both stdout and stderr through a bounded channel
/// into a [`RotatingWriter`], and returns the child's exit code.
///
/// If spawning fails (e.g. missing executable), writes an error line into the log file and returns
/// [`SPAWN_FAILED_EXIT_CODE`] (`127`), matching `hub/izumi/logpump.py`.
///
/// # Errors
///
/// Returns [`LogpumpError::EmptyCommand`] when `command` is empty, or [`LogpumpError::Io`] if
/// opening/writing the log file fails.
pub async fn run_logpump(config: &LogpumpConfig, command: &[String]) -> Result<i32, LogpumpError> {
    let Some((program, args)) = command.split_first() else {
        return Err(LogpumpError::EmptyCommand);
    };

    // CLONE_REASON: transfer owned log path to RotatingWriter
    let log_path = config.log_path.clone();
    let mut writer = RotatingWriter::open(log_path, config.max_bytes, config.keep)?;

    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    // Không để child mồ côi nếu future bị drop. Xử lý signal (SIGTERM/SIGINT) do supervisor đảm nhiệm ở Chặng 6.3.
    cmd.kill_on_drop(true);

    if let Some(cwd) = config.cwd.as_deref() {
        cmd.current_dir(cwd);
    }
    if let Some(env_map) = config.env.as_ref() {
        cmd.env_clear();
        cmd.envs(env_map);
    }

    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            let msg = format!("izumi.logpump: không chạy được {program}: {err}\n");
            writer.write_bytes(msg.as_bytes())?;
            writer.close();
            return Ok(SPAWN_FAILED_EXIT_CODE);
        }
    };

    let (tx, mut rx) = mpsc::channel::<Vec<u8>>(LOG_CHANNEL_CAPACITY);

    let stdout_task = child.stdout.take().map(|stdout| {
        // CLONE_REASON: share bounded mpsc sender with stdout reader task
        let tx_out = tx.clone();
        tokio::spawn(async move {
            pump_stream(stdout, tx_out).await;
        })
    });

    let stderr_task = child.stderr.take().map(|stderr| {
        // CLONE_REASON: share bounded mpsc sender with stderr reader task
        let tx_err = tx.clone();
        tokio::spawn(async move {
            pump_stream(stderr, tx_err).await;
        })
    });

    // Drop the original sender so `rx.recv()` terminates once both stream tasks finish.
    drop(tx);

    let writer_task = tokio::task::spawn_blocking(move || -> Result<(), LogpumpError> {
        while let Some(line) = rx.blocking_recv() {
            writer.write_bytes(&line)?;
        }
        writer.close();
        Ok(())
    });

    let status = child.wait().await.map_err(|source| LogpumpError::Io {
        // CLONE_REASON: attach log path to child wait error
        path: config.log_path.clone(),
        source,
    })?;

    const DRAIN_TIMEOUT: Duration = Duration::from_secs(5);
    if let Some(mut task) = stdout_task {
        if tokio::time::timeout(DRAIN_TIMEOUT, &mut task)
            .await
            .is_err()
        {
            task.abort();
        }
    }
    if let Some(mut task) = stderr_task {
        if tokio::time::timeout(DRAIN_TIMEOUT, &mut task)
            .await
            .is_err()
        {
            task.abort();
        }
    }

    match writer_task.await {
        Ok(res) => res?,
        Err(join_err) => {
            return Err(LogpumpError::Io {
                // CLONE_REASON: attach log path to writer join error
                path: config.log_path.clone(),
                source: io::Error::other(format!("log writer task failed: {join_err}")),
            });
        }
    }

    Ok(status.code().unwrap_or(1))
}

/// Reads the last `count` lines from `path` by seeking backwards from EOF in fixed chunks.
///
/// Returns an empty `Vec` when `count == 0` or `path` does not exist. Trailing `\r`/`\n` line
/// endings are stripped from each returned line, matching Python `tail_file`.
///
/// # Errors
///
/// Returns [`LogpumpError::Io`] if opening or seeking an existing file fails.
pub fn tail_file(path: &Path, count: usize) -> Result<Vec<String>, LogpumpError> {
    if count == 0 || !path.is_file() {
        return Ok(Vec::new());
    }

    let mut file = File::open(path).map_err(|source| LogpumpError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let file_len = file
        .seek(SeekFrom::End(0))
        .map_err(|source| LogpumpError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    if file_len == 0 {
        return Ok(Vec::new());
    }

    let mut pos = file_len;
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    let mut newlines: usize = 0;

    // Need `count + 1` newlines when the file ends with `\n` to guarantee `count` complete lines.
    while pos > 0 && newlines <= count {
        let read_len = pos.min(TAIL_CHUNK_BYTES);
        pos -= read_len;
        file.seek(SeekFrom::Start(pos))
            .map_err(|source| LogpumpError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        let mut buf = vec![0u8; read_len as usize];
        file.read_exact(&mut buf)
            .map_err(|source| LogpumpError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        newlines += buf.iter().filter(|&&b| b == b'\n').count();
        chunks.push(buf);
    }

    chunks.reverse();
    let total_len: usize = chunks.iter().map(Vec::len).sum();
    let mut combined = Vec::with_capacity(total_len);
    for chunk in chunks {
        combined.extend_from_slice(&chunk);
    }

    let text = String::from_utf8_lossy(&combined);
    let mut lines: Vec<String> = text.lines().map(ToString::to_string).collect();
    if lines.len() > count {
        let drop_n = lines.len() - count;
        lines.drain(..drop_n);
    }
    Ok(lines)
}

/// Reads the last `count` lines from `path`, backfilling from `rotated_path(path, 1)` when `path`
/// has fewer than `count` lines (matching `Supervisor.tail`).
///
/// # Errors
///
/// Returns [`LogpumpError::Io`] if reading either file fails.
pub fn tail_with_rotated(path: &Path, count: usize) -> Result<Vec<String>, LogpumpError> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let current = tail_file(path, count)?;
    if current.len() >= count {
        return Ok(current);
    }
    let need = count - current.len();
    let prev_path = rotated_path(path, 1);
    let mut prev = tail_file(&prev_path, need)?;
    prev.extend(current);
    Ok(prev)
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

async fn pump_stream<R>(reader: R, tx: mpsc::Sender<Vec<u8>>)
where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut buf_reader = BufReader::new(reader);
    let mut line = Vec::new();
    loop {
        line.clear();
        match buf_reader.read_until(b'\n', &mut line).await {
            Ok(0) => break,
            Ok(_) => {
                let owned = std::mem::take(&mut line);
                if tx.send(owned).await.is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}

fn open_append(path: &Path) -> Result<File, LogpumpError> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|source| LogpumpError::Io {
            path: path.to_path_buf(),
            source,
        })
}

fn remove_if_exists(path: &Path) -> Result<(), LogpumpError> {
    if path.exists() {
        fs::remove_file(path).map_err(|source| LogpumpError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    }
    Ok(())
}

/// Windows-safe file replacement (`std::fs::rename` does not overwrite existing targets on Windows).
fn replace_file(src: &Path, dst: &Path) -> Result<(), LogpumpError> {
    remove_if_exists(dst)?;
    fs::rename(src, dst).map_err(|source| LogpumpError::Io {
        path: dst.to_path_buf(),
        source,
    })
}
