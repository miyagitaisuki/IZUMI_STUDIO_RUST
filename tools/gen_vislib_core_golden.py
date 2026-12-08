#!/usr/bin/env python3
"""Sinh golden vào/ra cho các module nền của vislib (Chặng 4 · 4.3a) từ chính code Python.

Mỗi module có `tests/golden_lessons/fixtures/vislib_core/<module>/cases.json` (ca viết tay) và
`expected.json` (do file này sinh: đầu vào + kết quả hoặc ngoại lệ). Ngoài ca viết tay, file này còn thu:
- lời gọi `presets`/`boards` thật trong 17 ca ops của 4.2 (`fixtures/vislib_ops/*/*.visuals.ops.json`);
- mọi `storyboard.json` của parity gate (`crates/izumi-gate/tests/parity/*`) cho `effects_menu`;
- mọi `visuals.json` thật (ops 4.2 + fixture 4.1) cho `guardrails.validate_visuals`, kèm bản đột biến;
- chuỗi ngẫu nhiên seed cố định cho các hàm văn bản.

    python tools/gen_vislib_core_golden.py           # sinh lại golden
    python tools/gen_vislib_core_golden.py --check   # CI: thoát 1 nếu golden đã commit lệch kết quả chạy thật

Mã hoá giá trị giống `scripts/vislib/recorder.py`: tuple là `{"$tuple": [...]}`. Đầu vào thêm hai dạng:
`{"$file": "<đường dẫn tương đối từ gốc repo>"}` (đọc JSON), chuỗi `"$PUBLIC"` / `"$MISSING"` (thư mục
asset giả / thư mục không tồn tại), `"$TREE/<đường dẫn>"` (cây asset dựng từ `_assets_tree.json` trong thư mục
tạm, chỉ cho `asset_index`) và `{"$timepoint": {<trường của timelock.TimePoint>}}` (D6; kết quả cũng mã hoá
TimePoint như vậy). Ngoại lệ ghi `{"type", "message"}`; `message` chỉ giữ cho `ValueError` và `KeyError`
(thông điệp các loại khác đổi theo phiên bản Python), trừ lỗi unpack tuple (chữ đổi ở Python 3.14).

Golden do Python sinh, không sửa tay (quy tắc 13 trong CLAUDE.md). Chỉ dùng thư viện chuẩn.
"""

from __future__ import annotations

import argparse
import copy
import dataclasses
import hashlib
import json
import os
import random
import sys
import tempfile
from contextlib import contextmanager
from pathlib import Path
from typing import Any, Callable, Iterator

REPO = Path(__file__).resolve().parents[1]
OPENCUT = REPO / "apps" / "opencut"
VISLIB = OPENCUT / "scripts" / "vislib"
FIXTURES = REPO / "tests" / "golden_lessons" / "fixtures"
CORE = FIXTURES / "vislib_core"
PUBLIC = CORE / "_public"
IMEJI_BG = CORE / "_imeji_bg"
MISSING = CORE / "_khong_ton_tai"
OPS = FIXTURES / "vislib_ops"
VISUALS_41 = FIXTURES / "vislib"
ASSETS_TREE = CORE / "_assets_tree.json"
PARITY = REPO / "crates" / "izumi-gate" / "tests" / "parity"
SEED = 4303

# Môi trường cố định phải đặt TRƯỚC khi import vislib (ACCENTS, _PUBLIC_DIR, _FALLBACK_BG_DIR đọc lúc import).
os.environ["IZUMI_VISLIB_PUBLIC_DIR"] = str(PUBLIC)
os.environ["IZUMI_VISLIB_LOTTIE_DIR"] = str(PUBLIC / "lottie")
os.environ["IMEJI_BG_DIR"] = str(IMEJI_BG)
os.environ.pop("IZUMI_VISLIB_SKIP_ASSET_CHECK", None)
sys.path.insert(0, str(OPENCUT))

from scripts.vislib import asset_index, boards, effects_menu, guardrails, presets, profiles, timelock  # noqa: E402

MODULES = ("py", "presets", "profiles", "guardrails", "timepoint", "boards", "effects_menu", "asset_index",
           "timelock")
SOURCES = ("presets.py", "profiles.py", "guardrails.py", "timelock.py", "boards.py", "effects_menu.py",
           "asset_index.py")

# Gốc cây asset tạm của `asset_index` (chỉ đặt trong lúc chạy ca module đó).
_TREE: Path | None = None


# ---------------------------------------------------------------- mã hoá


def enc(value: Any) -> Any:
    if isinstance(value, timelock.TimePoint):
        return {"$timepoint": enc(dataclasses.asdict(value))}
    if isinstance(value, tuple):
        return {"$tuple": [enc(x) for x in value]}
    if isinstance(value, list):
        return [enc(x) for x in value]
    if isinstance(value, dict):
        return {str(k): enc(v) for k, v in value.items()}
    if value is None or isinstance(value, (str, bool, int, float)):
        return value
    raise TypeError(f"không mã hoá được {type(value).__name__}")


def dec(value: Any) -> Any:
    if isinstance(value, list):
        return [dec(x) for x in value]
    if isinstance(value, dict):
        if set(value) == {"$tuple"}:
            return tuple(dec(x) for x in value["$tuple"])
        if set(value) == {"$file"}:
            return json.loads((REPO / value["$file"]).read_text(encoding="utf-8-sig"))
        if set(value) == {"$timepoint"}:
            return timelock.TimePoint(**dec(value["$timepoint"]))
        return {k: dec(v) for k, v in value.items()}
    if isinstance(value, str) and value.startswith("$TREE/"):
        if _TREE is None:
            raise SystemExit("`$TREE/` chỉ dùng được trong ca asset_index")
        return str(_TREE / value[len("$TREE/"):])
    if value == "$PUBLIC":
        return str(PUBLIC)
    if value == "$MISSING":
        return str(MISSING)
    return value


# Thông điệp unpack đổi theo phiên bản (3.14 thêm "got N" cho "too many"): chỉ so loại ngoại lệ.
_VERSIONED_MESSAGES = ("not enough values to unpack", "too many values to unpack")


def _exc(exc: BaseException) -> dict[str, Any]:
    out: dict[str, Any] = {"type": type(exc).__name__}
    if type(exc) in (ValueError, KeyError) and not str(exc).startswith(_VERSIONED_MESSAGES):
        out["message"] = str(exc)
    return out


# ---------------------------------------------------------------- hàm dưới kiểm


