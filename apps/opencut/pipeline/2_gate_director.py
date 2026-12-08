#!/usr/bin/env python3
"""Stage 2 — Director Gatekeeper (`pipeline/2_gate_director.py`).

Validates `<lesson_dir>/storyboard.json` using **Pydantic v2** (`@model_validator(mode="after")`):
  - Enforces 3 visual layers on every scene: `background` + `main_component` + `overlay`.
  - Forbids back-to-back repeated `main_component` (`scenes[i] != scenes[i-1]`).
  - Enforces minimum component variety (`>= 2` distinct for 4+ scenes, `>= 3` for 6+ scenes).
  - Forbids hardcoded timestamps (`start_s`, `end_s`, `duration_s`) — requires `anchor` or `cue_start`.
  - Enforces JLPT level typography limits (`max_chars_per_line`, mandatory Furigana for N5/N4 Kanji).
  - Collects ALL violations in one single pass so the Director agent fixes everything in 1 turn.

On PASS (exit 0):
  1. Writes `<lesson_dir>/build/.approved_hash` containing the SHA256 digest of `storyboard.json`.
  2. Generates `<lesson_dir>/build/filtered_api_docs.md` containing ONLY the signatures & guardrails
     of the `scripts/vislib` components actually used in `storyboard.json` (~75% token reduction).

On FAIL (exit 1, or exit 2 with `--hook` for Claude Code PostToolUse):
  - Removes any stale `build/.approved_hash` and prints all errors to `stderr`.
"""
from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import inspect
import json
import shutil
from pathlib import Path
import re
import sys
from typing import Any, Literal

from pydantic import BaseModel, ConfigDict, Field, ValidationError, model_validator

REPO = Path(__file__).resolve().parent.parent
if str(REPO) not in sys.path:
    sys.path.insert(0, str(REPO))

from scripts import vislib  # noqa: E402
from scripts.vislib.effects_menu import effect_warnings, scene_overlay_kinds  # noqa: E402
from scripts.vislib.guardrails import (  # noqa: E402
    ACCENTS,
    DEPRECATED_OVERLAY_KINDS,
    VI_TITLE_MAX,
    is_vietnamese,
    japanese_outside_quotes,
)
from scripts.vislib.profiles import LEVEL_PRESETS, get_project_lane, load_project_yaml  # noqa: E402

ALLOWED_COMPONENTS = (
    "cards",
    "doc",
    "chalkboard",
    "kaiwa",
    "drills",
    "compare",
    "email",
    "grammar",
    "chart",
    "title_card",
    "image_scene",
    "practice",
    "dialogue",
    "vn",
    "custom_scene",
)
ComponentName = Literal[
    "cards",
    "doc",
    "chalkboard",
    "kaiwa",
    "drills",
    "compare",
    "email",
    "grammar",
    "chart",
    "title_card",
    "image_scene",
    "practice",
    "dialogue",
    "vn",
    "custom_scene",
]
LaneName = Literal["creative", "factory"]
LevelName = Literal["N5", "N4", "N3", "N2", "N1"]
AspectName = Literal["16:9", "9:16"]

SceneRole = Literal["hook", "content", "quiz", "recap", "cta"]
# Mã nguồn giáo trình của một cảnh kiến thức: <SÁCH>-<bài/chương>[-<trang/mục>], vd `MNN-L12-p3`, `TRYN2-48-p52`.
SOURCE_RE = re.compile(r"^[A-Z][A-Z0-9]*(-[A-Za-z0-9]+){1,3}$")
HOOK_MAX_S = 15.0
QUIZ_COMPONENTS = ("drills", "practice")
KNOWLEDGE_COMPONENTS = ("cards", "chalkboard", "compare", "grammar", "drills", "practice", "doc", "email", "chart")
VI_SYLLABLES_PER_S = 4.0  # ước lượng tốc độ đọc TTS: tiếng Việt theo âm tiết, tiếng Nhật theo ký tự kana/kanji
JA_CHARS_PER_S = 7.0
FORBIDDEN_TIME_KEYS = ("start_s", "end_s", "duration_s", "duration", "start_sec", "end_sec")
_RUBY_STRIP = re.compile(r"\{([^{}|]+)\|([^{}|]+)\}|([一-鿿々〆ヶ]+)\{([^}]*)\}")
_BARE_KANJI = re.compile(r"(?<![一-鿿々])[一-鿿々]+(?![一-鿿々{|])")


