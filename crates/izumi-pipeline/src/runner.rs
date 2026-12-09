use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

use crate::plan::{NativeStep, Step};
#[cfg(feature = "native-render")]
use crate::telemetry::{now_epoch_ms, TelemetryEvent};
use crate::telemetry::{parse_prefixed_line, TelemetrySink, JOB_ID_ENV};

/// Biến môi trường báo cho `opencut_ptc.py` biết mp4 vừa được Rust dựng (Mục 5.2).
pub const NATIVE_RENDERED_ENV: &str = "IZUMI_NATIVE_RENDERED_MP4";
/// Biến môi trường bật engine tts Rust trong `opencut_ptc.py` mà không đổi `args` golden.
pub const TTS_ENGINE_ENV: &str = "IZUMI_TTS_ENGINE";
/// Biến môi trường trỏ tới binary `izumi` cho `opencut_ptc.py --engine rust`.
pub const RUST_BIN_ENV: &str = "IZUMI_RUST_BIN";
/// Biến môi trường bật ghi trạng thái factory trong `opencut_ptc.py`.
const FACTORY_TRACK_ENV: &str = "OPENCUT_FACTORY_TRACK";

/// TTL của GPU lease giữ cho bước dựng bản cuối (giây), đủ cho một bài dài.
#[cfg(feature = "native-render")]
const RENDER_LEASE_TTL_SEC: u64 = 1800;

/// Dựng mp4 của bước render bằng `opencut-render` trong tiến trình, trước subprocess của bước.
/// Trả về đường dẫn mp4 cho `NATIVE_RENDERED_ENV`; fail-closed khi tắt `native-render`.
///
/// Bản cuối chọn NVENC cq25 chỉ khi giữ được GPU lease từ hub; mọi trường hợp khác rơi về x264 (có log).
#[cfg(feature = "native-render")]
async fn render_before_step(
    step: &Step,
    project: &Path,
    output: &Path,
    logs_dir: &Path,
    hub_url: &str,
    telemetry: Option<&TelemetrySink>,
) -> Result<Option<PathBuf>, RunnerError> {
    use izumi_media::video_encoder::{nvidia_gpu_present, VideoEncoder};
    use opencut_render::{h264_enabled, has_encoder, RenderOptions};

    use crate::video_encode::{pick_final_encoder, FinalPolicy};

    // CLONE_REASON: nhãn bước được chuyển vào closure/lỗi (sở hữu String)
    let label = step.label.clone();
    let nvenc_ok = has_encoder("h264_nvenc") && nvidia_gpu_present(10_000).await;
    let pick = pick_final_encoder(
        hub_url,
        RENDER_LEASE_TTL_SEC,
        nvenc_ok,
        FinalPolicy::NvencDefault,
    )
    .await;
    let codec = codec_for(pick.encoder, has_encoder("libx264") && h264_enabled());
    tracing::info!(step = %label, ?codec, "bản cuối native-render: encoder đã chọn");
    // Lease giữ GPU suốt lần render; giải phóng ngay sau khi có kết quả (kể cả lỗi).
    let lease = pick.lease;

    let project_owned = project.to_owned();
    let output_owned = output.to_owned();
    let options = RenderOptions {
        codec,
        ..RenderOptions::default()
    };
    let render_started = Instant::now();
    let rendered = tokio::task::spawn_blocking(move || {
        opencut_render::render_project_file(&project_owned, Some(&output_owned), &options, |_| {})
    })
    .await;
    let render_duration_ms =
        u64::try_from(render_started.elapsed().as_millis()).unwrap_or(u64::MAX);
    if let Some(lease) = lease {
        let _ = lease.release().await;
    }
    let report = rendered
        .map_err(|error| RunnerError::Native {
            // CLONE_REASON: nhãn bước được chuyển vào closure/lỗi (sở hữu String)
            label: label.clone(),
            message: error.to_string(),
        })?
        .map_err(|error| RunnerError::Native {
            // CLONE_REASON: nhãn bước được chuyển vào closure/lỗi (sở hữu String)
            label: label.clone(),
            message: error.to_string(),
        })?;

    let post = verify_rendered_output(&label, output, &report.output, 30_000).await?;
    let fallback_note = if nvenc_ok && matches!(pick.encoder, VideoEncoder::X264) {
        " (nvenc->x264 fallback)"
    } else {
        ""
    };
    let render_cmd = format!(
        "opencut-render {}x{} @{}fps{} -> {}",
        report.width,
        report.height,
        report.fps,
        fallback_note,
        report.output.display()
    );
    tracing::info!(
        step = %label,
        codec = %report.video_codec,
        frames = report.frames,
        fps = report.fps,
        duration_ms = render_duration_ms,
        output_bytes = post.size_bytes,
        "native opencut-render completed"
    );
    if let Some(sink) = telemetry {
        sink.emit(&TelemetryEvent::Ffmpeg {
            ts_ms: now_epoch_ms(),
            job_id: sink.job_id().to_string(),
            // CLONE_REASON: TelemetryEvent::Ffmpeg owns stage label string
            stage: label.clone(),
            command: render_cmd,
            // CLONE_REASON: TelemetryEvent::Ffmpeg owns codec string
            codec: Some(report.video_codec.clone()),
            duration_ms: render_duration_ms,
            output_bytes: post.size_bytes,
            output_frames: Some(report.frames),
        });
    }
    let log_path = logs_dir.join(format!("{}.native.json", sanitize_log_name(&step.label)));
    let payload = serde_json::json!({
        "render": report,
        "post_check": post,
    });
    let body = serde_json::to_string_pretty(&payload).map_err(|error| RunnerError::Native {
        // CLONE_REASON: nhãn bước được chuyển vào closure/lỗi (sở hữu String)
        label: label.clone(),
        message: error.to_string(),
    })?;
    tokio::fs::write(&log_path, body)
        .await
        .map_err(|source| RunnerError::Io {
            // CLONE_REASON: nhãn bước được chuyển vào closure/lỗi (sở hữu String)
            label: label.clone(),
            source,
        })?;
    Ok(Some(report.output))
}

/// Đổi encoder đã chọn sang `VideoCodec` của `opencut-render`.
/// NVENC giữ nguyên cq; x264 chỉ dùng khi FFmpeg có `libx264` và build cho phép H.264, ngược lại `Auto`.
#[cfg(feature = "native-render")]
fn codec_for(
    encoder: izumi_media::video_encoder::VideoEncoder,
    x264_ok: bool,
) -> opencut_render::VideoCodec {
    use izumi_media::video_encoder::VideoEncoder;
    use opencut_render::VideoCodec;

    match encoder {
        VideoEncoder::NvencHq { cq } => VideoCodec::NvencHq { cq },
        VideoEncoder::X264 if x264_ok => VideoCodec::X264,
        VideoEncoder::X264 => VideoCodec::Auto,
    }
}

#[cfg(all(test, feature = "native-render"))]
mod codec_map_tests {
    use super::codec_for;
    use izumi_media::video_encoder::{VideoEncoder, FINAL_CQ, PREVIEW_CQ};
    use opencut_render::VideoCodec;

    #[test]
    fn nvenc_keeps_preview_and_final_cq() {
        assert_eq!(
            codec_for(VideoEncoder::NvencHq { cq: PREVIEW_CQ }, false),
            VideoCodec::NvencHq { cq: 19 }
        );
        assert_eq!(
            codec_for(VideoEncoder::NvencHq { cq: FINAL_CQ }, true),
            VideoCodec::NvencHq { cq: 25 }
        );
    }

    #[test]
    fn x264_maps_to_x264_only_when_available() {
        assert_eq!(codec_for(VideoEncoder::X264, true), VideoCodec::X264);
        assert_eq!(codec_for(VideoEncoder::X264, false), VideoCodec::Auto);
    }
}

/// Kết quả hậu kiểm tệp MP4 ngay sau bước `opencut-render`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderPostCheck {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub duration_s: f64,
    pub has_audio: bool,
}

