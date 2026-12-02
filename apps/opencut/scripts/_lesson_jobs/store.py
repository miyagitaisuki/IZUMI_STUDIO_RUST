from __future__ import annotations

import json
import logging
import re
import shutil
import sqlite3
import threading
import time
from contextlib import closing
from pathlib import Path

import opencut_db

from _lesson_jobs import paths
from _lesson_jobs.errors import JobError
from _lesson_jobs.config import (
    _resolve_db_path,
)

_LOG = logging.getLogger("lesson_jobs")


NAME_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$")
STAGES = ("tts", "scenes", "render", "mix", "qc", "publish")


SCHEMA = """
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
CREATE INDEX IF NOT EXISTS jobs_status_updated ON jobs(status, updated);
CREATE INDEX IF NOT EXISTS jobs_created ON jobs(created);
CREATE INDEX IF NOT EXISTS jobs_updated ON jobs(updated);
"""

# Fields left out of job lists in "lite" mode (`GET /jobs?...`, `GET /jobs/summary`): the lesson script and the
# visuals JSON are the bulk of a job row and no list view reads them. `GET /jobs/<id>` keeps them.
LITE_DROP = ("script", "visuals")
# Job statuses that wait for a person: shown first by `GET /jobs/summary`.
NEEDS_HUMAN = ("awaiting_approval", "quarantine", "failed")