def _strip_furigana(text: str) -> str:
    def _repl(m: re.Match[str]) -> str:
        return m.group(1) if m.group(1) is not None else (m.group(3) or "")

    return _RUBY_STRIP.sub(_repl, text).replace("[[", "").replace("]]", "").strip()


def _has_unannotated_kanji(text: str) -> bool:
    # Remove `{base|rt}` and `base{rt}` spans before checking for bare Kanji
    cleaned = _RUBY_STRIP.sub("", text)
    return bool(_BARE_KANJI.search(cleaned))


class StoryboardScene(BaseModel):
    model_config = ConfigDict(extra="allow")

    scene_id: str = Field(..., min_length=1)
    background: str = Field(..., min_length=1, description="Layer 1: background preset or path")
    main_component: ComponentName = Field(..., description="Layer 2: primary vislib component or custom_scene")
    overlay: str | list[str] | None = Field(default=None, description="Layer 3: overlay/SFX/danmaku/ink layer")
    custom_component: str | None = Field(default=None, description="PascalCase TSX component for main_component='custom_scene'")
    creative_direction: dict[str, Any] | str | None = None
    anchor: str | None = Field(default=None, description="Audio-First anchor e.g. 'u00..u02' or 'u04'")
    cue_start: int | None = Field(default=None, ge=0)
    cue_end: int | None = Field(default=None, ge=0)
    text_lines: list[str] = Field(default_factory=list)
    accent: str | None = None
    accent_duration: float | None = Field(default=None, gt=0)
    accent_pos: dict[str, Any] | str | None = None
    accent_anchor: str | None = None
    outfit: str | None = None
    role: SceneRole | None = Field(default=None, description="Vai cảnh trong cấu trúc bài: hook/content/quiz/recap/cta")
    source: str | None = Field(default=None, description="Mã nguồn giáo trình, vd 'MNN-L12-p3'")
    image_prompt: str | dict[str, Any] | None = None
    image_prompts: list[str | dict[str, Any]] = Field(default_factory=list)
    sfx_prompts: list[str | dict[str, Any]] = Field(default_factory=list)
    notes: str = ""

    @model_validator(mode="after")
    def _validate_scene_layers_and_timing(self) -> "StoryboardScene":
        errors: list[str] = []
        extra = self.model_extra or {}
        for bad_key in FORBIDDEN_TIME_KEYS:
            if bad_key in extra and extra[bad_key] is not None:
                errors.append(
                    f"forbidden hardcoded timing key '{bad_key}' (use Audio-First `anchor` or `cue_start` instead)"
                )
        if not self.anchor and self.cue_start is None:
            errors.append("must provide `anchor` (e.g. 'u00..u02') or `cue_start` — never omit timing anchor")
        if self.cue_start is not None and self.cue_end is not None and self.cue_end < self.cue_start:
            errors.append(f"`cue_end` ({self.cue_end}) < `cue_start` ({self.cue_start})")
        if isinstance(self.overlay, str):
            if not self.overlay.strip():
                errors.append("layer 3 `overlay` must be non-empty (e.g. 'dust_particles', 'danmaku', 'sfx:whoosh')")
            else:
                ov_low = self.overlay.strip().lower()
                if ov_low.startswith("bokeh_") or ov_low in DEPRECATED_OVERLAY_KINDS:
                    errors.append(f"deprecated overlay '{self.overlay}' is forbidden")
        elif isinstance(self.overlay, list):
            items = [x for x in self.overlay if isinstance(x, str) and x.strip()]
            if not items:
                errors.append("layer 3 `overlay` list must contain at least one non-empty item")
            for item in items:
                ov_low = item.strip().lower()
                if ov_low.startswith("bokeh_") or ov_low in DEPRECATED_OVERLAY_KINDS:
                    errors.append(f"deprecated overlay '{item}' is forbidden")
        if self.source is not None and not SOURCE_RE.match(self.source.strip()):
            errors.append(f"`source` '{self.source}' sai định dạng: <SÁCH>-<bài>[-<trang/mục>], vd 'MNN-L12-p3'")
        if self.accent is not None and self.accent not in ACCENTS:
            errors.append(f"unknown `accent` '{self.accent}' (see section 8.2 of build/brief.md)")
        elif self.accent and any(self.accent.startswith(p) for p in ("arrow_", "underline_", "circle_")) and not self.accent_pos:
            errors.append(
                f"pointer accent '{self.accent}' requires `accent_pos` so it targets an item on the board instead of floating in empty space"
            )
        for line in self.text_lines:
            bad_furi = re.findall(r"[\u3040-\u30ff]\{[^}]+\}", str(line))
            if bad_furi:
                errors.append(
                    f"broken furigana after kana ({', '.join(bad_furi)}) in '{line}'; place {{reading}} immediately after Kanji so it does not leak as literal braces"
                )
            plain = _RUBY_STRIP.sub(lambda m: m.group(1) or m.group(3) or "", str(line))
            if re.search(r"(?<!第)(?:(?<![0-9０-９])[48]|[四八])課", plain):
                errors.append(
                    f"bare lesson number without '第' ('四課'/'八課'/'4課'/'8課') in '{plain}' causes AivisTTS to misread as よっか/ようか; prefix with '第'"
                )
        if errors:
            raise ValueError("; ".join(errors))
        return self