/// Kiểm tra thuần các thông số hậu kiểm render (dung lượng, thời lượng, luồng tiếng).
///
/// # Errors
/// Trả về thông báo lỗi khi tệp rỗng, thời lượng không hợp lệ, thiếu luồng tiếng,
/// hoặc lệch thời lượng vượt ngưỡng cho phép so với kỳ vọng.
pub fn validate_render_probe(
    size_bytes: u64,
    duration_s: f64,
    has_audio: bool,
    expected_duration_s: Option<f64>,
) -> Result<(), String> {
    if size_bytes == 0 {
        return Err("rendered video is empty (0 bytes)".to_string());
    }
    if !duration_s.is_finite() || duration_s <= 0.0 {
        return Err(format!("invalid rendered video duration: {duration_s}"));
    }
    if !has_audio {
        return Err("rendered video has no audio stream".to_string());
    }
    if let Some(expected) = expected_duration_s {
        if !expected.is_finite() || expected <= 0.0 {
            return Err(format!("invalid expected duration: {expected}"));
        }
        let tolerance = (expected * 0.01).max(2.0);
        let drift = (duration_s - expected).abs();
        if drift > tolerance {
            return Err(format!(
                "rendered duration {:.2}s drifts from {:.2}s (drift {:.2}s > {:.2}s)",
                duration_s, expected, drift, tolerance,
            ));
        }
    }
    Ok(())
}

/// Xác minh tệp đích tồn tại và khớp đường dẫn thực với đầu ra kỳ vọng.
///
/// # Errors
/// Trả về lỗi nếu tệp không tồn tại, không đọc được canonical path, hoặc khác đường dẫn kỳ vọng.
pub async fn verify_rendered_paths(expected: &Path, actual: &Path) -> Result<u64, String> {
    let meta = tokio::fs::metadata(actual)
        .await
        .map_err(|e| format!("rendered output missing {}: {e}", actual.display()))?;
    if !meta.is_file() {
        return Err(format!(
            "rendered output is not a file: {}",
            actual.display()
        ));
    }
    let exp_canon = tokio::fs::canonicalize(expected)
        .await
        .map_err(|e| format!("cannot canonicalize expected {}: {e}", expected.display()))?;
    let act_canon = tokio::fs::canonicalize(actual)
        .await
        .map_err(|e| format!("cannot canonicalize actual {}: {e}", actual.display()))?;
    if exp_canon != act_canon {
        return Err(format!(
            "rendered output {} does not match expected {}",
            act_canon.display(),
            exp_canon.display()
        ));
    }
    Ok(meta.len())
}

#[cfg(feature = "native-render")]
async fn verify_rendered_output(
    label: &str,
    expected: &Path,
    actual: &Path,
    timeout_ms: u64,
) -> Result<RenderPostCheck, RunnerError> {
    let size_bytes = verify_rendered_paths(expected, actual)
        .await
        .map_err(|message| RunnerError::Native {
            label: label.to_string(),
            message,
        })?;
    if size_bytes == 0 {
        return Err(RunnerError::Native {
            label: label.to_string(),
            message: "rendered video is empty (0 bytes)".to_string(),
        });
    }
    let duration_s = izumi_media::probe_duration_sec(actual, timeout_ms)
        .await
        .map_err(|err| RunnerError::Native {
            label: label.to_string(),
            message: format!("post-render duration probe failed: {err}"),
        })?;
    let has_audio = izumi_media::has_audio(actual, timeout_ms)
        .await
        .map_err(|err| RunnerError::Native {
            label: label.to_string(),
            message: format!("post-render audio probe failed: {err}"),
        })?;
    validate_render_probe(size_bytes, duration_s, has_audio, None).map_err(|message| {
        RunnerError::Native {
            label: label.to_string(),
            message,
        }
    })?;
    Ok(RenderPostCheck {
        path: actual.to_path_buf(),
        size_bytes,
        duration_s,
        has_audio,
    })
}

#[cfg(not(feature = "native-render"))]
async fn render_before_step(
    step: &Step,
    project: &Path,
    output: &Path,
    logs_dir: &Path,
    hub_url: &str,
    telemetry: Option<&TelemetrySink>,
) -> Result<Option<PathBuf>, RunnerError> {
    let _ = (project, output, logs_dir, hub_url, telemetry);
    Err(RunnerError::Native {
        // CLONE_REASON: RunnerError::Native owns the step label string.
        label: step.label.clone(),
        message: concat!(
            "native-render feature is disabled; rebuild izumi with ",
            "`--features native-render` (silent Python render fallback is disabled)",
        )
        .to_string(),
    })
}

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

    #[error("native step '{label}' failed: {message}")]
    Native { label: String, message: String },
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

