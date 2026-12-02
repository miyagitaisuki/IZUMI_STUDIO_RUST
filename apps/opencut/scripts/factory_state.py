#!/usr/bin/env python3
"""Factory State Machine, Multi-IDE Soft Locks & Quota Scheduler (`scripts/factory_state.py`).

Manages batch lesson production in `workspace/factory_state.sqlite` (SQLite WAL mode):
  1. Lesson lifecycle state tracking:
       INGESTED -> TTS_DONE -> STORYBOARD_OK -> QC_PASS / NEEDS_REVIEW -> RENDERED -> PUBLISHED
       (plus QUARANTINED / FAILED)
  2. Multi-IDE soft locking (`workspace/.locks/<lesson_id>.lock`):
       Atomic `O_CREAT | O_EXCL` lockfiles recording PID, agent name (`claude-code` / `antigravity`),
       host and timestamp, with stale-lock auto-recovery so two agents never collide on the same lesson.
  3. Per-scene render cache telemetry (`render_scenes` table).
  4. YouTube Data API quota-safe alternating Long (16:9) + Short (9:16) batch scheduling
     integrated directly with `scripts/youtube_quota.py`.

CLI examples:
  python scripts/factory_state.py status
  python scripts/factory_state.py register minna-15 --title "Bài 15" --level N5 --profile grammar
  python scripts/factory_state.py transition minna-15 TTS_DONE --agent antigravity
  python scripts/factory_state.py schedule --dry-run
  python scripts/factory_state.py locks
"""
from __future__ import annotations

import argparse
from contextlib import contextmanager
import datetime as dt
import json
import os
from pathlib import Path
import socket
import sqlite3
import sys
from typing import Any, Iterator

if str(Path(__file__).resolve().parent) not in sys.path:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
import opencut_db  # noqa: E402
import youtube_quota  # noqa: E402

REPO = Path(__file__).resolve().parent.parent
DEFAULT_DB = opencut_db.DEFAULT_DB
LEGACY_FACTORY_DB = REPO / "workspace" / "factory_state.sqlite"
DEFAULT_LOCKS_DIR = REPO / "workspace" / ".locks"

VALID_STATES = (
    "INGESTED",
    "TTS_DONE",
    "STORYBOARD_OK",
    "QC_PASS",
    "NEEDS_REVIEW",
    "RENDERED",
    "PUBLISHED",
    "QUARANTINED",
    "FAILED",
)


class FactoryStateError(RuntimeError):
    pass


class LessonLockError(FactoryStateError):
    """Raised when another active agent holds `workspace/.locks/<lesson_id>.lock`."""


def _now_iso() -> str:
    return dt.datetime.now(dt.timezone.utc).isoformat()


