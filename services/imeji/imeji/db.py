"""SQLite connection, schema initialization, and budget hard-cap triggers for imeji."""

from __future__ import annotations

import secrets
import sqlite3
import time
from pathlib import Path

from .config import DB_PATH

SCHEMA_SQL = """
CREATE TABLE IF NOT EXISTS assets (
    asset_id          TEXT PRIMARY KEY,
    concept_id        TEXT NOT NULL,
    exact_hash        TEXT NOT NULL UNIQUE,
    phash             TEXT,
    asset_type        TEXT NOT NULL CHECK (asset_type IN (
                          'illustration', 'character_full', 'character_layer', 'sprite_sheet',
                          'intro', 'outro', 'background'
                      )),
    style_preset      TEXT NOT NULL,
    aspect_ratio      TEXT NOT NULL,
    variant_key       TEXT NOT NULL DEFAULT 'default',
    parent_asset_id   TEXT REFERENCES assets(asset_id) ON DELETE SET NULL,
    derivation_method TEXT NOT NULL CHECK (derivation_method IN (
                          'generated_batch_flash', 'generated_flash',
                          'generated_pro', 'smart_crop', 'sheet_slice',
                          'manual_import', 'google_flow'
                      )),
    prompt_used       TEXT,
    negative_prompt   TEXT,
    png_relpath       TEXT,
    webp_relpath      TEXT,
    media_relpath     TEXT,
    mime_type         TEXT,
    duration_ms       INTEGER DEFAULT 0,
    width             INTEGER NOT NULL,
    height            INTEGER NOT NULL,
    png_bytes         INTEGER DEFAULT 0,
    webp_bytes        INTEGER DEFAULT 0,
    anchor_meta_json  TEXT,
    qc_status         TEXT NOT NULL DEFAULT 'pending' CHECK (qc_status IN (
                          'pending', 'approved', 'rejected', 'archived'
                      )),
    qc_report_json    TEXT,
    usage_count       INTEGER NOT NULL DEFAULT 0,
    last_used_at      TEXT,
    created_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_assets_concept_style
    ON assets(concept_id, style_preset, aspect_ratio)
    WHERE qc_status = 'approved';

CREATE TABLE IF NOT EXISTS asset_tags (
    asset_id   TEXT NOT NULL REFERENCES assets(asset_id) ON DELETE CASCADE,
    tag        TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    PRIMARY KEY (asset_id, tag)
);

CREATE INDEX IF NOT EXISTS idx_asset_tags_tag
    ON asset_tags(tag);

CREATE TABLE IF NOT EXISTS concept_aliases (
    alias_key            TEXT PRIMARY KEY,
    canonical_concept_id TEXT NOT NULL,
    source_system        TEXT NOT NULL CHECK (source_system IN (
                             'opencut', 'qbank', 'anki', 'mcp', 'webui', 'manual'
                         )),
    raw_label            TEXT,
    confidence           REAL NOT NULL DEFAULT 1.0 CHECK (confidence >= 0.0 AND confidence <= 1.0),
    created_at           TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_aliases_canonical
    ON concept_aliases(canonical_concept_id);

CREATE TABLE IF NOT EXISTS semantic_embeddings (
    embedding_id   INTEGER PRIMARY KEY AUTOINCREMENT,
    asset_id       TEXT NOT NULL REFERENCES assets(asset_id) ON DELETE CASCADE,
    concept_id     TEXT NOT NULL,
    style_preset   TEXT NOT NULL,
    source_text    TEXT NOT NULL,
    model_name     TEXT NOT NULL,
    dims           INTEGER NOT NULL,
    embedding_blob BLOB NOT NULL,
    l2_norm        REAL NOT NULL CHECK (l2_norm > 0.0),
    created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    UNIQUE (asset_id, model_name)
);

CREATE INDEX IF NOT EXISTS idx_embeddings_style_model
    ON semantic_embeddings(style_preset, model_name);

CREATE TABLE IF NOT EXISTS estimate_tokens (
    token              TEXT PRIMARY KEY,
    request_source     TEXT NOT NULL,
    payload_hash       TEXT NOT NULL,
    items_json         TEXT NOT NULL,
    tier               TEXT NOT NULL CHECK (tier IN (
                           'batch_flash', 'batch_pro', 'realtime_flash', 'realtime_pro'
                       )),
    bucket             TEXT NOT NULL CHECK (bucket IN ('illustrations', 'izumi', 'experimental')),
    estimated_cost_vnd INTEGER NOT NULL CHECK (estimated_cost_vnd >= 0),
    consumed           INTEGER NOT NULL DEFAULT 0 CHECK (consumed IN (0, 1)),
    expires_at         TEXT NOT NULL,
    created_at         TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE TABLE IF NOT EXISTS batch_queue (
    queue_id              TEXT PRIMARY KEY,
    idempotency_key       TEXT NOT NULL UNIQUE,
    concept_id            TEXT NOT NULL,
    exact_hash            TEXT NOT NULL,
    style_preset          TEXT NOT NULL,
    aspect_ratio          TEXT NOT NULL,
    variant_key           TEXT NOT NULL DEFAULT 'default',
    prompt_payload_json   TEXT NOT NULL,
    tier                  TEXT NOT NULL CHECK (tier IN (
                              'batch_flash', 'batch_pro', 'realtime_flash', 'realtime_pro'
                          )),
    bucket                TEXT NOT NULL CHECK (bucket IN ('illustrations', 'izumi', 'experimental')),
    priority              INTEGER NOT NULL DEFAULT 50,
    status                TEXT NOT NULL DEFAULT 'queued' CHECK (status IN (
                              'queued', 'reserved', 'submitted', 'processing',
                              'postprocessing', 'completed', 'failed', 'cancelled'
                          )),
    estimated_cost_vnd    INTEGER NOT NULL CHECK (estimated_cost_vnd >= 0),
    provider_batch_job_id TEXT,
    resulting_asset_id    TEXT REFERENCES assets(asset_id) ON DELETE SET NULL,
    estimate_token        TEXT REFERENCES estimate_tokens(token) ON DELETE SET NULL,
    requested_by          TEXT NOT NULL,
    retry_count           INTEGER NOT NULL DEFAULT 0,
    error_message         TEXT,
    created_at            TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at            TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE TABLE IF NOT EXISTS budget_monthly_config (
    billing_month            TEXT PRIMARY KEY,
    hard_cap_vnd             INTEGER NOT NULL DEFAULT 258491,
    warn_threshold_pct       INTEGER NOT NULL DEFAULT 80,
    bucket_illustrations_vnd INTEGER NOT NULL DEFAULT 0,
    bucket_izumi_vnd         INTEGER NOT NULL DEFAULT 258491,
    bucket_experimental_vnd  INTEGER NOT NULL DEFAULT 0,
    fx_rate_vnd_per_usd      INTEGER NOT NULL DEFAULT 25849,
    manual_lock              INTEGER NOT NULL DEFAULT 0 CHECK (manual_lock IN (0, 1)),
    updated_at               TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    CHECK (bucket_illustrations_vnd + bucket_izumi_vnd + bucket_experimental_vnd <= hard_cap_vnd)
);

CREATE TABLE IF NOT EXISTS budget_ledger (
    entry_id        INTEGER PRIMARY KEY AUTOINCREMENT,
    billing_month   TEXT NOT NULL REFERENCES budget_monthly_config(billing_month),
    bucket          TEXT NOT NULL CHECK (bucket IN ('illustrations', 'izumi', 'experimental')),
    entry_type      TEXT NOT NULL CHECK (entry_type IN (
                        'reserve', 'reconcile', 'release', 'adjustment'
                    )),
    amount_vnd      INTEGER NOT NULL,
    cost_usd_micros INTEGER DEFAULT 0,
    provider_model  TEXT,
    api_mode        TEXT CHECK (api_mode IN ('batch', 'realtime', 'manual')),
    queue_id        TEXT REFERENCES batch_queue(queue_id) ON DELETE SET NULL,
    asset_id        TEXT REFERENCES assets(asset_id) ON DELETE SET NULL,
    request_source  TEXT NOT NULL,
    note            TEXT,
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_ledger_month_bucket
    ON budget_ledger(billing_month, bucket);

CREATE INDEX IF NOT EXISTS idx_ledger_queue
    ON budget_ledger(queue_id) WHERE queue_id IS NOT NULL;

CREATE VIEW IF NOT EXISTS v_budget_monthly_summary AS
SELECT
    c.billing_month,
    c.hard_cap_vnd,
    c.warn_threshold_pct,
    c.manual_lock,
    COALESCE(SUM(l.amount_vnd), 0) AS used_vnd,
    c.hard_cap_vnd - COALESCE(SUM(l.amount_vnd), 0) AS remaining_vnd,
    ROUND(COALESCE(SUM(l.amount_vnd), 0) * 100.0 / c.hard_cap_vnd, 2) AS percent_used,
    CASE
        WHEN COALESCE(SUM(l.amount_vnd), 0) * 100 >= c.hard_cap_vnd * c.warn_threshold_pct THEN 1
        ELSE 0
    END AS is_warning_80,
    CASE
        WHEN c.manual_lock = 1 OR COALESCE(SUM(l.amount_vnd), 0) >= c.hard_cap_vnd THEN 1
        ELSE 0
    END AS is_hard_locked
FROM budget_monthly_config c
LEFT JOIN budget_ledger l ON l.billing_month = c.billing_month
GROUP BY c.billing_month;

CREATE VIEW IF NOT EXISTS v_budget_bucket_summary AS
SELECT
    c.billing_month,
    b.bucket,
    CASE b.bucket
        WHEN 'illustrations' THEN c.bucket_illustrations_vnd
        WHEN 'izumi' THEN c.bucket_izumi_vnd
        WHEN 'experimental' THEN c.bucket_experimental_vnd
    END AS bucket_cap_vnd,
    COALESCE(SUM(l.amount_vnd), 0) AS used_vnd
FROM budget_monthly_config c
CROSS JOIN (
    SELECT 'illustrations' AS bucket
    UNION ALL SELECT 'izumi'
    UNION ALL SELECT 'experimental'
) b
LEFT JOIN budget_ledger l
    ON l.billing_month = c.billing_month AND l.bucket = b.bucket
GROUP BY c.billing_month, b.bucket;

CREATE TRIGGER IF NOT EXISTS trg_budget_hard_cap
BEFORE INSERT ON budget_ledger
WHEN NEW.entry_type = 'reserve' AND NEW.amount_vnd > 0
BEGIN
    SELECT RAISE(ABORT, 'BUDGET_GUARD_MANUAL_LOCK')
    WHERE (SELECT manual_lock FROM budget_monthly_config WHERE billing_month = NEW.billing_month) = 1;

    SELECT RAISE(ABORT, 'BUDGET_GUARD_HARD_CAP')
    WHERE (
        COALESCE((SELECT SUM(amount_vnd) FROM budget_ledger WHERE billing_month = NEW.billing_month), 0)
        + NEW.amount_vnd
    ) > (
        SELECT hard_cap_vnd FROM budget_monthly_config WHERE billing_month = NEW.billing_month
    );

    SELECT RAISE(ABORT, 'BUDGET_GUARD_BUCKET_CAP')
    WHERE (
        COALESCE((SELECT SUM(amount_vnd) FROM budget_ledger WHERE billing_month = NEW.billing_month AND bucket = NEW.bucket), 0)
        + NEW.amount_vnd
    ) > (
        SELECT CASE NEW.bucket
            WHEN 'illustrations' THEN bucket_illustrations_vnd
            WHEN 'izumi' THEN bucket_izumi_vnd
            WHEN 'experimental' THEN bucket_experimental_vnd
        END
        FROM budget_monthly_config
        WHERE billing_month = NEW.billing_month
    );
END;
"""