def _py_funcs() -> dict[str, Callable[..., Any]]:
    return {
        "repr": repr,
        "str": str,
        "round3": lambda x: round(x, 3),
        "strip": lambda s: s.strip(),
        "split": lambda s: s.split(),
        "len": len,
        "lower": lambda s: s.lower(),
        "truthy": bool,
    }


FUNCS: dict[str, dict[str, Callable[..., Any]]] = {
    "py": _py_funcs(),
    "presets": {
        "bg_for_outfit": presets.bg_for_outfit,
        "izumi_prefix": presets.izumi_prefix,
        "resolve_sprite": presets.resolve_sprite,
        "cast": presets.cast,
    },
    "profiles": {
        "build_project_profile": profiles.build_project_profile,
        "get_project_lane": profiles.get_project_lane,
    },
    "guardrails": {
        "strip_tags": guardrails.strip_tags,
        "japanese_outside_quotes": guardrails.japanese_outside_quotes,
        "is_vietnamese": guardrails.is_vietnamese,
        "explanation_fields": guardrails.explanation_fields,
        "word_count": guardrails.word_count,
        "check_ink_text": guardrails.check_ink_text,
        "check_script_lines": guardrails.check_script_lines,
        "validate_visuals": guardrails.validate_visuals,
    },
    "timepoint": {
        "to_dict": lambda tp, scene_start_s=None: tp.to_dict(scene_start_s),
        "relative_to": lambda tp, scene_start_s: tp.relative_to(scene_start_s),
    },
    "boards": {name: getattr(boards, name) for name in (
        "cards", "doc", "chalkboard", "reveal_rows", "kaiwa", "drills", "compare", "email", "grammar", "chart",
        "title_card", "image_scene", "chalk")},
    "effects_menu": {
        "overlay_menu": effects_menu.overlay_menu,
        "accent_menu": effects_menu.accent_menu,
        "scene_overlay_kinds": effects_menu.scene_overlay_kinds,
        "ceiling_warnings": effects_menu.ceiling_warnings,
        "effect_warnings": effects_menu.effect_warnings,
    },
    "asset_index": {
        "scan_group": asset_index.scan_group,
        "scan": asset_index.scan,
        "newest_of_scan": lambda limit=15: asset_index.newest(asset_index.scan(), limit),
        "markdown": asset_index.markdown,
    },
}

STATE_DICTS = ("CAST", "WHO", "OUTFIT_DEFAULT_BG")


def run_case(module: str, case: dict[str, Any]) -> dict[str, Any]:
    fn = FUNCS[module][case["fn"]]
    args = [dec(a) for a in case.get("args", [])]
    kwargs = {k: dec(v) for k, v in case.get("kwargs", {}).items()}
    state = case.get("state") or {}
    saved = {name: dict(getattr(presets, name)) for name in STATE_DICTS}
    saved_public = presets._PUBLIC_DIR
    try:
        for name in STATE_DICTS:
            if name in state:
                target = getattr(presets, name)
                target.clear()
                target.update(dec(state[name]))
        if "public_dir" in state:
            presets._PUBLIC_DIR = dec(state["public_dir"])
        try:
            result = fn(*args, **kwargs)
        except Exception as exc:  # noqa: BLE001 - golden ghi lại mọi ngoại lệ Python
            return {**case, "raises": _exc(exc)}
        return {**case, "ok": enc(result)}
    finally:
        for name, value in saved.items():
            target = getattr(presets, name)
            target.clear()
            target.update(value)
        presets._PUBLIC_DIR = saved_public


# ---------------------------------------------------------------- ca thu từ dữ liệu thật

PRESET_FNS = ("resolve_sprite", "cast", "bg_for_outfit", "izumi_prefix")
BOARD_FNS = tuple(FUNCS["boards"])


def _has_ref(value: Any) -> bool:
    if isinstance(value, dict):
        return "$ref" in value or any(_has_ref(v) for v in value.values())
    if isinstance(value, list):
        return any(_has_ref(v) for v in value)
    return False


def harvest_ops(module: str, names: tuple[str, ...]) -> list[dict[str, Any]]:
    """Lời gọi `scripts.vislib.<module>` thật trong 17 ca ops (bỏ ca có `$ref`: đối tượng theo dõi, để 4.4)."""
    seen: set[str] = set()
    out: list[dict[str, Any]] = []
    for path in sorted(OPS.glob("*/*.visuals.ops.json")):
        doc = json.loads(path.read_text(encoding="utf-8"))
        for op in doc.get("ops", []):
            mod, _, name = str(op.get("fn", "")).partition(":")
            if mod != f"scripts.vislib.{module}" or name not in names or _has_ref(op["args"]) or _has_ref(op["kwargs"]):
                continue
            key = json.dumps([name, op["args"], op["kwargs"]], ensure_ascii=False, sort_keys=True)
            if key in seen:
                continue
            seen.add(key)
            out.append({"id": f"ops:{path.parent.name}#{op['id']}", "fn": name, "args": op["args"], "kwargs": op["kwargs"]})
    return out


def harvest_effects() -> list[dict[str, Any]]:
    """Storyboard thật của parity gate: mọi danh sách cảnh, và từng cảnh cho `scene_overlay_kinds`."""
    out: list[dict[str, Any]] = []
    for path in sorted(PARITY.glob("*/storyboard.json")):
        # Ca `dir_*` chỉ kiểm cảnh báo DIR_* của gate Director (parity_dir_warnings.rs), không phải đầu vào effects_menu;
        # bỏ qua để golden effects_menu không đổi theo ca đó.
        if path.parent.name.startswith("dir_"):
            continue
        rel = path.relative_to(REPO).as_posix()
        try:
            data = json.loads(path.read_text(encoding="utf-8-sig"))
        except json.JSONDecodeError:  # ca parity cố ý hỏng JSON: không phải đầu vào của effects_menu
            continue
        scenes = data.get("scenes") if isinstance(data, dict) else None
        if not isinstance(scenes, list):
            continue
        for fn in ("ceiling_warnings", "effect_warnings"):
            out.append({"id": f"parity:{path.parent.name}:{fn}", "fn": fn, "args": [scenes]})
        for i, sc in enumerate(scenes):
            out.append({"id": f"parity:{path.parent.name}:kinds:{i}", "fn": "scene_overlay_kinds", "args": [sc]})
    return out


def real_visuals() -> list[Path]:
    files = sorted(OPS.glob("*/expected/*visuals*.json")) + sorted(VISUALS_41.glob("*.visuals.json"))
    return [p for p in files if p.is_file()]


