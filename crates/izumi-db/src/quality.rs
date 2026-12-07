//! Telemetry ledger for Izumi Quality Engine (`quality_scores` table).
//!
//! Stores every lesson and PR Scorecard with its `(profile, rubric_version)` pair and
//! multi-modal asset counts so historical baselines never mix incompatible rubric versions.

use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::{DbError, IzumiDb};

/// Valid target types recorded in `quality_scores`.
const VALID_TARGET_TYPES: &[&str] = &["lesson", "pr"];

/// Valid gate verdicts recorded in `quality_scores`.
const VALID_VERDICTS: &[&str] = &["PASS", "ADVISORY", "FAIL", "PENDING_HUMAN_REVIEW"];

/// Input payload for inserting a new row into `quality_scores`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualityScoreInput {
    pub id: String,
    pub target_type: String,
    pub target_id: String,
    pub profile: String,
    pub rubric_version: String,
    pub total_score: u32,
    pub passed: bool,
    pub verdict: String,
    pub asset_counts_json: String,
    pub pillars_json: String,
    pub critic_notes_json: String,
}

/// Persisted row from `quality_scores`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualityScoreRecord {
    pub id: String,
    pub target_type: String,
    pub target_id: String,
    pub profile: String,
    pub rubric_version: String,
    pub total_score: u32,
    pub passed: bool,
    pub verdict: String,
    pub asset_counts_json: String,
    pub pillars_json: String,
    pub critic_notes_json: String,
    pub created_at: String,
}

/// Historical baseline computed over top passing scores for a `(profile, rubric_version)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QualityBaseline {
    pub profile: String,
    pub rubric_version: String,
    pub sample_count: usize,
    pub median_score: f64,
    pub min_score: u32,
    pub max_score: u32,
}

pub(crate) fn init_quality_schema(conn: &Connection) -> Result<(), DbError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS quality_scores (
             id TEXT PRIMARY KEY,
             target_type TEXT NOT NULL,
             target_id TEXT NOT NULL,
             profile TEXT NOT NULL,
             rubric_version TEXT NOT NULL,
             total_score INTEGER NOT NULL,
             passed INTEGER NOT NULL,
             verdict TEXT NOT NULL,
             asset_counts_json TEXT NOT NULL,
             pillars_json TEXT NOT NULL,
             critic_notes_json TEXT NOT NULL,
             created_at TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_quality_scores_profile_ver
             ON quality_scores(profile, rubric_version, created_at DESC);
         CREATE INDEX IF NOT EXISTS idx_quality_scores_target
             ON quality_scores(target_type, target_id, created_at DESC);",
    )?;
    Ok(())
}

fn validate_input(input: &QualityScoreInput) -> Result<(), DbError> {
    if input.id.trim().is_empty()
        || input.target_id.trim().is_empty()
        || input.profile.trim().is_empty()
        || input.rubric_version.trim().is_empty()
    {
        return Err(DbError::InvalidInput(
            "quality score id, target_id, profile, and rubric_version must not be empty"
                .to_string(),
        ));
    }
    if !VALID_TARGET_TYPES.contains(&input.target_type.as_str()) {
        return Err(DbError::InvalidInput(format!(
            "invalid target_type '{}', expected one of: {}",
            input.target_type,
            VALID_TARGET_TYPES.join(", ")
        )));
    }
    if !VALID_VERDICTS.contains(&input.verdict.as_str()) {
        return Err(DbError::InvalidInput(format!(
            "invalid verdict '{}', expected one of: {}",
            input.verdict,
            VALID_VERDICTS.join(", ")
        )));
    }
    if input.total_score > 100 {
        return Err(DbError::InvalidInput(format!(
            "total_score ({}) must be <= 100",
            input.total_score
        )));
    }
    Ok(())
}

