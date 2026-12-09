use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use thiserror::Error;
use tokio::process::Command;

pub mod brand;
pub mod mix;
pub mod qc;
pub mod qc_report;
pub mod sounds;
pub mod units;
pub mod video_encoder;
pub mod video_qc;

pub const CONTACT_SHEET_RATIOS: [f64; 6] = [0.10, 0.25, 0.45, 0.65, 0.85, 0.95];
pub const DEFAULT_TARGET_LUFS: f64 = -16.0;

#[derive(Debug, Error)]
pub enum MediaError {
    #[error("invalid media duration: {0}")]
    InvalidDuration(f64),

    #[error("invalid tile width: {0}")]
    InvalidTileWidth(u32),

    #[error("invalid target LUFS (must be -70.0..=-5.0): {0}")]
    InvalidLufs(f64),

    #[error("command '{program}' timed out after {timeout_ms} ms")]
    Timeout { program: String, timeout_ms: u64 },

    #[error("command '{program}' failed to spawn: {source}")]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },

    #[error("command '{program}' exited with {status}: {stderr}")]
    CommandFailed {
        program: String,
        status: String,
        stderr: String,
    },

    #[error("failed to parse ffprobe duration: {0}")]
    ParseDuration(String),

    #[error("failed to parse loudnorm measurement: {0}")]
    ParseLoudness(String),

    #[error("invalid fps (must be 1..=240): {0}")]
    InvalidFps(u32),

    #[error("missing media file: {0}")]
    MissingFile(String),

    #[error("video QC failed, see {0}")]
    QcFailed(String),

    #[error("invalid probe result: {0}")]
    InvalidProbe(String),

    #[error("invalid events file '{path}': {reason}")]
    InvalidEvents { path: String, reason: String },

    #[error("i/o error at '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

pub fn compute_contact_sheet_timestamps(duration_sec: f64) -> Result<Vec<f64>, MediaError> {
    if !duration_sec.is_finite() || duration_sec <= 0.0 {
        return Err(MediaError::InvalidDuration(duration_sec));
    }
    Ok(CONTACT_SHEET_RATIOS
        .iter()
        .map(|ratio| (duration_sec * ratio * 1000.0).round() / 1000.0)
        .collect())
}

pub fn build_contact_sheet_args(
    input: &Path,
    output: &Path,
    duration_sec: f64,
    tile_width: u32,
) -> Result<Vec<String>, MediaError> {
    if !(64..=3840).contains(&tile_width) {
        return Err(MediaError::InvalidTileWidth(tile_width));
    }
    let timestamps = compute_contact_sheet_timestamps(duration_sec)?;
    let select_expr = timestamps
        .iter()
        .map(|ts| format!("lt(prev_pts*TB\\,{ts:.3})*gte(pts*TB\\,{ts:.3})"))
        .collect::<Vec<_>>()
        .join("+");
    let vf = format!("select='{select_expr}',scale={tile_width}:-1,tile=3x2");

    Ok(vec![
        "-y".to_string(),
        "-i".to_string(),
        input.display().to_string(),
        "-vf".to_string(),
        vf,
        "-frames:v".to_string(),
        "1".to_string(),
        "-fps_mode".to_string(),
        "vfr".to_string(),
        output.display().to_string(),
    ])
}

pub fn build_loudnorm_args(
    input: &Path,
    output: &Path,
    target_lufs: f64,
) -> Result<Vec<String>, MediaError> {
    if !target_lufs.is_finite() || !(-70.0..=-5.0).contains(&target_lufs) {
        return Err(MediaError::InvalidLufs(target_lufs));
    }
    let filter = format!("loudnorm=I={target_lufs:.1}:TP=-1.5:LRA=11");
    Ok(vec![
        "-y".to_string(),
        "-i".to_string(),
        input.display().to_string(),
        "-af".to_string(),
        filter,
        output.display().to_string(),
    ])
}

pub fn build_auto_duck_args(
    voice: &Path,
    bgm: &Path,
    output: &Path,
    target_lufs: f64,
) -> Vec<String> {
    let filter_complex = format!(
        "[1:a][0:a]sidechaincompress=threshold=0.02:ratio=6:attack=20:release=250[ducked];\
         [0:a][ducked]amix=inputs=2:duration=first:dropout_transition=2,\
         loudnorm=I={target_lufs:.1}:TP=-1.5:LRA=11[out]"
    );
    vec![
        "-y".to_string(),
        "-i".to_string(),
        voice.display().to_string(),
        "-i".to_string(),
        bgm.display().to_string(),
        "-filter_complex".to_string(),
        filter_complex,
        "-map".to_string(),
        "[out]".to_string(),
        output.display().to_string(),
    ]
}

pub fn parse_ffprobe_duration(stdout: &str) -> Result<f64, MediaError> {
    let trimmed = stdout.trim();
    let val = trimmed
        .parse::<f64>()
        .map_err(|_| MediaError::ParseDuration(trimmed.to_string()))?;
    if !val.is_finite() || val <= 0.0 {
        return Err(MediaError::InvalidDuration(val));
    }
    Ok(val)
}

/// ffmpeg của trộn tiếng và QC: biến `OPENCUT_FFMPEG` nếu có, không thì tìm trên PATH.
/// Bản đó có thể thiếu `libx264`, nên bước mã hoá hình ([`brand`]) luôn dùng `ffmpeg` trên PATH.
pub(crate) fn ffmpeg_program() -> String {
    std::env::var("OPENCUT_FFMPEG")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "ffmpeg".to_string())
}