def harvest_guardrails(rng: random.Random) -> list[dict[str, Any]]:
    out: list[dict[str, Any]] = []
    files = real_visuals()
    for path in files:
        rel = path.relative_to(REPO).as_posix()
        for check in (False, True):
            out.append({"id": f"file:{rel}:assets={check}", "fn": "validate_visuals", "args": [{"$file": rel}],
                        "kwargs": {"public_dir": "$PUBLIC", "check_assets": check}})
        out.append({"id": f"file:{rel}:factory", "fn": "validate_visuals", "args": [{"$file": rel}],
                    "kwargs": {"public_dir": "$PUBLIC", "check_assets": False, "lane": "factory", "cue_count": 40}})
    # Đột biến: chọn ngẫu nhiên (seed cố định) một đường dẫn trong một cảnh thật rồi thay giá trị.
    scenes: list[dict[str, Any]] = []
    for path in files:
        data = json.loads(path.read_text(encoding="utf-8-sig"))
        scenes += [s for s in data.get("scenes", []) if isinstance(s, dict)]
    replacements: list[Any] = [None, True, False, 0, 5, -1, 1.5, "", "x", "  ", [], [1], {}, {"k": 1}, "テスト",
                               "Câu tiếng Việt rất dài " * 4, "a" * 60, 0.7]
    for n in range(400):
        scene = copy.deepcopy(rng.choice(scenes))
        node: Any = scene
        target: tuple[Any, Any] | None = None
        for _ in range(rng.randint(1, 4)):
            if isinstance(node, dict) and node:
                key = rng.choice(sorted(node))
            elif isinstance(node, list) and node:
                key = rng.randrange(len(node))
            else:
                break
            target = (node, key)
            child = node[key]
            if not isinstance(child, (dict, list)) or not child or rng.random() < 0.4:
                break
            node = child
        if target is None:
            continue
        parent, key = target
        if isinstance(parent, dict) and rng.random() < 0.2:
            del parent[key]
        else:
            parent[key] = copy.deepcopy(rng.choice(replacements))
        check = rng.random() < 0.3
        out.append({"id": f"mut:{n}", "fn": "validate_visuals", "args": [{"scenes": [scene]}],
                    "kwargs": {"public_dir": "$PUBLIC", "check_assets": check}})
    return out


FUZZ_POOL = (
    "abcxyzABC  \t\n　\x1c\x1f " "àáạảãâầấậẩẫăằắặẳẵèéẹẻẽêềếệểễìíịỉĩòóọỏõôồốộổỗơờớợởỡùúụủũưừứựửữỳýỵỷỹđĐ"
    "あいうえおかきくけこアイウエオｦｱﾝ漢字日本語課第四八々" "0123456789４８０" "「」『』{}[]|→①②⑩！？?…"
    "えっひゃなんとやったすごいなるほどうーんええと"
)


def fuzz_strings(rng: random.Random, n: int) -> list[str]:
    return ["".join(rng.choice(FUZZ_POOL) for _ in range(rng.randint(0, 40))) for _ in range(n)]


def fuzz_cases(module: str, rng: random.Random) -> list[dict[str, Any]]:
    out: list[dict[str, Any]] = []
    if module == "guardrails":
        for i, s in enumerate(fuzz_strings(rng, 300)):
            for fn in ("strip_tags", "japanese_outside_quotes", "is_vietnamese", "word_count", "check_ink_text"):
                out.append({"id": f"fuzz:{fn}:{i}", "fn": fn, "args": [s]})
        for i in range(60):
            lines = [{"text": s, "vi": v} for s, v in zip(fuzz_strings(rng, 3), fuzz_strings(rng, 3))]
            out.append({"id": f"fuzz:check_script_lines:{i}", "fn": "check_script_lines", "args": [lines]})
    elif module == "profiles":
        for p in profiles.PROFILE_NAMES:
            for lv in profiles.LEVEL_NAMES:
                out.append({"id": f"grid:{p}:{lv}", "fn": "build_project_profile", "args": [f"{p}-{lv}"],
                            "kwargs": {"profile": p, "level": lv}})
    elif module == "boards":
        out += fuzz_boards(rng)
    elif module == "effects_menu":
        out += fuzz_effects(rng)
    elif module == "timelock":
        out += fuzz_timelock(rng)
    elif module == "presets":
        for i, s in enumerate(fuzz_strings(rng, 200)):
            out.append({"id": f"fuzz:cast:{i}", "fn": "cast", "args": ["ふみ", s]})
    elif module == "py":
        for i, s in enumerate(fuzz_strings(rng, 200)):
            for fn in ("repr", "strip", "split", "len", "lower"):
                out.append({"id": f"fuzz:{fn}:{i}", "fn": fn, "args": [s]})
        for i in range(400):
            mag = rng.choice((1e-9, 1e-6, 1e-5, 1e-4, 1e-3, 0.01, 1, 100, 1e6, 1e15, 1e16, 1e20))
            x = rng.uniform(-1, 1) * mag
            out.append({"id": f"fuzz:repr_float:{i}", "fn": "repr", "args": [x]})
        for i in range(400):
            x = rng.randint(0, 200000) / 1e5 * rng.choice((1, 0.1, 0.01))
            out.append({"id": f"fuzz:round3:{i}", "fn": "round3", "args": [x]})
            out.append({"id": f"fuzz:round3_half:{i}", "fn": "round3", "args": [rng.randint(0, 20000) / 1e4 + 0.0005]})
    return out


# Giá trị ngẫu nhiên cho bảng: đủ loại kiểu Python (falsy, số, bool, chuỗi Unicode, list/tuple/dict).
_SCALARS: tuple[Any, ...] = (None, True, False, 0, 1, 2.5, -1, "", "x", "テスト", "u04", "ab", "sky", 0.0)


def _rand_value(rng: random.Random, depth: int = 0) -> Any:
    r = rng.random()
    if depth >= 2 or r < 0.55:
        return rng.choice(_SCALARS)
    items = [_rand_value(rng, depth + 1) for _ in range(rng.randint(0, 4))]
    if r < 0.75:
        return tuple(items)
    if r < 0.9:
        return items
    return {rng.choice(("jp", "text", "prompt", "answer", "word", "src", "k")): v for v in items}


