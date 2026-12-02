"""Unit tests for VRAMManager (single-GPU teardown + 120s TTL) and JobScheduler (fast-path CPU, crash recovery, queue limit, leak-free events)."""

from __future__ import annotations

import json
import threading
import time
from pathlib import Path

import pytest

from imeji.v2.core.scheduler import JobScheduler, QueueFullError, ScheduledJob
from imeji.v2.core.vram_manager import VRAMManager
from imeji.v2.plugins.audio_dsp_provider import DSPSynthProvider
from imeji.v2.plugins.mock_providers import MockAudioProvider, MockImageProvider
from imeji.v2.storage.db import DatabaseV2, new_v2_id


def test_vram_manager_modality_teardown_and_ttl():
    clock = [100.0]
    vram = VRAMManager(idle_ttl_sec=120.0, vram_budget_mb=7400, time_fn=lambda: clock[0])

    img_prov = MockImageProvider(uses_gpu=True, vram_estimate_mb=2800)
    aud_prov = MockAudioProvider(uses_gpu=True, vram_estimate_mb=3200)
    dsp_prov = DSPSynthProvider()  # uses_gpu=False

    with vram.acquire(img_prov):
        assert img_prov.is_loaded is True
        assert vram.active_provider_name == "mock_image"

    # 0-VRAM DSP provider MUST NOT unload active GPU image provider
    with vram.acquire(dsp_prov):
        assert img_prov.is_loaded is True
        assert vram.active_provider_name == "mock_image"

    # Switching to GPU audio provider MUST unload image provider completely first
    with vram.acquire(aud_prov):
        assert img_prov.is_loaded is False
        assert img_prov.unload_count == 1
        assert aud_prov.is_loaded is True
        assert vram.active_provider_name == "mock_audio"

    # Before 120s TTL -> stays loaded
    clock[0] += 119.0
    assert vram.check_idle_once() is None
    assert aud_prov.is_loaded is True

    # At >= 120s TTL -> unloaded cleanly
    clock[0] += 2.0
    assert vram.check_idle_once() == "mock_audio"
    assert aud_prov.is_loaded is False
    assert vram.active_provider_name is None


def test_vram_manager_rejects_over_budget():
    vram = VRAMManager(vram_budget_mb=7400)
    huge = MockImageProvider(uses_gpu=True, vram_estimate_mb=9000, name="too_big")
    with pytest.raises(MemoryError):
        with vram.acquire(huge):
            pass


def test_scheduler_cpu_fastpath_bypasses_blocked_gpu_and_cleans_events(tmp_path: Path):
    db = DatabaseV2(tmp_path / "imeji_v2.db")
    db.initialize()
    gpu_gate = threading.Event()
    gpu_started = threading.Event()

    def gen_fn(job: ScheduledJob):
        if job.uses_gpu:
            gpu_started.set()
            gpu_gate.wait(timeout=5.0)
        return {"ok": True}

    def post_fn(job: ScheduledJob, _raw):
        aid = f"ast_{job.job_id}"
        conn = db.connect()
        try:
            conn.execute(
                """
                INSERT INTO assets (
                    asset_id, media_kind, asset_kind, exact_hash, provider, model,
                    prompt, seed_used, file_relpath, mime_type, format
                ) VALUES (?, 'audio', 'sfx', ?, ?, 'test', 'p', 1, 'audio/x.wav', 'audio/wav', 'wav')
                """,
                (aid, f"h_{aid}", job.provider),
            )
            conn.commit()
        finally:
            conn.close()
        return aid

    sched = JobScheduler(db=db, generate_fn=gen_fn, postprocess_fn=post_fn, max_queue_size=3, cpu_workers=2)
    sched.start()
    try:
        # Block GPU worker
        gpu_jid = new_v2_id("job")
        sched.submit(job_id=gpu_jid, media_kind="audio", provider="musicgen_small", payload={}, uses_gpu=True)
        assert gpu_started.wait(timeout=2.0)

        # Submit CPU-only DSP job while GPU is blocked -> must finish immediately (<1s)
        cpu_jid = new_v2_id("job")
        t0 = time.monotonic()
        sched.submit(job_id=cpu_jid, media_kind="audio", provider="dsp_synth", payload={}, uses_gpu=False)
        assert sched.wait_for_job(cpu_jid, timeout=1.5) is True
        assert (time.monotonic() - t0) < 1.0
        assert sched.get_job(cpu_jid)["status"] == "completed"

        # Fill GPU queue to max_queue_size=3 and verify 4th raises QueueFullError
        for i in range(3):
            sched.submit(job_id=f"job_q_{i}", media_kind="image", provider="mock_image", payload={}, uses_gpu=True)
        with pytest.raises(QueueFullError):
            sched.submit(job_id="job_overflow", media_kind="image", provider="mock_image", payload={}, uses_gpu=True)

        # Release GPU and wait for jobs
        gpu_gate.set()
        assert sched.wait_for_job(gpu_jid, timeout=3.0) is True
        for i in range(3):
            assert sched.wait_for_job(f"job_q_{i}", timeout=3.0) is True

        # wait_for_job popped completed events -> zero event leak
        assert sched.tracked_events_count == 0
    finally:
        gpu_gate.set()
        sched.stop()


def test_scheduler_crash_recovery_and_transient_retry(tmp_path: Path):
    db = DatabaseV2(tmp_path / "imeji_v2.db")
    db.initialize()

    # Seed a crashed 'running' zombie job and a pending 'queued' job before scheduler starts
    conn = db.connect()
    try:
        conn.execute(
            "INSERT INTO jobs (job_id, media_kind, provider, status, request_json) VALUES (?, 'image', 'mock_image', 'running', ?)",
            ("job_zombie", json.dumps({"_uses_gpu": True})),
        )
        conn.execute(
            "INSERT INTO jobs (job_id, media_kind, provider, status, request_json) VALUES (?, 'image', 'mock_image', 'queued', ?)",
            ("job_pending", json.dumps({"_uses_gpu": True})),
        )
        conn.commit()
    finally:
        conn.close()

    attempts = {"job_pending": 0}

    def gen_fn(job: ScheduledJob):
        attempts[job.job_id] = attempts.get(job.job_id, 0) + 1
        if attempts[job.job_id] == 1:
            raise TimeoutError("Transient Vulkan timeout")
        return {"recovered": True}

    def post_fn(job: ScheduledJob, _raw):
        aid = f"ast_{job.job_id}"
        conn = db.connect()
        try:
            conn.execute(
                """
                INSERT INTO assets (
                    asset_id, media_kind, asset_kind, exact_hash, provider, model,
                    prompt, seed_used, file_relpath, mime_type, format
                ) VALUES (?, 'audio', 'sfx', ?, ?, 'test', 'p', 1, 'audio/x.wav', 'audio/wav', 'wav')
                """,
                (aid, f"h_{aid}", job.provider),
            )
            conn.commit()
        finally:
            conn.close()
        return aid

    sched = JobScheduler(db=db, generate_fn=gen_fn, postprocess_fn=post_fn, transient_retries=1)
    rec = sched.start()
    try:
        assert rec == {"zombies_failed": 1, "requeued": 1}
        zombie = sched.get_job("job_zombie")
        assert zombie["status"] == "failed"
        assert "restart" in zombie["error_message"].lower()

        assert sched.wait_for_job("job_pending", timeout=3.0) is True
        pending = sched.get_job("job_pending")
        assert pending["status"] == "completed"
        assert pending["retry_count"] == 1
        assert pending["asset_id"] == "ast_job_pending"
    finally:
        sched.stop()