/// Rút gọn câu lệnh FFmpeg phục vụ log có cấu trúc (tối đa `max_chars` ký tự).
pub(crate) fn format_ffmpeg_command(program: &str, args: &[String], max_chars: usize) -> String {
    let mut raw = String::from(program);
    for arg in args {
        raw.push(' ');
        raw.push_str(arg);
    }
    let mut chars = raw.chars();
    let mut out = String::new();
    for _ in 0..max_chars {
        match chars.next() {
            Some(ch) => out.push(ch),
            None => return out,
        }
    }
    if chars.next().is_some() {
        out.push_str("...");
    }
    out
}

/// Suy đoán đường dẫn file đầu ra từ đối số cuối cùng của FFmpeg (bỏ qua `-` / cờ `-...`).
pub(crate) fn infer_ffmpeg_output_path(args: &[String]) -> Option<&Path> {
    let last = args.last()?.trim();
    if last.is_empty() || last == "-" || last.starts_with('-') {
        return None;
    }
    Some(Path::new(last))
}

/// Chạy ffmpeg ghi đè đầu ra, chỉ in lỗi, kèm log thời lượng và dung lượng đầu ra.
pub(crate) async fn run_ffmpeg(
    program: &str,
    args: Vec<String>,
    timeout_ms: u64,
) -> Result<(), MediaError> {
    let output_path = infer_ffmpeg_output_path(&args).map(Path::to_path_buf);
    let mut full = vec!["-y".to_string(), "-v".to_string(), "error".to_string()];
    full.extend(args);
    let cmd_summary = format_ffmpeg_command(program, &full, 240);
    let started = Instant::now();
    let res = run_cmd(program, &full, timeout_ms).await;
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    match res {
        Ok(_) => {
            let output_bytes = match output_path.as_deref() {
                Some(path) => tokio::fs::metadata(path)
                    .await
                    .map(|m| m.len())
                    .unwrap_or(0),
                None => 0,
            };
            tracing::info!(
                target: "izumi_media::ffmpeg",
                command = %cmd_summary,
                duration_ms,
                output_bytes,
                "ffmpeg command completed"
            );
            Ok(())
        }
        Err(err) => {
            tracing::warn!(
                target: "izumi_media::ffmpeg",
                command = %cmd_summary,
                duration_ms,
                error = %err,
                "ffmpeg command failed"
            );
            Err(err)
        }
    }
}

/// Tạo thư mục cha của `out` nếu chưa có.
pub(crate) async fn create_parent(out: &Path) -> Result<(), MediaError> {
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|source| MediaError::Io {
                path: parent.display().to_string(),
                source,
            })?;
    }
    Ok(())
}

async fn run_cmd(program: &str, args: &[String], timeout_ms: u64) -> Result<String, MediaError> {
    let (stdout, _) = run_captured(program, args, timeout_ms).await?;
    Ok(stdout)
}

/// ffprobe: mọi luồng và thông tin container dưới dạng JSON.
pub(crate) async fn probe_streams(
    input: &Path,
    timeout_ms: u64,
) -> Result<serde_json::Value, MediaError> {
    let args: Vec<String> = [
        "-v",
        "error",
        "-show_streams",
        "-show_format",
        "-of",
        "json",
    ]
    .iter()
    .map(ToString::to_string)
    .chain([input.display().to_string()])
    .collect();
    let stdout = run_cmd("ffprobe", &args, timeout_ms).await?;
    serde_json::from_str(&stdout).map_err(|e| MediaError::InvalidProbe(e.to_string()))
}

/// Chạy một bộ lọc đo trên `input` và trả log (stderr) của ffmpeg.
pub(crate) async fn ffmpeg_log(
    input: &str,
    filter: &[&str],
    timeout_ms: u64,
) -> Result<String, MediaError> {
    let args: Vec<String> = ["-hide_banner", "-nostats", "-i", input]
        .iter()
        .chain(filter)
        .chain(&["-f", "null", "-"])
        .map(ToString::to_string)
        .collect();
    let (_, stderr) = run_captured(&ffmpeg_program(), &args, timeout_ms).await?;
    Ok(stderr)
}

async fn run_captured(
    program: &str,
    args: &[String],
    timeout_ms: u64,
) -> Result<(String, String), MediaError> {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).kill_on_drop(true);

    let output = tokio::time::timeout(Duration::from_millis(timeout_ms), cmd.output())
        .await
        .map_err(|_| MediaError::Timeout {
            program: program.to_string(),
            timeout_ms,
        })?
        .map_err(|source| MediaError::Spawn {
            program: program.to_string(),
            source,
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(MediaError::CommandFailed {
            program: program.to_string(),
            status: output.status.to_string(),
            stderr,
        });
    }

    Ok((
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    ))
}

