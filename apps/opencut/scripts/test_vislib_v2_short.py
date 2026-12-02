"""End-to-end verification tests for vislib 2.0 core upgrades:
1. Audio-First Time-Lock (`timelock.py`: AivisSpeech timeline.json, audio_query mora timing, u01/L001 aliases)
2. Auto-Enrichment (`enrichment.py`: whoosh/pop/ting/chalk SFX, dust_particles, progress_pill, outfit BG)
3. Dual-Aspect & Furigana-aware LayoutSolver (`16:9` & `9:16` `--short` for compare/kaiwa/chalkboard/drills/email/grammar)
4. Live Remotion DOM Bounding-Box & Shorts Safe-Zone Audit (`lesson.ts check --audit-mode --short` -> `layout_report.json`)
"""
from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

REPO = Path(__file__).resolve().parent.parent
if str(REPO) not in sys.path:
    sys.path.insert(0, str(REPO))
if str(REPO / "scripts") not in sys.path:
    sys.path.insert(0, str(REPO / "scripts"))

import lesson_qc  # noqa: E402
import opencut_ptc  # noqa: E402
from scripts.vislib import (  # noqa: E402
    BG,
    AudioManifest,
    Lesson,
    VoiceoverTracker,
    audio_query_duration,
    build_audio_manifest_from_timeline,
    cards,
    chalk,
    chalkboard,
    clean_text_for_tts,
    compare,
    drills,
    email,
    estimate_text_height,
    grammar,
    has_furigana,
    kaiwa,
    mora_timings_from_audio_query,
    moras_from_audio_query,
)


