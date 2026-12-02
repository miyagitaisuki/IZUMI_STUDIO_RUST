"""Unit tests for the OpenCut Visual Component Library (`scripts/vislib`) and `opencut_ptc` integration."""
import json
import os
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

REPO = Path(__file__).resolve().parent.parent
if str(REPO) not in sys.path:
    sys.path.insert(0, str(REPO))
if str(REPO / "scripts") not in sys.path:
    sys.path.insert(0, str(REPO / "scripts"))

import opencut_ptc  # noqa: E402
from scripts.vislib import (  # noqa: E402
    ACCENT,
    BG,
    CAMERA,
    CHARACTER_ART,
    MOCKUPS,
    OUTFITS,
    OUTFIT_DEFAULT_BG,
    OVERLAY,
    THUMBS,
    Lesson,
    bg_for_outfit,
    cards,
    chalk,
    chalkboard,
    chart,
    check_script_lines,
    compare,
    doc,
    drills,
    email,
    grammar,
    image_scene,
    kaiwa,
    short,
    title_card,
    validate_visuals,
)
from scripts.vislib.__main__ import main as vislib_cli  # noqa: E402



def _media_on_disk():
    """Sprites/backgrounds/B-roll live outside git: treat every referenced file as present.
    The missing-file check itself is covered by test_guardrail_reports_missing_asset_files."""
    return mock.patch("scripts.vislib.guardrails._asset_exists", return_value=True)