pub async fn probe_duration_sec(input: &Path, timeout_ms: u64) -> Result<f64, MediaError> {
    let args = vec![
        "-v".to_string(),
        "error".to_string(),
        "-show_entries".to_string(),
        "format=duration".to_string(),
        "-of".to_string(),
        "default=noprint_wrappers=1:nokey=1".to_string(),
        input.display().to_string(),
    ];
    let stdout = run_cmd("ffprobe", &args, timeout_ms).await?;
    parse_ffprobe_duration(&stdout)
}

/// File có ít nhất một luồng tiếng không.
///
/// # Errors
/// ffprobe không chạy được hoặc báo lỗi.
pub async fn has_audio(input: &Path, timeout_ms: u64) -> Result<bool, MediaError> {
    let args: Vec<String> = [
        "-v",
        "error",
        "-select_streams",
        "a",
        "-show_entries",
        "stream=index",
        "-of",
        "csv=p=0",
    ]
    .iter()
    .map(ToString::to_string)
    .chain([input.display().to_string()])
    .collect();
    let stdout = run_cmd("ffprobe", &args, timeout_ms).await?;
    Ok(!stdout.trim().is_empty())
}

pub async fn generate_contact_sheet(
    input: &Path,
    output: &Path,
    tile_width: u32,
    timeout_ms: u64,
) -> Result<(), MediaError> {
    let duration = probe_duration_sec(input, timeout_ms.min(10_000)).await?;
    let args = build_contact_sheet_args(input, output, duration, tile_width)?;
    let _ = run_cmd("ffmpeg", &args, timeout_ms).await?;
    Ok(())
}

pub async fn normalize_audio(
    input: &Path,
    output: &Path,
    target_lufs: f64,
    timeout_ms: u64,
) -> Result<(), MediaError> {
    let args = build_loudnorm_args(input, output, target_lufs)?;
    let _ = run_cmd("ffmpeg", &args, timeout_ms).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_six_contact_sheet_timestamps() {
        let ts = compute_contact_sheet_timestamps(100.0).expect("valid timestamps");
        assert_eq!(ts, vec![10.0, 25.0, 45.0, 65.0, 85.0, 95.0]);
        assert!(compute_contact_sheet_timestamps(0.0).is_err());
        assert!(compute_contact_sheet_timestamps(-5.0).is_err());
        assert!(compute_contact_sheet_timestamps(f64::NAN).is_err());
    }

    #[test]
    fn builds_contact_sheet_args_with_fps_mode_vfr() {
        let args = build_contact_sheet_args(Path::new("in.mp4"), Path::new("sheet.png"), 60.0, 480)
            .expect("valid args");
        assert!(args.windows(2).any(|w| w == ["-fps_mode", "vfr"]));
        assert!(args.iter().any(|a| a.contains("tile=3x2")));
        assert!(args.iter().any(|a| a.contains("scale=480:-1")));
    }

    #[test]
    fn builds_loudnorm_and_duck_args() {
        let args = build_loudnorm_args(
            Path::new("in.wav"),
            Path::new("out.wav"),
            DEFAULT_TARGET_LUFS,
        )
        .expect("valid lufs");
        assert!(args.iter().any(|a| a.contains("loudnorm=I=-16.0")));
        assert!(build_loudnorm_args(Path::new("in.wav"), Path::new("out.wav"), 0.0).is_err());

        let duck = build_auto_duck_args(
            Path::new("voice.wav"),
            Path::new("bgm.wav"),
            Path::new("mix.wav"),
            DEFAULT_TARGET_LUFS,
        );
        assert!(duck.iter().any(|a| a.contains("sidechaincompress")));
    }

    #[test]
    fn parses_ffprobe_duration_output() {
        let dur = parse_ffprobe_duration("123.456\r\n").expect("valid duration");
        assert!((dur - 123.456).abs() < 1e-6);
        assert!(parse_ffprobe_duration("N/A").is_err());
    }
}

#[cfg(test)]
mod ffmpeg_telemetry_tests {
    use super::{format_ffmpeg_command, infer_ffmpeg_output_path};
    use std::path::Path;

    #[test]
    fn format_ffmpeg_command_truncates_safely() {
        let args = vec![
            "-i".to_string(),
            "in.mp4".to_string(),
            "out.mp4".to_string(),
        ];
        assert_eq!(
            format_ffmpeg_command("ffmpeg", &args, 64),
            "ffmpeg -i in.mp4 out.mp4"
        );
        assert_eq!(format_ffmpeg_command("ffmpeg", &args, 10), "ffmpeg -i ...");
    }

    #[test]
    fn infer_ffmpeg_output_path_skips_flags_and_stdout() {
        assert_eq!(
            infer_ffmpeg_output_path(&["-i".to_string(), "a.mp4".to_string(), "b.mp4".to_string()]),
            Some(Path::new("b.mp4"))
        );
        assert_eq!(
            infer_ffmpeg_output_path(&["-f".to_string(), "null".to_string(), "-".to_string()]),
            None
        );
        assert_eq!(infer_ffmpeg_output_path(&["-version".to_string()]), None);
    }
}
