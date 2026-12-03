use std::fs;
use std::path::{Path, PathBuf};

use izumi_db::IzumiDb;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::clients::{ClientError, PipelineConfig};
use crate::lease_guard::{acquire_gpu_or_fallback, LeaseError};
use crate::plan::{BuildPlan, PlanError};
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
    pub lesson_id: String,
    pub dry_run: bool,
    pub total_duration_ms: u64,
    pub steps: Vec<StepRunResult>,
}

/// Execute a validated `BuildPlan` step by step (Chặng 1 · Strangler Fig orchestrator).
/// Supports `--from <step>`, per-step timeout + tree-kill, `_logs/<step>.log`,
/// and RAII `GpuLeaseGuard` (with Ollama eviction & offline hub fallback) on `needs_gpu` steps.
pub async fn run_plan_steps(
    plan: &BuildPlan,
    lesson_dir: &Path,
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

    if dry_run {
        return Ok(PlanExecutionReport {
            // CLONE_REASON: PlanExecutionReport sở hữu lesson_id
            lesson_id: plan.lesson_id.clone(),
            dry_run: true,
            total_duration_ms: 0,
            steps: Vec::new(),
        });
    }

    let mut results = Vec::with_capacity(steps.len());
    let mut total_ms: u64 = 0;

    for step in steps {
        let guard = if step.needs_gpu {
            acquire_gpu_or_fallback(hub_url, ollama_url, &step.label, step.timeout_s, 0).await?
        } else {
            None
        };

        let step_res = run_step(step, lesson_dir).await;

        if let Some(g) = guard {
            let _ = g.release().await;
        }

        let ok_res = step_res?;
        total_ms = total_ms.saturating_add(ok_res.duration_ms);
        results.push(ok_res);
    }

    Ok(PlanExecutionReport {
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
