# Izumi Quality Engine — Kiến trúc & Chuẩn lệnh (Q1 + Q2 + Q3)

Tài liệu chuẩn dùng chung cho cả 3 trợ lý (**Claude Code**, **Izumi / Antigravity**, **Nagi / Gemini App**) về hệ thống đánh giá chất lượng đa phương thức của Izumi Studio.

---

## 1. Kiến trúc 3 tầng (Q1 → Q2 → Q3)

1. **Q1 — Style Profile Packs & Multi-Modal Scorecard (`crates/izumi-gate`):**
   - `izumi_gate::rubric`: 4 profile TOML tích hợp sẵn (`japanese_lesson_v1`, `code_review_v1`, `personal_memory_pet`, `experimental`), hỗ trợ override từ thư mục `--rubrics-dir`.
   - `parse_rubric_toml`: kiểm tra fail-closed (`#[serde(deny_unknown_fields)]`), kiểm tra tên profile, `version`, `min_total_score <= 100`, giới hạn tỉ lệ và tổng trọng số các pillar.
   - `RubricMode`: `enforce` (chặn khi dưới ngưỡng/floor) hoặc `advisory` (chỉ cảnh báo, không chặn theo điểm thẩm mỹ; technical gate vẫn áp dụng).
   - `izumi_gate::scorecard`: `evaluate_media_budget` (kiểm tra định mức Blender 3D, ảnh AI, illustration, audio/SFX, tỉ lệ text-only và tái sử dụng ảnh), `check_asset_contract` (đối chiếu contract Director vs Coder), `evaluate_scorecard`, `render_scorecard_markdown`.

2. **Q2 — Telemetry Ledger & Hidden Tier-2 Gate (`crates/izumi-db`, `crates/izumi-pipeline`):**
   - `izumi_db::quality`: bảng SQLite `quality_scores` lưu lịch sử điểm, trạng thái và baseline (`quality_baseline` theo cửa sổ trung vị `DEFAULT_BASELINE_WINDOW = 5` cho cùng `(profile, rubric_version)`).
   - `izumi_pipeline::quality_gate`: `run_hidden_quality_gate` chạy sau `--stage preview`:
     1. Giải phóng `GpuLeaseGuard` để nhường VRAM/RAM (16 GB) trước khi gọi Critic.
     2. Chạy kiểm tra Tier-1 offline trong `izumi-gate` (media budget + asset contract). Nếu fail ở chế độ `enforce` thì short-circuit ngay, không tốn token Critic.
     3. Gọi Blind Critic HTTP endpoint (không kèm lịch sử chat của producer; timeout mặc định `DEFAULT_CRITIC_TIMEOUT_SECS = 60` giây).
     4. Ghi `Scorecard` vào `izumi-db` (`quality_scores`) và so sánh với baseline lịch sử.
     5. Fail-closed về `QualityGateStatus::PendingHumanReview` khi lỗi mạng/API.

3. **Q3 — CLI & CI Rubric Guard (`crates/izumi-cli`, `.github/scripts/check_rubric_guard.sh`):**
   - Lệnh CLI trong `izumi gate` (`crates/izumi-cli/src/gate_cmd.rs`, `quality_cmd.rs`).
   - CI guard `.github/scripts/check_rubric_guard.sh`: chặn PR trộn sửa `crates/izumi-gate/rubrics/` hoặc `tests/golden_lessons/` chung với code tính năng trừ khi có nhãn `rubric-approved` (và chặn sửa đồng thời script CI guard cùng rubric).

---

## 2. Danh sách lệnh `izumi gate`

### Các lệnh gate tĩnh hiện có
- `izumi gate director <lesson_dir> [--json] [--strict]` — Gate 2 (schema storyboard, cue coverage, thứ tự Short, creative lane).
- `izumi gate coder <lesson_dir> [--json] [--strict] [--presets-file <path>]` — Gate 3 (TSX AST safety, `presets.OVERLAY`, SHA-256, cân bằng 50/50).
- `izumi gate approve-tsx <lesson_dir> [--yes]` — Duyệt `custom_scenes/**/*.tsx` và ghi `build/.approved_tsx_hash` (không có `--yes` chỉ xem trước).
- `izumi gate all <lesson_dir> [--json] [--strict] [--presets-file <path>]` — Chạy cả Gate 2 và Gate 3.

### Các lệnh Quality Engine mới (Q3)
- `izumi gate profiles [--rubrics-dir <dir>] [--json]`
  - Liệt kê các rubric profile hiện có (mặc định đọc 4 profile built-in, hoặc override từ `--rubrics-dir`).
- `izumi gate score <lesson_dir> [OPTIONS]`
  - Chạy Quality Engine (Tier-1 offline + Tier-2 Blind Critic + lưu telemetry DB).
  - Tham số chính:
    - `--profile <name>` (mặc định: `japanese_lesson_v1`)
    - `--rubrics-dir <dir>` (thư mục rubric trên đĩa override built-in)
    - `--inventory <file>` (mặc định `<lesson>/build/asset_inventory.json`)
    - `--expected-contract <file>` / `--delivered-contract <file>` (JSON `AssetContract` của Director / Coder)
    - `--db <file>` (mặc định `<lesson>/build/izumi_quality.db`)
    - `--critic-url <url>` (hoặc biến môi trường `IZUMI_CRITIC_URL`)
    - `--critic-key <token>` (hoặc biến môi trường `IZUMI_CRITIC_API_KEY`)
    - `--critic-timeout-secs <n>` (mặc định `60`)
    - `--skip-technical-gate` (bỏ qua Gate 2/3 tĩnh trước khi chấm điểm)
    - `--json` (in toàn bộ `QualityGateOutcome` dạng JSON ra stdout)
- `izumi gate promote-anchor <image_path> --profile <name> [OPTIONS]`
  - Đưa ảnh tham chiếu đã nén vào thư mục anchor của rubric profile.
  - Định dạng hỗ trợ: `.webp`, `.jpg`, `.jpeg`, `.png`; tối đa `MAX_ANCHORS_PER_PROFILE = 3` ảnh/profile.
  - Tham số chính:
    - `--anchors-root <dir>` (mặc định `crates/izumi-gate/rubrics/anchors`)
    - `--max-kb <n>` (mặc định `150` KiB để tránh phình repo Git)
    - `--yes` (bắt buộc để thực sự copy file và cập nhật `anchors.sha256`; mặc định không có `--yes` là dry-run)
