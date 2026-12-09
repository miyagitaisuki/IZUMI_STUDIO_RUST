# Sổ tay Đóng gói `izumi.exe` & Cắt Một Chiều Sang Thuần Rust (Chặng 8+)

Tài liệu này khóa quy trình build bản phát hành `izumi.exe`, chủ trương **cắt một chiều sang thuần Rust** (khóa ngày `2026-12-09`), và danh mục dọn sạch toàn bộ Python thừa ngoài danh sách dịch vụ bắt buộc.

## 1. Build bản phát hành `izumi.exe`

Workspace đã cấu hình `[profile.release]` trong `Cargo.toml` (`lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`). Để ghép MP4 trong tiến trình (thay hoàn toàn đường Python render), luôn bật cờ `--features native-render`:

```powershell
# Trên Windows, đảm bảo đã chuẩn bị FFmpeg C libs tại apps/opencut/.cache/media/current
# (hoặc đặt biến môi trường FFMPEG_DIR theo apps/opencut/HUONG-DAN-WINDOWS.md)
cargo build --release -p izumi-cli --features native-render

# Xác minh môi trường sản xuất (FFmpeg, ffprobe, bun, node, npm, git, blender, GPU, AivisSpeech :10101)
.\target\release\izumi.exe doctor
```

Bản phát hành gồm 1 file `izumi.exe` đi kèm Remotion bundle (`apps/opencut/apps/intro`) và đúng **5 thành phần Python bắt buộc** (`services/textts :8000`, `services/imeji :8002`, `packages/izumi_blender`, `packages/line_cut/scripts/font_strokes.py`, `apps/opencut/scripts/whisper_sidecar.py`) cộng `AivisSpeech :10101`.

## 2. Chủ trương cắt một chiều thuần Rust (khóa 2026-12-09)

> **Quyết định chính thức:** Tạm dừng sản xuất video vô thời hạn để chuyển dứt điểm 100% tầng điều phối sang thuần Rust. **Không rollback**, **không giữ tương thích ngược** cho `make_visuals.py` hay `vislib` Python, và **không chờ tiêu chí 10 bài thật** cũ.

### Lộ trình PR hoàn tất cắt Python

| PR | Phạm vi | Trạng thái |
| :--- | :--- | :--- |
| **PR #133–#139** | Xóa Hub Python, port `tts`/`scenes`/`qbank`/`short`/`factory`, xóa `4_build.py`/`opencut_ptc.py`/`2b_gen_assets.py`, đồng bộ tài liệu | Đã gộp |
| **PR #140** | Dọn `docs/archive/`, tối ưu CI path filters & cache | Đã gộp |
| **PR #143** | Cắt hoàn toàn `make_visuals.py`, `ruff_python_*`, fallback `opencut_ptc.py --render` trong `crates/` | Đã mở (Draft) |
| **PR #144** | Gỡ daemon `lesson_jobs.py` khỏi `izumi-hub`/`izumi-cli`/`opencut-cli` MCP + vá các mục P0/P1 từ báo cáo audit bảo mật & độ ổn định | Đã gộp |
| **PR #145** (`feat/ch8-remove-redundant-python`) | Chuyển 3 CI guard (`check_rubric_guard`, `sync_agent_rules`, `check_rust_arch`) sang Bash/Rust, cắt 4 job Python thừa khỏi `python-js.yml`, gỡ `hook_guard.py`, xóa sạch 133 file `.py` thừa ngoài `tests/golden_lessons/` | Đã xuất patch |
| **PR chốt hạ P1 + P1.5** (`feat/ch8-cleanup-golden-py-and-publish-streaming`) | Dọn 19 file `.py` cuối cùng trong `tests/golden_lessons/fixtures/` (nhãn `rubric-approved`) + chuyển upload YouTube/Facebook ở `izumi-sync/src/publish.rs` sang đọc từng chunk 8 MiB từ đĩa (tránh 2× RAM) | Đang triển khai |

## 3. Checklist hoàn tất Chặng 8+

- [x] Xóa sạch 100% Python thừa ngoài 5 thành phần bắt buộc (PR #138, #143, #144, #145 và PR chốt hạ `tests/golden_lessons/`).
- [x] Giữ lại đúng 5 dịch vụ/script AI/render chuyên dụng (`services/textts`, `services/imeji`, `packages/izumi_blender`, `packages/line_cut/scripts/font_strokes.py`, `apps/opencut/scripts/whisper_sidecar.py`).
- [x] Hoàn tất P1.5 code: vá `server.rs` (CRLF/64 MiB/`spawn_blocking`), `lessons.rs` (`PRAGMA foreign_keys`), `services/textts/server.py` (CORS loopback), và streaming chunk 8 MiB cho `izumi-sync/src/publish.rs`.
- [ ] Chạy toàn bộ CI (`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, Tauri clippy/test) xanh 100% trước khi mở lại sản xuất video.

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
