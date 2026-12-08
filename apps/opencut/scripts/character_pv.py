#!/usr/bin/env python3
"""Builder and audio-mix orchestrator for the 3-Character Visual Novel Channel PV (stdlib only).

  python scripts/character_pv.py prepare   # builds pv.{vi,en}.json & thumb.{vi,en}.json (resolving available IMEJI assets)
  python scripts/character_pv.py render    # renders thumb.{vi,en}.png + final.{vi,en}.mp4 and mixes BGM/SFX (-16 LUFS, TP < -1.0 dBFS)
"""
from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import izumi_bin  # noqa: E402

REPO = Path(__file__).resolve().parent.parent
PUBLIC_DIR = REPO / "apps" / "intro" / "public"
OUT_DIR = REPO / "lessons" / "channel-intro-vn"
BGM_FILE = REPO / "assets" / "audio" / "bgm" / "lyria_upbeat_school_lively.mp3"


def pick_public(*candidates: str) -> str:
    """Return the first candidate path that exists under apps/intro/public/."""
    for rel in candidates:
        if (PUBLIC_DIR / rel).exists():
            return rel
    return candidates[-1]


def build_pv_props(locale: str, cues: list[dict], duration: float) -> dict:
    fumi_casual_neutral = pick_public("fumi-vn/fumi_casual/O01_neutral.png", "fumi-vn/fumi_office/O01_neutral.png")
    fumi_casual_happy = pick_public("fumi-vn/fumi_casual/O01_happy.png", fumi_casual_neutral)
    hana_casual_happy = pick_public("hana-vn/hana_casual/O01_happy.png", "hana-vn/hana_office/O01_happy.png")
    hana_casual_neutral = pick_public("hana-vn/hana_casual/O01_neutral.png", "hana-vn/hana_office/O01_neutral.png")

    cg_rel = "scenes/background/cafe_reunion_trio_cg.webp"
    cg_png = "scenes/background/cafe_reunion_trio_cg.png"
    cg_image: str | None = None
    if (PUBLIC_DIR / cg_rel).exists():
        cg_image = cg_rel
    elif (PUBLIC_DIR / cg_png).exists():
        cg_image = cg_png

    return {
        "locale": locale,
        "duration": duration,
        "voiceFile": "voices/channel-intro-vn.voice.mp3",
        "brandTitle": {
            "vi": "Tiếng Nhật cùng cô Izumi",
            "en": "Japanese with Izumi",
        },
        "brandSubtitle": {
            "vi": "Visual Novel Channel Trailer",
            "en": "Visual Novel Channel Trailer",
        },
        "openingTagline": {
            "vi": "Học tiếng Nhật sống động như một bộ Visual Novel!",
            "en": "Learn Japanese Like Stepping Into a Visual Novel!",
        },
        "openingHookVideo": pick_public(
            "scenes/intro/sakura_petals_drifting_anime_sky_60b20dca_1080p.mp4",
            "video/hooks/16x9/hook_classroom_desk.mp4",
        ),
        "openingFallbackBg": "scenes/background/empty_classroom_with_sunlight_st__cea25e80.webp",
        "openingEnd": 13.8,
        "characters": [
            {
                "id": "izumi",
                "roleId": "1",
                "numberLabel": "01",
                "kanjiName": "泉{いずみ}",
                "honorificJp": "いずみ先生{せんせい}",
                "romaji": "IZUMI SENSEI",
                "speakerTag": {"vi": "Cô giáo Izumi", "en": "Izumi-sensei"},
                "accentColor": "#ec4899",
                "accentDark": "#9d174d",
                "accentSoft": "#fdf2f8",
                "actStart": 13.8,
                "actEnd": 31.8,
                "backgrounds": [
                    "scenes/background/empty_classroom_with_sunlight_st__cea25e80.webp",
                    "scenes/background/school_library_illustration_3735c31f.webp",
                ],
                "poses": [
                    {"atSec": 13.8, "sprite": "izumi-vn/izumi_teacher/O01_pointing.png"},
                    {"atSec": 21.85, "sprite": "izumi-vn/izumi_school/O01_happy.png"},
                    {"atSec": 27.2, "sprite": "izumi-vn/izumi_casual/O01_cheer.png"},
                ],
                "roleLabel": {
                    "vi": "Cô giáo hướng dẫn tận tâm",
                    "en": "Dedicated Lead Sensei",
                },
                "specialtyLabel": {
                    "vi": "Ngữ pháp N5–N1 • Giải đề JLPT • Sửa lỗi tinh tế",
                    "en": "N5–N1 Grammar • JLPT Mastery • Nuance Check",
                },
                "personalityHobbyLabel": {
                    "vi": "Chu đáo, ấm áp • Mê trà matcha & hiệu sách cũ",
                    "en": "Caring & sharp-eyed • Loves matcha & bookstores",
                },
                "quoteJp": "「分{わ}かるまで、何度{なんど}でも一緒{いっしょ}に練習{れんしゅう}しましょう！」",
                "quoteTranslation": {
                    "vi": "\"Mình cùng luyện tập đến khi thật hiểu mới thôi nhé!\"",
                    "en": "\"Let's practice together as many times as it takes!\"",
                },
            },
            {
                "id": "fumi",
                "roleId": "2",
                "numberLabel": "02",
                "kanjiName": "文{ふみ}",
                "honorificJp": "ふみ先輩{せんぱい}",
                "romaji": "FUMI SENPAI",
                "speakerTag": {"vi": "Đàn anh Fumi", "en": "Fumi-senpai"},
                "accentColor": "#2563eb",
                "accentDark": "#1e3a8a",
                "accentSoft": "#eff6ff",
                "actStart": 31.8,
                "actEnd": 49.4,
                "backgrounds": [
                    "scenes/background/modern_japanese_office_interior_b299132a.webp",
                    "scenes/background/japanese_office_desk_workstation_765512d1.webp",
                ],
                "poses": [
                    {"atSec": 31.8, "sprite": "fumi-vn/fumi_office/O01_neutral.png"},
                    {"atSec": 39.35, "sprite": "fumi-vn/fumi_office/O01_thinking.png"},
                    {"atSec": 44.5, "sprite": fumi_casual_happy if fumi_casual_happy != fumi_casual_neutral else "fumi-vn/fumi_office/O01_happy.png"},
                    {"atSec": 46.8, "sprite": fumi_casual_neutral},
                ],
                "roleLabel": {
                    "vi": "Đàn anh công sở điềm đạm, đáng tin",
                    "en": "Calm & Reliable Office Senpai",
                },
                "specialtyLabel": {
                    "vi": "Tiếng Nhật thương mại • Kính ngữ (Keigo) • Viết Email",
                    "en": "Business Japanese • Keigo • Workplace Emails",
                },
                "personalityHobbyLabel": {
                    "vi": "Lý trí, tốt bụng • Nghiện cà phê phin buổi sáng",
                    "en": "Composed & supportive • Pour-over coffee fan",
                },
                "quoteJp": "「相手{あいて}への気遣{きづか}いが、いい仕事{しごと}を作{つく}るんだ。」",
                "quoteTranslation": {
                    "vi": "\"Sự tinh tế với người đối diện làm nên công việc chuyên nghiệp.\"",
                    "en": "\"Thoughtfulness toward others is what makes great work.\"",
                },
            },
            {
                "id": "hana",
                "roleId": "3",
                "numberLabel": "03",
                "kanjiName": "花音{はな}",
                "honorificJp": "はなちゃん",
                "romaji": "HANA",
                "speakerTag": {"vi": "Hậu bối Hana", "en": "Hana (Kouhai)"},
                "accentColor": "#f97316",
                "accentDark": "#9a3412",
                "accentSoft": "#fff7ed",
                "actStart": 49.4,
                "actEnd": 68.8,
                "backgrounds": [
                    "scenes/background/japanese_office_desk_workstation_f19018e5.webp",
                    "scenes/background/daytime_japanese_shopping_street__d8b2ad45.webp",
                ],
                "poses": [
                    {"atSec": 49.4, "sprite": "hana-vn/hana_office/O01_happy.png"},
                    {"atSec": 56.8, "sprite": "hana-vn/hana_office/O01_surprised.png"},
                    {"atSec": 62.55, "sprite": "hana-vn/hana_office/O01_thinking.png"},
                    {"atSec": 65.0, "sprite": hana_casual_happy},
                ],
                "roleLabel": {
                    "vi": "Hậu bối năng động, hay tò mò",
                    "en": "Energetic & Curious Kouhai",
                },
                "specialtyLabel": {
                    "vi": "Hội thoại đời sống • Tình huống thực tế • Bẫy lỗi N5–N2",
                    "en": "Daily Kaiwa • Real Scenarios • Common Learner Traps",
                },
                "personalityHobbyLabel": {
                    "vi": "Tươi tắn, đôi lúc hậu đậu • Mê bánh kem dâu tây",
                    "en": "Cheerful, slightly clumsy • Strawberry shortcake fan",
                },
                "quoteJp": "「間違{まちが}えても大丈夫{だいじょうぶ}！一歩{いっぽ}ずつ上手{じょうず}になろう！」",
                "quoteTranslation": {
                    "vi": "\"Lỡ sai một chút cũng không sao! Cùng giỏi lên từng bước nhé!\"",
                    "en": "\"Mistakes are totally fine! Let's level up step by step!\"",
                },
            },
        ],
        "reunion": {
            "start": 68.8,
            "splitEnd": 74.55,
            "ctaStart": 83.75,
            "end": duration,
            **({"cgImage": cg_image} if cg_image else {}),
            "fallbackBg": "scenes/background/cozy_japanese_cafe_interior_illu__40279dfc.webp",
            "trioSprites": [
                fumi_casual_happy,
                "izumi-vn/izumi_casual/O01_smile.png",
                hana_casual_happy if hana_casual_happy != "hana-vn/hana_office/O01_happy.png" else hana_casual_neutral,
            ],
            "splitBanner": {
                "vi": "✨ BỘ BA ĐỒNG HÀNH CÙNG BẠN ✨",
                "en": "✨ YOUR THREE JAPANESE COMPANIONS ✨",
            },
            "ctaBadge": {
                "vi": "BẮT ĐẦU CÂU CHUYỆN TIẾNG NHẬT CỦA BẠN",
                "en": "BEGIN YOUR JAPANESE STORY TODAY",
            },
            "ctaTitle": {
                "vi": "Tiếng Nhật cùng cô Izumi",
                "en": "Japanese with Izumi",
            },
            "ctaSub": {
                "vi": "Ngữ pháp N5–N1 • Luyện thi JLPT • Tiếng Nhật công sở thực chiến",
                "en": "N5–N1 Grammar • JLPT Mastery • Real-World Business Japanese",
            },
            "subscribeButton": {
                "vi": "ĐĂNG KÝ KÊNH",
                "en": "SUBSCRIBE",
            },
        },
        "cues": cues,
    }


