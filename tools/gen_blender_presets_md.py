#!/usr/bin/env python3
"""Sinh `workspace/gemini-drive-pack/01_QUY-TAC/blender-presets.md` từ `packages/izumi_blender/presets/presets.json`.

Nguồn: presets.json, file mẫu cùng thư mục, bảng CAMERA_PRESETS và PROP_GLBS của `blender/shot.py` (đọc bằng ast,
không cần bpy). Không sửa file .md bằng tay; sửa nguồn rồi chạy lại.

    python tools/gen_blender_presets_md.py                    # ghi file trong gói Drive
    python tools/gen_blender_presets_md.py --out <file>       # ghi ra file khác (build_pack.ps1 dùng)
    python tools/gen_blender_presets_md.py --check [--out f]  # CI: exit 1 nếu file lệch nguồn
"""
from __future__ import annotations

import argparse
import ast
import json
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
PRESETS_JSON = REPO / "packages" / "izumi_blender" / "presets" / "presets.json"
SHOT_PY = REPO / "packages" / "izumi_blender" / "blender" / "shot.py"
DEFAULT_OUT = REPO / "workspace" / "gemini-drive-pack" / "01_QUY-TAC" / "blender-presets.md"
# Prop vẽ bằng code trong shot.py (không có .glb): xem nhánh `kind == "..."` trong build_prop.
PROCEDURAL_KINDS = ("mug", "book", "clock", "sign", "box")


def _cell(text: object) -> str:
    return str(text).replace("|", "\\|").replace("\n", " ")


def render(root: Path = REPO) -> str:
    registry = json.loads((root / "packages" / "izumi_blender" / "presets" / "presets.json").read_text(encoding="utf-8"))
    shot_py = root / "packages" / "izumi_blender" / "blender" / "shot.py"
    cameras = _shot_table(shot_py, "CAMERA_PRESETS")
    prop_glbs = _shot_table(shot_py, "PROP_GLBS")

    lines = [
        "# Preset Blender (tự sinh, KHÔNG sửa tay)",
        "",
        "Nguồn: `packages/izumi_blender/presets/presets.json` và file mẫu cùng thư mục.",
        "Sinh bởi `tools/gen_blender_presets_md.py` (chạy qua `build_pack.ps1`).",
        "",
        "| Tên preset | Thời lượng (s) | Góc quay | Safe zone | Ánh sáng | Prop | Mô tả |",
        "|---|---|---|---|---|---|---|",
    ]
    for entry in registry:
        spec = json.loads((root / entry["template"]).read_text(encoding="utf-8"))
        kinds = ", ".join(p["kind"] for p in spec.get("props", [])) or "—"
        atmos = spec.get("atmosphere", {}).get("preset", "—")
        lines.append(
            f"| `{_cell(entry['name'])}` | {entry['duration']} | `{_cell(entry['camera_preset'])}` | "
            f"`{_cell(entry['safe_zone'])}` | `{_cell(atmos)}` | {_cell(kinds)} | {_cell(entry['title'])} |"
        )

    lines += ["", "## Góc quay có sẵn (`camera.preset`)", ""]
    lines += [f"- `{name}`" for name in cameras]

    lines += ["", "## Prop `.glb` có sẵn (`kind` → file trong `assets/props/`)", ""]
    lines += [f"- `{kind}` → `{file}`" for kind, file in prop_glbs.items()]
    lines += ["", "Prop vẽ bằng code (không có `.glb`): " + ", ".join(f"`{k}`" for k in PROCEDURAL_KINDS) + "."]
    return "\n".join(lines) + "\n"


def _shot_table(path: Path, name: str) -> dict:
    tree = ast.parse(path.read_text(encoding="utf-8"))
    for node in tree.body:
        if isinstance(node, ast.Assign) and any(isinstance(t, ast.Name) and t.id == name for t in node.targets):
            return ast.literal_eval(node.value)
    raise ValueError(f"shot.py không có bảng {name}")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", type=Path, default=DEFAULT_OUT)
    ap.add_argument("--check", action="store_true", help="không ghi; exit 1 nếu file lệch nguồn")
    args = ap.parse_args(argv)
    want = render(REPO)
    if args.check:
        if not args.out.is_file():
            print(f"thiếu {args.out}: chạy tools/gen_blender_presets_md.py", file=sys.stderr)
            return 1
        if args.out.read_text(encoding="utf-8") != want:
            print(f"{args.out} lệch presets.json: chạy tools/gen_blender_presets_md.py rồi commit", file=sys.stderr)
            return 1
        print(f"ok {args.out}")
        return 0
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(want, encoding="utf-8", newline="\n")
    print(f"ok {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