def _rand_row(rng: random.Random, width: int) -> Any:
    """Thường là tuple đúng `width` phần tử; đôi khi thiếu/thừa, list, dict, chuỗi hoặc số."""
    r = rng.random()
    if r < 0.6:
        return tuple(_rand_value(rng, 1) for _ in range(width))
    if r < 0.75:
        return tuple(_rand_value(rng, 1) for _ in range(rng.randint(0, width + 2)))
    if r < 0.85:
        return [_rand_value(rng, 1) for _ in range(width)]
    return _rand_value(rng)


# Phần tuỳ chọn (`rest[0]`) của dòng `doc`: dict.update nhận dict hoặc dãy cặp; khóa không phải chuỗi để ngoài
# golden (PyDict của Rust chỉ có khóa chuỗi, xem `boards.rs`).
_DOC_OPTS: tuple[Any, ...] = (None, 0, "", "ab", "x", [], {"size": 1}, [("size", 2)], [["align", "c"]], "テスト",
                              [("a",)], [1], {"k": None}, {"text": "đè"}, {"id": "đè"})


def fuzz_boards(rng: random.Random) -> list[dict[str, Any]]:
    out: list[dict[str, Any]] = []

    def rows(width: int) -> Any:
        if rng.random() < 0.1:
            return _rand_value(rng)
        return [_rand_row(rng, width) for _ in range(rng.randint(0, 5))]

    for i in range(60):
        v = _rand_value
        out += [
            {"id": f"fuzz:cards:{i}", "fn": "cards", "args": [v(rng), rows(4)], "kwargs": {"tilt": v(rng)}},
            {"id": f"fuzz:reveal_rows:{i}", "fn": "reveal_rows", "args": [v(rng), rows(3)]},
            {"id": f"fuzz:chalkboard:{i}", "fn": "chalkboard", "args": [v(rng), v(rng)],
             "kwargs": {"meaning": v(rng), "note": v(rng), "rows": rows(3) if rng.random() < 0.5 else None}},
            {"id": f"fuzz:kaiwa:{i}", "fn": "kaiwa", "args": [v(rng), rows(rng.choice((3, 4)))],
             "kwargs": {"reveal": v(rng), "photos": rows(3) if rng.random() < 0.5 else v(rng)}},
            {"id": f"fuzz:drills:{i}", "fn": "drills", "args": [v(rng), rows(rng.choice((2, 3, 4)))],
             "kwargs": {"mode": v(rng)}},
            {"id": f"fuzz:compare:{i}", "fn": "compare", "args": [v(rng), v(rng), v(rng), v(rng), v(rng)],
             "kwargs": {"wrong": v(rng), "left_style": v(rng), "right_style": v(rng)}},
            {"id": f"fuzz:email:{i}", "fn": "email", "args": [v(rng), v(rng), v(rng), rows(rng.choice((3, 4)))],
             "kwargs": {k: v(rng) for k in ("cc", "bcc", "attachment", "signature", "focus", "badges", "callout")
                        if rng.random() < 0.5}},
            {"id": f"fuzz:grammar:{i}", "fn": "grammar", "args": [v(rng), rows(3)],
             "kwargs": {"result": _rand_row(rng, 2), "note": v(rng), "background": v(rng)}},
            {"id": f"fuzz:chart:{i}", "fn": "chart", "args": [v(rng), rows(rng.choice((2, 3)))],
             "kwargs": {"highlight": v(rng), "unit": v(rng)}},
            {"id": f"fuzz:title_card:{i}", "fn": "title_card", "args": [v(rng)],
             "kwargs": {"subtitle": v(rng), "tone": v(rng)}},
            {"id": f"fuzz:image_scene:{i}", "fn": "image_scene", "args": [v(rng), rows(rng.choice((1, 2)))]},
        ]
        lines = [rng.choice((v(rng), (v(rng), v(rng)), (v(rng), v(rng), rng.choice(_DOC_OPTS)), v(rng, 1)))
                 for _ in range(rng.randint(0, 4))]
        out.append({"id": f"fuzz:doc:{i}", "fn": "doc", "args": [v(rng), lines, rows(3)],
                    "kwargs": {"stamps": v(rng), "decision": v(rng)}})
        items = []
        for _ in range(rng.randint(0, 5)):
            t = rng.choice((0.4, 2, "u07", ("u03", 0.25), ("u03", "1.5"), ("u03", "x"), ("u03",), True, None,
                            {"$tp": 1}))
            if t == {"$tp": 1}:
                t = timelock.TimePoint("u09", rng.randint(0, 9), round(rng.uniform(0, 30), 4),
                                       offset_s=rng.choice((0.0, 0.1234)), word_id=rng.choice((None, "w1")))
            text = "".join(rng.choice(FUZZ_POOL) for _ in range(rng.randint(0, 30)))
            items.append(("kanji", text, "かな", t) if rng.random() < 0.3 else ("write", text, t))
        out.append({"id": f"fuzz:chalk:{i}", "fn": "chalk", "args": enc(items)})
    return out


_OVERLAYS: tuple[Any, ...] = (None, "dust_particles", "grid_notebook", "progress_pill", "speedlines", "god_ray",
                              "lạ", 5, ["dust_particles", "progress_pill"], ["god_ray", "speedlines", 3],
                              ["grid_notebook"], {"k": 1}, [], "white_flash")
_COMPONENTS: tuple[Any, ...] = ("grammar", "chalkboard", "email", "doc", "compare", "drills", None, 1, "vn", "")
_ACCENT_VALUES: tuple[Any, ...] = ("check", "star", "cross", "badge_aha", None, "", 1, True, 1.0, 0, "check")


def fuzz_effects(rng: random.Random) -> list[dict[str, Any]]:
    out: list[dict[str, Any]] = []
    for i in range(150):
        scenes: list[Any] = []
        for _ in range(rng.randint(0, 12)):
            if rng.random() < 0.03:
                scenes.append(rng.choice(("cảnh", 1, None, ["a"])))
                continue
            sc: dict[str, Any] = {}
            if rng.random() < 0.8:
                sc["overlay"] = rng.choice(_OVERLAYS)
            if rng.random() < 0.8:
                sc["main_component"] = rng.choice(_COMPONENTS)
            if rng.random() < 0.8:
                sc["accent"] = rng.choice(_ACCENT_VALUES) if rng.random() < 0.97 else ["x"]
            scenes.append(sc)
        fn = "effect_warnings" if i % 3 else "ceiling_warnings"
        out.append({"id": f"fuzz:{fn}:{i}", "fn": fn, "args": [scenes]})
    return out


# ---------------------------------------------------------------- cây asset tạm (asset_index)