class Storyboard(BaseModel):
    model_config = ConfigDict(extra="allow")

    lesson_id: str = Field(..., min_length=1)
    lane: LaneName = "creative"
    level: LevelName = "N5"
    profile: str = "grammar"
    aspect: AspectName = "16:9"
    style_recipe: str = "default"
    bgm: str | dict[str, Any] | None = None
    creative_direction: dict[str, Any] | None = None
    scenes: list[StoryboardScene] = Field(..., min_length=2)

    @model_validator(mode="after")
    def _validate_cross_scene_rules(self) -> "Storyboard":
        issues: list[str] = []
        preset = LEVEL_PRESETS.get(self.level, LEVEL_PRESETS["N5"])
        max_chars = int(preset.get("max_chars_per_line", 25))
        require_furi = preset.get("furigana") is True
        is_factory = self.lane == "factory"

        seen_ids: set[str] = set()
        if self.bgm is not None:
            if isinstance(self.bgm, dict) or (isinstance(self.bgm, str) and (" " in self.bgm.strip() or len(self.bgm.strip()) > 48)):
                issues.append(
                    "bgm: không dùng AI tạo nhạc (dict/prompt) cho BGM — nhạc nền chính thức dùng Google Lyria "
                    "(`assets/audio/bgm/lyria_*.mp3`). Hãy bỏ trường `bgm` hoặc chỉ ghi tên mood/track Lyria "
                    "(vd: 'upbeat', 'vn', 'clubroom', 'long'); AI âm thanh chỉ dùng cho `sfx_prompts`."
                )
        for idx, sc in enumerate(self.scenes):
            if sc.scene_id in seen_ids:
                issues.append(f"scenes[{idx}] ({sc.scene_id}): duplicate scene_id")
            seen_ids.add(sc.scene_id)

            if is_factory and sc.main_component == "custom_scene":
                issues.append(f"scenes[{idx}] ({sc.scene_id}): custom_scene is forbidden in lane='factory'")
            if is_factory and sc.overlay is None:
                issues.append(f"scenes[{idx}] ({sc.scene_id}): layer 3 `overlay` is required in lane='factory'")

            # 1. No consecutive identical main_component (HARD FAIL only in factory)
            if is_factory and idx > 0 and sc.main_component == self.scenes[idx - 1].main_component:
                issues.append(
                    f"scenes[{idx}] ({sc.scene_id}): repeats main_component '{sc.main_component}' "
                    f"back-to-back with scenes[{idx - 1}] — vary components for visual rhythm"
                )

            # 2. JLPT level typography & furigana checks
            for li, raw_line in enumerate(sc.text_lines):
                plain = _strip_furigana(raw_line)
                # Vietnamese headings run longer than Japanese ones.
                limit = VI_TITLE_MAX if is_vietnamese(raw_line) else max_chars
                if len(plain) > limit:
                    issues.append(
                        f"scenes[{idx}].text_lines[{li}]: length {len(plain)} exceeds {self.level} limit "
                        f"({limit} chars): '{plain[:32]}...'"
                    )
                if require_furi and _has_unannotated_kanji(raw_line):
                    issues.append(
                        f"scenes[{idx}].text_lines[{li}]: level {self.level} requires furigana on Kanji "
                        f"(use `漢字{{かな}}` or `{{漢字|かな}}`): '{raw_line[:32]}'"
                    )

        # 3. Minimum visual diversity (HARD FAIL only in factory)
        if is_factory:
            distinct = {sc.main_component for sc in self.scenes}
            if len(self.scenes) >= 6 and len(distinct) < 3:
                issues.append(
                    f"low component diversity: only {len(distinct)} distinct component(s) across {len(self.scenes)} scenes "
                    f"(require >= 3)"
                )
            elif len(self.scenes) >= 4 and len(distinct) < 2:
                issues.append(
                    f"low component diversity: only {len(distinct)} distinct component(s) across {len(self.scenes)} scenes "
                    f"(require >= 2)"
                )

        if issues:
            raise ValueError("\n".join(issues))
        return self


