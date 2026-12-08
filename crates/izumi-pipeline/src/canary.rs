//! Golden Canary runner & freezer for Blind Critic stability (`Phase 3.3`).
//!
//! Runs the Blind Critic against frozen preview frames + asset contracts stored outside Git
//! (default `workspace/canary/<name>/canary.json`), using an in-memory SQLite DB so calibration
//! runs never pollute production `workspace/opencut.db` baselines.
//!
//! Thresholds (locked Phase 3.3 spec):
//! - `|delta| < 3` pts: [`CanaryStatus::Pass`]
//! - `3 <= |delta| < 5` pts: [`CanaryStatus::Warning`] + automatic `N=2` re-run
//! - `|delta| >= 5` pts (or Critic/IO error): [`CanaryStatus::Fail`] (fail-closed)

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use izumi_db::IzumiDb;
use izumi_gate::rubric::load_rubric;
use izumi_gate::scorecard::{AssetContract, AssetInventory};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::quality_gate::{run_hidden_quality_gate, BlindCriticConfig, QualityGateRequest};

/// Schema version for `canary.json`.
pub const CANARY_SPEC_VERSION: u32 = 1;

/// Absolute score drift (in points) that triggers Warning + automatic `N=2` re-run.
pub const CANARY_WARN_DELTA: i32 = 3;

/// Absolute score drift (in points) that fails the Golden Canary check.
pub const CANARY_FAIL_DELTA: i32 = 5;

/// Errors raised while freezing or loading Golden Canary cases.
#[derive(Debug, Error)]
pub enum CanaryError {
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("invalid canary input: {0}")]
    Invalid(String),
}

/// Frozen Golden Canary specification persisted at `<canary_dir>/<name>/canary.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanarySpec {
    pub version: u32,
    pub name: String,
    pub profile: String,
    pub rubric_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course_tag: Option<String>,
    pub expected_score: u32,
    pub preview_frames: Vec<String>,
    pub inventory: AssetInventory,
    pub expected_contract: AssetContract,
    pub delivered_contract: AssetContract,
}

/// Inputs required to freeze a lesson into a Golden Canary directory.
#[derive(Debug, Clone)]
pub struct FreezeCanaryInput {
    pub name: String,
    pub profile: String,
    pub rubric_version: String,
    pub course_tag: Option<String>,
    pub expected_score: u32,
    pub source_preview_frames: Vec<PathBuf>,
    pub source_manifest: Option<PathBuf>,
    pub inventory: AssetInventory,
    pub expected_contract: AssetContract,
    pub delivered_contract: AssetContract,
}

/// Verdict of a single Golden Canary execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum CanaryStatus {
    Pass,
    Warning,
    Fail,
}

/// Outcome of running a single Golden Canary case.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanaryRunResult {
    pub name: String,
    pub profile: String,
    pub rubric_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course_tag: Option<String>,
    pub expected_score: u32,
    pub scores: Vec<u32>,
    pub mean_score: f64,
    pub max_abs_delta: i32,
    pub status: CanaryStatus,
    pub detail: String,
}