@contextmanager
def assets_tree() -> Iterator[None]:
    """Dựng cây `_assets_tree.json` (file rỗng, mtime cố định) trong thư mục tạm; trỏ `asset_index` vào đó."""
    global _TREE
    entries = json.loads(ASSETS_TREE.read_text(encoding="utf-8"))
    saved = (asset_index.PUBLIC, asset_index.GROUPS)
    with tempfile.TemporaryDirectory(prefix="vislib_assets_") as tmp:
        root = Path(tmp)
        for e in entries:
            path = root / e["path"]
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(b"")
            os.utime(path, (e["mtime"], e["mtime"]))
        asset_index.PUBLIC = root / asset_index.PUBLIC.relative_to(REPO)
        asset_index.GROUPS = tuple((t, root / f.relative_to(REPO), ext, u) for t, f, ext, u in saved[1])
        _TREE = root
        try:
            yield
        finally:
            asset_index.PUBLIC, asset_index.GROUPS = saved
            _TREE = None


# ---------------------------------------------------------------- hằng số (drift test phía Rust)


def _class_consts(cls: type) -> dict[str, Any]:
    return {k: v for k, v in vars(cls).items() if k.isupper()}


def constants() -> dict[str, Any]:
    if presets.OUTFITS != presets._BASE_OUTFITS:
        raise SystemExit(f"OUTFITS có thư mục mở rộng trên máy này ({presets.OUTFITS[len(presets._BASE_OUTFITS):]}): "
                         "golden phải sinh trên cây asset chuẩn")
    return enc({
        "presets": {
            "BG": _class_consts(presets.BG), "CAMERA": _class_consts(presets.CAMERA),
            "ACCENT": _class_consts(presets.ACCENT), "OVERLAY": _class_consts(presets.OVERLAY),
            "THUMBS": presets.THUMBS, "MOCKUPS": presets.MOCKUPS, "CHARACTER_ART": presets.CHARACTER_ART,
            "BASE_OUTFITS": list(presets._BASE_OUTFITS), "OUTFIT_DEFAULT_BG": presets.OUTFIT_DEFAULT_BG,
            "POSE_FALLBACKS": {k: list(v) for k, v in presets._POSE_FALLBACKS.items()},
            "DEFAULT_INTRO_BG": presets.DEFAULT_INTRO_BG, "DEFAULT_OUTRO_BG": presets.DEFAULT_OUTRO_BG,
            "SPEAKER_IZUMI": presets.SPEAKER_IZUMI, "WHO": presets.WHO, "CAST": presets.CAST, "IZUMI": presets.IZUMI,
        },
        "profiles": {"PROFILES": profiles.PROFILES, "LEVEL_PRESETS": profiles.LEVEL_PRESETS},
        "guardrails": {
            "TEMPLATES": list(guardrails.TEMPLATES), "TONES": list(guardrails.TONES), "ASPECTS": list(guardrails.ASPECTS),
            "SFX_KINDS": list(guardrails.SFX_KINDS), "OVERLAY_KINDS": list(guardrails.OVERLAY_KINDS),
            "DEPRECATED_OVERLAY_KINDS": list(guardrails.DEPRECATED_OVERLAY_KINDS),
            "VI_TITLE_MAX": guardrails.VI_TITLE_MAX, "VI_COMPARE_ITEM_MAX": guardrails.VI_COMPARE_ITEM_MAX,
            "VI_MARK_LABEL_MAX": guardrails.VI_MARK_LABEL_MAX,
            "ACCENTS_FIXTURE": list(guardrails.ACCENTS),
        },
        "effects_menu": {
            "OVERLAY_MENU": effects_menu.OVERLAY_MENU, "ACCENT_MENU": effects_menu.ACCENT_MENU,
            "NO_DESCRIPTION": effects_menu.NO_DESCRIPTION, "PARTICLE_OVERLAYS": list(effects_menu.PARTICLE_OVERLAYS),
            "TEXT_HEAVY_COMPONENTS": list(effects_menu.TEXT_HEAVY_COMPONENTS),
        },
        "asset_index": {
            "PUBLIC": asset_index.PUBLIC.relative_to(REPO).as_posix(),
            "IMAGES": list(asset_index.IMAGES), "AUDIO": list(asset_index.AUDIO),
            "GROUPS": [[t, f.relative_to(REPO).as_posix(), list(ext), u] for t, f, ext, u in asset_index.GROUPS],
            "LISTED_ELSEWHERE": list(asset_index._LISTED_ELSEWHERE),
        },
    })


# ---------------------------------------------------------------- timelock (4.3b)
#
# Ca `timelock` nhận JSON thuần (không có khóa số: `by_old` dạng `{"0": [...]}` được đổi thành khóa int ở đây).
# Các nguồn đọc file (`from_project`, `from_timeline`, `from_audio_manifest`, `from_lesson_dir`,
# `parse_script_lines_for_manifest`) được chạy trên thư mục tạm dựng từ JSON trong ca; ca không phụ thuộc máy.
# Ca `manifest_ops` trả kết quả từng thao tác (`{"ok": ...}` hoặc `{"raises": ...}`) để một lỗi không che các
# thao tác sau. Newline của `save` được chuẩn hoá về LF: `write_text` của Python ghi CRLF trên Windows.

TL_TEXT_POOL = FUZZ_POOL + "\x1c\x1d\x1e\x1f　\t{食|た}食{た}[[承]]"


def _by_old(d: Any) -> dict[int, list[int]] | None:
    if d is None:
        return None
    return {int(k): list(v) for k, v in d.items()}


def _wt(d: dict[str, Any]) -> timelock.WordTiming:
    # Ép float như manifest thật (Rust nhận f64): không để int lẫn vào xs/ys/to_dict.
    return timelock.WordTiming(id=d["id"], text=d["text"], start_s=float(d["start_s"]), end_s=float(d["end_s"]),
                               interpolated=d.get("interpolated", False))


def _utt(d: dict[str, Any]) -> timelock.Utterance:
    return timelock.Utterance(
        id=d["id"], line_id=d.get("line_id", "L001"), cue=d["cue"], orig_cue=d.get("orig_cue", d["cue"]),
        role=d.get("role", "1"), start_s=d["start_s"], end_s=d["end_s"], text=d.get("text", ""), vi=d.get("vi", ""),
        words=[_wt(w) for w in d.get("words", [])], moras=[_wt(w) for w in d.get("moras", [])])


def _write(root: Path, rel: str, value: Any) -> Path:
    """Ghi chuỗi thô đúng từng byte, hoặc JSON (`ensure_ascii=False`); trả đường dẫn."""
    path = root / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    data = value if isinstance(value, str) else json.dumps(value, ensure_ascii=False)
    path.write_bytes(data.encode("utf-8"))
    return path