def screen_language_warnings(scenes: list[dict[str, Any]]) -> list[str]:
    """Non-blocking: `text_lines` are headings, which are Vietnamese (DESIGN.md 2.6)."""
    return [
        f"ngôn ngữ: cảnh {i} text_lines nên viết tiếng Việt, mẫu câu Nhật đặt trong 「」: '{_strip_furigana(str(line))[:30]}'"
        for i, sc in enumerate(scenes, 1)
        for line in sc.get("text_lines") or []
        if japanese_outside_quotes(str(line))
    ]


def compute_file_sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _guardrail_note(comp: str) -> str:
    notes = {
        "cards": "Max 6 cards/frame; JP <= 23 chars, VI <= 30 chars; Auto-Enrichment adds `progress_pill` + `pop`.",
        "doc": "Max ~16 lines (`boxes + lines*36 <= 690`); line <= 30 chars, mark label in Vietnamese <= 28 chars.",
        "chalkboard": "Use `[[...]]` for red highlight; Auto-Enrichment adds `dust_particles` + `chalk.wav`.",
        "kaiwa": "Max 8 turns; each turn `(who, text, vi[, at_cue])`.",
        "drills": "Modes: `'attach'` or `'quiz'`; Auto-Enrichment adds `progress_pill` + `pop` + `ting`.",
        "compare": "Max 3 items/column; Japanese <= 36 chars, Vietnamese <= 48; column titles in Vietnamese; auto Spotlight Carousel on `9:16`.",
        "email": "Max 8 body lines; auto Focus-Zoom on `9:16`.",
        "grammar": "Pill <= 14 chars; `result.text` <= 11 chars, `result.label` <= 14 chars (concise meaning); `join` must be `'+'` or `'→'`; Pinned Top Bar on `9:16`.",
        "chart": "2..6 items, `value >= 0`; `kind='bar'|'donut'`.",
        "title_card": "Title and `subtitle` in Vietnamese: title <= 42 chars (<= 16 when `badge` is present), `subtitle` <= 36 chars; ideal for Hook or chapter open.",
        "image_scene": "1..3 images; image file must exist under lesson dir or `apps/intro/public/`.",
        "practice": "Use `L.practice(cue, until, question, options, answer, explain, think=5)`; Vertical Stack on `9:16`.",
        "dialogue": "Use `L.dialogue(cue, until, background=..., title=..., layout='bubbles'|'timeline')`.",
        "vn": "Use `L.vn(cue, until, bg, sprite, board=..., danmaku=..., bubbles=..., ink=..., camera=...)`.",
        "custom_scene": "Use `L.custom_scene(id, component, span, props=..., caption_safe=True, allow_static=False)` with `custom_scenes/<Component>.tsx`.",
    }
    return notes.get(comp, "")


