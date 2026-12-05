#!/usr/bin/env python3
"""Sinh golden vào/ra cho `enrichment` (Chặng 4 · 4.3c PR 2) từ chính code Python.

Đầu ra: `tests/golden_lessons/fixtures/vislib_enrichment/expected.json` gồm:
- `constants`: `SFX_KINDS` của `enrichment.py`;
- `cases`: mỗi ca là đầu vào + kết quả Python (`ok`) hoặc ngoại lệ (`raises`).

Nguồn ca:
- `fixtures/vislib_enrichment/cases.json`: ca viết tay (mỗi nhánh của `enrich_scene` ít nhất một ca);
- bài thật: mọi `*.visuals.json` (chạy mỗi cảnh hai lần: không audio, và audio giả 12 utterance);
- fuzz: cảnh, dòng, SFX ngẫu nhiên với seed cố định (`SEED`), gồm kiểu số lẫn lộn, chỉ số âm, ngoài biên.

`FakeAudio` giữ đúng hợp đồng mà `enrichment` dùng: `utterance(i)` trả đối tượng có `.id` và `.start_s`, và
indexing theo list Python (chỉ số âm đếm từ cuối; ngoài biên ném `IndexError`, enrichment bắt và bỏ qua).

Mỗi ca có thể có `rust_expect`:
- `unsupported:D-A`: trong lúc chạy `float()` nhận chuỗi hoặc bool (Python ép được, Rust từ chối theo D-A), hoặc
  đầu vào có `utterance_id` không phải chuỗi (số/bool; `null` không tính). Ghi nhận bằng cách bọc `float` trong
  module `enrichment` và quét JSON đầu vào; không suy đoán từ kiểu tĩnh.
  Lưu ý: ca `max(0.0, <chuỗi>)` không thuộc D-A (Python ném `TypeError`, Rust phải ném cùng loại).

    python tools/gen_vislib_enrichment_golden.py           # sinh lại golden
    python tools/gen_vislib_enrichment_golden.py --check   # CI: thoát 1 nếu golden đã commit lệch kết quả chạy thật

Golden do Python sinh, không sửa tay (quy tắc 13 trong CLAUDE.md). Chỉ dùng thư viện chuẩn (bộ sinh đọc code
`scripts/vislib` trong repo, ngoại lệ `scripts` ghi trong `tools/test_architecture.py`).
"""

from __future__ import annotations

import argparse
import builtins
import json
import math
import random
import sys
from pathlib import Path
from typing import Any, Callable

TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))

# Import dùng lại mã hoá/ngoại lệ/ghi file của golden lõi (đặt môi trường cố định của vislib ngay khi import).
import gen_vislib_core_golden as core  # noqa: E402

REPO = core.REPO
OPENCUT = core.OPENCUT
sys.path.insert(0, str(OPENCUT))

from scripts.vislib import enrichment as enr  # noqa: E402
from scripts.vislib import presets  # noqa: E402

SEED = 4305
FIXTURE_DIR = REPO / "tests" / "golden_lessons" / "fixtures" / "vislib_enrichment"
EXPECTED = FIXTURE_DIR / "expected.json"
CASES_HAND = FIXTURE_DIR / "cases.json"
SOURCES = ("enrichment.py", "presets.py")
ASPECT_OUTFIT = "izumi_teacher"
FAKE_UTTS = 12
FUZZ_SCENES = 360
FUZZ_LINES = 80
FUZZ_APPEND = 80
FUZZ_ROUND = 60

# ---------------------------------------------------------------- dò D-A (float nhận chuỗi/bool)

_DA_HITS: list[str] = []
_real_float = builtins.float


def _spy_float(*args: Any) -> float:
    if args and isinstance(args[0], (str, bool)):
        _DA_HITS.append(type(args[0]).__name__)
    return _real_float(*args)


# Ghi đè tên `float` trong namespace module enrichment: mọi `float(...)` của module đi qua spy.
enr.float = _spy_float  # type: ignore[attr-defined]


def _nonstr_uid(v: Any) -> bool:
    """Điều kiện D-A thứ hai: `utterance_id` (JSON) không phải chuỗi và không phải null."""
    if isinstance(v, dict):
        for k, x in v.items():
            if k == "utterance_id" and x is not None and not isinstance(x, str):
                return True
            if _nonstr_uid(x):
                return True
    elif isinstance(v, list):
        return any(_nonstr_uid(x) for x in v)
    return False


# ---------------------------------------------------------------- audio giả