def _pid_is_alive(pid: int) -> bool:
    if pid <= 0:
        return False
    if os.name == "nt":
        try:
            import ctypes

            SYNCHRONIZE = 0x00100000
            PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
            handle = ctypes.windll.kernel32.OpenProcess(SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
            if not handle:
                return False
            try:
                exit_code = ctypes.c_ulong()
                ok = ctypes.windll.kernel32.GetExitCodeProcess(handle, ctypes.byref(exit_code))
                STILL_ACTIVE = 259
                return bool(ok and exit_code.value == STILL_ACTIVE)
            finally:
                ctypes.windll.kernel32.CloseHandle(handle)
        except Exception:  # noqa: BLE001
            return True
    try:
        os.kill(pid, 0)
        return True
    except OSError:
        return False


def read_lock_info(lock_path: Path) -> dict[str, Any] | None:
    if not lock_path.exists():
        return None
    try:
        return json.loads(lock_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return {"raw": True}


def is_lock_stale(lock_path: Path, *, stale_after_s: float = 3600.0) -> bool:
    info = read_lock_info(lock_path)
    if not info:
        return False
    acquired = info.get("acquired_at")
    if isinstance(acquired, str):
        try:
            ts = dt.datetime.fromisoformat(acquired)
            if (dt.datetime.now(dt.timezone.utc) - ts).total_seconds() > stale_after_s:
                return True
        except ValueError:
            pass
    pid = info.get("pid")
    host = info.get("host")
    if isinstance(pid, int) and (not host or host == socket.gethostname()):
        if not _pid_is_alive(pid):
            return True
    return False


def acquire_lesson_lock(
    lesson_id: str,
    *,
    agent: str = "antigravity",
    locks_dir: Path | str = DEFAULT_LOCKS_DIR,
    stale_after_s: float = 3600.0,
) -> Path:
    """Atomically acquire `workspace/.locks/<lesson_id>.lock` (`O_CREAT | O_EXCL`)."""
    ldir = Path(locks_dir)
    ldir.mkdir(parents=True, exist_ok=True)
    safe_id = "".join(c if c.isalnum() or c in "-_." else "_" for c in lesson_id)
    lock_path = ldir / f"{safe_id}.lock"

    payload = json.dumps(
        {
            "lesson_id": lesson_id,
            "pid": os.getpid(),
            "agent": agent,
            "host": socket.gethostname(),
            "acquired_at": _now_iso(),
        },
        ensure_ascii=False,
        indent=2,
    ) + "\n"

    for attempt in range(2):
        try:
            fd = os.open(str(lock_path), os.O_CREAT | os.O_EXCL | os.O_WRONLY)
            try:
                os.write(fd, payload.encode("utf-8"))
            finally:
                os.close(fd)
            return lock_path
        except FileExistsError:
            if attempt == 0 and is_lock_stale(lock_path, stale_after_s=stale_after_s):
                lock_path.unlink(missing_ok=True)
                continue
            holder = read_lock_info(lock_path) or {}
            raise LessonLockError(
                f"lesson '{lesson_id}' is locked by agent={holder.get('agent', '?')} "
                f"pid={holder.get('pid', '?')} since {holder.get('acquired_at', '?')}"
            ) from None
    raise LessonLockError(f"could not acquire lock for '{lesson_id}'")


def release_lesson_lock(
    lesson_id: str,
    *,
    locks_dir: Path | str = DEFAULT_LOCKS_DIR,
    force: bool = False,
) -> bool:
    ldir = Path(locks_dir)
    safe_id = "".join(c if c.isalnum() or c in "-_." else "_" for c in lesson_id)
    lock_path = ldir / f"{safe_id}.lock"
    if not lock_path.exists():
        return False
    if not force:
        info = read_lock_info(lock_path) or {}
        if info.get("pid") not in (None, os.getpid()) and not is_lock_stale(lock_path):
            return False
    lock_path.unlink(missing_ok=True)
    return True


@contextmanager
def lesson_lock(
    lesson_id: str,
    *,
    agent: str = "antigravity",
    locks_dir: Path | str = DEFAULT_LOCKS_DIR,
    stale_after_s: float = 3600.0,
) -> Iterator[Path]:
    lp = acquire_lesson_lock(lesson_id, agent=agent, locks_dir=locks_dir, stale_after_s=stale_after_s)
    try:
        yield lp
    finally:
        release_lesson_lock(lesson_id, locks_dir=locks_dir)


def list_locks(locks_dir: Path | str = DEFAULT_LOCKS_DIR) -> list[dict[str, Any]]:
    ldir = Path(locks_dir)
    if not ldir.exists():
        return []
    out: list[dict[str, Any]] = []
    for p in sorted(ldir.glob("*.lock")):
        info = read_lock_info(p) or {}
        info["lock_path"] = str(p)
        info["stale"] = is_lock_stale(p)
        out.append(info)
    return out


class FactoryStateDB:
    """SQLite WAL state tracker for the Japanese Teaching Video Factory."""

    def __init__(self, db_path: Path | str = DEFAULT_DB, locks_dir: Path | str = DEFAULT_LOCKS_DIR):
        self.db_path = Path(db_path)
        self.locks_dir = Path(locks_dir)
        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self._init_schema()

    @contextmanager
    def _connect(self) -> Iterator[sqlite3.Connection]:
        conn = sqlite3.connect(str(self.db_path), timeout=15.0)
        conn.row_factory = sqlite3.Row
        try:
            conn.execute("PRAGMA journal_mode=WAL;")
            conn.execute("PRAGMA foreign_keys=ON;")
            conn.execute("PRAGMA busy_timeout=10000;")
            with conn:
                yield conn
        finally:
            conn.close()

    def _init_schema(self) -> None:
        opencut_db.apply_migrations(self.db_path)
        if self.db_path.resolve() == DEFAULT_DB.resolve() and LEGACY_FACTORY_DB.is_file():
            opencut_db.migrate_legacy_files(
                self.db_path,
                legacy_jobs_db=None,
                legacy_factory_db=LEGACY_FACTORY_DB,
                legacy_weekly_plans=None,
            )

    def upsert_lesson(
        self,
        lesson_id: str,
        *,
        title: str = "",
        level: str = "N5",
        profile: str = "grammar",
        style_recipe: str = "default",
        aspect: str = "16:9",
        status: str = "INGESTED",
        source_path: str = "",
        lesson_dir: str = "",
        agent: str = "system",
    ) -> dict[str, Any]:
        if status not in VALID_STATES:
            raise FactoryStateError(f"invalid status '{status}'; expected one of {VALID_STATES}")
        now = _now_iso()
        with self._connect() as conn:
            existing = conn.execute("SELECT status FROM lessons WHERE lesson_id = ?", (lesson_id,)).fetchone()
            if existing is None:
                conn.execute(
                    """
                    INSERT INTO lessons (
                        lesson_id, title, level, profile, style_recipe, aspect, status,
                        source_path, lesson_dir, created_at, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                    """,
                    (
                        lesson_id, title or lesson_id, level, profile, style_recipe, aspect, status,
                        source_path, lesson_dir, now, now,
                    ),
                )
                conn.execute(
                    """
                    INSERT INTO stage_events (lesson_id, from_status, to_status, agent, details_json, created_at)
                    VALUES (?, '', ?, ?, ?, ?)
                    """,
                    (lesson_id, status, agent, json.dumps({"event": "register"}), now),
                )
            else:
                conn.execute(
                    """
                    UPDATE lessons SET
                        title = CASE WHEN ? != '' THEN ? ELSE title END,
                        level = CASE WHEN ? != '' THEN ? ELSE level END,
                        profile = CASE WHEN ? != '' THEN ? ELSE profile END,
                        style_recipe = CASE WHEN ? != '' THEN ? ELSE style_recipe END,
                        aspect = CASE WHEN ? != '' THEN ? ELSE aspect END,
                        source_path = CASE WHEN ? != '' THEN ? ELSE source_path END,
                        lesson_dir = CASE WHEN ? != '' THEN ? ELSE lesson_dir END,
                        updated_at = ?
                    WHERE lesson_id = ?
                    """,
                    (
                        title, title, level, level, profile, profile, style_recipe, style_recipe,
                        aspect, aspect, source_path, source_path, lesson_dir, lesson_dir, now, lesson_id,
                    ),
                )
        return self.get_lesson(lesson_id)  # type: ignore[return-value]

    def transition(
        self,
        lesson_id: str,
        to_status: str,
        *,
        agent: str = "system",
        details: dict[str, Any] | None = None,
        video_path: str | None = None,
        short_path: str | None = None,
        qc_summary: dict[str, Any] | None = None,
        cache_stats: dict[str, Any] | None = None,
        review_note_path: str | None = None,
        scheduled_publish_at: str | None = None,
        youtube_video_id: str | None = None,
        error_message: str | None = None,
    ) -> dict[str, Any]:
        if to_status not in VALID_STATES:
            raise FactoryStateError(f"invalid status '{to_status}'; expected one of {VALID_STATES}")
        now = _now_iso()
        with self._connect() as conn:
            row = conn.execute("SELECT status FROM lessons WHERE lesson_id = ?", (lesson_id,)).fetchone()
            if row is None:
                self.upsert_lesson(lesson_id, status=to_status, agent=agent)
                from_status = ""
            else:
                from_status = str(row["status"])

            updates = ["status = ?", "updated_at = ?"]
            params: list[Any] = [to_status, now]
            field_map = {
                "video_path": video_path,
                "short_path": short_path,
                "qc_summary_json": json.dumps(qc_summary, ensure_ascii=False) if qc_summary is not None else None,
                "cache_stats_json": json.dumps(cache_stats, ensure_ascii=False) if cache_stats is not None else None,
                "review_note_path": review_note_path,
                "scheduled_publish_at": scheduled_publish_at,
                "youtube_video_id": youtube_video_id,
                "error_message": error_message,
            }
            for col, val in field_map.items():
                if val is not None:
                    updates.append(f"{col} = ?")
                    params.append(val)
            params.append(lesson_id)
            conn.execute(f"UPDATE lessons SET {', '.join(updates)} WHERE lesson_id = ?", params)
            conn.execute(
                """
                INSERT INTO stage_events (lesson_id, from_status, to_status, agent, details_json, created_at)
                VALUES (?, ?, ?, ?, ?, ?)
                """,
                (lesson_id, from_status, to_status, agent, json.dumps(details or {}, ensure_ascii=False), now),
            )
        return self.get_lesson(lesson_id)  # type: ignore[return-value]

    def record_render_cache(
        self,
        lesson_id: str,
        cache_report: dict[str, Any],
        *,
        aspect: str = "16:9",
    ) -> None:
        """Persist per-scene SHA256 cache hits/misses into `render_scenes` + summary on `lessons`."""
        now = _now_iso()
        scenes = cache_report.get("scenes") or []
        summary = {
            "aspect": aspect,
            "hits": int(cache_report.get("hits", 0)),
            "misses": int(cache_report.get("misses", 0)),
            "hit_rate": float(cache_report.get("hitRate", cache_report.get("hit_rate", 0.0))),
            "saved_frames": int(cache_report.get("savedFrames", cache_report.get("saved_frames", 0))),
            "total_scenes": len(scenes),
        }
        with self._connect() as conn:
            if conn.execute("SELECT 1 FROM lessons WHERE lesson_id = ?", (lesson_id,)).fetchone() is None:
                self.upsert_lesson(lesson_id, aspect=aspect, status="RENDERED")
            for sc in scenes:
                idx = int(sc.get("sceneIndex", sc.get("scene_index", 0)))
                h = str(sc.get("sceneHash", sc.get("scene_hash", "")))
                tpl = str(sc.get("template", ""))
                hit = 1 if sc.get("cached") else 0
                rms = int(sc.get("render_ms", 0))
                conn.execute(
                    """
                    INSERT INTO render_scenes (lesson_id, scene_index, scene_hash, template, aspect, cache_hit, render_ms, updated_at)
                    VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                    ON CONFLICT(lesson_id, scene_index, aspect) DO UPDATE SET
                        scene_hash = excluded.scene_hash,
                        template = excluded.template,
                        cache_hit = excluded.cache_hit,
                        render_ms = excluded.render_ms,
                        updated_at = excluded.updated_at
                    """,
                    (lesson_id, idx, h, tpl, aspect, hit, rms, now),
                )
            conn.execute(
                "UPDATE lessons SET cache_stats_json = ?, updated_at = ? WHERE lesson_id = ?",
                (json.dumps(summary, ensure_ascii=False), now, lesson_id),
            )

    def get_lesson(self, lesson_id: str) -> dict[str, Any] | None:
        with self._connect() as conn:
            row = conn.execute("SELECT * FROM lessons WHERE lesson_id = ?", (lesson_id,)).fetchone()
            if row is None:
                return None
            return self._row_to_dict(row)

    def list_lessons(self, *, status: str | None = None, limit: int = 200) -> list[dict[str, Any]]:
        with self._connect() as conn:
            if status:
                rows = conn.execute(
                    "SELECT * FROM lessons WHERE status = ? ORDER BY updated_at ASC LIMIT ?",
                    (status, limit),
                ).fetchall()
            else:
                rows = conn.execute(
                    "SELECT * FROM lessons ORDER BY updated_at DESC LIMIT ?",
                    (limit,),
                ).fetchall()
            return [self._row_to_dict(r) for r in rows]

    def history(self, lesson_id: str) -> list[dict[str, Any]]:
        with self._connect() as conn:
            rows = conn.execute(
                "SELECT * FROM stage_events WHERE lesson_id = ? ORDER BY id ASC",
                (lesson_id,),
            ).fetchall()
            return [
                {
                    "id": r["id"],
                    "lesson_id": r["lesson_id"],
                    "from_status": r["from_status"],
                    "to_status": r["to_status"],
                    "agent": r["agent"],
                    "details": json.loads(r["details_json"] or "{}"),
                    "created_at": r["created_at"],
                }
                for r in rows
            ]

    def status_summary(self) -> dict[str, Any]:
        with self._connect() as conn:
            rows = conn.execute("SELECT status, COUNT(*) AS cnt FROM lessons GROUP BY status").fetchall()
            counts = {r["status"]: int(r["cnt"]) for r in rows}
            total = sum(counts.values())
        return {
            "db_path": str(self.db_path),
            "total_lessons": total,
            "counts": counts,
            "active_locks": list_locks(self.locks_dir),
        }

    def claim_next_lesson(
        self,
        target_status: str,
        *,
        agent: str = "antigravity",
        stale_after_s: float = 3600.0,
    ) -> tuple[dict[str, Any], Path] | None:
        """Pick the oldest lesson in `target_status` that is NOT locked by another active agent."""
        for lesson in self.list_lessons(status=target_status):
            lid = lesson["lesson_id"]
            try:
                lp = acquire_lesson_lock(
                    lid, agent=agent, locks_dir=self.locks_dir, stale_after_s=stale_after_s
                )
                return lesson, lp
            except LessonLockError:
                continue
        return None

    def schedule_publish_batch(
        self,
        *,
        ledger: youtube_quota.Ledger | None = None,
        now: dt.datetime | None = None,
        utc_offset_hours: int = 7,
        long_hour: int = 19,
        captions_count: int = 2,
        include_thumbnail: bool = True,
        include_playlist: bool = True,
        dry_run: bool = True,
    ) -> dict[str, Any]:
        """Schedule `RENDERED` lessons (alternating long `16:9` + `--short` `9:16`) without exceeding daily YouTube quota."""
        ledger = ledger or youtube_quota.Ledger()
        now = now or dt.datetime.now(dt.timezone.utc)
        offset = dt.timedelta(hours=utc_offset_hours)
        remaining = ledger.remaining()

        # Gather existing scheduled slots so we never double-book a publish time.
        taken_long: list[dt.datetime] = []
        taken_short: list[dt.datetime] = []
        for row in self.list_lessons(limit=1000):
            ts = row.get("scheduled_publish_at") or ""
            if not ts:
                continue
            try:
                parsed = dt.datetime.fromisoformat(ts)
            except ValueError:
                continue
            if row.get("aspect") == "9:16":
                taken_short.append(parsed)
            else:
                taken_long.append(parsed)

        candidates = [
            l for l in self.list_lessons(status="RENDERED") if not (l.get("scheduled_publish_at") or "")
        ]
        # Build alternating long + short upload tasks for each rendered lesson
        tasks: list[dict[str, Any]] = []
        for l in candidates:
            if l.get("video_path") or l.get("aspect") != "9:16":
                tasks.append(
                    {
                        "lesson_id": l["lesson_id"],
                        "kind": "long",
                        "units": youtube_quota.upload_units(
                            captions=captions_count,
                            thumbnail=include_thumbnail,
                            playlist=include_playlist,
                        ),
                    }
                )
            if l.get("short_path") or l.get("aspect") == "9:16":
                tasks.append(
                    {
                        "lesson_id": l["lesson_id"],
                        "kind": "short",
                        "units": youtube_quota.upload_units(captions=0, thumbnail=False, playlist=False),
                    }
                )

        # Interleave long & short cleanly
        longs = [t for t in tasks if t["kind"] == "long"]
        shorts = [t for t in tasks if t["kind"] == "short"]
        interleaved: list[dict[str, Any]] = []
        for i in range(max(len(longs), len(shorts))):
            if i < len(longs):
                interleaved.append(longs[i])
            if i < len(shorts):
                interleaved.append(shorts[i])

        scheduled: list[dict[str, Any]] = []
        deferred: list[dict[str, Any]] = []
        budget_left = remaining

        for task in interleaved:
            units = int(task["units"])
            if units > budget_left:
                deferred.append({**task, "reason": f"insufficient_quota (need {units}, remaining {budget_left})"})
                continue

            if task["kind"] == "long":
                slot = youtube_quota.next_schedule_slot(
                    taken_long, now, youtube_quota.LONG_WEEKDAYS, (long_hour,), offset
                )
                taken_long.append(slot)
            else:
                slot = youtube_quota.next_schedule_slot(
                    taken_short, now, youtube_quota.SHORTS_WEEKDAYS, youtube_quota.SHORTS_HOURS, offset
                )
                taken_short.append(slot)

            budget_left -= units
            entry = {**task, "publish_at": slot.isoformat()}
            scheduled.append(entry)

            if not dry_run:
                ok = ledger.spend(units, f"{task['lesson_id']}:{task['kind']}", "youtube.schedule", now=now)
                if ok and task["kind"] == "long":
                    self.transition(
                        task["lesson_id"],
                        "RENDERED",
                        agent="scheduler",
                        scheduled_publish_at=slot.isoformat(),
                        details={"scheduled_kind": "long", "units": units},
                    )
                elif ok and task["kind"] == "short":
                    lesson = self.get_lesson(task["lesson_id"])
                    if lesson and not lesson.get("scheduled_publish_at"):
                        self.transition(
                            task["lesson_id"],
                            "RENDERED",
                            agent="scheduler",
                            scheduled_publish_at=slot.isoformat(),
                            details={"scheduled_kind": "short", "units": units},
                        )

        return {
            "dry_run": dry_run,
            "quota_before": remaining,
            "quota_after": budget_left,
            "scheduled": scheduled,
            "deferred": deferred,
        }

    @staticmethod
    def _row_to_dict(row: sqlite3.Row) -> dict[str, Any]:
        d = dict(row)
        d["qc_summary"] = json.loads(d.pop("qc_summary_json", "{}") or "{}")
        d["cache_stats"] = json.loads(d.pop("cache_stats_json", "{}") or "{}")
        return d


def _main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--db", default=str(DEFAULT_DB))
    parser.add_argument("--locks-dir", default=str(DEFAULT_LOCKS_DIR))
    sub = parser.add_subparsers(dest="command", required=True)

    sub.add_parser("status", help="Show factory state counts and active IDE locks")
    sub.add_parser("locks", help="List active/stale lesson soft locks")

    p_reg = sub.add_parser("register", help="Register or update a lesson in factory_state.sqlite")
    p_reg.add_argument("lesson_id")
    p_reg.add_argument("--title", default="")
    p_reg.add_argument("--level", default="N5")
    p_reg.add_argument("--profile", default="grammar")
    p_reg.add_argument("--style", default="default")
    p_reg.add_argument("--aspect", choices=["16:9", "9:16"], default="16:9")
    p_reg.add_argument("--status", choices=VALID_STATES, default="INGESTED")
    p_reg.add_argument("--source", default="")
    p_reg.add_argument("--dir", dest="lesson_dir", default="")
    p_reg.add_argument("--agent", default="cli")

    p_tr = sub.add_parser("transition", help="Advance a lesson to a new pipeline status")
    p_tr.add_argument("lesson_id")
    p_tr.add_argument("status", choices=VALID_STATES)
    p_tr.add_argument("--agent", default="cli")
    p_tr.add_argument("--video-path")
    p_tr.add_argument("--short-path")
    p_tr.add_argument("--error")

    p_sch = sub.add_parser("schedule", help="Schedule RENDERED lessons respecting YouTube daily quota")
    p_sch.add_argument("--apply", action="store_true", help="Commit schedule & quota reservations (default is dry-run)")

    args = parser.parse_args(argv)
    db = FactoryStateDB(args.db, args.locks_dir)

    if args.command == "status":
        print(json.dumps(db.status_summary(), ensure_ascii=False, indent=2))
        return 0
    if args.command == "locks":
        print(json.dumps(list_locks(args.locks_dir), ensure_ascii=False, indent=2))
        return 0
    if args.command == "register":
        res = db.upsert_lesson(
            args.lesson_id,
            title=args.title,
            level=args.level,
            profile=args.profile,
            style_recipe=args.style,
            aspect=args.aspect,
            status=args.status,
            source_path=args.source,
            lesson_dir=args.lesson_dir,
            agent=args.agent,
        )
        print(json.dumps(res, ensure_ascii=False, indent=2))
        return 0
    if args.command == "transition":
        res = db.transition(
            args.lesson_id,
            args.status,
            agent=args.agent,
            video_path=args.video_path,
            short_path=args.short_path,
            error_message=args.error,
        )
        print(json.dumps(res, ensure_ascii=False, indent=2))
        return 0
    if args.command == "schedule":
        res = db.schedule_publish_batch(dry_run=not args.apply)
        print(json.dumps(res, ensure_ascii=False, indent=2))
        return 0
    return 1


if __name__ == "__main__":
    raise SystemExit(_main())