def _plain(value: Any) -> Any:
    if isinstance(value, list):
        return [_plain(v) for v in value]
    if isinstance(value, dict):
        return {k: _plain(v) for k, v in value.items()}
    if hasattr(value, "to_dict"):
        return value.to_dict()
    return value


def _outcome(fn: Callable[[], Any]) -> dict[str, Any]:
    try:
        return {"ok": _plain(fn())}
    except Exception as exc:  # noqa: BLE001 - golden ghi lại mọi ngoại lệ Python
        return {"raises": _exc(exc)}


def interpolator_case(text: str, boundaries: list[dict[str, Any]], start_s: Any, end_s: Any,
                      use_reading: bool = False, probes: list[Any] = ()) -> dict[str, Any]:
    # Rust nhận f64 (manifest thật luôn là float): ép float ở đây để xs/ys không lẫn int.
    it = timelock.TimeInterpolator.from_boundaries(text, [_wt(b) for b in boundaries], float(start_s), float(end_s),
                                                   use_reading=use_reading)
    return {"xs": it.xs, "ys": it.ys, "values": [it.interpolate(float(p)) for p in probes]}


def interpolator_raw(xs: list[Any], ys: list[Any], probes: list[Any] = ()) -> dict[str, Any]:
    it = timelock.TimeInterpolator([float(x) for x in xs], [float(y) for y in ys])
    return {"xs": it.xs, "ys": it.ys, "values": [it.interpolate(float(p)) for p in probes]}


def attach_words_case(utterances: list[dict[str, Any]], words_data: list[dict[str, Any]]) -> list[dict[str, Any]]:
    utts = [_utt(u) for u in utterances]
    timelock._attach_words_from_whisper(utts, words_data)
    return _plain([u.to_dict() for u in utts])


def parse_script_lines(text: str) -> list[dict[str, str]]:
    with tempfile.TemporaryDirectory(prefix="vislib_tl_") as tmp:
        return timelock.parse_script_lines_for_manifest(_write(Path(tmp), "s.txt", text))


def _build_manifest(src: dict[str, Any], root: Path) -> timelock.AudioManifest:
    kind = src["from"]
    lines = src.get("lines")
    by_old = _by_old(src.get("by_old"))
    lesson = src.get("lesson", "")
    if kind == "queries":
        return timelock.AudioManifest.from_audio_queries(
            src["queries"], lines=lines, by_old=by_old,
            same_speaker_gap_s=src.get("same_speaker_gap_s", 0.4), turn_gap_s=src.get("turn_gap_s", 0.8),
            initial_offset_s=src.get("initial_offset_s", 0.0), lesson=lesson)
    if kind == "script":
        return timelock.AudioManifest.from_script_fallback(lines or [], by_old=by_old, lesson=lesson)
    if kind == "project":
        proj = _write(root, "p.project.json", src["project"])
        words = _write(root, "w.words.json", src["words"]) if src.get("words") is not None else None
        return timelock.AudioManifest.from_project(proj, lines=lines, by_old=by_old, words_path=words)
    if kind == "timeline":
        tl = _write(root, "x.timeline.json", src["timeline"])
        if src.get("audio_queries") is not None:
            _write(root, "x.audio_queries.json", src["audio_queries"])
        words = _write(root, "x.words.json", src["words"]) if src.get("words") is not None else None
        return timelock.AudioManifest.from_timeline(tl, lines=lines, by_old=by_old, words_path=words, lesson=lesson)
    if kind == "audio_manifest":
        path = _write(root, "x.audio_manifest.json", src["manifest"])
        return timelock.AudioManifest.from_audio_manifest(path, by_old=by_old)
    if kind == "direct":
        return timelock.AudioManifest(
            [_utt(u) for u in src["utterances"]], lesson=lesson, duration_s=src.get("duration_s"),
            body_offset_s=src.get("body_offset_s", 0.0), resolved=src.get("resolved", True), by_old=by_old)
    raise SystemExit(f"timelock: nguồn không rõ {kind!r}")


def _tracker_call(tracker: timelock.VoiceoverTracker, c: dict[str, Any]) -> Any:
    name = c["call"]
    if name == "duration":
        return tracker.duration
    if name == "time_of_bookmark":
        return tracker.time_of_bookmark(c["mark"])
    if name == "time_until_bookmark":
        return tracker.time_until_bookmark(c["mark"], c.get("from_s", 0.0))
    if name == "remaining":
        return tracker.get_remaining_duration(c.get("elapsed_s", 0.0), c.get("buff", 0.0))
    if name == "point_at_bookmark":
        return tracker.point_at_bookmark(c["mark"], c.get("offset_s", 0.0))
    if name == "point_at_text":
        return tracker.point_at_text(c["text"], c.get("offset_s", 0.0))
    if name == "bookmarks":
        return sorted(tracker.bookmark_times)
    raise SystemExit(f"timelock: lời gọi tracker không rõ {name!r}")


def _manifest_op(man: timelock.AudioManifest, op: dict[str, Any]) -> Any:
    kind = op["op"]
    if kind == "at":
        return man.at(op["uid"], op.get("offset_s", 0.0))
    if kind == "utterance":
        return man.utterance(op["uid"])
    if kind == "span":
        return man.span(op["start"], op.get("end"))
    if kind == "word":
        return man.word(op["uid"], op["word_ref"])
    if kind == "manifest_to_dict":
        return man.to_dict()
    if kind == "track":
        tracker = man.track(op["start"], op.get("end"))
        return [_outcome(lambda c=c: _tracker_call(tracker, c)) for c in op.get("calls", [])]
    raise SystemExit(f"timelock: thao tác không rõ {kind!r}")


def manifest_ops(source: dict[str, Any], ops: list[dict[str, Any]]) -> list[dict[str, Any]]:
    with tempfile.TemporaryDirectory(prefix="vislib_tl_") as tmp:
        man = _build_manifest(source, Path(tmp))
        return [_outcome(lambda op=op: _manifest_op(man, op)) for op in ops]


