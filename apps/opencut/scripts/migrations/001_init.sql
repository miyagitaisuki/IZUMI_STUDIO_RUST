-- 001_init.sql: Unified OpenCut IMEJI SQLite schema (`workspace/opencut.db`)
-- Merges `lessons/_jobs/jobs.db`, `workspace/factory_state.sqlite`, and `weekly_plans.json`,
-- plus structured telemetry (`job_steps`), `scene_cache`, and `pron_overrides`.

CREATE TABLE IF NOT EXISTS schema_migrations (
    version    TEXT PRIMARY KEY,
    applied_at TEXT NOT NULL
);

-- ---- Job Queue (migrated from lessons/_jobs/jobs.db) ----
CREATE TABLE IF NOT EXISTS jobs (
    id      TEXT PRIMARY KEY,
    status  TEXT NOT NULL,
    spec    TEXT NOT NULL,
    outputs TEXT NOT NULL,
    error   TEXT,
    created REAL NOT NULL,
    updated REAL NOT NULL
);

CREATE TABLE IF NOT EXISTS stages (
    job_id     TEXT NOT NULL REFERENCES jobs(id) ON DELETE CASCADE,
    stage      TEXT NOT NULL,
    status     TEXT NOT NULL,
    input_hash TEXT,
    info       TEXT NOT NULL,
    PRIMARY KEY (job_id, stage)
);

-- ---- Per-step telemetry (duration_ms, cache_hit_rate, llm_tokens) ----
CREATE TABLE IF NOT EXISTS job_steps (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    job_id         TEXT NOT NULL,
    stage          TEXT NOT NULL,
    status         TEXT NOT NULL DEFAULT 'done',
    duration_ms    INTEGER NOT NULL DEFAULT 0,
    cache_hit_rate REAL NOT NULL DEFAULT 0.0,
    llm_tokens     INTEGER NOT NULL DEFAULT 0,
    details_json   TEXT NOT NULL DEFAULT '{}',
    created_at     TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_job_steps_job ON job_steps(job_id);

-- ---- Weekly Plans (migrated from lessons/_jobs/weekly_plans.json) ----
CREATE TABLE IF NOT EXISTS weekly_plans (
    plan_key     TEXT PRIMARY KEY,
    start_date   TEXT DEFAULT '',
    week_label   TEXT DEFAULT '',
    payload_json TEXT NOT NULL,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);

-- ---- Scene Cache Index (mirrors cache/scenes/*.mp4 for LRU & telemetry) ----
CREATE TABLE IF NOT EXISTS scene_cache (
    scene_hash   TEXT PRIMARY KEY,
    clip_path    TEXT NOT NULL,
    size_bytes   INTEGER NOT NULL DEFAULT 0,
    aspect       TEXT NOT NULL DEFAULT '16:9',
    last_used_at REAL NOT NULL,
    updated_at   TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_scene_cache_lru ON scene_cache(last_used_at);

-- ---- Pronunciation Overrides (approved Kana readings) ----
CREATE TABLE IF NOT EXISTS pron_overrides (
    word       TEXT PRIMARY KEY,
    reading    TEXT NOT NULL,
    source     TEXT NOT NULL DEFAULT 'manual',
    note       TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL
);

-- ---- Factory State Machine (migrated from workspace/factory_state.sqlite) ----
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
