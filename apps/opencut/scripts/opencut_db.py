#!/usr/bin/env python3
"""Unified SQLite database layer (`workspace/opencut.db`) for OpenCut IMEJI (stdlib only).

Consolidates:
  - `lessons/_jobs/jobs.db` (`jobs`, `stages`)
  - `lessons/_jobs/weekly_plans.json` (`weekly_plans`)
  - `workspace/factory_state.sqlite` (`lessons`, `stage_events`, `render_scenes`)
  - New telemetry & maintenance tables (`job_steps`, `scene_cache`, `pron_overrides`)

All connections enable `PRAGMA journal_mode=WAL`, `PRAGMA foreign_keys=ON`,
and `PRAGMA busy_timeout=5000`. Schema changes are versioned via `scripts/migrations/*.sql`.

Legacy files are never deleted: `migrate_legacy_files()` creates a timestamped `.bak` copy
once and copies rows idempotently (`INSERT OR IGNORE`) into `workspace/opencut.db`.
"""
from __future__ import annotations

import argparse
import contextlib
import datetime as dt
import json
import os
import shutil
import sqlite3
import sys
from pathlib import Path
from typing import Any, Iterator

_FROZEN = bool(getattr(sys, "frozen", False))
REPO = Path(os.environ["OPENCUT_REPO"]).resolve() if os.environ.get("OPENCUT_REPO") else (
    Path(sys.executable).resolve().parent if _FROZEN else Path(__file__).resolve().parent.parent
)
DEFAULT_DB = REPO / "workspace" / "opencut.db"
_REPO_MIGRATIONS = REPO / "scripts" / "migrations"
MIGRATIONS_DIR = _REPO_MIGRATIONS if _REPO_MIGRATIONS.is_dir() else (Path(__file__).resolve().parent / "migrations")
LEGACY_JOBS_DB = REPO / "lessons" / "_jobs" / "jobs.db"
LEGACY_FACTORY_DB = REPO / "workspace" / "factory_state.sqlite"
LEGACY_WEEKLY_PLANS = REPO / "lessons" / "_jobs" / "weekly_plans.json"


def _now_iso() -> str:
    return dt.datetime.now(dt.timezone.utc).isoformat()


def connect(db_path: Path | str = DEFAULT_DB, *, check_same_thread: bool = True) -> sqlite3.Connection:
    """Open a WAL-mode SQLite connection with `busy_timeout=30000` and `foreign_keys=ON`."""
    path = Path(db_path)
    path.parent.mkdir(parents=True, exist_ok=True)
    conn = sqlite3.connect(str(path), timeout=30.0, check_same_thread=check_same_thread)
    conn.row_factory = sqlite3.Row
    conn.execute("PRAGMA journal_mode=WAL;")
    conn.execute("PRAGMA foreign_keys=ON;")
    conn.execute("PRAGMA busy_timeout=30000;")
    return conn


@contextlib.contextmanager
def write_tx(conn: sqlite3.Connection) -> Iterator[sqlite3.Connection]:
    """Run an atomic SQLite write transaction using `BEGIN IMMEDIATE` to prevent write-lock races."""
    if conn.in_transaction:
        raise sqlite3.OperationalError("write_tx() cannot be nested inside an active transaction")
    conn.execute("BEGIN IMMEDIATE")
    try:
        yield conn
        conn.commit()
    except Exception:
        conn.rollback()
        raise


def apply_migrations(db_path: Path | str = DEFAULT_DB) -> list[str]:
    """Apply all pending `scripts/migrations/*.sql` files in lexical order. Returns applied versions."""
    applied: list[str] = []
    conn = connect(db_path)
    try:
        conn.execute(
            """
            CREATE TABLE IF NOT EXISTS schema_migrations (
                version    TEXT PRIMARY KEY,
                applied_at TEXT NOT NULL
            )
            """
        )
        existing = {
            row["version"]
            for row in conn.execute("SELECT version FROM schema_migrations").fetchall()
        }
        for sql_file in sorted(MIGRATIONS_DIR.glob("*.sql")):
            version = sql_file.stem
            if version in existing:
                continue
            sql = sql_file.read_text(encoding="utf-8")
            with conn:
                conn.executescript(sql)
                conn.execute(
                    "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (?, ?)",
                    (version, _now_iso()),
                )
            applied.append(version)
    finally:
        conn.close()
    return applied


