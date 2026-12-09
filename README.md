# IZUMI_STUDIO_RUST

Phiên bản tái cấu trúc lõi điều phối của **Izumi Studio** (`IMEJI_STUDIO`) sang ngôn ngữ **Rust**, hướng tới **Zero-Python Orchestration**, đóng gói gọn thành binary `izumi.exe` duy nhất (kèm feature `--features native-render` để ghép MP4 trong tiến trình), loại bỏ lỗi môi trường và quản lý GPU/SQLite tập trung trên Windows.

> **Trạng thái (2026-12-09):** Đã hoàn tất **Chặng 8 Pure-Rust Cutover** (`PR #133`–`#139`) — cắt sạch Hub Python (`hub/izumi/*.py`) và các nhạc trưởng Python cũ (`4_build.py`, `opencut_ptc.py`, `2b_gen_assets.py`). Toàn bộ dây chuyền điều phối chạy qua `izumi.exe`; giữ lại các engine chuyên dụng (`services/textts`, `services/imeji`, `packages/izumi_blender`, `apps/opencut/apps/intro` Remotion, `whisper_sidecar.py`).
> **Đối tượng vận hành:** Team nội bộ (2–3 người) cùng hệ thống trợ lý AI (**Nagi**, **Izumi**, **Aoi**). *(Đã bỏ Ollama local theo quyết định `Q5` ngày 2026-12-03).*

## 1. Mục tiêu & Nguyên tắc thiết kế

* **Tầng điều phối thuần Rust:** Một file `izumi.exe` duy nhất cho Hub, Gate, Pipeline, DB, Media, MCP, Sync và Diagnostics (`izumi diag export`), không còn lỗi encoding `cp1252` hay xung đột `venv` ở tầng điều phối.
* **Chặn lỗi ngay lúc biên dịch & fail-closed:** Schema bài giảng (`visuals.toml`, `storyboard.json`), GPU Lease, giao dịch SQLite WAL (`BEGIN IMMEDIATE`), và Quality Engine (Rubric + Gemini Blind Critic) đều được kiểm tra chặt bằng `rustc`/`serde`.
* **Tối ưu cho AI Coder:** Kiến trúc chia crate rõ ràng, ưu tiên code đơn giản (`anyhow`, `thiserror`, `serde`, `tokio`), kèm guardrails CI (`fmt`, `clippy -D warnings`, `unwrap_used`, `check_rust_arch.py`).
* **Giữ nguyên hệ sinh thái mở bên ngoài:** Tiếp tục sử dụng **Remotion** (render `<ruby>` Furigana, KanjiVG, CSS layout), **IMEJI v2 / ComfyUI**, **Blender**, **AivisSpeech / textts**, **faster-whisper** (`whisper_sidecar.py`) và **FFmpeg**.

## 2. Tài liệu chính

| Tài liệu | Vai trò |
| --- | --- |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Kiến trúc tổng thể các crate Rust, dịch vụ HTTP và phân tầng phụ thuộc |
| [docs/LO-TRINH-RUST.md](docs/LO-TRINH-RUST.md) | Lộ trình Chặng 0–8 và bảng tiến độ hợp nhất |
| [docs/CUTOVER-CH8.md](docs/CUTOVER-CH8.md) | Sổ tay đóng gói `izumi.exe` và chủ trương cắt một chiều thuần Rust Chặng 8+ |
| [docs/HUONG-DAN-IMEJI-STUDIO.md](docs/HUONG-DAN-IMEJI-STUDIO.md) | Hướng dẫn vận hành nhanh `izumi.exe`, Hub Dashboard và dây chuyền bài giảng |
| [apps/opencut/HUONG-DAN-WINDOWS.md](apps/opencut/HUONG-DAN-WINDOWS.md) | Hướng dẫn cài đặt môi trường Windows 11 (Rust, Bun, FFmpeg, CUDA) |
| [docs/CHANGELOG_ARCHIVE.md](docs/CHANGELOG_ARCHIVE.md) | Lưu trữ lịch sử thay đổi `2026-12-02` → `2026-12-08` |
| [docs/archive/README.md](docs/archive/README.md) | Kho lưu trữ các kế hoạch & biên bản lịch sử đã hoàn tất |

## 3. Cấu trúc Cargo Workspace

