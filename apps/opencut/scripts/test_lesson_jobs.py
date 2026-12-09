"""Tests for the SQLite job store and the stage input-hash cache in lesson_jobs.py (standard library only)."""
from __future__ import annotations

import json
import sys
import tempfile
import threading
import time
import types
import unittest
import uuid
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import lesson_jobs  # noqa: E402
from _lesson_jobs import http_api, paths, runner as jobs_runner  # noqa: E402


def new_job(job_id: str, status: str = "queued") -> dict:
    now = time.time()
    return {"id": job_id, "status": status, "spec": {"name": "x"}, "created": now, "updated": now,
            "stages": {s: {"status": "pending"} for s in lesson_jobs.STAGES}, "outputs": {}, "error": None}


class StoreRoundTrip(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.store = lesson_jobs.Store(Path(self.tmp.name))

    def tearDown(self):
        self.store.db.close()
        self.tmp.cleanup()

    def test_save_and_get_keep_shape(self):
        job = new_job("j1")
        job["stages"]["tts"] = {"status": "done", "input_hash": "abc", "exit_code": 0}
        job["outputs"]["final"] = "a.mp4"
        self.store.save(job)
        got = self.store.get("j1")
        self.assertEqual(got["status"], "queued")
        self.assertEqual(got["outputs"], {"final": "a.mp4"})
        self.assertEqual(got["stages"]["tts"]["input_hash"], "abc")
        self.assertEqual(list(got["stages"]), list(lesson_jobs.STAGES))

    def test_save_updates_in_place(self):
        job = new_job("j2")
        self.store.save(job)
        job["status"] = "failed"
        job["error"] = "boom"
        self.store.save(job)
        self.assertEqual([j["id"] for j in self.store.all()], ["j2"])
        self.assertEqual(self.store.get("j2")["error"], "boom")

    def test_all_is_newest_first(self):
        old = new_job("old")
        old["created"] = 1.0
        self.store.save(old)
        self.store.save(new_job("new"))
        self.assertEqual([j["id"] for j in self.store.all()], ["new", "old"])

    def test_running_jobs_are_failed_on_restart(self):
        self.store.save(new_job("r1", status="running"))
        self.store.db.close()
        reopened = lesson_jobs.Store(Path(self.tmp.name))
        self.store = reopened
        self.assertEqual(reopened.get("r1")["status"], "failed")
        self.assertIn("stopped", reopened.get("r1")["error"])

    def test_missing_job_is_none(self):
        self.assertIsNone(self.store.get("nope"))


class StageCache(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.store = lesson_jobs.Store(Path(self.tmp.name))
        self.runner = types.SimpleNamespace(store=self.store, _log=lambda *a: None)
        self.cached = lambda job, stage, key, outputs: lesson_jobs.Runner._cached(self.runner, job, stage, key, outputs)
        self.out = Path(self.tmp.name) / "final.mp4"
        self.out.write_bytes(b"video")

    def tearDown(self):
        self.store.db.close()
        self.tmp.cleanup()

    def done_job(self, key: str) -> dict:
        job = new_job("c1", status="failed")
        job["stages"]["mix"] = {"status": "done", "input_hash": key}
        return job

    def test_hit_when_hash_and_output_match(self):
        job = self.done_job("k")
        self.assertTrue(self.cached(job, "mix", "k", [self.out]))
        self.assertTrue(job["stages"]["mix"]["cached"])

    def test_miss_when_inputs_changed(self):
        self.assertFalse(self.cached(self.done_job("k"), "mix", "other", [self.out]))

    def test_miss_when_output_removed(self):
        self.out.unlink()
        self.assertFalse(self.cached(self.done_job("k"), "mix", "k", [self.out]))

    def test_miss_when_previous_stage_failed(self):
        job = self.done_job("k")
        job["stages"]["mix"]["status"] = "failed"
        self.assertFalse(self.cached(job, "mix", "k", [self.out]))

    def test_no_key_never_hits(self):
        job = self.done_job(None)
        job["stages"]["mix"]["input_hash"] = None
        self.assertFalse(self.cached(job, "mix", None, [self.out]))


class Hashing(unittest.TestCase):
    def test_hash_files_tracks_content(self):
        with tempfile.TemporaryDirectory() as tmp:
            f = Path(tmp) / "a.txt"
            f.write_text("one", encoding="utf-8")
            first = lesson_jobs._hash_files(f)
            self.assertEqual(first, lesson_jobs._hash_files(f))
            f.write_text("two", encoding="utf-8")
            self.assertNotEqual(first, lesson_jobs._hash_files(f))

    def test_missing_file_is_stable(self):
        p = Path("no-such-file-for-test.txt")
        self.assertEqual(lesson_jobs._hash_files(p), lesson_jobs._hash_files(p))

    def test_hash_text_depends_on_every_part(self):
        self.assertNotEqual(lesson_jobs._hash_text("a", {"x": 1}), lesson_jobs._hash_text("a", {"x": 2}))
        self.assertEqual(lesson_jobs._hash_text("a", {"x": 1, "y": 2}), lesson_jobs._hash_text("a", {"y": 2, "x": 1}))


class StagedBuild(unittest.TestCase):
    """Runs Runner._build with a fake `_run` (no textts, Remotion or FFmpeg): checks which stages run."""

    class FakeRunner(lesson_jobs.Runner):
        def __init__(self, store, engine):
            self.store = store
            self.queue = lesson_jobs.queue.Queue()
            self.current = {}
            self.cancelled = set()
            self.engine = list(engine)  # one scenes-stage engine result per pass
            self.calls: list[str] = []
            self.cmds: list[tuple[str, list[str]]] = []
            self.quota = lesson_jobs.youtube_quota.Ledger(Path(tempfile.gettempdir()) / f"quota-test-{uuid.uuid4().hex}.json")

        def _log(self, job_id, text):
            pass

        def _thumbnail(self, job, out, name):
            pass

        def _brand_intro(self, job, out, name, intro_path):
            # brand_intro.py renders with Windows fonts and assets/brand (outside git): not part of this test.
            return intro_path

        def _qc_report(self, job, out, name):
            (out / f"{name}.qc-report.json").write_text("{}", encoding="utf-8")

        def _run(self, job, stage, cmd, key=None):
            self.calls.append(stage)
            self.cmds.append((stage, list(cmd)))
            job["stages"][stage] = {"status": "running", "started": 0, "input_hash": key}
            self.store.save(job)
            text = ""
            out = paths.LESSONS / job["spec"]["name"]
            name = job["spec"]["name"]
            if stage == "tts":
                (out / f"{name}.tts.json").write_text("{}", encoding="utf-8")
            elif stage == "scenes":
                (out / f"{name}.project.json").write_text("{}", encoding="utf-8")
                engine = self.engine.pop(0) if self.engine else {"retry": False, "ok": True}
                text = json.dumps({"stage": "scenes", "retry": engine["retry"],
                                   "qc": {"engine": {"ok": engine["ok"], "retry": engine["retry"]}}})
            elif stage == "render":
                # New bytes each render, so the mix stage cannot reuse an older video.
                (out / f"{name}.mp4").write_text(uuid.uuid4().hex, encoding="utf-8")
            elif stage == "mix":
                Path(cmd[cmd.index("-o") + 1]).write_text("final", encoding="utf-8")
            job["stages"][stage].update(status="done", exit_code=0)
            self.store.save(job)
            return text

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.old_lessons = paths.LESSONS
        paths.LESSONS = Path(self.tmp.name) / "lessons"
        self.store = lesson_jobs.Store(Path(self.tmp.name) / "jobs")

    def tearDown(self):
        self.store.db.close()
        paths.LESSONS = self.old_lessons
        self.tmp.cleanup()

    def make(self, engine=()):
        spec = lesson_jobs.validate({"script": "[1] 日本語 // Tiếng Việt", "name": "lesson1"})
        job = new_job("b1")
        job["spec"] = spec
        self.store.save(job)
        return self.FakeRunner(self.store, engine), job

    def make_qbank(self, engine=()):
        spec = lesson_jobs.validate({"chapter": 1, "name": "lesson1"})
        job = new_job("b1")
        job["spec"] = spec
        self.store.save(job)
        return self.FakeRunner(self.store, engine), job

    def build(self, runner, job_id):
        job = self.store.get(job_id)
        runner._build(job)
        return self.store.get(job_id)

    def test_fresh_job_runs_every_stage(self):
        runner, _ = self.make()
        job = self.build(runner, "b1")
        self.assertEqual(runner.calls, ["render", "mix", "mix", "qc", "publish"])  # mix, then brand_intro apply
        build_cmd = next(cmd for st, cmd in runner.cmds if st == "render")
        self.assertIn("build", build_cmd)
        self.assertIn("all", build_cmd)
        self.assertNotIn("tts", build_cmd)
        self.assertNotIn("scenes", build_cmd)
        self.assertEqual(job["status"], "awaiting_approval")

    def test_unchanged_rebuild_reuses_stages(self):
        runner, _ = self.make()
        self.build(runner, "b1")
        runner.calls.clear()
        self.build(runner, "b1")
        self.assertEqual(runner.calls, ["publish"])  # the dry-run publish always runs

    def test_edited_script_reruns_voice_and_scenes_but_scenes_keep_claude_out(self):
        runner, job = self.make()
        self.build(runner, "b1")
        job = self.store.get("b1")
        job["spec"]["script"] = "[1] 日本語を変えた // Tiếng Việt khác"
        self.store.save(job)
        runner.calls.clear()
        self.build(runner, "b1")
        self.assertEqual(runner.calls[:1], ["render"])

    def test_engine_taught_readings_voices_again(self):
        runner, _ = self.make_qbank(engine=[{"retry": True, "ok": False}, {"retry": False, "ok": True}])
        job = self.build(runner, "b1")
        self.assertEqual(runner.calls[:4], ["tts", "scenes", "tts", "scenes"])
        qbank_cmd = next(cmd for st, cmd in runner.cmds if st == "tts")
        self.assertIn("qbank", qbank_cmd)
        self.assertEqual(job["status"], "awaiting_approval")

    def test_lines_still_failing_go_to_quarantine_and_accept_finishes(self):
        runner, _ = self.make_qbank(engine=[{"retry": True, "ok": False}, {"retry": False, "ok": False}])
        job = self.build(runner, "b1")
        self.assertEqual(job["status"], "quarantine")
        self.assertNotIn("render", runner.calls)
        job = self.store.get("b1")
        self.assertEqual(job["status"], "quarantine")
        runner.accept("b1")
        runner.calls.clear()
        runner._finish(self.store.get("b1"))
        self.assertEqual(runner.calls, ["mix", "mix", "qc", "publish"])  # mix, then brand_intro apply
        self.assertEqual(self.store.get("b1")["status"], "awaiting_approval")

    def test_force_retry_reruns_every_stage(self):
        runner, _ = self.make()
        self.build(runner, "b1")
        job = self.store.get("b1")
        job["status"] = "failed"
        self.store.save(job)
        runner.retry("b1", force=True)
        runner.queue.get()  # the queued build entry; this test runs the build itself
        runner.calls.clear()
        self.build(runner, "b1")
        self.assertEqual(runner.calls, ["render", "mix", "mix", "qc", "publish"])  # mix, then brand_intro apply



class TokenAndBind(unittest.TestCase):
    def test_bind_needs_token_off_loopback(self):
        self.assertIsNone(lesson_jobs.bind_problem("127.0.0.1", None))
        self.assertIsNone(lesson_jobs.bind_problem("localhost", None))
        self.assertIsNone(lesson_jobs.bind_problem("0.0.0.0", "secret"))
        self.assertIsNotNone(lesson_jobs.bind_problem("0.0.0.0", None))
        self.assertIsNotNone(lesson_jobs.bind_problem("192.168.1.5", None))

    def test_authorized(self):
        self.assertTrue(lesson_jobs.authorized(None, None))
        self.assertTrue(lesson_jobs.authorized("anything", None))
        self.assertFalse(lesson_jobs.authorized(None, "secret"))
        self.assertFalse(lesson_jobs.authorized("Bearer wrong", "secret"))
        self.assertFalse(lesson_jobs.authorized("secret", "secret"))
        self.assertTrue(lesson_jobs.authorized("Bearer secret", "secret"))

    def test_post_rejected_without_token_over_http(self):
        import http.client
        from http.server import ThreadingHTTPServer

        handler = lesson_jobs.make_handler(None, None, token="secret")  # 401 is sent before any store/runner use
        server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            port = server.server_address[1]
            for header in (None, "Bearer nope"):
                conn = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
                headers = {"Content-Type": "application/json"}
                if header:
                    headers["Authorization"] = header
                conn.request("POST", "/jobs/x/retry", body=b"{}", headers=headers)
                self.assertEqual(conn.getresponse().status, 401)
                conn.close()
        finally:
            server.shutdown()
            server.server_close()


class DeleteFinished(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.store = lesson_jobs.Store(Path(self.tmp.name))
        self.runner = types.SimpleNamespace(store=self.store)  # only Runner.delete's own logic is under test

    def tearDown(self):
        self.store.db.close()
        self.tmp.cleanup()

    def test_finished_job_is_removed_with_its_log_folder(self):
        for status in ("done", "failed", "cancelled"):
            job = new_job(f"j-{status}", status)
            self.store.save(job)
            (self.store.root / job["id"]).mkdir()
            (self.store.root / job["id"] / "job.log").write_text("log", encoding="utf-8")
            lesson_jobs.Runner.delete(self.runner, job["id"])
            self.assertIsNone(self.store.get(job["id"]))
            self.assertFalse((self.store.root / job["id"]).exists())
        self.assertEqual(self.store.all(), [])

    def test_active_job_is_refused(self):
        for status in ("queued", "running", "quarantine"):
            job = new_job(f"j-{status}", status)
            self.store.save(job)
            with self.assertRaises(lesson_jobs.JobError):
                lesson_jobs.Runner.delete(self.runner, job["id"])
            self.assertIsNotNone(self.store.get(job["id"]))

    def test_missing_job_is_key_error(self):
        with self.assertRaises(KeyError):
            lesson_jobs.Runner.delete(self.runner, "nope")

    def test_log_creates_missing_job_directory(self):
        lesson_jobs.Runner._log(self.runner, "fresh-job", "hello")
        self.assertEqual(self.store.log_path("fresh-job").read_text(encoding="utf-8"), "hello\n")

    def test_delete_over_http_needs_token(self):
        import http.client
        from http.server import ThreadingHTTPServer

        handler = lesson_jobs.make_handler(None, None, token="secret")
        server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            conn = http.client.HTTPConnection("127.0.0.1", server.server_address[1], timeout=5)
            conn.request("DELETE", "/jobs/x")
            self.assertEqual(conn.getresponse().status, 401)
            conn.close()
        finally:
            server.shutdown()
            server.server_close()


class WebhookTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.orig_config = paths.CONFIG_PATH
        paths.CONFIG_PATH = self.root / "dashboard_config.json"

    def tearDown(self):
        paths.CONFIG_PATH = self.orig_config
        self.tmp.cleanup()

    def test_send_webhook_payload_and_resilience(self):
        from unittest import mock
        captured = []

        class FakeResp:
            status = 204
            def __enter__(self): return self
            def __exit__(self, *a): return False

        def fake_urlopen(req, timeout=5):
            captured.append((req.full_url, json.loads(req.data.decode("utf-8"))))
            return FakeResp()

        with mock.patch("urllib.request.urlopen", side_effect=fake_urlopen):
            ok = lesson_jobs.send_webhook(
                "quarantine", "Bài minna-15 lỗi", "Chi tiết lỗi",
                data={"job_id": "j1"}, url="https://discord.com/api/webhooks/1/abc", sync=True,
            )
        self.assertTrue(ok)
        self.assertEqual(len(captured), 1)
        url, body = captured[0]
        self.assertEqual(url, "https://discord.com/api/webhooks/1/abc")
        self.assertEqual(body["event"], "quarantine")
        self.assertIn("QUARANTINE", body["content"])
        self.assertIn("QUARANTINE", body["text"])
        self.assertEqual(body["data"]["job_id"], "j1")

        # Unconfigured webhook returns False without raising
        self.assertFalse(lesson_jobs.send_webhook("test", "t", "m", url="", sync=True))

        # Async mode swallows network errors cleanly
        with mock.patch("urllib.request.urlopen", side_effect=OSError("network down")):
            self.assertTrue(lesson_jobs.send_webhook("test", "t", "m", url="https://example.com/hook", sync=False))

    def test_config_endpoints_and_webhook_test(self):
        import http.client
        from http.server import ThreadingHTTPServer
        from unittest import mock

        store = lesson_jobs.Store(self.root / "jobs")
        runner = types.SimpleNamespace(store=store, quota=lesson_jobs.youtube_quota.Ledger(self.root / "q.json"), queue=types.SimpleNamespace(qsize=lambda: 0))
        server = ThreadingHTTPServer(("127.0.0.1", 0), lesson_jobs.make_handler(store, runner))
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            def req(method, path, payload=None):
                conn = http.client.HTTPConnection("127.0.0.1", server.server_address[1], timeout=5)
                body = json.dumps(payload).encode("utf-8") if payload is not None else b""
                headers = {"Content-Type": "application/json"} if payload is not None else {}
                conn.request(method, path, body=body, headers=headers)
                resp = conn.getresponse()
                data = json.loads(resp.read().decode("utf-8"))
                conn.close()
                return resp.status, data

            st, data = req("POST", "/config", {"webhook_url": "ftp://bad", "quota_warn_pct": 85})
            self.assertEqual(st, 400)
            st, data = req("POST", "/config", {"webhook_url": "https://example.com/wh", "quota_warn_pct": 105})
            self.assertEqual(st, 400)

            st, data = req("POST", "/config", {"webhook_url": "https://example.com/wh", "quota_warn_pct": 75})
            self.assertEqual(st, 200)
            self.assertEqual(data["webhook_url"], "https://example.com/wh")
            self.assertEqual(data["quota_warn_pct"], 75)

            st, got = req("GET", "/config")
            self.assertEqual(st, 200)
            self.assertEqual(got["webhook_url"], "https://example.com/wh")
            self.assertEqual(got["quota_warn_pct"], 75)

            with mock.patch.object(http_api, "send_webhook", return_value=True) as mocked:
                st, res = req("POST", "/webhook/test", {})
            self.assertEqual(st, 200)
            self.assertTrue(res["ok"])
            self.assertEqual(mocked.call_args.args[0], "test")
        finally:
            server.shutdown()
            server.server_close()
            store.db.close()

    def test_quota_warning_once_per_day_and_exhausted(self):
        from unittest import mock

        store = lesson_jobs.Store(self.root / "jobs")
        ledger = lesson_jobs.youtube_quota.Ledger(self.root / "quota.json", limit=5000)
        fake_runner = types.SimpleNamespace(
            store=store,
            quota=ledger,
            _quota_warned_day=None,
            _quota_warn_lock=threading.Lock(),
            _log=lambda *a, **kw: None,
            _publish_units=lambda job: 2050,
            _publish_cmd=lambda job, dry_run=False: ["echo", "Uploaded: https://youtu.be/abc"],
            _run=lambda job, stage, cmd: "Uploaded: https://youtu.be/abc",
        )
        fake_runner._check_quota_warning = types.MethodType(lesson_jobs.Runner._check_quota_warning, fake_runner)

        events = []
        with mock.patch.object(jobs_runner, "send_webhook", side_effect=lambda ev, *a, **kw: events.append(ev) or True):
            # 1st upload: 2050/5000 = 41% -> no warning
            j1 = new_job("j1", "queued_publish")
            j1["spec"]["name"] = "b1"
            store.save(j1)
            lesson_jobs.Runner._publish(fake_runner, j1)
            self.assertEqual(events, [])

            # 2nd upload: 4100/5000 = 82% >= 80% -> quota_warning once
            j2 = new_job("j2", "queued_publish")
            j2["spec"]["name"] = "b2"
            store.save(j2)
            lesson_jobs.Runner._publish(fake_runner, j2)
            self.assertEqual(events, ["quota_warning"])

            # Fake smaller upload still above 80% same day -> must NOT spam quota_warning again
            fake_runner._publish_units = lambda job: 100
            j2b = new_job("j2b", "queued_publish")
            j2b["spec"]["name"] = "b2b"
            store.save(j2b)
            lesson_jobs.Runner._publish(fake_runner, j2b)
            self.assertEqual(events, ["quota_warning"])

            # Next upload needs 2050 > remaining 800 -> waiting_quota + quota_exhausted
            fake_runner._publish_units = lambda job: 2050
            j3 = new_job("j3", "queued_publish")
            j3["spec"]["name"] = "b3"
            store.save(j3)
            lesson_jobs.Runner._publish(fake_runner, j3)
            self.assertEqual(j3["status"], "waiting_quota")
            self.assertEqual(events, ["quota_warning", "quota_exhausted"])
        store.db.close()

    def test_quarantine_triggers_webhook(self):
        from unittest import mock

        dummy_script = self.root / "dummy.txt"
        dummy_script.write_text("[1] あ // a\n", encoding="utf-8")
        store = lesson_jobs.Store(self.root / "jobs")
        job = new_job("jq1", "running")
        job["spec"].update({"name": "minna-test", "title": "Test", "level": "N5", "source": "chapter", "chapter": 1, "script": str(dummy_script),
                            "dry_run": False, "mascot": None, "karaoke": True, "burn_subtitles": False})
        store.save(job)

        fake_runner = types.SimpleNamespace(
            store=store,
            _log=lambda *a, **kw: None,
            _cached=lambda *a, **kw: False,
            _lesson_args=lambda spec, out, intro=None, outro=None: (["ptc"], [dummy_script, dummy_script]),
            _ensure_intro_outro=lambda *a, **kw: None,
            _brand_intro=lambda job, out, name, intro: intro,
            _run=lambda *a, **kw: '{"qc": {"engine": {"ok": false}}, "retry": false}',
        )
        events = []
        try:
            with mock.patch.object(paths, "LESSONS", self.root / "lessons"), \
                 mock.patch.object(jobs_runner, "send_webhook", side_effect=lambda ev, title, msg, **kw: events.append((ev, kw.get("data"))) or True):
                lesson_jobs.Runner._build(fake_runner, job)
        finally:
            store.db.close()

        self.assertEqual(job["status"], "quarantine")
        self.assertEqual(len(events), 1)
        self.assertEqual(events[0][0], "quarantine")
        self.assertEqual(events[0][1]["job_id"], "jq1")
        self.assertEqual(events[0][1]["stage"], "engine_qc")


class SingleUploadAndScheduleTests(unittest.TestCase):
    def setUp(self):
        import queue
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.orig_config = paths.CONFIG_PATH
        paths.CONFIG_PATH = self.root / "dashboard_config.json"
        # Cô lập thư mục bài thật: tên bài đoán từ tiêu đề không được lẫn với phụ đề/ảnh trong kho thật.
        self.orig_lessons = paths.LESSONS
        paths.LESSONS = self.root / "lessons"
        self.store = lesson_jobs.Store(self.root / "jobs")
        self.runner = lesson_jobs.Runner.__new__(lesson_jobs.Runner)
        self.runner.store = self.store
        self.runner.queue = queue.Queue()
        self.runner.cancelled = set()
        self.runner.current = {}

    def tearDown(self):
        paths.CONFIG_PATH = self.orig_config
        paths.LESSONS = self.orig_lessons
        self.store.db.close()
        self.tmp.cleanup()

    def test_submit_single_upload_and_reschedule(self):
        vid = self.root / "clip.final.mp4"
        vid.write_bytes(b"mp4")
        srt = self.root / "clip.srt"
        srt.write_text("1\n00:00:00,000 --> 00:00:01,000\nこんにちは\n", encoding="utf-8")
        client = self.root / "client.json"
        client.write_text("{}", encoding="utf-8")
        future = "2030-05-01T19:30:00+07:00"

        job = self.runner.submit_single_upload({
            "video_path": str(vid),
            "title": "Video lẻ test",
            "format": "long",
            "targets": ["youtube"],
            "client": str(client),
            "publish_at": future,
            "caption_lang": "vi",
            "skip_qc": True,
            "allow_nonstandard_description": True,
            "as_draft": False,  # what the dashboard's upload button sends
        })
        self.assertEqual(job["status"], "queued_publish")
        self.assertEqual(job["spec"]["publish"]["publish_at"], future)
        self.assertTrue(job["spec"]["publish"]["allow_nonstandard_description"])
        self.assertIn("Manual single-video upload", job["spec"]["publish"]["qc_override"])
        self.assertEqual(self.runner.queue.get_nowait(), ("publish", job["id"]))

        cmd = self.runner._publish_cmd(job, dry_run=True)
        self.assertIn("--allow-nonstandard-description", cmd)
        self.assertIn("--publish-at", cmd)
        self.assertEqual(cmd[cmd.index("--captions") + 1], str(srt))
        self.assertEqual(cmd[cmd.index("--caption-lang") + 1], "vi")
        self.assertEqual(self.runner._publish_units(job), 2000)

        fb_cmd = self.runner._facebook_publish_cmd(job, dry_run=True)
        self.assertIn("--captions", fb_cmd)
        self.assertNotIn("--caption-lang", fb_cmd)

        # Reschedule to another future time, then clear schedule (publish immediately)
        updated = self.runner.update_schedule(job["id"], {"publish_at": "2030-05-02T08:00:00+07:00"})
        self.assertEqual(updated["spec"]["publish"]["publish_at"], "2030-05-02T08:00:00+07:00")
        cleared = self.runner.update_schedule(job["id"], {"publish_at": ""})
        self.assertNotIn("publish_at", cleared["spec"]["publish"])

        # Reject past schedule time
        with self.assertRaises(lesson_jobs.JobError):
            self.runner.update_schedule(job["id"], {"publish_at": "2020-01-01T00:00:00+07:00"})
        retitled = self.runner.update_schedule(job["id"], {"title": "【ビジネス日本語】テスト"})
        self.assertEqual((retitled["spec"]["title"], retitled["spec"]["publish"]["title"]),
                         ("【ビジネス日本語】テスト", "【ビジネス日本語】テスト"))
        self.assertNotIn("publish_at", retitled["spec"]["publish"])  # không gửi publish_at thì giữ nguyên
        with self.assertRaises(lesson_jobs.JobError):
            self.runner.update_schedule(job["id"], {"title": "  "})

    def test_single_upload_and_import_default_to_private_drafts_with_qc(self):
        """A caller that sets nothing gets a private draft that waits for a person, and QC is not skipped."""
        vid = self.root / "clip.final.mp4"
        vid.write_bytes(b"mp4")
        client = self.root / "client.json"
        client.write_text("{}", encoding="utf-8")

        job = self.runner.submit_single_upload({"video_path": str(vid), "targets": ["youtube"], "client": str(client)})
        self.assertEqual(job["status"], "awaiting_approval")
        self.assertEqual(job["spec"]["publish"]["privacy"], "private")
        self.assertNotIn("qc_override", job["spec"]["publish"])
        self.assertTrue(self.runner.queue.empty())

        res = self.runner.import_local_batch({
            "items": [{"video_path": str(vid), "title": "Lẻ"}],
            "targets": ["youtube"],
            "client": str(client),
            "schedule_mode": "now",
        })
        self.assertEqual(res["count"], 1)
        imported = res["created"][0]
        self.assertEqual(imported["status"], "awaiting_approval")
        self.assertEqual(imported["spec"]["publish"]["privacy"], "private")
        self.assertNotIn("qc_override", imported["spec"]["publish"])
        self.assertTrue(self.runner.queue.empty())

    def test_list_local_videos(self):
        d = self.root / "lessons" / "minna-99"
        d.mkdir(parents=True)
        (d / "minna-99.final.mp4").write_bytes(b"mp4")
        (d / "minna-99.description.txt").write_text("desc", encoding="utf-8")
        (d / "minna-99.short-1.final.mp4").write_bytes(b"mp4")
        items = lesson_jobs.list_local_videos(self.root / "lessons")
        by_name = {x["name"]: x for x in items}
        self.assertEqual(by_name["minna-99"]["format"], "long")
        self.assertTrue(by_name["minna-99"]["has_description"])
        self.assertEqual(by_name["minna-99.short-1"]["format"], "shorts")

    def test_auto_description_and_parent_link_and_auto_shift(self):
        import datetime as dt
        import publish_youtube
        folder = self.root / "minna-20"
        folder.mkdir()
        (folder / "minna-20.short-1.final.mp4").write_bytes(b"mp4")
        (folder / "minna-20.short-1.visuals.json").write_text(json.dumps({
            "scenes": [
                {"template": "grammar", "title": "Thể thông thường", "result": {"text": "普通形{ふつうけい}"}},
                {"template": "examples", "items": [{"text": "明日{あした}行{い}く", "translation": "mai đi"}]},
            ]
        }, ensure_ascii=False), encoding="utf-8")

        parent_job = {
            "id": "p1", "status": "done", "created": 1, "updated": 1,
            "spec": {"name": "minna-20", "title": "Bài 20", "format": "long", "publish": {}},
            "stages": {}, "outputs": {"youtube": "https://youtu.be/PARENT123"}, "error": None,
        }
        self.store.save(parent_job)

        short_job = {
            "id": "s1", "status": "queued_publish", "created": 2, "updated": 2,
            "spec": {
                "name": "minna-20-short-1", "title": "普通形 #Shorts", "format": "shorts",
                "publish": {"publish_at": "2020-01-01T10:00:00+07:00"},
                "plan": {"parent_lesson": "minna-20"},
            },
            "stages": {}, "outputs": {"folder": str(folder), "final": str(folder / "minna-20.short-1.final.mp4")},
            "error": None,
        }
        self.store.save(short_job)
        self.runner._log = lambda *a, **kw: None

        # 1. Auto-generates IMEJI-valid description and injects parent YouTube URL
        self.runner._ensure_description(short_job)
        gen = folder / "minna-20.short-1.description.txt"
        self.assertTrue(gen.is_file())
        txt = gen.read_text(encoding="utf-8")
        self.assertEqual(publish_youtube.validate_description(txt, is_short=True), [])
        self.assertIn("https://youtu.be/PARENT123", txt)
        self.assertIn("普通形", txt)

        # 2. Auto-shifts expired publish_at into the future
        self.runner._auto_shift_publish_at(short_job, ["youtube", "facebook"])
        new_at = dt.datetime.fromisoformat(short_job["spec"]["publish"]["publish_at"])
        self.assertGreater(new_at, dt.datetime.now(dt.timezone.utc))
        self.assertIn("auto_shifted", short_job["outputs"])

    def test_import_local_batch_and_youtube_update(self):
        from unittest import mock
        d = self.root / "minna-21"
        d.mkdir()
        mp4 = d / "minna-21.final.mp4"
        mp4.write_bytes(b"mp4")
        srt = d / "minna-21.srt"
        srt.write_text("1\n00:00:00,000 --> 00:00:01,000\nあ\n", encoding="utf-8")
        client = self.root / "client.json"
        client.write_text("{}", encoding="utf-8")

        res = self.runner.import_local_batch({
            "items": [{"video_path": str(mp4), "title": "Bài 21", "format": "long"}],
            "targets": ["youtube"],
            "client": str(client),
            "schedule_mode": "auto_slots",
            "as_draft": True,
        })
        self.assertEqual(res["count"], 1)
        job = res["created"][0]
        self.assertEqual(job["status"], "awaiting_approval")
        self.assertTrue(job["spec"]["publish"].get("publish_at"))
        self.assertEqual(job["spec"]["publish"].get("playlist"), "Minna no Nihongo N5")

        biz_dir = self.root / "biz-letter-ch1"
        biz_dir.mkdir()
        biz_mp4 = biz_dir / "biz-letter-ch1.final.mp4"
        biz_mp4.write_bytes(b"mp4")
        n2_dir = self.root / "try-n2-01"
        n2_dir.mkdir()
        n2_mp4 = n2_dir / "try-n2-01.final.mp4"
        n2_mp4.write_bytes(b"mp4")
        res2 = self.runner.import_local_batch({
            "items": [
                {"video_path": str(biz_mp4), "title": "Biz 1"},
                {"video_path": str(n2_mp4), "title": "N2 1"},
            ],
            "targets": ["youtube"],
            "client": str(client),
            "schedule_mode": "auto_slots",
            "as_draft": True,
        })
        self.assertEqual(res2["count"], 2)
        self.assertEqual(res2["created"][0]["spec"]["publish"].get("playlist"), "Tiếng Nhật thương mại")
        self.assertEqual(res2["created"][1]["spec"]["publish"].get("playlist"), "TRY! N2")

        # Simulate published YouTube URL and run caption update
        job["status"] = "done"
        job["outputs"]["youtube"] = "https://youtu.be/VID12345"
        self.store.save(job)
        self.runner.quota = lesson_jobs.youtube_quota.Ledger(self.root / "q.json")
        self.runner._log = lambda *a, **kw: None
        self.runner._py = lambda *a: ["python", *a]

        captured = []
        fake_done = types.SimpleNamespace(returncode=0, stdout="Caption uploaded: minna-21.srt\n")
        with mock.patch("_lesson_jobs.runner._run_with_timeout", side_effect=lambda cmd, **kw: captured.append(cmd) or fake_done):
            upd = self.runner.update_published_youtube(job["id"], {"upload_captions": True, "caption_lang": "ja"})
        self.assertTrue(upd["ok"])
        self.assertEqual(upd["units"], 400)
        self.assertIn("--update-video", captured[0])
        self.assertIn("VID12345", captured[0])
        self.assertIn("--captions", captured[0])


class AutomationUpgradeTests(unittest.TestCase):
    def setUp(self):
        import datetime as dt
        import queue
        self.dt = dt
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.orig_config = paths.CONFIG_PATH
        paths.CONFIG_PATH = self.root / "dashboard_config.json"
        self.store = lesson_jobs.Store(self.root / "jobs")
        self.runner = lesson_jobs.Runner.__new__(lesson_jobs.Runner)
        self.runner.store = self.store
        self.runner.queue = queue.Queue()
        self.runner.cancelled = set()
        self.runner.current = {}
        self.runner.lessons_root = self.root / "lessons"
        self.runner.lessons_root.mkdir()
        self.runner.quota = lesson_jobs.youtube_quota.Ledger(self.root / "quota.json")
        self.runner._log = lambda *a, **kw: None
        self.runner._py = lambda *a: ["python", *a]
        self.client = self.root / "client.json"
        self.client.write_text("{}", encoding="utf-8")

    def tearDown(self):
        paths.CONFIG_PATH = self.orig_config
        self.store.db.close()
        self.tmp.cleanup()

    def test_r3_configurable_playlist_rules_and_empty_default(self):
        self.assertEqual(lesson_jobs._suggest_playlist("random-folder", "unknown-clip"), "")
        lesson_jobs._save_config({
            "playlist_rules": [
                {"pattern": "kanji,chu-han", "playlist": "Kanji N3", "tags": "日本語,Kanji,N3"},
            ],
            "default_playlist": "",
        })
        self.assertEqual(lesson_jobs._suggest_playlist("kanji-bai1", "kanji-bai1"), "Kanji N3")
        self.assertEqual(lesson_jobs._suggest_tags("kanji-bai1", "kanji-bai1.short", is_short=True), "日本語,Kanji,N3,Shorts")
        self.assertEqual(lesson_jobs._suggest_playlist("minna-10", "minna-10"), "")

    def test_r1_youtube_schedule_cache_avoids_channel_slot_collision(self):
        dt = self.dt
        now = dt.datetime.now(dt.timezone.utc)
        # Find the first Tuesday/Thursday/Saturday slot at 19:00+07:00
        first_slot = lesson_jobs.choose_publish_at([], {"preset": "long", "hour": 19, "utc_offset": "+07:00"}, now)
        self.runner._record_schedule_cache("viet", [{"id": "YT_HELD_1", "publish_at": first_slot, "is_short": False}], now=now)
        cache_info = self.runner.get_youtube_schedule_cache("viet")
        self.assertFalse(cache_info["stale"])
        self.assertEqual(cache_info["count"], 1)

        mp4 = self.runner.lessons_root / "minna-30" / "minna-30.final.mp4"
        mp4.parent.mkdir(parents=True)
        mp4.write_bytes(b"mp4")
        res = self.runner.import_local_batch({
            "items": [{"video_path": str(mp4), "title": "Bài 30", "format": "long"}],
            "targets": ["youtube"],
            "client": str(self.client),
            "youtube_account": "viet",
            "schedule_mode": "auto_slots",
            "as_draft": True,
        })
        picked = res["created"][0]["spec"]["publish"]["publish_at"]
        self.assertNotEqual(dt.datetime.fromisoformat(picked), dt.datetime.fromisoformat(first_slot))

    def test_r2_backfill_shorts_parent_link_immediate_and_quota_retry(self):
        dt = self.dt
        from unittest import mock
        lesson_dir = self.runner.lessons_root / "minna-40"
        lesson_dir.mkdir()
        (lesson_dir / "minna-40.short-1.description.txt").write_text(
            "Bài ngắn 1\n\nDự án: OpenCut IMEJI\n", encoding="utf-8"
        )
        short_job = {
            "id": "20261125-010000-short1",
            "status": "done",
            "spec": {"name": "minna-40.short-1", "title": "Short 1", "format": "shorts",
                     "plan": {"parent_lesson": "minna-40"},
                     "publish": {"targets": ["youtube"], "youtube_account": "viet", "client": str(self.client)}},
            "created": 1.0, "updated": 1.0,
            "stages": {s: {"status": "done"} for s in lesson_jobs.STAGES},
            "outputs": {"folder": str(lesson_dir), "youtube": "https://youtu.be/SHORT_AAA111"},
            "error": None,
        }
        long_job = {
            "id": "20261125-020000-long01",
            "status": "done",
            "spec": {"name": "minna-40", "title": "Bài 40", "format": "long",
                     "publish": {"targets": ["youtube"], "youtube_account": "viet", "client": str(self.client)}},
            "created": 2.0, "updated": 2.0,
            "stages": {s: {"status": "done"} for s in lesson_jobs.STAGES},
            "outputs": {"folder": str(lesson_dir), "youtube": "https://youtu.be/LONG_BBB222"},
            "error": None,
        }
        self.store.save(short_job)
        self.store.save(long_job)

        # Case 1: quota exhausted -> queued in outputs.pending_parent_link without failing
        self.runner.quota.spend(10000, "filler", "upload")
        res_wait = self.runner._backfill_shorts_parent_links(long_job)
        self.assertEqual(res_wait[0]["status"], "queued_quota")
        saved_short = self.store.get(short_job["id"])
        self.assertIn("pending_parent_link", saved_short["outputs"])

        # Case 2: quota resets / refunded -> tick_scheduler syncs pending link
        self.runner.quota.refund(10000, "filler", "upload")
        saved_short["outputs"]["pending_parent_link"]["retry_after"] = (
            dt.datetime.now(dt.timezone.utc) - dt.timedelta(minutes=1)
        ).isoformat()
        self.store.save(saved_short)

        captured = []
        fake_done = types.SimpleNamespace(returncode=0, stdout="Updated SHORT_AAA111\n")
        with mock.patch("_lesson_jobs.runner._run_with_timeout", side_effect=lambda cmd, **kw: captured.append(cmd) or fake_done):
            tick = self.runner.tick_scheduler(dt.datetime.now(dt.timezone.utc))
        self.assertEqual(tick["synced_links"], 1)
        final_short = self.store.get(short_job["id"])
        self.assertNotIn("pending_parent_link", final_short["outputs"])
        self.assertEqual(final_short["outputs"]["parent_link_synced"], "https://youtu.be/LONG_BBB222")
        self.assertIn("https://youtu.be/LONG_BBB222", (lesson_dir / "minna-40.short-1.description.txt").read_text(encoding="utf-8"))

    def test_r4_auto_watch_only_imports_ready_lessons(self):
        import os, time
        lesson_jobs._save_config({"youtube_client": str(self.client), "auto_watch_enabled": True, "auto_watch_interval_sec": 15})
        d_ready = self.runner.lessons_root / "try-n2-10"
        d_ready.mkdir()
        mp4_ready = d_ready / "try-n2-10.short.final.mp4"
        mp4_ready.write_bytes(b"mp4")
        (d_ready / "try-n2-10.short.srt").write_text("1\n00:00:00,000 --> 00:00:01,000\nあ\n", encoding="utf-8")

        d_incomplete = self.runner.lessons_root / "minna-99"
        d_incomplete.mkdir()
        (d_incomplete / "minna-99.final.mp4").write_bytes(b"mp4")  # missing .srt & .description.txt

        # Brand new file (<10s) is skipped until settled
        res_fresh = self.runner.scan_and_import_new_lessons(min_age_sec=10.0)
        self.assertEqual(res_fresh["found"], 0)

        old_ts = time.time() - 30
        os.utime(mp4_ready, (old_ts, old_ts))
        res = self.runner.scan_and_import_new_lessons(min_age_sec=10.0)
        self.assertEqual(res["found"], 1)
        self.assertEqual(res["imported"], 1)
        imported_job = self.store.all()[0]
        self.assertEqual(len(imported_job["spec"]["publish"].get("captions") or []), 1)
        # Auto-Watch never publishes on its own: the import waits for a person's approval.
        self.assertEqual(imported_job["status"], "awaiting_approval")
        self.assertTrue(self.runner.queue.empty())

        # Cancelling + deleting does NOT cause Auto-Watch to re-import the same unchanged file
        self.runner.cancel(imported_job["id"])
        self.runner.delete(imported_job["id"])
        res2 = self.runner.scan_and_import_new_lessons(min_age_sec=0)
        self.assertEqual(res2["found"], 0)
        self.assertEqual(res2["imported"], 0)

    def test_r5_reschedule_batch_distributes_non_overlapping_slots(self):
        dt = self.dt
        j1 = {
            "id": "j-long-1", "status": "waiting_quota",
            "spec": {"name": "minna-01", "title": "L1", "format": "long",
                     "publish": {"targets": ["youtube"], "youtube_account": "viet", "publish_at": "2026-11-26T19:00:00+07:00"}},
            "created": 1.0, "updated": 1.0, "stages": {s: {"status": "done"} for s in lesson_jobs.STAGES}, "outputs": {}, "error": None,
        }
        j2 = {
            "id": "j-long-2", "status": "failed",
            "spec": {"name": "minna-02", "title": "L2", "format": "long",
                     "publish": {"targets": ["youtube"], "youtube_account": "viet", "publish_at": "2026-11-28T19:00:00+07:00"}},
            "created": 2.0, "updated": 2.0, "stages": {s: {"status": "done"} for s in lesson_jobs.STAGES}, "outputs": {}, "error": None,
        }
        j3 = {
            "id": "j-long-3", "status": "failed",
            "spec": {"name": "minna-03", "title": "L3", "format": "long",
                     "publish": {"targets": ["youtube"], "youtube_account": "viet", "publish_at": "2026-11-30T19:00:00+07:00"}},
            "created": 3.0, "updated": 3.0, "stages": {s: {"status": "done"} for s in lesson_jobs.STAGES}, "outputs": {}, "error": None,
        }
        j4 = {
            "id": "j-short-1", "status": "awaiting_approval",
            "spec": {"name": "minna-01.short", "title": "S1", "format": "shorts",
                     "publish": {"targets": ["youtube"], "youtube_account": "viet", "publish_at": "2026-11-27T08:00:00+07:00"}},
            "created": 4.0, "updated": 4.0, "stages": {s: {"status": "done"} for s in lesson_jobs.STAGES}, "outputs": {}, "error": None,
        }
        for j in (j1, j2, j3, j4):
            self.store.save(j)

        start = (dt.date.today() + dt.timedelta(days=14)).isoformat()
        res = self.runner.reschedule_batch({"job_ids": ["j-long-1", "j-long-2", "j-long-2", "j-long-3", "j-short-1"], "start_date": start})
        self.assertEqual(res["count"], 4)
        t1 = dt.datetime.fromisoformat(self.store.get("j-long-1")["spec"]["publish"]["publish_at"])
        t2 = dt.datetime.fromisoformat(self.store.get("j-long-2")["spec"]["publish"]["publish_at"])
        t3 = dt.datetime.fromisoformat(self.store.get("j-long-3")["spec"]["publish"]["publish_at"])
        t4 = dt.datetime.fromisoformat(self.store.get("j-short-1")["spec"]["publish"]["publish_at"])
        self.assertLess(t1, t2)
        self.assertLess(t2, t3)
        self.assertIn(t1.astimezone(dt.timezone(dt.timedelta(hours=7))).weekday(), (1, 3, 5))
        self.assertIn(t4.astimezone(dt.timezone(dt.timedelta(hours=7))).weekday(), (0, 2, 4))

    def test_r6_handler_log_message_safe_when_stderr_none(self):
        import sys
        handler_cls = lesson_jobs.make_handler(self.store, self.runner)
        fake = handler_cls.__new__(handler_cls)
        fake.command = "GET"
        fake.path = "/health"
        orig_stderr = sys.stderr
        try:
            sys.stderr = None
            fake.log_message("%s", "GET", "200")
        finally:
            sys.stderr = orig_stderr

    def test_r1_sync_network_error_refunds_quota_and_falls_back_to_cache(self):
        from unittest import mock
        import publish_youtube
        dt = self.dt
        old = (dt.datetime.now(dt.timezone.utc) - dt.timedelta(hours=8)).isoformat()
        future_slot = (dt.datetime.now(dt.timezone.utc) + dt.timedelta(days=2)).isoformat()
        self.runner._save_schedule_cache({"viet": {"synced_at": old, "slots": [{"publish_at": future_slot, "is_short": False, "id": "OLD1"}]}})
        with mock.patch.object(publish_youtube, "has_token", return_value=True), \
             mock.patch.object(self.runner, "_youtube_token", return_value="tok"), \
             mock.patch.object(publish_youtube, "list_channel_videos", side_effect=OSError("network down")):
            res = self.runner.sync_youtube_schedule("viet", force=False, silent=True)
        self.assertTrue(res["cached"])
        self.assertIn("warning", res)
        self.assertEqual(len(res["slots"]), 1)
        self.assertEqual(self.runner.quota.used(), 0)

    def test_r2_backfill_skips_other_account_and_stops_permanent_retry(self):
        from unittest import mock
        dt = self.dt
        lesson_dir = self.runner.lessons_root / "minna-50"
        lesson_dir.mkdir()
        (lesson_dir / "minna-50.short.description.txt").write_text("S\n\nDự án: OpenCut IMEJI\n", encoding="utf-8")
        short_eng = {
            "id": "20261125-010000-engs", "status": "done",
            "spec": {"name": "minna-50.short", "title": "Short ENG", "format": "shorts",
                     "plan": {"parent_lesson": "minna-50"},
                     "publish": {"targets": ["youtube"], "youtube_account": "eng", "client": str(self.client)}},
            "created": 1.0, "updated": 1.0, "stages": {s: {"status": "done"} for s in lesson_jobs.STAGES},
            "outputs": {"folder": str(lesson_dir), "youtube": "https://youtu.be/ENG_SHORT1"}, "error": None,
        }
        long_viet = {
            "id": "20261125-020000-vietl", "status": "done",
            "spec": {"name": "minna-50", "title": "Long VIET", "format": "long",
                     "publish": {"targets": ["youtube"], "youtube_account": "viet", "client": str(self.client)}},
            "created": 2.0, "updated": 2.0, "stages": {s: {"status": "done"} for s in lesson_jobs.STAGES},
            "outputs": {"folder": str(lesson_dir), "youtube": "https://youtu.be/VIET_LONG1"}, "error": None,
        }
        self.store.save(short_eng)
        self.store.save(long_viet)
        self.assertEqual(self.runner._backfill_shorts_parent_links(long_viet), [])

        # Permanent error on pending_parent_link stops infinite retries
        short_eng["outputs"]["pending_parent_link"] = {
            "parent_url": "https://youtu.be/ENG_LONG1",
            "parent_name": "minna-50",
            "account": "eng",
            "retry_after": (dt.datetime.now(dt.timezone.utc) - dt.timedelta(minutes=1)).isoformat(),
        }
        self.store.save(short_eng)
        with mock.patch.object(self.runner, "update_published_youtube", side_effect=lesson_jobs.JobError("videoNotFound")):
            self.runner.tick_scheduler(dt.datetime.now(dt.timezone.utc))
        updated_eng = self.store.get(short_eng["id"])
        self.assertNotIn("pending_parent_link", updated_eng["outputs"])
        self.assertIn("videoNotFound", updated_eng["outputs"].get("parent_link_error", ""))


class JobListAndSummary(unittest.TestCase):
    """Reads that stay fast as jobs pile up: lock-free reads, one stage query, filters, summary."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.store = lesson_jobs.Store(Path(self.tmp.name))
        statuses = ["done", "done", "quarantine", "awaiting_approval", "failed", "running", "done", "waiting_quota"]
        for i, status in enumerate(statuses):
            job = new_job(f"j{i}", status)
            job["created"] = 1000.0 + i
            job["spec"] = {"name": f"bai-{i}", "title": f"Bài {i}", "script": "[1] 日本語 // Việt" * 50,
                           "visuals": {"scenes": [1, 2, 3]}, "publish": {"title": f"Bài {i}"}}
            job["stages"]["tts"] = {"status": "done", "input_hash": f"h{i}"}
            self.store.save(job)
            time.sleep(0.002)  # distinct `updated`

    def tearDown(self):
        self.store.db.close()
        self.tmp.cleanup()

    def test_all_matches_get_for_every_job(self):
        everything = self.store.all()
        self.assertEqual([j["id"] for j in everything], [f"j{i}" for i in range(7, -1, -1)])
        for job in everything:
            self.assertEqual(job, self.store.get(job["id"]))
            self.assertEqual(list(job["stages"]), list(lesson_jobs.STAGES))
            self.assertIn("script", job["spec"])

    def test_list_filters_pages_and_lite(self):
        q = self.store.list(["quarantine", "failed"])
        self.assertEqual([j["id"] for j in q], ["j4", "j2"])
        self.assertNotIn("script", q[0]["spec"])
        self.assertNotIn("visuals", q[0]["spec"])
        self.assertEqual(q[0]["spec"]["title"], "Bài 4")
        self.assertEqual(q[0]["stages"]["tts"]["input_hash"], "h4")
        self.assertIn("script", self.store.list(["failed"], lite=False)[0]["spec"])
        page1 = self.store.list(limit=3)
        page2 = self.store.list(limit=3, before=page1[-1]["created"])
        self.assertEqual([j["id"] for j in page1 + page2], ["j7", "j6", "j5", "j4", "j3", "j2"])
        mark = self.store.get("j5")["updated"]
        self.assertEqual({j["id"] for j in self.store.list(since=mark)}, {"j5", "j6", "j7"})
        job = self.store.get("j0")
        job["status"] = "failed"
        self.store.save(job)
        self.assertIn("j0", {j["id"] for j in self.store.list(since=mark)})

    def test_summary(self):
        s = self.store.summary(attention=2, recent=3)
        self.assertEqual(s["total"], 8)
        self.assertEqual(s["counts"], {"done": 3, "quarantine": 1, "awaiting_approval": 1, "failed": 1,
                                       "running": 1, "waiting_quota": 1})
        self.assertEqual([j["id"] for j in s["attention"]], ["j4", "j3"])  # latest update first, capped
        self.assertEqual([j["id"] for j in s["recent"]], ["j7", "j6", "j5"])
        self.assertNotIn("script", s["attention"][0]["spec"])
        self.assertEqual(s["last_updated"], self.store.get("j7")["updated"])

    def test_reads_do_not_wait_for_the_writer_lock(self):
        held = threading.Event()

        def writer_busy():
            with self.store.lock:
                held.set()
                time.sleep(2)

        threading.Thread(target=writer_busy, daemon=True).start()
        held.wait(5)
        t0 = time.monotonic()
        self.assertEqual(len(self.store.all()), 8)
        self.assertEqual(self.store.summary()["total"], 8)
        self.assertIsNotNone(self.store.get("j1"))
        self.assertLess(time.monotonic() - t0, 1.0)

    def test_indexes_exist(self):
        names = {r[0] for r in self.store.db.execute("SELECT name FROM sqlite_master WHERE type='index'")}
        self.assertTrue({"jobs_status_updated", "jobs_created", "jobs_updated"} <= names)

    def test_jobs_query(self):
        q = lesson_jobs.jobs_query
        self.assertEqual(q({"status": ["a,b"], "limit": ["5"], "since": ["12.5"]}),
                         {"lite": True, "statuses": ["a", "b"], "limit": 5, "since": 12.5})
        self.assertEqual(q({"lite": ["0"]}), {"lite": False})
        for bad in ({"limit": ["x"]}, {"limit": ["0"]}, {"before": ["soon"]}, {"page": ["2"]}):
            with self.assertRaises(lesson_jobs.JobError):
                q(bad)

    def test_http_routes(self):
        import http.client
        from http.server import ThreadingHTTPServer

        server = ThreadingHTTPServer(("127.0.0.1", 0), lesson_jobs.make_handler(self.store, types.SimpleNamespace()))
        threading.Thread(target=server.serve_forever, daemon=True).start()

        def get(path):
            conn = http.client.HTTPConnection("127.0.0.1", server.server_address[1], timeout=5)
            conn.request("GET", path)
            resp = conn.getresponse()
            body = json.loads(resp.read())
            conn.close()
            return resp.status, body

        try:
            status, everything = get("/jobs")
            self.assertEqual((status, len(everything)), (200, 8))
            self.assertIn("script", everything[0]["spec"])  # unchanged for older clients
            status, page = get("/jobs?status=quarantine,failed&limit=1")
            self.assertEqual((status, [j["id"] for j in page]), (200, ["j4"]))
            self.assertNotIn("script", page[0]["spec"])
            status, summary = get("/jobs/summary")
            self.assertEqual((status, summary["total"], summary["counts"]["done"]), (200, 8, 3))
            self.assertEqual(get("/jobs?limit=abc")[0], 400)
            self.assertEqual(get("/jobs/j3")[1]["spec"]["visuals"], {"scenes": [1, 2, 3]})
        finally:
            server.shutdown()
            server.server_close()


class PartialUploadTests(unittest.TestCase):
    """The video reached YouTube but a later step (captions, thumbnail, playlist) failed: keep the URL."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.orig_config = paths.CONFIG_PATH
        paths.CONFIG_PATH = self.root / "dashboard_config.json"
        self.store = lesson_jobs.Store(self.root / "jobs")
        self.ledger = lesson_jobs.youtube_quota.Ledger(self.root / "quota.json", limit=10000)
        self.runs: list[str] = []
        self.runner = types.SimpleNamespace(
            store=self.store,
            quota=self.ledger,
            _quota_warned_day=None,
            _quota_warn_lock=threading.Lock(),
            _log=lambda *a, **kw: None,
            _publish_units=lambda job: 2000,
            _publish_cmd=lambda job, dry_run=False: ["publish_youtube.py"],
        )
        self.runner._check_quota_warning = types.MethodType(lesson_jobs.Runner._check_quota_warning, self.runner)

    def tearDown(self):
        paths.CONFIG_PATH = self.orig_config
        self.store.db.close()
        self.tmp.cleanup()

    def _fail_after_upload(self, job, stage, cmd):
        self.runs.append(stage)
        error = lesson_jobs.JobError("publish failed (exit 1): HTTP 403 captions")
        error.output = "QC passed\n\nUploaded: https://youtu.be/VID123abc (unlisted)\nHTTP 403 captions\n"
        raise error

    def _must_not_upload(self, job, stage, cmd):
        raise AssertionError("the video was uploaded again")

    def test_url_is_kept_and_retry_does_not_upload_again(self):
        job = new_job("jp1", "queued_publish")
        job["spec"]["publish"] = {"targets": ["youtube"]}
        self.store.save(job)

        self.runner._run = self._fail_after_upload
        with self.assertRaises(lesson_jobs.JobError):
            lesson_jobs.Runner._publish(self.runner, job)
        saved = self.store.get("jp1")
        self.assertEqual(saved["outputs"]["youtube"], "https://youtu.be/VID123abc")
        self.assertIn("captions", saved["outputs"]["youtube_incomplete"])
        day = lesson_jobs.youtube_quota.pacific_day()
        self.assertEqual(self.ledger.used(day), 2000)  # the units were really used: no refund

        # Retry: the stored URL means the upload is skipped and the job finishes.
        self.runner._run = self._must_not_upload
        lesson_jobs.Runner._publish(self.runner, saved)
        self.assertEqual(self.store.get("jp1")["status"], "done")
        self.assertEqual(self.ledger.used(day), 2000)

    def test_refused_before_upload_refunds_quota(self):
        job = new_job("jp2", "queued_publish")
        job["spec"]["publish"] = {"targets": ["youtube"]}
        self.store.save(job)

        def refuse(job, stage, cmd):
            error = lesson_jobs.JobError("publish failed (exit 1): refusing to upload: QC status is FAILED")
            error.output = "refusing to upload: QC status is FAILED\n"
            raise error

        self.runner._run = refuse
        with self.assertRaises(lesson_jobs.JobError):
            lesson_jobs.Runner._publish(self.runner, job)
        self.assertNotIn("youtube", self.store.get("jp2")["outputs"])
        self.assertEqual(self.ledger.used(lesson_jobs.youtube_quota.pacific_day()), 0)


class AssetDocsSync(unittest.TestCase):
    """GET /assets must be read-only; SKILL.md changes only via POST /assets/sync-docs or `sync-asset-docs`."""

    BLOCK = ("<!-- ASSET_THEMES_START -->\n"
             "  - `apps/intro/public/izumi-vn/`: `izumi_apron`, `izumi_school`.\n"
             "  - `apps/intro/public/backgrounds/`: `Home`, `Hospital`.\n"
             "<!-- ASSET_THEMES_END -->")

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self.tmp.name) / "repo"  # REPO.parent / "IMEJI" (the background fallback) stays absent
        self.skill_md = self.repo / ".claude" / "skills" / "soan-bai-video" / "SKILL.md"
        self.skill_md.parent.mkdir(parents=True)
        self.original = f"# Skill\n\n{self.BLOCK}\n\nphần sau\n"
        self.skill_md.write_text(self.original, encoding="utf-8")
        self._real_repo = paths.REPO
        paths.REPO = self.repo

    def tearDown(self):
        paths.REPO = self._real_repo
        self.tmp.cleanup()

    def _make_assets(self, izumi=("izumi_beach", "izumi_school"), backgrounds=("Beach", "School")):
        pub = self.repo / "apps" / "intro" / "public"
        for name in izumi:
            (pub / "izumi-vn" / name).mkdir(parents=True)
        for name in backgrounds:
            (pub / "backgrounds" / name).mkdir(parents=True)

    def _request(self, method: str, path: str, token: str | None = None, auth: str | None = None):
        import http.client
        from http.server import ThreadingHTTPServer

        server = ThreadingHTTPServer(("127.0.0.1", 0), lesson_jobs.make_handler(None, None, token=token))
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            conn = http.client.HTTPConnection("127.0.0.1", server.server_address[1], timeout=5)
            headers = {"Content-Type": "application/json"}
            if auth:
                headers["Authorization"] = auth
            conn.request(method, path, body=b"{}" if method == "POST" else None, headers=headers)
            resp = conn.getresponse()
            status, data = resp.status, json.loads(resp.read().decode("utf-8"))
            conn.close()
            return status, data
        finally:
            server.shutdown()
            server.server_close()

    def test_get_assets_does_not_touch_the_real_skill_md(self):
        paths.REPO = self._real_repo  # the tracked file of this checkout, with or without asset folders
        real_md = self._real_repo / ".claude" / "skills" / "soan-bai-video" / "SKILL.md"
        before = real_md.read_bytes()
        status, data = self._request("GET", "/assets")
        self.assertEqual(status, 200)
        self.assertNotIn("doc_sync", data)
        self.assertEqual(real_md.read_bytes(), before)

    def test_get_assets_is_read_only_even_with_new_folders(self):
        self._make_assets()
        status, data = self._request("GET", "/assets")
        self.assertEqual(status, 200)
        self.assertEqual(data["izumi"], ["izumi_beach", "izumi_school"])
        self.assertEqual(self.skill_md.read_text(encoding="utf-8"), self.original)

    def test_scan_assets_defaults_to_read_only(self):
        self._make_assets()
        lesson_jobs.scan_assets()
        self.assertEqual(self.skill_md.read_text(encoding="utf-8"), self.original)

    def test_sync_without_asset_folders_keeps_the_block_and_warns(self):
        res = lesson_jobs.scan_assets(sync_md=True)["doc_sync"]
        self.assertFalse(res["updated"])
        self.assertTrue(res["warnings"])
        self.assertEqual(self.skill_md.read_text(encoding="utf-8"), self.original)

    def test_sync_with_only_one_asset_folder_keeps_the_block(self):
        self._make_assets(backgrounds=())
        res = lesson_jobs.scan_assets(sync_md=True)["doc_sync"]
        self.assertFalse(res["updated"])
        self.assertIn("backgrounds", res["warnings"][0])
        self.assertEqual(self.skill_md.read_text(encoding="utf-8"), self.original)

    def test_post_sync_docs_rewrites_the_block(self):
        self._make_assets()
        status, data = self._request("POST", "/assets/sync-docs")
        self.assertEqual(status, 200)
        self.assertTrue(data["doc_sync"]["updated"])
        text = self.skill_md.read_text(encoding="utf-8")
        self.assertIn("`izumi_beach`, `izumi_school`", text)
        self.assertIn("`Beach`, `School`", text)
        self.assertNotIn("izumi_apron", text)
        self.assertTrue(text.startswith("# Skill\n\n<!-- ASSET_THEMES_START -->"))
        self.assertTrue(text.endswith("<!-- ASSET_THEMES_END -->\n\nphần sau\n"))

    def test_post_sync_docs_needs_the_token(self):
        self._make_assets()
        status, _ = self._request("POST", "/assets/sync-docs", token="secret")
        self.assertEqual(status, 401)
        self.assertEqual(self.skill_md.read_text(encoding="utf-8"), self.original)
        status, data = self._request("POST", "/assets/sync-docs", token="secret", auth="Bearer secret")
        self.assertEqual(status, 200)
        self.assertTrue(data["doc_sync"]["updated"])

    def test_cli_sync_asset_docs(self):
        import contextlib
        import io

        self._make_assets()
        with contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(lesson_jobs.main(["sync-asset-docs"]), 0)
        self.assertIn("đã cập nhật", out.getvalue())
        self.assertIn("`izumi_beach`, `izumi_school`", self.skill_md.read_text(encoding="utf-8"))


    def test_cli_entrypoint_runs_as_main(self):
        import subprocess
        out = subprocess.run(
            [sys.executable, str(Path(__file__).resolve().parent / "lesson_jobs.py"), "--help"],
            capture_output=True, text=True, timeout=15,
        )
        self.assertEqual(out.returncode, 0, out.stderr)
        self.assertIn("serve", out.stdout)


class ModuleWiring(unittest.TestCase):
    """`_lesson_jobs` modules import each other directly; no late binding through the `lesson_jobs` facade."""

    def test_no_late_binding_to_facade(self):
        pkg = Path(__file__).resolve().parent / "_lesson_jobs"
        for path in sorted(pkg.glob("*.py")):
            text = path.read_text(encoding="utf-8")
            self.assertNotIn("_mod()", text, path.name)
            self.assertNotIn('sys.modules["lesson_jobs"]', text, path.name)

    def test_paths_patch_reaches_runner(self):
        from unittest import mock
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(paths, "LESSONS", Path(tmp)):
            runner = lesson_jobs.Runner.__new__(lesson_jobs.Runner)
            self.assertEqual(runner._lessons_dir(), Path(tmp))


if __name__ == "__main__":
    unittest.main()