def _backup_once(path: Path) -> Path | None:
    """Create a `.bak` copy next to `path` if no backup exists yet. Never removes `path`."""
    if not path.is_file():
        return None
    existing = list(path.parent.glob(f"{path.name}.bak*"))
    if existing:
        return existing[0]
    stamp = dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    bak = path.with_name(f"{path.name}.bak.{stamp}")
    shutil.copy2(path, bak)
    return bak


def _table_exists(conn: sqlite3.Connection, table: str) -> bool:
    row = conn.execute(
        "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?", (table,)
    ).fetchone()
    return row is not None


def migrate_legacy_files(
    db_path: Path | str = DEFAULT_DB,
    *,
    legacy_jobs_db: Path | None = LEGACY_JOBS_DB,
    legacy_factory_db: Path | None = LEGACY_FACTORY_DB,
    legacy_weekly_plans: Path | None = LEGACY_WEEKLY_PLANS,
) -> dict[str, Any]:
    """Idempotently migrate data from legacy SQLite/JSON files into `db_path`, backing up originals first."""
    target = Path(db_path).resolve()
    apply_migrations(target)
    report: dict[str, Any] = {
        "db_path": str(target),
        "backups": [],
        "migrated": {
            "jobs": 0,
            "stages": 0,
            "lessons": 0,
            "stage_events": 0,
            "render_scenes": 0,
            "weekly_plans": 0,
        },
    }

    conn = connect(target)
    try:
        migrated_markers = {
            row["version"]
            for row in conn.execute("SELECT version FROM schema_migrations").fetchall()
        }

        def _mark_migrated(key: str) -> None:
            with conn:
                conn.execute(
                    "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (?, ?)",
                    (f"legacy_migrated:{key}", _now_iso()),
                )

        # 1. Legacy jobs.db
        if (
            legacy_jobs_db
            and legacy_jobs_db.is_file()
            and legacy_jobs_db.resolve() != target
            and "legacy_migrated:jobs.db" not in migrated_markers
        ):
            bak = _backup_once(legacy_jobs_db)
            if bak:
                report["backups"].append(str(bak))
            src = sqlite3.connect(str(legacy_jobs_db))
            src.row_factory = sqlite3.Row
            try:
                if _table_exists(src, "jobs"):
                    rows = src.execute("SELECT id, status, spec, outputs, error, created, updated FROM jobs").fetchall()
                    with conn:
                        for r in rows:
                            cur = conn.execute(
                                "INSERT OR IGNORE INTO jobs (id, status, spec, outputs, error, created, updated) "
                                "VALUES (?, ?, ?, ?, ?, ?, ?)",
                                (r["id"], r["status"], r["spec"], r["outputs"], r["error"], r["created"], r["updated"]),
                            )
                            report["migrated"]["jobs"] += cur.rowcount
                if _table_exists(src, "stages"):
                    rows = src.execute("SELECT job_id, stage, status, input_hash, info FROM stages").fetchall()
                    with conn:
                        for r in rows:
                            cur = conn.execute(
                                "INSERT OR IGNORE INTO stages (job_id, stage, status, input_hash, info) "
                                "VALUES (?, ?, ?, ?, ?)",
                                (r["job_id"], r["stage"], r["status"], r["input_hash"], r["info"]),
                            )
                            report["migrated"]["stages"] += cur.rowcount
            finally:
                src.close()
            _mark_migrated("jobs.db")

        # 2. Legacy factory_state.sqlite
        if (
            legacy_factory_db
            and legacy_factory_db.is_file()
            and legacy_factory_db.resolve() != target
            and "legacy_migrated:factory_state.sqlite" not in migrated_markers
        ):
            bak = _backup_once(legacy_factory_db)
            if bak:
                report["backups"].append(str(bak))
            src = sqlite3.connect(str(legacy_factory_db))
            src.row_factory = sqlite3.Row
            try:
                if _table_exists(src, "lessons"):
                    cols = [
                        "lesson_id", "title", "level", "profile", "style_recipe", "aspect", "status",
                        "source_path", "lesson_dir", "video_path", "short_path", "qc_summary_json",
                        "cache_stats_json", "review_note_path", "scheduled_publish_at",
                        "youtube_video_id", "error_message", "created_at", "updated_at",
                    ]
                    placeholders = ", ".join("?" for _ in cols)
                    rows = src.execute(f"SELECT {', '.join(cols)} FROM lessons").fetchall()
                    with conn:
                        for r in rows:
                            cur = conn.execute(
                                f"INSERT OR IGNORE INTO lessons ({', '.join(cols)}) VALUES ({placeholders})",
                                tuple(r[c] for c in cols),
                            )
                            report["migrated"]["lessons"] += cur.rowcount
                if _table_exists(src, "stage_events"):
                    rows = src.execute(
                        "SELECT lesson_id, from_status, to_status, agent, details_json, created_at FROM stage_events"
                    ).fetchall()
                    existing_ev = {
                        (r["lesson_id"], r["to_status"], r["created_at"])
                        for r in conn.execute("SELECT lesson_id, to_status, created_at FROM stage_events").fetchall()
                    }
                    with conn:
                        for r in rows:
                            key = (r["lesson_id"], r["to_status"], r["created_at"])
                            if key in existing_ev:
                                continue
                            conn.execute(
                                "INSERT INTO stage_events (lesson_id, from_status, to_status, agent, details_json, created_at) "
                                "VALUES (?, ?, ?, ?, ?, ?)",
                                (r["lesson_id"], r["from_status"], r["to_status"], r["agent"], r["details_json"], r["created_at"]),
                            )
                            existing_ev.add(key)
                            report["migrated"]["stage_events"] += 1
                if _table_exists(src, "render_scenes"):
                    rows = src.execute(
                        "SELECT lesson_id, scene_index, scene_hash, template, aspect, cache_hit, render_ms, updated_at "
                        "FROM render_scenes"
                    ).fetchall()
                    with conn:
                        for r in rows:
                            cur = conn.execute(
                                "INSERT OR IGNORE INTO render_scenes "
                                "(lesson_id, scene_index, scene_hash, template, aspect, cache_hit, render_ms, updated_at) "
                                "VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                                (
                                    r["lesson_id"], r["scene_index"], r["scene_hash"], r["template"],
                                    r["aspect"], r["cache_hit"], r["render_ms"], r["updated_at"],
                                ),
                            )
                            report["migrated"]["render_scenes"] += cur.rowcount
            finally:
                src.close()
            _mark_migrated("factory_state.sqlite")

        # 3. Legacy weekly_plans.json
        if (
            legacy_weekly_plans
            and legacy_weekly_plans.is_file()
            and "legacy_migrated:weekly_plans.json" not in migrated_markers
        ):
            bak = _backup_once(legacy_weekly_plans)
            if bak:
                report["backups"].append(str(bak))
            try:
                raw = json.loads(legacy_weekly_plans.read_text(encoding="utf-8"))
            except (OSError, ValueError):
                raw = []
            if isinstance(raw, list):
                now = _now_iso()
                with conn:
                    for idx, item in enumerate(raw):
                        if not isinstance(item, dict):
                            continue
                        key = str(item.get("start_date") or item.get("week_label") or f"plan_{idx}")
                        cur = conn.execute(
                            "INSERT OR IGNORE INTO weekly_plans "
                            "(plan_key, start_date, week_label, payload_json, created_at, updated_at) "
                            "VALUES (?, ?, ?, ?, ?, ?)",
                            (
                                key,
                                str(item.get("start_date") or ""),
                                str(item.get("week_label") or ""),
                                json.dumps(item, ensure_ascii=False),
                                str(item.get("created_at") or now),
                                now,
                            ),
                        )
                        report["migrated"]["weekly_plans"] += cur.rowcount
            _mark_migrated("weekly_plans.json")
    finally:
        conn.close()
    return report


