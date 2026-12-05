"""Sinh `assets.json`: danh sách tài nguyên đã tồn tại khi golden được sinh.

Chạy từ gốc repo:  python tests/golden_lessons/fixtures/vislib_ops/gen_assets.py

Nguồn: mọi chuỗi đường dẫn tài nguyên trong `*/expected/*.json`, cộng `lottie/<accent>.json` cho accent đã dùng.
Test Rust (`tests/vislib_ops_replay.rs`) dựng FakeAssets từ file này, nên không đọc đĩa và chạy được trên mọi máy.
"""

import json
import glob
import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))
EXT = re.compile(r"\.(png|webp|jpg|jpeg|mp4|mp3|wav|json|tsx|svg|gif)$", re.I)
ASCII_PATH = re.compile(r"[A-Za-z0-9_\-./]+")


def walk(v, key, files, accents):
    if isinstance(v, dict):
        for k, x in v.items():
            walk(x, k, files, accents)
    elif isinstance(v, list):
        for x in v:
            walk(x, key, files, accents)
    elif isinstance(v, str):
        if key == "accent" and v:
            accents.add(v)
        if ("/" in v or EXT.search(v)) and ASCII_PATH.fullmatch(v):
            files.add(v)


def main():
    files, accents = set(), set()
    # Ops ghi lại cả sprite/nền đã resolve khi sinh (ví dụ O01_happy có, O01_cheer có thể không có ở máy khác).
    sources = glob.glob(os.path.join(HERE, "*", "expected", "*.json"))
    sources += glob.glob(os.path.join(HERE, "*", "*.visuals.ops.json"))
    for path in sources:
        with open(path, encoding="utf-8") as f:
            walk(json.load(f), None, files, accents)
    for a in accents:
        files.add("lottie/%s.json" % a)
    files.add("lottie/.keep")  # đảm bảo thư mục lottie tồn tại dù golden không dùng accent nào
    doc = {
        "_note": "Tài nguyên đã tồn tại khi sinh golden (đường dẫn tương đối với apps/intro/public). "
                 "Sinh lại: python tests/golden_lessons/fixtures/vislib_ops/gen_assets.py",
        "files": sorted(files),
    }
    out = os.path.join(HERE, "assets.json")
    with open(out, "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(doc, ensure_ascii=False, indent=1) + "\n")
    print("assets.json:", len(doc["files"]), "tệp")


if __name__ == "__main__":
    main()