def get_connection(db_path: Path | str | None = None) -> sqlite3.Connection:
    """Open a SQLite connection configured with mandatory WAL/FK/timeout PRAGMAs."""
    target = str(db_path or DB_PATH)
    if target != ":memory:":
        Path(target).parent.mkdir(parents=True, exist_ok=True)
    conn = sqlite3.connect(target, timeout=30.0, isolation_level=None, check_same_thread=False)
    conn.row_factory = sqlite3.Row
    conn.execute("PRAGMA journal_mode = WAL;")
    conn.execute("PRAGMA foreign_keys = ON;")
    conn.execute("PRAGMA busy_timeout = 30000;")
    conn.execute("PRAGMA synchronous = NORMAL;")
    return conn


def _migrate_assets_table(conn: sqlite3.Connection) -> None:
    """Safely upgrade existing assets table to support intro/outro/background and google_flow."""
    cols = {r["name"] for r in conn.execute("PRAGMA table_info(assets)").fetchall()}
    if "media_relpath" in cols:
        return

    conn.execute("PRAGMA foreign_keys = OFF;")
    conn.execute("PRAGMA legacy_alter_table = ON;")
    conn.execute("BEGIN IMMEDIATE")
    try:
        conn.execute("ALTER TABLE assets RENAME TO _assets_legacy;")
        conn.execute(
            """
            CREATE TABLE assets (
                asset_id          TEXT PRIMARY KEY,
                concept_id        TEXT NOT NULL,
                exact_hash        TEXT NOT NULL UNIQUE,
                phash             TEXT,
                asset_type        TEXT NOT NULL CHECK (asset_type IN (
                                      'illustration', 'character_full', 'character_layer', 'sprite_sheet',
                                      'intro', 'outro', 'background'
                                  )),
                style_preset      TEXT NOT NULL,
                aspect_ratio      TEXT NOT NULL,
                variant_key       TEXT NOT NULL DEFAULT 'default',
                parent_asset_id   TEXT REFERENCES assets(asset_id) ON DELETE SET NULL,
                derivation_method TEXT NOT NULL CHECK (derivation_method IN (
                                      'generated_batch_flash', 'generated_flash',
                                      'generated_pro', 'smart_crop', 'sheet_slice',
                                      'manual_import', 'google_flow'
                                  )),
                prompt_used       TEXT,
                negative_prompt   TEXT,
                png_relpath       TEXT,
                webp_relpath      TEXT,
                media_relpath     TEXT,
                mime_type         TEXT,
                duration_ms       INTEGER DEFAULT 0,
                width             INTEGER NOT NULL,
                height            INTEGER NOT NULL,
                png_bytes         INTEGER DEFAULT 0,
                webp_bytes        INTEGER DEFAULT 0,
                anchor_meta_json  TEXT,
                qc_status         TEXT NOT NULL DEFAULT 'pending' CHECK (qc_status IN (
                                      'pending', 'approved', 'rejected', 'archived'
                                  )),
                qc_report_json    TEXT,
                usage_count       INTEGER NOT NULL DEFAULT 0,
                last_used_at      TEXT,
                created_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
                updated_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
            );
            """
        )
        conn.execute(
            """
            INSERT INTO assets (
                asset_id, concept_id, exact_hash, phash, asset_type,
                style_preset, aspect_ratio, variant_key, parent_asset_id,
                derivation_method, prompt_used, negative_prompt,
                png_relpath, webp_relpath, width, height, png_bytes, webp_bytes,
                anchor_meta_json, qc_status, qc_report_json,
                usage_count, last_used_at, created_at, updated_at
            )
            SELECT
                asset_id, concept_id, exact_hash, phash, asset_type,
                style_preset, aspect_ratio, variant_key, parent_asset_id,
                derivation_method, prompt_used, negative_prompt,
                png_relpath, webp_relpath, width, height, png_bytes, webp_bytes,
                anchor_meta_json, qc_status, qc_report_json,
                usage_count, last_used_at, created_at, updated_at
            FROM _assets_legacy;
            """
        )
        conn.execute("DROP TABLE _assets_legacy;")
        conn.execute(
            """
            CREATE INDEX IF NOT EXISTS idx_assets_concept_style
                ON assets(concept_id, style_preset, aspect_ratio)
                WHERE qc_status = 'approved';
            """
        )
        conn.execute("COMMIT")
    except Exception:
        conn.execute("ROLLBACK")
        raise
    finally:
        conn.execute("PRAGMA legacy_alter_table = OFF;")
        conn.execute("PRAGMA foreign_keys = ON;")