# ---- Convenience helpers for unified tables ----

def record_job_step(
    job_id: str,
    stage: str,
    *,
    status: str = "done",
    duration_ms: int = 0,
    cache_hit_rate: float = 0.0,
    llm_tokens: int = 0,
    details: dict[str, Any] | None = None,
    db_path: Path | str = DEFAULT_DB,
) -> int:
    """Insert a telemetry row into `job_steps` (duration_ms, cache_hit_rate, llm_tokens)."""
    apply_migrations(db_path)
    conn = connect(db_path)
    try:
        with conn:
            cur = conn.execute(
                "INSERT INTO job_steps (job_id, stage, status, duration_ms, cache_hit_rate, llm_tokens, details_json, created_at) "
                "VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                (
                    job_id,
                    stage,
                    status,
                    int(duration_ms),
                    float(cache_hit_rate),
                    int(llm_tokens),
                    json.dumps(details or {}, ensure_ascii=False),
                    _now_iso(),
                ),
            )
            return int(cur.lastrowid or 0)
    finally:
        conn.close()


def list_job_steps(job_id: str | None = None, *, db_path: Path | str = DEFAULT_DB) -> list[dict[str, Any]]:
    apply_migrations(db_path)
    conn = connect(db_path)
    try:
        if job_id is not None:
            rows = conn.execute(
                "SELECT * FROM job_steps WHERE job_id = ? ORDER BY id ASC", (job_id,)
            ).fetchall()
        else:
            rows = conn.execute("SELECT * FROM job_steps ORDER BY id DESC LIMIT 200").fetchall()
        return [dict(r) for r in rows]
    finally:
        conn.close()