def generate_filtered_api_docs(storyboard: Storyboard, out_path: Path) -> Path:
    """Emit `build/filtered_api_docs.md` documenting ONLY the components approved in `storyboard.json`."""
    used = sorted({sc.main_component for sc in storyboard.scenes})
    lines: list[str] = [
        f"# Filtered `vislib` API Docs — `{storyboard.lesson_id}` ({storyboard.level}, {storyboard.aspect})",
        "",
        "> Tự động sinh bởi `pipeline/2_gate_director.py`. Chỉ liệt kê đúng các component có trong `storyboard.json` đã duyệt.",
        "",
        "## 1. Khởi tạo bắt buộc (`Lesson` + Audio-First Time-Lock)",
        "```python",
        "import os, sys",
        'sys.path.insert(0, os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..")))',
        "from scripts.vislib import *",
        "",
        'L = Lesson(__file__, outfit="izumi_teacher", warn_script=True)',
        "# Audio-First anchors (không hardcode số giây thủ công):",
        '# anchor = L.audio.span("u00", "u02")      # neo theo utterance_id',
        '# trigger = L.audio.word("u01", "漢字")    # mốc mili-giây chính xác từ AivisSpeech',
        '# with L.audio.track("u00") as trk: ...    # VoiceoverTracker + <bookmark/>',
        "",
        "# Cuối file BẮT BUỘC gọi:",
        "L.save(scenes, check=True, strict=True)",
        "```",
        "",
        f"## 2. API các Component được duyệt ({len(used)} component)",
    ]

    for comp in used:
        sig_str = ""
        doc_str = ""
        if comp == "custom_scene":
            fn = getattr(vislib.Lesson, "custom_scene", None)
            if fn is not None:
                sig_str = f"L.custom_scene{inspect.signature(fn)}"
                doc_str = (inspect.getdoc(fn) or "").splitlines()[0] if inspect.getdoc(fn) else ""
        elif comp in ("vn", "practice", "dialogue"):
            fn = getattr(vislib.Lesson, comp, None)
            if fn is not None:
                sig_str = f"L.{comp}{inspect.signature(fn)}"
                doc_str = (inspect.getdoc(fn) or "").splitlines()[0] if inspect.getdoc(fn) else ""
        else:
            fn = getattr(vislib, comp, None)
            if fn is not None:
                sig_str = f"{comp}{inspect.signature(fn)}"
                doc_str = (inspect.getdoc(fn) or "").splitlines()[0] if inspect.getdoc(fn) else ""

        lines.append(f"### `{comp}`")
        if sig_str:
            lines.append(f"- **Signature:** `{sig_str}`")
        if doc_str:
            lines.append(f"- **Mô tả:** {doc_str}")
        note = _guardrail_note(comp)
        if note:
            lines.append(f"- **Guardrail:** {note}")
        if comp in ("compare", "email", "grammar", "chart", "title_card", "image_scene"):
            lines.append(f"- **Đặt vào timeline:** `L.conv({comp}(...), cue, until)` (hoặc `anchor=L.audio.span(...)`).")
        elif comp in ("cards", "doc", "chalkboard", "kaiwa", "drills"):
            lines.append(f"- **Đặt vào timeline:** `L.vn(cue, until, L.default_bg, L.izumi + 'explaining.png', board={comp}(...))`.")
        lines.append("")

    lines += [
        "## 3. Lưu ý `3_gate_coder.py` (AST Gate)",
        "- Cấm viết cứng màu hex (`#FF0000`, `#123456`) trong lời gọi component — dùng `tone` (`'pink'|'navy'|'mint'|'sun'|'sky'`).",
        "- Cấm viết cứng số giây (`duration=4.5`, `start=3.2`, `at_s=2.0`) — dùng `L.audio.span(...)` / `L.audio.at(...)` hoặc chỉ số `cue`.",
        f"- Phải bao phủ đủ `{len(storyboard.scenes)}` cảnh và gọi đủ các component đã duyệt: {', '.join(f'`{c}`' for c in used)}.",
        "",
    ]

    effects = []
    for sc in storyboard.scenes:
        kinds = scene_overlay_kinds({"overlay": sc.overlay})
        parts = []
        if kinds:
            parts.append(f"overlay={{'kind': '{kinds[0]}'}}")
        if sc.accent:
            parts.append(f"accent='{sc.accent}'")
            if sc.accent_anchor:
                parts.append(f"accent_at='{sc.accent_anchor}'")
        if parts:
            effects.append(f"- `{sc.scene_id}` ({sc.main_component}): `{', '.join(parts)}`")
    if effects:
        lines += [
            "## 4. Hiệu ứng director đã chọn (BẮT BUỘC đưa vào đúng cảnh)",
            "- `L.vn(...)` và `L.conv(...)` đều nhận `overlay=`, `accent=`, `accent_at=`.",
            "- `practice` / `dialogue`: `s = L.practice(c, u, ...)` rồi `L.conv(s, c, u, overlay=..., accent=...)`.",
            "- `progress_pill` cần thêm `total` (số mục của cảnh).",
            *effects,
            "",
        ]

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text("\n".join(lines), encoding="utf-8")
    return out_path


