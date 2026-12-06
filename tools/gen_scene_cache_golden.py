#!/usr/bin/env python3
"""Sinh golden cho test parity scene cache (Rust `izumi-pipeline::scene_cache` so với `apps/opencut/scripts/scene_cache.py`).

Ghi `crates/izumi-pipeline/tests/scene_cache_parity/golden.json`. File này tự chứa đầu vào (cảnh, cue, tham số)
và đầu ra Python (hash, kế hoạch, số frame phải render lại), để test Rust không phụ thuộc đường dẫn repo.

Các nhóm ca:
- `canonical_floats`: `canonical_json` trên số thực theo đúng `json.dumps` của Python (repr, mũ `e-07`, `e+16`).
- `scene_hash`: `compute_scene_hash` cho từng cảnh tổng hợp (không có `custom_scene`, nên không phụ thuộc file TSX).
- `plan`: `plan_render` trên hai bài chuẩn; cue tổng hợp tất định (cue i bắt đầu ở 2.5·i giây).
- `edit_one_scene`: warm cache bằng kế hoạch gốc, sửa 1 cảnh, rồi ghi lại cảnh nào phải render lại và tỷ lệ frame
  phải render lại (`rerender_frame_ratio`). Mục tiêu Chặng 5.3: tỷ lệ này ≤ 0.30 (giảm ≥ 70%).

Chạy:
    python tools/gen_scene_cache_golden.py          # sinh lại golden
    python tools/gen_scene_cache_golden.py --check  # CI: đỏ nếu golden đã commit lệch scene_cache.py hiện tại

Chỉ dùng thư viện chuẩn (quy tắc 6). Mọi renderer_version trong golden là "v1" (RENDERER_VERSION cũ); khi đổi sang
băm nội dung (quyết định 2) thì golden vẫn chứa "v1" để đối chiếu, còn code Rust nhận `renderer_fingerprint` làm tham số.
"""
from __future__ import annotations

import argparse
import copy
import json
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "apps" / "opencut" / "scripts"))

import scene_cache as sc  # noqa: E402

OUT = REPO / "crates" / "izumi-pipeline" / "tests" / "scene_cache_parity" / "golden.json"
FIXTURES = {
    "try-n2-48-52": REPO / "tests" / "golden_lessons" / "fixtures" / "vislib" / "try-n2-48-52.visuals.json",
    "biz-mail-ch4-2": REPO / "tests" / "golden_lessons" / "fixtures" / "vislib_ops" / "biz-mail-ch4-2"
    / "expected" / "biz-mail-ch4-2.visuals.json",
}
FLOAT_VALUES = [
    0.1, 2.0, -0.0, 1e-7, 1e16, 1e22, 123456789.125, 1.5e-5, 0.30000000000000004,
    5e-324, 1.7976931348623157e308, 100.0, 0.0001, 2.5, -3.75,
]
RENDERER = "v1"


def synthetic_cues(scenes: list[dict]) -> list[dict]:
    """Cue tất định: cue i bắt đầu ở 2.5·i giây và kéo dài 2.2 giây."""
    last = 0
    for s in scenes:
        last = max(last, int(s.get("cue", 0)), int(s.get("until_cue", 0) or 0))
    return [
        {"start": i * 2.5, "end": i * 2.5 + 2.2, "text": f"c{i}", "translation": ""}
        for i in range(last + 2)
    ]


def plan_record(plan: sc.SceneRenderPlan) -> dict:
    return {
        "total_frames": plan.total_frames,
        "scenes": [
            {
                "scene_index": s.scene_index,
                "start_frame": s.start_frame,
                "end_frame": s.end_frame,
                "duration_frames": s.duration_frames,
                "scene_hash": s.scene_hash,
            }
            for s in plan.scenes
        ],
    }


def plan_for(visuals: dict, cues: list[dict], store: sc.SceneCacheStore) -> sc.SceneRenderPlan:
    return store.plan_render(visuals, cues=cues, renderer_version=RENDERER)