```text
IZUMI_STUDIO_RUST/
├── Cargo.toml                  # Workspace gốc (9 crate izumi-* + 4 crate opencut-*)
├── rust-toolchain.toml         # Ghim Rust 1.98.1
├── crates/
│   ├── izumi-cli/              # Binary `izumi.exe` (clap: doctor, hub, gate, pipeline, media, db, sync, diag...)
│   ├── izumi-hub/              # HTTP Hub (:8700, axum), Dashboard tĩnh, GPU Lease / VRAM guard
│   ├── izumi-gate/             # Gate Director, Gate Coder (oxc_parser + visuals.toml), Quality Rubric
│   ├── izumi-vislib/           # Schema visuals.json / visuals.toml, layout_solver, timelock, ts-rs
│   ├── izumi-pipeline/         # Nhạc trưởng build (assets2b, blender, tts, scenes, qbank, short, telemetry)
│   ├── izumi-media/            # FFmpeg native (-16 LUFS ducking, brand intro/logo, qc-video, qc-report)
│   ├── izumi-db/               # SQLite WAL + BEGIN IMMEDIATE (opencut.db, scene_cache, quality_scores, factory)
│   ├── izumi-mcp/              # MCP server (stdio/JSON-RPC)
│   └── izumi-sync/             # Đồng bộ Google Drive, backup resumable, quota, publish
├── apps/
│   ├── izumi-ui/               # Desktop Control Panel (Tauri v2)
│   └── opencut/                # Remotion (apps/intro), crates opencut-{media,project,render,cli}, scripts phụ
├── services/                   # Dịch vụ HTTP cục bộ (textts :8000, imeji :8002)
└── packages/                   # line_cut, izumi_blender
```

## 4. Rủi ro & Trường hợp biên kiểm soát tự động

| Nhóm | Rủi ro | Cách xử lý |
| --- | --- | --- |
| **Schema Rust ↔ TS** | Lệch struct dữ liệu giữa Rust và Remotion | `ts-rs` tự động xuất `apps/opencut/apps/intro/src/types/generated/` và CI kiểm `git diff --exit-code` |
| **Khóa SQLite** | Nhiều tiến trình ghi đồng thời vào `opencut.db` | Chế độ `WAL` + `write_tx` (`BEGIN IMMEDIATE`) trong `izumi-db` |
| **VRAM GPU** | `imeji_v2`, Blender, Whisper, NVENC tranh chấp VRAM | **GPU Lease** tập trung tại `izumi-hub` (`:8700`) + `GpuLeaseGuard` tự nhả khi `Drop` |
| **Chất lượng & Preview** | Render bài lỗi bố cục hoặc sai nội dung | Cổng preview SHA-256 (`inputs.sha256.json`) + `layout_report.json` + Gemini Blind Critic (`izumi gate score`) |
| **Windows Paths** | Lỗi dấu gạch chéo `\` vs `/` hoặc tiền tố `\\?\` | `PathBuf` + `strip_win_verbatim` chuẩn hóa UTF-8 xuyên suốt |

## 5. Trạng thái Lộ trình & Việc tiếp theo

* [x] **Chặng 0–7:** Nền golden/parity, `izumi-pipeline`, `izumi-media`, client `textts`/`imeji`/Blender, `izumi-vislib` (`visuals.toml`), gộp workspace `opencut-*`, Hub Rust (`izumi-hub`), `izumi-sync`, Quality Engine & Telemetry.
* [x] **Chặng 8 (Cutover code & docs):** Xóa Hub Python (`PR #133`), port trọn vẹn `tts_stage`/`scenes_stage`/`qbank`/`short`/`factory` (`PR #134`–`#137`), xóa `4_build.py`/`opencut_ptc.py`/`2b_gen_assets.py` (`PR #138`), dọn mã chết & đồng bộ quy tắc AI (`PR #139`), chuẩn hóa tài liệu & tối ưu CI (`PR #140`).

### Việc tiếp theo (hậu Cutover Chặng 8)

1. **Biên dịch release kèm native-render trên Windows:** `cargo build --release -p izumi-cli --features native-render` và xác minh `izumi doctor`.
2. **Hoàn tất cắt sạch Python thừa (các PR kế tiếp):** chuyển 3 CI guard sang Rust/Bash và xóa toàn bộ file `.py` ngoài 5 thành phần bắt buộc (chủ trương cắt một chiều khóa ngày 2026-12-09, ghi chi tiết trong [docs/CUTOVER-CH8.md](docs/CUTOVER-CH8.md)), sau đó mở lại dây chuyền E2E thuần Rust.
3. **Nợ kỹ thuật không chặn (tùy chọn):** bật branch protection / CODEOWNERS trên GitHub; theo dõi cảnh báo `RUSTSEC-2026-0543` (`chrono` trong `deny.toml`).

