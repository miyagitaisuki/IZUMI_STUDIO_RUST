# Cây asset giả cố định cho golden vislib nền (Chặng 4 · 4.3a). File rỗng có chủ đích.
# Thêm/bớt file ở đây thì chạy lại `python tools/gen_vislib_core_golden.py`.
# `_assets_tree.json`: cây asset cho `asset_index` (đường dẫn tương đối gốc repo + mtime cố định). Bộ sinh dựng
# cây này trong thư mục tạm (file rỗng, `os.utime`); test Rust dựng lại y hệt trong `CARGO_TARGET_TMPDIR`.

# `timelock/` (4.3b): `cases.json` viết tay (25 ca), `expected.json` do bộ sinh ghi thêm (fuzz, nguồn file trên thư mục tạm dựng từ JSON trong ca). `save` ghi LF.
