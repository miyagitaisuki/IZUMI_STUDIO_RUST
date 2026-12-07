//! Hidden Quality Gate orchestrator (Tier 2 in `izumi-pipeline`).
//!
//! Runs after `--stage preview`:
//! 1. Explicitly releases any held [`GpuLeaseGuard`] so 16 GB VRAM/RAM is free before Critic.
//! 2. Executes offline Tier-1 checks in `izumi-gate` (rubric budget + Director asset contract).
//! 3. Short-circuits on Tier-1 Enforce failures without spending Critic tokens.
//! 4. Calls the configured Blind Critic HTTP endpoint (zero producer chat history).
//! 5. Persists the resulting [`Scorecard`] into `izumi-db` (`quality_scores`) and compares
//!    against the median-of-5 historical baseline for the same `(profile, rubric_version)`.
//! 6. Fails closed to [`QualityGateStatus::PendingHumanReview`] on network/API errors.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use izumi_db::{DbError, IzumiDb, QualityBaseline, QualityScoreInput};
use izumi_gate::rubric::{load_rubric, CriticSettings, PillarRule, RubricMode};
use izumi_gate::scorecard::{
    check_asset_contract, evaluate_media_budget, evaluate_scorecard, render_scorecard_markdown,
    AssetContract, AssetInventory, ScoreVerdict, Scorecard,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::lease_guard::GpuLeaseGuard;

/// Default window for historical median baseline comparison.
pub const DEFAULT_BASELINE_WINDOW: usize = 5;

/// Default timeout for Blind Critic HTTP calls (seconds).
pub const DEFAULT_CRITIC_TIMEOUT_SECS: u64 = 60;

/// Errors raised before or during telemetry persistence in the hidden quality gate.
#[derive(Debug, Error)]
pub enum QualityGateError {
    #[error("rubric error: {0}")]
    Rubric(String),

    #[error("database error: {0}")]
    Db(#[from] DbError),

    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Configuration for the Tier-2 Blind Critic HTTP endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlindCriticConfig {
    /// HTTP(S) endpoint accepting [`BlindCriticRequest`] and returning [`BlindCriticResponse`].
    pub endpoint: Option<String>,
    /// Optional Bearer API token (e.g. local Aoi token or cloud gateway secret).
    pub api_key: Option<String>,
    /// Request timeout in seconds (defaults to [`DEFAULT_CRITIC_TIMEOUT_SECS`]).
    pub timeout_secs: u64,
}

impl Default for BlindCriticConfig {
    fn default() -> Self {
        Self {
            endpoint: None,
            api_key: None,
            timeout_secs: DEFAULT_CRITIC_TIMEOUT_SECS,
        }
    }
}

/// Inputs to [`run_hidden_quality_gate`].
#[derive(Debug, Clone)]
pub struct QualityGateRequest {
    /// Target type: `"lesson"` or `"pr"`.
    pub target_type: String,
    /// Lesson code (e.g. `"biz-mail-ch4-2"`) or PR identifier (e.g. `"pr-94"`).
    pub target_id: String,
    /// Rubric profile name (e.g. `"japanese_lesson_v1"`, `"personal_memory_pet"`).
    pub profile: String,
    /// Optional on-disk rubrics directory overriding embedded defaults.
    pub rubrics_dir: Option<PathBuf>,
    /// Whether hard technical gates (audio QC, zero black frames, AST/TSX) passed.
    pub technical_passed: bool,
    /// Observed multi-modal asset inventory across all 4 layers.
    pub inventory: AssetInventory,
    /// Asset contract committed at Director stage.
    pub expected_contract: AssetContract,
    /// Asset contract actually delivered by Coder.
    pub delivered_contract: AssetContract,
    /// Preview frame paths (from `preview_manifest.json`) forwarded to Blind Media Critic.
    pub preview_frames: Vec<String>,
    /// Blind Critic endpoint configuration.
    pub critic: BlindCriticConfig,
}

/// Blind payload sent to the external/local Critic (strictly zero producer chat history).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlindCriticRequest {
    pub target_type: String,
    pub target_id: String,
    pub profile: String,
    pub rubric_version: String,
    pub pillars: BTreeMap<String, PillarRule>,
    pub critic_settings: CriticSettings,
    pub inventory: AssetInventory,
    pub preview_frames: Vec<String>,
}

/// Single pillar grade returned by the Blind Critic.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CriticPillarGrade {
    pub score: u32,
    #[serde(default)]
    pub notes: Vec<String>,
}

/// JSON response expected from the Blind Critic endpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlindCriticResponse {
    pub pillars: BTreeMap<String, CriticPillarGrade>,
}