/// Pure drift evaluator implementing the locked `±3` Warning (`N=2`) / `>= ±5` Fail rule.
#[must_use]
pub fn evaluate_canary_drift(
    expected_score: u32,
    run1_score: u32,
    run2_score: Option<u32>,
) -> (CanaryStatus, i32, f64, String) {
    let exp = i64::from(expected_score);
    let r1 = i64::from(run1_score);
    let d1 = (r1 - exp).abs().min(i64::from(i32::MAX)) as i32;

    if d1 >= CANARY_FAIL_DELTA {
        return (
            CanaryStatus::Fail,
            d1,
            f64::from(run1_score),
            format!(
                "drift {d1} >= {CANARY_FAIL_DELTA} pts (got {run1_score}, exp {expected_score})"
            ),
        );
    }
    if d1 < CANARY_WARN_DELTA {
        return (
            CanaryStatus::Pass,
            d1,
            f64::from(run1_score),
            format!("within tolerance (drift {d1} pts < {CANARY_WARN_DELTA})"),
        );
    }

    let Some(r2_u32) = run2_score else {
        return (
            CanaryStatus::Fail,
            d1,
            f64::from(run1_score),
            format!("warning drift {d1} pts but N=2 re-run failed (fail-closed)"),
        );
    };
    let r2 = i64::from(r2_u32);
    let d2 = (r2 - exp).abs().min(i64::from(i32::MAX)) as i32;
    let max_delta = d1.max(d2);
    let mean = (f64::from(run1_score) + f64::from(r2_u32)) / 2.0;

    if d2 >= CANARY_FAIL_DELTA {
        (
            CanaryStatus::Fail,
            max_delta,
            mean,
            format!("N=2 fail: runs=[{run1_score}, {r2_u32}], expected={expected_score}"),
        )
    } else {
        (
            CanaryStatus::Warning,
            max_delta,
            mean,
            format!(
                "N=2 warn: runs=[{run1_score}, {r2_u32}], mean={mean:.1}, exp={expected_score}"
            ),
        )
    }
}

/// Freezes preview frames, optional `manifest.json`, and contracts into `<canary_root>/<name>/`.
///
/// # Errors
///
/// Returns [`CanaryError`] if inputs are empty/invalid or filesystem operations fail.
pub fn freeze_canary_case(
    canary_root: &Path,
    input: &FreezeCanaryInput,
) -> Result<PathBuf, CanaryError> {
    let name = input.name.trim();
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err(CanaryError::Invalid(format!(
            "invalid canary case name: '{}'",
            input.name
        )));
    }
    if input.expected_score > 100 {
        return Err(CanaryError::Invalid(format!(
            "expected_score {} must be in 0..=100",
            input.expected_score
        )));
    }
    if input.source_preview_frames.is_empty() {
        return Err(CanaryError::Invalid(
            "at least one preview frame is required to freeze a canary".to_string(),
        ));
    }

    let case_dir = canary_root.join(name);
    let preview_dst = case_dir.join("_preview");
    fs::create_dir_all(&preview_dst).map_err(|source| CanaryError::Io {
        // CLONE_REASON: capture path in CanaryError::Io
        path: preview_dst.clone(),
        source,
    })?;

    let mut frozen_rel_frames = Vec::with_capacity(input.source_preview_frames.len());
    let mut seen_names = HashSet::with_capacity(input.source_preview_frames.len());
    for src in &input.source_preview_frames {
        let meta = fs::metadata(src).map_err(|source| CanaryError::Io {
            // CLONE_REASON: capture path in CanaryError::Io
            path: src.clone(),
            source,
        })?;
        if !meta.is_file() || meta.len() == 0 {
            return Err(CanaryError::Invalid(format!(
                "preview frame missing or empty: {}",
                src.display()
            )));
        }
        let file_name = src.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
            CanaryError::Invalid(format!("invalid frame filename: {}", src.display()))
        })?;
        if !seen_names.insert(file_name.to_owned()) {
            return Err(CanaryError::Invalid(format!(
                "duplicate preview frame filename: '{file_name}'"
            )));
        }
        let dst = preview_dst.join(file_name);
        fs::copy(src, &dst).map_err(|source| CanaryError::Io { path: dst, source })?;
        frozen_rel_frames.push(format!("_preview/{file_name}"));
    }

    if let Some(manifest_src) = input.source_manifest.as_deref() {
        if manifest_src.is_file() {
            let manifest_dst = preview_dst.join("manifest.json");
            fs::copy(manifest_src, &manifest_dst).map_err(|source| CanaryError::Io {
                path: manifest_dst,
                source,
            })?;
        }
    }

    let spec = CanarySpec {
        version: CANARY_SPEC_VERSION,
        name: name.to_string(),
        // CLONE_REASON: owned profile name persisted in canary.json
        profile: input.profile.clone(),
        // CLONE_REASON: owned rubric version persisted in canary.json
        rubric_version: input.rubric_version.clone(),
        // CLONE_REASON: optional course_tag persisted in canary.json
        course_tag: input.course_tag.clone(),
        expected_score: input.expected_score,
        preview_frames: frozen_rel_frames,
        // CLONE_REASON: persist frozen AssetInventory snapshot
        inventory: input.inventory.clone(),
        // CLONE_REASON: persist frozen expected AssetContract snapshot
        expected_contract: input.expected_contract.clone(),
        // CLONE_REASON: persist frozen delivered AssetContract snapshot
        delivered_contract: input.delivered_contract.clone(),
    };

    let spec_path = case_dir.join("canary.json");
    let raw = serde_json::to_string_pretty(&spec)?;
    fs::write(&spec_path, format!("{raw}\n")).map_err(|source| CanaryError::Io {
        // CLONE_REASON: capture path in CanaryError::Io
        path: spec_path.clone(),
        source,
    })?;
    Ok(spec_path)
}