def load_lesson_dir(files: dict[str, Any], name: str, lines: Any = None, by_old: Any = None) -> dict[str, Any]:
    with tempfile.TemporaryDirectory(prefix="vislib_tl_") as tmp:
        root = Path(tmp)
        tts = files.get(f"{name}.tts.json")
        if isinstance(tts, dict) and str(tts.get("timeline", "")).startswith("$LESSON/"):
            tts["timeline"] = str(root / tts["timeline"][len("$LESSON/"):])
        for rel, content in files.items():
            _write(root, rel, content)
        man = timelock.AudioManifest.from_lesson_dir(root, name, lines=lines, by_old=_by_old(by_old))
        return {"result": man.to_dict(), "source": Path(man.source_path).name if man.source_path else None}


def save_text(source: dict[str, Any]) -> str:
    with tempfile.TemporaryDirectory(prefix="vislib_tl_") as tmp:
        root = Path(tmp)
        man = _build_manifest(source, root)
        out = man.save(root / "sub" / "out.json")
        return out.read_bytes().decode("utf-8").replace("\r\n", "\n")


FUNCS["timelock"] = {
    "clean_text_for_tts": timelock.clean_text_for_tts,
    "normalize_utterance_index": timelock.normalize_utterance_index,
    "audio_query_duration": timelock.audio_query_duration,
    "mora_timings": lambda aq, utterance_start_s=0.0: _plain(
        timelock.mora_timings_from_audio_query(aq, utterance_start_s=utterance_start_s)),
    "moras_from_audio_query": lambda aq, utterance_start_s=0.0: _plain(
        timelock.moras_from_audio_query(aq, utterance_start_s=utterance_start_s)),
    "interpolator": interpolator_case,
    "interpolator_raw": interpolator_raw,
    "interpolate_words": lambda u: _plain(timelock._interpolate_words(_utt(u))),
    "attach_words": attach_words_case,
    "parse_script_lines": parse_script_lines,
    "load_lesson_dir": load_lesson_dir,
    "manifest_ops": manifest_ops,
    "save_text": save_text,
}


def _tl_uid(rng: random.Random) -> Any:
    return rng.choice(("u01", "u02", "u03", "L001", "L002", "u1", "U3", "l2", "u00", "x", "", " u02 ", -1, 0, 1, 2,
                       5, "u-1"))


def _rand_aq(rng: random.Random) -> dict[str, Any]:
    def num() -> Any:
        return rng.choice((0, 0.0, 0.05, 0.1, 0.25, 0.5, 1, 1.5, None, False, "0.2", True))

    phrases: list[dict[str, Any]] = []
    for _ in range(rng.randint(0, 4)):
        moras = [{"text": rng.choice(("ふ", "み", "ン", "a", "ka", "", "キ", "シ")),
                  "consonant_length": num(), "vowel_length": num()} for _ in range(rng.randint(0, 5))]
        ap: dict[str, Any] = {"moras": moras}
        if rng.random() < 0.5:
            ap["pause_mora"] = {"consonant_length": num(), "vowel_length": num()}
        phrases.append(ap)
    aq: dict[str, Any] = {"accent_phrases": phrases}
    if rng.random() < 0.8:
        aq["speedScale"] = rng.choice((1.0, 0.8, 1.25, 1.5, 2, 0, -1, None, "1.5", False))
    if rng.random() < 0.8:
        aq["prePhonemeLength"] = rng.choice((0.0, 0.1, 0.3, None))
    if rng.random() < 0.8:
        aq["postPhonemeLength"] = rng.choice((0.0, 0.2, None))
    return aq


def _rand_text(rng: random.Random, n: int = 30) -> str:
    text = "".join(rng.choice(TL_TEXT_POOL) for _ in range(rng.randint(0, n)))
    if rng.random() < 0.25:
        pos = rng.randint(0, len(text))
        text = text[:pos] + f"<bookmark mark='m{rng.randint(1, 2)}'/>" + text[pos:]
    return text


def _rand_lines(rng: random.Random, n: int) -> list[dict[str, Any]]:
    return [{"role": rng.choice(("1", "2")), "text": _rand_text(rng), "vi": _rand_text(rng, 8)} for _ in range(n)]


def _rand_source(rng: random.Random) -> dict[str, Any]:
    n = rng.randint(0, 4)
    queries = [_rand_aq(rng) for _ in range(n)]
    return {"from": "queries", "queries": queries, "lines": _rand_lines(rng, n) if rng.random() < 0.8 else None,
            "same_speaker_gap_s": rng.choice((0.4, 0, 0.1)), "turn_gap_s": rng.choice((0.8, 0.25)),
            "initial_offset_s": rng.choice((0.0, 1.5)), "lesson": "fz"}


def _rand_op(rng: random.Random) -> dict[str, Any]:
    kind = rng.choice(("at", "span", "word", "utterance", "track", "word", "track"))
    if kind == "at":
        return {"op": "at", "uid": _tl_uid(rng), "offset_s": rng.choice((0.0, 0.1, -0.2))}
    if kind == "span":
        return {"op": "span", "start": _tl_uid(rng), "end": rng.choice((None, _tl_uid(rng)))}
    if kind == "word":
        ref = rng.choice(("w01", "w02", "m001", "m002", "m9", 0, 1, 3, "ふ", "みん", "x", "", "w00"))
        return {"op": "word", "uid": _tl_uid(rng), "word_ref": ref}
    if kind == "utterance":
        return {"op": "utterance", "uid": _tl_uid(rng)}
    calls = [{"call": "duration"}, {"call": "bookmarks"},
             {"call": "time_of_bookmark", "mark": rng.choice(("m1", "m2", "nope"))},
             {"call": "time_until_bookmark", "mark": rng.choice(("m1", "m2")), "from_s": rng.choice((0.0, 0.5))},
             {"call": "remaining", "elapsed_s": rng.choice((0.0, 0.3)), "buff": rng.choice((0.0, 0.1))},
             {"call": "point_at_bookmark", "mark": rng.choice(("m1", "m2", "nope")), "offset_s": 0.05},
             {"call": "point_at_text", "text": rng.choice(("ふ", "みん", "承", "x", "")), "offset_s": 0.0}]
    return {"op": "track", "start": _tl_uid(rng), "end": rng.choice((None, _tl_uid(rng))),
            "calls": rng.sample(calls, rng.randint(1, 4))}


