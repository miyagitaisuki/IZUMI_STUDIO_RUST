#!/usr/bin/env python3
"""Sinh golden khóa shot Blender (Chặng 3 · 3.4) từ `apps/opencut/pipeline/4_build.py:_shot_key`.

    python tools/gen_blender_key_golden.py           # ghi fixture + expected/key.json
    python tools/gen_blender_key_golden.py --check   # không ghi; exit 1 nếu fixture đã commit lệch Python hiện tại

Mỗi ca là một cây `root/` đầy đủ (giống bố cục thật): `root/packages/izumi_blender/*.py`,
`root/apps/opencut/lessons/demo/blender_shots/s1.json`, và các file tài sản.
Rust (`crates/izumi-pipeline/tests/blender_key_parity.rs`) phải tính đúng khóa này. Không sửa golden tay.
Chỉ dùng thư viện chuẩn.
"""
from __future__ import annotations

import argparse
import importlib.util
import json
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
BUILD_PY = REPO / "apps" / "opencut" / "pipeline" / "4_build.py"
CASES_DIR = REPO / "crates" / "izumi-pipeline" / "tests" / "parity_blender"
SPEC_REL = "apps/opencut/lessons/demo/blender_shots/s1.json"

_PKG_BASE = {
    "__init__.py": "",
    "cli.py": "# cli\nprint('shot')\n",
    "blender/shot.py": "def main():\n    return 0\n",
}
_ASSETS_BASE = {
    "apps/opencut/lessons/demo/assets/bg.png": "BG-v1\n",
    "assets/logo.png": "LOGO-v1\n",
}
_SPEC_BASE = {
    "duration": 3.0,
    "background": {"image": "../assets/bg.png"},
    "layers": [
        {"image": "../../../../../assets/logo.png", "depth": 1},
        {"image": "missing/none.png"},
    ],
}


def _variant(**overrides) -> dict:
    """Trả về (py, assets, spec) cho một ca; overrides thay phần tương ứng."""
    return {
        "py": overrides.get("py", dict(_PKG_BASE)),
        "assets": overrides.get("assets", dict(_ASSETS_BASE)),
        "spec": overrides.get("spec", json.loads(json.dumps(_SPEC_BASE))),
    }


CASES: dict[str, dict] = {
    "basic": _variant(),
    "asset_content_changed": _variant(assets={**_ASSETS_BASE, "apps/opencut/lessons/demo/assets/bg.png": "BG-v2\n"}),
    "root_asset_changed": _variant(assets={**_ASSETS_BASE, "assets/logo.png": "LOGO-v2\n"}),
    "package_source_changed": _variant(py={**_PKG_BASE, "cli.py": "# cli v2\nprint('shot')\n"}),
    "spec_changed": _variant(spec={**_SPEC_BASE, "duration": 4.0}),
    "missing_asset_ignored": _variant(spec={**_SPEC_BASE, "layers": [{"image": "missing/none.png"}]}),
}


def _tree(case: dict) -> dict[str, str]:
    files: dict[str, str] = {}
    for rel, text in case["py"].items():
        files[f"root/packages/izumi_blender/{rel}"] = text
    for rel, text in case["assets"].items():
        files[f"root/{rel}"] = text
    files[f"root/{SPEC_REL}"] = json.dumps(case["spec"], ensure_ascii=False, indent=2) + "\n"
    return files


def _load_build_module():
    spec = importlib.util.spec_from_file_location("izumi_build_4", BUILD_PY)
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _generate(out_root: Path, build) -> dict[str, str]:
    """Ghi cây fixture vào `out_root/<ca>/` và trả về {đường dẫn tương đối: nội dung} để so/ghi."""
    produced: dict[str, str] = {}
    for name, case in CASES.items():
        case_dir = out_root / name
        for rel, text in _tree(case).items():
            path = case_dir / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8", newline="\n")
            produced[f"{name}/{rel}"] = text
        root = case_dir / "root"
        key = build._shot_key(case_dir / "root" / SPEC_REL, root=root)
        payload = json.dumps({"key": key}, indent=2) + "\n"
        (case_dir / "expected").mkdir(parents=True, exist_ok=True)
        (case_dir / "expected" / "key.json").write_text(payload, encoding="utf-8", newline="\n")
        produced[f"{name}/expected/key.json"] = payload
    return produced


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="so với fixture đã commit, không ghi file")
    args = parser.parse_args(argv)
    build = _load_build_module()

    if not args.check:
        CASES_DIR.mkdir(parents=True, exist_ok=True)
        # Dọn ca cũ để không còn fixture mồ côi.
        for stale in CASES_DIR.iterdir() if CASES_DIR.exists() else []:
            if stale.is_dir() and stale.name not in CASES:
                import shutil
                shutil.rmtree(stale)
        _generate(CASES_DIR, build)
        print(f"[gen_blender_key_golden] đã ghi {len(CASES)} ca vào {CASES_DIR}")
        return 0

    with tempfile.TemporaryDirectory() as tmp:
        produced = _generate(Path(tmp), build)
    drift = []
    for rel, text in produced.items():
        committed = CASES_DIR / rel
        if not committed.is_file() or committed.read_text(encoding="utf-8") != text:
            drift.append(rel)
    if drift:
        print("[gen_blender_key_golden] LỆCH golden (chạy không --check để sinh lại):", file=sys.stderr)
        for rel in drift:
            print(f"  - {rel}", file=sys.stderr)
        return 1
    print(f"[gen_blender_key_golden] khớp: {len(CASES)} ca")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