/// Discovers frozen `canary.json` cases under `canary_root`, sorted by folder name.
///
/// # Errors
///
/// Returns [`CanaryError`] if `canary_root` cannot be read or a `canary.json` is malformed.
pub fn discover_canary_cases(
    canary_root: &Path,
    profile_filter: Option<&str>,
    course_tag_filter: Option<&str>,
) -> Result<Vec<(PathBuf, CanarySpec)>, CanaryError> {
    if !canary_root.is_dir() {
        return Ok(Vec::new());
    }
    let mut dirs = Vec::new();
    for entry in fs::read_dir(canary_root).map_err(|source| CanaryError::Io {
        path: canary_root.to_path_buf(),
        source,
    })? {
        let entry = entry.map_err(|source| CanaryError::Io {
            path: canary_root.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if path.is_dir() && path.join("canary.json").is_file() {
            dirs.push(path);
        }
    }
    dirs.sort();

    let mut cases = Vec::new();
    for dir in dirs {
        let spec_path = dir.join("canary.json");
        let raw = fs::read_to_string(&spec_path).map_err(|source| CanaryError::Io {
            // CLONE_REASON: capture path in CanaryError::Io
            path: spec_path.clone(),
            source,
        })?;
        let spec: CanarySpec = serde_json::from_str(&raw)?;
        if spec.version != CANARY_SPEC_VERSION {
            return Err(CanaryError::Invalid(format!(
                "{}: unsupported canary version {} (expected {CANARY_SPEC_VERSION})",
                spec_path.display(),
                spec.version
            )));
        }
        if let Some(p) = profile_filter {
            if spec.profile != p {
                continue;
            }
        }
        if let Some(tag) = course_tag_filter {
            if spec.course_tag.as_deref() != Some(tag) {
                continue;
            }
        }
        cases.push((dir, spec));
    }
    Ok(cases)
}

fn fail_result(spec: &CanarySpec, scores: Vec<u32>, detail: String) -> CanaryRunResult {
    let mean_score = if scores.is_empty() {
        0.0
    } else {
        let sum: u64 = scores.iter().map(|s| u64::from(*s)).sum();
        sum as f64 / scores.len() as f64
    };
    CanaryRunResult {
        // CLONE_REASON: populate CanaryRunResult name
        name: spec.name.clone(),
        // CLONE_REASON: populate CanaryRunResult profile
        profile: spec.profile.clone(),
        // CLONE_REASON: populate CanaryRunResult rubric_version
        rubric_version: spec.rubric_version.clone(),
        // CLONE_REASON: populate CanaryRunResult course_tag
        course_tag: spec.course_tag.clone(),
        expected_score: spec.expected_score,
        scores,
        mean_score,
        max_abs_delta: CANARY_FAIL_DELTA,
        status: CanaryStatus::Fail,
        detail,
    }
}

async fn run_single_critic_score(req: &QualityGateRequest) -> Result<u32, String> {
    let mem_db = IzumiDb::open_in_memory().map_err(|e| format!("in-memory db error: {e}"))?;
    let outcome = run_hidden_quality_gate(req, None, &mem_db)
        .await
        .map_err(|e| format!("quality gate error: {e}"))?;
    match outcome.scorecard {
        Some(card) => Ok(card.total_score),
        None => Err(format!(
            "critic did not produce scorecard ({:?})",
            outcome.status
        )),
    }
}

/// Runs a single frozen Golden Canary case against the Blind Critic (`N=1`, auto `N=2` on Warning).
pub async fn run_canary_case(
    case_dir: &Path,
    spec: &CanarySpec,
    rubrics_dir: Option<&Path>,
    critic: &BlindCriticConfig,
    allow_rubric_mismatch: bool,
) -> CanaryRunResult {
    match load_rubric(&spec.profile, rubrics_dir) {
        Ok(active) if active.version != spec.rubric_version && !allow_rubric_mismatch => {
            return fail_result(
                spec,
                Vec::new(),
                format!(
                    "rubric version mismatch: canary={} active={} (re-freeze or pass flag)",
                    spec.rubric_version, active.version
                ),
            );
        }
        Err(err) => {
            return fail_result(spec, Vec::new(), format!("failed to load rubric: {err}"));
        }
        Ok(_) => {}
    }
    if spec.preview_frames.is_empty() {
        return fail_result(
            spec,
            Vec::new(),
            "canary.json has no preview_frames".to_string(),
        );
    }
    let mut resolved_frames = Vec::with_capacity(spec.preview_frames.len());
    for rel in &spec.preview_frames {
        let candidate = Path::new(rel);
        let full = if candidate.is_absolute() {
            candidate.to_path_buf()
        } else {
            case_dir.join(candidate)
        };
        let ok = fs::metadata(&full).is_ok_and(|m| m.is_file() && m.len() > 0);
        if !ok {
            return fail_result(
                spec,
                Vec::new(),
                format!("missing or empty frozen frame: {}", full.display()),
            );
        }
        resolved_frames.push(full.to_string_lossy().into_owned());
    }

    let req = QualityGateRequest {
        target_type: "lesson".to_string(),
        // CLONE_REASON: pass canary case name as target_id
        target_id: spec.name.clone(),
        // CLONE_REASON: pass canary profile to QualityGateRequest
        profile: spec.profile.clone(),
        rubrics_dir: rubrics_dir.map(Path::to_path_buf),
        technical_passed: true,
        // CLONE_REASON: pass frozen inventory to QualityGateRequest
        inventory: spec.inventory.clone(),
        // CLONE_REASON: pass frozen expected contract to QualityGateRequest
        expected_contract: spec.expected_contract.clone(),
        // CLONE_REASON: pass frozen delivered contract to QualityGateRequest
        delivered_contract: spec.delivered_contract.clone(),
        preview_frames: resolved_frames,
        // CLONE_REASON: pass critic configuration to QualityGateRequest
        critic: critic.clone(),
    };

    let run1 = match run_single_critic_score(&req).await {
        Ok(score) => score,
        Err(err) => return fail_result(spec, Vec::new(), format!("run 1 failed: {err}")),
    };
    let d1 = (i64::from(run1) - i64::from(spec.expected_score)).abs();
    let needs_rerun = d1 >= i64::from(CANARY_WARN_DELTA) && d1 < i64::from(CANARY_FAIL_DELTA);

    let (scores, run2_opt) = if needs_rerun {
        match run_single_critic_score(&req).await {
            Ok(score2) => (vec![run1, score2], Some(score2)),
            Err(err) => {
                return fail_result(
                    spec,
                    vec![run1],
                    format!("run 1 drift {d1} pts triggered N=2 re-run, but run 2 failed: {err}"),
                );
            }
        }
    } else {
        (vec![run1], None)
    };

    let (status, max_abs_delta, mean_score, detail) =
        evaluate_canary_drift(spec.expected_score, run1, run2_opt);
    CanaryRunResult {
        // CLONE_REASON: populate CanaryRunResult name
        name: spec.name.clone(),
        // CLONE_REASON: populate CanaryRunResult profile
        profile: spec.profile.clone(),
        // CLONE_REASON: populate CanaryRunResult rubric_version
        rubric_version: spec.rubric_version.clone(),
        // CLONE_REASON: populate CanaryRunResult course_tag
        course_tag: spec.course_tag.clone(),
        expected_score: spec.expected_score,
        scores,
        mean_score,
        max_abs_delta,
        status,
        detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("izumi_canary_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn evaluate_canary_drift_enforces_warn_3_and_fail_5_thresholds() {
        let (st, d, mean, _) = evaluate_canary_drift(82, 82, None);
        assert_eq!(st, CanaryStatus::Pass);
        assert_eq!(d, 0);
        assert!((mean - 82.0).abs() < 1e-9);

        let (st, d, _, _) = evaluate_canary_drift(82, 84, None);
        assert_eq!(st, CanaryStatus::Pass);
        assert_eq!(d, 2);

        let (st, d, mean, _) = evaluate_canary_drift(82, 85, Some(83));
        assert_eq!(st, CanaryStatus::Warning);
        assert_eq!(d, 3);
        assert!((mean - 84.0).abs() < 1e-9);

        let (st, d, _, _) = evaluate_canary_drift(82, 85, Some(77));
        assert_eq!(st, CanaryStatus::Fail);
        assert_eq!(d, 5);

        let (st, d, _, _) = evaluate_canary_drift(82, 77, None);
        assert_eq!(st, CanaryStatus::Fail);
        assert_eq!(d, 5);

        let (st, _, _, _) = evaluate_canary_drift(82, 85, None);
        assert_eq!(st, CanaryStatus::Fail);
    }

    #[test]
    fn freeze_and_discover_canary_cases_roundtrip_and_filter() {
        let dir = temp_dir("roundtrip");
        let src_dir = dir.join("lesson_src");
        fs::create_dir_all(&src_dir).expect("mkdir src");
        let f1 = src_dir.join("01-vn-cue0.jpg");
        let m1 = src_dir.join("manifest.json");
        fs::write(&f1, b"JPEGDATA").expect("write frame");
        fs::write(&m1, r#"{"version":1,"frames":[]}"#).expect("write manifest");

        let canary_root = dir.join("canary");
        let input = FreezeCanaryInput {
            name: "try-n2-1-8".to_string(),
            profile: "japanese_lesson_v1".to_string(),
            rubric_version: "1.1".to_string(),
            course_tag: Some("try-n2".to_string()),
            expected_score: 82,
            source_preview_frames: vec![f1],
            source_manifest: Some(m1),
            inventory: AssetInventory::default(),
            expected_contract: AssetContract::default(),
            delivered_contract: AssetContract::default(),
        };

        let spec_path = freeze_canary_case(&canary_root, &input).expect("freeze ok");
        assert!(spec_path.is_file());
        assert!(canary_root
            .join("try-n2-1-8/_preview/01-vn-cue0.jpg")
            .is_file());
        assert!(canary_root
            .join("try-n2-1-8/_preview/manifest.json")
            .is_file());

        let all = discover_canary_cases(&canary_root, Some("japanese_lesson_v1"), Some("try-n2"))
            .expect("discover");
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].1.expected_score, 82);

        let none = discover_canary_cases(&canary_root, Some("japanese_lesson_v1"), Some("biz"))
            .expect("discover filtered");
        assert!(none.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn freeze_rejects_empty_frames_and_invalid_name() {
        let dir = temp_dir("invalid");
        let bad = FreezeCanaryInput {
            name: "../escape".to_string(),
            profile: "japanese_lesson_v1".to_string(),
            rubric_version: "1.1".to_string(),
            course_tag: None,
            expected_score: 80,
            source_preview_frames: Vec::new(),
            source_manifest: None,
            inventory: AssetInventory::default(),
            expected_contract: AssetContract::default(),
            delivered_contract: AssetContract::default(),
        };
        assert!(freeze_canary_case(&dir, &bad).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