def build_thumb_props(locale: str) -> dict:
    fumi_sprite = pick_public("fumi-vn/fumi_casual/O01_happy.png", "fumi-vn/fumi_casual/O01_neutral.png", "fumi-vn/fumi_office/O01_happy.png")
    hana_sprite = pick_public("hana-vn/hana_casual/O01_happy.png", "hana-vn/hana_office/O01_happy.png")
    bg = pick_public(
        "scenes/background/shrine_entrance_with_cherry_blos__ea2df22e.webp",
        "scenes/background/cozy_japanese_cafe_interior_illu__40279dfc.webp",
    )
    return {
        "locale": locale,
        "brandTitle": {
            "vi": "Tiếng Nhật cùng cô Izumi",
            "en": "Japanese with Izumi",
        },
        "headlineTop": {
            "vi": "LÀM QUEN NGAY",
            "en": "MEET THE CAST",
        },
        "headlineMain": {
            "vi": "BỘ BA ĐỒNG HÀNH!",
            "en": "YOUR 3 COMPANIONS!",
        },
        "ribbonText": {
            "vi": "Visual Novel Channel Trailer",
            "en": "Visual Novel Channel Trailer",
        },
        "background": bg,
        "trioSprites": [
            fumi_sprite,
            "izumi-vn/izumi_casual/O01_smile.png",
            hana_sprite,
        ],
        "characterBadges": [
            {"nameJp": "文{ふみ}", "tag": {"vi": "Công sở", "en": "Business"}, "color": "#3b82f6"},
            {"nameJp": "泉{いずみ}", "tag": {"vi": "Cô giáo", "en": "Sensei"}, "color": "#ec4899"},
            {"nameJp": "花音{はな}", "tag": {"vi": "Hội thoại", "en": "Kaiwa"}, "color": "#f97316"},
        ],
    }