class _Utt:
    def __init__(self, uid: str, start_s: float) -> None:
        self.id = uid
        self.start_s = start_s


class FakeAudio:
    def __init__(self, items: list[tuple[str, float]]) -> None:
        self._items = [_Utt(u, s) for u, s in items]

    def utterance(self, i: int) -> _Utt:
        return self._items[i]  # indexing list Python: âm đếm từ cuối; ngoài biên -> IndexError


def _audio_of(v: Any) -> Any:
    if v is None:
        return None
    if isinstance(v, dict) and set(v) == {"$fake_audio"}:
        return FakeAudio([(str(u), float(s)) for u, s in v["$fake_audio"]])
    raise TypeError("audio giả không hợp lệ")


def _fake_json(n: int) -> dict[str, Any]:
    return {"$fake_audio": [[f"u{i}", round(i * 2.25, 3)] for i in range(n)]}


# ---------------------------------------------------------------- hàm dưới kiểm

def _append(sfx: list[Any], **kw: Any) -> list[Any]:
    enr._append_sfx(sfx, **kw)
    return sfx


FUNCS: dict[str, Callable[..., Any]] = {
    "enrich_scene": lambda scene, **kw: enr.enrich_scene(scene, **kw),
    "enrich_scenes": lambda scenes, **kw: enr.enrich_scenes(scenes, **kw),
    "_round3": lambda val: enr._round3(val),
    "_line_offset_s": lambda scene, line_idx, audio=None: enr._line_offset_s(scene, line_idx, audio),
    "_utterance_for_line": lambda scene, line_idx, audio=None: enr._utterance_for_line(scene, line_idx, audio),
    "_append_sfx": _append,
}


def _run(case: dict[str, Any]) -> dict[str, Any]:
    _DA_HITS.clear()
    fn = FUNCS[case["fn"]]
    args = [core.dec(a) for a in case.get("args", [])]
    raw_kwargs = case.get("kwargs", {})
    kwargs = {k: core.dec(v) for k, v in raw_kwargs.items() if k != "audio"}
    if "audio" in raw_kwargs:
        kwargs["audio"] = _audio_of(raw_kwargs["audio"])
    try:
        result = fn(*args, **kwargs)
    except Exception as exc:  # noqa: BLE001 - golden ghi mọi ngoại lệ Python
        out = {**case, "raises": core._exc(exc)}
    else:
        out = {**case, "ok": core.enc(result)}
    if _DA_HITS or _nonstr_uid(case.get("args", [])) or _nonstr_uid(raw_kwargs):
        out["rust_expect"] = "unsupported:D-A"
    return out


# ---------------------------------------------------------------- ca viết tay + thu từ bài thật

def _load_hand_cases() -> list[dict[str, Any]]:
    if not CASES_HAND.is_file():
        return []
    return json.loads(CASES_HAND.read_text(encoding="utf-8"))


def _real_visuals() -> list[Path]:
    roots = [
        REPO / "tests" / "golden_lessons" / "fixtures",
        REPO / "apps" / "opencut" / "apps" / "intro" / "scenes",
    ]
    out: list[Path] = []
    for root in roots:
        out += sorted(p for p in root.rglob("*.visuals.json") if p.is_file())
    return out


def _harvest_real() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []
    for path in _real_visuals():
        rel = path.relative_to(REPO).as_posix()
        doc = json.loads(path.read_text(encoding="utf-8-sig"))
        scenes = doc.get("scenes") if isinstance(doc, dict) else doc
        if not isinstance(scenes, list):
            continue
        cases.append({"id": f"real:{rel}:all", "fn": "enrich_scenes", "args": [core.enc(scenes)],
                      "kwargs": {"outfit": ASPECT_OUTFIT}})
        for i, sc in enumerate(scenes):
            cases.append({"id": f"real:{rel}#{i}:noaudio", "fn": "enrich_scene", "args": [core.enc(sc)],
                          "kwargs": {"index": i, "outfit": ASPECT_OUTFIT}})
            cases.append({"id": f"real:{rel}#{i}:audio", "fn": "enrich_scene", "args": [core.enc(sc)],
                          "kwargs": {"index": i, "outfit": ASPECT_OUTFIT, "audio": _fake_json(FAKE_UTTS)}})
    return cases


# ---------------------------------------------------------------- fuzz

TEMPLATES = ("vn", "title", "compare", "grammar", "chart", "examples", "practice", "email", "custom_scene",
             "cards", "drill", "other")
STYLES = ("chalkboard", "cards", "plain", None)
OUTFIT_POOL = tuple(presets.OUTFITS) + ("nope",)


