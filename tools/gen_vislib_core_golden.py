#!/usr/bin/env python3
"""Sinh golden vào/ra cho các module nền của vislib (Chặng 4 · 4.3a) từ chính code Python.

Mỗi module có `tests/golden_lessons/fixtures/vislib_core/<module>/cases.json` (ca viết tay) và
`expected.json` (do file này sinh: đầu vào + kết quả hoặc ngoại lệ). Ngoài ca viết tay, file này còn thu:
- lời gọi `presets` thật trong 17 ca ops của 4.2 (`fixtures/vislib_ops/*/*.visuals.ops.json`);
- mọi `visuals.json` thật (ops 4.2 + fixture 4.1) cho `guardrails.validate_visuals`, kèm bản đột biến;
- chuỗi ngẫu nhiên seed cố định cho các hàm văn bản.

    python tools/gen_vislib_core_golden.py           # sinh lại golden
    python tools/gen_vislib_core_golden.py --check   # CI: thoát 1 nếu golden đã commit lệch kết quả chạy thật

Mã hoá giá trị giống `scripts/vislib/recorder.py`: tuple là `{"$tuple": [...]}`. Đầu vào thêm hai dạng:
`{"$file": "<đường dẫn tương đối từ gốc repo>"}` (đọc JSON) và chuỗi `"$PUBLIC"` / `"$MISSING"` (thư mục
asset giả / thư mục không tồn tại). Ngoại lệ ghi `{"type", "message"}`; `message` chỉ giữ cho `ValueError` và
`KeyError` (thông điệp các loại khác đổi theo phiên bản Python).

Golden do Python sinh, không sửa tay (quy tắc 13 trong CLAUDE.md). Chỉ dùng thư viện chuẩn.
"""

from __future__ import annotations

import argparse
import copy
import hashlib
import json
import os
import random
import sys
from pathlib import Path
from typing import Any, Callable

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
SEED = 4303

# Môi trường cố định phải đặt TRƯỚC khi import vislib (ACCENTS, _PUBLIC_DIR, _FALLBACK_BG_DIR đọc lúc import).
os.environ["IZUMI_VISLIB_PUBLIC_DIR"] = str(PUBLIC)
os.environ["IZUMI_VISLIB_LOTTIE_DIR"] = str(PUBLIC / "lottie")
os.environ["IMEJI_BG_DIR"] = str(IMEJI_BG)
os.environ.pop("IZUMI_VISLIB_SKIP_ASSET_CHECK", None)
sys.path.insert(0, str(OPENCUT))

from scripts.vislib import guardrails, presets, profiles  # noqa: E402

MODULES = ("py", "presets", "profiles", "guardrails")
SOURCES = ("presets.py", "profiles.py", "guardrails.py")


# ---------------------------------------------------------------- mã hoá


def enc(value: Any) -> Any:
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
        return {k: dec(v) for k, v in value.items()}
    if value == "$PUBLIC":
        return str(PUBLIC)
    if value == "$MISSING":
        return str(MISSING)
    return value


def _exc(exc: BaseException) -> dict[str, Any]:
    out: dict[str, Any] = {"type": type(exc).__name__}
    if isinstance(exc, (ValueError, KeyError)) and type(exc) in (ValueError, KeyError):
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


def _has_ref(value: Any) -> bool:
    if isinstance(value, dict):
        return "$ref" in value or any(_has_ref(v) for v in value.values())
    if isinstance(value, list):
        return any(_has_ref(v) for v in value)
    return False


def harvest_presets() -> list[dict[str, Any]]:
    seen: set[str] = set()
    out: list[dict[str, Any]] = []
    for path in sorted(OPS.glob("*/*.visuals.ops.json")):
        doc = json.loads(path.read_text(encoding="utf-8"))
        for op in doc.get("ops", []):
            mod, _, name = str(op.get("fn", "")).partition(":")
            if mod != "scripts.vislib.presets" or name not in PRESET_FNS or _has_ref(op["args"]) or _has_ref(op["kwargs"]):
                continue
            key = json.dumps([name, op["args"], op["kwargs"]], ensure_ascii=False, sort_keys=True)
            if key in seen:
                continue
            seen.add(key)
            out.append({"id": f"ops:{path.parent.name}#{op['id']}", "fn": name, "args": op["args"], "kwargs": op["kwargs"]})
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
    })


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
            cases += harvest_presets()
        if module == "guardrails":
            cases += harvest_guardrails(rng)
        cases += fuzz_cases(module, rng)
        for c in cases:  # mặc định của Python là thư mục public thật trên máy: luôn ghim vào cây giả
            if c["fn"] == "validate_visuals":
                c.setdefault("kwargs", {}).setdefault("public_dir", "$PUBLIC")
        ids =[c["id"] for c in cases]
        dup = sorted({i for i in ids if ids.count(i) > 1})
        if dup:
            raise SystemExit(f"{module}: id trùng {dup[:5]}")
        files[CORE / module / "expected.json"] = _dump({**header, "module": module,
                                                        "cases": [run_case(module, c) for c in cases]})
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