/// Diệt cả nhóm tiến trình của một bước (Unix: `kill -KILL -- -<pgid>`; Windows: `taskkill /T`).
/// Đồng bộ để dùng được cả trong `Drop`. Lỗi bị bỏ qua: tiến trình có thể đã thoát.
fn kill_step_group(pid: u32) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(unix)]
    {
        // Mỗi bước được đặt làm trưởng nhóm (process_group(0)), nên pgid = pid.
        let _ = std::process::Command::new("kill")
            .args(["-KILL", "--", &format!("-{pid}")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// Giữ PID của bước đang chạy để diệt cả nhóm khi future bị huỷ giữa chừng (Chặng 1 · 1.2).
/// `kill_on_drop` của tokio chỉ diệt tiến trình trực tiếp, không diệt cháu.
pub(crate) struct StepGroupGuard {
    pub(crate) pid: Option<u32>,
}

impl Drop for StepGroupGuard {
    fn drop(&mut self) {
        if let Some(pid) = self.pid.take() {
            kill_step_group(pid);
        }
    }
}

/// Diệt cây tiến trình của bước rồi thu hồi tiến trình trực tiếp.
pub(crate) async fn kill_process_tree(child: &mut tokio::process::Child) {
    if let Some(pid) = child.id() {
        kill_step_group(pid);
    }
    let _ = child.kill().await;
    let _ = child.wait().await;
}

/// Chạy bước `native` trong tiến trình (Chặng 2 · Mục 2.1). Không spawn subprocess.
/// Báo cáo được ghi vào log dưới dạng JSON, để xem lại như log của bước subprocess.
/// Đồng bộ `lessons/<ten>/custom_scenes/*.tsx` sang `src/lesson/_custom_scenes/<ten>/`
/// và tái tạo `_custom_registry.generated.ts` (port 1-1 `sync_custom_scenes` trong `4_build.py`).
pub fn sync_custom_scenes(lesson_dir: &Path, intro_app: &Path) -> Result<(), std::io::Error> {
    let lesson_id = lesson_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "lesson".to_string());
    let src_dir = lesson_dir.join("custom_scenes");
    let custom_root = intro_app.join("src").join("lesson").join("_custom_scenes");
    let registry_file = intro_app
        .join("src")
        .join("lesson")
        .join("_custom_registry.generated.ts");

    let target_dir = custom_root.join(&lesson_id);
    if target_dir.exists() {
        std::fs::remove_dir_all(&target_dir)?;
    }

    let mut tsx_files = Vec::new();
    if src_dir.is_dir() {
        for entry in std::fs::read_dir(&src_dir)?.flatten() {
            let p = entry.path();
            if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("tsx") {
                tsx_files.push(p);
            }
        }
        tsx_files.sort();
    }
    if !tsx_files.is_empty() {
        std::fs::create_dir_all(&target_dir)?;
        for fp in &tsx_files {
            if let Some(name) = fp.file_name() {
                std::fs::copy(fp, target_dir.join(name))?;
            }
        }
    }

    let mut imports = Vec::new();
    let mut entries = Vec::new();
    let mut idx = 0usize;
    if custom_root.is_dir() {
        let mut ldirs = Vec::new();
        for entry in std::fs::read_dir(&custom_root)?.flatten() {
            let p = entry.path();
            if p.is_dir() {
                ldirs.push(p);
            }
        }
        ldirs.sort();
        for ldir in ldirs {
            let Some(lname) = ldir.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            let mut lfiles = Vec::new();
            for entry in std::fs::read_dir(&ldir)?.flatten() {
                let p = entry.path();
                if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("tsx") {
                    lfiles.push(p);
                }
            }
            lfiles.sort();
            for tsx in lfiles {
                let Some(stem) = tsx.file_stem().map(|n| n.to_string_lossy().into_owned()) else {
                    continue;
                };
                let var_name = format!("CustomScene_{idx}");
                idx += 1;
                let rel = format!("./_custom_scenes/{lname}/{stem}");
                imports.push(format!("import {var_name} from \"{rel}\";"));
                entries.push(format!("  \"{lname}/{stem}\": {var_name},"));
            }
        }
    }

    let mut out = String::from(
        "// Auto-generated by izumi-pipeline. Do not edit manually.\n\
         import type React from \"react\";\n",
    );
    for imp in &imports {
        out.push_str(imp);
        out.push('\n');
    }
    out.push_str(
        "\nexport const CUSTOM_SCENE_REGISTRY: Record<string, React.ComponentType<any>> = {\n",
    );
    for ent in &entries {
        out.push_str(ent);
        out.push('\n');
    }
    out.push_str("};\n");

    if let Some(parent) = registry_file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&registry_file, out)?;
    Ok(())
}

async fn run_native_step(
    step: &Step,
    native: &NativeStep,
    log_path: &Path,
    started: Instant,
    hub_url: &str,
) -> Result<StepRunResult, RunnerError> {
    let timeout_ms = step.timeout_s.saturating_mul(1000);
    let lesson_dir = match native {
        NativeStep::GateCoder { lesson_dir } => lesson_dir,
        NativeStep::QcVideo { video, short } => {
            let spec = izumi_media::video_qc::VideoSpec::lesson(*short);
            let report_path = izumi_media::video_qc::default_report_path(video);
            let result = izumi_media::video_qc::check_video(video, spec, &report_path, timeout_ms)
                .await
                .and_then(|report| {
                    if report.passed() {
                        Ok(())
                    } else {
                        Err(izumi_media::MediaError::QcFailed(
                            report_path.display().to_string(),
                        ))
                    }
                });
            return finish_in_process_step(step, result, log_path, started).await;
        }
        NativeStep::BrandConcat {
            brand_dir,
            clip,
            out,
        } => {
            let result = izumi_media::brand::concat(brand_dir, clip, out, timeout_ms).await;
            return finish_in_process_step(step, result, log_path, started).await;
        }
        NativeStep::Mix {
            audio_dir,
            video,
            out,
            mood,
            bgm_delay_s,
            events,
        } => {
            let sidecar = |suffix: &str| {
                events.as_ref().map(|stem| {
                    let mut path = stem.as_os_str().to_owned();
                    path.push(suffix);
                    PathBuf::from(path)
                })
            };
            let mut opts =
                // CLONE_REASON: MixOptions sở hữu đường dẫn, NativeStep chỉ được mượn
                izumi_media::mix::MixOptions::new(video.clone(), out.clone(), audio_dir.clone());
            // CLONE_REASON: MixOptions sở hữu mood
            opts.mood = Some(mood.clone());
            opts.bgm_delay_s = f64::from(*bgm_delay_s);
            opts.markers = sidecar(".markers.json");
            opts.ink_events = sidecar(".ink-events.json");
            opts.sfx_events = sidecar(".sfx-events.json");
            let result = izumi_media::mix::mix(&opts, timeout_ms).await;
            return finish_in_process_step(step, result, log_path, started).await;
        }
        NativeStep::BrandApply {
            brand_dir,
            video,
            out,
            short,
        } => {
            let result = izumi_media::brand::apply(brand_dir, video, out, *short, timeout_ms).await;
            return finish_in_process_step(step, result, log_path, started).await;
        }
        // `run_step` dựng mp4 trước subprocess; không đi qua đường này.
        NativeStep::OpencutRender { .. } => {
            return Err(RunnerError::Native {
                label: step.label.clone(),
                message: "opencut_render không chạy như bước native độc lập".to_string(),
            });
        }
        NativeStep::Assets2b {
            lesson_dir,
            repo_dir,
        } => {
            let result = run_assets2b_step(step, lesson_dir, repo_dir, hub_url).await;
            return finish_in_process_step(step, result, log_path, started).await;
        }
        NativeStep::VislibToml {
            lesson_dir,
            name,
            public_dir,
        } => {
            return run_vislib_toml_step(step, lesson_dir, name, public_dir, log_path, started)
                .await;
        }
        NativeStep::Thumbnail {
            lesson_dir,
            intro_app,
            repo_dir,
            node_bin,
            name,
            title,
            is_short,
        } => {
            let args = crate::thumbnail::ThumbnailRenderArgs {
                lesson_dir,
                intro_app,
                repo_dir,
                node_bin,
                name,
                title,
                is_short: *is_short,
                force: false,
                timeout_ms,
            };
            let result = crate::thumbnail::render_thumbnail(&args).await.map(|_| ());
            return finish_in_process_step(step, result, log_path, started).await;
        }
        NativeStep::BlenderShot {
            lesson_dir,
            spec_path,
            repo_dir,
            python_bin,
        } => {
            // Làm rỗng log của lần chạy trước; output của shot và dòng trạng thái được nối vào sau.
            tokio::fs::write(log_path, b"")
                .await
                .map_err(|source| RunnerError::Io {
                    // CLONE_REASON: RunnerError::Io sở hữu label
                    label: step.label.clone(),
                    source,
                })?;
            let result = run_blender_shot_step(
                step, lesson_dir, spec_path, repo_dir, python_bin, hub_url, log_path,
            )
            .await;
            return finish_logged_step(step, result, log_path, started).await;
        }
        NativeStep::Tts {
            lesson_dir,
            repo_dir,
            node_bin,
            name,
            title,
            level,
        } => {
            let mut cfg = crate::tts_stage::TtsStageConfig::from_env(
                lesson_dir.to_path_buf(),
                repo_dir.to_path_buf(),
                // CLONE_REASON: TtsStageConfig sở hữu node_bin, name, title, level
                node_bin.clone(),
                // CLONE_REASON: TtsStageConfig sở hữu name
                name.clone(),
                // CLONE_REASON: TtsStageConfig sở hữu title
                title.clone(),
                // CLONE_REASON: TtsStageConfig sở hữu level
                level.clone(),
                hub_url.to_string(),
            );
            cfg.timeout_ms = timeout_ms;
            let limit = Duration::from_millis(timeout_ms.max(1_000));
            let result =
                match tokio::time::timeout(limit, crate::tts_stage::run_tts_stage(&cfg)).await {
                    Ok(res) => res
                        .map(|out| format!("ok: {}", out.state_path.display()))
                        .map_err(|e| e.to_string()),
                    Err(_) => Err(format!("quá hạn {} giây", step.timeout_s)),
                };
            let log_body = match &result {
                Ok(msg) => format!("{msg}\n"),
                Err(err) => format!("{err}\n"),
            };
            tokio::fs::write(log_path, log_body)
                .await
                .map_err(|source| RunnerError::Io {
                    // CLONE_REASON: RunnerError::Io sở hữu label
                    label: step.label.clone(),
                    source,
                })?;
            return step_outcome(step, result.map(drop), log_path, started);
        }
        NativeStep::Scenes {
            lesson_dir,
            repo_dir,
            node_bin,
            name,
            intro_clip,
            outro_clip,
        } => {
            let mut cfg = crate::scenes_stage::ScenesStageConfig::from_env(
                lesson_dir.to_path_buf(),
                repo_dir.to_path_buf(),
                // CLONE_REASON: ScenesStageConfig sở hữu node_bin và name
                node_bin.clone(),
                // CLONE_REASON: ScenesStageConfig sở hữu name
                name.clone(),
                // CLONE_REASON: ScenesStageConfig sở hữu intro_clip
                intro_clip.clone(),
                // CLONE_REASON: ScenesStageConfig sở hữu outro_clip
                outro_clip.clone(),
            );
            cfg.timeout_ms = timeout_ms;
            let limit = Duration::from_millis(timeout_ms.max(1_000));
            let result = match tokio::time::timeout(
                limit,
                crate::scenes_stage::run_scenes_stage(&cfg),
            )
            .await
            {
                Ok(res) => res
                    .map(|out| {
                        format!(
                            "ok: {} (markers={}, retry={})",
                            out.project_path.display(),
                            out.markers,
                            out.retry
                        )
                    })
                    .map_err(|e| e.to_string()),
                Err(_) => Err(format!("quá hạn {} giây", step.timeout_s)),
            };
            let log_body = match &result {
                Ok(msg) => format!("{msg}\n"),
                Err(err) => format!("{err}\n"),
            };
            tokio::fs::write(log_path, log_body)
                .await
                .map_err(|source| RunnerError::Io {
                    // CLONE_REASON: RunnerError::Io sở hữu label
                    label: step.label.clone(),
                    source,
                })?;
            return step_outcome(step, result.map(drop), log_path, started);
        }
    };
    // CLONE_REASON: spawn_blocking cần sở hữu đường dẫn vào closure
    let dir = lesson_dir.clone();
    let report = tokio::task::spawn_blocking(move || izumi_gate::run_coder_gate(&dir, false, None))
        .await
        .map_err(|err| RunnerError::Native {
            // CLONE_REASON: RunnerError::Native sở hữu label
            label: step.label.clone(),
            message: err.to_string(),
        })?;

    let body = serde_json::to_string_pretty(&report).map_err(|err| RunnerError::Native {
        // CLONE_REASON: RunnerError::Native sở hữu label
        label: step.label.clone(),
        message: err.to_string(),
    })?;
    tokio::fs::write(log_path, body)
        .await
        .map_err(|source| RunnerError::Io {
            // CLONE_REASON: RunnerError::Io sở hữu label
            label: step.label.clone(),
            source,
        })?;

    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    if !report.passed {
        // Giống bước subprocess: `3_gate_coder.py` thoát 1 khi FAIL.
        return Err(RunnerError::NonZeroExit {
            // CLONE_REASON: RunnerError::NonZeroExit sở hữu label
            label: step.label.clone(),
            exit_code: 1,
            // CLONE_REASON: RunnerError::NonZeroExit sở hữu đường dẫn log
            log_path: log_path.to_path_buf(),
        });
    }
    Ok(StepRunResult {
        // CLONE_REASON: StepRunResult sở hữu label
        label: step.label.clone(),
        exit_code: 0,
        duration_ms,
        timed_out: false,
        // CLONE_REASON: StepRunResult sở hữu đường dẫn log
        log_path: log_path.to_path_buf(),
    })
}

/// Bước 2b trong tiến trình: `repo_dir` là `apps/opencut`, gốc dự án ở trên hai cấp.
async fn run_assets2b_step(
    step: &Step,
    lesson_dir: &Path,
    repo_dir: &Path,
    hub_url: &str,
) -> Result<(), String> {
    use crate::assets2b::{project_db_path, run, Assets2bConfig};

    let root = repo_dir.parent().and_then(Path::parent).unwrap_or(repo_dir);
    let cfg = Assets2bConfig::for_project(root, hub_url, None, None);
    let db = izumi_db::IzumiDb::open(&project_db_path(root)).map_err(|e| e.to_string())?;
    let limit = std::time::Duration::from_secs(step.timeout_s);
    match tokio::time::timeout(limit, run(lesson_dir, &cfg, &db)).await {
        Ok(result) => result.map(drop).map_err(|e| e.to_string()),
        Err(_) => Err(format!("quá hạn {} giây", step.timeout_s)),
    }
}

/// Bước dựng một shot Blender trong tiến trình (cache `scene_cache` + tự xin GPU lease).
async fn run_blender_shot_step(
    step: &Step,
    lesson_dir: &Path,
    spec_path: &Path,
    repo_dir: &Path,
    python_bin: &str,
    hub_url: &str,
    log_path: &Path,
) -> Result<(), String> {
    use crate::assets2b::project_db_path;
    use crate::blender::{run_one_shot, BlenderShotsConfig};

    let root = repo_dir.parent().and_then(Path::parent).unwrap_or(repo_dir);
    let mut cfg = BlenderShotsConfig::new(root, hub_url);
    cfg.python_bin = python_bin.to_string();
    cfg.timeout = std::time::Duration::from_secs(step.timeout_s.max(1));
    cfg.log_path = Some(log_path.to_path_buf());
    // CLONE_REASON: BlenderShotsConfig sở hữu cwd, Step chỉ được mượn
    cfg.cwd = Some(step.cwd.clone());
    let db = izumi_db::IzumiDb::open(&project_db_path(root)).map_err(|e| e.to_string())?;
    run_one_shot(lesson_dir, spec_path, &cfg, &db)
        .await
        .map(drop)
        .map_err(|e| e.to_string())
}

/// Ghi log và đổi kết quả của một bước chạy trong tiến trình.
async fn finish_in_process_step<E: std::fmt::Display>(
    step: &Step,
    result: Result<(), E>,
    log_path: &Path,
    started: Instant,
) -> Result<StepRunResult, RunnerError> {
    tokio::fs::write(log_path, status_line(&result))
        .await
        .map_err(|source| RunnerError::Io {
            // CLONE_REASON: RunnerError::Io sở hữu label
            label: step.label.clone(),
            source,
        })?;
    step_outcome(step, result, log_path, started)
}

/// Như [`finish_in_process_step`] nhưng nối trạng thái vào log đã có output của tiến trình con.
async fn finish_logged_step<E: std::fmt::Display>(
    step: &Step,
    result: Result<(), E>,
    log_path: &Path,
    started: Instant,
) -> Result<StepRunResult, RunnerError> {
    let line = status_line(&result);
    let appended = async {
        let mut file = tokio::fs::OpenOptions::new()
            .append(true)
            .open(log_path)
            .await?;
        file.write_all(line.as_bytes()).await?;
        file.flush().await
    };
    appended.await.map_err(|source| RunnerError::Io {
        // CLONE_REASON: RunnerError::Io sở hữu label
        label: step.label.clone(),
        source,
    })?;
    step_outcome(step, result, log_path, started)
}

fn status_line<E: std::fmt::Display>(result: &Result<(), E>) -> String {
    match result {
        Ok(()) => "ok\n".to_string(),
        Err(err) => format!("{err}\n"),
    }
}

fn step_outcome<E: std::fmt::Display>(
    step: &Step,
    result: Result<(), E>,
    log_path: &Path,
    started: Instant,
) -> Result<StepRunResult, RunnerError> {
    result.map_err(|err| RunnerError::Native {
        // CLONE_REASON: RunnerError::Native sở hữu label
        label: step.label.clone(),
        message: err.to_string(),
    })?;
    Ok(StepRunResult {
        // CLONE_REASON: StepRunResult sở hữu label
        label: step.label.clone(),
        exit_code: 0,
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        timed_out: false,
        log_path: log_path.to_path_buf(),
    })
}

/// Chạy bước `vislib_toml` trong tiến trình (Mục 4.6). Log do `izumi_pipeline::vislib_toml` ghi.
async fn run_vislib_toml_step(
    step: &Step,
    lesson_dir: &Path,
    name: &str,
    public_dir: &Path,
    log_path: &Path,
    started: Instant,
) -> Result<StepRunResult, RunnerError> {
    // CLONE_REASON: spawn_blocking cần sở hữu đường dẫn vào closure
    let (dir, lesson, public, log) = (
        lesson_dir.to_path_buf(),
        name.to_string(),
        public_dir.to_path_buf(),
        log_path.to_path_buf(),
    );
    let result = tokio::task::spawn_blocking(move || {
        crate::vislib_toml::run_vislib_toml(&dir, &lesson, &public, &log, &izumi_vislib::RealFs)
    })
    .await
    .map_err(|err| RunnerError::Native {
        // CLONE_REASON: RunnerError::Native sở hữu label
        label: step.label.clone(),
        message: err.to_string(),
    })?;

    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    match result {
        Ok(_) => Ok(StepRunResult {
            // CLONE_REASON: StepRunResult sở hữu label
            label: step.label.clone(),
            exit_code: 0,
            duration_ms,
            timed_out: false,
            // CLONE_REASON: StepRunResult sở hữu đường dẫn log
            log_path: log_path.to_path_buf(),
        }),
        Err(crate::vislib_toml::VislibTomlError::Rejected { .. }) => {
            Err(RunnerError::NonZeroExit {
                // CLONE_REASON: RunnerError::NonZeroExit sở hữu label
                label: step.label.clone(),
                exit_code: 1,
                // CLONE_REASON: RunnerError::NonZeroExit sở hữu đường dẫn log
                log_path: log_path.to_path_buf(),
            })
        }
        Err(err) => Err(RunnerError::Native {
            // CLONE_REASON: RunnerError::Native sở hữu label
            label: step.label.clone(),
            message: err.to_string(),
        }),
    }
}

/// Biến môi trường bổ sung cho bước `tts` để `opencut_ptc.py` chạy qua `izumi pipeline tts`
/// (cache `scene_cache` + GPU lease) mà vẫn giữ nguyên `args` cho golden `plan_parity`.
fn tts_env_overrides(
    step_label: &str,
    existing_engine: Option<&OsStr>,
    existing_bin: Option<&OsStr>,
    current_exe: Option<&Path>,
) -> Vec<(&'static str, OsString)> {
    if step_label != "tts" {
        return Vec::new();
    }
    let is_blank =
        |v: Option<&OsStr>| v.is_none_or(|s| s.to_str().is_some_and(|t| t.trim().is_empty()));
    let mut envs = Vec::new();
    if is_blank(existing_engine) {
        envs.push((TTS_ENGINE_ENV, OsString::from("rust")));
    }
    let izumi_exe = current_exe
        .filter(|_| is_blank(existing_bin))
        .filter(|exe| {
            exe.file_stem()
                .and_then(OsStr::to_str)
                .is_some_and(|stem| stem.eq_ignore_ascii_case("izumi"))
        });
    if let Some(exe) = izumi_exe {
        envs.push((RUST_BIN_ENV, exe.as_os_str().to_os_string()));
    }
    envs
}

fn arg_flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let prefix = format!("{flag}=");
    for (idx, arg) in args.iter().enumerate() {
        if let Some(val) = arg.strip_prefix(&prefix) {
            return Some(val);
        }
        if arg == flag {
            return args
                .get(idx + 1)
                .map(String::as_str)
                .filter(|v| !v.starts_with('-'));
        }
    }
    None
}