class Store:
    """Jobs in SQLite (WAL) at lessons/_jobs/jobs.db: one row per job, one per stage. get() and all()
    return the dict shape the HTTP API serves. Each job's log stays a plain file (job.log)."""

    def __init__(self, root: Path):
        self.root = root
        self.lock = threading.RLock()
        root.mkdir(parents=True, exist_ok=True)
        self.db_path = _resolve_db_path(root)
        opencut_db.apply_migrations(self.db_path)
        legacy_jobs = root / "jobs.db"
        legacy_plans = root / "weekly_plans.json"
        if legacy_jobs.is_file() or legacy_plans.is_file():
            opencut_db.migrate_legacy_files(
                self.db_path,
                legacy_jobs_db=legacy_jobs if legacy_jobs.is_file() else None,
                legacy_factory_db=None,
                legacy_weekly_plans=legacy_plans if legacy_plans.is_file() else None,
            )
        self.db = sqlite3.connect(self.db_path, check_same_thread=False, timeout=10)
        self.db.execute("PRAGMA journal_mode=WAL")
        self.db.execute("PRAGMA busy_timeout=5000")
        self.db.execute("PRAGMA foreign_keys=ON")
        # Tables come from migrations (opencut.db); SCHEMA is idempotent and adds the list/summary indexes.
        self.db.executescript(SCHEMA)
        self._ro_uri = Path(self.db_path).resolve().as_uri() + "?mode=ro"
        for path in root.glob("*/job.json"):  # jobs written before the SQLite store
            try:
                job = json.loads(path.read_text(encoding="utf-8"))
            except (OSError, json.JSONDecodeError):
                continue
            if self.get(job["id"]) is None:
                self.save(job)
        for job in self.all():
            if job["status"] in ("running", "publishing"):
                job["status"] = "failed"
                job["error"] = "the server stopped while this job was running"
                if job["stages"].get("publish", {}).get("status") == "running":
                    # The upload may have finished on YouTube before the stop: check the channel before any retry,
                    # or the video is uploaded twice. Its quota units stay booked (they may really be used).
                    job["error"] = ("the server stopped during the YouTube upload: check the channel for the video "
                                    "before retrying, it may already be uploaded")
                self.save(job)

    def save(self, job: dict) -> None:
        with self.lock, self.db:
            job["updated"] = time.time()
            self.db.execute(
                "INSERT INTO jobs (id, status, spec, outputs, error, created, updated) VALUES (?,?,?,?,?,?,?) "
                "ON CONFLICT(id) DO UPDATE SET status=excluded.status, spec=excluded.spec, "
                "outputs=excluded.outputs, error=excluded.error, updated=excluded.updated",
                (job["id"], job["status"], json.dumps(job["spec"], ensure_ascii=False),
                 json.dumps(job["outputs"], ensure_ascii=False), job.get("error"), job["created"], job["updated"]),
            )
            for stage, info in job["stages"].items():
                self.db.execute(
                    "INSERT INTO stages (job_id, stage, status, input_hash, info) VALUES (?,?,?,?,?) "
                    "ON CONFLICT(job_id, stage) DO UPDATE SET status=excluded.status, "
                    "input_hash=excluded.input_hash, info=excluded.info",
                    (job["id"], stage, info.get("status", "pending"), info.get("input_hash"),
                     json.dumps(info, ensure_ascii=False)),
                )

    # Reads open their own read-only connection and do not take `self.lock`: in WAL mode SQLite lets readers
    # run beside the writer, so a long list (a dashboard polling 20 000 jobs) no longer stalls the worker's
    # saves. Writers still go through `self.db` under `self.lock`. A read sees every committed save.
    def _reader(self) -> sqlite3.Connection:
        conn = sqlite3.connect(self._ro_uri, uri=True, timeout=10)
        conn.execute("PRAGMA query_only=1")
        return conn

    @staticmethod
    def _job(row, found: dict, lite: bool) -> dict:
        spec = json.loads(row[2])
        if lite:
            for key in LITE_DROP:
                spec.pop(key, None)
        return {"id": row[0], "status": row[1], "spec": spec, "outputs": json.loads(row[3]),
                "error": row[4], "created": row[5], "updated": row[6],
                "stages": {s: found[s] for s in STAGES if s in found}}

    def _select(self, where: str = "", params: tuple = (), order: str = "created", limit: int | None = None,
                lite: bool = False) -> list[dict]:
        """Jobs matching `where`, newest `order` first, with their stages read in one query (not one per job)."""
        assert order in ("created", "updated")
        sql = f"SELECT id, status, spec, outputs, error, created, updated FROM jobs {where} ORDER BY {order} DESC"
        if limit:
            sql += " LIMIT ?"
            params = (*params, int(limit))
        with closing(self._reader()) as conn:
            rows = conn.execute(sql, params).fetchall()
            stages: dict[str, dict] = {}
            if not where and not limit:
                found = conn.execute("SELECT job_id, stage, info FROM stages")
            else:
                ids = [r[0] for r in rows]
                found = (item for i in range(0, len(ids), 500) for item in conn.execute(
                    f"SELECT job_id, stage, info FROM stages WHERE job_id IN ({','.join('?' * len(ids[i:i + 500]))})",
                    ids[i:i + 500]))
            for job_id, stage, info in found:
                stages.setdefault(job_id, {})[stage] = json.loads(info)
        return [self._job(r, stages.get(r[0], {}), lite) for r in rows]

    def get(self, job_id: str) -> dict | None:
        found = self._select("WHERE id=?", (job_id,))
        return found[0] if found else None

    def all(self) -> list[dict]:
        return self._select()

    def list(self, statuses: list[str] | tuple[str, ...] | None = None, limit: int | None = None,
             before: float | None = None, since: float | None = None, lite: bool = True,
             order: str = "created") -> list[dict]:
        """Filtered, paged job list: `statuses` any of; `before` created earlier than (the next page is
        `before=<created of the last job>`); `since` updated at or after (changes since the last poll).
        With `since` (and no `before`) the newest change comes first: ordering by `updated` lets SQLite seek
        the `jobs_updated` index instead of scanning every row in `created` order."""
        if since is not None and before is None:
            order = "updated"
        clauses, params = [], []
        if statuses:
            clauses.append(f"status IN ({','.join('?' * len(statuses))})")
            params += list(statuses)
        if before is not None:
            clauses.append("created < ?")
            params.append(float(before))
        if since is not None:
            clauses.append("updated >= ?")
            params.append(float(since))
        where = ("WHERE " + " AND ".join(clauses)) if clauses else ""
        return self._select(where, tuple(params), order=order, limit=limit, lite=lite)

    def summary(self, attention: int = 20, recent: int = 8) -> dict:
        """What a status page needs, at a cost that does not grow with the number of jobs."""
        with closing(self._reader()) as conn:
            counts = dict(conn.execute("SELECT status, COUNT(*) FROM jobs GROUP BY status").fetchall())
            last = conn.execute("SELECT MAX(updated) FROM jobs").fetchone()[0]
        return {
            "total": sum(counts.values()),
            "counts": counts,
            "attention": self.list(NEEDS_HUMAN, limit=attention, order="updated"),
            "recent": self.list(limit=recent, order="updated"),
            "last_updated": last,
        }

    def log_path(self, job_id: str) -> Path:
        return self.root / job_id / "job.log"

    def delete(self, job_id: str) -> None:
        """Forget a job: its rows and its log folder. The lesson's own files under lessons/ stay."""
        with self.lock, self.db:
            self.db.execute("DELETE FROM stages WHERE job_id=?", (job_id,))
            self.db.execute("DELETE FROM jobs WHERE id=?", (job_id,))
        shutil.rmtree(self.root / job_id, ignore_errors=True)


