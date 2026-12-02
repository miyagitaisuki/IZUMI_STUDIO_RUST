#!/usr/bin/env python3
"""Stage 1 — Brief Generator (`pipeline/1_get_brief.py`).

Produces a compact, token-efficient creative brief (`<lesson_dir>/build/brief.md`) so the
Director agent does NOT need to read all of `scripts/vislib/` upfront:
  - `project.yaml` profile & JLPT level rules (`N5..N1`)
  - `style_recipes/<name>.yaml` editing rhythm & SFX density
  - Historical component usage across `lessons/*/*.visuals.json` (highlights least-used components)
  - Audio utterance summary from `<name>.audio_manifest.json` (or `.script.vi.txt` cues)
  - Compact component menu + required `storyboard.json` schema

Usage:
  python pipeline/1_get_brief.py lessons/minna-15
  python pipeline/1_get_brief.py lessons/minna-15 --stdout
"""
from __future__ import annotations

import argparse
from collections import Counter
import json
from pathlib import Path
import re
import sys
from typing import Any

REPO = Path(__file__).resolve().parent.parent
if str(REPO) not in sys.path:
    sys.path.insert(0, str(REPO))

from scripts.vislib.profiles import (  # noqa: E402
    LEVEL_PRESETS,
    PROFILES,
    load_project_yaml,
    load_style_recipe,
)
from scripts.vislib import asset_index  # noqa: E402
from scripts.vislib.effects_menu import accent_menu, overlay_menu  # noqa: E402

# Compact 1-line component menu (Director sees only names & purposes — full API docs
# are generated strictly for chosen components in Stage 2 `filtered_api_docs.md`).
COMPONENT_MENU: dict[str, str] = {
    "title_card": "Thẻ tiêu đề phân đoạn / mở chương (tiếng Việt: tiêu đề <= 42 ký tự; có badge thì <= 16; subtitle <= 36).",
    "grammar": "Công thức ngữ pháp dạng pill ghép (`parts <= 14` ký tự, `join='+'|'→'`, `result.text <= 11` chữ, `result.label <= 14` ký tự thuần Việt, `note` tiếng Việt).",
    "chalkboard": "Bảng phấn công thức + nghĩa + ghi chú (tự thêm `dust_particles` + `chalk.wav`).",
    "compare": "So sánh 2 cột (× / ○, trước / sau, tối đa 3 mục/cột; tự Spotlight trên 9:16).",
    "cards": "Lưới thẻ từ vựng / điểm nhấn (tối đa 6 thẻ; tự thêm `progress_pill` + `pop`).",
    "kaiwa": "Hội thoại ngắn nhiều lượt trên bảng VN (tối đa 8 lượt).",
    "drills": "Luyện chia thể / trắc nghiệm nhanh (`attach` hoặc `quiz`; tự thêm `pop` + `ting`).",
    "doc": "Tài liệu / mẫu đơn / đoạn văn có gạch chân & đánh dấu (`marks`, `stamps`).",
    "email": "Khung email tiếng Nhật thương mại (`to`, `subject`, `body <= 8 dòng`; Focus-Zoom 9:16).",
    "chart": "Biểu đồ cột/tròn trực quan hóa tần suất/tỷ lệ (`bar` / `donut`, 2–6 mục).",
    "practice": "Câu hỏi trắc nghiệm JLPT có đếm ngược suy nghĩ & mở đáp án (`ting`).",
    "dialogue": "Hội thoại toàn màn hình dạng bong bóng hoặc timeline.",
    "image_scene": "Trình chiếu 1–3 hình minh họa kèm chú thích ngắn.",
    "vn": "Cảnh nhân vật Izumi thuyết giảng (nền + sprite + hội thoại + danmaku/bubbles/ink).",
}

TRACKED_TEMPLATES = (
    "compare",
    "cards",
    "chalkboard",
    "kaiwa",
    "drills",
    "doc",
    "email",
    "grammar",
    "chart",
    "practice",
    "dialogue",
    "image_scene",
    "title_card",
)