def _repair_legacy_fk_refs(conn: sqlite3.Connection) -> None:
    """Repair any child tables whose FK was rewritten to _assets_legacy during an earlier rename."""
    broken = conn.execute(
        "SELECT name, sql FROM sqlite_master WHERE type = 'table' AND sql LIKE '%_assets_legacy%'"
    ).fetchall()
    if not broken:
        return

    conn.execute("PRAGMA foreign_keys = OFF;")
    conn.execute("PRAGMA legacy_alter_table = ON;")
    conn.execute("BEGIN IMMEDIATE")
    try:
        for row in broken:
            tname = str(row["name"])
            fixed_sql = str(row["sql"]).replace('"_assets_legacy"', "assets").replace("_assets_legacy", "assets")
            tmp_name = f"_tmp_fix_{tname}"
            conn.execute(f"ALTER TABLE {tname} RENAME TO {tmp_name};")
            conn.execute(fixed_sql)
            cols = [c["name"] for c in conn.execute(f"PRAGMA table_info({tmp_name})").fetchall()]
            col_list = ", ".join(cols)
            conn.execute(f"INSERT INTO {tname} ({col_list}) SELECT {col_list} FROM {tmp_name};")
            conn.execute(f"DROP TABLE {tmp_name};")
        conn.execute("COMMIT")
    except Exception:
        conn.execute("ROLLBACK")
        raise
    finally:
        conn.execute("PRAGMA legacy_alter_table = OFF;")
        conn.execute("PRAGMA foreign_keys = ON;")


def init_db(conn_or_path: sqlite3.Connection | Path | str | None = None) -> sqlite3.Connection:
    """Initialize schema and return an open connection."""
    if isinstance(conn_or_path, sqlite3.Connection):
        conn = conn_or_path
    else:
        conn = get_connection(conn_or_path)
    conn.executescript(SCHEMA_SQL)
    _migrate_assets_table(conn)
    _repair_legacy_fk_refs(conn)
    return conn


def new_id(prefix: str) -> str:
    """Generate a compact sortable unique identifier with prefix."""
    ts_hex = f"{int(time.time() * 1000):011x}"
    rand_hex = secrets.token_hex(4)
    return f"{prefix}_{ts_hex}{rand_hex}"