def _num(rng: random.Random) -> Any:
    r = rng.random()
    if r < 0.8:
        return round(rng.uniform(-1.0, 12.0), rng.choice([0, 1, 2, 3, 4]))
    if r < 0.86:
        return rng.choice([0, 1, 3, -2])
    if r < 0.9:
        return rng.choice([True, False])
    if r < 0.95:
        return rng.choice(["1.5", "0", "-2"])
    if r < 0.98:
        return None
    return [1]


def _uid(rng: random.Random) -> Any:
    r = rng.random()
    if r < 0.9:
        return f"u{rng.randint(0, 5)}"
    if r < 0.95:
        return None
    return rng.choice([7, True])


def _line(rng: random.Random) -> Any:
    r = rng.random()
    if r < 0.7:
        return rng.randint(-1, 5)
    if r < 0.8:
        return None
    return rng.choice([True, "2", 1.0])


def _ink(rng: random.Random) -> dict[str, Any]:
    d: dict[str, Any] = {"type": rng.choice(["write", "kanji", "other"]), "cue": _num(rng)}
    if rng.random() < 0.6:
        d["duration"] = _num(rng)
    if rng.random() < 0.6:
        d["anchor_ref"] = {"utterance_id": _uid(rng)} if rng.random() < 0.9 else "junk"
    return d


def _scene(rng: random.Random) -> dict[str, Any]:
    sc: dict[str, Any] = {}
    if rng.random() < 0.9:
        sc["template"] = rng.choice(TEMPLATES)
    if rng.random() < 0.3:
        sc["background"] = rng.choice(["", "x.webp", None, 0])
    if rng.random() < 0.2:
        sc["hide_sprite"] = rng.choice([True, False, 0, ""])
    if rng.random() < 0.2:
        sc["sprite"] = rng.choice(["s.png", ""])
    if rng.random() < 0.3:
        sc["cue"] = rng.choice([0, 1, 3, -1, 2, True, "1", None])
    if rng.random() < 0.3:
        sc["accent"] = rng.choice([True, False, ""])
    if rng.random() < 0.3:
        sc["accent_at"] = _num(rng)
    if rng.random() < 0.3:
        sc["think"] = _num(rng)
    if rng.random() < 0.3:
        sc["delay"] = _num(rng)
    if rng.random() < 0.25:
        sc["ring"] = {"at": _num(rng)} if rng.random() < 0.9 else "x"
    if rng.random() < 0.2:
        sc["callout"] = rng.choice(["yes", "", None])
    if rng.random() < 0.3:
        sc["options"] = rng.choice([["a", "b"], "abc", {}, [], 3, None, ["a"]])
    if rng.random() < 0.25:
        if rng.random() < 0.5:
            sc["ink"] = _ink(rng)
        else:
            sc["ink"] = [_ink(rng) for _ in range(rng.randint(0, 3))] + [rng.choice(["junk", 3])]
    if rng.random() < 0.3:
        board: dict[str, Any] = {"style": rng.choice(STYLES)}
        if rng.random() < 0.6:
            board["rows"] = [{"atLine": _line(rng)} if rng.random() < 0.8 else "x"
                             for _ in range(rng.randint(0, 4))]
        if rng.random() < 0.5:
            board["drills"] = [{"atLine": _line(rng), "mode": rng.choice(["quiz", None]),
                                "answerLine": rng.choice([None, _line(rng)])}
                               for _ in range(rng.randint(0, 4))]
        sc["board"] = board
    if rng.random() < 0.3:
        anchor: dict[str, Any] = {}
        if rng.random() < 0.6:
            anchor["beats"] = [_num(rng) for _ in range(rng.randint(0, 5))]
        if rng.random() < 0.5:
            anchor["duration_s"] = _num(rng)
        if rng.random() < 0.5:
            trig: dict[str, Any] = {}
            if rng.random() < 0.7:
                trig["line_cut"] = {"at_s": _num(rng), "utterance_id": _uid(rng)}
            if rng.random() < 0.7:
                trig["red_circle"] = {"at_s": _num(rng), "utterance_id": _uid(rng)}
            anchor["triggers"] = trig
        sc["anchor"] = anchor
    if rng.random() < 0.25:
        sc["sfx"] = [{"kind": rng.choice(enr.SFX_KINDS + ("bogus",)), "at_s": _num(rng),
                      "utterance_id": _uid(rng)} for _ in range(rng.randint(0, 3))]
    if rng.random() < 0.05:
        sc["sfx"] = rng.choice(["abc", {"k": 1}, 3])
    return sc