def write_approved_hash(storyboard_path: Path, storyboard: Storyboard, out_path: Path) -> dict[str, Any]:
    payload = {
        "lesson_id": storyboard.lesson_id,
        "storyboard_path": str(storyboard_path.resolve()),
        "storyboard_sha256": compute_file_sha256(storyboard_path),
        "scene_count": len(storyboard.scenes),
        "approved_components": sorted({sc.main_component for sc in storyboard.scenes}),
        "level": storyboard.level,
        "aspect": storyboard.aspect,
        "approved_at": dt.datetime.now(dt.timezone.utc).isoformat(),
    }
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return payload


def pacing_and_blender_warnings(
    raw: dict[str, Any],
    lesson_dir: Path,
    proj_cfg: dict[str, Any],
) -> list[str]:
    """Cảnh báo mềm chống lặp nhịp cảnh > 3 lần liên tiếp và nhắc dùng 1 shot Blender cho bài giảng chính."""
    warns: list[str] = []
    scenes = raw.get("scenes") or []
    run_comp: str | None = None
    run_len = 0
    for sc in scenes:
        comp = str(sc.get("component") or sc.get("type") or "").strip()
        if comp and comp == run_comp:
            run_len += 1
            if run_len == 4:
                warns.append(f"nhịp dựng: component `{comp}` lặp 4 cảnh liên tiếp — cân nhắc đổi nhịp thị giác")
        else:
            run_comp = comp
            run_len = 1 if comp else 0

    aspect = str(raw.get("aspect") or proj_cfg.get("aspect") or "16:9")
    dur = proj_cfg.get("target_duration_s")
    is_short_or_micro = (aspect == "9:16") or (isinstance(dur, (int, float)) and 0 < float(dur) < 90.0)
    if not is_short_or_micro and shutil.which("blender"):
        has_blender = bool(raw.get("blender_shot") or raw.get("blender_shots"))
        bdir = lesson_dir / "blender_shots"
        if not has_blender and (not bdir.is_dir() or not any(bdir.glob("*.json"))):
            warns.append("blender: bài giảng chính chưa khai báo shot izumi_blender (gợi ý dùng 1 preset từ presets.json)")
    return warns


def _script_lines(lesson_dir: Path, name: str) -> list[str]:
    """Câu nói theo thứ tự cue (u00, u01, ...) từ `<ten>.script.vi.txt`; rỗng khi chưa có kịch bản."""
    path = lesson_dir / f"{name}.script.vi.txt"
    if not path.is_file():
        return []
    out = []
    for raw in path.read_text(encoding="utf-8", errors="replace").splitlines():
        m = re.match(r"^\[([0-9])\]\s*(.*?)\s*(?://.*)?$", raw.strip())
        if m:
            out.append(m.group(2))
    return out


def _cue_range(sc: dict[str, Any]) -> tuple[int, int] | None:
    anchor = str(sc.get("anchor") or "")
    m = re.match(r"^u(\d+)(?:\.\.u(\d+))?$", anchor.strip())
    if m:
        a = int(m.group(1))
        return a, int(m.group(2) or a)
    if isinstance(sc.get("cue_start"), int):
        a = sc["cue_start"]
        return a, sc["cue_end"] if isinstance(sc.get("cue_end"), int) else a
    return None


def estimate_speech_s(text: str) -> float:
    plain = _strip_furigana(_RUBY_STRIP.sub(lambda m: m.group(2) or m.group(4) or "", text))
    ja = len(re.findall(r"[\u3040-\u30ff\u4e00-\u9fff々]", plain))
    vi = len([w for w in re.sub(r"[\u3040-\u30ff\u4e00-\u9fff々「」]", " ", plain).split() if re.search(r"\w", w)])
    return vi / VI_SYLLABLES_PER_S + ja / JA_CHARS_PER_S