def _detect_scene_component(scene: dict[str, Any]) -> str:
    tpl = str(scene.get("template") or "vn")
    if tpl == "title":
        return "title_card"
    if tpl == "image":
        return "image_scene"
    if tpl != "vn":
        return tpl
    board = scene.get("board")
    if isinstance(board, dict):
        style = board.get("style")
        if style in ("cards", "chalkboard"):
            return str(style)
        if board.get("document"):
            return "doc"
        if board.get("kaiwa"):
            return "kaiwa"
        if board.get("drills"):
            return "drills"
    return "vn"


def scan_component_history(
    lessons_root: Path | None = None,
    *,
    exclude_lesson: str | None = None,
) -> tuple[Counter[str], list[str]]:
    """Count historical component usage across `lessons/*/*.visuals.json` and return least-used ones."""
    root = lessons_root or (REPO / "lessons")
    counts: Counter[str] = Counter({k: 0 for k in TRACKED_TEMPLATES})
    if root.exists():
        for vis_path in sorted(root.glob("*/*.visuals.json")):
            if exclude_lesson and vis_path.parent.name == exclude_lesson:
                continue
            try:
                data = json.loads(vis_path.read_text(encoding="utf-8"))
            except (OSError, ValueError):
                continue
            for sc in data.get("scenes") or []:
                if isinstance(sc, dict):
                    comp = _detect_scene_component(sc)
                    if comp in counts:
                        counts[comp] += 1
    least_used = [name for name, _ in sorted(counts.items(), key=lambda kv: (kv[1], kv[0]))[:5]]
    return counts, least_used


def scan_effect_history(lessons_root: Path | None = None, *, exclude_lesson: str | None = None) -> tuple[Counter[str], int]:
    """Count overlay kinds and accents across past `*.visuals.json`; also return the scene total."""
    root = lessons_root or (REPO / "lessons")
    counts: Counter[str] = Counter()
    total = 0
    if root.exists():
        for vis_path in sorted(root.glob("*/*.visuals.json")):
            if exclude_lesson and vis_path.parent.name == exclude_lesson:
                continue
            try:
                data = json.loads(vis_path.read_text(encoding="utf-8"))
            except (OSError, ValueError):
                continue
            for sc in data.get("scenes") or []:
                if not isinstance(sc, dict):
                    continue
                total += 1
                overlay = sc.get("overlay")
                if isinstance(overlay, dict):
                    counts[str(overlay.get("kind"))] += 1
                if sc.get("accent"):
                    counts[str(sc["accent"])] += 1
    return counts, total


def _summarize_audio_or_script(lesson_dir: Path, name: str) -> dict[str, Any]:
    manifest_path = lesson_dir / f"{name}.audio_manifest.json"
    if manifest_path.exists():
        try:
            data = json.loads(manifest_path.read_text(encoding="utf-8"))
            utts = data.get("utterances") or []
            return {
                "source": manifest_path.name,
                "count": len(utts),
                "total_duration_s": round(float(data.get("total_duration_s", 0.0)), 2),
                "preview": [
                    f"{u.get('utterance_id', f'u{i:02d}')} ({u.get('start_s', 0):.1f}-{u.get('end_s', 0):.1f}s): {str(u.get('text', ''))[:42]}"
                    for i, u in enumerate(utts[:8])
                ],
            }
        except (OSError, ValueError):
            pass

    script_path = lesson_dir / f"{name}.script.vi.txt"
    if script_path.exists():
        lines = []
        for raw in script_path.read_text(encoding="utf-8", errors="replace").splitlines():
            m = re.match(r"^\[([0-9])\]\s*(.*?)\s*//\s*(.*)$", raw.strip())
            if m:
                lines.append(f"cue {len(lines)} [{m.group(1)}]: {m.group(2)[:42]}")
        return {"source": script_path.name, "count": len(lines), "total_duration_s": None, "preview": lines[:8]}

    ir_path = lesson_dir / "lesson_ir.json"
    if ir_path.exists():
        try:
            ir = json.loads(ir_path.read_text(encoding="utf-8"))
            utts = ir.get("utterances") or []
            return {
                "source": ir_path.name,
                "count": len(utts),
                "total_duration_s": None,
                "preview": [f"{u.get('id', f'u{i:02d}')}: {str(u.get('text', ''))[:42]}" for i, u in enumerate(utts[:8])],
            }
        except (OSError, ValueError):
            pass

    return {"source": "(chưa có audio_manifest / script / lesson_ir)", "count": 0, "total_duration_s": None, "preview": []}