def _audio_json(rng: random.Random) -> Any:
    if rng.random() < 0.3:
        return None
    return _fake_json(rng.randint(0, 8))


def _fuzz_cases(rng: random.Random) -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []
    for i in range(FUZZ_SCENES):
        kw: dict[str, Any] = {"index": rng.randint(0, 3), "outfit": rng.choice(OUTFIT_POOL)}
        audio = _audio_json(rng)
        if audio is not None:
            kw["audio"] = audio
        cases.append({"id": f"fuzz:enrich_scene:{i}", "fn": "enrich_scene",
                      "args": [core.enc(_scene(rng))], "kwargs": kw})
    for i in range(FUZZ_LINES):
        kw = {"line_idx": rng.choice([0, 1, 2, 4, -1, 9, True])}
        audio = _audio_json(rng)
        if audio is not None:
            kw["audio"] = audio
        cases.append({"id": f"fuzz:line_offset:{i}", "fn": "_line_offset_s",
                      "args": [core.enc(_scene(rng))], "kwargs": kw})
        cases.append({"id": f"fuzz:utt_for_line:{i}", "fn": "_utterance_for_line",
                      "args": [core.enc(_scene(rng))],
                      "kwargs": {"line_idx": rng.randint(-1, 4), **({"audio": audio} if audio else {})}})
    for i in range(FUZZ_APPEND):
        existing = [{"kind": rng.choice(enr.SFX_KINDS), "at_s": _num(rng), "at_reveal": rng.random() < 0.3}
                    for _ in range(rng.randint(0, 4))]
        kw = {"kind": rng.choice(enr.SFX_KINDS + ("bogus",)), "at_s": _num(rng),
              "at_reveal": rng.random() < 0.3}
        if rng.random() < 0.5:
            kw["utterance_id"] = _uid(rng)
        if rng.random() < 0.5:
            kw["duration_s"] = _num(rng)
        cases.append({"id": f"fuzz:append:{i}", "fn": "_append_sfx", "args": [existing], "kwargs": kw})
    for i in range(FUZZ_ROUND):
        val = rng.choice([rng.uniform(-3.0, 3.0), round(rng.uniform(0.0, 5.0), 3) + 0.0005, 2.0005,
                          0.0015, 1, 2.5, True, "2.5"])
        cases.append({"id": f"fuzz:round3:{i}", "fn": "_round3", "args": [val], "kwargs": {}})
    return cases


# ---------------------------------------------------------------- ghi / kiểm

def _check_finite(value: Any, where: str) -> None:
    if isinstance(value, float) and not math.isfinite(value):
        raise SystemExit(f"{where}: golden chứa số không hữu hạn (Rust không đọc được NaN/Infinity)")
    if isinstance(value, dict):
        for v in value.values():
            _check_finite(v, where)
    elif isinstance(value, list):
        for v in value:
            _check_finite(v, where)


def build() -> dict[Path, bytes]:
    rng = random.Random(f"{SEED}:enrichment")
    cases = _load_hand_cases() + _harvest_real() + _fuzz_cases(rng)
    results = [_run(c) for c in cases]
    ids = [c["id"] for c in results]
    dup = sorted({i for i in ids if ids.count(i) > 1})
    if dup:
        raise SystemExit(f"id ca trùng: {dup[:5]}")
    for c in results:
        _check_finite(c, c["id"])
    header = {
        "generator": "tools/gen_vislib_enrichment_golden.py",
        "source_sha256": {name: core._sha(OPENCUT / "scripts" / "vislib" / name) for name in SOURCES},
        "seed": SEED,
        "constants": {"SFX_KINDS": list(enr.SFX_KINDS)},
    }
    return {EXPECTED: core._dump({**header, "cases": results})}


def main(argv: list[str]) -> int:
    if hasattr(sys.stdout, "reconfigure"):  # console Windows (cp1252) không in được tiếng Việt
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")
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
                print(f"LỆCH {rel}", file=sys.stderr)
                drift.append(rel)
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        n_cases = len(json.loads(data.decode("utf-8"))["cases"])
        n_da = sum(1 for c in json.loads(data.decode("utf-8"))["cases"] if c.get("rust_expect"))
        print(f"OK {rel}: {n_cases} ca ({n_da} ca D-A)")
    if drift:
        print("LỆCH golden enrichment. Chạy `python tools/gen_vislib_enrichment_golden.py` rồi commit.",
              file=sys.stderr)
        return 1
    print("OK: golden khớp." if args.check else "Đã ghi golden.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
