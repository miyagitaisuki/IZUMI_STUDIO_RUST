"""Unit tests cho Pha 4B: GPU min_free_gb VRAM guard, Qwen chat lease, Supervisor watchdog và timeout kill."""
from __future__ import annotations

import importlib.util
import json
import sys
import tempfile
import threading
import unittest
import urllib.error
import urllib.request
from http.server import ThreadingHTTPServer
from pathlib import Path
from unittest import mock

from izumi import gpu, server
from izumi.registry import Registry
from izumi.supervisor import Result, Supervisor


class Phase4BTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.reg = Registry(
            {
                "state_dir": str(self.root / "state"),
                "services": {
                    "textts": {"enabled": True, "kind": "daemon", "port": 18000, "command": ["python", "-V"]},
                },
            },
            hub_root=self.root / "hub",
        )

    def tearDown(self):
        self.tmp.cleanup()

    def test_gpu_min_free_gb_checked_after_unload_and_releases_on_insufficient(self):
        events: list[str] = []

        def fake_unload(reg, owner):
            events.append("unload")
            return {"ollama": "ok"}

        def fake_vram():
            events.append("vram")
            return 4.5

        with mock.patch.object(gpu, "_release_vram_for", side_effect=fake_unload),              mock.patch.object(gpu, "_query_free_vram_gb", side_effect=fake_vram):
            res = gpu.acquire(self.reg, "imeji_v2", wait_s=0.1, min_free_gb=8.0)

        self.assertFalse(res["ok"])
        self.assertEqual(res["error"], "insufficient_vram")
        self.assertEqual(events, ["unload", "vram"])
        # Lease phải được nhả ngay lập tức sau khi từ chối VRAM
        self.assertFalse(gpu.status(self.reg, include_ollama=False)["busy"])

    def test_gpu_min_free_gb_falls_back_when_no_nvidia_smi(self):
        with mock.patch.object(gpu, "_release_vram_for", return_value={}),              mock.patch.object(gpu, "_query_free_vram_gb", return_value=None):
            res = gpu.acquire(self.reg, "blender", wait_s=0.1, min_free_gb=8.0)
        self.assertTrue(res["ok"])
        self.assertIsNone(res["free_vram_gb"])
        gpu.release(self.reg, owner="blender")

    def test_qwen_chat_respects_gpu_lease_409_and_releases_on_success(self):
        sup = Supervisor(self.reg)
        allowed: set[str] = set()
        httpd = ThreadingHTTPServer(("127.0.0.1", 0), server.make_handler(self.reg, sup, None, allowed))
        port = httpd.server_address[1]
        allowed.add(f"127.0.0.1:{port}")
        th = threading.Thread(target=httpd.serve_forever, daemon=True)
        th.start()
        try:
            # Chiếm GPU bằng owner="render"
            with mock.patch.object(gpu, "_release_vram_for", return_value={}):
                self.assertTrue(gpu.acquire(self.reg, "render", wait_s=0.1)["ok"])

            req = urllib.request.Request(
                f"http://127.0.0.1:{port}/api/qwen/chat",
                data=json.dumps({"messages": [{"role": "user", "content": "hi"}], "wait_s": 0.0}).encode("utf-8"),
                headers={"Content-Type": "application/json", "X-Izumi": "1", "Host": f"127.0.0.1:{port}"},
                method="POST",
            )
            with self.assertRaises(urllib.error.HTTPError) as ctx:
                urllib.request.urlopen(req, timeout=5)
            self.assertEqual(ctx.exception.code, 409)

            # Nhả GPU và gọi lại -> thành công và tự nhả lease sau khi chat xong
            gpu.release(self.reg, owner="render")
            with mock.patch.object(gpu, "_release_vram_for", return_value={}),                  mock.patch.object(server.qwen, "chat", return_value={"ok": True, "reply": "hello"}):
                with urllib.request.urlopen(req, timeout=5) as resp:
                    self.assertEqual(resp.status, 200)
                    body = json.loads(resp.read().decode("utf-8"))
                    self.assertEqual(body["reply"], "hello")
            self.assertFalse(gpu.status(self.reg, include_ollama=False)["busy"])
        finally:
            httpd.shutdown()
            httpd.server_close()

    def test_supervisor_watchdog_respects_stopped_and_enforces_backoff_limit(self):
        sup = Supervisor(self.reg)
        sup.run_dir.mkdir(parents=True, exist_ok=True)
        st_path = sup._state_path("textts")

        # 1) desired_state="stopped" -> tuyệt đối không tự bật lại
        st_path.write_text(json.dumps({"pid": 999999, "desired_state": "stopped"}), encoding="utf-8")
        with mock.patch("izumi.supervisor.pid_alive", return_value=False),              mock.patch.object(sup, "_start_one") as mock_start:
            self.assertEqual(sup.watchdog_tick(now=100.0), [])
            mock_start.assert_not_called()

        # 2) desired_state="running" nhưng PID chết -> restart theo backoff 2s, 5s, tối đa 3 lần
        st_path.write_text(json.dumps({"pid": 999999, "desired_state": "running"}), encoding="utf-8")
        with mock.patch("izumi.supervisor.pid_alive", return_value=False),              mock.patch.object(sup, "_start_one", return_value=Result("textts", True, "started", "ok")) as mock_start:
            # Lần 1 tại t=100
            r1 = sup.watchdog_tick(now=100.0, max_retries=2, backoffs=(2.0, 5.0))
            self.assertEqual(len(r1), 1)
            # Đang trong backoff (t=101 < 102) -> bỏ qua
            self.assertEqual(sup.watchdog_tick(now=101.0, max_retries=2, backoffs=(2.0, 5.0)), [])
            # Lần 2 tại t=106 -> chạy
            r2 = sup.watchdog_tick(now=106.0, max_retries=2, backoffs=(2.0, 5.0))
            self.assertEqual(len(r2), 1)
            self.assertEqual(mock_start.call_count, 2)
            # Lần 3 tại t=120 -> vượt max_retries=2 -> watchdog_exhausted
            r3 = sup.watchdog_tick(now=120.0, max_retries=2, backoffs=(2.0, 5.0))
            self.assertEqual(len(r3), 1)
            self.assertEqual(r3[0].action, "watchdog_exhausted")
            self.assertEqual(sup._read_raw_state("textts")["desired_state"], "watchdog_exhausted")

    def test_4_build_timeout_kills_hanging_process_tree(self):
        build_path = Path(__file__).resolve().parents[2] / "apps/opencut/pipeline/4_build.py"
        spec = importlib.util.spec_from_file_location("_test_4_build", build_path)
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        code = mod._run_step_with_timeout(
            [sys.executable, "-c", "import time; time.sleep(30)"],
            cwd=self.root,
            env={},
            timeout_s=0.3,
        )
        self.assertEqual(code, 124)


if __name__ == "__main__":
    unittest.main()
