"""Pha 1A: Kiểm thử bộ điều phối khóa GPU/VRAM tập trung (`hub/izumi/gpu.py` + `/api/gpu/*`)."""
from __future__ import annotations

import http.server
import json
import os
import tempfile
import threading
import time
import unittest
import urllib.error
import urllib.request
from pathlib import Path
from unittest import mock

from izumi import gpu, server
from izumi.registry import Registry
from izumi.supervisor import Supervisor


class GpuLeaseUnit(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.hub_root = Path(self.tmp.name) / "hub"
        self.hub_root.mkdir()
        self.reg = Registry({"state_dir": str(Path(self.tmp.name) / "state")}, hub_root=self.hub_root)

    def tearDown(self):
        self.tmp.cleanup()

    def test_acquire_status_release_happy_path(self):
        st0 = gpu.status(self.reg, include_ollama=False)
        self.assertFalse(st0["busy"])
        res = gpu.acquire(self.reg, "imeji_v2", pid=os.getpid(), wait_s=1.0, unload_others=False)
        self.assertTrue(res["ok"])
        self.assertEqual(res["lease"]["owner"], "imeji_v2")
        self.assertTrue(gpu.status(self.reg, include_ollama=False)["busy"])

        bad_rel = gpu.release(self.reg, owner="qwen")
        self.assertFalse(bad_rel["ok"])

        ok_rel = gpu.release(self.reg, owner="imeji_v2")
        self.assertTrue(ok_rel["ok"])
        self.assertTrue(ok_rel["released"])
        self.assertFalse(gpu.status(self.reg, include_ollama=False)["busy"])

    def test_concurrent_acquire_only_one_winner(self):
        # Chống TOCTOU race condition: 2 chủ khác nhau cùng xin ngay lập tức (wait_s=0) chỉ 1 bên thắng.
        barrier = threading.Barrier(2)
        results: list[dict] = []

        def worker(owner: str):
            barrier.wait()
            results.append(gpu.acquire(self.reg, owner, pid=os.getpid(), wait_s=0.0, unload_others=False))

        t1 = threading.Thread(target=worker, args=("qwen",))
        t2 = threading.Thread(target=worker, args=("imeji_v2",))
        t1.start()
        t2.start()
        t1.join()
        t2.join()

        winners = [r for r in results if r.get("ok")]
        losers = [r for r in results if not r.get("ok")]
        self.assertEqual(len(winners), 1, f"Kỳ vọng đúng 1 winner, thực tế: {results}")
        self.assertEqual(len(losers), 1)
        self.assertEqual(losers[0]["error"], "gpu_busy_timeout")

    def test_wait_and_acquire_when_previous_owner_releases(self):
        gpu.acquire(self.reg, "qwen", pid=os.getpid(), wait_s=1.0, unload_others=False)

        def release_later():
            time.sleep(0.15)
            gpu.release(self.reg, owner="qwen")

        t = threading.Thread(target=release_later)
        t.start()
        res = gpu.acquire(self.reg, "render", pid=os.getpid(), wait_s=2.0, poll_s=0.05, unload_others=False)
        t.join()
        self.assertTrue(res["ok"])
        self.assertEqual(res["lease"]["owner"], "render")
        self.assertGreaterEqual(res["waited_s"], 0.1)

    def test_timeout_when_gpu_stays_busy(self):
        gpu.acquire(self.reg, "qwen", pid=os.getpid(), wait_s=1.0, unload_others=False)
        res = gpu.acquire(self.reg, "blender", pid=os.getpid(), wait_s=0.18, poll_s=0.05, unload_others=False)
        self.assertFalse(res["ok"])
        self.assertEqual(res["error"], "gpu_busy_timeout")
        self.assertEqual(res["holder"]["owner"], "qwen")

    def test_stale_pid_auto_recovery(self):
        gpu._write_lease(
            gpu.lease_path(self.reg),
            {"owner": "blender", "pid": 99999999, "acquired_at": time.time() - 10, "expires_at": time.time() + 600},
        )
        with mock.patch.object(gpu, "_pid_alive", return_value=False):
            res = gpu.acquire(self.reg, "imeji_v2", pid=os.getpid(), wait_s=0.5, unload_others=False)
        self.assertTrue(res["ok"])
        self.assertIn("stale_pid", res["recovered"] or "")
        self.assertEqual(res["lease"]["owner"], "imeji_v2")

    def test_force_preemption_triggers_unload(self):
        gpu.acquire(self.reg, "qwen", pid=os.getpid(), wait_s=1.0, unload_others=False)
        with mock.patch.object(gpu, "_release_vram_for", return_value={"ollama": {"ok": True}}) as m_unload:
            res = gpu.acquire(self.reg, "render", pid=os.getpid(), wait_s=0.1, force=True, unload_others=True)
        self.assertTrue(res["ok"])
        m_unload.assert_called_once_with(self.reg, "render")


class GpuHttpIntegration(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        hub_root = Path(self.tmp.name) / "hub"
        hub_root.mkdir()
        self.reg = Registry({"state_dir": str(Path(self.tmp.name) / "state")}, hub_root=hub_root)
        sup = Supervisor(self.reg)
        self.httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), server.make_handler(self.reg, sup, None, set()))
        self.port = self.httpd.server_address[1]
        allowed = {f"127.0.0.1:{self.port}", f"localhost:{self.port}", "127.0.0.1", "localhost"}
        self.httpd.RequestHandlerClass = server.make_handler(self.reg, sup, None, allowed)
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)
        self.thread.start()

    def tearDown(self):
        self.httpd.shutdown()
        self.httpd.server_close()
        self.thread.join(timeout=2.0)
        self.tmp.cleanup()

    def _req(self, method: str, path: str, body: dict | None = None) -> tuple[int, dict]:
        data = json.dumps(body).encode("utf-8") if body is not None else None
        req = urllib.request.Request(
            f"http://127.0.0.1:{self.port}{path}",
            data=data,
            headers={"Content-Type": "application/json", "X-Izumi": "1"},
            method=method,
        )
        try:
            with urllib.request.urlopen(req, timeout=5.0) as resp:
                return resp.status, json.loads(resp.read().decode("utf-8"))
        except urllib.error.HTTPError as exc:
            return exc.code, json.loads(exc.read().decode("utf-8"))

    def test_http_gpu_acquire_conflict_409_and_release(self):
        code, st = self._req("GET", "/api/gpu/status")
        self.assertEqual(code, 200)
        self.assertFalse(st["busy"])

        code, r1 = self._req("POST", "/api/gpu/acquire", {"owner": "qwen", "pid": os.getpid(), "wait_s": 0, "unload_others": False})
        self.assertEqual(code, 200)
        self.assertTrue(r1["ok"])

        code, r2 = self._req("POST", "/api/gpu/acquire", {"owner": "render", "pid": os.getpid(), "wait_s": 0.05, "unload_others": False})
        self.assertEqual(code, 409)
        self.assertFalse(r2["ok"])
        self.assertEqual(r2["error"], "gpu_busy_timeout")

        code, rel = self._req("POST", "/api/gpu/release", {"owner": "qwen"})
        self.assertEqual(code, 200)
        self.assertTrue(rel["released"])


if __name__ == "__main__":
    unittest.main()
