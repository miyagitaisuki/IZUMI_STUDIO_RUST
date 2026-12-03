# Golden Lessons — Bộ Bài Chuẩn Đối Chiếu (Chặng 0 · Mục 0.1)

Thư mục này lưu **dấu vân tay golden** (`plan.<stage>.json`, `_build_timing.json`, `metrics.json`) do đường chạy Python chuẩn (`IMEJI_STUDIO/pipeline/4_build.py`) sinh ra để kiểm chứng tương đương (parity) cho mọi chặng port sang Rust (`IZUMI_STUDIO_RUST`).

> **Quy tắc tuyệt đối:**
> 1. **KHÔNG commit file media lớn** (`.mp4`, `.wav`, `.png` nặng) vào Git. Chỉ commit JSON chỉ số và kế hoạch build.
> 2. **Golden trước, code sau:** Chỉ Python (đường chạy sản xuất hiện tại) được phép sinh golden gốc. Rust chỉ được thay thế bước Python khi khớp golden theo ngưỡng quy định bên dưới.

## 1. Danh sách 4 bài chuẩn

| # | Mã bài (`lesson_id`) | Vai trò kiểm thử | Lý do chọn | Trạng thái golden |
| :-: | :--- | :--- | :--- | :-: |
| 1 | `try-n2-48-52` | Bài thật có overlay | Bài sản xuất đầy đủ, kiểm tra overlay/timeline thực tế và cảnh nhiều lớp | `PARTIAL` (có `plan.*.json` + `metrics.json`) |
| 2 | `try-n2-1-8` | Bài chuẩn `lane: creative` 50/50 | 40 cảnh (20 `custom_scene` / 20 `vislib`), 6 TSX trong `custom_scenes/`, có `handoff.json` | `PARTIAL` (có `plan.*.json` + `metrics.json`) |
| 3 | `channel-intro-vn` | Micro-lesson (< 120s) | Thời lượng ~88.1s (`< 120s`), kích hoạt nhánh rẽ micro-lesson trong `4_build.py`, chạy nhanh khi lặp phát triển | `PARTIAL` (có `metrics.json` partial) |
| 4 | `short-blender-sample` | Bài có Short + Blender shot | Fixture tại `tests/golden_lessons/fixtures/short-blender-sample/` (`*.short.visuals.json` có cảnh `grammar` + `blender_shots/b0_office.json`), kiểm tra nhánh cắt Short (`_short_cue`) và cache/lease Blender shot (`_shot_key`) | `PARTIAL` (có `plan.*.json` từ fixture) |

## 2. Cấu trúc thư mục mỗi bài

```text
tests/golden_lessons/
├── README.md
└── <lesson_id>/
    ├── plan.full.json        # Sinh từ: python pipeline/4_build.py <lesson> --plan-json
    ├── plan.preview.json     # Sinh từ: python pipeline/4_build.py <lesson> --stage preview --plan-json
    ├── _build_timing.json    # Baseline thời gian từng bước + đỉnh VRAM/RAM (RTX 5060 Ti)
    └── metrics.json          # Sinh từ: python tools/capture_lesson_golden.py <lesson_dir> --out ...
```

## 3. Ngưỡng khớp Golden (Parity Thresholds)

- **Dữ liệu có cấu trúc** (`plan.*.json`, `visuals.json`, `project.json`, `markers.json`, chuỗi lệnh FFmpeg):
  - Khớp **100% SHA-256** sau khi chuẩn hóa JSON (sắp xếp khoá, làm tròn số thực 6 chữ số thập phân, chuẩn hóa `-0.0` → `0.0`).
- **Media đầu ra** (`.wav`, `.mp4`):
  - Thời lượng: **±1 frame**
  - Độ lớn tích hợp (Integrated Loudness): **±0.5 LUFS**
  - Đỉnh thực (True Peak): **±0.5 dBTP**
  - Hình ảnh khung mẫu (10% / 50% / 90%): khớp SHA-256 khung mẫu (khi cùng bộ mã hóa) hoặc **SSIM ≥ 0.98**
  - Kết luận `lesson_qc`: **khớp tuyệt đối** (`PASSED` / `FAILED`)