def generate_brief(
    lesson_dir: Path | str,
    *,
    lessons_root: Path | None = None,
    write_file: bool = True,
) -> tuple[str, Path]:
    """Generate `<lesson_dir>/build/brief.md` and return `(markdown_text, out_path)`."""
    ldir = Path(lesson_dir).resolve()
    name = ldir.name

    profile_cfg = load_project_yaml(ldir / "project.yaml") or {}
    profile_name = str(profile_cfg.get("profile") or "grammar")
    level = str(profile_cfg.get("level") or "N5")
    style_name = str(profile_cfg.get("style_recipe") or "default")
    aspect = str(profile_cfg.get("aspect") or "16:9")

    base_profile = PROFILES.get(profile_name, PROFILES["grammar"])
    level_preset = LEVEL_PRESETS.get(level, LEVEL_PRESETS["N5"])
    recipe = load_style_recipe(style_name) or load_style_recipe("default") or {}

    counts, least_used = scan_component_history(lessons_root, exclude_lesson=name)
    audio_info = _summarize_audio_or_script(ldir, name)
    fx_counts, fx_scenes = scan_effect_history(lessons_root, exclude_lesson=name)

    preferred = profile_cfg.get("preferred_components") or base_profile.get("preferred_components") or []
    max_chars = profile_cfg.get("max_chars_per_line") or level_preset.get("max_chars_per_line", 25)
    furigana_mode = profile_cfg.get("furigana", level_preset.get("furigana", True))
    short_strategy = profile_cfg.get("short_strategy") or base_profile.get("short_strategy", "pinned_top_bar")

    pacing = recipe.get("pacing") or {}
    audio_rhythm = recipe.get("audio_rhythm") or {}
    palette = (recipe.get("visual_theme") or {}).get("palette") or []

    lines: list[str] = [
        f"# Director Brief — `{name}`",
        "",
        "## 1. Cấu hình Dự án (`project.yaml`)",
        f"- **Lesson ID:** `{name}`",
        f"- **Profile:** `{profile_name}` — {base_profile.get('description', '')}",
        f"- **JLPT Level:** `{level}` (Furigana: `{furigana_mode}`, tối đa `{max_chars}` ký tự/dòng, tốc độ đọc `{level_preset.get('aivis_speed', 1.0)}x`)",
        f"- **Aspect mục tiêu:** `{aspect}` | **Chiến lược Shorts 9:16:** `{short_strategy}`",
        f"- **Component ưu tiên cho profile:** {', '.join(f'`{c}`' for c in preferred)}",
        "",
        f"## 2. Công thức Phong cách (`style_recipes/{style_name}.yaml`)",
        f"- **Nhịp Hook (0–6s):** `hook_asl_sec = {pacing.get('hook_asl_sec', 2.5)}s` (`hook_energy = {pacing.get('hook_energy', 'medium')}`)",
        f"- **Nhịp Body (>6s):** `body_asl_sec = {pacing.get('body_asl_sec', 4.5)}s`",
        f"- **Mật độ SFX:** `{audio_rhythm.get('sfx_density', 'medium')}` | **Bảng màu:** {', '.join(palette) if palette else '(mặc định theme)'}",
        "",
        "## 3. Lịch sử Sử dụng Component (Ưu tiên đa dạng hóa)",
        f"- **Ít dùng nhất gần đây (nên cân nhắc dùng):** {', '.join(f'`{c}` ({counts[c]})' for c in least_used)}",
        "- **Thống kê tổng:** " + ", ".join(f"`{k}`:{counts[k]}" for k in TRACKED_TEMPLATES),
        "",
        "## 4. Nguồn Thoại / Audio-First Anchors",
        f"- **Nguồn:** `{audio_info['source']}` ({audio_info['count']} câu"
        + (f", tổng {audio_info['total_duration_s']}s)" if audio_info["total_duration_s"] else ")"),
    ]
    for p in audio_info["preview"]:
        lines.append(f"  - {p}")
    if not audio_info["preview"]:
        lines.append("  - *(Chưa có thoại; hãy chạy `ingest_source.py` hoặc `--stage tts` để tạo `audio_manifest.json`)*")

    lines += [
        "",
        "## 5. Danh mục Component rút gọn (KHÔNG cần đọc full `scripts/vislib/`)",
    ]
    for comp, desc in COMPONENT_MENU.items():
        tag = " ★" if comp in preferred else ""
        lines.append(f"- **`{comp}`**{tag}: {desc}")

    lines += [
        "",
        "## 6. Luật Bắt buộc cho `storyboard.json` (Stage 2 — `2_gate_director.py`)",
        "1. Lưu file tại `<lesson_dir>/storyboard.json`, sau đó chạy `python pipeline/2_gate_director.py <lesson_dir>/storyboard.json`.",
        "2. Mỗi cảnh bắt buộc đủ **3 lớp**: `background` + `main_component` + `overlay` (không được để rỗng).",
        "3. **Cấm lặp `main_component` liên tiếp** giữa 2 cảnh kề nhau (`scenes[i].main_component != scenes[i-1].main_component`).",
        "4. **Cấm hardcode giây** (`start_s`, `end_s`, `duration_s`) — dùng `anchor` (ví dụ `u00..u02`) hoặc `cue_start`.",
        f"5. Mỗi dòng trong `text_lines` (sau khi bỏ furigana): tiếng Nhật không quá `{max_chars}` ký tự, tiếng Việt không quá `42`; cấp độ N5/N4 bắt buộc có furigana cho chữ Kanji.",
        "6. Chỉ sau khi `2_gate_director.py` trả về `PASS` (tạo `build/.approved_hash` và `build/filtered_api_docs.md`) mới được viết `make_visuals.py`!",
        "7. **Nhạc nền chính thức dùng Google Lyria** (`assets/audio/bgm/lyria_*.mp3`): không viết `bgm` dạng prompt/dict để AI sinh nhạc; chỉ dùng `sfx_prompts` cho sound effect.",
        "8. **Tiểu phẩm & Hội thoại 3 bước (với bài ngữ pháp `minna-*`):** Mở đầu ưu tiên 3 nhân vật (**いずみ先生・ふみ・はな**); ngay sau phần dạy ngữ pháp phải có đủ **Hội thoại 3 bước** (`Dialogue` nghe -> `Shadowing` lặp -> `Roleplay` vào vai); không viết `四課`/`八課` thiếu `第` (viết `第4課`/`第8課`).",
        "9. **Cấu trúc bài (cổng 2 cảnh báo, sắp chặn):** ghi `role` cho cảnh: `hook` (mở đầu, ước <= 15 giây thoại), `content`, `quiz` (hoặc component `drills`/`practice`), `recap`, `cta` (cảnh cuối: đăng ký, bình luận, bài kế). Cảnh kiến thức ghi `source` theo giáo trình dạng `<SÁCH>-<bài>[-<trang/mục>]` (vd `MNN-L12-p3`, `TRYN2-48-p52`) để thầy đối chiếu nhanh; `source` chỉ nằm trong `storyboard.json`, không đưa vào lời thoại.",
        "",
        "### Ngôn ngữ chữ trên màn hình (bắt buộc; DESIGN.md 2.6). Lời đọc vẫn bằng tiếng Nhật.",
        "- **Tiếng Việt:** tiêu đề cảnh (`text_lines`), giải thích đáp án (`explain`), ghi chú (`note`, `meaning`), nhãn, chú thích văn bản (`marks`), tiêu đề cột so sánh, mục so sánh mang tính giải thích, intro/outro.",
        "- **Giữ tiếng Nhật:** câu ví dụ, mẫu câu/công thức, câu hỏi và lựa chọn quiz, email và văn bản mẫu, hội thoại, từ vựng.",
        "- Thuật ngữ hay mẫu câu Nhật nằm trong chữ tiếng Việt thì đặt trong 「」, ví dụ: `Trước 「ことがあります」 dùng thể 「た」`.",
        "- Trong `notes`, chép đúng chữ sẽ hiện trên bảng (đã là tiếng Việt) để coder không phải tự dịch.",
        "",
        "## 7. Chuẩn Sư phạm khi Giải thích Ngữ pháp (vai Giáo viên ngoại ngữ giàu kinh nghiệm)",
        "> Chi tiết xem `.claude/skills/soan-bai-video/SKILL.md` và `references/maguro-framework.md`.",
        "1. Dẫn dắt từ **tình huống giao tiếp thực tế** trước khi nói đến công thức.",
        "2. Luôn giải thích **lý do người học cần** điểm ngữ pháp này.",
        "3. **Không chuyển ý đột ngột**; trước mỗi khái niệm mới phải có **câu cầu nối** với nội dung vừa học.",
        "4. Giải thích theo **chuỗi suy nghĩ tự nhiên của người nói**, ưu tiên **hiểu bản chất trước công thức**.",
        "5. Thường xuyên đặt **câu hỏi tu từ** dẫn dắt (*Tại sao? / Vậy nếu... thì sao? / Điều gì xảy ra khi...*).",
        "6. **So sánh với cấu trúc gần nhất** mà người học đã biết.",
        "7. **Văn phong giống lớp học trực tiếp**, không giống sách giáo khoa; sau mỗi ý đều có **câu tóm tắt chuyển sang ý tiếp theo**.",
        "",
    ]

    lines += [
        "## 8. Hiệu ứng `overlay` và sticker `accent` (director PHẢI chọn cho từng cảnh)",
        "Không để mặc định: chọn theo **cảm xúc và việc dạy** của cảnh, ưu tiên mục ít dùng.",
        "- Mỗi cảnh ghi: `\"overlay\": [\"<kind>\", \"sfx:...\"]` (tối đa 1 kind), `\"accent\": \"<tên>\"` (tối đa 1), "
        "`\"accent_anchor\": \"u05\"` (câu thoại lúc sticker bật), kèm `\"accent_pos\"` nếu trỏ bảng (`arrow_*`, `underline_*`, `circle_*`) và optional `\"accent_duration\"` (s); trong `notes` nói người xem thấy gì, vì sao.",
        "- Mục tiêu: >= 50% cảnh có `accent`, >= 50% cảnh có kind khác `progress_pill`; bài >= 6 cảnh dùng >= 4 accent "
        "và >= 3 overlay khác nhau; không lặp một accent ở hai cảnh liền nhau.",
        "- Trần: mỗi cảnh tối đa 1 overlay (không tính `progress_pill`) và 1 sticker (DESIGN.md 3.3).",
        "- Tiết chế: cảnh đọc nhiều chữ (email, doc, compare, quiz) không phủ hạt toàn khung (`dust_particles`) và không dùng `speedlines` / `impact_flash`; sticker không thay nội dung bảng.",
        "- Ô sọc kẻ vở (`grid_notebook`) chỉ dùng trong slide giới thiệu ngữ pháp (`grammar`, `chalkboard`), không dùng trong cảnh ví dụ.",
        "- Gate in cảnh báo (không chặn) khi chưa đạt: sửa, hoặc nêu lý do khi xin duyệt kịch bản.",
        "",
        f"### 8.1 Overlay ({len(overlay_menu())}); trong ngoặc là số lần đã dùng trên {fx_scenes} cảnh cũ",
        *[f"- `{k}` ({fx_counts[k]}): {v}" for k, v in overlay_menu().items()],
        "",
        f"### 8.2 Accent ({len(accent_menu())})",
        *[f"- `{k}` ({fx_counts[k]}): {v}" for k, v in accent_menu().items()],
        "",
    ]

    assets = asset_index.scan()
    lines += [
        "## 9. Asset hình / video / nhạc / 3D (tự quét thư mục)",
        "Đọc `build/assets.md` khi chọn nền, B-roll, pose, nhạc; ghi đúng đường dẫn vào `storyboard.json`. "
        "Ưu tiên cân nhắc thứ mới thêm.",
        "- Số lượng: " + ", ".join(f"{title} {len(files)}" for title, _, files in assets),
        "- Mới thêm gần đây:",
        *[f"  - {item}" for item in asset_index.newest(assets, 10)],
        "",
    ]

    presets_file = REPO / "apps" / "intro" / "public" / "blender-shots" / "presets.json"
    if not presets_file.is_file():
        presets_file = REPO.parent.parent / "packages" / "izumi_blender" / "presets" / "presets.json"
    lines += [
        "## 10. Blender Preset Shots & LoRA Situational Illustrations (Tier 2 — RTX 5060 Ti)",
        "- **Âm thanh/Nhạc nền & SFX:** Luôn dùng Google Lyria; **tuyệt đối KHÔNG** tạo `sfx_prompts`.",
        "- **Minh họa tình huống bằng LoRA nhân vật (IMEJI v2):** `image_prompt` ghi `style_preset` `char_izumi`, `char_nagi` hoặc `char_hana` (Fumi chưa có LoRA); prompt chỉ tả trang phục (Nagi: `cardigan_outfit`/`blazer_outfit`, Hana: `uniform_outfit`/`casual_outfit`), hành động, bối cảnh. Mỗi cảnh hội thoại/ví dụ đinh cần thể hiện rõ Ai nói với ai, Ở đâu, Đang làm gì và Mục đích gì.",
    ]
    if presets_file.is_file():
        try:
            presets = json.loads(presets_file.read_text(encoding="utf-8"))
            if isinstance(presets, list) and presets:
                lines.append("- **Danh mục Blender Preset Shots hiện có (`apps/intro/public/blender-shots/presets.json`):**")
                for p in presets[:16]:
                    lines.append(f"  - `{p.get('name', '?')}`: {p.get('title', '')} (safe_zone: {p.get('safe_zone', 'default')})")
        except (OSError, ValueError):
            lines.append("- *(Không đọc được `blender-shots/presets.json`; kiểm tra định dạng JSON.)*")
    else:
        lines.append("- *(Chưa có `apps/intro/public/blender-shots/presets.json` — dùng Tier 1 `vislib` + `custom_scenes/*.tsx` 50/50.)*")
    lines.append("")

    choices = parse_creative_choices(ldir)
    suggested, recent_moods = suggest_mood_packs(lessons_root, exclude_lesson=ldir.name)
    lines.append("## 11. Định hướng Sáng tạo & Cân bằng 70/30 (Pha 5 — Creative Studio Loop)")
    if choices.get("mood_pack") and choices.get("creative_level"):
        mp = choices["mood_pack"]
        cl = choices["creative_level"]
        bp = choices.get("blender_preset", "(chưa chỉ định — chọn 1 preset ở mục 10)")
        lines.append(f"- **Đã chọn:** `mood_pack={mp}` · `creative_level={cl}` ({CREATIVE_LEVELS.get(cl, cl)}) · `blender_preset={bp}`")
    else:
        lines.append("- **NHẮC CHỌN:** `y-tuong.md` chưa khai báo đủ `mood_pack` / `creative_level`. Đề xuất 3 lựa chọn tránh trùng bài gần nhất:")
        for opt in suggested:
            lines.append(f"  - `{opt}`: {MOOD_PACKS[opt]}")
        lines.append("- **Mức sáng tạo gợi ý:** `standard` (80/20) hoặc `showcase` (65/35).")
    if recent_moods:
        lines.append(f"- **Lịch sử 5 bài gần nhất:** {', '.join(recent_moods)}")
    lines.append("")

    md = "\n".join(lines)
    out_path = ldir / "build" / "brief.md"
    if write_file:
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(md, encoding="utf-8")
        (out_path.parent / "assets.md").write_text(asset_index.markdown(), encoding="utf-8")
    return md, out_path


