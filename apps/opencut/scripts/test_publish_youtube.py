import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lesson_jobs
import publish_youtube


class PublishYoutubeTests(unittest.TestCase):
    def test_validate_description_long_and_short(self):
        self.assertTrue(publish_youtube.validate_description(""))
        self.assertTrue(publish_youtube.validate_description("Xin chao", is_short=True))

        short_ok = (
            "Xin chào các bạn.\n\n"
            "――― Giấy phép và ghi công ―――\n"
            "- Nhạc nền: CC BY 3.0\n"
        )
        self.assertEqual(publish_youtube.validate_description(short_ok, is_short=True), [])
        long_errs = publish_youtube.validate_description(short_ok, is_short=False)
        self.assertEqual(len(long_errs), 2)

        long_ok = (
            "Xin chào các bạn.\n\n"
            "Cách học hiệu quả:\n- Đọc to.\n\n"
            "――― Những việc không nên làm ―――\n- Không sao chép.\n\n"
            "――― Giấy phép và ghi công ―――\n- Nhạc nền: CC BY 3.0\n"
        )
        self.assertEqual(publish_youtube.validate_description(long_ok, is_short=False), [])

    def test_chapters_prefers_non_intro_at_zero(self):
        with tempfile.TemporaryDirectory() as td:
            p = Path(td) / "m.markers.json"
            p.write_text(json.dumps([
                {"time": 0.0, "label": "intro"},
                {"time": 0.0, "label": "Mở bài"},
                {"time": 25.0, "label": "Từ vựng"},
                {"time": 50.0, "label": "Ngữ pháp 1"},
            ]), encoding="utf-8")
            ch = publish_youtube.chapters(str(p))
            self.assertEqual(ch[0], (0.0, "Mở bài"))
            self.assertEqual(len(ch), 3)

    def test_lesson_jobs_auto_detects_description_file_and_short(self):
        with tempfile.TemporaryDirectory() as td:
            out = Path(td)
            (out / "minna-99.description.txt").write_text("desc", encoding="utf-8")
            runner = lesson_jobs.Runner.__new__(lesson_jobs.Runner)
            job = {
                "spec": {
                    "name": "minna-99",
                    "title": "Test",
                    "format": "shorts",
                    "publish": {"privacy": "private"},
                },
                "outputs": {"folder": str(out), "final": str(out / "minna-99.final.mp4")},
            }
            cmd = runner._publish_cmd(job, dry_run=True)
            self.assertIn("--description-file", cmd)
            idx = cmd.index("--description-file")
            self.assertEqual(cmd[idx + 1], str(out / "minna-99.description.txt"))
            self.assertIn("--short", cmd)

    def test_lesson_jobs_auto_detects_dot_named_short_assets(self):
        with tempfile.TemporaryDirectory() as td:
            out = Path(td)
            (out / "minna-16.short-1.description.txt").write_text("short desc", encoding="utf-8")
            (out / "minna-16.short-1.thumb.png").write_bytes(b"png")
            runner = lesson_jobs.Runner.__new__(lesson_jobs.Runner)
            job = {
                "spec": {
                    "name": "minna-16-short-1",
                    "title": "Test Short",
                    "format": "shorts",
                    "publish": {"privacy": "private", "playlist": "Minna"},
                },
                "outputs": {"folder": str(out), "final": str(out / "minna-16.short-1.final.mp4")},
            }
            cmd = runner._publish_cmd(job, dry_run=True)
            self.assertEqual(cmd[cmd.index("--description-file") + 1], str(out / "minna-16.short-1.description.txt"))
            self.assertEqual(cmd[cmd.index("--thumbnail") + 1], str(out / "minna-16.short-1.thumb.png"))
            self.assertEqual(runner._publish_units(job), 1750)



    def test_channel_listing_and_full_video_edit(self):
        from unittest import mock
        self.assertEqual(publish_youtube.parse_iso_duration("PT4M09S"), (249, "4:09"))
        self.assertEqual(publish_youtube.parse_iso_duration("PT55S"), (55, "0:55"))

        calls = []

        def fake_api(token, method, path, params, body=None, **kw):
            calls.append((method, path, params, body))
            if path == "/youtube/v3/channels":
                return {"items": [{"id": "UC1", "snippet": {"title": "Izumi JP"},
                                   "contentDetails": {"relatedPlaylists": {"uploads": "UU1"}},
                                   "statistics": {"subscriberCount": "1200", "videoCount": "20", "viewCount": "50000"}}]}
            if path == "/youtube/v3/playlistItems" and method == "GET":
                return {"items": [{"contentDetails": {"videoId": "VID001"}}]}
            if path == "/youtube/v3/videos" and method == "GET":
                return {"items": [{"id": "VID001",
                                   "snippet": {"title": "Bài 16 #Shorts", "description": "Mô tả thiếu", "categoryId": "27"},
                                   "status": {"privacyStatus": "private", "publishAt": "2030-01-01T01:00:00Z"},
                                   "statistics": {"viewCount": "42", "likeCount": "5", "commentCount": "1"},
                                   "contentDetails": {"duration": "PT45S"}}]}
            return {"id": "VID001"}

        with mock.patch.object(publish_youtube, "api", side_effect=fake_api):
            res = publish_youtube.list_channel_videos("tok")
            self.assertEqual(res["channel"]["title"], "Izumi JP")
            self.assertEqual(len(res["videos"]), 1)
            v = res["videos"][0]
            self.assertTrue(v["is_short"])
            self.assertEqual(v["duration"], "0:45")
            self.assertTrue(v["desc_issues"])

            publish_youtube.update_video_full(
                "tok", "VID001", title="Bài 16 Mới #Shorts", description="Mới", tags=["JLPT", "N5"],
                privacy="public", clear_schedule=True,
            )
            put_call = [c for c in calls if c[0] == "PUT" and c[1] == "/youtube/v3/videos"][0]
            self.assertEqual(put_call[3]["snippet"]["title"], "Bài 16 Mới #Shorts")
            self.assertEqual(put_call[3]["status"]["privacyStatus"], "public")
            self.assertNotIn("publishAt", put_call[3]["status"])

            publish_youtube.delete_video("tok", "VID001")
            del_calls = [c for c in calls if c[0] == "DELETE"]
            self.assertEqual(len(del_calls), 1)

    def test_multi_account_tokens_and_publish_cmd(self):
        from unittest import mock
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            legacy = root / "youtube_token.json"
            tdir = root / "youtube_tokens"
            legacy.write_text('{"refresh_token":"rt-viet"}', encoding="utf-8")
            with mock.patch.object(publish_youtube, "TOKEN_PATH", str(legacy)), \
                 mock.patch.object(publish_youtube, "TOKEN_DIR", str(tdir)):
                # 'viet' seamlessly inherits legacy youtube_token.json
                self.assertEqual(publish_youtube.token_path_for("viet"), str(legacy))
                self.assertTrue(publish_youtube.has_token("viet"))
                # 'eng' uses its own dedicated token file
                self.assertEqual(publish_youtube.token_path_for("eng"), str(tdir / "eng.json"))
                self.assertFalse(publish_youtube.has_token("eng"))
                tdir.mkdir()
                (tdir / "eng.json").write_text('{"refresh_token":"rt-eng"}', encoding="utf-8")
                self.assertTrue(publish_youtube.has_token("eng"))

            runner = lesson_jobs.Runner.__new__(lesson_jobs.Runner)
            job = {
                "spec": {
                    "name": "eng-lesson-1",
                    "title": "English Lesson 1",
                    "format": "long",
                    "publish": {"privacy": "private", "youtube_account": "eng"},
                },
                "outputs": {"folder": str(root), "final": str(root / "eng-lesson-1.final.mp4")},
            }
            cmd = runner._publish_cmd(job, dry_run=True)
            self.assertEqual(cmd[cmd.index("--account") + 1], "eng")





if __name__ == "__main__":
    unittest.main()