def edit_case(name: str, visuals: dict, cues: list[dict], edit_index: int) -> dict:
    """Warm cache bằng kế hoạch gốc, sửa `title` của một cảnh, rồi đo phần phải render lại."""
    edited = copy.deepcopy(visuals)
    scenes = sorted(edited["scenes"], key=lambda s: int(s.get("cue", 0)))
    scenes[edit_index]["title"] = f"{scenes[edit_index].get('title', '')} (sửa)"
    with tempfile.TemporaryDirectory() as tmp:
        store = sc.SceneCacheStore(Path(tmp) / "scenes")
        original = plan_for(visuals, cues, store)
        for planned in original.scenes:
            store.clip_path(planned.scene_hash).write_bytes(b"x")
        after = plan_for(edited, cues, store)
    misses = [s for s in after.scenes if not s.cached]
    rerender = sum(s.duration_frames for s in misses)
    return {
        "name": name,
        "edit_index": edit_index,
        "rerender_scene_indexes": [s.scene_index for s in misses],
        "rerender_frames": rerender,
        "total_frames": after.total_frames,
        "rerender_frame_ratio": round(rerender / after.total_frames, 4) if after.total_frames else 0.0,
    }


def build() -> dict:
    golden: dict = {"renderer_version": RENDERER, "fps": sc.DEFAULT_FPS}

    golden["canonical_floats"] = {
        "input": {"values": FLOAT_VALUES, "s": "Izumi 泉 ã", "n": None, "b": True,
                  "nested": {"z": 1, "a": [2.5, {"k": None}]}},
        "canonical_json": sc.canonical_json(
            {"values": FLOAT_VALUES, "s": "Izumi 泉 ã", "n": None, "b": True,
             "nested": {"z": 1, "a": [2.5, {"k": None}]}}
        ),
    }

    scene_hash_cases = [
        {
            "name": "title_plain",
            "scene": {"template": "title", "title": "Bài 1", "cue": 0, "until_cue": 1,
                      "background": "scenes/bg/office.webp", "sprite": "izumi-layers:office:smile"},
            "kwargs": {"duration_frames": 90, "audio_segment_hash": "abc123", "fps": 30,
                       "aspect_ratio": "16:9", "pan_parity": 1, "transition_index": 2,
                       "next_scene_fingerprint": "ffee0011", "renderer_version": RENDERER},
        },
        {
            "name": "float_props_and_beats",
            "scene": {"template": "bullets", "items": [0.5, 2.0, 1e-7], "scale": 1.25, "cue": 3},
            "kwargs": {"duration_frames": 45, "audio_segment_hash": "", "fps": 30,
                       "beats": [0.0, 0.5, 1.25, 2.0], "aspect_ratio": "9:16",
                       "captions_slice": [{"text": "こんにちは", "start": 0.0}], "renderer_version": RENDERER},
        },
        {
            "name": "no_overlap_defaults",
            "scene": {"template": "outro", "text": "Hẹn gặp lại", "cue": 9},
            "kwargs": {"duration_frames": 12, "renderer_version": RENDERER},
        },
    ]
    for case in scene_hash_cases:
        case["scene_hash"] = sc.compute_scene_hash(case["scene"], **case["kwargs"])
    golden["scene_hash"] = scene_hash_cases

    plans: dict = {}
    edits: list[dict] = []
    for name, path in FIXTURES.items():
        visuals = json.loads(path.read_text(encoding="utf-8"))
        cues = synthetic_cues(visuals["scenes"])
        with tempfile.TemporaryDirectory() as tmp:
            store = sc.SceneCacheStore(Path(tmp) / "scenes")
            plan = plan_for(visuals, cues, store)
        plans[name] = {"visuals": visuals, "cues": cues, "plan": plan_record(plan)}
        n = len(visuals["scenes"])
        edits.append(edit_case(f"{name}-middle", visuals, cues, n // 2))
        edits.append(edit_case(f"{name}-first", visuals, cues, 0))
    golden["plan"] = plans
    golden["edit_one_scene"] = edits
    return golden


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--check", action="store_true", help="fail if committed golden differs")
    args = parser.parse_args()
    text = json.dumps(build(), ensure_ascii=False, indent=2, sort_keys=True) + "\n"
    if args.check:
        current = OUT.read_text(encoding="utf-8") if OUT.exists() else ""
        if current != text:
            print(f"golden lệch scene_cache.py: chạy lại {Path(__file__).name} rồi xem diff", file=sys.stderr)
            return 1
        print("golden khớp scene_cache.py")
        return 0
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(text, encoding="utf-8")
    print(f"đã ghi {OUT.relative_to(REPO).as_posix()} ({len(text)} byte)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