/// Hoàn tất đuôi render native (`<name>.qc.json`, `<name>.qbank.json`, `--short` và
/// `--factory-db`/`OPENCUT_FACTORY_TRACK=1`) để bỏ qua hẳn `opencut_ptc.py --render`.
///
/// Trả `Ok(None)` chỉ khi `<name>.tts.json` không tồn tại/hỏng hoặc thiếu `qc` object.
async fn try_complete_native_render_tail(
    step: &Step,
    output: &Path,
    factory_track_env: Option<&OsStr>,
) -> Result<Option<PathBuf>, RunnerError> {
    let Some(out_dir) = output.parent() else {
        return Ok(None);
    };
    let Some(stem) = output.file_stem().and_then(OsStr::to_str) else {
        return Ok(None);
    };
    if stem.is_empty() {
        return Ok(None);
    }
    let state_path = out_dir.join(format!("{stem}.tts.json"));
    let Ok(raw) = tokio::fs::read_to_string(&state_path).await else {
        return Ok(None);
    };
    let Ok(state) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Ok(None);
    };
    let Some(obj) = state.as_object() else {
        return Ok(None);
    };
    let Some(qc_orig) = obj.get("qc").filter(|v| v.is_object()) else {
        return Ok(None);
    };
    // CLONE_REASON: giữ bản sao qc để chèn thêm `short` khi có `--short`
    let mut qc = qc_orig.clone();

    let qbank_input = match obj.get("questions") {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::Array(items)) if items.is_empty() => None,
        Some(serde_json::Value::Array(items)) => {
            let Some(audio_str) = obj
                .get("audio")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return Ok(None);
            };
            Some((items, audio_str))
        }
        Some(_) => return Ok(None),
    };

    if step.args.iter().any(|arg| arg == "--short") {
        let vis_raw = arg_flag_value(&step.args, "--visuals")
            .filter(|v| *v != "auto" && !v.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| out_dir.join(format!("{stem}.visuals.json")));
        let vis_path = if vis_raw.is_relative() && !vis_raw.is_file() {
            step.cwd.join(&vis_raw)
        } else {
            vis_raw
        };
        let proj_path = obj
            .get("project")
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| out_dir.join(format!("{stem}.project.json")));
        let short_val = if vis_path.is_file() && proj_path.is_file() {
            match crate::short::make_short(&step.cwd, &vis_path, &proj_path, None).await {
                Ok(v) => v,
                Err(err) => serde_json::json!({ "error": err.to_string() }),
            }
        } else {
            serde_json::json!({
                "error": "needs --visuals (scenes) to pick a grammar point"
            })
        };
        if let Some(qc_map) = qc.as_object_mut() {
            qc_map.insert("short".to_string(), short_val);
        }
    }

    if let Some((items, audio_str)) = qbank_input {
        crate::qbank::write_qbank_manifest(out_dir, stem, items, Path::new(audio_str), &qc)
            .map_err(|err| RunnerError::Native {
                // CLONE_REASON: RunnerError::Native sở hữu nhãn bước
                label: step.label.clone(),
                message: err.to_string(),
            })?;
    }

    let mut body = serde_json::to_string_pretty(&qc).map_err(|err| RunnerError::Native {
        // CLONE_REASON: RunnerError::Native sở hữu nhãn bước
        label: step.label.clone(),
        message: err.to_string(),
    })?;
    body.push('\n');
    let qc_path = out_dir.join(format!("{stem}.qc.json"));
    tokio::fs::write(&qc_path, body)
        .await
        .map_err(|source| RunnerError::Io {
            // CLONE_REASON: RunnerError::Io sở hữu nhãn bước
            label: step.label.clone(),
            source,
        })?;

    let explicit_db = arg_flag_value(&step.args, "--factory-db")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let track_enabled =
        explicit_db.is_some() || factory_track_env.is_some_and(|v| v == OsStr::new("1"));
    if track_enabled {
        let db_path = explicit_db.unwrap_or_else(|| {
            let root = step
                .cwd
                .parent()
                .and_then(Path::parent)
                .unwrap_or(&step.cwd);
            crate::assets2b::project_db_path(root)
        });
        let title = arg_flag_value(&step.args, "--title")
            .or_else(|| obj.get("title").and_then(serde_json::Value::as_str))
            .unwrap_or(stem);
        let level = arg_flag_value(&step.args, "--level").unwrap_or("N5");
        let stem_own = stem.to_string();
        let title_own = title.to_string();
        let level_own = level.to_string();
        let out_dir_own = out_dir.to_path_buf();
        let output_own = output.to_path_buf();
        let _ = tokio::task::spawn_blocking(move || {
            crate::short::track_factory_render(
                db_path,
                &stem_own,
                &title_own,
                &level_own,
                &out_dir_own,
                &output_own,
                &qc,
            );
        })
        .await;
    }

    Ok(Some(qc_path))
}

