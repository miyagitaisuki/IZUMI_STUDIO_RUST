use std::path::Path;
use std::sync::Mutex;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod factory;
pub mod quality;
pub use quality::{QualityBaseline, QualityScoreInput, QualityScoreRecord};

#[derive(Debug, Error)]
pub enum DbError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("invalid argument: {0}")]
    InvalidInput(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LessonJob {
    pub job_id: String,
    pub lesson_code: String,
    pub status: String,
    pub payload_json: Option<String>,
    pub error_msg: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SceneCacheEntry {
    pub cache_key: String,
    pub lesson_code: String,
    pub scene_hash: String,
    pub output_path: String,
    pub updated_at: String,
    pub render_duration_ms: i64,
}

/// Khóa `scene_cache` của một clip cảnh: tiền tố `scene:` tách nó khỏi `imeji:`, `blender:`, `tts:`.
pub const SCENE_CLIP_PREFIX: &str = "scene:";

pub fn scene_clip_key(scene_hash: &str) -> String {
    format!("{SCENE_CLIP_PREFIX}{scene_hash}")
}

/// Một clip cảnh đã render (Mục 5.3). Ghi vào bảng `scene_cache` dùng chung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneClipRecord {
    pub scene_hash: String,
    pub lesson_code: String,
    pub output_path: String,
    pub size_bytes: i64,
    pub aspect: String,
}

/// Thêm cột cho cache cảnh vào bảng `scene_cache` cũ. Hàng cũ nhận giá trị mặc định (`last_used_at = 0`,
/// nên LRU bỏ chúng trước); không đổi khóa, nên `imeji:`/`blender:`/`tts:` đọc như trước.
fn ensure_scene_cache_columns(conn: &Connection) -> Result<(), DbError> {
    let mut stmt = conn.prepare("PRAGMA table_info(scene_cache)")?;
    let existing: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<_, _>>()?;
    let wanted = [
        ("size_bytes", "INTEGER NOT NULL DEFAULT 0"),
        ("aspect", "TEXT NOT NULL DEFAULT '16:9'"),
        ("last_used_at", "REAL NOT NULL DEFAULT 0"),
        ("render_duration_ms", "INTEGER NOT NULL DEFAULT 0"),
    ];
    for (name, decl) in wanted {
        if !existing.iter().any(|c| c == name) {
            conn.execute(
                &format!("ALTER TABLE scene_cache ADD COLUMN {name} {decl}"),
                [],
            )?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JobStepRecord {
    pub job_id: String,
    pub step_label: String,
    pub status: String,
    pub exit_code: Option<i32>,
    pub duration_ms: Option<i64>,
    pub log_path: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
}

pub struct IzumiDb {
    /// Một kết nối SQLite dùng chung.
    ///
    /// - Vì sao cần shared mutable state: `rusqlite::Connection` là `Send` nhưng không `Sync`;
    ///   `Mutex` cho phép nhiều luồng dùng chung một kết nối (WAL + `BEGIN IMMEDIATE` lo phần
    ///   ghi nhiều tiến trình).
    /// - Vì sao không dùng channel: mọi lời gọi cần kết quả đồng bộ và lỗi cụ thể; thêm một luồng
    ///   chủ sở hữu kết nối chỉ thêm một lớp mà vẫn phải tuần tự hóa.
    /// - Nguy cơ deadlock: `std::sync::Mutex` không tái nhập. Closure đưa vào `write_tx` KHÔNG
    ///   được gọi lại bất kỳ phương thức nào của `IzumiDb` (sẽ tự khóa chính mình). Không giữ
    ///   guard qua `.await`; gọi từ async phải qua `spawn_blocking`.
    conn: Mutex<Connection>,
}

impl IzumiDb {
    pub fn open(path: &Path) -> Result<Self, DbError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        Self::init_connection(conn)
    }

    pub fn open_in_memory() -> Result<Self, DbError> {
        let conn = Connection::open_in_memory()?;
        Self::init_connection(conn)
    }

    fn init_connection(conn: Connection) -> Result<Self, DbError> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA busy_timeout = 5000;
             PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS lesson_jobs (
                 job_id TEXT PRIMARY KEY,
                 lesson_code TEXT NOT NULL,
                 status TEXT NOT NULL,
                 payload_json TEXT,
                 error_msg TEXT,
                 created_at TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_lesson_jobs_status ON lesson_jobs(status);
             CREATE TABLE IF NOT EXISTS scene_cache (
                 cache_key TEXT PRIMARY KEY,
                 lesson_code TEXT NOT NULL,
                 scene_hash TEXT NOT NULL,
                 output_path TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_scene_cache_lesson ON scene_cache(lesson_code);
             CREATE TABLE IF NOT EXISTS job_steps (
                 job_id TEXT NOT NULL,
                 step_label TEXT NOT NULL,
                 status TEXT NOT NULL,
                 exit_code INTEGER,
                 duration_ms INTEGER,
                 log_path TEXT,
                 started_at TEXT NOT NULL,
                 finished_at TEXT,
                 PRIMARY KEY (job_id, step_label)
             );
             CREATE INDEX IF NOT EXISTS idx_job_steps_job ON job_steps(job_id);",
        )?;
        ensure_scene_cache_columns(&conn)?;
        quality::init_quality_schema(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn lock_conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Executes a write closure inside `BEGIN IMMEDIATE` to prevent SQLITE_BUSY deadlocks.
    pub fn write_tx<T, F>(&self, f: F) -> Result<T, DbError>
    where
        F: FnOnce(&Transaction<'_>) -> Result<T, DbError>,
    {
        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = f(&tx)?;
        tx.commit()?;
        Ok(result)
    }

    pub fn create_job(
        &self,
        job_id: &str,
        lesson_code: &str,
        status: &str,
        payload_json: Option<&str>,
    ) -> Result<LessonJob, DbError> {
        if job_id.trim().is_empty() || lesson_code.trim().is_empty() {
            return Err(DbError::InvalidInput(
                "job_id and lesson_code must not be empty".to_string(),
            ));
        }
        let now = Utc::now().to_rfc3339();
        let job = LessonJob {
            job_id: job_id.to_string(),
            lesson_code: lesson_code.to_string(),
            status: status.to_string(),
            payload_json: payload_json.map(ToString::to_string),
            error_msg: None,
            created_at: now.clone(), // CLONE_REASON: created_at và updated_at là hai trường String sở hữu riêng
            updated_at: now,
        };
        self.write_tx(|tx| {
            tx.execute(
                "INSERT INTO lesson_jobs (
                     job_id, lesson_code, status, payload_json, error_msg, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    job.job_id,
                    job.lesson_code,
                    job.status,
                    job.payload_json,
                    job.error_msg,
                    job.created_at,
                    job.updated_at,
                ],
            )?;
            Ok(())
        })?;
        Ok(job)
    }

    pub fn update_job_status(
        &self,
        job_id: &str,
        status: &str,
        error_msg: Option<&str>,
    ) -> Result<bool, DbError> {
        let now = Utc::now().to_rfc3339();
        self.write_tx(|tx| {
            let changed = tx.execute(
                "UPDATE lesson_jobs SET status = ?1, error_msg = ?2, updated_at = ?3
                 WHERE job_id = ?4",
                params![status, error_msg, now, job_id],
            )?;
            Ok(changed > 0)
        })
    }

    pub fn get_job(&self, job_id: &str) -> Result<Option<LessonJob>, DbError> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT job_id, lesson_code, status, payload_json, error_msg, created_at, updated_at
             FROM lesson_jobs WHERE job_id = ?1",
        )?;
        let item = stmt
            .query_row(params![job_id], |row| {
                Ok(LessonJob {
                    job_id: row.get(0)?,
                    lesson_code: row.get(1)?,
                    status: row.get(2)?,
                    payload_json: row.get(3)?,
                    error_msg: row.get(4)?,
                    created_at: row.get(5)?,
                    updated_at: row.get(6)?,
                })
            })
            .optional()?;
        Ok(item)
    }

    pub fn list_jobs(
        &self,
        status_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<LessonJob>, DbError> {
        let conn = self.lock_conn();
        let capped = i64::try_from(limit.clamp(1, 500)).unwrap_or(50);
        let mut out = Vec::new();

        if let Some(status) = status_filter {
            let mut stmt = conn.prepare(
                "SELECT job_id, lesson_code, status, payload_json, error_msg, created_at, updated_at
                 FROM lesson_jobs WHERE status = ?1 ORDER BY updated_at DESC LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![status, capped], |row| {
                Ok(LessonJob {
                    job_id: row.get(0)?,
                    lesson_code: row.get(1)?,
                    status: row.get(2)?,
                    payload_json: row.get(3)?,
                    error_msg: row.get(4)?,
                    created_at: row.get(5)?,
                    updated_at: row.get(6)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT job_id, lesson_code, status, payload_json, error_msg, created_at, updated_at
                 FROM lesson_jobs ORDER BY updated_at DESC LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![capped], |row| {
                Ok(LessonJob {
                    job_id: row.get(0)?,
                    lesson_code: row.get(1)?,
                    status: row.get(2)?,
                    payload_json: row.get(3)?,
                    error_msg: row.get(4)?,
                    created_at: row.get(5)?,
                    updated_at: row.get(6)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        }

        Ok(out)
    }

    pub fn put_scene_cache(
        &self,
        cache_key: &str,
        lesson_code: &str,
        scene_hash: &str,
        output_path: &str,
    ) -> Result<(), DbError> {
        self.put_scene_cache_timed(cache_key, lesson_code, scene_hash, output_path, 0)
    }

    /// Ghi mục `scene_cache` kèm thời gian dựng (`render_duration_ms`) để tính cache savings.
    pub fn put_scene_cache_timed(
        &self,
        cache_key: &str,
        lesson_code: &str,
        scene_hash: &str,
        output_path: &str,
        render_duration_ms: i64,
    ) -> Result<(), DbError> {
        if cache_key.trim().is_empty() {
            return Err(DbError::InvalidInput(
                "cache_key must not be empty".to_string(),
            ));
        }
        let now = Utc::now().to_rfc3339();
        let dur = render_duration_ms.max(0);
        self.write_tx(|tx| {
            tx.execute(
                "INSERT INTO scene_cache (
                     cache_key, lesson_code, scene_hash, output_path, updated_at,
                     render_duration_ms
                 )
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(cache_key) DO UPDATE SET
                   lesson_code = excluded.lesson_code,
                   scene_hash = excluded.scene_hash,
                   output_path = excluded.output_path,
                   updated_at = excluded.updated_at,
                   render_duration_ms = excluded.render_duration_ms",
                params![cache_key, lesson_code, scene_hash, output_path, now, dur],
            )?;
            Ok(())
        })
    }

    pub fn get_scene_cache(&self, cache_key: &str) -> Result<Option<SceneCacheEntry>, DbError> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT cache_key, lesson_code, scene_hash, output_path, updated_at,
                    render_duration_ms
             FROM scene_cache WHERE cache_key = ?1",
        )?;
        let entry = stmt
            .query_row(params![cache_key], |row| {
                Ok(SceneCacheEntry {
                    cache_key: row.get(0)?,
                    lesson_code: row.get(1)?,
                    scene_hash: row.get(2)?,
                    output_path: row.get(3)?,
                    updated_at: row.get(4)?,
                    render_duration_ms: row.get(5)?,
                })
            })
            .optional()?;
        Ok(entry)
    }

    /// Ghi (hoặc cập nhật) một clip cảnh đã render vào cache. Khóa là `scene:<scene_hash>`.
    pub fn put_scene_clip(&self, clip: &SceneClipRecord) -> Result<(), DbError> {
        if clip.scene_hash.trim().is_empty() {
            return Err(DbError::InvalidInput(
                "scene_hash must not be empty".to_string(),
            ));
        }
        let key = scene_clip_key(&clip.scene_hash);
        let now_ts = Utc::now().timestamp_millis() as f64 / 1000.0;
        let now = Utc::now().to_rfc3339();
        self.write_tx(|tx| {
            tx.execute(
                "INSERT INTO scene_cache (
                     cache_key, lesson_code, scene_hash, output_path, updated_at,
                     size_bytes, aspect, last_used_at
                 )
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(cache_key) DO UPDATE SET
                   lesson_code = excluded.lesson_code,
                   output_path = excluded.output_path,
                   updated_at = excluded.updated_at,
                   size_bytes = excluded.size_bytes,
                   aspect = excluded.aspect,
                   last_used_at = excluded.last_used_at",
                params![
                    key,
                    clip.lesson_code,
                    clip.scene_hash,
                    clip.output_path,
                    now,
                    clip.size_bytes,
                    clip.aspect,
                    now_ts
                ],
            )?;
            Ok(())
        })
    }

    /// Đánh dấu clip cảnh vừa được dùng (cho LRU). Không có hàng thì không làm gì.
    pub fn touch_scene_clip(&self, scene_hash: &str) -> Result<(), DbError> {
        let now_ts = Utc::now().timestamp_millis() as f64 / 1000.0;
        self.write_tx(|tx| {
            tx.execute(
                "UPDATE scene_cache SET last_used_at = ?2 WHERE cache_key = ?1",
                params![scene_clip_key(scene_hash), now_ts],
            )?;
            Ok(())
        })
    }

    /// Xóa hàng clip cảnh; không đụng tới hàng imeji/blender.
    pub fn delete_scene_clip(&self, scene_hash: &str) -> Result<usize, DbError> {
        self.write_tx(|tx| {
            let deleted = tx.execute(
                "DELETE FROM scene_cache WHERE cache_key = ?1",
                params![scene_clip_key(scene_hash)],
            )?;
            Ok(deleted)
        })
    }

    /// Số clip cảnh và tổng byte trong cache (không tính hàng imeji/blender).
    pub fn scene_clip_totals(&self) -> Result<(i64, i64), DbError> {
        let conn = self.lock_conn();
        let totals = conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(size_bytes), 0) FROM scene_cache
             WHERE substr(cache_key, 1, 6) = 'scene:'",
            [],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
        )?;
        Ok(totals)
    }

    pub fn purge_lesson_cache(&self, lesson_code: &str) -> Result<usize, DbError> {
        self.write_tx(|tx| {
            let deleted = tx.execute(
                "DELETE FROM scene_cache WHERE lesson_code = ?1",
                params![lesson_code],
            )?;
            Ok(deleted)
        })
    }

    pub fn record_step_start(
        &self,
        job_id: &str,
        step_label: &str,
    ) -> Result<JobStepRecord, DbError> {
        if job_id.trim().is_empty() || step_label.trim().is_empty() {
            return Err(DbError::InvalidInput(
                "job_id and step_label must not be empty".to_string(),
            ));
        }
        let now = Utc::now().to_rfc3339();
        let rec = JobStepRecord {
            job_id: job_id.to_string(),
            step_label: step_label.to_string(),
            status: "running".to_string(),
            exit_code: None,
            duration_ms: None,
            log_path: None,
            started_at: now,
            finished_at: None,
        };
        self.write_tx(|tx| {
            tx.execute(
                "INSERT INTO job_steps (
                     job_id, step_label, status, exit_code, duration_ms,
                     log_path, started_at, finished_at
                 ) VALUES (?1, ?2, ?3, NULL, NULL, NULL, ?4, NULL)
                 ON CONFLICT(job_id, step_label) DO UPDATE SET
                   status = excluded.status,
                   exit_code = NULL,
                   duration_ms = NULL,
                   log_path = NULL,
                   started_at = excluded.started_at,
                   finished_at = NULL",
                params![rec.job_id, rec.step_label, rec.status, rec.started_at],
            )?;
            Ok(())
        })?;
        Ok(rec)
    }

    pub fn record_step_finish(
        &self,
        job_id: &str,
        step_label: &str,
        status: &str,
        exit_code: Option<i32>,
        duration_ms: u64,
        log_path: Option<&str>,
    ) -> Result<bool, DbError> {
        let now = Utc::now().to_rfc3339();
        let dur_i64 = i64::try_from(duration_ms).unwrap_or(i64::MAX);
        self.write_tx(|tx| {
            let changed = tx.execute(
                "UPDATE job_steps
                 SET status = ?1, exit_code = ?2, duration_ms = ?3,
                     log_path = ?4, finished_at = ?5
                 WHERE job_id = ?6 AND step_label = ?7",
                params![status, exit_code, dur_i64, log_path, now, job_id, step_label],
            )?;
            Ok(changed > 0)
        })
    }

    pub fn list_job_steps(&self, job_id: &str) -> Result<Vec<JobStepRecord>, DbError> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT job_id, step_label, status, exit_code, duration_ms,
                    log_path, started_at, finished_at
             FROM job_steps WHERE job_id = ?1 ORDER BY started_at ASC",
        )?;
        let rows = stmt.query_map(params![job_id], |row| {
            Ok(JobStepRecord {
                job_id: row.get(0)?,
                step_label: row.get(1)?,
                status: row.get(2)?,
                exit_code: row.get(3)?,
                duration_ms: row.get(4)?,
                log_path: row.get(5)?,
                started_at: row.get(6)?,
                finished_at: row.get(7)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_lifecycle_and_scene_cache_work() {
        let db = IzumiDb::open_in_memory().expect("open in-memory db");
        let job = db
            .create_job(
                "job-1",
                "try-n2-1-8",
                "queued",
                Some("{\"lane\":\"creative\"}"),
            )
            .expect("create job");
        assert_eq!(job.status, "queued");

        let updated = db
            .update_job_status("job-1", "done", None)
            .expect("update status");
        assert!(updated);

        let fetched = db.get_job("job-1").expect("get job").expect("job exists");
        assert_eq!(fetched.status, "done");

        let listed = db.list_jobs(Some("done"), 10).expect("list jobs");
        assert_eq!(listed.len(), 1);

        db.put_scene_cache("k1", "try-n2-1-8", "abc123", "out/s1.mp4")
            .expect("put cache");
        db.put_scene_cache("k1", "try-n2-1-8", "def456", "out/s1_v2.mp4")
            .expect("upsert cache");

        let entry = db
            .get_scene_cache("k1")
            .expect("get cache")
            .expect("cache exists");
        assert_eq!(entry.scene_hash, "def456");

        let deleted = db.purge_lesson_cache("try-n2-1-8").expect("purge");
        assert_eq!(deleted, 1);
        assert!(db.get_scene_cache("k1").expect("get after purge").is_none());
    }

    #[test]
    fn write_tx_rolls_back_on_error() {
        let db = IzumiDb::open_in_memory().expect("open in-memory db");
        let res: Result<(), DbError> = db.write_tx(|tx| {
            tx.execute(
                "INSERT INTO lesson_jobs (
                     job_id, lesson_code, status, payload_json, error_msg, created_at, updated_at
                 ) VALUES ('j-rollback', 'try-n2', 'queued', NULL, NULL, 't', 't')",
                [],
            )?;
            Err(DbError::InvalidInput("forced rollback".to_string()))
        });
        assert!(res.is_err());
        assert!(db.get_job("j-rollback").expect("query").is_none());
    }

    #[test]
    fn job_steps_records_start_finish_and_rerun() {
        let db = IzumiDb::open_in_memory().expect("open in-memory db");
        assert!(db.record_step_start("", "tts").is_err());

        let started = db.record_step_start("job-99", "tts").expect("start step");
        assert_eq!(started.status, "running");

        let updated = db
            .record_step_finish(
                "job-99",
                "tts",
                "done",
                Some(0),
                1250,
                Some("_logs/tts.log"),
            )
            .expect("finish step");
        assert!(updated);

        let steps = db.list_job_steps("job-99").expect("list steps");
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].status, "done");
        assert_eq!(steps[0].exit_code, Some(0));
        assert_eq!(steps[0].duration_ms, Some(1250));

        // Re-running via --from resets status back to running cleanly
        db.record_step_start("job-99", "tts").expect("rerun step");
        let after = db.list_job_steps("job-99").expect("list after rerun");
        assert_eq!(after[0].status, "running");
        assert!(after[0].finished_at.is_none());
    }
}

#[cfg(test)]
mod scene_clip_tests {
    use super::*;

    fn clip(hash: &str, size: i64) -> SceneClipRecord {
        SceneClipRecord {
            scene_hash: hash.to_string(),
            lesson_code: "lesson-a".to_string(),
            output_path: format!("cache/scenes/{hash}.mp4"),
            size_bytes: size,
            aspect: "16:9".to_string(),
        }
    }

    #[test]
    fn put_touch_delete_and_totals_only_count_scene_rows() {
        let db = IzumiDb::open_in_memory().expect("open");
        db.put_scene_clip(&clip("h1", 100)).expect("put h1");
        db.put_scene_clip(&clip("h2", 250)).expect("put h2");
        db.put_scene_clip(&clip("h1", 120)).expect("upsert h1");
        db.touch_scene_clip("h2").expect("touch");
        assert_eq!(db.scene_clip_totals().expect("totals"), (2, 370));
        assert_eq!(db.delete_scene_clip("h1").expect("delete"), 1);
        assert_eq!(db.scene_clip_totals().expect("totals"), (1, 250));
        assert!(
            db.put_scene_clip(&clip("  ", 1)).is_err(),
            "khóa rỗng bị từ chối"
        );
    }

    #[test]
    fn migrating_old_table_keeps_imeji_and_blender_rows() {
        let dir = std::env::temp_dir().join(format!("izumi-db-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("izumi.db");
        {
            let conn = Connection::open(&path).expect("raw open");
            conn.execute_batch(
                "CREATE TABLE scene_cache (
                     cache_key TEXT PRIMARY KEY,
                     lesson_code TEXT NOT NULL,
                     scene_hash TEXT NOT NULL,
                     output_path TEXT NOT NULL,
                     updated_at TEXT NOT NULL
                 );
                 INSERT INTO scene_cache VALUES ('imeji:a1', 'L1', 'asset-1', 'x.png', '2026-01-01T00:00:00Z');
                 INSERT INTO scene_cache VALUES ('blender:b1', 'L1', 'asset-2', 'y.blend', '2026-01-01T00:00:00Z');",
            )
            .expect("seed old schema");
        }
        let db = IzumiDb::open(&path).expect("open migrates");
        assert_eq!(db.scene_clip_totals().expect("totals"), (0, 0));
        db.put_scene_clip(&clip("h9", 42))
            .expect("put after migration");
        assert_eq!(db.scene_clip_totals().expect("totals"), (1, 42));
        let conn = db.lock_conn();
        let legacy: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM scene_cache WHERE cache_key IN ('imeji:a1', 'blender:b1') AND last_used_at = 0",
                [],
                |row| row.get(0),
            )
            .expect("legacy rows");
        assert_eq!(legacy, 2, "hàng cũ giữ nguyên, last_used_at mặc định 0");
        drop(conn);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod scene_cache_timing_tests {
    use super::IzumiDb;

    #[test]
    fn put_scene_cache_timed_persists_render_duration_ms() {
        let db = IzumiDb::open_in_memory().expect("open in-memory db");
        db.put_scene_cache_timed("tts:abc", "bai1", "abc", "a.mp3", 12_345)
            .expect("put timed");
        let got = db
            .get_scene_cache("tts:abc")
            .expect("get timed")
            .expect("entry present");
        assert_eq!(got.render_duration_ms, 12_345);

        db.put_scene_cache("tts:def", "bai1", "def", "b.mp3")
            .expect("put default");
        let got_def = db
            .get_scene_cache("tts:def")
            .expect("get default")
            .expect("entry present");
        assert_eq!(got_def.render_duration_ms, 0);
    }
}
