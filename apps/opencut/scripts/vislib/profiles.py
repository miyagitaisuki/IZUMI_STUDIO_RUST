"""Project Profile & JLPT Level configuration (`project.yaml`) for `scripts/vislib`."""
from __future__ import annotations

from pathlib import Path
from typing import Any


def _yaml():
    import yaml  # noqa: PLC0415

    return yaml

PROFILES: dict[str, dict[str, Any]] = {
    "business_email": {
        "preferred_components": ["email", "doc", "compare", "chalk"],
        "annotation_rules": {
            "focus_underline": "line_cut_strike_impolite",
            "red_circled": "keigo_callout_with_ting",
        },
        "short_strategy": "focus_zoom",
        "default_outfit": "izumi_teacher",
        "default_subtitle": "Email công việc",
    },
    "keigo": {
        "preferred_components": ["compare", "kaiwa", "cards", "OUTFITS"],
        "annotation_rules": {
            "focus_underline": "contrast_politeness_tier",
            "red_circled": "highlight_honorific_with_ting",
        },
        "short_strategy": "sequential_flip",
        "default_outfit": "izumi_teacher",
        "default_subtitle": "Kính ngữ",
    },
    "grammar": {
        "preferred_components": ["grammar", "chalkboard", "kaiwa"],
        "annotation_rules": {
            "focus_underline": "pin_grammar_slot",
            "red_circled": "accent_primary_structure",
        },
        "short_strategy": "pinned_top",
        "default_outfit": "izumi_school",
        "default_subtitle": "Ngữ pháp & hội thoại",
    },
    "exam_drill": {
        "preferred_components": ["drills", "chalk", "cards", "chart"],
        "annotation_rules": {
            "focus_underline": "trap_analysis",
            "red_circled": "red_circle_anim_with_ting",
        },
        "short_strategy": "vertical_stack",
        "default_outfit": "izumi_library",
        "default_subtitle": "Luyện đề JLPT",
    },
}

LEVEL_PRESETS: dict[str, dict[str, Any]] = {
    "N5": {
        "furigana": True,
        "max_chars_per_line": 25,
        "aivis_speed": 0.92,
        "kaiwa_frequency": "high",
    },
    "N4": {
        "furigana": True,
        "max_chars_per_line": 25,
        "aivis_speed": 0.92,
        "kaiwa_frequency": "high",
    },
    "N3": {
        "furigana": True,
        "max_chars_per_line": 30,
        "aivis_speed": 0.98,
        "kaiwa_frequency": "medium",
    },
    "N2": {
        "furigana": "rare_kanji_only",
        "max_chars_per_line": 36,
        "aivis_speed": 1.02,
        "kaiwa_frequency": "low",
    },
    "N1": {
        "furigana": "rare_kanji_only",
        "max_chars_per_line": 36,
        "aivis_speed": 1.02,
        "kaiwa_frequency": "low",
    },
}

PROFILE_NAMES = tuple(PROFILES.keys())
LEVEL_NAMES = tuple(LEVEL_PRESETS.keys())


def build_project_profile(
    name: str,
    *,
    profile: str = "grammar",
    level: str = "N5",
    style: str | None = None,
    outfit: str | None = None,
    title: str = "",
) -> dict[str, Any]:
    if profile not in PROFILES:
        raise ValueError(f"Unknown profile {profile!r}; expected one of {', '.join(PROFILE_NAMES)}")
    if level not in LEVEL_PRESETS:
        raise ValueError(f"Unknown level {level!r}; expected one of {', '.join(LEVEL_NAMES)}")
    p_cfg = PROFILES[profile]
    l_cfg = LEVEL_PRESETS[level]
    return {
        "version": 1,
        "lane": "creative",
        "lesson": name,
        "title": title or name,
        "profile": profile,
        "level": level,
        "style_recipe": style or "default",
        "outfit": outfit or p_cfg["default_outfit"],
        "preferred_components": list(p_cfg["preferred_components"]),
        "annotation_rules": dict(p_cfg["annotation_rules"]),
        "short_strategy": p_cfg["short_strategy"],
        "pedagogy": {
            "furigana": l_cfg["furigana"],
            "max_chars_per_line": l_cfg["max_chars_per_line"],
            "aivis_speed": l_cfg["aivis_speed"],
            "kaiwa_frequency": l_cfg["kaiwa_frequency"],
        },
        "audio": {
            "engine": "aivis",
            "speed_scale": l_cfg["aivis_speed"],
        },
    }


def save_project_yaml(path: str | Path, data: dict[str, Any]) -> Path:
    p = Path(path)
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(_yaml().safe_dump(data, allow_unicode=True, sort_keys=False), encoding="utf-8")
    return p


def load_project_yaml(path: str | Path) -> dict[str, Any] | None:
    p = Path(path)
    if not p.exists():
        return None
    raw = _yaml().safe_load(p.read_text(encoding="utf-8-sig"))
    return raw if isinstance(raw, dict) else None


def get_project_lane(profile: dict[str, Any] | None = None, *, lesson_dir: str | Path | None = None) -> str:
    """Return 'creative' (default) or 'factory' (only when explicitly declared)."""
    if profile is None and lesson_dir is not None:
        profile = load_project_yaml(Path(lesson_dir) / "project.yaml")
    if isinstance(profile, dict):
        raw = str(profile.get("lane") or "").strip().lower()
        if raw == "factory":
            return "factory"
    return "creative"


def load_style_recipe(name_or_path: str | Path, *, recipes_dir: str | Path | None = None) -> dict[str, Any] | None:
    """Load a style recipe YAML by recipe_id (from `style_recipes/<id>.yaml`) or explicit file path."""
    if not name_or_path:
        return None
    p = Path(name_or_path)
    if p.exists() and p.is_file():
        raw = _yaml().safe_load(p.read_text(encoding="utf-8-sig"))
        return raw if isinstance(raw, dict) else None
    base = Path(recipes_dir) if recipes_dir else Path(__file__).resolve().parent.parent.parent / "style_recipes"
    cand = base / (str(name_or_path) if str(name_or_path).endswith(".yaml") else f"{name_or_path}.yaml")
    if not cand.exists():
        return None
    raw = _yaml().safe_load(cand.read_text(encoding="utf-8-sig"))
    return raw if isinstance(raw, dict) else None
