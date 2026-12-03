use std::fs;
use std::path::{Path, PathBuf};

use izumi_db::IzumiDb;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::clients::{ClientError, PipelineConfig};
use crate::lease_guard::{acquire_gpu_or_fallback, LeaseError};
use crate::plan::{filter_existing_mix_args, BuildPlan, PlanError};
use crate::runner::{run_step, RunnerError, StepRunResult};
use crate::schema::{SceneBundle, SchemaError};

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

/// Verify `<lesson_dir>/_preview/*.png` has at least one non-empty PNG and `layout_report.json`
/// (if present) reports zero errors (Chặng 1 · Mục 1.5, không dùng Ollama theo Q5).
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

    let mut png_count = 0usize;
    for entry in fs::read_dir(&preview_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("png") {
            let meta = fs::metadata(&path)?;
            if meta.len() == 0 {
                return Err(PipelineError::PreviewGateFailed {
                    reason: format!("empty preview image (0 bytes): {}", path.display()),
                });
            }
            png_count += 1;
        }
    }
    if png_count == 0 {
        return Err(PipelineError::PreviewGateFailed {
            reason: format!("no .png files found in {}", preview_dir.display()),
        });
    }

    let layout_path = lesson_dir.join("layout_report.json");
    if layout_path.is_file() {
        let raw = fs::read_to_string(&layout_path)?;
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            let errors = val
                .get("errors")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            if errors > 0 {
                return Err(PipelineError::PreviewGateFailed {
                    reason: format!("layout_report.json has {errors} DOM audit error(s)"),
                });
            }
        }
    }

    Ok(PreviewGateReport {
        status: "pass".to_string(),
        checked_images: png_count,
        detail: format!("ok ({png_count} preview PNG(s))"),
    })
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

    let mut results = Vec::with_capacity(steps.len());
    let mut total_ms: u64 = 0;

    for raw_step in steps {
        let step = filter_existing_mix_args(raw_step);
        if let (Some(database), Some(jid)) = (db, job_id.as_deref()) {
            database.record_step_start(jid, &step.label)?;
        }

        let guard = if step.needs_gpu {
            match acquire_gpu_or_fallback(hub_url, ollama_url, &step.label, step.timeout_s, 0).await
            {
                Ok(g) => g,
                Err(err) => {
                    if let (Some(database), Some(jid)) = (db, job_id.as_deref()) {
                        let _ = database.record_step_finish(
                            jid,
                            &step.label,
                            "lease_failed",
                            None,
                            0,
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

        let step_res = run_step(&step, lesson_dir).await;

        if let Some(g) = guard {
            let _ = g.release().await;
        }

        match step_res {
            Ok(ok_res) => {
                if let (Some(database), Some(jid)) = (db, job_id.as_deref()) {
                    let log_str = ok_res.log_path.display().to_string();
                    database.record_step_finish(
                        jid,
                        &step.label,
                        "done",
                        Some(ok_res.exit_code),
                        ok_res.duration_ms,
                        Some(&log_str),
                    )?;
                }
                total_ms = total_ms.saturating_add(ok_res.duration_ms);
                results.push(ok_res);
            }
            Err(err) => {
                if let (Some(database), Some(jid)) = (db, job_id.as_deref()) {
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
                    let _ = database.record_step_finish(
                        jid,
                        &step.label,
                        status,
                        code,
                        0,
                        log_opt.as_deref(),
                    );
                    let _ = database.update_job_status(jid, "failed", Some(&err.to_string()));
                }
                return Err(PipelineError::Runner(err));
            }
        }
    }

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

    let build_dir = lesson_dir.join("build");
    fs::create_dir_all(&build_dir)?;
    let bundle_out: PathBuf = build_dir.join("scene_bundle.json");
    let pretty = serde_json::to_string_pretty(&bundle).map_err(SchemaError::Json)?;
    fs::write(&bundle_out, pretty)?;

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
        let dir = temp_dir("valid");
        let preview = dir.join("_preview");
        fs::create_dir_all(&preview).expect("mkdir _preview");
        fs::write(preview.join("01.png"), b"PNGDATA").expect("write png");
        fs::write(dir.join("layout_report.json"), r#"{"errors": 0}"#).expect("write layout");

        let report = verify_preview_gate(&dir, None).expect("must pass");
        assert_eq!(report.status, "pass");
        assert_eq!(report.checked_images, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn override_reason_bypasses_missing_preview() {
        let dir = temp_dir("override");
        let report = verify_preview_gate(&dir, Some("manual review ok")).expect("override pass");
        assert_eq!(report.status, "overridden");
        let _ = fs::remove_dir_all(&dir);
    }
}
