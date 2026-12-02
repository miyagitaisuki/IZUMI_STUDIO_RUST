"""SQLite WAL connection factory and v2 schema initializer (strictly separate from v1 imeji.db)."""

from __future__ import annotations

import secrets
import sqlite3
import threading
import time
from pathlib import Path

SCHEMA_V2_SQL = """
CREATE TABLE IF NOT EXISTS assets (
    asset_id         TEXT PRIMARY KEY,
    media_kind       TEXT NOT NULL CHECK (media_kind IN ('image', 'audio')),
    asset_kind       TEXT NOT NULL,
    exact_hash       TEXT NOT NULL UNIQUE,
    provider         TEXT NOT NULL,
    model            TEXT NOT NULL,
    style_preset     TEXT,
    prompt           TEXT NOT NULL,
    negative_prompt  TEXT,
    seed_used        INTEGER NOT NULL,
    file_relpath     TEXT NOT NULL,
    thumb_relpath    TEXT,
    sidecar_relpath  TEXT,
    mime_type        TEXT NOT NULL,
    format           TEXT NOT NULL,
    file_bytes       INTEGER NOT NULL DEFAULT 0,
    width            INTEGER DEFAULT 0,
    height           INTEGER DEFAULT 0,
    duration_ms      INTEGER DEFAULT 0,
    sample_rate      INTEGER DEFAULT 0,
    channels         INTEGER DEFAULT 0,
    loopable         INTEGER NOT NULL DEFAULT 0 CHECK (loopable IN (0, 1)),
    pinned           INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
    meta_json        TEXT,
    usage_count      INTEGER NOT NULL DEFAULT 1,
    last_used_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    created_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_v2_assets_kind_lru
    ON assets(media_kind, pinned, last_used_at);

CREATE INDEX IF NOT EXISTS idx_v2_assets_provider
    ON assets(provider, model);

CREATE TABLE IF NOT EXISTS asset_tags (
    asset_id TEXT NOT NULL REFERENCES assets(asset_id) ON DELETE CASCADE,
    tag      TEXT NOT NULL,
    PRIMARY KEY (asset_id, tag)
);

CREATE INDEX IF NOT EXISTS idx_v2_tags ON asset_tags(tag);

CREATE TABLE IF NOT EXISTS batch_jobs (
    batch_id     TEXT PRIMARY KEY,
    media_kind   TEXT NOT NULL CHECK (media_kind IN ('image', 'audio')),
    total_items  INTEGER NOT NULL,
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE TABLE IF NOT EXISTS jobs (
    job_id        TEXT PRIMARY KEY,
    batch_id      TEXT REFERENCES batch_jobs(batch_id) ON DELETE SET NULL,
    media_kind    TEXT NOT NULL CHECK (media_kind IN ('image', 'audio')),
    provider      TEXT NOT NULL,
    status        TEXT NOT NULL DEFAULT 'queued' CHECK (status IN (
                      'queued', 'running', 'completed', 'failed', 'cancelled'
                  )),
    request_json  TEXT NOT NULL,
    asset_id      TEXT REFERENCES assets(asset_id) ON DELETE SET NULL,
    retry_count   INTEGER NOT NULL DEFAULT 0,
    latency_ms    INTEGER DEFAULT 0,
    error_message TEXT,
    created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_v2_jobs_status ON jobs(status, created_at);
CREATE INDEX IF NOT EXISTS idx_v2_jobs_batch  ON jobs(batch_id) WHERE batch_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS semantic_embeddings (
    asset_id       TEXT PRIMARY KEY REFERENCES assets(asset_id) ON DELETE CASCADE,
    media_kind     TEXT NOT NULL,
    style_preset   TEXT,
    source_text    TEXT NOT NULL,
    model_name     TEXT NOT NULL DEFAULT 'local:char_ngram_256',
    dims           INTEGER NOT NULL DEFAULT 256,
    embedding_blob BLOB NOT NULL,
    l2_norm        REAL NOT NULL CHECK (l2_norm > 0.0)
);

CREATE INDEX IF NOT EXISTS idx_v2_emb_kind ON semantic_embeddings(media_kind, style_preset);

CREATE TABLE IF NOT EXISTS cache_entries (
    cache_key    TEXT PRIMARY KEY,
    relpath      TEXT NOT NULL,
    size_bytes   INTEGER NOT NULL,
    last_hit_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
"""


def new_v2_id(prefix: str) -> str:
    """Generate a compact time-sortable unique identifier (e.g. img_..., aud_..., job_...)."""
    ts_hex = f"{int(time.time() * 1000):011x}"
    rand_hex = secrets.token_hex(4)
    return f"{prefix}_{ts_hex}{rand_hex}"


class DatabaseV2:
    """Manages SQLite WAL database lifecycle without re-running DDL per request."""

    def __init__(self, db_path: Path | str) -> None:
        self.db_path = Path(db_path)
        self._initialized = False
        self._init_lock = threading.Lock()

    def initialize(self) -> None:
        if self._initialized:
            return
        with self._init_lock:
            if self._initialized:
                return
            self.db_path.parent.mkdir(parents=True, exist_ok=True)
            conn = self._connect_raw()
            try:
                conn.execute("PRAGMA journal_mode = WAL;")
                conn.execute("PRAGMA synchronous = NORMAL;")
                conn.executescript(SCHEMA_V2_SQL)
                conn.commit()
                self._initialized = True
            finally:
                conn.close()

    def _connect_raw(self) -> sqlite3.Connection:
        conn = sqlite3.connect(str(self.db_path), timeout=10.0, check_same_thread=False)
        conn.row_factory = sqlite3.Row
        conn.execute("PRAGMA foreign_keys = ON;")
        conn.execute("PRAGMA busy_timeout = 5000;")
        return conn

    def connect(self) -> sqlite3.Connection:
        if not self._initialized:
            self.initialize()
        return self._connect_raw()