class TestVislib(unittest.TestCase):
    def _make_lesson(self, tmpdir, outfit="izumi_casual"):
        ldir = Path(tmpdir) / "demo-lesson"
        ldir.mkdir()
        script = ldir / "demo-lesson.script.vi.txt"
        lines = [
            "[1] みなさん、こんにちは。 // Xin chào các bạn.",
            "[2] せんせい、質問{しつもん}があります。 // Thưa cô, em có câu hỏi.",
            "[3] わあ、すごいですね！ // Ôi, tuyệt vời quá!",
            "[1] 今日{きょう}はこれを勉強{べんきょう}します。 // Hôm nay chúng ta học mẫu này.",
        ]
        script.write_text("\n".join(lines) + "\n", encoding="utf-8")
        mv = ldir / "make_visuals.py"
        mv.write_text("from scripts.vislib import *\n", encoding="utf-8")
        return ldir, Lesson(str(mv), outfit=outfit)

    def test_outfit_intro_outro_and_builders(self):
        with _media_on_disk(), tempfile.TemporaryDirectory() as tmp:
            ldir, L = self._make_lesson(tmp, outfit="izumi_casual")
            self.assertIn("izumi_casual", L.izumi)
            intro = L.intro("Bài demo", "N5 文法", "こんにちは", "Xin chào", save=True)
            outro = L.outro("Tạm biệt", "復習", "またね", "Hẹn gặp lại", save=True)
            self.assertEqual(intro["sprite"], "izumi-vn/izumi_casual/O01_wave.png")
            self.assertEqual(outro["sprite"], "izumi-vn/izumi_casual/O01_cheer.png")
            self.assertTrue((ldir / "demo-lesson.intro.json").exists())
            self.assertTrue((ldir / "demo-lesson.outro.json").exists())

            scenes = [
                L.vn(
                    0, 2, BG.OFFICE, "explaining.png",
                    board=cards("Điểm chính", [("早{はや}く書{か}く", "viết nhanh", "⏰", 1)]),
                    danmaku={0: ("準備{じゅんび}", "chuẩn bị")},
                    bubbles={1: ("質問{しつもん}", "câu hỏi")},
                    camera=CAMERA.ZOOM_IN,
                ),
                L.vn(2, 3, BG.CLASS, "pointing.png", board=chalkboard("Mẫu", "[[Vて]] います")),
                L.vn(0, 1, BG.LIBRARY, "explaining.png", board=kaiwa("Kaiwa", [("ふみ", "はい", "Vâng", 1)])),
                L.vn(0, 1, BG.DESK, "explaining.png", board=drills("Drill", [("読{よ}む", "読{よ}んでいます", 1)])),
                L.vn(
                    0, 1, BG.MEETING, "pointing.png",
                    board=doc("議事録", [("to", "各位")], [("to", "đối tượng", 1)], stamps=["承認"]),
                ),
                L.conv(compare("So sánh", "Trái", ["A"], "Phải", ["B"]), 0, 1),
                L.conv(email("Email", "a@b.jp", "件名", [("A", "本文", "sky")]), 1, 2),
                L.conv(grammar("Cấu trúc", [("N", "danh từ", "sky"), ("V", "động từ", "mint")]), 2, 3),
                L.conv(chart("Tỉ lệ", [("A", 60, "sky"), ("B", 40, "mint")], kind="donut"), 2, 3),
                L.conv(title_card("Mục 1", subtitle="Ngữ pháp"), 0, 0),
                L.conv(image_scene("Ảnh", [(BG.OFFICE, "Văn phòng")]), 0, 0),
                L.dialogue(1, 2, background=BG.CAFE_BG),
                L.practice(2, 3, "Chọn đúng?", ["A", "B"], 0, "Giải thích"),
            ]
            L.save(scenes, check=True, strict=True)
            self.assertTrue((ldir / "demo-lesson.visuals.json").exists())
            cue = short(
                L, (0, 0),
                dict(cue=1, title="Ngữ pháp", parts=[("A", "a", "sky"), ("B", "b", "mint")]),
                [("例文", "ví dụ", 2)],
            )
            self.assertEqual(cue, 1)
            self.assertTrue((ldir / "demo-lesson.short.visuals.json").exists())

    def test_guardrails_catch_errors_and_warnings(self):
        with self.assertRaises(ValueError):
            chalk(("write", "A → B", 0.5))
        with self.assertRaises(ValueError):
            chalk(("write", "① Quan trọng", 0.5))
        with tempfile.TemporaryDirectory() as tmp:
            _, L = self._make_lesson(tmp)
            bad = [
                L.vn(0, 0, BG.OFFICE, "explaining.png", board=doc("Doc", [("a", "line")], [("missing_id", "lbl", 0)])),
                L.conv(compare("Cmp", "L", ["1", "2", "3", "4"], "R", ["a"]), 0, 0),
            ]
            errs, warns = L.check(bad, strict=False, check_assets=False)
            self.assertTrue(any("not found" in e for e in errs))
            self.assertTrue(any("prefer board.style 'cards'" in w for w in warns))
            with self.assertRaises(ValueError):
                L.save(bad, check=True, strict=True)

    def test_cli_init_and_check(self):
        with tempfile.TemporaryDirectory() as tmp:
            rc = vislib_cli(["init", "bai-moi", "--outfit", "izumi_school", "--lessons-dir", tmp, "--title", "Bài mới"])
            self.assertEqual(rc, 0)
            mv = Path(tmp) / "bai-moi" / "make_visuals.py"
            self.assertTrue(mv.exists())
            self.assertIn("izumi_school", mv.read_text(encoding="utf-8"))

            vjson = Path(tmp) / "bai-moi" / "bai-moi.visuals.json"
            vjson.write_text(json.dumps({"scenes": [{"template": "title", "cue": 0, "title": "Test"}]}), encoding="utf-8")
            self.assertEqual(vislib_cli(["check", str(vjson)]), 0)

    def test_opencut_ptc_check_vislib_submission(self):
        with tempfile.TemporaryDirectory() as tmp:
            d = Path(tmp)
            r_missing = opencut_ptc.check_vislib_submission(d, strict=False)
            self.assertFalse(r_missing["ok"])
            with self.assertRaises(opencut_ptc.PtcError):
                opencut_ptc.check_vislib_submission(d, strict=True)

            vjson = d / "x.visuals.json"
            vjson.write_text("{}", encoding="utf-8")
            time.sleep(0.02)
            mv = d / "make_visuals.py"
            mv.write_text("from scripts.vislib import *\n", encoding="utf-8")
            # Set vjson mtime explicitly older by 5 seconds to test stale detection
            old_t = mv.stat().st_mtime - 5.0
            os.utime(vjson, (old_t, old_t))
            r_stale = opencut_ptc.check_vislib_submission(d, vjson, strict=True)
            self.assertTrue(r_stale["ok"])
            self.assertTrue(r_stale["stale"])

    def test_invalid_outfit_raises(self):
        self.assertIn("izumi_teacher", OUTFITS)
        for o in OUTFITS:
            self.assertIn(o, OUTFIT_DEFAULT_BG)
            self.assertTrue(bg_for_outfit(o).startswith("scenes/background/"))
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(ValueError):
                self._make_lesson(tmp, outfit="izumi_nonexistent")

    def test_bg_for_outfit_and_script_length_warnings(self):
        with tempfile.TemporaryDirectory() as tmp:
            ldir = Path(tmp) / "long-lesson"
            ldir.mkdir()
            long_vi = "A" * 90
            long_jp = "あ" * 55
            (ldir / "long-lesson.script.vi.txt").write_text(
                f"[1] {long_jp} // {long_vi}\n[2] いいえ。 // Không.\n",
                encoding="utf-8",
            )
            mv = ldir / "make_visuals.py"
            mv.write_text("from scripts.vislib import *\n", encoding="utf-8")
            L = Lesson(str(mv), outfit="izumi_doctor", warn_script=False)
            self.assertEqual(L.default_bg, BG.CLINIC)
            issues = L.check_script(print_warnings=False)
            self.assertEqual(len(issues), 2)
            self.assertEqual({x[1] for x in issues}, {"text", "vi"})

            # CLI check against whole lesson directory
            vjson = ldir / "long-lesson.visuals.json"
            vjson.write_text(json.dumps({"scenes": [{"template": "title", "cue": 0, "title": "OK"}]}), encoding="utf-8")
            self.assertEqual(vislib_cli(["check", str(ldir)]), 0)
            self.assertEqual(len(check_script_lines([{"text": "短い", "vi": "Ngắn"}])), 0)

    def test_new_accents_overlays_and_thumbs_validate(self):
        with _media_on_disk(), tempfile.TemporaryDirectory() as tmp:
            ldir, L = self._make_lesson(tmp, outfit="izumi_casual")
            scenes = [
                L.vn(0, 1, BG.OFFICE, "explaining.png", accent=ACCENT.BADGE_AHA, overlay=OVERLAY.CAMERA_VIEWFINDER),
                L.vn(1, 2, BG.CLASS, "pointing.png", accent=ACCENT.CONFETTI_BURST, overlay=OVERLAY.MAGICAL_TRANSITION),
                L.vn(2, 3, BG.DESK, "pointing.png", accent=ACCENT.TIMER_RING, overlay=OVERLAY.GRID_NOTEBOOK),
                L.vn(3, 3, BG.CAFE_BG, "smile.png", accent=ACCENT.ARROW_HANDDRAWN_BLUE, overlay=OVERLAY.WASHI_PAPER),
            ]
            out_path = L.save(scenes, check=True, strict=True)
            self.assertTrue(Path(out_path).exists())
            self.assertEqual(THUMBS["izumi_surprise"], "izumi-thumbs/izumi_surprise.png")
            self.assertEqual(ACCENT.COUNTDOWN_5S, "countdown_5s")
            self.assertEqual(ACCENT.SUBSCRIBE_CTA_VI, "subscribe_cta_vi")
            self.assertEqual(ACCENT.WATER_RIPPLE_LOOP, "water_ripple_loop")
            self.assertEqual(BG.GRADIENT_SOFT, "video/loops/16x9/loop_gradient_soft.mp4")
            self.assertEqual(BG.OFFICE_TYPING, "video/broll/16x9/broll_office_typing.mp4")
            self.assertEqual(MOCKUPS["email_app"], "illustrations/mockups/mockup_email_app.png")
            self.assertEqual(CHARACTER_ART["izumi_fullbody"], "illustrations/character_art/izumi_fullbody.png")
            self.assertEqual(CHARACTER_ART["trio_festival"], "illustrations/character_art/trio_festival.jpg")
            self.assertEqual(len(CHARACTER_ART), 11)

    def test_short_cast_sprite_and_bare_lesson_number_check(self):
        issues_bad = check_script_lines([{"text": "四{よん}課{か}と八課を復習{ふくしゅう}します。", "vi": "Ôn tập bài 4 và bài 8."}])
        self.assertTrue(any("よっか/ようか" in m for *_, m in issues_bad))
        self.assertEqual(check_script_lines([{"text": "第{だい}4課{か}と第{だい}8課{か}です。", "vi": "Là bài 4 và bài 8."}]), [])

        with tempfile.TemporaryDirectory() as tmp:
            ldir = Path(tmp) / "short-cast"
            ldir.mkdir()
            (ldir / "short-cast.script.vi.txt").write_text(
                "[1] 今日は第4課です。 // Hôm nay là bài 4.\n"
                "[2] えっ、本当ですか？ // Ủa, thật ạ?\n"
                "[3] わかりました！ // Em hiểu rồi!\n"
                "[1] 文法を勉強します。 // Cùng học ngữ pháp nhé.\n",
                encoding="utf-8",
            )
            mv = ldir / "make_visuals.py"
            mv.write_text("from scripts.vislib import *\n", encoding="utf-8")
            L = Lesson(str(mv), outfit="izumi_teacher", warn_script=False)
            short(
                L,
                (0, 2),
                dict(cue=3, title="テスト", parts=[("A", "X", "pink"), ("B", "Y", "sky")]),
                [("例文", "ví dụ", 3)],
            )
            sp = json.loads((ldir / "short-cast.short.visuals.json").read_text(encoding="utf-8"))
            vn_lines = sp["vn"][0]["lines"]
            self.assertNotIn("sprite", vn_lines[0])
            self.assertEqual(vn_lines[1]["sprite"], "cast/fumi/fumi_office/O01_surprised.png")
            self.assertEqual(vn_lines[2]["sprite"], "cast/hana/hana_office/O01_happy.png")

            conv_cast = L.conv(title_card("第4課", subtitle="テスト"), 0, 2)
            self.assertEqual(len(conv_cast["lineSprites"]), 3)
            self.assertIn("izumi_teacher", conv_cast["lineSprites"][0])
            self.assertEqual(conv_cast["lineSprites"][1], "cast/fumi/fumi_office/O01_surprised.png")
            self.assertEqual(conv_cast["lineSprites"][2], "cast/hana/hana_office/O01_happy.png")
            conv_izumi_only = L.conv(title_card("第4課"), 3, 3)
            self.assertNotIn("lineSprites", conv_izumi_only)

    def test_video_light_overlays_and_matsuri_broll(self):
        # The .mp4 files live outside git: check the preset wiring and the credits entry instead.
        self.assertEqual(BG.MATSURI_SUNSET, "video/broll/16x9/broll_matsuri_sunset.mp4")
        credits = (REPO / "assets" / "video" / "CREDITS.md").read_text(encoding="utf-8")
        self.assertIn("broll_matsuri_sunset", credits)
        for preset in (
            OVERLAY.MAGICAL_TRANSITION,
            OVERLAY.GRID_NOTEBOOK,
            OVERLAY.WASHI_PAPER,
        ):
            errs, _ = validate_visuals(
                {"scenes": [{"template": "title", "cue": 0, "title": "Test", "overlay": preset}]},
                cue_count=1,
                check_assets=False,
            )
            self.assertEqual(errs, [], f"overlay {preset} failed: {errs}")

    def test_guardrail_reports_missing_asset_files(self):
        with tempfile.TemporaryDirectory() as pub:
            os.makedirs(os.path.join(pub, "izumi-vn", "izumi_casual"))
            open(os.path.join(pub, "izumi-vn", "izumi_casual", "O01_smile.png"), "wb").close()
            scene = {"template": "vn", "cue": 0, "background": "backgrounds/none.webp",
                     "lines": [{"who": "Izumi", "text": "こんにちは"}]}
            ok, _ = validate_visuals({"scenes": [dict(scene, sprite="izumi-vn/izumi_casual/O01_smile.png")]},
                                     cue_count=1, public_dir=pub)
            self.assertFalse(any("sprite not found" in e for e in ok))
            bad, _ = validate_visuals({"scenes": [dict(scene, sprite="izumi-vn/izumi_casual/O01_missing.png")]},
                                      cue_count=1, public_dir=pub)
            self.assertTrue(any("sprite not found: izumi-vn/izumi_casual/O01_missing.png" in e for e in bad))

    def test_screen_explanations_are_vietnamese(self):
        from scripts.vislib.guardrails import is_vietnamese, japanese_outside_quotes

        self.assertFalse(japanese_outside_quotes("Trước 「ことがあります」 dùng thể 「た{た}」"))
        self.assertTrue(japanese_outside_quotes("「ことがあります」の前{まえ}はた形{けい}"))
        self.assertTrue(japanese_outside_quotes("社内文書"))
        self.assertTrue(is_vietnamese("Mẫu 「Vたことがあります」"))
        self.assertFalse(is_vietnamese("Vた ことがあります"))

        def warns(scene):
            _, warnings = validate_visuals({"scenes": [scene]}, cue_count=1, check_assets=False)
            return [w for w in warnings if "should be Vietnamese" in w]

        quiz = {"template": "practice", "cue": 0, "title": "Trắc nghiệm", "question": "富士山に（　）ことがあります。",
                "options": ["登った", "登る"], "answer": 0, "explain": "「ことがあります」の前はた形です。"}
        self.assertEqual(len(warns(quiz)), 1)
        self.assertEqual(warns(dict(quiz, explain="Trước 「ことがあります」 dùng thể 「た」.")), [])
        long_title = {"template": "title", "cue": 0, "title": "Kể về điều mình đã từng trải qua"}
        _, warnings = validate_visuals({"scenes": [long_title]}, cue_count=1, check_assets=False)
        self.assertEqual(warnings, [])

    def test_effect_ceilings(self):
        from scripts.vislib.effects_menu import ceiling_warnings

        ok = [
            {"main_component": "vn", "overlay": ["progress_pill", "dust_particles", "sfx:ting"]},
            {"main_component": "grammar", "overlay": "grid_notebook"},
        ]
        self.assertEqual(ceiling_warnings(ok), [])
        bad = [
            {"main_component": "vn", "overlay": ["god_ray", "dust_particles"]},
            {"main_component": "compare", "overlay": ["dust_particles"]},
            {"main_component": "kaiwa", "overlay": ["grid_notebook"]},
        ]
        warnings = ceiling_warnings(bad)
        self.assertEqual(len(warnings), 3, warnings)
        self.assertIn("cảnh 1", warnings[0])
        self.assertIn("dust_particles", warnings[1])
        self.assertIn("grid_notebook", warnings[2])


if __name__ == "__main__":
    unittest.main()
