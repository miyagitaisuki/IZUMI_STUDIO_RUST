use std::fs;
use std::path::{Path, PathBuf};

use izumi_db::IzumiDb;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::clients::{ClientError, HubLeaseClient, PipelineConfig};
use crate::schema::{SceneBundle, SchemaError};

#[derive(Debug, Error)]
pub enum PipelineError {
    #[error("gate check failed with {errors} errors")]
    GateFailed { errors: usize },

    #[error("schema error: {0}")]
    Schema(#[from] SchemaError),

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
        let lease_client = HubLeaseClient::new(&cfg.hub_url);
        let lease_id = match lease_client.acquire("izumi_pipeline", 600, 0).await {
            Ok(id) => id,
            Err(err) => {
                let _ = db.update_job_status(&job_id, "failed", Some(&err.to_string()));
                return Err(PipelineError::Client(err));
            }
        };
        tracing::info!(%lease_id, lesson = %bundle.lesson_code, "Acquired GPU lease for build");
        let _ = lease_client.release(&lease_id).await;
    }

    let final_status = if dry_run { "dry_run_ok" } else { "skeleton_ok" };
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