def cmd_prepare() -> int:
    proj = json.loads((OUT_DIR / "channel-intro-vn.project.json").read_text(encoding="utf-8"))
    tl = json.loads((OUT_DIR / "channel-intro-vn.timeline.json").read_text(encoding="utf-8"))
    duration = round(tl["duration_ms"] / 1000.0, 3)
    cues = proj["subtitles"]

    for loc in ("vi", "en"):
        pv_path = OUT_DIR / f"channel-intro-vn.pv.{loc}.json"
        th_path = OUT_DIR / f"channel-intro-vn.thumb.{loc}.json"
        pv_path.write_text(json.dumps(build_pv_props(loc, cues, duration), ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        th_path.write_text(json.dumps(build_thumb_props(loc), ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(f"wrote {pv_path.name} & {th_path.name}")
    return 0


def mix_with_safe_peak(raw_mp4: Path, final_mp4: Path) -> None:
    """Mix Lyria BGM + chapter chimes + SFX onto raw_mp4, clamping True Peak <= -1.8 dBFS so AAC stays < -1.0 dBFS."""
    tmp_mixed = OUT_DIR / f"_tmp_mix_{final_mp4.name}"
    subprocess.run(izumi_bin.command(
        "media", "mix", str(raw_mp4.resolve()), "--out", str(tmp_mixed.resolve()),
        "--bgm", str(BGM_FILE.resolve()), "--music-db", "-6.5",
        "--markers", str((OUT_DIR / "channel-intro-vn.markers.json").resolve()),
        "--sfx-events", str((OUT_DIR / "channel-intro-vn.sfx-events.json").resolve()),
    ), cwd=str(REPO), check=True)
    subprocess.run([
        os.environ.get("OPENCUT_FFMPEG") or "ffmpeg", "-y", "-loglevel", "error",
        "-i", str(tmp_mixed),
        "-af", "loudnorm=I=-16.0:TP=-2.2:LRA=11",
        "-c:v", "copy", "-c:a", "aac", "-b:a", "192k",
        str(final_mp4),
    ], check=True)
    tmp_mixed.unlink(missing_ok=True)


def cmd_render() -> int:
    cmd_prepare()
    node = os.environ.get("OPENCUT_NODE") or shutil.which("node")
    if not node:
        raise RuntimeError("node not found on PATH")
    ts_script = REPO / "apps" / "intro" / "scripts" / "character-pv.ts"
    subprocess.run([node, str(ts_script), "batch", str(OUT_DIR)], cwd=str(ts_script.parent.parent), check=True)

    for loc in ("vi", "en"):
        raw_mp4 = OUT_DIR / f"_raw.{loc}.mp4"
        final_mp4 = OUT_DIR / f"final.{loc}.mp4"
        mix_with_safe_peak(raw_mp4, final_mp4)
        raw_mp4.unlink(missing_ok=True)
        print(f"mixed {final_mp4}")
        rc = subprocess.run(izumi_bin.command("media", "qc-video", str(final_mp4.resolve())),
                            cwd=str(REPO), check=False).returncode
        if rc != 0:
            return rc
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("prepare", help="Write pv.{vi,en}.json and thumb.{vi,en}.json")
    sub.add_parser("render", help="Render VI & EN videos + thumbnails, mix audio, and run QC")
    args = parser.parse_args(argv)
    if args.command == "prepare":
        return cmd_prepare()
    return cmd_render()


if __name__ == "__main__":
    raise SystemExit(main())