/// Execute a single `Step` with per-step timeout, tree kill on timeout, and log streaming
/// into `<lesson_dir>/_logs/<step>.log` (Chặng 1 · Mục 1.2).
pub async fn run_step(
    step: &Step,
    lesson_dir: &Path,
    hub_url: &str,
) -> Result<StepRunResult, RunnerError> {
    run_step_with_telemetry(step, lesson_dir, hub_url, None).await
}

/// Thực thi một `Step` có gắn tùy chọn `TelemetrySink` để truyền `IZUMI_JOB_ID`
/// và thu nhận các dòng `@@IZUMI_TELEMETRY ` từ stderr tiến trình con.
pub(crate) async fn run_step_with_telemetry(
    step: &Step,
    lesson_dir: &Path,
    hub_url: &str,
    telemetry: Option<&TelemetrySink>,
) -> Result<StepRunResult, RunnerError> {
    let logs_dir = lesson_dir.join("_logs");
    fs::create_dir_all(&logs_dir).map_err(|source| RunnerError::LogDir {
        // CLONE_REASON: RunnerError::LogDir sở hữu đường dẫn cho thông báo lỗi
        path: logs_dir.clone(),
        source,
    })?;

    let log_path = logs_dir.join(format!("{}.log", sanitize_log_name(&step.label)));
    let started = Instant::now();

    // Mục 5.2 + Chặng 8: mp4 dựng trước bước subprocess; tắt feature sẽ fail-closed.
    let mut rendered_mp4: Option<PathBuf> = None;
    match &step.native {
        None => {}
        Some(NativeStep::OpencutRender { project, output }) => {
            rendered_mp4 =
                render_before_step(step, project, output, &logs_dir, hub_url, telemetry).await?;
            if let Some(mp4) = &rendered_mp4 {
                let factory_env = std::env::var_os(FACTORY_TRACK_ENV);
                if let Some(qc_path) =
                    try_complete_native_render_tail(step, mp4, factory_env.as_deref()).await?
                {
                    let note = format!(
                        "native render complete: {}\nqc written: {}\npython render tail skipped\n",
                        mp4.display(),
                        qc_path.display()
                    );
                    tokio::fs::write(&log_path, note)
                        .await
                        .map_err(|source| RunnerError::Io {
                            // CLONE_REASON: RunnerError::Io sở hữu nhãn bước
                            label: step.label.clone(),
                            source,
                        })?;
                    let duration_ms =
                        u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                    return Ok(StepRunResult {
                        // CLONE_REASON: StepRunResult sở hữu nhãn bước
                        label: step.label.clone(),
                        exit_code: 0,
                        duration_ms,
                        timed_out: false,
                        log_path,
                    });
                }
            }
        }
        Some(native) => return run_native_step(step, native, &log_path, started, hub_url).await,
    }

    // "audit preview" là bước gộp (`lesson.ts audit-preview`), cũng cần TSX đã đồng bộ.
    if matches!(step.label.as_str(), "dom audit" | "audit preview") {
        sync_custom_scenes(lesson_dir, &step.cwd).map_err(|source| RunnerError::Io {
            // CLONE_REASON: RunnerError::Io sở hữu tên bước khi đồng bộ custom_scenes lỗi
            label: step.label.clone(),
            source,
        })?;
    }

    let mut cmd = Command::new(&step.program);
    cmd.args(&step.args)
        .current_dir(&step.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);

    if let Some(path) = &rendered_mp4 {
        cmd.env(NATIVE_RENDERED_ENV, path);
    }
    if let Some(sink) = telemetry {
        cmd.env(JOB_ID_ENV, sink.job_id());
    }
    let current_exe = std::env::current_exe().ok();
    for (key, val) in tts_env_overrides(
        &step.label,
        std::env::var_os(TTS_ENGINE_ENV).as_deref(),
        std::env::var_os(RUST_BIN_ENV).as_deref(),
        current_exe.as_deref(),
    ) {
        cmd.env(key, val);
    }

    let mut child = cmd.spawn().map_err(|source| RunnerError::Spawn {
        // CLONE_REASON: RunnerError::Spawn sở hữu label & program
        label: step.label.clone(),
        // CLONE_REASON: RunnerError::Spawn sở hữu label & program
        program: step.program.clone(),
        source,
    })?;
    let mut group = StepGroupGuard { pid: child.id() };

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

    // Bước đã kết thúc (hoặc đã bị diệt): diệt nốt tiến trình cháu còn sót trong nhóm.
    if let Some(pid) = group.pid.take() {
        kill_step_group(pid);
    }

    let out_bytes = stdout_task.await.unwrap_or_default();
    let err_bytes = stderr_task.await.unwrap_or_default();
    if let Some(sink) = telemetry {
        let stderr_text = String::from_utf8_lossy(&err_bytes);
        for line in stderr_text.lines() {
            if let Some(ev) = parse_prefixed_line(line) {
                sink.emit(&ev);
            }
        }
    }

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
            native: None,
        };

        let res = run_step(&step, &tmp, "http://127.0.0.1:1")
            .await
            .expect("step succeeds");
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
            native: None,
        };

        let err = run_step(&step, &tmp, "http://127.0.0.1:1")
            .await
            .expect_err("must time out");
        assert!(matches!(err, RunnerError::TimedOut { .. }));

        let _ = fs::remove_dir_all(&tmp);
    }

    /// Trạng thái tiến trình trên Linux: `None` nếu không còn, `Some('Z')` nếu đã thoát nhưng chưa được thu hồi.
    /// Tiến trình zombie coi như đã chết (không còn chạy).
    #[cfg(target_os = "linux")]
    fn process_is_alive(pid: u32) -> bool {
        match fs::read_to_string(format!("/proc/{pid}/stat")) {
            Ok(stat) => stat
                .rsplit_once(')')
                .and_then(|(_, rest)| rest.trim_start().chars().next())
                .is_some_and(|state| state != 'Z'),
            Err(_) => false,
        }
    }

    /// Bước có một tiến trình con (`sleep 30`) do `sh` mở. Ghi PID của cháu vào `pid_file`.
    #[cfg(target_os = "linux")]
    fn grandchild_step(tmp: &Path, timeout_s: u64) -> (Step, PathBuf) {
        let pid_file = tmp.join("grandchild.pid");
        let script = format!("sleep 30 & echo $! > '{}'; wait", pid_file.display());
        let step = Step {
            label: "tree_step".to_string(),
            program: "sh".to_string(),
            args: vec!["-c".to_string(), script],
            cwd: tmp.to_path_buf(),
            needs_gpu: false,
            timeout_s,
            inputs: Vec::new(),
            outputs: Vec::new(),
            native: None,
        };
        (step, pid_file)
    }

    #[cfg(target_os = "linux")]
    async fn wait_for_pid(pid_file: &Path) -> u32 {
        for _ in 0..100 {
            if let Ok(text) = fs::read_to_string(pid_file) {
                if let Ok(pid) = text.trim().parse::<u32>() {
                    return pid;
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!(
            "không đọc được PID của tiến trình con từ {}",
            pid_file.display()
        );
    }

    /// Hết giờ phải diệt cả cây tiến trình, không chỉ tiến trình trực tiếp (Chặng 1 · 1.2).
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn timeout_kills_grandchild_processes_too() {
        let tmp = std::env::temp_dir().join(format!("izumi_runner_tree_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("create temp dir");

        let (step, pid_file) = grandchild_step(&tmp, 1);
        let err = run_step(&step, &tmp, "http://127.0.0.1:1")
            .await
            .expect_err("must time out");
        assert!(matches!(err, RunnerError::TimedOut { .. }));

        let pid = wait_for_pid(&pid_file).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(
            !process_is_alive(pid),
            "tiến trình cháu {pid} còn sống sau khi hết giờ"
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    /// Khi future bị huỷ giữa chừng (vd Ctrl+C làm dừng `select!`), cây tiến trình cũng phải chết.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn cancelled_step_kills_grandchild_processes_too() {
        let tmp = std::env::temp_dir().join(format!("izumi_runner_cancel_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("create temp dir");

        let (step, pid_file) = grandchild_step(&tmp, 60);
        let cancelled = tokio::time::timeout(
            Duration::from_millis(500),
            run_step(&step, &tmp, "http://127.0.0.1:1"),
        )
        .await;
        assert!(cancelled.is_err(), "bước phải còn chạy khi bị huỷ");

        let pid = wait_for_pid(&pid_file).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(
            !process_is_alive(pid),
            "tiến trình cháu {pid} còn sống sau khi bị huỷ"
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    /// Mục 1.2 tiêu chí xong: khi hết giờ, cả cây tiến trình (cháu) phải bị diệt.
    /// Cháu giữ pipe stdout/stderr; nếu chỉ diệt cha, `read_to_end` sẽ treo và
    /// `run_step` không trả về — nên bọc bằng timeout ngoài để test fail thay vì treo.
    #[tokio::test]
    async fn run_step_timeout_kills_grandchild_holding_pipes() {
        let tmp = std::env::temp_dir().join(format!("izumi_runner_pipes_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("create temp dir");

        #[cfg(windows)]
        let (prog, args) = (
            "cmd".to_string(),
            vec!["/C".to_string(), "ping -n 30 127.0.0.1 >nul".to_string()],
        );
        #[cfg(not(windows))]
        let (prog, args) = (
            "sh".to_string(),
            vec!["-c".to_string(), "sleep 30 & wait".to_string()],
        );

        let step = Step {
            label: "tree_step".to_string(),
            program: prog,
            args,
            cwd: tmp.clone(),
            needs_gpu: false,
            timeout_s: 1,
            inputs: Vec::new(),
            outputs: Vec::new(),
            native: None,
        };

        let res = tokio::time::timeout(
            Duration::from_secs(20),
            run_step(&step, &tmp, "http://127.0.0.1:1"),
        )
        .await
        .expect("run_step must return after timeout; grandchild must not keep pipes open");
        let err = res.expect_err("must time out");
        assert!(matches!(err, RunnerError::TimedOut { .. }));

        let _ = fs::remove_dir_all(&tmp);
    }

    /// Shot lỗi: log của bước giữ stdout, stderr và dòng lỗi; tiến trình con chạy trong `step.cwd`.
    #[tokio::test]
    async fn failing_blender_shot_keeps_child_output_in_step_log_and_runs_in_step_cwd() {
        let tmp = std::env::temp_dir().join(format!("izumi_runner_bl_log_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let repo_dir = tmp.join("apps").join("opencut");
        let package = tmp.join("packages").join("izumi_blender");
        let lesson = repo_dir.join("lessons").join("demo");
        let spec = lesson.join("blender_shots").join("shot_a.json");
        fs::create_dir_all(&package).expect("mkdir package");
        fs::create_dir_all(lesson.join("blender_shots")).expect("mkdir shots");
        fs::create_dir_all(lesson.join("_logs")).expect("mkdir logs");
        fs::create_dir_all(tmp.join("workspace")).expect("mkdir workspace");
        fs::write(&spec, r#"{"camera":"wide"}"#).expect("write spec");
        fs::write(lesson.join("_logs").join("blender_shot_a.log"), "stale\n").expect("old log");
        fs::write(
            package.join("cli.py"),
            "import sys\n\
             open('cwd-marker.txt', 'w').close()\n\
             print('out-marker')\n\
             print('err-marker', file=sys.stderr)\n\
             sys.exit(3)\n",
        )
        .expect("write fake cli");

        let python_bin = if cfg!(windows) { "python" } else { "python3" };
        let step = Step {
            label: "blender shot_a".to_string(),
            program: python_bin.to_string(),
            args: Vec::new(),
            cwd: repo_dir.clone(),
            needs_gpu: true,
            timeout_s: 60,
            inputs: Vec::new(),
            outputs: Vec::new(),
            native: Some(NativeStep::BlenderShot {
                lesson_dir: lesson.clone(),
                spec_path: spec,
                repo_dir: repo_dir.clone(),
                python_bin: python_bin.to_string(),
            }),
        };

        let err = run_step(&step, &lesson, "http://127.0.0.1:1")
            .await
            .expect_err("fake shot must fail");
        assert!(matches!(err, RunnerError::Native { .. }), "{err}");
        let log =
            fs::read_to_string(lesson.join("_logs").join("blender_shot_a.log")).expect("read log");
        assert!(log.contains("out-marker"), "{log}");
        assert!(log.contains("err-marker"), "{log}");
        assert!(log.contains("exit Some(3)"), "{log}");
        assert!(!log.contains("stale"), "{log}");
        assert!(repo_dir.join("cwd-marker.txt").is_file());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn sync_custom_scenes_copies_tsx_and_writes_registry() {
        let dir = std::env::temp_dir().join(format!("izumi_sync_cs_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let lesson = dir.join("lessons").join("try-n2-1-8");
        let intro = dir.join("apps").join("intro");
        std::fs::create_dir_all(lesson.join("custom_scenes")).expect("mkdir cs");
        std::fs::create_dir_all(&intro).expect("mkdir intro");
        std::fs::write(
            lesson.join("custom_scenes").join("DemoCard.tsx"),
            "export default function DemoCard() { return null; }\n",
        )
        .expect("write tsx");

        sync_custom_scenes(&lesson, &intro).expect("sync");
        let copied = intro.join("src/lesson/_custom_scenes/try-n2-1-8/DemoCard.tsx");
        assert!(copied.is_file());
        let reg = std::fs::read_to_string(intro.join("src/lesson/_custom_registry.generated.ts"))
            .expect("read registry");
        let exp = "import CustomScene_0 from \"./_custom_scenes/try-n2-1-8/DemoCard\";";
        assert!(reg.contains(exp));
        assert!(reg.contains("\"try-n2-1-8/DemoCard\": CustomScene_0,"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn validate_render_probe_rejects_empty_silent_and_drifted_video() {
        assert!(validate_render_probe(1024, 60.0, true, Some(60.5)).is_ok());
        assert!(validate_render_probe(0, 60.0, true, None).is_err());
        assert!(validate_render_probe(1024, 0.0, true, None).is_err());
        assert!(validate_render_probe(1024, f64::NAN, true, None).is_err());
        assert!(validate_render_probe(1024, 60.0, false, None).is_err());
        assert!(validate_render_probe(1024, 60.0, true, Some(70.0)).is_err());
    }

    #[tokio::test]
    async fn verify_rendered_paths_checks_existence_and_canonical_match() {
        let tmp = std::env::temp_dir().join(format!("izumi_render_paths_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("mkdir");
        let a = tmp.join("a.mp4");
        let b = tmp.join("b.mp4");
        fs::write(&a, b"fake-mp4").expect("write a");
        fs::write(&b, b"fake-mp4").expect("write b");

        assert_eq!(verify_rendered_paths(&a, &a).await.expect("same file"), 8);
        assert!(verify_rendered_paths(&a, &b).await.is_err());
        assert!(verify_rendered_paths(&a, &tmp.join("missing.mp4"))
            .await
            .is_err());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[cfg(not(feature = "native-render"))]
    #[tokio::test]
    async fn render_step_fails_closed_when_native_render_feature_is_off() {
        let tmp =
            std::env::temp_dir().join(format!("izumi_render_failclosed_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("mkdir");
        let step = Step {
            label: "render".to_string(),
            program: "python".to_string(),
            args: vec![],
            cwd: tmp.clone(),
            needs_gpu: true,
            timeout_s: 30,
            inputs: Vec::new(),
            outputs: Vec::new(),
            native: Some(NativeStep::OpencutRender {
                project: tmp.join("lesson.project.json"),
                output: tmp.join("lesson.mp4"),
            }),
        };
        let err = run_step(&step, &tmp, "http://127.0.0.1:1")
            .await
            .expect_err("must fail-closed without native-render");
        let msg = err.to_string();
        assert!(
            msg.contains("native-render feature is disabled"),
            "unexpected error: {msg}"
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn tts_env_overrides_defaults_to_rust_and_propagates_izumi_exe() {
        let izumi_exe = PathBuf::from("/opt/bin/izumi.exe");
        let envs = tts_env_overrides("tts", None, None, Some(&izumi_exe));
        assert_eq!(
            envs,
            vec![
                (TTS_ENGINE_ENV, OsString::from("rust")),
                (RUST_BIN_ENV, izumi_exe.into_os_string()),
            ]
        );
        let scenes = tts_env_overrides("scenes", None, None, Some(Path::new("/bin/izumi")));
        assert!(scenes.is_empty());
    }

    #[test]
    fn tts_env_overrides_respects_existing_env_and_skips_test_binaries() {
        let test_bin = PathBuf::from("/target/debug/deps/izumi_pipeline-abc123");
        let envs = tts_env_overrides("tts", Some(OsStr::new("python")), None, Some(&test_bin));
        assert!(envs.is_empty());

        let envs_blank = tts_env_overrides("tts", Some(OsStr::new("  ")), None, Some(&test_bin));
        assert_eq!(envs_blank, vec![(TTS_ENGINE_ENV, OsString::from("rust"))]);
    }

    #[tokio::test]
    async fn native_render_tail_writes_qc_and_skips_python_when_eligible() {
        let tmp = std::env::temp_dir().join(format!("izumi_render_tail_ok_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("mkdir");
        let tts_state = serde_json::json!({
            "questions": [],
            "qc": { "voice": { "ok": true }, "engine": { "ok": true } }
        });
        fs::write(tmp.join("demo.tts.json"), tts_state.to_string()).expect("write tts.json");

        let step = Step {
            label: "render".to_string(),
            program: "python".to_string(),
            args: vec!["scripts/opencut_ptc.py".to_string(), "--render".to_string()],
            cwd: tmp.clone(),
            needs_gpu: true,
            timeout_s: 30,
            inputs: Vec::new(),
            outputs: Vec::new(),
            native: None,
        };
        let mp4 = tmp.join("demo.mp4");
        let qc_path = try_complete_native_render_tail(&step, &mp4, None)
            .await
            .expect("ok")
            .expect("should skip python tail");
        assert_eq!(qc_path, tmp.join("demo.qc.json"));
        let written = fs::read_to_string(&qc_path).expect("read qc.json");
        assert!(written.ends_with('\n'));
        let parsed: serde_json::Value = serde_json::from_str(&written).expect("valid json");
        assert_eq!(parsed["voice"]["ok"], true);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn native_render_tail_falls_back_on_short_factory_or_qbank_questions() {
        let tmp = std::env::temp_dir().join(format!("izumi_render_tail_fb_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("mkdir");
        let mp4 = tmp.join("demo.mp4");
        let base_step = |args: Vec<String>| Step {
            label: "render".to_string(),
            program: "python".to_string(),
            args,
            cwd: tmp.clone(),
            needs_gpu: true,
            timeout_s: 30,
            inputs: Vec::new(),
            outputs: Vec::new(),
            native: None,
        };
        let render_step = base_step(vec!["--render".to_string()]);

        // 1. Missing or malformed .tts.json -> fallback
        let res = try_complete_native_render_tail(&render_step, &mp4, None)
            .await
            .expect("ok");
        assert!(res.is_none());
        fs::write(tmp.join("demo.tts.json"), "{bad json").expect("write bad");
        let res = try_complete_native_render_tail(&render_step, &mp4, None)
            .await
            .expect("ok");
        assert!(res.is_none());

        // 2. Non-object qc or invalid questions type -> fallback
        let null_qc = serde_json::json!({ "questions": [], "qc": null });
        fs::write(tmp.join("demo.tts.json"), null_qc.to_string()).expect("write null qc");
        let res = try_complete_native_render_tail(&render_step, &mp4, None)
            .await
            .expect("ok");
        assert!(res.is_none());

        let bad_q = serde_json::json!({ "questions": "bad", "qc": { "ok": true } });
        fs::write(tmp.join("demo.tts.json"), bad_q.to_string()).expect("write bad q");
        let res = try_complete_native_render_tail(&render_step, &mp4, None)
            .await
            .expect("ok");
        assert!(res.is_none());

        let clean_state = serde_json::json!({ "questions": [], "qc": { "ok": true } });
        fs::write(tmp.join("demo.tts.json"), clean_state.to_string()).expect("write clean");

        // 3. --short & --factory-db native (no fallback)
        let short_step = base_step(vec!["--short".to_string()]);
        let res = try_complete_native_render_tail(&short_step, &mp4, None)
            .await
            .expect("ok");
        assert_eq!(res, Some(tmp.join("demo.qc.json")));
        let short_qc = fs::read_to_string(tmp.join("demo.qc.json")).expect("read short qc");
        assert!(short_qc.contains("needs --visuals"));
        let _ = fs::remove_file(tmp.join("demo.qc.json"));

        let fdb_path = tmp.join("factory_eq.db");
        let fdb_eq = base_step(vec![format!("--factory-db={}", fdb_path.display())]);
        let res = try_complete_native_render_tail(&fdb_eq, &mp4, None)
            .await
            .expect("ok");
        assert_eq!(res, Some(tmp.join("demo.qc.json")));
        assert!(fdb_path.is_file());
        let _ = fs::remove_file(tmp.join("demo.qc.json"));

        let fdb_sep_path = tmp.join("factory_sep.db");
        let fdb_sep = base_step(vec![
            "--factory-db".to_string(),
            fdb_sep_path.display().to_string(),
        ]);
        let res = try_complete_native_render_tail(&fdb_sep, &mp4, None)
            .await
            .expect("ok");
        assert_eq!(res, Some(tmp.join("demo.qc.json")));
        assert!(fdb_sep_path.is_file());
        let _ = fs::remove_file(tmp.join("demo.qc.json"));

        let opencut_cwd = tmp.join("apps").join("opencut");
        fs::create_dir_all(&opencut_cwd).expect("mkdir opencut");
        let mut env_step = base_step(vec![]);
        env_step.cwd = opencut_cwd;
        let res = try_complete_native_render_tail(&env_step, &mp4, Some(OsStr::new("1")))
            .await
            .expect("ok");
        assert_eq!(res, Some(tmp.join("demo.qc.json")));
        assert!(tmp.join("workspace").join("opencut.db").is_file());
        let _ = fs::remove_file(tmp.join("demo.qc.json"));

        // 4. Non-empty QBank questions with missing/empty audio -> fallback
        let qbank_no_audio = serde_json::json!({
            "questions": [{ "id": 7323 }],
            "audio": "   ",
            "qc": { "voice": { "ok": true }, "engine": { "ok": true } }
        });
        fs::write(tmp.join("demo.tts.json"), qbank_no_audio.to_string()).expect("write qbank");
        let res = try_complete_native_render_tail(&render_step, &mp4, None)
            .await
            .expect("ok");
        assert!(res.is_none());
        assert!(!tmp.join("demo.qc.json").exists());

        // 4b. Non-empty QBank questions with valid audio -> writes demo.qbank.json and skips Python
        let qbank_ok = serde_json::json!({
            "questions": [{ "id": 7323 }],
            "audio": "demo.mp3",
            "qc": { "voice": { "ok": true }, "engine": { "ok": true } }
        });
        fs::write(tmp.join("demo.tts.json"), qbank_ok.to_string()).expect("write qbank ok");
        let res = try_complete_native_render_tail(&render_step, &mp4, None)
            .await
            .expect("ok");
        assert_eq!(res, Some(tmp.join("demo.qc.json")));
        let qbank_manifest = fs::read_to_string(tmp.join("demo.qbank.json")).expect("qbank.json");
        assert!(qbank_manifest.contains(r#""attach_audio""#));
        let _ = fs::remove_file(tmp.join("demo.qc.json"));
        let _ = fs::remove_file(tmp.join("demo.qbank.json"));

        // 5. Absent or null questions with object qc -> eligible to skip
        let no_q = serde_json::json!({ "qc": { "ok": true } });
        fs::write(tmp.join("demo.tts.json"), no_q.to_string()).expect("write no_q");
        let res = try_complete_native_render_tail(&render_step, &mp4, None)
            .await
            .expect("ok");
        assert_eq!(res, Some(tmp.join("demo.qc.json")));
        let _ = fs::remove_dir_all(&tmp);
    }
}