def fuzz_timelock(rng: random.Random) -> list[dict[str, Any]]:
    out: list[dict[str, Any]] = []
    for i in range(300):
        out.append({"id": f"fuzz:clean:{i}", "fn": "clean_text_for_tts", "args": [_rand_text(rng)]})
        out.append({"id": f"fuzz:uid:{i}", "fn": "normalize_utterance_index",
                    "args": [rng.choice(("u01", "L001", "U1", "l0", "u00", "x", " u3 ", "u+1", "L 2", "", "uu1"))
                             if i % 4 else rng.choice((-1, 0, 7, True, None, 2.0))]})
    for i in range(200):
        aq = _rand_aq(rng)
        start = rng.choice((0.0, 0.5, 1.25, 3))
        out.append({"id": f"fuzz:duration:{i}", "fn": "audio_query_duration", "args": [aq]})
        out.append({"id": f"fuzz:mora:{i}", "fn": "mora_timings", "args": [aq], "kwargs": {"utterance_start_s": start}})
        out.append({"id": f"fuzz:moras:{i}", "fn": "moras_from_audio_query", "args": [aq],
                    "kwargs": {"utterance_start_s": start}})
    for i in range(200):
        text = _rand_text(rng)
        bounds = []
        t = 0.0
        for k in range(rng.randint(0, 5)):
            dur = round(rng.uniform(0.0, 0.8), 3) if rng.random() < 0.9 else round(rng.uniform(-0.5, 0.2), 3)
            bounds.append({"id": f"w{k + 1:02d}", "text": _rand_text(rng, 5), "start_s": round(t, 3),
                           "end_s": round(t + dur, 3)})
            t += dur
        start, end = rng.choice((0.0, 0.25, 1, 4.5)), rng.choice((0.0, 2.0, 3, 9.75))
        probes = [round(rng.uniform(-1, 40), 2) for _ in range(6)]
        out.append({"id": f"fuzz:interp:{i}", "fn": "interpolator",
                    "args": [text, bounds, start, end, rng.random() < 0.3, probes]})
    for i in range(80):
        n = rng.randint(0, 4)
        xs = sorted(round(rng.uniform(0, 10), 2) for _ in range(n))
        ys = [round(rng.uniform(0, 10), 2) for _ in range(n + rng.choice((0, 0, 1)))]
        out.append({"id": f"fuzz:interp_raw:{i}", "fn": "interpolator_raw",
                    "args": [xs, ys, [round(rng.uniform(-1, 12), 2) for _ in range(4)]]})
    for i in range(80):
        utt = {"id": "u01", "cue": 0, "start_s": 0.0, "end_s": round(rng.uniform(0.5, 6), 2), "text": _rand_text(rng)}
        out.append({"id": f"fuzz:words:{i}", "fn": "interpolate_words", "args": [utt]})
    for i in range(80):
        n = rng.randint(0, 3)
        utts = [{"id": f"u{k + 1:02d}", "cue": k, "start_s": float(k), "end_s": k + 0.9, "text": _rand_text(rng, 12)}
                for k in range(n)]
        words = [{"start": round(rng.uniform(0, n + 1), 2), "end": round(rng.uniform(0, n + 1.5), 2),
                  "text": rng.choice(("ふ", " み ", "", "ン"))} for _ in range(rng.randint(0, 6))]
        out.append({"id": f"fuzz:attach:{i}", "fn": "attach_words", "args": [utts, words]})
    for i in range(60):
        out.append({"id": f"fuzz:manifest:{i}", "fn": "manifest_ops",
                    "args": [_rand_source(rng), [_rand_op(rng) for _ in range(rng.randint(3, 8))]]})
    for i in range(20):
        out.append({"id": f"fuzz:save:{i}", "fn": "save_text", "args": [_rand_source(rng)]})
    return out


# ---------------------------------------------------------------- ghi / kiểm


def _sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes().replace(b"\r\n", b"\n")).hexdigest()


def _dump(doc: Any) -> bytes:
    return (json.dumps(doc, ensure_ascii=False, indent=1) + "\n").encode("utf-8")


def build() -> dict[Path, bytes]:
    header = {
        "generator": "tools/gen_vislib_core_golden.py",
        "source_sha256": {name: _sha(VISLIB / name) for name in SOURCES},
        "seed": SEED,
    }
    files: dict[Path, bytes] = {CORE / "constants.json": _dump({**header, "constants": constants()})}
    for module in MODULES:
        rng = random.Random(f"{SEED}:{module}")
        cases_path = CORE / module / "cases.json"
        cases = json.loads(cases_path.read_text(encoding="utf-8")) if cases_path.is_file() else []
        if module == "presets":
            cases += harvest_ops("presets", PRESET_FNS)
        if module == "boards":
            cases += harvest_ops("boards", BOARD_FNS)
        if module == "effects_menu":
            cases += harvest_effects()
        if module == "guardrails":
            cases += harvest_guardrails(rng)
        cases += fuzz_cases(module, rng)
        cases = [enc(c) for c in cases]  # tuple/TimePoint của ca sinh bằng code thành `$tuple`/`$timepoint`
        for c in cases:  # mặc định của Python là thư mục public thật trên máy: luôn ghim vào cây giả
            if c["fn"] == "validate_visuals":
                c.setdefault("kwargs", {}).setdefault("public_dir", "$PUBLIC")
        ids = [c["id"] for c in cases]
        dup = sorted({i for i in ids if ids.count(i) > 1})
        if dup:
            raise SystemExit(f"{module}: id trùng {dup[:5]}")
        if module == "asset_index":
            with assets_tree():
                results = [run_case(module, c) for c in cases]
        else:
            results = [run_case(module, c) for c in cases]
        files[CORE / module / "expected.json"] = _dump({**header, "module": module, "cases": results})
    return files


def _first_diff(old: bytes, new: bytes) -> str:
    a, b = old.decode("utf-8").splitlines(), new.decode("utf-8").splitlines()
    for i, (x, y) in enumerate(zip(a, b), 1):
        if x != y:
            return f"dòng {i}: {x[:160]!r} ≠ {y[:160]!r}"
    return f"số dòng {len(a)} ≠ {len(b)}"


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="chỉ so với golden đã commit, không ghi")
    args = parser.parse_args(argv)
    files = build()
    drift: list[str] = []
    for path, data in files.items():
        rel = path.relative_to(REPO).as_posix()
        if args.check:
            old = path.read_bytes().replace(b"\r\n", b"\n") if path.is_file() else b""
            if old != data:
                print(f"LỆCH {rel}: {_first_diff(old, data) if old else 'thiếu file'}", file=sys.stderr)
                drift.append(rel)
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        n_cases = data.count(b'"id":')
        print(f"OK {rel}: {n_cases} ca")
    if drift:
        print("LỆCH golden. Chạy `python tools/gen_vislib_core_golden.py` rồi commit.", file=sys.stderr)
        return 1
    print("OK: golden khớp." if args.check else "Đã ghi golden.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