MOOD_PACKS: dict[str, str] = {
    "classroom_warm": "Ấm áp sư phạm — nền sáng sạch, chuyển cảnh mượt, ưu tiên dễ đọc chữ Nhật",
    "anime_dynamic": "Năng động anime — nhịp nhanh, nhấn bằng WhipPan/ShutterFlash cho hội thoại & cao trào",
    "comic_pop": "Truyện tranh vui nhộn — khung Polaroid/Halftone, hợp tình huống hài & từ vựng đời sống",
    "storybook_watercolor": "Kể chuyện màu nước — chuyển cảnh WatercolorReveal, hợp văn hóa & mẫu câu cảm xúc",
}
CREATIVE_LEVELS: dict[str, str] = {
    "standard": "80/20 — 80% khung sư phạm ổn định, 20% (1 cảnh đinh) sáng tạo Custom TSX / LoRA / Blender",
    "showcase": "65/35 — 65% khung sư phạm ổn định, 35% (2 cảnh đinh) bung sáng tạo cao trào",
}


def parse_creative_choices(lesson_dir: Path) -> dict[str, str]:
    """Đọc lựa chọn `mood_pack`, `creative_level`, `blender_preset` từ `y-tuong.md` (nếu có)."""
    yt = lesson_dir / "y-tuong.md"
    if not yt.is_file():
        return {}
    found: dict[str, str] = {}
    for raw_line in yt.read_text(encoding="utf-8", errors="ignore").splitlines():
        line = raw_line.strip().lstrip("-*").strip()
        for key in ("mood_pack", "creative_level", "blender_preset"):
            if line.lower().startswith(f"{key}:"):
                val = line.split(':', 1)[1].strip().strip('`"\' ')
                if val:
                    found[key] = val
    return found


