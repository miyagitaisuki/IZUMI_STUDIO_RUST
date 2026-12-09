//! Theo dõi trạng thái dựng video và thống kê `render_scenes` trong `opencut.db`
//! (port `FactoryStateDB.upsert_lesson`/`transition`/`record_render_cache` từ `factory_state.py`).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};

use crate::DbError;

/// Thông tin bài học cần ghi vào bảng `lessons` và `stage_events` sau khi render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactoryRenderTrack {
    pub db_path: PathBuf,
    pub lesson_id: String,
    pub title: String,
    pub level: String,
    pub aspect: String,
    pub lesson_dir: String,
    pub video_path: String,
    pub short_path: Option<String>,
    pub qc_summary_json: String,
    pub agent: String,
}

/// Một cảnh trong báo cáo `<name>.render-cache.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactoryRenderSceneRow {
    pub scene_index: i64,
    pub scene_hash: String,
    pub template: String,
    pub cached: bool,
    pub render_ms: i64,
}

/// Tóm tắt cache render cho một lần xuất video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactoryRenderCacheSummary {
    pub summary_json: String,
    pub scenes: Vec<FactoryRenderSceneRow>,
}

const FACTORY_SCHEMA_SQL: &str = "
CREATE TABLE IF NOT EXISTS lessons (
    lesson_id            TEXT PRIMARY KEY,
    title                TEXT NOT NULL DEFAULT '',
    level                TEXT NOT NULL DEFAULT 'N5',
    profile              TEXT NOT NULL DEFAULT 'grammar',
    style_recipe         TEXT NOT NULL DEFAULT 'default',
    aspect               TEXT NOT NULL DEFAULT '16:9',
    status               TEXT NOT NULL DEFAULT 'INGESTED',
    source_path          TEXT DEFAULT '',
    lesson_dir           TEXT DEFAULT '',
    video_path           TEXT DEFAULT '',
    short_path           TEXT DEFAULT '',
    qc_summary_json      TEXT DEFAULT '{}',
    cache_stats_json     TEXT DEFAULT '{}',
    review_note_path     TEXT DEFAULT '',
    scheduled_publish_at TEXT DEFAULT '',
    youtube_video_id     TEXT DEFAULT '',
    error_message        TEXT DEFAULT '',
    created_at           TEXT NOT NULL,
    updated_at           TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS stage_events (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    lesson_id    TEXT NOT NULL REFERENCES lessons(lesson_id) ON DELETE CASCADE,
    from_status  TEXT DEFAULT '',
    to_status    TEXT NOT NULL,
    agent        TEXT NOT NULL DEFAULT 'system',
    details_json TEXT DEFAULT '{}',
    created_at   TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS render_scenes (
    lesson_id   TEXT NOT NULL REFERENCES lessons(lesson_id) ON DELETE CASCADE,
    scene_index INTEGER NOT NULL,
    scene_hash  TEXT NOT NULL,
    template    TEXT NOT NULL DEFAULT '',
    aspect      TEXT NOT NULL DEFAULT '16:9',
    cache_hit   INTEGER NOT NULL DEFAULT 0,
    render_ms   INTEGER NOT NULL DEFAULT 0,
    updated_at  TEXT NOT NULL,
    PRIMARY KEY (lesson_id, scene_index, aspect)
);

CREATE INDEX IF NOT EXISTS idx_lessons_status ON lessons(status);
CREATE INDEX IF NOT EXISTS idx_stage_events_lesson ON stage_events(lesson_id);
";

fn open_factory_conn(db_path: &Path) -> Result<Connection, DbError> {
    if let Some(parent) = db_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let conn = Connection::open(db_path)?;
    conn.busy_timeout(Duration::from_millis(10_000))?;
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
    conn.execute_batch(FACTORY_SCHEMA_SQL)?;
    Ok(conn)
}

/// Ghi chuyển trạng thái `RENDERED` (và thống kê `render_scenes` nếu có) vào `opencut.db`.
pub fn record_factory_render(
    track: &FactoryRenderTrack,
    cache: Option<&FactoryRenderCacheSummary>,
) -> Result<(), DbError> {
    let mut conn = open_factory_conn(&track.db_path)?;
    let tx = conn.transaction()?;
    let now = Utc::now().to_rfc3339();
    let title = if track.title.trim().is_empty() {
        track.lesson_id.as_str()
    } else {
        track.title.as_str()
    };
    let level = if track.level.trim().is_empty() {
        "N5"
    } else {
        track.level.as_str()
    };
    let aspect = if track.aspect.trim().is_empty() {
        "16:9"
    } else {
        track.aspect.as_str()
    };
    let agent = if track.agent.trim().is_empty() {
        "izumi_pipeline"
    } else {
        track.agent.as_str()
    };

    let existing_status: Option<String> = tx
        .query_row(
            "SELECT status FROM lessons WHERE lesson_id = ?1",
            params![track.lesson_id],
            |row| row.get(0),
        )
        .optional()?;

    let from_status = match existing_status {
        None => {
            tx.execute(
                "INSERT INTO lessons (
                    lesson_id, title, level, profile, style_recipe, aspect, status,
                    source_path, lesson_dir, created_at, updated_at
                ) VALUES (?1, ?2, ?3, 'grammar', 'default', ?4, 'RENDERED', '', ?5, ?6, ?6)",
                params![track.lesson_id, title, level, aspect, track.lesson_dir, now,],
            )?;
            tx.execute(
                "INSERT INTO stage_events (
                    lesson_id, from_status, to_status, agent, details_json, created_at
                ) VALUES (?1, '', 'RENDERED', ?2, '{\"event\":\"register\"}', ?3)",
                params![track.lesson_id, agent, now],
            )?;
            "RENDERED".to_string()
        }
        Some(prev) => {
            let t_trim = track.title.trim();
            let l_trim = track.level.trim();
            let d_trim = track.lesson_dir.trim();
            tx.execute(
                "UPDATE lessons SET
                    title = CASE WHEN ?1 != '' THEN ?1 ELSE title END,
                    level = CASE WHEN ?2 != '' THEN ?2 ELSE level END,
                    aspect = CASE WHEN ?3 != '' THEN ?3 ELSE aspect END,
                    lesson_dir = CASE WHEN ?4 != '' THEN ?4 ELSE lesson_dir END,
                    updated_at = ?5
                 WHERE lesson_id = ?6",
                params![t_trim, l_trim, aspect, d_trim, now, track.lesson_id],
            )?;
            prev
        }
    };

    if let Some(short_p) = &track.short_path {
        tx.execute(
            "UPDATE lessons SET
                status = 'RENDERED',
                video_path = ?1,
                short_path = ?2,
                qc_summary_json = ?3,
                updated_at = ?4
             WHERE lesson_id = ?5",
            params![
                track.video_path,
                short_p,
                track.qc_summary_json,
                now,
                track.lesson_id,
            ],
        )?;
    } else {
        tx.execute(
            "UPDATE lessons SET
                status = 'RENDERED',
                video_path = ?1,
                qc_summary_json = ?2,
                updated_at = ?3
             WHERE lesson_id = ?4",
            params![
                track.video_path,
                track.qc_summary_json,
                now,
                track.lesson_id,
            ],
        )?;
    }

    tx.execute(
        "INSERT INTO stage_events (
            lesson_id, from_status, to_status, agent, details_json, created_at
        ) VALUES (?1, ?2, 'RENDERED', ?3, '{}', ?4)",
        params![track.lesson_id, from_status, agent, now],
    )?;

    if let Some(c) = cache {
        for sc in &c.scenes {
            let hit = i64::from(sc.cached);
            tx.execute(
                "INSERT INTO render_scenes (
                    lesson_id, scene_index, scene_hash, template, aspect,
                    cache_hit, render_ms, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                ON CONFLICT(lesson_id, scene_index, aspect) DO UPDATE SET
                    scene_hash = excluded.scene_hash,
                    template = excluded.template,
                    cache_hit = excluded.cache_hit,
                    render_ms = excluded.render_ms,
                    updated_at = excluded.updated_at",
                params![
                    track.lesson_id,
                    sc.scene_index,
                    sc.scene_hash,
                    sc.template,
                    aspect,
                    hit,
                    sc.render_ms,
                    now,
                ],
            )?;
        }
        tx.execute(
            "UPDATE lessons SET cache_stats_json = ?1, updated_at = ?2 WHERE lesson_id = ?3",
            params![c.summary_json, now, track.lesson_id],
        )?;
    }

    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("izumi_factory_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir.join("opencut.db")
    }

    #[test]
    fn record_factory_render_inserts_lesson_events_and_render_cache() {
        let db_path = temp_db("insert");
        let track = FactoryRenderTrack {
            db_path: db_path.clone(),
            lesson_id: "1-02".to_string(),
            title: "Bai 2".to_string(),
            level: "N5".to_string(),
            aspect: "9:16".to_string(),
            lesson_dir: "/tmp/lessons/1-02".to_string(),
            video_path: "/tmp/lessons/1-02/1-02.mp4".to_string(),
            short_path: Some("/tmp/lessons/1-02/1-02.short-4.mp4".to_string()),
            qc_summary_json: r#"{"ok":true}"#.to_string(),
            agent: "izumi_pipeline".to_string(),
        };
        let cache = FactoryRenderCacheSummary {
            summary_json: r#"{"hits":1,"misses":1,"total_scenes":2}"#.to_string(),
            scenes: vec![
                FactoryRenderSceneRow {
                    scene_index: 0,
                    scene_hash: "h0".to_string(),
                    template: "title".to_string(),
                    cached: true,
                    render_ms: 12,
                },
                FactoryRenderSceneRow {
                    scene_index: 1,
                    scene_hash: "h1".to_string(),
                    template: "grammar".to_string(),
                    cached: false,
                    render_ms: 450,
                },
            ],
        };

        record_factory_render(&track, Some(&cache)).expect("record render");

        let conn = Connection::open(&db_path).expect("open");
        let (status, short_p, cache_json): (String, String, String) = conn
            .query_row(
                "SELECT status, short_path, cache_stats_json FROM lessons WHERE lesson_id = '1-02'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .expect("lesson row");
        assert_eq!(status, "RENDERED");
        assert_eq!(short_p, "/tmp/lessons/1-02/1-02.short-4.mp4");
        assert!(cache_json.contains("\"hits\":1"));

        let events: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM stage_events WHERE lesson_id = '1-02'",
                [],
                |r| r.get(0),
            )
            .expect("events");
        assert_eq!(events, 2);

        let scenes: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM render_scenes WHERE lesson_id = '1-02'",
                [],
                |r| r.get(0),
            )
            .expect("render_scenes");
        assert_eq!(scenes, 2);

        let _ = fs::remove_dir_all(db_path.parent().expect("parent"));
    }

    #[test]
    fn record_factory_render_updates_existing_lesson_and_preserves_blank_title() {
        let db_path = temp_db("update");
        let first = FactoryRenderTrack {
            db_path: db_path.clone(),
            lesson_id: "1-03".to_string(),
            title: "Bai 3".to_string(),
            level: "N5".to_string(),
            aspect: "16:9".to_string(),
            lesson_dir: "/tmp/lessons/1-03".to_string(),
            video_path: "/tmp/lessons/1-03/1-03.mp4".to_string(),
            short_path: None,
            qc_summary_json: "{}".to_string(),
            agent: "izumi_pipeline".to_string(),
        };
        record_factory_render(&first, None).expect("first insert");

        let second = FactoryRenderTrack {
            db_path: db_path.clone(),
            lesson_id: "1-03".to_string(),
            title: "   ".to_string(),
            level: "N4".to_string(),
            aspect: "9:16".to_string(),
            lesson_dir: "".to_string(),
            video_path: "/tmp/lessons/1-03/1-03-v2.mp4".to_string(),
            short_path: Some("/tmp/lessons/1-03/1-03.short-1.mp4".to_string()),
            qc_summary_json: r#"{"ok":true}"#.to_string(),
            agent: "izumi_pipeline".to_string(),
        };
        let cache = FactoryRenderCacheSummary {
            summary_json: r#"{"hits":2}"#.to_string(),
            scenes: vec![FactoryRenderSceneRow {
                scene_index: 0,
                scene_hash: "h2".to_string(),
                template: "grammar".to_string(),
                cached: true,
                render_ms: 5,
            }],
        };
        record_factory_render(&second, Some(&cache)).expect("second update");

        let conn = Connection::open(&db_path).expect("open");
        let (title, level, video): (String, String, String) = conn
            .query_row(
                "SELECT title, level, video_path FROM lessons WHERE lesson_id = '1-03'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .expect("row");
        assert_eq!(title, "Bai 3");
        assert_eq!(level, "N4");
        assert_eq!(video, "/tmp/lessons/1-03/1-03-v2.mp4");
        let _ = fs::remove_dir_all(db_path.parent().expect("parent"));
    }
}