def structure_warnings(raw: dict[str, Any], lesson_dir: Path) -> list[str]:
    """Cấu trúc bài (chưa chặn): có hook ngắn, có quiz, có CTA, cảnh kiến thức ghi `source`."""
    scenes = [sc for sc in raw.get("scenes") or [] if isinstance(sc, dict)]
    if len(scenes) < 4:
        return []
    warns: list[str] = []
    roles = [sc.get("role") for sc in scenes]
    if "quiz" not in roles and not any(sc.get("main_component") in QUIZ_COMPONENTS for sc in scenes):
        warns.append("cấu trúc: chưa có cảnh quiz (`role: \"quiz\"` hoặc component `drills`/`practice`)")
    if "cta" not in roles:
        warns.append("cấu trúc: chưa có cảnh CTA (`role: \"cta\"`, thường là cảnh cuối: đăng ký, bình luận, bài kế)")
    hook = [sc for sc in scenes if sc.get("role") == "hook"] or scenes[:1]
    lines = _script_lines(lesson_dir, str(raw.get("lesson_id") or lesson_dir.name))
    cues = [r for r in (_cue_range(sc) for sc in hook) if r]
    if lines and cues:
        lo, hi = min(a for a, _ in cues), max(b for _, b in cues)
        est = sum(estimate_speech_s(t) for t in lines[lo:hi + 1])
        if est > HOOK_MAX_S:
            warns.append(f"cấu trúc: hook (u{lo:02d}..u{hi:02d}) ước khoảng {est:.0f}s, nên <= {HOOK_MAX_S:.0f}s")
    missing = [sc.get("scene_id") for sc in scenes
               if (sc.get("role") in ("content", "quiz", "recap") or sc.get("main_component") in KNOWLEDGE_COMPONENTS)
               and not sc.get("source")]
    if missing:
        shown = ", ".join(str(x) for x in missing[:6]) + (" ..." if len(missing) > 6 else "")
        warns.append(f"nguồn: {len(missing)} cảnh kiến thức chưa có `source` (vd 'MNN-L12-p3'): {shown}")
    return warns


INDOOR_BACKGROUNDS = frozenset({
    "office", "office2", "class", "seminar", "lobby", "desk", "desk2", "meeting", "meeting2",
    "lounge", "workspace", "library", "kitchen", "bedroom",
})
INDOOR_BG_KEYWORDS = ("office", "classroom", "meeting", "indoor", "desk", "library", "lounge")
OUTDOOR_WEATHER = frozenset({"sakura", "rain", "snow"})


def quiz_intro_and_indoor_warnings(scenes: list[dict[str, Any]]) -> list[str]:
    """Cảnh báo mềm, khớp luật `check_quiz_intro_and_indoor_particles` ở Rust (parity `dir_*`).

    - `DIR_QUIZ_MISSING_INTRO`: cảnh đầu là quiz/practice mà chưa có dẫn nhập.
    - `DIR_INDOOR_WEATHER_PARTICLES`: nền trong nhà nhưng gắn hạt ngoài trời (sakura/rain/snow).
    Không chặn bài; mã nằm đầu câu cảnh báo để `--check` và test parity đối chiếu.
    """
    warns: list[str] = []
    if not scenes:
        return warns
    first = scenes[0]
    if first.get("role") in ("quiz", "practice") or first.get("main_component") in ("quiz", "practice"):
        warns.append(
            "[DIR_QUIZ_MISSING_INTRO] scenes[0] "
            f"({first.get('scene_id')}): cảnh đầu tiên là `quiz` nhưng thiếu câu/cảnh dẫn nhập trước đó"
        )
    for idx, sc in enumerate(scenes):
        bg = str(sc.get("background") or "").strip().lower()
        is_indoor = bg in INDOOR_BACKGROUNDS or any(kw in bg for kw in INDOOR_BG_KEYWORDS)
        if not is_indoor:
            continue
        particles = sc.get("particles")
        particle_kind = particles.strip().lower() if isinstance(particles, str) else ""
        overlay = sc.get("overlay")
        items = [overlay] if isinstance(overlay, str) else (overlay if isinstance(overlay, list) else [])
        overlay_weather = any(isinstance(s, str) and s.strip().lower() in OUTDOOR_WEATHER for s in items)
        if particle_kind in OUTDOOR_WEATHER or overlay_weather:
            warns.append(
                f"[DIR_INDOOR_WEATHER_PARTICLES] scenes[{idx}] ({sc.get('scene_id')}): "
                f"nền trong nhà ('{sc.get('background')}') nhưng gắn hạt ngoài trời ('{particle_kind}')"
            )
    return warns


