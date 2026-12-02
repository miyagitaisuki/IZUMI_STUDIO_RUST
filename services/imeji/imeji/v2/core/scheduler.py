"""Bounded persistent SQLite JobScheduler with GPU/CPU split, crash recovery, and leak-free events."""

from __future__ import annotations

import concurrent.futures
import json
import queue
import threading
import time
from dataclasses import dataclass
from typing import Any, Callable

from ..storage.db import DatabaseV2


class QueueFullError(RuntimeError):
    """Raised when pending GPU jobs hit max_queue_size."""


@dataclass
class ScheduledJob:
    job_id: str
    media_kind: str
    provider: str
    uses_gpu: bool
    payload: dict[str, Any]
    done_event: threading.Event
    submitted_at: float


class JobScheduler:
    """
    SQLite-backed scheduler with:
    - Bounded GPU queue (max_queue_size=50 -> HTTP 429)
    - Fast-path routing: uses_gpu=False providers go straight to CPU pool
    - Decoupled GPU inference -> CPU post-processing (GPU lock released immediately)
    - Startup recovery for interrupted 'running' and pending 'queued' jobs
    - Leak-free self._events tracking
    """

    def __init__(
        self,
        db: DatabaseV2,
        generate_fn: Callable[[ScheduledJob], dict[str, Any]],
        postprocess_fn: Callable[[ScheduledJob, dict[str, Any]], str],
        *,
        max_queue_size: int = 50,
        cpu_workers: int = 2,
        transient_retries: int = 1,
        event_ttl_sec: float = 300.0,
    ) -> None:
        self._db = db
        self._generate_fn = generate_fn
        self._postprocess_fn = postprocess_fn
        self._max_queue_size = max_queue_size
        self._transient_retries = transient_retries
        self._event_ttl_sec = event_ttl_sec

        self._q: queue.Queue[ScheduledJob] = queue.Queue(maxsize=max_queue_size)
        self._submit_lock = threading.Lock()
        self._events_lock = threading.Lock()
        self._events: dict[str, tuple[threading.Event, float]] = {}
        self._cpu_pool = concurrent.futures.ThreadPoolExecutor(
            max_workers=cpu_workers,
            thread_name_prefix="imeji-cpu",
        )
        self._stop = threading.Event()
        self._gpu_thread: threading.Thread | None = None

    @property
    def queue_depth(self) -> int:
        return self._q.qsize()

    @property
    def max_queue_size(self) -> int:
        return self._max_queue_size

    @property
    def tracked_events_count(self) -> int:
        with self._events_lock:
            return len(self._events)

    def start(self) -> dict[str, int]:
        self._stop.clear()
        recovered = self._recover_unfinished_jobs()
        if self._gpu_thread is None or not self._gpu_thread.is_alive():
            self._gpu_thread = threading.Thread(target=self._gpu_loop, daemon=True, name="imeji-gpu-worker")
            self._gpu_thread.start()
        return recovered

    def stop(self) -> None:
        self._stop.set()
        if self._gpu_thread is not None and self._gpu_thread.is_alive():
            self._gpu_thread.join(timeout=3.0)
        self._cpu_pool.shutdown(wait=True, cancel_futures=False)

    def _recover_unfinished_jobs(self) -> dict[str, int]:
        conn = self._db.connect()
        try:
            cur = conn.execute(
                """
                UPDATE jobs
                SET status = 'failed',
                    error_message = 'Interrupted by server restart',
                    updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                WHERE status = 'running'
                """
            )
            zombies_failed = int(cur.rowcount or 0)
            queued_rows = conn.execute(
                "SELECT job_id, media_kind, provider, request_json FROM jobs WHERE status = 'queued' ORDER BY created_at ASC"
            ).fetchall()
            conn.commit()
        finally:
            conn.close()

        requeued = 0
        for r in queued_rows:
            try:
                payload = json.loads(r["request_json"])
            except Exception:
                self._update_job(str(r["job_id"]), status="failed", error_message="Corrupt request_json on recovery")
                continue
            uses_gpu = bool(payload.get("_uses_gpu", True))
            ev = self._register_event(str(r["job_id"]))
            job = ScheduledJob(
                job_id=str(r["job_id"]),
                media_kind=str(r["media_kind"]),
                provider=str(r["provider"]),
                uses_gpu=uses_gpu,
                payload=payload,
                done_event=ev,
                submitted_at=time.monotonic(),
            )
            if uses_gpu:
                try:
                    self._q.put_nowait(job)
                    requeued += 1
                except queue.Full:
                    self._update_job(job.job_id, status="failed", error_message="Queue full during recovery")
                    self._mark_event_done(job.job_id, ev)
            else:
                self._cpu_pool.submit(self._run_cpu_direct, job)
                requeued += 1
        return {"zombies_failed": zombies_failed, "requeued": requeued}

    def _register_event(self, job_id: str) -> threading.Event:
        ev = threading.Event()
        now = time.monotonic()
        with self._events_lock:
            stale = [
                jid
                for jid, (e, ts) in self._events.items()
                if e.is_set() and (now - ts) >= self._event_ttl_sec
            ]
            for jid in stale:
                self._events.pop(jid, None)
            self._events[job_id] = (ev, now)
        return ev

    def _mark_event_done(self, job_id: str, ev: threading.Event) -> None:
        ev.set()
        with self._events_lock:
            if job_id in self._events:
                self._events[job_id] = (ev, time.monotonic())

    def sweep_finished_events(self, *, max_age_sec: float | None = None) -> int:
        cutoff = self._event_ttl_sec if max_age_sec is None else max_age_sec
        now = time.monotonic()
        removed = 0
        with self._events_lock:
            stale = [jid for jid, (e, ts) in self._events.items() if e.is_set() and (now - ts) >= cutoff]
            for jid in stale:
                self._events.pop(jid, None)
                removed += 1
        return removed

    def wait_for_job(self, job_id: str, timeout: float) -> bool:
        with self._events_lock:
            entry = self._events.get(job_id)
        if entry is None:
            return True
        done = entry[0].wait(timeout=timeout)
        if done:
            with self._events_lock:
                self._events.pop(job_id, None)
        return done

    def submit(
        self,
        *,
        job_id: str,
        media_kind: str,
        provider: str,
        payload: dict[str, Any],
        uses_gpu: bool = True,
        batch_id: str | None = None,
    ) -> threading.Event:
        with self._submit_lock:
            if uses_gpu and self._q.qsize() >= self._max_queue_size:
                raise QueueFullError(f"Job queue reached max capacity ({self._max_queue_size}).")

            ev = self._register_event(job_id)
            stored_payload = {**payload, "_uses_gpu": uses_gpu}
            job = ScheduledJob(
                job_id=job_id,
                media_kind=media_kind,
                provider=provider,
                uses_gpu=uses_gpu,
                payload=stored_payload,
                done_event=ev,
                submitted_at=time.monotonic(),
            )

            conn = self._db.connect()
            try:
                conn.execute(
                    """
                    INSERT INTO jobs (job_id, batch_id, media_kind, provider, status, request_json)
                    VALUES (?, ?, ?, ?, 'queued', ?)
                    """,
                    (job_id, batch_id, media_kind, provider, json.dumps(stored_payload, ensure_ascii=False)),
                )
                conn.commit()
            finally:
                conn.close()

            if not uses_gpu:
                # 0-VRAM providers (e.g., dsp_synth) execute directly on CPU pool
                self._cpu_pool.submit(self._run_cpu_direct, job)
                return ev

            try:
                self._q.put_nowait(job)
            except queue.Full as exc:
                with self._events_lock:
                    self._events.pop(job_id, None)
                self._update_job(job_id, status="cancelled", error_message="Queue full")
                raise QueueFullError(f"Job queue reached max capacity ({self._max_queue_size}).") from exc
            return ev

    def record_cached_job(
        self,
        *,
        job_id: str,
        media_kind: str,
        provider: str,
        asset_id: str,
        payload: dict[str, Any],
        batch_id: str | None = None,
    ) -> None:
        """Record a completed cache-hit job row so batch polling reaches completed == total."""
        conn = self._db.connect()
        try:
            conn.execute(
                """
                INSERT INTO jobs (job_id, batch_id, media_kind, provider, status, request_json, asset_id, latency_ms)
                VALUES (?, ?, ?, ?, 'completed', ?, ?, 0)
                """,
                (job_id, batch_id, media_kind, provider, json.dumps(payload, ensure_ascii=False), asset_id),
            )
            conn.commit()
        finally:
            conn.close()

    def _gpu_loop(self) -> None:
        while not self._stop.is_set():
            try:
                job = self._q.get(timeout=0.1)
            except queue.Empty:
                continue
            try:
                raw_artifact = self._run_generate_with_retry(job)
                if raw_artifact is not None:
                    if self._stop.is_set():
                        self._update_job(job.job_id, status="failed", error_message="Interrupted by shutdown")
                        self._mark_event_done(job.job_id, job.done_event)
                    else:
                        try:
                            # Release GPU worker immediately; offload post-processing & DB commit to CPU pool
                            self._cpu_pool.submit(self._finish_postprocess, job, raw_artifact)
                        except RuntimeError:
                            self._update_job(job.job_id, status="failed", error_message="Interrupted by shutdown")
                            self._mark_event_done(job.job_id, job.done_event)
            finally:
                self._q.task_done()

    def _run_cpu_direct(self, job: ScheduledJob) -> None:
        raw_artifact = self._run_generate_with_retry(job)
        if raw_artifact is not None:
            self._finish_postprocess(job, raw_artifact)

    def _run_generate_with_retry(self, job: ScheduledJob) -> dict[str, Any] | None:
        max_attempts = 1 + self._transient_retries
        attempts = 0
        last_err = ""
        while attempts < max_attempts:
            attempts += 1
            self._update_job(job.job_id, status="running", retry_count=attempts - 1)
            try:
                return self._generate_fn(job)
            except FileNotFoundError as exc:
                last_err = f"PROVIDER_NOT_READY: {exc}"
                break  # Missing binary/weights is permanent; do not retry
            except MemoryError as exc:
                last_err = f"VRAM_BUDGET_EXCEEDED: {exc}"
                break  # Exceeding 8GB VRAM budget is permanent; do not retry
            except (TimeoutError, ConnectionError, OSError) as exc:
                last_err = f"Transient error (attempt {attempts}/{max_attempts}): {exc}"
            except Exception as exc:
                last_err = str(exc)
                break
        latency_ms = int(round((time.monotonic() - job.submitted_at) * 1000.0))
        self._update_job(job.job_id, status="failed", latency_ms=latency_ms, error_message=last_err)
        self._mark_event_done(job.job_id, job.done_event)
        return None

    def _finish_postprocess(self, job: ScheduledJob, raw_artifact: dict[str, Any]) -> None:
        try:
            asset_id = self._postprocess_fn(job, raw_artifact)
            latency_ms = int(round((time.monotonic() - job.submitted_at) * 1000.0))
            self._update_job(job.job_id, status="completed", asset_id=asset_id, latency_ms=latency_ms)
        except Exception as exc:
            latency_ms = int(round((time.monotonic() - job.submitted_at) * 1000.0))
            self._update_job(job.job_id, status="failed", latency_ms=latency_ms, error_message=str(exc))
        finally:
            raw_artifact.clear()
            self._mark_event_done(job.job_id, job.done_event)

    def _update_job(self, job_id: str, **fields: Any) -> None:
        allowed = {"status", "asset_id", "retry_count", "latency_ms", "error_message"}
        updates = {k: v for k, v in fields.items() if k in allowed}
        if not updates:
            return
        set_sql = ", ".join(f"{col} = ?" for col in updates)
        params = [*updates.values(), job_id]
        conn = self._db.connect()
        try:
            conn.execute(
                f"UPDATE jobs SET {set_sql}, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE job_id = ?",
                params,
            )
            conn.commit()
        finally:
            conn.close()

    def get_job(self, job_id: str) -> dict[str, Any] | None:
        conn = self._db.connect()
        try:
            row = conn.execute("SELECT * FROM jobs WHERE job_id = ?", (job_id,)).fetchone()
            return dict(row) if row is not None else None
        finally:
            conn.close()

    def get_batch_status(self, batch_id: str) -> dict[str, Any] | None:
        conn = self._db.connect()
        try:
            batch = conn.execute("SELECT * FROM batch_jobs WHERE batch_id = ?", (batch_id,)).fetchone()
            if batch is None:
                return None
            rows = conn.execute(
                "SELECT job_id, status, asset_id, error_message FROM jobs WHERE batch_id = ? ORDER BY created_at ASC",
                (batch_id,),
            ).fetchall()
            counts = {"queued": 0, "running": 0, "completed": 0, "failed": 0, "cancelled": 0}
            for r in rows:
                st = str(r["status"])
                if st in counts:
                    counts[st] += 1
            return {
                "batch_id": batch_id,
                "media_kind": str(batch["media_kind"]),
                "total": int(batch["total_items"]),
                **counts,
                "jobs": [dict(r) for r in rows],
            }
        finally:
            conn.close()