def _create_sample_short_lesson(tmpdir: str) -> tuple[Path, Lesson, Path]:
    """Create a realistic multi-component lesson fixture with AivisSpeech timeline + project.json."""
    ldir = Path(tmpdir) / "demo-short-v2"
    ldir.mkdir(parents=True, exist_ok=True)

    script_lines = [
        "[1] 今日{きょう}はビジネス敬語{けいご}を比{くら}べましょう。 // Hôm nay hãy cùng so sánh kính ngữ công sở.",
        "[1] 普通形{ふつうけい}と謙譲語{けんじょうご}の違{ちが}いを見{み}ます。 // Ta xem sự khác nhau giữa thể thường và khiêm nhường ngữ.",
        "[1] まず基本{きほん}の五{いつ}つの表現{ひょうげん}を確認{かくにん}しましょう。 // Trước tiên hãy kiểm tra 5 cách diễn đạt cơ bản.",
        "[1] 文法{ぶんぽう}の形{かたち}は「お＋動詞{どうし}＋します」です。 // Cấu trúc ngữ pháp là お + Động từ + します.",
        "[1] 相手{あいて}に丁寧{ていねい}な気持{きも}ちを伝{つた}えます。 // Truyền tải sự lịch sự đến đối phương.",
        "[2] 先輩{せんぱい}、明日{あした}の資料{しりょう}をお持ちしました。 // Tiền bối ơi, em mang tài liệu ngày mai tới rồi ạ.",
        "[3] ありがとう！すぐ確認{かくにん}しますね。 // Cảm ơn nhé! Chị sẽ xem ngay đây.",
        "[1] このように会話{かいわ}で自然{しぜん}に使{つか}えます。 // Có thể dùng tự nhiên trong hội thoại như thế này.",
        "[1] 黒板{こくばん}の公式{こうしき}を声{こえ}に出{だ}して読{よ}みましょう。 // Hãy đọc to công thức trên bảng phấn nhé.",
        "[1] 特別{とくべつ}な謙譲語{けんじょうご}も覚{おぼ}えておきましょう。 // Hãy nhớ cả các khiêm nhường ngữ đặc biệt nữa.",
        "[1] では五{いつ}つのドリルで練習{れんしゅう}します。 // Nào cùng luyện tập với 5 câu drill nhé.",
        "[2] 行{い}くは「伺{うかが}う」ですね！ // 行く chuyển thành 伺う đúng không ạ!",
        "[3] 見{み}るは「拝見{はいけん}する」です！ // 見る chuyển thành 拝見する ạ!",
        "[1] 最後{さいご}にビジネスメールの書式{しょしき}を確認{かくにん}します。 // Cuối cùng hãy kiểm tra mẫu email công sở.",
        "[1] 宛名{あてな}と件名{けんめい}と結{むす}びの文{ぶん}が大切です。 // Tên người nhận, tiêu đề và câu kết rất quan trọng.",
        "[1] 署名{しょめい}も忘{わす}れずに書{か}きましょう。 // Đừng quên ghi cả phần chữ ký nữa nhé.",
    ]
    (ldir / "demo-short-v2.script.vi.txt").write_text("\n".join(script_lines) + "\n", encoding="utf-8")

    # Simulate AivisSpeech/textts `<name>.timeline.json` (L001..L016)
    items = []
    subtitles = []
    cursor_ms = 500
    for idx, raw in enumerate(script_lines):
        role = raw[1]
        jp, vi = raw[4:].split(" // ", 1)
        dur_ms = 2600 + (idx % 3) * 400
        start_ms = cursor_ms
        end_ms = cursor_ms + dur_ms
        items.append({"id": f"L{idx + 1:03d}", "role": role, "start_ms": start_ms, "end_ms": end_ms})
        subtitles.append({
            "start": round(start_ms / 1000.0, 3),
            "end": round(end_ms / 1000.0, 3),
            "text": jp,
            "role": role,
            "translation": vi,
        })
        cursor_ms = end_ms + 350

    timeline_path = ldir / "demo-short-v2.timeline.json"
    timeline_path.write_text(
        json.dumps({"duration_ms": cursor_ms, "items": items, "sfx": [], "scenes": [], "bgm": []}, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )

    # Simulate AivisSpeech `/audio_query` mora timing for utterance 1 & 2
    sample_aq = [
        {
            "speedScale": 1.0,
            "prePhonemeLength": 0.1,
            "accent_phrases": [
                {"moras": [{"text": "キョ", "consonant_length": 0.08, "vowel_length": 0.12}, {"text": "ウ", "consonant_length": None, "vowel_length": 0.10}, {"text": "ワ", "consonant_length": 0.05, "vowel_length": 0.10}]},
                {"moras": [{"text": "ケ", "consonant_length": 0.07, "vowel_length": 0.11}, {"text": "イ", "consonant_length": None, "vowel_length": 0.09}, {"text": "ゴ", "consonant_length": 0.06, "vowel_length": 0.12}]},
            ],
        },
        {
            "speedScale": 1.0,
            "prePhonemeLength": 0.08,
            "accent_phrases": [
                {"moras": [{"text": "フ", "consonant_length": 0.06, "vowel_length": 0.10}, {"text": "ツ", "consonant_length": 0.07, "vowel_length": 0.10}]},
                {"moras": [{"text": "ケ", "consonant_length": 0.06, "vowel_length": 0.10}, {"text": "ン", "consonant_length": None, "vowel_length": 0.12}]},
            ],
        },
    ]
    (ldir / "demo-short-v2.audio_queries.json").write_text(json.dumps(sample_aq, ensure_ascii=False), encoding="utf-8")

    # Write minimal project.json compatible with `apps/intro/scripts/lesson.ts`
    project_path = ldir / "demo-short-v2.project.json"
    project_path.write_text(
        json.dumps(
            {
                "version": 1,
                "title": "Demo Shorts V2",
                "canvas": {"width": 1080, "height": 1920, "fps": 30, "background": "#000000"},
                "visuals": [],
                "audio": [{"path": "dummy.mp3", "start": 0.0, "duration": round(cursor_ms / 1000.0, 3)}],
                "subtitles": subtitles,
            },
            ensure_ascii=False,
            indent=2,
        ),
        encoding="utf-8",
    )

    mv = ldir / "make_visuals.py"
    mv.write_text("from scripts.vislib import *\n", encoding="utf-8")
    L = Lesson(str(mv), outfit="izumi_teacher")
    return ldir, L, project_path



_PNG_1PX = (
    b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15\xc4\x89"
    b"\x00\x00\x00\rIDATx\x9cc\xf8\xcf\xc0\xf0\x1f\x00\x05\x00\x01\xff\x89\x99=\x1d\x00\x00\x00\x00IEND\xaeB`\x82"
)


_STAGED_DIRS: set[str] = set()
# Pictures the scene code picks by itself (SpeakerAvatar stickers in BasicScenes.tsx), not named in visuals files.
_CODE_PICTURES = [
    f"avatars/chibi-dialogue/{who}_chibi_{emo}__{emo}__1_1.png"
    for who in ("fumi", "hana")
    for emo in ("neutral_smile", "happy_cheer", "surprised", "thinking")
]


def _stage_placeholder_pictures(test: unittest.TestCase, vis_path: Path) -> list[str]:
    """Sprites, backgrounds and chibi stickers live outside git (on a working machine they sit in
    `apps/intro/public/` through junctions to the asset store). Where the folder of a picture is absent (a fresh
    checkout, CI), write a 1x1 PNG stand-in so the real Remotion DOM audit still runs; folders created here are
    removed when the test ends. An existing folder is never written into: a missing file there stays a real failure."""
    public = REPO / "apps" / "intro" / "public"
    staged: list[str] = []

    def stage(rel: str) -> None:
        dest = public / rel
        if dest.exists():
            return
        missing = dest.parent
        while not missing.parent.exists():
            missing = missing.parent
        if missing.exists():
            if not any(str(p) in _STAGED_DIRS for p in (dest.parent, *dest.parent.parents)):
                return  # a real asset folder: never written into
        else:
            _STAGED_DIRS.add(str(missing))
            test.addCleanup(_STAGED_DIRS.discard, str(missing))
            test.addCleanup(shutil.rmtree, missing, True)
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(_PNG_1PX)
        staged.append(rel)

    def walk(node):
        if isinstance(node, dict):
            for v in node.values():
                walk(v)
        elif isinstance(node, list):
            for v in node:
                walk(v)
        elif isinstance(node, str) and node.lower().endswith((".png", ".webp", ".jpg", ".jpeg")) and "/" in node:
            if not node.startswith(("http://", "https://")):
                stage(node)

    walk(json.loads(vis_path.read_text(encoding="utf-8")))
    for rel in _CODE_PICTURES:
        stage(rel)
    return staged

class TestVislibV2AndShortAudit(unittest.TestCase):
    def test_mora_timings_and_timelock_aliases(self):
        with tempfile.TemporaryDirectory() as tmp:
            ldir, L, _ = _create_sample_short_lesson(tmp)
            self.assertTrue(L.audio.resolved)
            self.assertEqual(len(L.audio), 16)

            # Alias equivalence: u01 <-> L001 <-> cue 0
            u1 = L.audio.utterance("u01")
            l1 = L.audio.utterance("L001")
            c0 = L.audio.utterance(0)
            self.assertEqual(u1.cue, 0)
            self.assertEqual(u1.start_s, l1.start_s)
            self.assertEqual(u1.end_s, c0.end_s)

            # AivisSpeech /audio_query mora timing attached to u01
            self.assertEqual(len(u1.words), 2)
            w2 = L.audio.word("u01", "w02")
            # u01 starts at 0.500s + prePhoneme 0.100s + phrase1 (0.08+0.12+0.10+0.05+0.10 = 0.450s) = 1.050s
            self.assertAlmostEqual(w2.abs_s, 1.05, places=3)

            # Direct moras_from_audio_query helper check
            direct = moras_from_audio_query(
                {"speedScale": 1.0, "prePhonemeLength": 0.1, "accent_phrases": [{"moras": [{"text": "ア", "vowel_length": 0.2}]}]},
                utterance_start_s=2.0,
            )
            self.assertEqual(len(direct), 1)
            self.assertAlmostEqual(direct[0].start_s, 2.1, places=3)
            self.assertAlmostEqual(direct[0].end_s, 2.3, places=3)

            # Manifest export roundtrip
            manifest_out = ldir / "demo-short-v2.audio_manifest.json"
            build_audio_manifest_from_timeline(ldir / "demo-short-v2.timeline.json", L.lines, "demo-short-v2", out_path=manifest_out)
            loaded = AudioManifest.from_audio_manifest(manifest_out)
            self.assertEqual(len(loaded), 16)
            self.assertEqual(loaded.utterance("L003").id, "u03")

            # AivisSpeech /audio_query full duration (pre + moras + pause_mora + post) / speedScale
            aq = {
                "speedScale": 1.0,
                "prePhonemeLength": 0.1,
                "postPhonemeLength": 0.15,
                "accent_phrases": [
                    {
                        "moras": [
                            {"text": "キョ", "consonant_length": 0.08, "vowel_length": 0.12},
                            {"text": "ウ", "consonant_length": None, "vowel_length": 0.10},
                        ],
                        "pause_mora": {"text": "、", "consonant_length": None, "vowel_length": 0.25},
                    },
                    {
                        "moras": [
                            {"text": "ケ", "consonant_length": 0.07, "vowel_length": 0.11},
                            {"text": "イ", "consonant_length": None, "vowel_length": 0.09},
                            {"text": "ゴ", "consonant_length": 0.06, "vowel_length": 0.12},
                        ],
                    },
                ],
            }
            # 0.10 + (0.20 + 0.10) + 0.25 + (0.18 + 0.09 + 0.18) + 0.15 = 1.25s
            self.assertAlmostEqual(audio_query_duration(aq), 1.25, places=3)
            mora_list = mora_timings_from_audio_query(aq, utterance_start_s=1.0)
            self.assertEqual(len(mora_list), 5)
            # "ケ" starts at 1.0 + 0.10 + 0.30 + 0.25 = 1.65s
            self.assertAlmostEqual(mora_list[2].start_s, 1.65, places=3)

            # AudioManifest.from_audio_queries + VoiceoverTracker (<bookmark> & mora substring)
            aq_manifest = AudioManifest.from_audio_queries(
                [aq],
                lines=[{"role": "1", "text": "今日{きょう}、<bookmark mark='key'/>敬語{けいご}", "vi": "Hôm nay, kính ngữ"}],
                lesson="aq-demo",
            )
            tracker = aq_manifest.track("u01")
            self.assertIsInstance(tracker, VoiceoverTracker)
            self.assertAlmostEqual(tracker.duration, 1.25, places=3)
            self.assertGreater(tracker.time_until_bookmark("key"), 0.2)
            self.assertAlmostEqual(tracker.get_remaining_duration(elapsed_s=0.5), 0.75, places=3)
            pt_keigo = tracker.point_at_text("敬語{けいご}")
            self.assertAlmostEqual(pt_keigo.abs_s, 0.65, places=3)

            # Mid-phrase mora lookup: "ゴ" is the 3rd mora of AccentPhrase 2 (0.65 + 0.18 + 0.09 = 0.92s)
            pt_mid = tracker.point_at_text("ゴ")
            self.assertAlmostEqual(pt_mid.abs_s, 0.92, places=3)

            # Pitfall 1 check: strip <bookmark> and both furigana formats before TTS & align long-furigana bookmark by reading_offset
            self.assertEqual(clean_text_for_tts("{承|うけたまわ}<bookmark mark='A'/>りました"), "承りました")
            self.assertEqual(clean_text_for_tts("承{うけたまわ}[[<bookmark mark='B'/>ります]]"), "承ります")

            # parse_lesson_script must strip <bookmark> before sending to textts
            bm_script = ldir / "bm.script.vi.txt"
            bm_script.write_text("[1] {承|うけたまわ}<bookmark mark='A'/>りました。 // Đã tiếp nhận.\n", encoding="utf-8")
            plain_tts, tr_tts, _ = opencut_ptc.parse_lesson_script(bm_script)
            self.assertNotIn("bookmark", plain_tts)
            self.assertNotIn("bookmark", tr_tts)
            self.assertIn("承{うけたまわ}りました。", plain_tts)

            # Single-kanji long-furigana bookmark alignment: 承(うけたまわ = 5 moras) + <bookmark> + ります (3 moras)
            aq_uketa = {
                "speedScale": 1.0,
                "prePhonemeLength": 0.0,
                "postPhonemeLength": 0.0,
                "accent_phrases": [
                    {
                        "moras": [
                            {"text": m, "consonant_length": 0.05, "vowel_length": 0.05}
                            for m in ("ウ", "ケ", "タ", "マ", "ワ", "リ", "マ", "ス")
                        ]
                    }
                ],
            }
            uk_manifest = AudioManifest.from_audio_queries(
                [aq_uketa],
                lines=[{"role": "1", "text": "{承|うけたまわ}<bookmark mark='after_uketa'/>ります", "vi": "Tiếp nhận"}],
            )
            uk_tracker = uk_manifest.track("u01")
            # 5 moras * 0.10s = 0.50s (NOT 1/4 * 0.80s = 0.20s from naive kanji char_offset!)
            self.assertAlmostEqual(uk_tracker.time_of_bookmark("after_uketa"), 0.50, places=2)

    def test_furigana_height_and_dual_aspect_solver_with_enrichment(self):
        # Furigana increases estimated line height (~1.62x vs 1.35x)
        h_plain, _, f_plain = estimate_text_height("食べる", 40, 600)
        h_furi, _, f_furi = estimate_text_height("食{た}べる", 40, 600)
        self.assertFalse(f_plain)
        self.assertTrue(f_furi)
        self.assertTrue(has_furigana("敬語{けいご}"))
        self.assertGreater(h_furi, h_plain * 1.15)

        with tempfile.TemporaryDirectory() as tmp:
            ldir, L, _ = _create_sample_short_lesson(tmp)
            scenes = [
                # 1. Compare with 5 items -> should Auto-Split on 9:16
                L.conv(
                    compare(
                        "普通形{ふつうけい} vs 謙譲語{けんじょうご}",
                        "NG (普通形{ふつうけい})",
                        ["行{い}く", "見{み}る", "聞{き}く", "言{い}う", "渡{わた}す"],
                        "OK (謙譲語{けんじょうご})",
                        ["伺{うかが}う", "拝見{はいけん}する", "伺{うかが}う", "申{もう}す", "お渡{わた}しする"],
                    ),
                    anchor=L.audio.span("u01", "u03"),
                    trigger_line_cut=L.audio.word("u01", "w02"),
                    trigger_red_circle=L.audio.at("u03", 0.2),
                ),
                # 2. Grammar -> pinned_top on 9:16
                L.conv(
                    grammar(
                        "謙譲語{けんじょうご}の形{かたち}",
                        [("お", "接頭語", "sky"), ("動詞{どうし}ます形{けい}", "語幹", "mint"), ("します", "丁寧", "pink")],
                        join="+",
                        result=("お持{も}ちします", "Tôi xin mang giúp"),
                        note="相手{あいて}への配慮{はいりょ}を表{あらわ}します",
                    ),
                    anchor=L.audio.span("u04", "u05"),
                ),
                # 3. Kaiwa -> vertical_stack on 9:16
                L.vn(
                    anchor=L.audio.span("u06", "u08"),
                    sprite="explaining.png",  # bg omitted -> Auto-Enrichment fills bg_for_outfit(outfit)
                    board=kaiwa(
                        "オフィス会話{かいわ}",
                        [
                            ("ふみ", "明日{あした}の資料{しりょう}をお持ちしました。", "Em mang tài liệu ngày mai tới rồi.", "u06"),
                            ("はな", "ありがとう！すぐ確認{かくにん}しますね。", "Cảm ơn nhé! Chị sẽ kiểm tra ngay.", "u07"),
                        ],
                    ),
                ),
                # 4. Chalkboard + Time-Locked chalk ink -> dust_particles + chalk SFX + pinned_top
                L.vn(
                    anchor=L.audio.span("u09", "u10"),
                    bg=BG.CLASS,
                    sprite="pointing.png",
                    board=chalkboard("黒板{こくばん}まとめ", "[[お＋Vます＋します]]", meaning="Khiêm nhường ngữ chuẩn công sở", note="特別形：伺う・拝見する"),
                    ink=chalk(("write", "お持ちします", L.audio.at("u09", 0.2)), ("write", "拝見します", L.audio.at("u10", 0.1))),
                ),
                # 5. Drills with 5 items -> 1-col vertical_stack + Auto-Split on 9:16 + progress_pill + pop/ting SFX
                L.vn(
                    anchor=L.audio.span("u11", "u13"),
                    bg=BG.DESK,
                    sprite="explaining.png",
                    board=drills(
                        "変換{へんかん}ドリル",
                        [
                            ("行{い}く", "伺{うかが}う", "u11", "u12"),
                            ("見{み}る", "拝見{はいけん}する", "u11", "u12"),
                            ("聞{き}く", "伺{うかが}う", "u12", "u13"),
                            ("言{い}う", "申{もう}す", "u12", "u13"),
                            ("食{た}べる", "いただく", "u12", "u13"),
                        ],
                        mode="quiz",
                    ),
                ),
                # 6. Email with 6 body lines + signature + callout -> focus_zoom + Auto-Split on 9:16
                L.conv(
                    email(
                        "ビジネスメール書式{しょしき}",
                        "yamamoto@example.co.jp",
                        "打{う}ち合{あ}わせのご案内{あんない}",
                        [
                            ("A", "株式会社{かぶしきがいしゃ}〇〇 山本様{やまもとさま}", "sky"),
                            ("B", "いつも大変{たいへん}お世話{せわ}になっております。", "mint"),
                            ("C", "資料{しりょう}を添付{てんぷ}いたしました。", "sun"),
                            ("C", "ご確認{かくにん}のほどよろしくお願{ねが}いいたします。", "sun"),
                            ("D", "引{ひ}き続{つづ}きよろしくお願{ねが}いいたします。", "pink"),
                            ("E", "東海電気{とうかいでんき} 小泉{こいずみ}", "sky"),
                        ],
                        signature=["東海電気株式会社 営業部 小泉陽子", "TEL: 03-0000-0000"],
                        focus="subject",
                        callout={"badge": "ポイント", "bad": "見てください", "good": "ご査収ください", "note": "添付ファイルには「ご査収」"},
                    ),
                    anchor=L.audio.span("u14", "u16"),
                ),
            ]

            out_16, out_9 = L.save(scenes, check=True, strict=False, emit_short=True)
            vis16 = json.loads(Path(out_16).read_text(encoding="utf-8"))
            vis9 = json.loads(Path(out_9).read_text(encoding="utf-8"))

            self.assertEqual(vis16["aspect"], "16:9")
            self.assertEqual(vis9["aspect"], "9:16")
            # Long email (6 body lines) auto-splits into 2 scenes on 16:9 so body text stays >= 34 px (6 -> 7 scenes)
            self.assertEqual(len(vis16["scenes"]), 7)
            # Compare (5 items), Drills (5 items), and Email (6 body lines) auto-split on 9:16 -> > 6 scenes
            self.assertGreater(len(vis9["scenes"]), 6)

            # Check Auto-Enrichment on 16:9 scenes
            # Scene 0 (compare): has anchor triggers + pop/ting SFX
            sc0 = vis16["scenes"][0]
            self.assertIn("anchor", sc0)
            self.assertIn("line_cut", sc0["anchor"]["triggers"])
            self.assertIn("red_circle", sc0["anchor"]["triggers"])
            sfx0_kinds = {e["kind"] for e in sc0.get("sfx", [])}
            self.assertTrue({"pop", "ting"}.issubset(sfx0_kinds))

            # Scene 2 (kaiwa): background auto-filled from outfit + whoosh transition
            sc2 = vis16["scenes"][2]
            self.assertEqual(sc2["background"], BG.OFFICE)
            self.assertIn("whoosh", {e["kind"] for e in sc2.get("sfx", [])})

            # Scene 3 (chalkboard + ink): dust_particles overlay + chalk SFX + ink cues resolved relative to u09
            sc3 = vis16["scenes"][3]
            self.assertEqual(sc3["overlay"]["kind"], "dust_particles")
            self.assertIn("chalk", {e["kind"] for e in sc3.get("sfx", [])})
            self.assertAlmostEqual(sc3["ink"][0]["cue"], 0.2, places=2)
            self.assertGreater(sc3["ink"][1]["cue"], 2.0)

            # Scene 4 (drills): progress_pill + pop & ting SFX
            sc4 = vis16["scenes"][4]
            self.assertEqual(sc4["overlay"]["kind"], "progress_pill")
            sfx4_kinds = {e["kind"] for e in sc4.get("sfx", [])}
            self.assertTrue({"pop", "ting"}.issubset(sfx4_kinds))

            # Check 9:16 layout strategies across all 6 fragile components
            strategies_9 = {(s["template"], (s.get("board") or {}).get("style") or ("drills" if (s.get("board") or {}).get("drills") else "kaiwa" if (s.get("board") or {}).get("kaiwa") else None)): s["layout"]["strategy"] for s in vis9["scenes"]}
            self.assertEqual(strategies_9[("compare", None)], "auto_split")
            self.assertEqual(strategies_9[("grammar", None)], "pinned_top")
            self.assertEqual(strategies_9[("vn", "kaiwa")], "vertical_stack")
            self.assertEqual(strategies_9[("vn", "chalkboard")], "pinned_top")
            self.assertEqual(strategies_9[("vn", "drills")], "auto_split")
            self.assertEqual(strategies_9[("email", None)], "focus_zoom")

    def test_live_remotion_dom_audit_short_pass_and_fail(self):
        """Run real `node apps/intro/scripts/lesson.ts check --audit-mode --short` and verify `layout_report.json`."""
        node = os.environ.get("OPENCUT_NODE") or shutil.which("node")
        if not node:
            self.skipTest("Node.js not found on PATH")

        with tempfile.TemporaryDirectory() as tmp:
            ldir, L, project_path = _create_sample_short_lesson(tmp)
            # Clean 9:16 scenario covering compare, grammar, kaiwa, chalkboard, drills, email (all solved by LayoutSolver)
            scenes = [
                L.conv(
                    compare(
                        "敬語{けいご}の比{くら}べ",
                        "NG",
                        ["行{い}く", "見{み}る"],
                        "OK",
                        ["伺{うかが}う", "拝見{はいけん}する"],
                    ),
                    anchor=L.audio.span("u01", "u03"),
                ),
                L.conv(
                    grammar(
                        "謙譲語{けんじょうご}",
                        [("お", "接頭語", "sky"), ("Vます", "語幹", "mint"), ("します", "丁寧", "pink")],
                        result=("お持{も}ちします", "mang giúp"),
                        note="丁寧{ていねい}な表現{ひょうげん}",
                    ),
                    anchor=L.audio.span("u04", "u05"),
                ),
                L.vn(
                    anchor=L.audio.span("u06", "u08"),
                    bg=BG.OFFICE,
                    sprite="explaining.png",
                    board=kaiwa("会話{かいわ}", [("ふみ", "資料{しりょう}をお持ちしました。", "Mang tài liệu.", "u06")]),
                ),
                L.vn(
                    anchor=L.audio.span("u09", "u10"),
                    bg=BG.CLASS,
                    sprite="pointing.png",
                    board=chalkboard("公式{こうしき}", "[[お＋Vます＋します]]", meaning="Khiêm nhường ngữ"),
                ),
                L.vn(
                    anchor=L.audio.span("u11", "u13"),
                    bg=BG.DESK,
                    sprite="explaining.png",
                    board=drills("ドリル", [("行{い}く", "伺{うかが}う", "u11", "u12"), ("見{み}る", "拝見{はいけん}する", "u12", "u13")], mode="quiz"),
                ),
                L.conv(
                    email(
                        "メール書式{しょしき}",
                        "yamamoto@example.co.jp",
                        "打{う}ち合{あ}わせのご案内{あんない}",
                        [("A", "山本様{やまもとさま}", "sky"), ("B", "お世話{せわ}になっております。", "mint")],
                        focus="subject",
                        callout={"badge": "コツ", "bad": "見てください", "good": "ご査収ください"},
                    ),
                    anchor=L.audio.span("u14", "u16"),
                ),
            ]
            # Sprites/backgrounds live outside git: the save-time file check is covered in test_vislib.py.
            with mock.patch("scripts.vislib.guardrails._asset_exists", return_value=True):
                _, short_vis_path = L.save(scenes, check=True, strict=True, emit_short=True)
            report_path = ldir / "layout_report.json"
            _stage_placeholder_pictures(self, Path(short_vis_path))

            cmd = [
                node,
                str(REPO / "apps" / "intro" / "scripts" / "lesson.ts"),
                "check",
                str(short_vis_path),
                str(project_path),
                "--audit-mode",
                "--short",
                "--out",
                str(report_path),
            ]
            res = subprocess.run(cmd, cwd=str(REPO / "apps" / "intro"), capture_output=True, text=True, encoding="utf-8", errors="replace")
            self.assertEqual(res.returncode, 0, f"Expected clean --short DOM audit to PASS:\nSTDOUT:\n{res.stdout}\nSTDERR:\n{res.stderr}")
            self.assertTrue(report_path.exists(), "layout_report.json was not written")

            report = json.loads(report_path.read_text(encoding="utf-8"))
            self.assertEqual(report["aspect"], "9:16")
            self.assertEqual(report["viewport"], {"width": 1080, "height": 1920})
            self.assertTrue(report["summary"]["ok"], f"Unexpected violations: {json.dumps(report['scenes'], ensure_ascii=False)}")
            self.assertEqual(report["summary"]["total_scenes"], 6)
            self.assertEqual(report["summary"]["error_count"], 0)
            # Confirm real DOM elements were measured
            self.assertTrue(all(len(sc["elements"]) > 0 for sc in report["scenes"]))

            # Confirm lesson_qc.dom_layout_data reads layout_report.json cleanly
            qc_dom = lesson_qc.dom_layout_data(report_path)
            self.assertTrue(qc_dom["ok"])
            self.assertEqual(qc_dom["total"], 6)

            # Now test intentional violation: an unsplit 10-card VN board in 9:16 MUST trigger DOM audit failure
            bad_vis = ldir / "bad_9x16.visuals.json"
            bad_scene = L.vn(
                anchor=L.audio.span("u01", "u03"),
                bg=BG.OFFICE,
                sprite="explaining.png",
                board=cards("詰め込みすぎボード", [(f"長{{なが}}い表現{{ひょうげん}}テスト項目{{こうもく}}{i}", f"Giải thích dài số {i}", "📌", "u01") for i in range(1, 10)]),
            )
            bad_vis.write_text(json.dumps({"schema_version": 2, "aspect": "9:16", "scenes": [bad_scene]}, ensure_ascii=False, indent=2), encoding="utf-8")
            _stage_placeholder_pictures(self, bad_vis)
            bad_report_path = ldir / "bad_layout_report.json"
            res_bad = subprocess.run(
                [
                    node,
                    str(REPO / "apps" / "intro" / "scripts" / "lesson.ts"),
                    "check",
                    str(bad_vis),
                    str(project_path),
                    "--audit-mode",
                    "--short",
                    "--out",
                    str(bad_report_path),
                ],
                cwd=str(REPO / "apps" / "intro"),
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
            )
            self.assertNotEqual(res_bad.returncode, 0, f"Expected overcrowded 9:16 scene to FAIL DOM audit:\n{res_bad.stdout}")
            bad_report = json.loads(bad_report_path.read_text(encoding="utf-8"))
            self.assertFalse(bad_report["summary"]["ok"])
            self.assertGreater(bad_report["summary"]["error_count"], 0)
            bad_codes = {v["code"] for sc in bad_report["scenes"] for v in sc["violations"]}
            self.assertTrue(
                bool(bad_codes & {"SHORTS_SAFE_ZONE_VIOLATION", "OVERLAP_COLLISION", "TEXT_CLIPPED"}),
                f"Expected safe-zone/overlap/clipping violation, got {bad_codes}",
            )


if __name__ == "__main__":
    unittest.main()
