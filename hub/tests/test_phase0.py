"""Giai đoạn 0 trong docs/SCALING.md: log xoay vòng, tail nhanh, cache dùng chung, API tóm tắt, sức chứa, hồ sơ MCP."""
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path

from izumi import capacity, pipeline
from izumi.health import _OPENER
from izumi.logpump import RotatingWriter, rotated_path
from izumi.mcp_gateway import Gateway
from izumi.registry import Registry, RegistryError
from izumi.supervisor import Supervisor, tail_file
from tests.helpers import config, free_port, http_service, make_workspace

LOGPUMP = Path(__file__).resolve().parents[1] / "izumi" / "logpump.py"


class LogRotation(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def test_writer_rotates_and_keeps_n(self):
        log = self.dir / "a.log"
        w = RotatingWriter(log, max_bytes=2048, keep=3)
        for i in range(400):
            w.write(f"dong {i:04d} {'x' * 40}\n".encode())
        w.close()
        files = sorted(p.name for p in self.dir.iterdir())
        self.assertEqual(files, ["a.log", "a.log.1", "a.log.2", "a.log.3"])
        for p in self.dir.iterdir():
            self.assertLessEqual(p.stat().st_size, 2048)
        self.assertIn("dong 0399", log.read_text())  # mới nhất ở file chính
        self.assertNotIn("dong 0000", "".join(p.read_text() for p in self.dir.iterdir()))  # cũ nhất đã bị xóa

    def test_logpump_end_to_end_and_exit_code(self):
        log = self.dir / "svc.log"
        code = "import sys\nfor i in range(3000): print(f'line {i:05d} ' + 'y'*50)\nsys.exit(7)"
        done = subprocess.run([sys.executable, str(LOGPUMP), "--log", str(log), "--max-bytes", "20000", "--keep", "2",
                               "--", sys.executable, "-c", code], timeout=60)
        self.assertEqual(done.returncode, 7)
        self.assertTrue(rotated_path(log, 2).exists())
        self.assertFalse(rotated_path(log, 3).exists())
        self.assertTrue(log.read_text().rstrip().endswith("line 02999 " + "y" * 50))

    def test_logpump_missing_program(self):
        log = self.dir / "x.log"
        done = subprocess.run([sys.executable, str(LOGPUMP), "--log", str(log), "--", "khong-co-chuong-trinh-nay"],
                              timeout=30)
        self.assertEqual(done.returncode, 127)
        self.assertIn("không chạy được", log.read_text(encoding="utf-8"))

    def test_tail_reads_from_end_and_previous_file(self):
        log = self.dir / "t.log"
        log.write_text("".join(f"L{i}\n" for i in range(200_000)))
        t0 = time.perf_counter()
        self.assertEqual(tail_file(log, 3), ["L199997", "L199998", "L199999"])
        self.assertLess(time.perf_counter() - t0, 0.2)
        self.assertEqual(tail_file(log, 0), [])
        rotated_path(log, 1).write_text("cu1\ncu2\n")
        log.write_text("moi\n")
        tmp, root = make_workspace()
        try:
            reg = Registry(config(root) | {"state_dir": str(self.dir.parent / (self.dir.name + "-st"))})
            sup = Supervisor(reg)
            sup.log_dir = self.dir
            self.assertEqual(sup.tail("t", 3), ["cu1", "cu2", "moi"])
        finally:
            tmp.cleanup()


class ServiceLogsRotateWhileRunning(unittest.TestCase):
    def test_running_service_log_rotates(self):
        tmp, root = make_workspace()
        port = free_port()
        cfg = config(root, spam=http_service(port, env={"FAKE_SPAM": "2000"})) | {"logs": {"max_mb": 0.05, "keep": 2}}
        reg = Registry(cfg)
        sup = Supervisor(reg)
        try:
            self.assertTrue(sup.start(["spam"], log=lambda m: None)[0].ok)
            for _ in range(3):
                _OPENER.open(f"http://127.0.0.1:{port}/spam", timeout=30).read()
            time.sleep(0.5)
            log = sup.log_path("spam")
            self.assertTrue(rotated_path(log, 1).exists())
            self.assertFalse(rotated_path(log, 3).exists())
            self.assertLessEqual(log.stat().st_size, 0.05 * 1024 * 1024)
            self.assertTrue(sup.tail("spam", 1)[0].startswith("dong log 001999"))
        finally:
            sup.stop()
            tmp.cleanup()


class SharedCacheTest(unittest.TestCase):
    def test_single_flight_and_adaptive_ttl(self):
        calls = []

        def slow():
            calls.append(1)
            time.sleep(0.3)
            return len(calls)

        cache = pipeline.SharedCache(slow, min_ttl=0.1, factor=10, max_ttl=60)
        results = []
        threads = [threading.Thread(target=lambda: results.append(cache.get()[0])) for _ in range(5)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        self.assertEqual(calls, [1])  # 5 tab cùng lúc, nguồn chỉ bị gọi một lần
        self.assertEqual(results, [1] * 5)
        _, meta = cache.get()
        self.assertGreaterEqual(meta["ttl_s"], 2.9)  # 0,3 s × 10
        cache.get(force=True)
        self.assertEqual(len(calls), 2)


class SummaryAndCapacity(unittest.TestCase):
    def setUp(self):
        self.tmp, self.root = make_workspace()

    def tearDown(self):
        Supervisor(self.reg).stop()
        self.tmp.cleanup()

    def start(self, **env):
        port = free_port()
        self.reg = Registry(config(self.root, lesson_jobs=http_service(port, depends_on=[], env=env,
                                                                     data_dirs={"lessons": "."}))
                            | {"limits": {"jobs_total": 100, "data_gb": 0.000001}})
        self.assertTrue(Supervisor(self.reg).start(["lesson_jobs"], log=lambda m: None)[0].ok)
        return port

    def calls(self, port):
        return json.loads(_OPENER.open(f"http://127.0.0.1:{port}/calls", timeout=5).read())

    def test_prefers_summary_api(self):
        port = self.start(FAKE_SUMMARY="1")
        pipeline._no_summary.clear()
        ov = pipeline.lesson_jobs(self.reg)
        self.assertEqual((ov["source"], ov["total"], ov["counts"]["quarantine"]), ("summary", 20000, 10))
        self.assertEqual(ov["attention"][0]["name"], "bai9")
        self.assertNotIn("/jobs", self.calls(port))

    def test_falls_back_and_remembers(self):
        port = self.start()
        pipeline._no_summary.clear()
        self.assertEqual(pipeline.lesson_jobs(self.reg)["source"], "full_list")
        pipeline.lesson_jobs(self.reg)
        calls = self.calls(port)
        self.assertEqual(calls["/jobs/summary"], 1)  # không hỏi lại API tóm tắt mỗi lần
        self.assertEqual(calls["/jobs"], 2)

    def test_capacity_report(self):
        self.start()
        pipeline._no_summary.clear()
        ov = pipeline.overview(self.reg)
        rep = capacity.report(self.reg, ov, 450.0, mcp_tools=30, fresh=True)
        by = {m["name"] + ":" + m["label"]: m for m in rep["metrics"]}
        self.assertEqual(by["jobs_total:Số job trong lesson_jobs"]["level"], "ok")  # 2 job / 100
        self.assertEqual(by["overview_ms:Thời gian tổng hợp dây chuyền"]["level"], "over")
        self.assertEqual(by["mcp_tools:Số công cụ MCP agent thấy"]["level"], "ok")
        data = by["data_gb:lesson_jobs/lessons"]
        self.assertEqual(data["level"], "over")  # ngưỡng 1 KB để thử
        self.assertIn("Giai đoạn 2", data["next_step"])
        self.assertTrue(any(m["name"] == "disk_free_pct" for m in rep["metrics"]))
        self.assertEqual(rep["level"], "over")


class DirSize(unittest.TestCase):
    @unittest.skipIf(os.name == "nt", "symlink cần quyền admin trên Windows")
    def test_does_not_follow_links(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "a").mkdir()
            (root / "a" / "f.bin").write_bytes(b"x" * 1000)
            (root / "loop").symlink_to(root, target_is_directory=True)
            (root / "link.bin").symlink_to(root / "a" / "f.bin")
            size, files, approx = capacity.dir_size(root)
            self.assertEqual((size, files, approx), (1000, 1, False))


class McpProfiles(unittest.TestCase):
    def setUp(self):
        self.tmp, root = make_workspace()
        cfg = config(root, fake=http_service(free_port(), mcp={"command": ["{python}", "mcp.py"]}))
        cfg["mcp"] = {"profiles": {"chi_hello": {"services": ["fake"], "allow": {"fake": ["hello"]}},
                                   "trong": {"services": []}}}
        self.reg = Registry(cfg)

    def tearDown(self):
        Supervisor(self.reg).stop()
        self.tmp.cleanup()

    def names(self, profile):
        gw = Gateway(self.reg, profile=profile)
        try:
            return {t["name"] for t in gw.list_tools()}, gw
        finally:
            gw.close()

    def test_profiles_filter_tools(self):
        full, _ = self.names(None)
        self.assertIn("fake__hello", full)
        self.assertIn("izumi_capacity", full)
        only, _ = self.names("chi_hello")
        self.assertEqual({n for n in only if not n.startswith("izumi_")}, {"fake__hello"})
        empty, gw = self.names("trong")
        self.assertTrue(all(n.startswith("izumi_") for n in empty))
        self.assertEqual(gw.children, {})  # không bật MCP server con nào
        res = gw.call_tool("fake__hello", {})
        self.assertIn("không có trong hồ sơ", res["content"][0]["text"])

    def test_unknown_profile(self):
        with self.assertRaises(RegistryError):
            Gateway(self.reg, profile="khong_co")

    def test_default_profiles_exist(self):
        reg = Registry({})
        self.assertEqual(set(reg.mcp_profiles), {"full", "video", "voice", "assets", "ops"})
        self.assertEqual(reg.mcp_profile("ops")["services"], [])


if __name__ == "__main__":
    unittest.main()