/// Final pipeline control decision from the hidden quality gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum QualityGateStatus {
    /// Passed total score, pillar floors, media budget, and asset contract.
    Passed,
    /// Advisory profile recorded score & feedback without blocking.
    Advisory,
    /// Blocked pipeline due to technical gate, budget, contract drop, low score, or fail floor.
    Blocked,
    /// Fail-closed hold when Blind Critic is unreachable, unconfigured, or returned bad data.
    PendingHumanReview { reason: String },
}

/// Full outcome returned by [`run_hidden_quality_gate`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QualityGateOutcome {
    pub record_id: String,
    pub status: QualityGateStatus,
    pub scorecard: Option<Scorecard>,
    pub baseline: Option<QualityBaseline>,
    pub delta_vs_baseline: Option<f64>,
    pub markdown_report: String,
}

async fn call_blind_critic(
    cfg: &BlindCriticConfig,
    payload: &BlindCriticRequest,
) -> Result<BlindCriticResponse, String> {
    let endpoint = cfg
        .endpoint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "blind critic endpoint not configured".to_string())?;

    let timeout = Duration::from_secs(cfg.timeout_secs.max(1));
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|e| format!("failed to build HTTP client: {e}"))?;

    let mut req = client.post(endpoint).json(payload);
    if let Some(key) = cfg
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        req = req.bearer_auth(key);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("critic request failed: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("critic HTTP {status}: {body}"));
    }

    let parsed = resp
        .json::<BlindCriticResponse>()
        .await
        .map_err(|e| format!("invalid critic JSON response: {e}"))?;
    if parsed.pillars.is_empty() {
        return Err("critic returned empty pillars map".to_string());
    }
    Ok(parsed)
}