def save_weekly_plan(record: dict[str, Any], *, db_path: Path | str = DEFAULT_DB) -> dict[str, Any]:
    apply_migrations(db_path)
    key = str(record.get("start_date") or record.get("week_label") or _now_iso())
    now = _now_iso()
    conn = connect(db_path)
    try:
        with conn:
            conn.execute(
                """
                INSERT INTO weekly_plans (plan_key, start_date, week_label, payload_json, created_at, updated_at)
                VALUES (?, ?, ?, ?, ?, ?)
                ON CONFLICT(plan_key) DO UPDATE SET
                    start_date = excluded.start_date,
                    week_label = excluded.week_label,
                    payload_json = excluded.payload_json,
                    updated_at = excluded.updated_at
                """,
                (
                    key,
                    str(record.get("start_date") or ""),
                    str(record.get("week_label") or ""),
                    json.dumps(record, ensure_ascii=False),
                    str(record.get("created_at") or now),
                    now,
                ),
            )
    finally:
        conn.close()
    return record


def load_weekly_plans(*, db_path: Path | str = DEFAULT_DB, limit: int = 52) -> list[dict[str, Any]]:
    apply_migrations(db_path)
    conn = connect(db_path)
    try:
        rows = conn.execute(
            "SELECT payload_json FROM weekly_plans ORDER BY updated_at DESC LIMIT ?", (limit,)
        ).fetchall()
        out: list[dict[str, Any]] = []
        for r in rows:
            try:
                data = json.loads(r["payload_json"])
                if isinstance(data, dict):
                    out.append(data)
            except ValueError:
                continue
        return out
    finally:
        conn.close()


def upsert_pron_override(
    word: str,
    reading: str,
    *,
    source: str = "manual",
    note: str = "",
    db_path: Path | str = DEFAULT_DB,
) -> None:
    apply_migrations(db_path)
    conn = connect(db_path)
    try:
        with conn:
            conn.execute(
                """
                INSERT INTO pron_overrides (word, reading, source, note, updated_at)
                VALUES (?, ?, ?, ?, ?)
                ON CONFLICT(word) DO UPDATE SET
                    reading = excluded.reading,
                    source = excluded.source,
                    note = excluded.note,
                    updated_at = excluded.updated_at
                """,
                (word, reading, source, note, _now_iso()),
            )
    finally:
        conn.close()


def list_pron_overrides(*, db_path: Path | str = DEFAULT_DB) -> dict[str, str]:
    apply_migrations(db_path)
    conn = connect(db_path)
    try:
        rows = conn.execute("SELECT word, reading FROM pron_overrides ORDER BY word").fetchall()
        return {r["word"]: r["reading"] for r in rows}
    finally:
        conn.close()


def _main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--db", default=str(DEFAULT_DB))
    sub = parser.add_subparsers(dest="cmd", required=True)
    sub.add_parser("init", help="Apply pending SQL migrations")
    sub.add_parser("migrate", help="Migrate legacy jobs.db, factory_state.sqlite, and weekly_plans.json")
    args = parser.parse_args(argv)
    if args.cmd == "init":
        applied = apply_migrations(args.db)
        print(json.dumps({"db": args.db, "applied": applied}, ensure_ascii=False, indent=2))
        return 0
    if args.cmd == "migrate":
        res = migrate_legacy_files(args.db)
        print(json.dumps(res, ensure_ascii=False, indent=2))
        return 0
    return 1


if __name__ == "__main__":
    raise SystemExit(_main())