impl IzumiDb {
    /// Persists a Scorecard telemetry entry into `quality_scores`.
    ///
    /// # Errors
    ///
    /// Returns [`DbError::InvalidInput`] if required fields or bounds are invalid, or
    /// [`DbError::Sqlite`] if the write transaction fails.
    pub fn record_quality_score(
        &self,
        input: &QualityScoreInput,
    ) -> Result<QualityScoreRecord, DbError> {
        validate_input(input)?;
        let created_at = Utc::now().to_rfc3339();
        let passed_int: i64 = i64::from(input.passed);
        let score_int: i64 = i64::from(input.total_score);

        self.write_tx(|tx| {
            tx.execute(
                "INSERT INTO quality_scores (
                     id, target_type, target_id, profile, rubric_version,
                     total_score, passed, verdict,
                     asset_counts_json, pillars_json, critic_notes_json, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    input.id,
                    input.target_type,
                    input.target_id,
                    input.profile,
                    input.rubric_version,
                    score_int,
                    passed_int,
                    input.verdict,
                    input.asset_counts_json,
                    input.pillars_json,
                    input.critic_notes_json,
                    created_at,
                ],
            )?;
            Ok(())
        })?;

        Ok(QualityScoreRecord {
            // CLONE_REASON: populate owned record returned to caller
            id: input.id.clone(),
            // CLONE_REASON: populate owned record returned to caller
            target_type: input.target_type.clone(),
            // CLONE_REASON: populate owned record returned to caller
            target_id: input.target_id.clone(),
            // CLONE_REASON: populate owned record returned to caller
            profile: input.profile.clone(),
            // CLONE_REASON: populate owned record returned to caller
            rubric_version: input.rubric_version.clone(),
            total_score: input.total_score,
            passed: input.passed,
            // CLONE_REASON: populate owned record returned to caller
            verdict: input.verdict.clone(),
            // CLONE_REASON: populate owned record returned to caller
            asset_counts_json: input.asset_counts_json.clone(),
            // CLONE_REASON: populate owned record returned to caller
            pillars_json: input.pillars_json.clone(),
            // CLONE_REASON: populate owned record returned to caller
            critic_notes_json: input.critic_notes_json.clone(),
            created_at,
        })
    }

    /// Lists recent scorecards for a specific `(profile, rubric_version)`, newest first.
    ///
    /// # Errors
    ///
    /// Returns [`DbError::Sqlite`] if the query fails.
    pub fn list_quality_scores(
        &self,
        profile: &str,
        rubric_version: &str,
        limit: usize,
    ) -> Result<Vec<QualityScoreRecord>, DbError> {
        let conn = self.lock_conn();
        let capped = i64::try_from(limit.clamp(1, 200)).unwrap_or(50);
        let mut stmt = conn.prepare(
            "SELECT id, target_type, target_id, profile, rubric_version,
                    total_score, passed, verdict,
                    asset_counts_json, pillars_json, critic_notes_json, created_at
             FROM quality_scores
             WHERE profile = ?1 AND rubric_version = ?2
             ORDER BY created_at DESC, rowid DESC
             LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![profile, rubric_version, capped], |row| {
            let raw_score: i64 = row.get(5)?;
            let raw_passed: i64 = row.get(6)?;
            Ok(QualityScoreRecord {
                id: row.get(0)?,
                target_type: row.get(1)?,
                target_id: row.get(2)?,
                profile: row.get(3)?,
                rubric_version: row.get(4)?,
                total_score: u32::try_from(raw_score).unwrap_or(0),
                passed: raw_passed != 0,
                verdict: row.get(7)?,
                asset_counts_json: row.get(8)?,
                pillars_json: row.get(9)?,
                critic_notes_json: row.get(10)?,
                created_at: row.get(11)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Computes the median baseline over the top `window` passing runs for a profile version.
    ///
    /// Returns `Ok(None)` when no passing runs exist yet (cold-start).
    ///
    /// # Errors
    ///
    /// Returns [`DbError::Sqlite`] if the query fails.
    pub fn quality_baseline(
        &self,
        profile: &str,
        rubric_version: &str,
        window: usize,
    ) -> Result<Option<QualityBaseline>, DbError> {
        let conn = self.lock_conn();
        let capped = i64::try_from(window.clamp(1, 50)).unwrap_or(5);
        let mut stmt = conn.prepare(
            "SELECT total_score
             FROM quality_scores
             WHERE profile = ?1 AND rubric_version = ?2 AND passed = 1
             ORDER BY total_score DESC, created_at DESC
             LIMIT ?3",
        )?;
        let mut scores: Vec<u32> = stmt
            .query_map(params![profile, rubric_version, capped], |row| {
                let s: i64 = row.get(0)?;
                Ok(u32::try_from(s).unwrap_or(0))
            })?
            .collect::<Result<_, _>>()?;

        if scores.is_empty() {
            return Ok(None);
        }
        scores.sort_unstable();
        let n = scores.len();
        let median_score = if n % 2 == 1 {
            f64::from(scores[n / 2])
        } else {
            (f64::from(scores[n / 2 - 1]) + f64::from(scores[n / 2])) / 2.0
        };
        let min_score = scores[0];
        let max_score = scores[n - 1];

        Ok(Some(QualityBaseline {
            profile: profile.to_string(),
            rubric_version: rubric_version.to_string(),
            sample_count: n,
            median_score,
            min_score,
            max_score,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_input(id: &str, version: &str, score: u32, passed: bool) -> QualityScoreInput {
        QualityScoreInput {
            id: id.to_string(),
            target_type: "lesson".to_string(),
            target_id: format!("biz-mail-{id}"),
            profile: "japanese_lesson_v1".to_string(),
            rubric_version: version.to_string(),
            total_score: score,
            passed,
            verdict: if passed { "PASS" } else { "FAIL" }.to_string(),
            asset_counts_json: r#"{"blender_shots":1,"ai_images":3}"#.to_string(),
            pillars_json: "[]".to_string(),
            critic_notes_json: "[]".to_string(),
        }
    }

    #[test]
    fn records_scores_and_computes_version_isolated_median_baseline() {
        let db = IzumiDb::open_in_memory().expect("open db");
        assert!(db
            .quality_baseline("japanese_lesson_v1", "1.0", 5)
            .expect("cold start")
            .is_none());

        // Seed 6 passing v1 runs + 1 failed v1 run + 1 passing v2 run
        for (idx, sc) in [80, 84, 88, 90, 92, 96].into_iter().enumerate() {
            db.record_quality_score(&sample_input(&format!("v1-{idx}"), "1.0", sc, true))
                .expect("insert v1 pass");
        }
        db.record_quality_score(&sample_input("v1-fail", "1.0", 50, false))
            .expect("insert v1 fail");
        db.record_quality_score(&sample_input("v2-1", "2.0", 70, true))
            .expect("insert v2 pass");

        // Top-5 passing v1 scores: [84, 88, 90, 92, 96] -> median = 90.0
        let base_v1 = db
            .quality_baseline("japanese_lesson_v1", "1.0", 5)
            .expect("query v1")
            .expect("has baseline");
        assert_eq!(base_v1.sample_count, 5);
        assert!((base_v1.median_score - 90.0).abs() < 1e-9);
        assert_eq!(base_v1.min_score, 84);
        assert_eq!(base_v1.max_score, 96);

        // v2 baseline is completely isolated from v1
        let base_v2 = db
            .quality_baseline("japanese_lesson_v1", "2.0", 5)
            .expect("query v2")
            .expect("has v2 baseline");
        assert_eq!(base_v2.sample_count, 1);
        assert!((base_v2.median_score - 70.0).abs() < 1e-9);

        let listed = db
            .list_quality_scores("japanese_lesson_v1", "1.0", 10)
            .expect("list");
        assert_eq!(listed.len(), 7);
    }

    #[test]
    fn rejects_invalid_quality_score_inputs_fail_closed() {
        let db = IzumiDb::open_in_memory().expect("open db");
        let mut bad_score = sample_input("bad-1", "1.0", 101, true);
        assert!(db.record_quality_score(&bad_score).is_err());

        bad_score.total_score = 80;
        bad_score.target_type = "video".to_string();
        assert!(db.record_quality_score(&bad_score).is_err());

        bad_score.target_type = "pr".to_string();
        bad_score.verdict = "UNKNOWN".to_string();
        assert!(db.record_quality_score(&bad_score).is_err());
    }
}
