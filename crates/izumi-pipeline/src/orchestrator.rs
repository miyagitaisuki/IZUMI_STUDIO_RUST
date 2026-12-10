use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use izumi_db::IzumiDb;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::clients::{ClientError, PipelineConfig};
use crate::layout_report::LayoutReport;
use crate::lease_guard::{acquire_gpu_or_fallback, LeaseError};
use crate::plan::{filter_existing_mix_args, BuildPlan, PlanError};
use crate::preview_manifest::PreviewManifest;
use crate::preview_stamp::{InputDigest, STAMP_PATH};
use crate::runner::{run_step_with_telemetry, RunnerError, StepRunResult};
use crate::schema::{SceneBundle, SchemaError};
use crate::telemetry::{
    now_epoch_ms, phase_for_step, write_job_summary_files, ResourceSampler, TelemetryEvent,
    TelemetrySink,
};

#[derive(Debug, Error)]
pub enum PipelineError {
    #[error("gate check failed with {errors} errors")]
    GateFailed { errors: usize },

    #[error("schema error: {0}")]
    Schema(#[from] SchemaError),

    #[error("plan error: {0}")]
    Plan(#[from] PlanError),

    #[error("runner error: {0}")]
    Runner(#[from] RunnerError),

    #[error("GPU lease error: {0}")]
    Lease(#[from] LeaseError),

    #[error("database error: {0}")]
    Db(#[from] izumi_db::DbError),

    #[error("client error: {0}")]
    Client(#[from] ClientError),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("preview gate failed: {reason}")]
    PreviewGateFailed { reason: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewGateReport {
    pub status: String,
    pub checked_images: usize,
    pub detail: String,
}

/// Đọc `summary.error_count` của `layout_report.json` (định dạng `LayoutReport` version 1 của
/// `lesson.ts check --audit-mode`). Fail-closed: JSON hỏng, `version != 1`, thiếu `summary`
/// hoặc thiếu `summary.error_count` đều trả lỗi, không coi là 0 lỗi.
pub fn dom_audit_error_count(raw: &str) -> Result<u64, String> {
    LayoutReport::parse(raw)
        .map(|report| report.summary.error_count)
        .map_err(|error| error.to_string())
}

fn is_preview_image_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp"
            )
        })
}

/// Cổng preview (Chặng 1 · Mục 1.5, không dùng Ollama theo Q5), fail-closed.
///
/// Đòi đủ: ảnh preview không rỗng trong `_preview/`, `layout_report.json` 0 lỗi,
/// `_preview/manifest.json` khớp file thật, và dấu băm đầu vào ([`InputDigest`])
/// trùng với đầu vào hiện tại. `override_reason` khác rỗng thì bỏ qua cổng.
///
/// # Errors
/// [`PipelineError::PreviewGateFailed`] khi thiếu hoặc lệch một điều kiện trên,
/// [`PipelineError::Io`] khi không đọc được file.
pub fn verify_preview_gate(
    lesson_dir: &Path,
    override_reason: Option<&str>,
) -> Result<PreviewGateReport, PipelineError> {
    if let Some(reason) = override_reason.map(str::trim).filter(|r| !r.is_empty()) {
        return Ok(PreviewGateReport {
            status: "overridden".to_string(),
            checked_images: 0,
            detail: format!("overridden: {reason}"),
        });
    }

    let preview_dir = lesson_dir.join("_preview");
    if !preview_dir.is_dir() {
        return Err(PipelineError::PreviewGateFailed {
            reason: format!(
                "missing {} — run `--stage preview` first",
                preview_dir.display()
            ),
        });
    }

    let mut image_count = 0usize;
    for entry in fs::read_dir(&preview_dir)? {
        let entry = entry?;
        let path = entry.path();
        if is_preview_image_ext(&path) {
            let meta = fs::metadata(&path)?;
            if meta.len() == 0 {
                return Err(PipelineError::PreviewGateFailed {
                    reason: format!("empty preview image (0 bytes): {}", path.display()),
                });
            }
            image_count += 1;
        }
    }
    if image_count == 0 {
        return Err(PipelineError::PreviewGateFailed {
            reason: format!(
                "no preview image files (.png/.jpg/.jpeg/.webp) found in {}",
                preview_dir.display()
            ),
        });
    }

    let layout_path = lesson_dir.join("layout_report.json");
    if !layout_path.is_file() {
        return Err(gate_failed(
            "missing layout_report.json — run `--stage preview` first".to_string(),
        ));
    }
    let raw = fs::read_to_string(&layout_path)?;
    match dom_audit_error_count(&raw) {
        Ok(0) => {}
        Ok(errors) => {
            return Err(gate_failed(format!(
                "layout_report.json has {errors} DOM audit error(s)"
            )));
        }
        Err(reason) => return Err(gate_failed(format!("layout_report.json: {reason}"))),
    }

    let manifest_path = preview_dir.join("manifest.json");
    if !manifest_path.is_file() {
        return Err(gate_failed(
            "missing _preview/manifest.json — run `--stage preview` first".to_string(),
        ));
    }
    let raw = fs::read_to_string(&manifest_path)?;
    PreviewManifest::parse(&raw)
        .and_then(|manifest| manifest.verify_frames(&preview_dir))
        .map_err(|e| gate_failed(format!("manifest.json: {e}")))?;

    let Some(stamp) = InputDigest::read_stamp(lesson_dir)? else {
        return Err(gate_failed(format!(
            "missing {STAMP_PATH} — run `--stage preview` (without `--from`) first"
        )));
    };
    let changed = InputDigest::compute(lesson_dir)?.changed_from(&stamp);
    if !changed.is_empty() {
        return Err(gate_failed(format!(
            "stale preview, inputs changed since it was built: {}",
            changed.join(", ")
        )));
    }

    Ok(PreviewGateReport {
        status: "pass".to_string(),
        checked_images: image_count,
        detail: format!("ok ({image_count} preview image(s))"),
    })
}

fn gate_failed(reason: String) -> PipelineError {
    PipelineError::PreviewGateFailed { reason }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildSummary {
    pub job_id: String,
    pub lesson_code: String,
    pub dry_run: bool,
    pub bundle_output: String,
    pub scene_count: usize,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanExecutionReport {
    pub job_id: Option<String>,
    pub lesson_id: String,
    pub dry_run: bool,
    pub total_duration_ms: u64,
    pub steps: Vec<StepRunResult>,
}

/// Execute a validated `BuildPlan` step by step without database persistence.
pub async fn run_plan_steps(
    plan: &BuildPlan,
    lesson_dir: &Path,
    from_step: Option<&str>,
    hub_url: &str,
    ollama_url: Option<&str>,
    dry_run: bool,
) -> Result<PlanExecutionReport, PipelineError> {
    run_plan_inner(
        plan, lesson_dir, None, from_step, hub_url, ollama_url, dry_run,
    )
    .await
}

/// Execute a validated `BuildPlan` and record every step (`started`/`finished`/`exit`/`duration`)
/// into `izumi-db` (`lesson_jobs` + `job_steps`, Chặng 1 · Mục 1.4).
pub async fn run_plan_with_db(
    plan: &BuildPlan,
    lesson_dir: &Path,
    db: &IzumiDb,
    from_step: Option<&str>,
    hub_url: &str,
    ollama_url: Option<&str>,
    dry_run: bool,
) -> Result<PlanExecutionReport, PipelineError> {
    run_plan_inner(
        plan,
        lesson_dir,
        Some(db),
        from_step,
        hub_url,
        ollama_url,
        dry_run,
    )
    .await
}

async fn run_plan_inner(
    plan: &BuildPlan,
    lesson_dir: &Path,
    db: Option<&IzumiDb>,
    from_step: Option<&str>,
    hub_url: &str,
    ollama_url: Option<&str>,
    dry_run: bool,
) -> Result<PlanExecutionReport, PipelineError> {
    plan.validate()?;
    let steps = match from_step {
        Some(label) => plan.slice_from(label)?,
        None => plan.steps.as_slice(),
    };

    let job_id = if let Some(database) = db {
        let id = Uuid::new_v4().to_string();
        let initial_status = if dry_run { "dry_run_ok" } else { "building" };
        database.create_job(&id, &plan.lesson_id, initial_status, None)?;
        Some(id)
    } else {
        None
    };

    if dry_run {
        return Ok(PlanExecutionReport {
            job_id,
            // CLONE_REASON: PlanExecutionReport sở hữu lesson_id
            lesson_id: plan.lesson_id.clone(),
            dry_run: true,
            total_duration_ms: 0,
            steps: Vec::new(),
        });
    }

    let telemetry_job_id = match &job_id {
        Some(id) => {
            // CLONE_REASON: telemetry_job_id sở hữu bản sao job_id cho sự kiện JSONL
            id.clone()
        }
        None => Uuid::new_v4().to_string(),
    };
    let sink = match TelemetrySink::open(lesson_dir, &telemetry_job_id) {
        Ok(s) => Some(s),
        Err(err) => {
            tracing::warn!(%err, "Khong mo duoc TelemetrySink; tiep tuc build");
            None
        }
    };
    let mut sampler = sink
        .as_ref()
        .map(|s| ResourceSampler::start(s.emitter(), Duration::from_secs(5), "job_start"));
    let job_started = Instant::now();
    if let Some(s) = &sink {
        s.emit_blocking(&TelemetryEvent::JobTimeline {
            ts_ms: now_epoch_ms(),
            // CLONE_REASON: sự kiện telemetry sở hữu job_id
            job_id: telemetry_job_id.clone(),
            // CLONE_REASON: sự kiện telemetry sở hữu lesson_id
            lesson: plan.lesson_id.clone(),
            phase: "job_start".to_string(),
            status: "started".to_string(),
            elapsed_ms: 0,
        });
    }

    let finalize_telemetry = |sink: &Option<TelemetrySink>,
                              sampler: &mut Option<ResourceSampler>,
                              status: &str,
                              phase: &str| {
        if let Some(rs) = sampler.take() {
            rs.stop();
        }
        if let Some(s) = sink {
            let elapsed_ms = u64::try_from(job_started.elapsed().as_millis()).unwrap_or(u64::MAX);
            s.emit_blocking(&TelemetryEvent::JobTimeline {
                ts_ms: now_epoch_ms(),
                // CLONE_REASON: sự kiện kết thúc job sở hữu job_id
                job_id: telemetry_job_id.clone(),
                // CLONE_REASON: sự kiện kết thúc job sở hữu lesson_id
                lesson: plan.lesson_id.clone(),
                phase: phase.to_string(),
                status: status.to_string(),
                elapsed_ms,
            });
            s.flush();
            let _ = write_job_summary_files(s.job_dir());
        }
    };

    let mut results = Vec::with_capacity(steps.len());
    let mut total_ms: u64 = 0;

    for raw_step in steps {
        let step = filter_existing_mix_args(raw_step);
        if let Some(ref rs) = sampler {
            rs.set_stage(&step.label);
        }
        let step_started = Instant::now();
        let start_ts_ms = now_epoch_ms();
        let phase = phase_for_step(&step.label);
        if let (Some(database), Some(jid)) = (db, job_id.as_deref()) {
            if let Err(err) = database.record_step_start(jid, &step.label) {
                finalize_telemetry(&sink, &mut sampler, "failed", "failed");
                return Err(PipelineError::Db(err));
            }
        }

        let guard = if step.needs_gpu && !owns_gpu_lease(&step, cfg!(feature = "native-render")) {
            match acquire_gpu_or_fallback(
                hub_url,
                ollama_url,
                &step.label,
                step.timeout_s.clamp(10, 3600),
                0,
            )
            .await
            {
                Ok(g) => g,
                Err(err) => {
                    let elapsed_ms =
                        u64::try_from(step_started.elapsed().as_millis()).unwrap_or(u64::MAX);
                    if let Some(s) = &sink {
                        s.emit_blocking(&TelemetryEvent::StagePerf {
                            ts_ms: now_epoch_ms(),
                            // CLONE_REASON: StagePerf sở hữu job_id
                            job_id: telemetry_job_id.clone(),
                            // CLONE_REASON: StagePerf sở hữu tên bước
                            stage: step.label.clone(),
                            phase: phase.to_string(),
                            start_ts_ms,
                            finish_ts_ms: now_epoch_ms(),
                            duration_ms: elapsed_ms,
                            status: "lease_failed".to_string(),
                            exit_code: None,
                        });
                    }
                    finalize_telemetry(&sink, &mut sampler, "failed", "failed");
                    if let (Some(database), Some(jid)) = (db, job_id.as_deref()) {
                        let _ = database.record_step_finish(
                            jid,
                            &step.label,
                            "lease_failed",
                            None,
                            elapsed_ms,
                            None,
                        );
                        let _ = database.update_job_status(jid, "failed", Some(&err.to_string()));
                    }
                    return Err(PipelineError::Lease(err));
                }
            }
        } else {
            None
        };

        let step_res = run_step_with_telemetry(&step, lesson_dir, hub_url, sink.as_ref()).await;

        if let Some(g) = guard {
            let _ = g.release().await;
        }

        match step_res {
            Ok(ok_res) => {
                if let Some(s) = &sink {
                    let finish_ts_ms = now_epoch_ms();
                    s.emit_blocking(&TelemetryEvent::StagePerf {
                        ts_ms: finish_ts_ms,
                        // CLONE_REASON: StagePerf sở hữu job_id
                        job_id: telemetry_job_id.clone(),
                        // CLONE_REASON: StagePerf sở hữu tên bước
                        stage: step.label.clone(),
                        phase: phase.to_string(),
                        start_ts_ms,
                        finish_ts_ms,
                        duration_ms: ok_res.duration_ms,
                        status: "done".to_string(),
                        exit_code: Some(ok_res.exit_code),
                    });
                }
                if let (Some(database), Some(jid)) = (db, job_id.as_deref()) {
                    let log_str = ok_res.log_path.display().to_string();
                    if let Err(err) = database.record_step_finish(
                        jid,
                        &step.label,
                        "done",
                        Some(ok_res.exit_code),
                        ok_res.duration_ms,
                        Some(&log_str),
                    ) {
                        finalize_telemetry(&sink, &mut sampler, "failed", "failed");
                        return Err(PipelineError::Db(err));
                    }
                }
                total_ms = total_ms.saturating_add(ok_res.duration_ms);
                tracing::warn!(
                    step = %step.label,
                    secs = step_started.elapsed().as_secs(),
                    "[time] bước xong"
                );
                results.push(ok_res);
            }
            Err(err) => {
                let elapsed_ms =
                    u64::try_from(step_started.elapsed().as_millis()).unwrap_or(u64::MAX);
                let (status, code, log_opt) = match &err {
                    RunnerError::TimedOut { log_path, .. } => {
                        ("timed_out", Some(124), Some(log_path.display().to_string()))
                    }
                    RunnerError::NonZeroExit {
                        exit_code,
                        log_path,
                        ..
                    } => (
                        "failed",
                        Some(*exit_code),
                        Some(log_path.display().to_string()),
                    ),
                    _ => ("failed", None, None),
                };
                if let Some(s) = &sink {
                    let finish_ts_ms = now_epoch_ms();
                    s.emit_blocking(&TelemetryEvent::StagePerf {
                        ts_ms: finish_ts_ms,
                        // CLONE_REASON: StagePerf sở hữu job_id
                        job_id: telemetry_job_id.clone(),
                        // CLONE_REASON: StagePerf sở hữu tên bước
                        stage: step.label.clone(),
                        phase: phase.to_string(),
                        start_ts_ms,
                        finish_ts_ms,
                        duration_ms: elapsed_ms,
                        status: status.to_string(),
                        exit_code: code,
                    });
                }
                finalize_telemetry(&sink, &mut sampler, status, "failed");
                if let (Some(database), Some(jid)) = (db, job_id.as_deref()) {
                    let _ = database.record_step_finish(
                        jid,
                        &step.label,
                        status,
                        code,
                        elapsed_ms,
                        log_opt.as_deref(),
                    );
                    let _ = database.update_job_status(jid, "failed", Some(&err.to_string()));
                }
                return Err(PipelineError::Runner(err));
            }
        }
    }

    finalize_telemetry(&sink, &mut sampler, "done", "completed");
    if let (Some(database), Some(jid)) = (db, job_id.as_deref()) {
        database.update_job_status(jid, "done", None)?;
    }

    Ok(PlanExecutionReport {
        job_id,
        // CLONE_REASON: PlanExecutionReport sở hữu lesson_id
        lesson_id: plan.lesson_id.clone(),
        dry_run: false,
        total_duration_ms: total_ms,
        steps: results,
    })
}

/// Ghi `scene_bundle.json` vào `build/`. Tách riêng để lỗi I/O được gắn job `failed` ở `run_build`.
fn write_build_bundle(
    build_dir: &Path,
    bundle_out: &Path,
    bundle: &SceneBundle,
) -> Result<(), PipelineError> {
    fs::create_dir_all(build_dir)?;
    let pretty = serde_json::to_string_pretty(bundle).map_err(SchemaError::Json)?;
    fs::write(bundle_out, pretty)?;
    Ok(())
}

pub async fn run_build(
    lesson_dir: &Path,
    cfg: &PipelineConfig,
    db: &IzumiDb,
    dry_run: bool,
) -> Result<BuildSummary, PipelineError> {
    let gate_report = izumi_gate::run_all_gates(lesson_dir, false, None);
    if !gate_report.passed {
        return Err(PipelineError::GateFailed {
            errors: gate_report.error_count,
        });
    }

    let bundle_src = lesson_dir.join("scene_bundle.json");
    let bundle = SceneBundle::load_from_file(&bundle_src)?;

    let job_id = Uuid::new_v4().to_string();
    db.create_job(&job_id, &bundle.lesson_code, "building", None)?;

    // Job đã ở trạng thái `building`: mọi lỗi sau đây phải chuyển job sang `failed`,
    // nếu không job sẽ kẹt ở `building` mãi (hồi quy từng có trước khi sửa).
    let build_dir = lesson_dir.join("build");
    let bundle_out: PathBuf = build_dir.join("scene_bundle.json");
    if let Err(err) = write_build_bundle(&build_dir, &bundle_out, &bundle) {
        let _ = db.update_job_status(&job_id, "failed", Some(&err.to_string()));
        return Err(err);
    }

    if !dry_run {
        let guard =
            match acquire_gpu_or_fallback(&cfg.hub_url, None, "izumi_pipeline", 600, 0).await {
                Ok(g) => g,
                Err(err) => {
                    let _ = db.update_job_status(&job_id, "failed", Some(&err.to_string()));
                    return Err(PipelineError::Lease(err));
                }
            };
        if let Some(g) = guard {
            tracing::info!(
                lease_id = %g.lease_id(),
                lesson = %bundle.lesson_code,
                "Acquired RAII GPU lease for build"
            );
            let _ = g.release().await;
        }
    }

    let final_status = if dry_run { "dry_run_ok" } else { "done" };
    db.update_job_status(&job_id, final_status, None)?;

    Ok(BuildSummary {
        job_id,
        lesson_code: bundle.lesson_code,
        dry_run,
        bundle_output: bundle_out.display().to_string(),
        scene_count: bundle.scenes.len(),
        status: final_status.to_string(),
    })
}

/// Bước tự xin GPU lease trong tiến trình thì vòng lặp không xin thêm (tránh lease kép):
/// `Assets2b` và `BlenderShot` luôn vậy, `OpencutRender` chỉ khi bật `native-render` (Mục 5.2).
fn owns_gpu_lease(step: &crate::plan::Step, native_render_enabled: bool) -> bool {
    match step.native {
        Some(crate::plan::NativeStep::Assets2b { .. })
        | Some(crate::plan::NativeStep::BlenderShot { .. }) => true,
        Some(crate::plan::NativeStep::OpencutRender { .. }) => native_render_enabled,
        _ => false,
    }
}

#[cfg(test)]
mod render_lease_tests {
    use super::*;
    use crate::plan::{NativeStep, Step};

    fn step(native: Option<NativeStep>) -> Step {
        Step {
            label: "render".into(),
            program: "python".into(),
            args: Vec::new(),
            cwd: PathBuf::from("."),
            needs_gpu: true,
            timeout_s: 900,
            inputs: Vec::new(),
            outputs: Vec::new(),
            native,
        }
    }

    fn render_native() -> NativeStep {
        NativeStep::OpencutRender {
            project: PathBuf::from("a.project.json"),
            output: PathBuf::from("a.mp4"),
        }
    }

    #[test]
    fn native_render_on_opencut_step_owns_lease() {
        assert!(owns_gpu_lease(&step(Some(render_native())), true));
    }

    #[test]
    fn native_render_off_keeps_subprocess_lease() {
        assert!(!owns_gpu_lease(&step(Some(render_native())), false));
    }

    #[test]
    fn blender_shot_always_owns_lease() {
        let shot = NativeStep::BlenderShot {
            lesson_dir: PathBuf::from("lessons/demo"),
            spec_path: PathBuf::from("lessons/demo/blender_shots/s1.json"),
            repo_dir: PathBuf::from("apps/opencut"),
            python_bin: "python".to_string(),
        };
        assert!(owns_gpu_lease(&step(Some(shot)), false));
    }

    #[test]
    fn other_native_steps_keep_subprocess_lease() {
        let gate = NativeStep::GateCoder {
            lesson_dir: PathBuf::from("."),
        };
        assert!(!owns_gpu_lease(&step(Some(gate)), true));
        assert!(!owns_gpu_lease(&step(None), true));
    }
}

#[cfg(test)]
mod preview_gate_tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("izumi_preview_gate_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    const MANIFEST_01: &str = r#"{"version": 1, "frames": [
      {"path": "01.png", "start": 0, "end": 6, "cues": [0, 0], "template": "title"}
    ]}"#;

    /// Thư mục bài qua được cổng: ảnh, layout report sạch, manifest và dấu băm.
    fn passing_lesson(tag: &str) -> PathBuf {
        let dir = temp_dir(tag);
        let preview = dir.join("_preview");
        fs::create_dir_all(&preview).expect("mkdir _preview");
        fs::write(preview.join("01.png"), b"PNGDATA").expect("write png");
        fs::write(preview.join("manifest.json"), MANIFEST_01).expect("write manifest");
        fs::write(dir.join("layout_report.json"), layout_report_json(0)).expect("write layout");
        fs::write(dir.join("project.yaml"), "target_duration_s: 600\n").expect("write yaml");
        stamp(&dir);
        dir
    }

    fn stamp(dir: &Path) {
        InputDigest::compute(dir)
            .and_then(|digest| digest.write_stamp(dir))
            .expect("write stamp");
    }

    fn assert_blocked(dir: &Path, needle: &str) {
        let err = verify_preview_gate(dir, None).expect_err("must fail");
        assert!(
            matches!(err, PipelineError::PreviewGateFailed { ref reason } if reason.contains(needle)),
            "expected '{needle}', got: {err}"
        );
    }

    #[test]
    fn missing_preview_dir_fails_gate() {
        let dir = temp_dir("missing");
        let err = verify_preview_gate(&dir, None).expect_err("must fail");
        assert!(matches!(err, PipelineError::PreviewGateFailed { .. }));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn zero_byte_png_fails_gate() {
        let dir = temp_dir("empty_png");
        let preview = dir.join("_preview");
        fs::create_dir_all(&preview).expect("mkdir _preview");
        fs::write(preview.join("01.png"), b"").expect("write 0 byte png");
        let err = verify_preview_gate(&dir, None).expect_err("must fail");
        assert!(matches!(err, PipelineError::PreviewGateFailed { .. }));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn valid_png_and_clean_layout_report_pass() {
        let dir = passing_lesson("valid");
        let report = verify_preview_gate(&dir, None).expect("must pass");
        assert_eq!(report.status, "pass");
        assert_eq!(report.checked_images, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn valid_jpeg_preview_frames_pass_gate() {
        let dir = passing_lesson("valid_jpg");
        let preview = dir.join("_preview");
        fs::rename(preview.join("01.png"), preview.join("01.jpg")).expect("rename");
        fs::write(
            preview.join("manifest.json"),
            MANIFEST_01.replace("01.png", "01.jpg"),
        )
        .expect("write manifest");
        let report = verify_preview_gate(&dir, None).expect("jpg must pass");
        assert_eq!(report.checked_images, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn changed_or_added_input_makes_preview_stale() {
        let dir = passing_lesson("stale");
        fs::write(dir.join("project.yaml"), "target_duration_s: 90\n").expect("edit yaml");
        assert_blocked(&dir, "project.yaml");
        stamp(&dir);
        fs::write(dir.join("storyboard.json"), "{}").expect("add storyboard");
        assert_blocked(&dir, "storyboard.json");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_manifest_or_stamp_fails_gate() {
        let dir = passing_lesson("no_stamp");
        InputDigest::remove_stamp(&dir).expect("remove stamp");
        assert_blocked(&dir, "inputs.sha256.json");
        fs::remove_file(dir.join("_preview").join("manifest.json")).expect("remove manifest");
        assert_blocked(&dir, "manifest.json");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Hình dạng `LayoutReport` version 1 như `dom-audit.ts` ghi ra (các trường không dùng tới giữ đủ).
    fn layout_report_json(error_count: u64) -> String {
        format!(
            r#"{{
  "version": 1,
  "visuals": "lesson.visuals.json",
  "aspect": "16:9",
  "viewport": {{"width": 1920, "height": 1080}},
  "safe_zone": {{}},
  "summary": {{"ok": {ok}, "total_scenes": 2, "passed_scenes": {passed}, "error_count": {error_count}, "warning_count": 0, "duration_ms": 1200}},
  "scenes": [
    {{"scene_index": 0, "template": "vn", "cue": 1, "frame": 30, "ok": true, "elements": [], "violations": []}}
  ]
}}"#,
            ok = error_count == 0,
            passed = if error_count == 0 { 2 } else { 1 },
        )
    }

    fn gate_with_layout(raw: &str) -> Result<PreviewGateReport, PipelineError> {
        // Mỗi lần gọi một thư mục riêng: test chạy song song nên không được dùng chung.
        static CASE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let case = CASE.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = passing_lesson(&format!("layout_case_{case}"));
        fs::write(dir.join("layout_report.json"), raw).expect("write layout");
        let result = verify_preview_gate(&dir, None);
        let _ = fs::remove_dir_all(&dir);
        result
    }

    #[test]
    fn dom_audit_errors_block_the_gate() {
        let err = gate_with_layout(&layout_report_json(3)).expect_err("3 errors must block");
        assert!(
            matches!(err, PipelineError::PreviewGateFailed { ref reason } if reason.contains("3 DOM audit error"))
        );
    }

    #[test]
    fn missing_summary_or_error_count_fails_closed() {
        let no_summary = r#"{"version": 1, "scenes": []}"#;
        assert!(gate_with_layout(no_summary).is_err());
        let no_count = r#"{"version": 1, "summary": {"ok": true}, "scenes": []}"#;
        let err = gate_with_layout(no_count).expect_err("missing error_count must block");
        assert!(
            matches!(err, PipelineError::PreviewGateFailed { ref reason } if reason.contains("summary.error_count"))
        );
    }

    #[test]
    fn unsupported_version_or_bad_json_fails_closed() {
        let v2 = layout_report_json(0).replace("\"version\": 1", "\"version\": 2");
        assert!(gate_with_layout(&v2).is_err());
        assert!(gate_with_layout("{not json").is_err());
        assert!(gate_with_layout(r#"{"summary": {"error_count": 0}}"#).is_err());
    }

    #[test]
    fn absent_layout_report_fails_gate() {
        let dir = passing_lesson("no_layout");
        fs::remove_file(dir.join("layout_report.json")).expect("remove layout");
        assert_blocked(&dir, "missing layout_report.json");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn override_reason_bypasses_missing_preview() {
        let dir = temp_dir("override");
        let report = verify_preview_gate(&dir, Some("manual review ok")).expect("override pass");
        assert_eq!(report.status, "overridden");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Gate manifest (Mục 5.6 PR 2): mỗi khung trong `manifest.json` phải là file có thật và không rỗng.
    /// `frame` là (tên file ghi ra, nội dung), hoặc None để không ghi file nào.
    fn gate_with_manifest(
        tag: &str,
        manifest_frame: &str,
        frame: Option<(&str, &[u8])>,
    ) -> Result<PreviewGateReport, PipelineError> {
        let dir = passing_lesson(tag);
        let preview = dir.join("_preview");
        if let Some((name, bytes)) = frame {
            fs::write(preview.join(name), bytes).expect("write frame");
        }
        let manifest = format!(
            r#"{{"version": 1, "frames": [
              {{"path": "{manifest_frame}", "start": 0, "end": 6, "cues": [0, 0], "template": "title"}}
            ]}}"#
        );
        fs::write(preview.join("manifest.json"), manifest).expect("write manifest");
        let result = verify_preview_gate(&dir, None);
        let _ = fs::remove_dir_all(&dir);
        result
    }

    #[test]
    fn manifest_frame_missing_or_empty_blocks_gate() {
        // Khung không tồn tại.
        let missing = gate_with_manifest("manifest_missing", "gone.png", None);
        assert!(matches!(
            missing,
            Err(PipelineError::PreviewGateFailed { ref reason }) if reason.contains("manifest.json")
        ));
        // Khung rỗng, tên không phải .png để không bị chặn bởi kiểm PNG chung.
        let empty = gate_with_manifest("manifest_empty", "frame.bin", Some(("frame.bin", b"")));
        assert!(matches!(
            empty,
            Err(PipelineError::PreviewGateFailed { ref reason }) if reason.contains("manifest.json")
        ));
    }

    #[test]
    fn manifest_with_existing_frames_passes_gate() {
        let report = gate_with_manifest("manifest_ok", "02.png", Some(("02.png", b"PNGDATA")))
            .expect("gate passes");
        assert_eq!(report.status, "pass");
        assert_eq!(report.checked_images, 2);
    }
}

/// F3: khôi phục test đường lỗi của `run_build` (đã bị xóa ở d2f260a khi refactor) và kiểm
/// trạng thái job `failed` thật trong DB. Các test này phải đỏ nếu job kẹt ở `building`.
#[cfg(test)]
mod run_build_error_tests {
    use super::*;
    use crate::clients::PipelineConfig;
    use crate::lease_guard::LeaseError;
    use crate::tests::sample_bundle;
    use axum::http::StatusCode;
    use izumi_db::IzumiDb;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("izumi_build_err_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("tạo thư mục tạm");
        dir
    }

    /// Ghi director_plan.json + scenes.json hợp lệ để gate qua.
    fn write_passing_gate_files(dir: &Path) {
        let plan = serde_json::json!({
            "lane": "creative",
            "total_cues": 1,
            "scenes": [{ "lane": "creative", "cues": [0] }],
            "shorts": []
        });
        fs::write(dir.join("director_plan.json"), plan.to_string()).expect("ghi plan");
        let scenes = serde_json::json!({
            "scenes": [{ "kind": "vislib", "overlay": "camera_viewfinder" }]
        });
        fs::write(dir.join("scenes.json"), scenes.to_string()).expect("ghi scenes");
    }

    fn write_valid_bundle(dir: &Path) {
        let json = serde_json::to_string_pretty(&sample_bundle()).expect("serialize bundle");
        fs::write(dir.join("scene_bundle.json"), json).expect("ghi bundle");
    }

    /// Hub giả luôn trả HTTP 500, để đường lease trả `LeaseError::Client`.
    async fn spawn_hub_500() -> String {
        let app = axum::Router::new().fallback(|| async { StatusCode::INTERNAL_SERVER_ERROR });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind hub giả");
        let addr = listener.local_addr().expect("địa chỉ hub giả");
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn empty_lesson_dir_fails_gate_and_creates_no_job() {
        let dir = temp_dir("empty");
        let db = IzumiDb::open_in_memory().expect("db trong bộ nhớ");

        let err = run_build(&dir, &PipelineConfig::default(), &db, true)
            .await
            .expect_err("thư mục rỗng phải trượt gate");
        assert!(matches!(err, PipelineError::GateFailed { errors } if errors >= 1));
        assert!(db.list_jobs(None, 10).expect("list jobs").is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn invalid_bundle_json_is_schema_error_and_no_job() {
        let dir = temp_dir("bad_json");
        write_passing_gate_files(&dir);
        fs::write(dir.join("scene_bundle.json"), "{không phải json").expect("ghi bundle hỏng");
        let db = IzumiDb::open_in_memory().expect("db trong bộ nhớ");

        let err = run_build(&dir, &PipelineConfig::default(), &db, true)
            .await
            .expect_err("bundle hỏng phải lỗi");
        assert!(matches!(err, PipelineError::Schema(_)), "got: {err:?}");
        assert!(db.list_jobs(None, 10).expect("list jobs").is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn missing_bundle_file_is_schema_io_error_and_no_job() {
        let dir = temp_dir("no_bundle");
        write_passing_gate_files(&dir);
        let db = IzumiDb::open_in_memory().expect("db trong bộ nhớ");

        let err = run_build(&dir, &PipelineConfig::default(), &db, true)
            .await
            .expect_err("thiếu bundle phải lỗi");
        assert!(matches!(err, PipelineError::Schema(_)), "got: {err:?}");
        assert!(db.list_jobs(None, 10).expect("list jobs").is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Hồi quy: ghi `build/` lỗi SAU khi job đã tạo phải đánh dấu job `failed`, không kẹt `building`.
    #[tokio::test]
    async fn build_dir_write_failure_marks_job_failed_not_stuck_building() {
        let dir = temp_dir("write_fail");
        write_passing_gate_files(&dir);
        write_valid_bundle(&dir);
        // File tên `build` làm create_dir_all thất bại.
        fs::write(dir.join("build"), "không phải thư mục").expect("tạo file chặn");
        let db = IzumiDb::open_in_memory().expect("db trong bộ nhớ");

        let err = run_build(&dir, &PipelineConfig::default(), &db, true)
            .await
            .expect_err("build/ không ghi được phải lỗi");
        assert!(matches!(err, PipelineError::Io(_)), "got: {err:?}");

        let jobs = db.list_jobs(None, 10).expect("list jobs");
        assert_eq!(jobs.len(), 1);
        assert_eq!(
            jobs[0].status, "failed",
            "job phải failed, không được kẹt building"
        );
        assert!(jobs[0].error_msg.is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Hub trả 500 khi xin lease: lỗi phải là `Lease(Client)` và job `failed` có thông báo lỗi.
    #[tokio::test]
    async fn hub_http_500_on_lease_marks_job_failed() {
        let dir = temp_dir("hub_500");
        write_passing_gate_files(&dir);
        write_valid_bundle(&dir);
        let db = IzumiDb::open_in_memory().expect("db trong bộ nhớ");
        let cfg = PipelineConfig {
            hub_url: spawn_hub_500().await,
            ..PipelineConfig::default()
        };

        let err = run_build(&dir, &cfg, &db, false)
            .await
            .expect_err("hub 500 phải làm build lỗi");
        assert!(
            matches!(err, PipelineError::Lease(LeaseError::Client(_))),
            "got: {err:?}"
        );

        let jobs = db.list_jobs(None, 10).expect("list jobs");
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].status, "failed");
        assert!(jobs[0].error_msg.is_some());
        let _ = fs::remove_dir_all(&dir);
    }
}