def suggest_mood_packs(
    lessons_root: Path | None = None,
    *,
    exclude_lesson: str | None = None,
    recent_limit: int = 5,
) -> tuple[list[str], list[str]]:
    """Quét tối đa 5 bài gần nhất để gợi ý `mood_pack` tránh trùng bài liền trước."""
    root = lessons_root or (REPO / "lessons")
    recent_used: list[str] = []
    if root.is_dir():
        dirs = [d for d in root.iterdir() if d.is_dir() and not d.name.startswith("_") and d.name != exclude_lesson]
        dirs.sort(key=lambda d: d.stat().st_mtime, reverse=True)
        for d in dirs[:recent_limit]:
            ch = parse_creative_choices(d)
            mp = ch.get("mood_pack")
            if mp:
                recent_used.append(mp)
    last_used = recent_used[0] if recent_used else None
    ordered = [m for m in MOOD_PACKS if m != last_used]
    if last_used and last_used in MOOD_PACKS:
        ordered.append(last_used)
    return ordered[:3], recent_used


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("lesson_dir", help="Path to lesson directory (e.g. lessons/minna-15)")
    parser.add_argument("--lessons-root", help="Override root lessons/ directory for component usage scan")
    parser.add_argument("--stdout", action="store_true", help="Also print generated brief to stdout")
    parser.add_argument("--require-creative", action="store_true",
                        help="Exit 3 with mood_pack suggestions if y-tuong.md omits mood_pack or creative_level")
    args = parser.parse_args(argv)

    ldir = Path(args.lesson_dir).resolve()
    lroot = Path(args.lessons_root) if args.lessons_root else None
    if args.require_creative:
        choices = parse_creative_choices(ldir)
        if not choices.get("mood_pack") or not choices.get("creative_level"):
            suggested, _ = suggest_mood_packs(lroot, exclude_lesson=ldir.name)
            print("[brief] NHẮC CHỌN: y-tuong.md thiếu `mood_pack` hoặc `creative_level`. Gợi ý phù hợp:", file=sys.stderr)
            for opt in suggested:
                print(f"  - mood_pack: {opt}  ({MOOD_PACKS[opt]})", file=sys.stderr)
            print("  - creative_level: standard (80/20) | showcase (65/35)", file=sys.stderr)
            return 3

    md, out_path = generate_brief(
        args.lesson_dir,
        lessons_root=Path(args.lessons_root) if args.lessons_root else None,
        write_file=True,
    )
    if args.stdout:
        print(md)
    else:
        print(f"[brief] wrote {out_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