def jobs_query(qs: dict[str, list[str]]) -> dict:
    """Reads `GET /jobs?status=a,b&limit=50&before=<created>&since=<updated>&lite=0` into Store.list() args.
    `lite` defaults to on: list rows leave out the lesson script and visuals (`GET /jobs/<id>` has them)."""
    def one(key: str) -> str | None:
        vals = qs.get(key)
        return vals[0].strip() if vals and vals[0].strip() else None

    unknown = set(qs) - {"status", "limit", "before", "since", "lite"}
    if unknown:
        raise JobError(f"unknown query parameter: {', '.join(sorted(unknown))}")
    args: dict = {"lite": one("lite") not in ("0", "false", "no")}
    status = one("status")
    if status:
        args["statuses"] = [s for s in status.split(",") if s]
    try:
        if one("limit") is not None:
            args["limit"] = int(one("limit"))
            if not 1 <= args["limit"] <= 5000:
                raise JobError("limit must be between 1 and 5000")
        for key in ("before", "since"):
            if one(key) is not None:
                args[key] = float(one(key))
    except ValueError as error:
        raise JobError(f"limit, before and since must be numbers: {error}") from error
    return args


def validate(body: dict) -> dict:
    """Checks a POST /jobs body and returns the job's spec."""
    if not isinstance(body, dict):
        raise JobError("the body must be a JSON object")
    sources = [k for k in ("questions", "chapter", "script", "script_path") if body.get(k) not in (None, "", [])]
    if len(sources) != 1:
        raise JobError("give exactly one of: questions, chapter, script, script_path")
    source = sources[0]
    spec = {"source": source}
    if source == "questions":
        ids = body["questions"]
        if not isinstance(ids, list) or not all(isinstance(i, int) for i in ids):
            raise JobError("questions must be a list of integer ids")
        spec["questions"] = ids
    elif source == "chapter":
        if not isinstance(body["chapter"], int):
            raise JobError("chapter must be an integer id")
        spec["chapter"] = body["chapter"]
        spec["limit"] = int(body.get("limit") or 0)
    elif source == "script":
        if not isinstance(body["script"], str) or "//" not in body["script"]:
            raise JobError("script must be text in the `[1] 日本語 // Tiếng Việt` format")
        spec["script"] = body["script"]
        if body.get("visuals") is not None and not isinstance(body["visuals"], (dict, list)):
            raise JobError("visuals must be the JSON of a visuals file")
        spec["visuals"] = body.get("visuals")
    else:
        path = (paths.REPO / body["script_path"]).resolve()
        if paths.LESSONS.resolve() not in path.parents and (paths.REPO / "apps").resolve() not in path.parents:
            raise JobError("script_path must be under lessons/ or apps/")
        if not path.is_file():
            raise JobError(f"no such script: {body['script_path']}")
        spec["script_path"] = str(path)

    name = body.get("name")
    if name is None:
        if source == "script":
            raise JobError("name is required with script")
        name = (Path(spec["script_path"]).name.split(".")[0] if source == "script_path"
                else f"ch{spec['chapter']}" if source == "chapter" else "q" + "-".join(map(str, spec["questions"][:3])))
    if not isinstance(name, str) or not NAME_RE.match(name) or name.startswith("_"):
        raise JobError("name: letters, digits, . _ - only (max 64)")
    spec["name"] = name
    scripted = source in ("script", "script_path")
    level = body.get("level")
    if level is not None and level not in ("N5", "N4", "N3", "N2", "N1"):
        raise JobError("level must be N5..N1")
    spec.update({
        "title": body.get("title") or name,
        "level": level,
        "format": body.get("format") or "long",
        "karaoke": bool(body.get("karaoke", scripted)),
        "mascot": body.get("mascot", paths.DEFAULT_MASCOT if scripted else None),
        "burn_subtitles": bool(body.get("burn_subtitles", not scripted)),
        "bgm": body.get("bgm"),
        "dry_run": bool(body.get("dry_run")),
        "publish": body.get("publish") or {},
    })
    if body.get("plan") is not None:
        if not isinstance(body["plan"], dict):
            raise JobError("plan must be an object")
        spec["plan"] = body["plan"]
    for kind in ("intro", "outro"):
        val = body.get(kind)
        if val is None or val == "auto" or isinstance(val, dict):
            spec[kind] = val
        elif isinstance(val, str):
            p = (paths.REPO / val).resolve()
            if paths.REPO.resolve() not in p.parents or not p.is_file():
                raise JobError(f"{kind} must be 'auto', a scene object, or an existing file under the repo")
            spec[kind] = str(p)
        else:
            raise JobError(f"{kind} must be 'auto', a scene object, or a file path")
    if not isinstance(spec["publish"], dict):
        raise JobError("publish must be an object")
    return spec


