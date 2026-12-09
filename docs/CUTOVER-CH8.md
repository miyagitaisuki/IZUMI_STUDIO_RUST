# Sổ tay Đóng gói `izumi.exe` & Cắt Python Điều phối (Chặng 8)

Tài liệu này khóa quy trình build bản phát hành `izumi.exe`, tiêu chí **10 bài thật liên tiếp** trước khi gỡ bỏ lớp điều phối Python, và danh mục đồng bộ tài liệu toàn dự án.

## 1. Build bản phát hành `izumi.exe`

Workspace đã cấu hình `[profile.release]` trong `Cargo.toml` (`lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`):

```powershell
# Build binary phát hành tối ưu
cargo build --release -p izumi-cli

# Xác minh môi trường sản xuất (FFmpeg, ffprobe, bun, node, npm, git, blender, GPU, AivisSpeech :10101)
.\target\release\izumi.exe doctor
```

Bản phát hành gồm 1 file `izumi.exe` đi kèm Remotion bundle (`apps/opencut/apps/intro`) và 4 dịch vụ thật đã ghim (`AivisSpeech :10101`, `textts :8000`, `imeji_v2 :8002`, `Blender 4.5.17 LTS`).

## 2. Điều kiện cắt Python điều phối (10 bài thật liên tiếp)

> **Cổng duyệt bắt buộc:** Tuyệt đối **không xóa** `4_build.py`, phần điều phối của `opencut_ptc.py`, hay `vislib` Python cho tới khi hoàn tất đủ **10/10 bài thật liên tiếp** dưới đây (không lệch QC, không cần sửa tay) và được thầy duyệt.

| # | Mã bài | Định dạng (`visuals.toml` / `.py`) | `izumi parity` / Audio QC (`LUFS`, `dBTP`) | Khung đen / Lệch frame | Kết luận |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `try-n2-1-8` | `visuals.toml` | Hydrogen `82/100 PASS`; `-16.0 LUFS` / `-2.2 dBFS` (Short: `-15.7 LUFS` / `-4.0 dBFS`) | `0 / 0` | Đạt (2026-12-08) |
| 2 | `...` | `visuals.toml` | `...` | `0 / 0` | Chờ chạy |
| 3 | `...` | `visuals.toml` | `...` | `0 / 0` | Chờ chạy |
| 4 | `...` | `visuals.toml` | `...` | `0 / 0` | Chờ chạy |
| 5 | `...` | `visuals.toml` | `...` | `0 / 0` | Chờ chạy |
| 6 | `...` | `visuals.toml` | `...` | `0 / 0` | Chờ chạy |
| 7 | `...` | `visuals.toml` | `...` | `0 / 0` | Chờ chạy |
| 8 | `...` | `visuals.toml` | `...` | `0 / 0` | Chờ chạy |
| 9 | `...` | `visuals.toml` | `...` | `0 / 0` | Chờ chạy |
| 10 | `...` | `visuals.toml` | `...` | `0 / 0` | Chờ chạy |

## 3. Checklist sau khi đạt 10/10 bài & thầy duyệt cắt

- [x] Xóa lớp điều phối Python cũ (`apps/opencut/pipeline/4_build.py`, `apps/opencut/scripts/opencut_ptc.py`, `apps/opencut/pipeline/2b_gen_assets.py` — PR #138; giữ `vislib` Python tới khi ngừng nhận `make_visuals.py`).
- [x] Giữ lại các dịch vụ AI/render chuyên dụng (`services/textts`, `services/imeji`, `packages/izumi_blender`, Remotion `apps/opencut/apps/intro`, `whisper_sidecar.py`).
- [x] Cập nhật đồng bộ: `CLAUDE.md` ➔ `AGENTS.md` (`python tools/sync_agent_rules.py --check`), `video-pipeline.md`, `SKILL.md` và bản sao trong `workspace/gemini-drive-pack/` (PR #139; chạy `upload_pack.ps1 -Update` trên Windows để đẩy lên Drive).
- [ ] Chạy toàn bộ CI (`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `check_rust_arch.py`, `check_rust_guardrails.ps1`) xác nhận xanh 100%.

<!-- BEGIN:HANDOVER-DB-SNAPSHOT -->
## Snapshot Quality DB (`izumi gate handover`)

- **Nguồn DB:** `D:\AI\izumi-studio-rust\workspace\opencut.db`
- **Baseline (`japanese_lesson_v1` v1.1):** median `82.5/100` (min `80`, max `85`, n=2)

### Bảng điểm bài học mới nhất

| Bài học | Profile | Điểm | Verdict | Override | Run ID | Cập nhật |
|---|---|---:|---|---|---|---|
| `try-n2-1-8` | `japanese_lesson_v1` | 85/100 | PASS | - | `41b9fe6a` | `2026-12-08T11:28:52.502588600+00:00` |
| `try-n2-9-15` | `japanese_lesson_v1` | 81/100 | PASS | - | `e79d88d0` | `2026-12-08T01:13:37.842994600+00:00` |

### Override & Nợ kỹ thuật cần xử lý

- Không có bài nào đang override hoặc FAIL/PENDING.
<!-- END:HANDOVER-DB-SNAPSHOT -->