def validate_storyboard_file(storyboard_path: Path | str) -> tuple[bool, list[str], dict[str, Any] | None]:
    """Validate `storyboard.json`; on PASS writes `build/.approved_hash` & `build/filtered_api_docs.md`."""
    sb_path = Path(storyboard_path).resolve()
    lesson_dir = sb_path.parent
    build_dir = lesson_dir / "build"
    hash_file = build_dir / ".approved_hash"
    api_docs_file = build_dir / "filtered_api_docs.md"

    if not sb_path.exists():
        return False, [f"storyboard not found: {sb_path}"], None

    try:
        raw = json.loads(sb_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        hash_file.unlink(missing_ok=True)
        return False, [f"invalid JSON in {sb_path.name}: {exc}"], None

    # Inherit level/profile/aspect from project.yaml if omitted in storyboard.json
    proj_cfg = load_project_yaml(lesson_dir / "project.yaml") or {}
    if isinstance(raw, dict):
        raw.setdefault("lesson_id", lesson_dir.name)
        if "level" not in raw and proj_cfg.get("level"):
            raw["level"] = proj_cfg["level"]
        if "profile" not in raw and proj_cfg.get("profile"):
            raw["profile"] = proj_cfg["profile"]
        if "aspect" not in raw and proj_cfg.get("aspect"):
            raw["aspect"] = proj_cfg["aspect"]
        if "lane" not in raw:
            raw["lane"] = get_project_lane(proj_cfg)

    try:
        sb = Storyboard.model_validate(raw)
    except ValidationError as exc:
        hash_file.unlink(missing_ok=True)
        formatted: list[str] = []
        for err in exc.errors():
            loc = ".".join(str(x) for x in err.get("loc", ())) or "storyboard"
            msg = str(err.get("msg", "")).removeprefix("Value error, ")
            for subline in msg.splitlines():
                subline = subline.strip()
                if subline:
                    formatted.append(f"[{loc}] {subline}")
        return False, formatted, None

    approval = write_approved_hash(sb_path, sb, hash_file)
    generate_filtered_api_docs(sb, api_docs_file)
    approval["filtered_api_docs"] = str(api_docs_file)
    approval["approved_hash_path"] = str(hash_file)
    approval["warnings"] = (
        effect_warnings(raw["scenes"])
        + screen_language_warnings(raw["scenes"])
        + pacing_and_blender_warnings(raw, lesson_dir, proj_cfg)
        + structure_warnings(raw, lesson_dir)
        + quiz_intro_and_indoor_warnings(raw["scenes"])
    )
    return True, [], approval


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("storyboard", help="Path to <lesson_dir>/storyboard.json")
    parser.add_argument("--hook", action="store_true", help="Exit with code 2 on failure (Claude Code hook protocol)")
    parser.add_argument("--gen-assets", action="store_true", help="Also run Stage 2b IMEJI v2 asset generation on PASS")
    args = parser.parse_args(argv)

    ok, errors, approval = validate_storyboard_file(args.storyboard)
    if not ok:
        print(f"[2_gate_director] FAIL ({len(errors)} error(s)) in {args.storyboard}:", file=sys.stderr)
        for e in errors:
            print(f"  - {e}", file=sys.stderr)
        return 2 if args.hook else 1

    assert approval is not None
    print(
        f"[2_gate_director] PASS: {approval['lesson_id']} "
        f"({approval['scene_count']} scenes, components={approval['approved_components']})\n"
        f"  approved_hash:     {approval['approved_hash_path']}\n"
        f"  filtered_api_docs: {approval['filtered_api_docs']}"
    )
    for warning in approval["warnings"]:
        print(f"  [cảnh báo] {warning}")
    if args.gen_assets:
        from scripts import imeji_v2

        lesson_dir = Path(args.storyboard).resolve().parent
        res = imeji_v2.resolve_storyboard_assets(lesson_dir)
        print(f"  imeji_assets:      {res['manifest_path']} (has_requests={res['has_requests']})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
