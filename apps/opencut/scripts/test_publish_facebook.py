import json
import subprocess
import sys
import tempfile
import unittest
from datetime import datetime, timedelta, timezone
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lesson_jobs
import publish_facebook


class _FakeResponse:
    def __init__(self, payload: dict, status: int = 200):
        self._data = json.dumps(payload).encode("utf-8")
        self.status = status
        self.headers = {"Content-Type": "application/json"}

    def read(self):
        return self._data

    def __enter__(self):
        return self

    def __exit__(self, *args):
        return False


class PublishFacebookTests(unittest.TestCase):
    def test_parse_publish_at_rejects_past_or_too_soon(self):
        soon = (datetime.now(timezone.utc) + timedelta(minutes=3)).isoformat()
        with self.assertRaises(SystemExit):
            publish_facebook.parse_publish_at(soon)

        future = (datetime.now(timezone.utc) + timedelta(hours=2)).isoformat()
        ts = publish_facebook.parse_publish_at(future)
        self.assertIsInstance(ts, int)
        self.assertGreater(ts, int(datetime.now(timezone.utc).timestamp()))

    def test_dry_run_video_and_reel_cli(self):
        with tempfile.TemporaryDirectory() as td:
            td_path = Path(td)
            desc = td_path / "b1.description.txt"
            desc.write_text(
                "Học tiếng Nhật\n\n"
                "Cách học hiệu quả:\n- Đọc to\n\n"
                "――― Những việc không nên làm ―――\n- Không tua\n\n"
                "――― Giấy phép và ghi công ―――\n- CC BY\n",
                encoding="utf-8",
            )
            vid = td_path / "b1.mp4"
            vid.write_bytes(b"fake-mp4")

            res = subprocess.run(
                [
                    sys.executable,
                    str(Path(__file__).resolve().parent / "publish_facebook.py"),
                    str(vid),
                    "--title", "N4 Bài 1",
                    "--description-file", str(desc),
                    "--privacy", "public",
                    "--dry-run",
                ],
                capture_output=True,
                text=True,
                check=True,
            )
            out = json.loads(res.stdout)
            self.assertEqual(out["platform"], "facebook_video")
            self.assertTrue(out["published"])

            res_reel = subprocess.run(
                [
                    sys.executable,
                    str(Path(__file__).resolve().parent / "publish_facebook.py"),
                    str(vid),
                    "--title", "N4 Short 1",
                    "--description-file", str(desc),
                    "--short",
                    "--dry-run",
                ],
                capture_output=True,
                text=True,
                check=True,
            )
            out_reel = json.loads(res_reel.stdout)
            self.assertEqual(out_reel["platform"], "facebook_reel")
            self.assertFalse(out_reel["published"])

    def test_upload_video_resumable_and_thumbnail_mock(self):
        with tempfile.TemporaryDirectory() as td:
            vid = Path(td) / "lesson.mp4"
            vid.write_bytes(b"0123456789abcdef")
            thumb = Path(td) / "thumb.png"
            thumb.write_bytes(b"\x89PNG\r\n\x1a\n")

            calls = []

            def fake_urlopen(req, timeout=180):
                calls.append(req.full_url)
                body = req.data or b""
                if b"upload_phase=start" in body:
                    return _FakeResponse({
                        "upload_session_id": "sess_1",
                        "video_id": "vid_123",
                        "start_offset": "0",
                        "end_offset": "16",
                    })
                if b'name="upload_phase"\r\n\r\ntransfer' in body:
                    return _FakeResponse({"start_offset": "16", "end_offset": "16"})
                if b"upload_phase=finish" in body:
                    return _FakeResponse({"success": True})
                if "/thumbnails" in req.full_url:
                    return _FakeResponse({"success": True})
                raise AssertionError(f"Unexpected call: {req.full_url}")

            with mock.patch("urllib.request.urlopen", side_effect=fake_urlopen):
                vid_id = publish_facebook.upload_video_resumable(
                    "page_99", "tok", str(vid), "Title", "Desc", published=True
                )
                self.assertEqual(vid_id, "vid_123")
                publish_facebook.set_thumbnail(vid_id, "tok", str(thumb))

            self.assertEqual(len(calls), 4)
            self.assertTrue(calls[-1].endswith("/vid_123/thumbnails"))

    def test_upload_caption_uses_octet_stream_and_locale_filename(self):
        with tempfile.TemporaryDirectory() as td:
            srt = Path(td) / "lesson.srt"
            srt.write_text("1\n00:00:00,000 --> 00:00:01,000\nこんにちは\n", encoding="utf-8")
            captured = []

            def fake_urlopen(req, timeout=180):
                captured.append(req)
                return _FakeResponse({"success": True})

            with mock.patch("urllib.request.urlopen", side_effect=fake_urlopen):
                publish_facebook.upload_caption("vid_123", "tok", str(srt), locale="ja_JP")

            self.assertEqual(len(captured), 1)
            req = captured[0]
            self.assertTrue(req.full_url.endswith("/vid_123/captions"))
            body = req.data
            self.assertIn(b'filename="lesson.ja_JP.srt"', body)
            self.assertIn(b"Content-Type: application/octet-stream", body)
            self.assertNotIn(b"application/x-subrip", body)
            self.assertIn("こんにちは".encode("utf-8"), body)

    def test_upload_reel_mock(self):
        with tempfile.TemporaryDirectory() as td:
            vid = Path(td) / "short.mp4"
            vid.write_bytes(b"reel-bytes")

            calls = []

            def fake_urlopen(req, timeout=180):
                calls.append(req.full_url)
                body = req.data or b""
                if b"upload_phase=start" in body:
                    return _FakeResponse({
                        "video_id": "reel_456",
                        "upload_url": "https://rupload.facebook.com/video-upload/v21.0/reel_456",
                    })
                if "rupload.facebook.com" in req.full_url:
                    return _FakeResponse({"success": True})
                if b"upload_phase=finish" in body:
                    self.assertIn(b"video_state=SCHEDULED", body)
                    return _FakeResponse({"success": True})
                raise AssertionError(f"Unexpected call: {req.full_url}")

            with mock.patch("urllib.request.urlopen", side_effect=fake_urlopen):
                vid_id = publish_facebook.upload_reel(
                    "page_99", "tok", str(vid), "Reel Desc",
                    published=False, scheduled_publish_time=1800000000
                )
                self.assertEqual(vid_id, "reel_456")
            self.assertEqual(len(calls), 3)

    def test_lesson_jobs_facebook_cmd_and_multi_target_publish(self):
        with tempfile.TemporaryDirectory() as td:
            out = Path(td)
            (out / "minna-99.description.txt").write_text("desc", encoding="utf-8")
            (out / "minna-99.thumb.png").write_bytes(b"png")
            creds = out / "fb.json"
            creds.write_text('{"page_id":"1","access_token":"t"}', encoding="utf-8")

            runner = lesson_jobs.Runner.__new__(lesson_jobs.Runner)
            runner.store = mock.MagicMock()
            runner.quota = mock.MagicMock()
            runner.quota.limit = 10000
            runner.quota.used.return_value = 0
            runner.quota.spend.return_value = True
            runner._quota_warn_lock = mock.MagicMock()
            runner._quota_warned_day = None
            runner._log = mock.MagicMock()

            job = {
                "id": "job1",
                "spec": {
                    "name": "minna-99",
                    "title": "Test FB",
                    "format": "shorts",
                    "publish": {
                        "privacy": "public",
                        "targets": ["youtube", "facebook"],
                        "facebook_credentials": str(creds),
                    },
                },
                "outputs": {"folder": str(out), "final": str(out / "minna-99.final.mp4")},
            }
            cmd = runner._facebook_publish_cmd(job, dry_run=True)
            self.assertIn("publish_facebook.py", cmd[1])
            self.assertIn("--short", cmd)
            self.assertIn("--credentials", cmd)
            self.assertIn("--thumbnail", cmd)

            ran_scripts = []

            def fake_run(j, stage, c):
                ran_scripts.append(Path(c[1]).name)
                if "youtube" in c[1]:
                    return "Uploaded: https://youtu.be/yt123"
                return "Uploaded Facebook Reel: https://www.facebook.com/reel/fb456"

            runner._run = fake_run
            with mock.patch("_lesson_jobs.runner.resolve_quota_warn_pct", return_value=80):
                runner._publish(job)

            self.assertEqual(ran_scripts, ["publish_youtube.py", "publish_facebook.py"])
            self.assertEqual(job["outputs"]["youtube"], "https://youtu.be/yt123")
            self.assertEqual(job["outputs"]["facebook"], "https://www.facebook.com/reel/fb456")
            self.assertEqual(job["status"], "done")

            # Idempotent retry: if youtube already succeeded, skip youtube and only run facebook
            ran_scripts.clear()
            runner.quota.spend.reset_mock()
            job["outputs"].pop("facebook")
            job["status"] = "publishing"
            runner._publish(job)
            self.assertEqual(ran_scripts, ["publish_facebook.py"])
            runner.quota.spend.assert_not_called()

    def test_resolve_publish_targets(self):
        self.assertEqual(lesson_jobs.resolve_publish_targets("facebook,youtube,facebook"), ["facebook", "youtube"])
        self.assertEqual(lesson_jobs.resolve_publish_targets(["invalid"]), ["youtube"])

    def test_verify_page_token_mock(self):
        with mock.patch("urllib.request.urlopen", return_value=_FakeResponse({"id": "123", "name": "Izumi Page"})):
            res = publish_facebook.verify_page_token("123", "tok")
            self.assertEqual(res, {"ok": True, "id": "123", "name": "Izumi Page"})

    def test_format_facebook_caption_long_and_empty_short(self):
        yt_desc = (
            "【Minna no Nihongo】第14課 て形\n\n"
            "Xin chào các bạn.\n\n"
            "Cách học hiệu quả:\n- Đọc to.\n\n"
            "Dự án: OpenCut IMEJI.\n"
            "Nếu bạn thấy bài học hữu ích, hãy đăng ký kênh để xem các bài tiếp theo nhé.\n\n"
            "――― Những việc không nên làm ―――\n- Không tua.\n\n"
            "――― Giấy phép và ghi công ―――\n- CC BY\n"
        )
        fb_long = publish_facebook.format_facebook_caption(
            "第14課 て形", yt_desc, is_short=False, chapter_list=[(0.0, "Mở bài"), (60.0, "Ngữ pháp"), (120.0, "outro")]
        )
        self.assertIn("🇯🇵 第14課 て形", fb_long)
        self.assertIn("💡 Mẹo học nhanh:", fb_long)
        self.assertIn("⏱ Nội dung bài học:", fb_long)
        self.assertNotIn("outro", fb_long.lower())
        self.assertNotIn("Giấy phép và ghi công", fb_long)
        self.assertNotIn("đăng ký kênh", fb_long)
        self.assertIn("#MinnaNoNihongo", fb_long)

        fb_short = publish_facebook.format_facebook_caption("〜てもいいですか #Shorts", "", is_short=True)
        self.assertIn("⚡ 〜てもいいですか #Shorts", fb_short)
        self.assertIn("#ReelsTiengNhat", fb_short)

    def test_comment_youtube_link_mock(self):
        with mock.patch("urllib.request.urlopen", return_value=_FakeResponse({"id": "c_1"})) as m:
            publish_facebook.comment_youtube_link("vid_1", "tok", "https://youtu.be/abc")
            self.assertTrue(m.called)
            req = m.call_args[0][0]
            self.assertIn("/vid_1/comments", req.full_url)
            self.assertIn(b"youtu.be", req.data)

    def test_approve_publish_done_backfill_facebook(self):
        with tempfile.TemporaryDirectory() as td:
            out = Path(td)
            final = out / "b1.final.mp4"
            final.write_bytes(b"mp4")
            creds = out / "fb.json"
            creds.write_text('{"page_id":"1","access_token":"t"}', encoding="utf-8")

            job = {
                "id": "job_done",
                "status": "done",
                "spec": {
                    "name": "b1",
                    "title": "Bài 1",
                    "publish": {"privacy": "public", "publish_at": "2025-01-01T00:00:00+07:00"},
                },
                "outputs": {"folder": str(out), "final": str(final), "youtube": "https://youtu.be/abc"},
            }
            runner = lesson_jobs.Runner.__new__(lesson_jobs.Runner)
            runner.store = mock.MagicMock()
            runner.store.get.return_value = job
            runner.queue = mock.MagicMock()

            res = runner.approve_publish("job_done", {"targets": ["facebook"], "facebook_credentials": str(creds)})
            self.assertEqual(res["status"], "queued_publish")
            self.assertNotIn("publish_at", res["spec"]["publish"])
            runner.queue.put.assert_called_once_with(("publish", "job_done"))

            # Keep future publish_at so Facebook schedules at the same time as YouTube
            future_iso = (datetime.now(timezone.utc) + timedelta(days=2)).isoformat()
            job["status"] = "done"
            job["spec"]["publish"]["publish_at"] = future_iso
            res2 = runner.approve_publish("job_done", {"targets": ["facebook"], "facebook_credentials": str(creds)})
            self.assertEqual(res2["spec"]["publish"]["publish_at"], future_iso)

            # Reject backfill if targets includes youtube
            job["status"] = "done"
            with self.assertRaises(lesson_jobs.JobError):
                runner.approve_publish("job_done", {"targets": ["youtube", "facebook"], "facebook_credentials": str(creds)})



    def test_facebook_caption_strips_option_a_series_headers(self):
        for hdr in (
            "【TRY! N2】Bài 7 (61–65) | Ngữ pháp N2: 〜一方で",
            "【Tiếng Nhật thương mại】Chương 3 ① | Cách viết thư đề nghị (依頼状)",
        ):
            cap = publish_facebook.format_facebook_caption(hdr, f"{hdr}\n\nNội dung bài học chính.", is_short=False)
            self.assertIn("Nội dung bài học chính.", cap)
            self.assertEqual(cap.count(hdr), 1)


if __name__ == "__main__":
    unittest.main()