/// Runs the hidden quality gate after `--stage preview`, releasing `gpu_lease` first.
///
/// Taking `gpu_lease` by value guarantees the GPU/VRAM lease is released before calling
/// the Blind Critic. Network or schema failures from the Critic fail closed to
/// [`QualityGateStatus::PendingHumanReview`] and are still logged to `izumi-db`.
///
/// # Errors
///
/// Returns [`QualityGateError`] if the rubric cannot be loaded or `izumi-db` fails.
pub async fn run_hidden_quality_gate(
    req: &QualityGateRequest,
    gpu_lease: Option<GpuLeaseGuard>,
    db: &IzumiDb,
) -> Result<QualityGateOutcome, QualityGateError> {
    // 1. Always release GPU lease before invoking any Tier-2 Critic (16 GB RAM/VRAM rule).
    if let Some(guard) = gpu_lease {
        let lease_id = guard.lease_id().to_string();
        if let Err(err) = guard.release().await {
            tracing::warn!(
                %lease_id,
                %err,
                "failed to release GPU lease prior to blind critic; continuing safely"
            );
        }
    }

    // 2. Load rubric profile (disk override first, then built-in).
    let rubric =
        load_rubric(&req.profile, req.rubrics_dir.as_deref()).map_err(QualityGateError::Rubric)?;
    let baseline = db.quality_baseline(&rubric.name, &rubric.version, DEFAULT_BASELINE_WINDOW)?;

    // 3. Run offline Tier-1 checks in izumi-gate.
    let budget_violations = evaluate_media_budget(&rubric, &req.inventory);
    let contract_drops = if rubric.technical_gate.require_asset_contract_match {
        check_asset_contract(&req.expected_contract, &req.delivered_contract)
    } else {
        Vec::new()
    };

    let record_id = Uuid::new_v4().to_string();
    let asset_counts_json = serde_json::to_string(&req.inventory)?;

    // 4. Short-circuit hard technical failures (any mode) or Enforce Tier-1 failures.
    let budget_or_contract_failed = !budget_violations.is_empty() || !contract_drops.is_empty();
    if !req.technical_passed || (budget_or_contract_failed && rubric.mode == RubricMode::Enforce) {
        let empty_scores = BTreeMap::new();
        let card = evaluate_scorecard(
            &rubric,
            &empty_scores,
            req.technical_passed,
            budget_violations,
            contract_drops,
        );
        let markdown_report = render_scorecard_markdown(&card);
        let pillars_json = serde_json::to_string(&card.pillars)?;
        let db_input = QualityScoreInput {
            // CLONE_REASON: record_id returned in outcome and stored in DB
            id: record_id.clone(),
            // CLONE_REASON: owned target_type for DB insert
            target_type: req.target_type.clone(),
            // CLONE_REASON: owned target_id for DB insert
            target_id: req.target_id.clone(),
            // CLONE_REASON: owned profile name for DB insert
            profile: rubric.name.clone(),
            // CLONE_REASON: owned rubric version for DB insert
            rubric_version: rubric.version.clone(),
            total_score: card.total_score,
            passed: false,
            verdict: "FAIL".to_string(),
            asset_counts_json,
            pillars_json,
            critic_notes_json: "[]".to_string(),
        };
        db.record_quality_score(&db_input)?;
        return Ok(QualityGateOutcome {
            record_id,
            status: QualityGateStatus::Blocked,
            scorecard: Some(card),
            baseline,
            delta_vs_baseline: None,
            markdown_report,
        });
    }

    // 5. Call Tier-2 Blind Critic (fail-closed on network/schema error).
    let critic_req = BlindCriticRequest {
        // CLONE_REASON: serialize target_type in blind critic payload
        target_type: req.target_type.clone(),
        // CLONE_REASON: serialize target_id in blind critic payload
        target_id: req.target_id.clone(),
        // CLONE_REASON: serialize profile name in blind critic payload
        profile: rubric.name.clone(),
        // CLONE_REASON: serialize rubric version in blind critic payload
        rubric_version: rubric.version.clone(),
        // CLONE_REASON: serialize rubric pillars in blind critic payload
        pillars: rubric.pillars.clone(),
        // CLONE_REASON: serialize critic settings in blind critic payload
        critic_settings: rubric.critic.clone(),
        // CLONE_REASON: serialize asset inventory in blind critic payload
        inventory: req.inventory.clone(),
        // CLONE_REASON: serialize preview frame paths in blind critic payload
        preview_frames: req.preview_frames.clone(),
    };

    let critic_resp = match call_blind_critic(&req.critic, &critic_req).await {
        Ok(resp) => resp,
        Err(reason) => {
            let notes_json = serde_json::to_string(&vec![&reason])?;
            let db_input = QualityScoreInput {
                // CLONE_REASON: record_id returned in outcome and stored in DB
                id: record_id.clone(),
                // CLONE_REASON: owned target_type for DB insert
                target_type: req.target_type.clone(),
                // CLONE_REASON: owned target_id for DB insert
                target_id: req.target_id.clone(),
                // CLONE_REASON: owned profile name for DB insert
                profile: rubric.name.clone(),
                // CLONE_REASON: owned rubric version for DB insert
                rubric_version: rubric.version.clone(),
                total_score: 0,
                passed: false,
                verdict: "PENDING_HUMAN_REVIEW".to_string(),
                asset_counts_json,
                pillars_json: "[]".to_string(),
                critic_notes_json: notes_json,
            };
            db.record_quality_score(&db_input)?;
            let markdown_report = format!(
                "### Quality Gate — `{}` v{} (PENDING_HUMAN_REVIEW)\n\n- Lý do: {reason}\n",
                rubric.name, rubric.version
            );
            return Ok(QualityGateOutcome {
                record_id,
                status: QualityGateStatus::PendingHumanReview { reason },
                scorecard: None,
                baseline,
                delta_vs_baseline: None,
                markdown_report,
            });
        }
    };

    // 6. Combine Tier-1 + Tier-2 into Scorecard and persist to izumi-db.
    let mut raw_scores: BTreeMap<String, (u32, Vec<String>)> = BTreeMap::new();
    let mut all_notes: Vec<String> = Vec::new();
    for (pillar, grade) in critic_resp.pillars {
        all_notes.extend(grade.notes.iter().cloned());
        raw_scores.insert(pillar, (grade.score, grade.notes));
    }

    let card = evaluate_scorecard(
        &rubric,
        &raw_scores,
        req.technical_passed,
        budget_violations,
        contract_drops,
    );
    let delta_vs_baseline = baseline
        .as_ref()
        .map(|b| f64::from(card.total_score) - b.median_score);

    let (status, passed, verdict_str) = match card.verdict {
        ScoreVerdict::Pass => (QualityGateStatus::Passed, true, "PASS"),
        ScoreVerdict::Advisory => (QualityGateStatus::Advisory, false, "ADVISORY"),
        ScoreVerdict::Fail => (QualityGateStatus::Blocked, false, "FAIL"),
    };

    let markdown_report = render_scorecard_markdown(&card);
    let pillars_json = serde_json::to_string(&card.pillars)?;
    let critic_notes_json = serde_json::to_string(&all_notes)?;

    let db_input = QualityScoreInput {
        // CLONE_REASON: record_id returned in outcome and stored in DB
        id: record_id.clone(),
        // CLONE_REASON: owned target_type for DB insert
        target_type: req.target_type.clone(),
        // CLONE_REASON: owned target_id for DB insert
        target_id: req.target_id.clone(),
        // CLONE_REASON: owned profile name for DB insert
        profile: rubric.name.clone(),
        // CLONE_REASON: owned rubric version for DB insert
        rubric_version: rubric.version.clone(),
        total_score: card.total_score,
        passed,
        verdict: verdict_str.to_string(),
        asset_counts_json,
        pillars_json,
        critic_notes_json,
    };
    db.record_quality_score(&db_input)?;

    Ok(QualityGateOutcome {
        record_id,
        status,
        scorecard: Some(card),
        baseline,
        delta_vs_baseline,
        markdown_report,
    })
}