## 6. Lịch sử thay đổi

* **Lưu trữ cũ hơn (2026-12-02 → 2026-12-08):** xem [docs/CHANGELOG_ARCHIVE.md](docs/CHANGELOG_ARCHIVE.md).
* **2026-12-09 (PR #120 nhánh `feat/ch8-render-fail-closed-postcheck`):** Chặng 8 · bước 3c: khóa fail-closed cho `render_before_step` trong `crates/izumi-pipeline/src/runner.rs` khi tắt feature `native-render` (không rơi ngầm về Python `opencut render`), bổ sung hậu kiểm MP4 sau render (`RenderPostCheck`, `verify_rendered_paths`, `validate_render_probe`: kiểm đường dẫn canonical, dung lượng > 0, thời lượng hợp lệ và có luồng tiếng) cùng 3 unit test.
* **2026-12-09 (nhánh `feat/ch8-wire-audit-preview`):** Chặng 8 · bước 3d: nối bước gộp `audit preview` (`lesson.ts audit-preview`, dùng chung 1 Chromium cho DOM audit + preview) vào `crates/izumi-pipeline/src/plan.rs` qua `PlanOptions::combined_audit_preview` (mặc định `false` để bảo toàn 0-diff `plan_parity`) và cờ CLI `izumi pipeline build --audit-preview` trong `step4_cmd.rs` (+1 unit test).
* **2026-12-09 (nhánh `feat/ch8-mcp-native-qc-report`):** Chặng 8 · bước 3e: thêm cờ `--json` cho `izumi media qc-report` (`crates/izumi-cli/src/step3_cmd.rs`, +1 unit test) và chuyển `apps/opencut/apps/cli/src/mcp.rs` (`run_qc`) từ `scripts/lesson_qc.py report` sang gọi `izumi media qc-report <project> --json` qua `IZUMI_BIN` (hỗ trợ `--dom-report` và fallback `stills/layout_report.json`, +3 unit test).
* **2026-12-09 (nhánh `feat/ch8-native-blender-shot`):** Chặng 8 · bước 3f: thêm `blender::run_one_shot` và nối `NativeStep::BlenderShot` vào `plan.rs`/`runner.rs` (giữ `push_step` để `plan_parity` 0-diff, dùng `scene_cache` trước khi xin GPU lease), cập nhật `owns_gpu_lease` trong `orchestrator.rs` tránh xin lease kép (+5 unit test).
* **2026-12-09 (nhánh `feat/ch8-native-tts-default`):** Chặng 8 · bước 3g: cho phép `opencut_ptc.py` nhận biến `IZUMI_TTS_ENGINE` (ưu tiên `--engine`, fail-closed khi sai giá trị) và fallback `IZUMI_BIN` (+4 unit test trong `test_tts_engine.py`); `runner.rs` tự tiêm `IZUMI_TTS_ENGINE=rust` và `IZUMI_RUST_BIN` (khi đang chạy binary `izumi`) cho bước `tts` giữ nguyên `plan_parity` 0-diff (+2 unit test).
* **2026-12-09 (nhánh `fix/ch8-blender-shot-log-cwd`):** Chặng 8 · bước 3f (sửa tiếp): stdout/stderr của `cli.py`/Blender được ghi vào log của bước (`BlenderShotsConfig::log_path`, trạng thái nối vào sau, không ghi đè) và tiến trình con chạy lại trong `apps/opencut` (`BlenderShotsConfig::cwd`) (+1 unit test).
* **2026-12-09 (nhánh `fix/pv-test-local-assets-gate`):** Sửa bài test Bun lỗi sẵn ở `apps/opencut/apps/intro/src/pv/pv.test.ts`: kiểm đủ 4 file JSON props trước khi đọc, luôn kiểm tra tính hợp lệ đường dẫn tương đối (`isSafeRelativeAssetPath`, +1 unit test), và đặt nhánh kiểm tra file media nhị phân trên đĩa dưới `public/` sau cờ `IZUMI_VERIFY_LOCAL_ASSETS=1` để `bun test` tất định và xanh trên worktree sạch/CI.
* **2026-12-09 (nhánh `feat/ch8-skip-python-render-tail`):** Chặng 8 · bước 3h: sau khi `opencut-render` native hoàn tất và qua hậu kiểm MP4, `runner.rs` tự ghi `<name>.qc.json` từ `<name>.tts.json` và bỏ qua bước spawn `opencut_ptc.py --render` khi không có `--short`, câu hỏi QBank hoặc `factory_db`/`OPENCUT_FACTORY_TRACK=1` (giữ fallback an toàn, +2 unit test); cập nhật bảng tiến độ Chặng 8 trong `docs/LO-TRINH-RUST.md`.
* **2026-12-09 (nhánh `feat/telemetry-core-diag`):** Nền tảng Telemetry & Logging cục bộ (PR #128): thêm module `crates/izumi-pipeline/src/telemetry/{events,mod,report}.rs` (9 schema sự kiện, `TelemetrySink` writer thread không khóa file Windows, redaction bí mật, xuất 5 file `timeline.json`/`perf.json`/`cost.json`/`retries.json`/`bottleneck.md` tại `workspace/logs/jobs/<bai>/<job_id>/`), nối `orchestrator.rs` (sửa luôn lỗi `duration_ms = 0` khi bước lỗi) & `runner.rs` (truyền `IZUMI_JOB_ID`, thu `@@IZUMI_TELEMETRY ` từ stderr), đưa `tracing_subscriber` lên đầu `izumi-cli/src/main.rs` và thêm lệnh `izumi diag export <lesson_dir>` (+7 unit test).
* **2026-12-09 (nhánh `feat/telemetry-ai-cost-upload`):** Telemetry AI Agent, Cost, Retry & Upload (PR #130): parse `usageMetadata`/`thoughtsTokenCount` fail-safe (`Option<u64>`) + log retry đã redaction ở `quality_gate.rs` (+3 unit test), retry log ở `clients.rs`, chi phí cục bộ IMEJI ở `assets2b.rs`, `tracing` cho leaf crate `izumi-sync` (`publish.rs`/`backup.rs`), và hook stdlib mỏng nối sự kiện `youtube_upload` vào `latest_job.json` ở `publish_youtube.py`.
* **2026-12-09 (nhánh `feat/telemetry-render-ffmpeg`):** Telemetry Render & FFmpeg (PR #129): gắn `TelemetryEvent::Ffmpeg` quanh nhánh native `NativeStep::OpencutRender` trong `runner.rs` (FPS, frames, dung lượng MP4, fallback `nvenc->x264`), bổ sung `tracing` cho leaf crate `izumi-media` ở `run_ffmpeg` (+2 unit test), và phát `@@IZUMI_TELEMETRY ` ra `stderr` ở `apps/opencut/apps/intro/scripts/lesson.ts` (giữ sạch `stdout`).
* **2026-12-09 (nhánh `feat/telemetry-queue-cache-res`):** Hoàn tất Telemetry Queue, Cache Savings & ResourceSampler (PR #131): thêm cột idempotent `render_duration_ms` vào `scene_cache` (`izumi-db` + `put_scene_cache_timed`, +1 unit test), đo cache hit/miss + thời gian tiết kiệm hoàn toàn ở tầng Rust (`tts.rs`, `assets2b.rs`, `blender.rs`), đo hàng đợi GPU lease đồng bộ trong `Drop`/`release` (`lease_guard.rs`), và thêm `ResourceSampler` (`sysinfo` + `nvidia-smi -l 5` đặt `CREATE_NO_WINDOW` và kill/wait trong `Drop`, +2 unit test) nối trực tiếp vào `orchestrator.rs`.
* **2026-12-09 (nhánh `feat/hub-cutover-prep`):** Cắt dây rốn Hub Rust khỏi Python (PR #132): dời `dashboard.html` vào `crates/izumi-hub/assets/dashboard.html`, chuyển `mcp_config` & `project_mcp_json` sang binary `izumi hub mcp --hub-root ...` (bỏ `-m izumi` và `PYTHONPATH`), nối thêm các lệnh `start`/`down`/`logs`/`contracts`/`capacity`/`repos`/`mcp-config` và cờ `--up --open` cho `izumi hub dashboard` trong `hub_cmd.rs`, đồng thời bỏ chế độ `shadow`.
* **2026-12-09 (nhánh `feat/hub-remove-python`):** Xóa sạch Hub Python (PR #133): gỡ toàn bộ `hub/izumi/*.py`, `hub/tests/`, `hub/izumi.cmd`, `hub/izumi.sh`, `hub/start-izumi.cmd`, `hub/pyproject.toml`, `hub/setup.ps1`, `docs/HUB-CUTOVER.md`; chuyển `start-izumi.cmd` sang `izumi.exe hub dashboard --up --open`; tách `apps/opencut/scripts/izumi_client.py` khỏi `hub/izumi/` và gỡ `hub/tests` + `python -m izumi contracts` khỏi `.github/workflows/python-js.yml`.
* **2026-12-09 (nhánh `feat/ch8-native-tts-stage`):** Chặng 8 · bước 3i (PR #134): port luồng `--script` của `opencut_ptc.py --stage tts` sang Rust (`crates/izumi-pipeline/src/tts_stage.rs`, thêm `TexttsClient::add_reading` trong `textts.rs`, gắn `NativeStep::Tts` trong `plan.rs`/`runner.rs`), tự động kiểm tra khớp cảnh (`lesson.ts check`), chạy `tts::run_dialogue` + vòng QC nghe lại/dạy từ điển, dựng `audio_queries.json`/`audio_manifest.json` qua `izumi_vislib::timelock` và ghi `<name>.tts.json` giữ nguyên `questions`/`starts` cho PR QBank tiếp theo (+5 unit test).
* **2026-12-09 (nhánh `feat/ch8-native-scenes-stage`):** Chặng 8 · bước 3j (PR #135): port `opencut_ptc.py --stage scenes` sang Rust (`crates/izumi-pipeline/src/scenes_stage.rs`, gắn `NativeStep::Scenes` trong `plan.rs`/`runner.rs`), gọi `opencut import-textts`, chạy `whisper_sidecar.py` sinh `.words.json` + `lesson.ts build --captions`, gắn chapter markers và chạy Engine QC qua AivisSpeech `/audio_query` + dạy từ điển `textts` (+5 unit test).
* **2026-12-09 (nhánh `feat/ch8-native-qbank-cutover`):** Chặng 8 · bước 3k (PR #136): port toàn bộ luồng QBank (`--question` / `--chapter`) sang Rust (`crates/izumi-pipeline/src/qbank.rs`, lệnh `izumi pipeline qbank` trong `step4_cmd.rs`), nối `add_question_markers` vào `scenes_stage.rs` và `write_qbank_manifest` vào `runner.rs` (`try_complete_native_render_tail`) để cắt hoàn toàn đuôi fallback `opencut_ptc.py --render` cho cả bài thường lẫn bài QBank (+4 unit test).
* **2026-12-09 (nhánh `feat/ch8-native-short-factory-cutover`):** Chặng 8 · bước 3l (PR #137): port `--short` (`pick_short` + `lesson.ts short` trong `crates/izumi-pipeline/src/short.rs`) và `--factory-db`/`OPENCUT_FACTORY_TRACK=1` (`crates/izumi-db/src/factory.rs` ghi bảng `lessons`/`stage_events`/`render_scenes`) vào `runner.rs::try_complete_native_render_tail`, cắt hoàn toàn đường fallback sang `opencut_ptc.py --render` (+2 unit test).
* **2026-12-09 (nhánh `feat/ch8-remove-legacy-python-scripts`):** Chặng 8 · bước 4 (PR #138): xóa bỏ `apps/opencut/scripts/opencut_ptc.py`, `apps/opencut/pipeline/4_build.py`, `apps/opencut/pipeline/2b_gen_assets.py`, 2 script sinh golden cũ và 5 file test Python lỗi thời; chuyển `_lesson_jobs/runner.py` sang `izumi pipeline qbank`, cập nhật `tools/test_architecture.py` và `.github/workflows/python-js.yml`.
* **2026-12-09 (nhánh `feat/ch8-final-cleanup-docs`):** Chặng 8 · bước 5 (PR #139): rà soát & dọn mã chết cầu nối `opencut_ptc.py` trong `crates/izumi-pipeline/src/runner.rs` (`TTS_ENGINE_ENV`, `RUST_BIN_ENV`, `tts_env_overrides`), cập nhật `dashboard.html`, và đồng bộ toàn bộ tài liệu + quy tắc AI (`CLAUDE.md`, `AGENTS.md`, `video-pipeline.md`, `remotion-coder.md`, `soan-bai-video/SKILL.md`, gói `workspace/gemini-drive-pack/`, `docs/{ARCHITECTURE,CUTOVER-CH8,LO-TRINH-RUST}.md`).
* **2026-12-09 (nhánh `feat/ch8-drop-make-visuals-and-ruff`):** Chặng 8 · cắt một chiều `make_visuals.py` & `ruff_python_*` (PR #143): gỡ hoàn toàn nhánh parse Python trong `izumi-gate` (`visuals_ast.rs`, `structure.rs`, `coverage.rs`, 3 crate `ruff_python_*`/`ruff_text_size` khỏi `Cargo.toml`, 9 test + 24 fixture `parity_coder_py/`), tạo fixture thuần `visuals.toml` (`fixtures/tsx_valid/`) cho `approve_tsx.rs`/`tsc.rs`/Tauri `tsx_approval_tests`; xóa `VisualsSource::Make` & nhánh `make_visuals` trong `plan.rs`/`step4_cmd.rs`, chặn fail-closed fallback `opencut_ptc.py --render` trong `runner.rs`, gỡ 3 test Rust móc file `.py` (`storyboard.rs`, `mix.rs`, `ops_fixtures.rs`), bổ sung lệnh `izumi vislib assets` trong `vislib_cmd.rs` và đổi các thông báo lỗi sang `izumi gate director`.
* **2026-12-09 (nhánh `docs/cleanup-readme-plans-archive`):** Chặng 8 · dọn dẹp tài liệu & tối ưu CI (PR #140): (1) chuyển 10 tài liệu kế hoạch/nghiệm thu lịch sử vào `docs/archive/` kèm `docs/archive/README.md`, tách nhật ký tiến độ `docs/LO-TRINH-RUST.md` sang `docs/archive/LO-TRINH-NHAT-KY-2026-12.md` và nén lịch sử `2026-12-07`–`2026-12-08` vào `docs/CHANGELOG_ARCHIVE.md`; (2) cập nhật `README.md`, `docs/LO-TRINH-RUST.md`, `docs/HUONG-DAN-IMEJI-STUDIO.md`, `apps/opencut/HUONG-DAN-WINDOWS.md` và `apps/opencut/README.md` sang lệnh `izumi` thuần Rust; (3) tối ưu GitHub Actions CI — xóa workflow trùng `.github/workflows/assets.yml`, phân vùng lọc đường dẫn chi tiết (`python`, `parity_golden`, `vislib_golden`, `js`, `cargo_deny`) trong `.github/scripts/ci_changes.sh`, bổ sung cache Bun/pip, tối ưu cài FFmpeg (`--no-install-recommends`), bỏ bước `cargo check` trùng trước `cargo test` ở `tauri-ui-check` và gắn `timeout-minutes` cho mọi job.
* **2026-12-09 (nhánh `feat/ch8-remove-lesson-jobs-and-audit-fixes`):** Chặng 8 · gỡ `lesson_jobs.py` & vá P0/P1 từ báo cáo audit: gỡ daemon `lesson_jobs` khỏi `izumi-hub` (`registry.rs`, `contracts.rs`, `doctor.rs`, `dashboard.html`), `izumi-cli` (`doctor/services.rs`) và `opencut-cli` MCP (`jobs_client.rs`, `mcp.rs`); vá lỗ hổng tiêm CRLF và giới hạn bộ đệm phản hồi 64 MiB trong reverse proxy `izumi-hub/src/server.rs` (+1 test), bọc `lessons::{plan,archive,restore}` trong `tokio::task::spawn_blocking`, bật `PRAGMA foreign_keys = ON` ở `lessons.rs`, siết CORS loopback-only ở `services/textts/server.py`, bổ sung comment `// SAFETY:` ở `opencut-media`, khai báo `rust-version = "1.98.1"` + `clippy.toml`, thêm bước `cargo clippy` cho `tauri-ui-check`, và đồng bộ `docs/CUTOVER-CH8.md` + `README.md` theo chủ trương cắt một chiều thuần Rust.
* **2026-12-09 (nhánh `fix/upload-pack-gdrive-path`):** `workspace/gemini-drive-pack/upload_pack.ps1` tự dùng `gdrive` của plugin Gemini (`~/.gemini/config/plugins/gdrive/skills/gdrive/scripts`) khi `gdrive` không nằm trong PATH, giống `drive_handoff.py`; trước đây `upload_pack.ps1 -Update` và `build_pack.ps1 -Upload` lỗi 'gdrive is not recognized'.
* **2026-12-09 (nhánh `chore/sync-gemini-drive-pack`):** commit lại gói `workspace/gemini-drive-pack` sau `build_pack.ps1` + `upload_pack.ps1 -Update` (danh mục asset/nhạc nền mới, `cinema_letterbox`, id ảnh mới; 6 file nội dung), khớp bản đã đẩy lên Drive `IZUMI-STUDIO-GEMINI`.
