# IZUMI_STUDIO_RUST

Phiên bản tái cấu trúc (migration) lõi điều phối của **Izumi Studio** (`IMEJI_STUDIO`) sang ngôn ngữ **Rust**, hướng tới mục tiêu **Zero-Python Runtime**, đóng gói gọn thành một file thực thi duy nhất (`izumi.exe`), loại bỏ lỗi vặt lúc chạy (runtime) và vấn đề quản lý môi trường trên Windows.

> **Trạng thái:** Đang chuyển dịch dần từ `IMEJI_STUDIO` (không làm gián đoạn dây chuyền sản xuất video hiện tại). **Đối tượng vận hành:** Team nội bộ (2–3 người) cùng hệ thống trợ lý AI (**Nagi**, **Izumi**). *(Đã bỏ Aoi / Ollama theo quyết định `Q5` ngày 2026-12-03).*

## 1. Mục tiêu & Nguyên tắc thiết kế

* **Diệt tận gốc lỗi môi trường Python:** Không còn `venv`, xung đột thư viện, hay lỗi encoding `cp1252` trên Windows. Cả team chỉ cần một file `izumi.exe`.
* **Chặn lỗi ngay lúc biên dịch:** Toàn bộ schema bài giảng, cấu trúc JSON, tham số GPU và giao dịch SQLite đều được `rustc` và `serde` kiểm tra chặt chẽ trước khi chạy.
* **Tối ưu cho AI Coder:** Kiến trúc chia crate rõ ràng, ưu tiên code đơn giản (`anyhow`, `thiserror`, `serde`, `tokio`), hạn chế lifetime phức tạp để AI (Nagi, Izumi, Aoi) dễ viết, dễ tự sửa lỗi qua `cargo check`.
* **Giữ nguyên hệ sinh thái mở bên ngoài:** Không phát minh lại bánh xe — tiếp tục sử dụng **Remotion** (render `<ruby>` Furigana, KanjiVG, CSS layout), **ComfyUI (`imeji_v2`)**, **Blender**, **AivisSpeech**, **faster-whisper / WhisperX** và **FFmpeg**.

## 2. Phạm vi chuyển đổi (Migration Scope)

| Nhóm | Thành phần trong `IMEJI_STUDIO` | Hướng xử lý tại `IZUMI_STUDIO_RUST` |
| :---- | :---- | :---- |
| **Rust hóa 100%** | `hub/` (`8700`, `gpu.py`), 90+ lệnh CLI, MCP (`qwen_mcp_server.py`), `2_gate_director.py`, `3_gate_coder.py`, `4_build.py`, `1_get_brief.py`, `2b_gen_assets.py`, `lesson_qc`, `opencut.db`, `drive_handoff.py`, Rust media kernel | Gom vào một **Cargo Workspace** (`izumi-cli`, `izumi-hub`, `izumi-gate`, `izumi-pipeline`, `izumi-db`, `izumi-media`, `izumi-mcp`, `izumi-sync`). |
| **Chuyển sang dữ liệu thuần** | `make_visuals.py` (từng bài học), `vislib` Python builder & guardrails | Chuyển thành file khai báo dữ liệu **`.json` / `.toml`** được Rust validate nghiêm ngặt bằng `serde`, tự động đồng bộ TypeScript types sang Remotion qua `ts-rs`. |
| **Giữ nguyên** | Remotion (`apps/opencut/apps/intro/`, `CustomSceneShell.tsx`, `custom-kit.ts`, `sketch-kit.tsx`, `custom_scenes/*.tsx`, `DomAudit`), server AI/3D ngoài, `packages/line_cut/` | Giữ nguyên lớp TypeScript/React trong Remotion làm "máy chiếu" nhận `scene_bundle.json` từ Rust. |

## 3. Cấu trúc Cargo Workspace mục tiêu

```
IZUMI_STUDIO_RUST/
├── Cargo.toml                  # Workspace root
├── rust-toolchain.toml         # Rust toolchain pinning
├── rustfmt.toml                # Formatting rules
├── crates/
│   ├── izumi-cli/              # Binary chính `izumi.exe` (clap) + lệnh `izumi doctor`
│   ├── izumi-hub/              # HTTP Hub (:8700, axum) & GPU Lease / VRAM guard
│   ├── izumi-gate/             # Gate 2 (schema/pacing) & Gate 3 (oxc_parser AST cho .tsx)
│   ├── izumi-pipeline/         # Nhạc trưởng build video, gọi HTTP API AI & Remotion
│   ├── izumi-media/            # Xử lý FFmpeg, -16 LUFS ducking, contact-sheet 3x2
│   ├── izumi-db/               # SQLite WAL + BEGIN IMMEDIATE (opencut.db, scene_cache)
│   ├── izumi-mcp/              # MCP server (stdio/JSON-RPC) cho Antigravity & Aoi
│   └── izumi-sync/             # Đồng bộ Google Drive (handoff.json)
├── apps/
│   └── remotion/               # Lớp máy chiếu Remotion mỏng (TS/React + auto-generated types)
└── README.md

```

### Bộ Crate khuyến nghị (Thân thiện với AI Coder)

* **Async & HTTP:** `tokio`, `axum`, `reqwest`
* **CLI & Schema:** `clap` (derive), `serde`, `serde_json`, `toml`, `ts-rs` (sinh `.d.ts` cho Remotion)
* **Parse TSX/JS cho Gate 3:** `oxc_parser` (hoặc `swc_ecma_parser`) + `sha2`
* **Database:** `rusqlite` (bundled) hoặc `sqlx` (SQLite)
* **Error Handling:** `thiserror` (cho thư viện/crate lõi), `anyhow` (cho tầng CLI/pipeline)

## 4. Rủi ro & Trường hợp biên cần kiểm soát

| Nhóm | Trường hợp biên / Rủi ro | Cách xử lý |
| :---- | :---- | :---- |
| **Schema Rust ↔ TS** | Sửa struct dữ liệu ở Rust nhưng quên cập nhật bên Remotion. | Dùng `ts-rs` tự động xuất file `types.generated.ts` mỗi khi build/test Rust. |
| **AI viết Rust** | AI vướng lỗi lifetime hoặc viết quá trừu tượng khiến compile chậm. | Quy ước dùng `Arc`/owned types hợp lý trong nội bộ crate, tách hàm nhỏ, ưu tiên `cargo check` trước mỗi bước. |
| **Khóa SQLite** | Nhiều tiến trình ghi cùng lúc vào `opencut.db`. | Bật chế độ `WAL` và bọc mọi thao tác ghi qua helper `write_tx` (`BEGIN IMMEDIATE`). |
| **VRAM GPU** | `imeji_v2`, Blender, WhisperX tranh chấp VRAM (8GB RX 6600 / 16GB RTX 5060 Ti). | Tập trung cơ chế **GPU Lease** vào `izumi-hub`, tắt `imeji_v2` trước khi render (đã bỏ Aoi/Ollama theo `Q5`). |
| **Windows Paths** | Lỗi dấu gạch chéo `\` vs `/` hoặc đường dẫn chứa ký tự Unicode. | Dùng `std::path::PathBuf` chuẩn của Rust và chuẩn hóa UTF-8 xuyên suốt. |

## 5. Lộ trình Migrate ("Mỗi ngày làm từng chút")

> **Lộ trình chi tiết tiếp theo (Chặng 0–8, tới chạy sản xuất bằng `izumi.exe`):** [docs/LO-TRINH-RUST.md](docs/LO-TRINH-RUST.md). Các bước dưới đây mới dựng khung crate.

### Baseline Chặng 0 (đo ngày 2026-12-03, `tests/golden_lessons/`)

| Bài chuẩn | Thời lượng | Số bước (`full`/`preview`) | LUFS / True Peak | Trạng thái golden & parity |
| --- | --- | --- | --- | --- |
| `try-n2-48-52` | `870.50s` (26.115 frames) | `20` / `11` | `-16.0` / `-1.4 dBTP` | `plan.*.json` + `metrics.json` (`izumi parity`: 11/11 PASS) |
| `try-n2-1-8` | `1482.23s` (44.467 frames) | `20` / `11` | `-16.0` / `-1.5 dBTP` | `plan.*.json` + `metrics.json` (`izumi parity`: 11/11 PASS) |
| `channel-intro-vn` | `88.1s` (`< 120s`) | — | — | `metrics.json` partial (`izumi parity`: 2/2 PASS) |
| `short-blender-sample` | Fixture (`blender_shots` + Short) | `20` / `11` | — | `plan.*.json` (`blender b0_office` + `short ...`) |

> Ghi chú `_build_timing.json`: `4_build.py` (cả `izumi-studio-rust` và `D:\AI\izumi-studio`) đã gắn đo thời gian từng bước + đỉnh VRAM/RAM (`nvidia-smi` + `GlobalMemoryStatusEx`). Chạy kiểm chứng thực tế trên máy Windows (AMD Radeon RX 6600, `--from "qc video"` trên `biz-letter-ch2-bai4` với offline-hub fallback) ghi nhận: `gate coder` **0.171s**, `qc video` **10.354s**, `thumbnail` **14.437s**, tổng **25.009s**, `peak_ram_mb: 12094 MiB`, `peak_vram_mb: null` (RX 6600).

* [x] **Bước 1 — Khung & Hub:** Khởi tạo Cargo Workspace, dựng `izumi-hub` (`:8700`, GPU Lease) và lệnh `izumi doctor` kiểm tra môi trường (FFmpeg, Node/Remotion, port AI, GPU). (`DONE`: `SPEC-01` & `SPEC-02` đã pass toàn bộ `fmt`, `clippy`, `19/19 tests` và test thực tế trên `:8701`).
* [x] **Bước 2 — Hệ thống Gate:** Viết `izumi-gate` thay `2_gate_director.py` và `3_gate_coder.py` (dùng `oxc_parser` kiểm tra `custom_scenes/*.tsx`, hash và tỷ lệ 50/50). (`DONE`: `SPEC-03` đã pass `fmt`, `clippy`, `28/28 tests` và chạy thử trên `try-n2-1-8` trong 82ms).
* [x] **Bước 3 — DB, Media & MCP:** Chuyển `opencut.db` (`izumi-db`), nâng cấp `izumi-media` (FFmpeg `-16 LUFS`, contact-sheet 3×2 cho Aoi) và `izumi-mcp`. (`DONE`: `SPEC-04` đã pass `fmt`, `clippy`, `36/36 tests` và smoke test `db init`/`db jobs`).
* [ ] **Bước 4 — Pipeline & Remotion Bridge (ĐANG LÀM, mới có khung):** Viết `izumi-pipeline` thay `4_build.py`, nối API tới AivisSpeech, ComfyUI, Blender, WhisperX; chuyển `make_visuals` sang schema dữ liệu + `ts-rs`. (`SKELETON_OK`: đã hoàn thiện khung `izumi-pipeline` (`dry_run_ok` / `skeleton_ok`, validate `SceneBundle`, xuất `ts-rs`, GPU lease + DB tracking) và `izumi-sync`, đủ 8/8 crate lõi, pass `40/40 tests`; chưa render video thật qua AivisSpeech/ComfyUI/Remotion).
* [x] **Bước 5 — Tối ưu vận hành (Tùy chọn):** Đóng gói thêm giao diện Desktop siêu nhẹ bằng **Tauri** trên nền các crate đã ổn định cho team 2–3 người. (`DONE`: `SPEC-06` đã hoàn thiện `apps/izumi-ui` Tauri v2 Desktop Control Panel, khép kín lộ trình Bước 0–5).

### Quy chuẩn phối hợp

* **Kênh trao đổi & đặc tả:** Sử dụng thư mục Google Drive `IZUMI_STUDIO_RUST` dành riêng cho nhánh Rust (cách ly hoàn toàn với thư mục sản xuất video `IZUMI-STUDIO-GEMINI`).

### Việc tiếp theo (chốt 2026-12-03, làm ở phiên sau)

Chưa có mục nào dưới đây được bắt đầu. Mỗi mục cần người dùng chọn hướng trước khi làm.

1. **Khoảng lệch gate Director Rust ↔ Python (ưu tiên cao nhất).** Test parity (`crates/izumi-gate/tests/parity_python.rs`) ghi nhận 8/10 ca lệch, kể cả bài mẫu thật `try-n2-48-52` (Python FAIL 8 overlay bị cấm, Rust PASS). Chọn một:
   * **B (ĐÃ LÀM tại `a4b793b`: parity 10/10, `KNOWN_DIVERGENCES` rỗng; còn lại: kế thừa `project.yaml`, bỏ fallback kiểu plan khi không cần):** chuyển dần luật từ `apps/opencut/pipeline/2_gate_director.py` sang Rust (overlay bị cấm, `scene_id` trùng, neo thời gian `anchor`/`cue_start`, danh sách `main_component`, tối thiểu 2 cảnh, `lane=factory`). Mỗi luật xong thì xoá một dòng khỏi `KNOWN_DIVERGENCES`. Đổi hành vi gate thật, cần duyệt riêng.
   * **C:** chốt hai gate chủ ý khác nhau (Rust cho `director_plan`, Python cho `storyboard.json`), ghi vào `docs/ARCHITECTURE.md`, bỏ ý định parity.
   * Sinh lại golden khi thêm ca hoặc đổi luật Python: `python tools/gen_gate_parity_golden.py` (cần `pydantic`), rồi xem diff `python_golden.json`.
2. **Gói CI (Option D):** `deny.toml` + job `cargo deny`, kiểm tra kiến trúc Rust (script đọc `cargo metadata`), gộp `rust.yml` và `ci.yml` (hai workflow Rust trùng việc trên Windows), bật branch protection và auto-merge sau khi người duyệt (cần quyền admin repo). Chỉ báo cáo, không chặn: độ phủ dòng thay đổi (`cargo-llvm-cov`), `cargo-machete`, `cargo-mutants --in-diff` theo lịch. Bỏ `udeps`; chưa đặt cổng benchmark; AI reviewer chỉ tư vấn; không auto-merge theo chỉ số. Chưa đo được độ phủ baseline (cài `cargo-llvm-cov` bị chặn trong container).
   * **Cầu nối schema (Option C, đã làm, hash ở mục 6):** `schemas/storyboard.schema.json` xuất từ Pydantic; Rust không được lỏng hơn schema. **Còn lại (chưa bắt đầu):** dùng cùng schema phía TS/Remotion (`apps/intro/src/lesson/validate.ts` chưa được đối chiếu), và `project.yaml` kế thừa `level/profile/aspect` chưa port.
   * **Đã làm (`999865e`):** `CODEOWNERS` (cần bật "Require review from Code Owners" và người duyệt khác chủ PR hoặc admin bypass), `ci.yml` chạy với mọi PR (kể cả PR xếp chồng), job `Gate parity golden` (`--check`), quy tắc 13 trong `CLAUDE.md`. **Còn lại:** `deny.toml` + `cargo deny`, kiểm tra kiến trúc Rust, gộp `rust.yml` và `ci.yml`, branch protection, các check chỉ báo cáo.
3. **`run_build` mới là khung:** chưa gọi AivisSpeech, ComfyUI, Remotion. Làm từng bước thật, bắt đầu từ AivisSpeech kèm mock server.
4. **Tài liệu:** `CLAUDE.md` và `AGENTS.md` còn tham chiếu đường dẫn repo cũ; viết lại cho repo Rust.
5. **Nợ kỹ thuật nhỏ:** vài handler CLI async còn I/O đồng bộ nhỏ (vd `is_dir()` trong `run_pipeline_command`); `spawn_blocking` không huỷ được giữa chừng; cảnh báo RUSTSEC-2026-0543 (`chrono` unmaintained, không chặn).

## 6. Lịch sử thay đổi

* **2026-12-02 (`61a81d8`):** Khởi tạo `README.md` định hướng kiến trúc, phạm vi (scope) và lộ trình chuyển dịch dần từ `IMEJI_STUDIO` sang `IZUMI_STUDIO_RUST`.
* **2026-12-03:** Hoàn thiện bộ khung phối hợp 3 trợ lý (Nagi × Izumi × Aoi), thiết lập cấu trúc thư mục Drive riêng cho nhánh Rust, và hoàn tất bản đặc tả Bước 0 + Bước 1 (`SPEC-01`, `SPEC-02`) đã qua vòng kiểm duyệt `@con-do`.
* **2026-12-03 (`cb1d4e0`):** Hoàn thành `SPEC-01` (Cargo Workspace gốc, `rust-toolchain.toml`, `rustfmt.toml`, stub `izumi-hub` và `izumi-cli` với lệnh `izumi doctor` + `--json`, pass `fmt`, `clippy -D warnings`, `cargo test` và chạy thực tế trong ~603ms).
* **2026-12-03 (`a98f36f`):** Đồng bộ và nghiệm thu hoàn chỉnh `SPEC-01 & SPEC-02` (`SPEC-02-izumi-hub-and-cli-v3.zip`: `izumi doctor`, `izumi-hub` `:8700` HTTP `axum` + GPU Lease state machine + CLI `izumi hub up/status/lease/release`, pass `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `19/19` tests và test thực tế trên `:8701`).
* **2026-12-03 (`4b99f1d`):** Hoàn thành Bước 2 `SPEC-03: izumi-gate` (Gate 2 Director + Gate 3 Coder dùng `oxc 0.160` + CLI `izumi gate`, vá tương thích `JSXElementName::IdentifierReference` và `OxcDiagnostic.labels`, pass `fmt`, `clippy -D warnings`, `28/28` tests và kiểm thử thực tế trên `try-n2-1-8`).
* **2026-12-03 (`a07b23b`):** Hoàn thành Bước 3 `SPEC-04: izumi-db, izumi-media, izumi-mcp` (SQLite WAL + `write_tx`, FFmpeg `-16 LUFS` & contact-sheet 3×2, MCP stdio JSON-RPC + CLI `db`/`media`/`mcp`, pass `fmt`, `clippy -D warnings`, `36/36` tests và smoke test `db init`/`db jobs`).
* **2026-12-03 (`fc2b462`):** Hoàn thành Bước 4 `SPEC-05: izumi-pipeline + ts-rs + izumi-sync` (hoàn thiện đủ **8/8 crate lõi** của Cargo Workspace, sinh TypeScript bindings cho Remotion qua `ts-rs`, đóng gói/kiểm tra `handoff.json`, pass `fmt`, `clippy -D warnings`, `40/40` tests và smoke test `pipeline export-ts`).
* **2026-12-03:** Hoàn thành Bước 5 `SPEC-06: apps/izumi-ui` (Desktop App Tauri v2 kết nối trực tiếp Hub `:8700`, Gate, DB và Pipeline; pass `cargo check`, `cargo test` và khởi chạy thành công trên Windows — khép kín toàn bộ lộ trình migrate Bước 0–5, commit `b7e4f5f` & `31cb960`).
* **2026-12-03 (`13bd67a`, `d2ec030`):** Tinh chỉnh `izumi-gate` theo bài `try-n2-1-8` (cho phép bare import `custom-kit`/`sketch-kit`/`CustomSceneShell`, hỗ trợ fallback `storyboard.json` trong Gate 2, `41/41 tests PASS`), xuất `ts-rs` bindings sang `apps/opencut/apps/intro/src/types/generated/` và typecheck `tsc --noEmit` đạt 0 lỗi.
* **2026-12-03 (`89b95a6`):** Tích hợp GitHub Actions CI tại `.github/workflows/rust.yml` (`rust-workspace` và `rust-tauri-ui`).
* **2026-12-03 (`8122032`):** Ghim toolchain Rust `1.98.1` trong `rust-toolchain.toml` và CI, bổ sung kiểm tra lệch `ts-rs` (`git diff --exit-code`) trong CI, sửa test TCP port flaky trên Windows (`TcpSocket` bind không listen), và đổi trạng thái `run_build` không-dry-run sang `skeleton_ok` để phản ánh đúng phạm vi hiện tại.
* **2026-12-03 (`18a814f`):** Thêm script tự động review Rust [tools/review.ps1](tools/review.ps1) (`fmt`, `clippy`, `test`, `doc -D warnings`, optional `cargo-audit`/`cargo-machete`, và quét code smell riêng cho production code) đồng thời tích hợp `cargo doc` và `cargo-audit` vào `.github/workflows/rust.yml`.
* **2026-12-03 (`f5d758b`):** Sửa CI đỏ do CRLF/LF (ép `eol=lf` cho `apps/opencut/apps/intro/src/types/generated/**` trong `.gitattributes`), tách `cargo-audit` ra `.github/workflows/rust-audit.yml` (ubuntu, chạy khi `Cargo.lock` đổi / hằng tuần / bấm tay, không chặn PR), bỏ tick Bước 4 trong lộ trình (mới có khung) và bổ sung hash cho các mục lịch sử cũ.
* **2026-12-03 (`565dcde`):** Nâng `rusqlite` 0.32 → 0.43 (kéo theo `libsqlite3-sys` 0.30.1 → 0.40.0) để vá RUSTSEC-2026-0459 do `rust-audit` phát hiện; không đổi mã `izumi-db`. Còn cảnh báo (không chặn): `serde_yml`/`libyml` unsound (RUSTSEC-2025-0067/0068, dùng trong `izumi-gate`) và `chrono` unmaintained (RUSTSEC-2026-0543).
* **2026-12-03 (`67352bb`):** Option E: thay `serde_yml` (unsound, RUSTSEC-2025-0067/0068) bằng `serde-saphyr` 2.2 (YAML thuần Rust) trong `izumi-gate`; `serde_yaml_ng` bị loại vì kéo `unsafe-libyaml` (unmaintained, RUSTSEC-2024-0449). Thêm 4 test YAML (director_plan.yaml có BOM/flow sequence, YAML lỗi không panic, tốc độ `project.yaml`, các `project.yaml` thật trong `workspace/gemini-drive-pack`), nay 45 test; `cargo audit` chỉ còn cảnh báo `chrono` (RUSTSEC-2026-0543).
* **2026-12-03 (`885b604`):** Kiểm toán theo quy tắc Rust (Option 1): `run_build` chạy gate/SQLite/ghi file trong `spawn_blocking` (nhận `Arc<IzumiDb>`) và đánh dấu job `failed` khi ghi file lỗi thay vì kẹt `building`; vòng lặp MCP xử lý mỗi request bằng `spawn_blocking`; mọi `clone()` production còn lại có `// CLONE_REASON` (bỏ 1 clone ở `gate_cmd`); `expect()` regex hằng có lý do; doc cho `Mutex` (hub lease, db conn); làm mới `apps/izumi-ui/src-tauri/Cargo.lock` (còn `libsqlite3-sys` 0.30.1 và `serde_yml`) và cho `rust-audit` quét thêm lock đó; thêm 11 test, nay 56 test.
* **2026-12-03 (`cd16a72`, `3b69396`):** Nạp `CI-GUARDRAILS-PACK-v2` (`.github/workflows/ci.yml`, `.github/scripts/check_rust_guardrails.ps1`, `.github/pull_request_template.md`) và merge nhánh `claude/dreamy-ritchie-ve99l4` (PR #1) vào `main`, xác nhận `tools/review.ps1` (`41/41 tests`, `doc -D warnings`) và strict clippy (`--lib --bins -D clippy::unwrap_used`) đều pass.
* **2026-12-03 (`295c43b`):** Khôi phục các job CI Python/JS (`lint`, `hub-tests`, `opencut-media`, `services`, `js-workspace`) thành `.github/workflows/python-js.yml` (giữ nguyên nội dung từ `dd55725`): `cd16a72` đã ghi đè `ci.yml` bằng workflow chỉ có Rust nên `main` ngừng chạy test của `hub/`, `apps/opencut/`, `services/`, `packages/line_cut`. Kiểm cục bộ: `test_architecture` 10 OK, bộ test hub 106 OK, `izumi contracts` 0 lệch.
* **2026-12-03 (`bdfa2d7`):** Xóa job `security-audit` (`rustsec/audit-check`) khỏi `.github/workflows/ci.yml`: job đỏ trên `main` vì thiếu quyền `checks: write` (`Resource not accessible by integration`) dù cuộc audit không tìm thấy lỗ hổng; `continue-on-error` nên không chặn gì, và trùng việc với `rust-audit.yml` (quét cả `Cargo.lock` gốc lẫn `apps/izumi-ui/src-tauri/Cargo.lock` khi lock đổi, hằng tuần hoặc bấm tay).
* **2026-12-03 (`91e96ac`):** Thêm lớp kiểm thử hành vi cho `izumi-gate` (Option 1): `insta` (8 snapshot `GateReport`/vi phạm TSX), `proptest` (7 property: hash BOM/CRLF, `strip_bom`, `validate_short_order` so với oracle độc lập, gate/TSX không panic), và test parity Rust↔Python với golden từ gate Python (`tools/gen_gate_parity_golden.py`) cùng cơ chế bánh cóc `KNOWN_DIVERGENCES`. **Phát hiện:** gate Director Rust đang lệch gate Python ở 8/10 ca (kể cả bài mẫu thật `try-n2-48-52`: Python FAIL 8 lỗi overlay bị cấm, Rust PASS); khoảng lệch được ghi nhận, chưa sửa. Không đổi code chạy thật; fmt, clippy `-D warnings`, doc và toàn bộ test xanh, `cargo audit` không có lỗ hổng mới.
* **2026-12-03 (`87da65b`):** Ghi lại "Việc tiếp theo" cho phiên sau vào mục 5 (khoảng lệch gate Director Rust↔Python: chọn B hoặc C; gói CI; `run_build` còn là khung; tài liệu còn tham chiếu repo cũ; nợ kỹ thuật nhỏ). Chỉ đổi tài liệu.
* **2026-12-03 (`a4b793b`):** Hướng B: port luật gate Director Python sang Rust (`crates/izumi-gate/src/storyboard.rs`, `jp_text.rs`): enum, overlay cấm, `scene_id` trùng, khoá thời gian cứng, neo `anchor`/`cue_start`, `source`, `bgm`, tối thiểu 2 cảnh, lane `factory`, accent (theo `apps/intro/public/lottie`), độ dài dòng/furigana theo cấp JLPT, luật bài 4/8. Parity Rust↔Python 10/10 (xoá 8 ca khỏi `KNOWN_DIVERGENCES`); 6 bài thật trong `workspace/gemini-drive-pack` cho cùng kết luận. **Thay đổi hành vi:** `izumi gate director` chặt hơn với `storyboard.json` và chấp nhận `lane=factory`.
* **2026-12-03 (`2bdd786`):** Siết bản port gate Director (xếp chồng lên PR #7). **Sửa lỗ hổng:** thêm một `director_plan.json` hợp lệ từng làm gate Rust bỏ qua toàn bộ luật `storyboard.json` (bài mẫu `try-n2-48-52` PASS dù Python FAIL 8 lỗi); nay luật storyboard luôn chạy và cộng với luật kế hoạch. Port nốt `role` và `accent_duration > 0`. Thêm 60 ca parity (tổng 70, khớp Python 70/70; chạy trong cây repo để luật accent được kiểm thật) và test chống trôi hằng số (`python_constants.json` so với hằng Rust chép tay). Chưa làm: đối chiếu với `apps/intro/src/lesson/validate.ts` (Remotion), kế thừa `level/profile/aspect` từ `project.yaml`.
* **2026-12-03 (`999865e`):** Chặn trôi golden parity và siết quy trình: `tools/gen_gate_parity_golden.py --check` (so kết luận đạt/trượt và hằng số đã commit với gate Python hiện tại, bỏ qua câu lỗi Pydantic) chạy thành job `Gate parity golden (Rust ↔ Python)` trong `python-js.yml`; `ci.yml` chạy với mọi PR (trước đây chỉ PR nhắm vào `main`, nên PR xếp chồng lọt qua guardrails); thêm `.github/CODEOWNERS`; thêm quy tắc 13 vào `CLAUDE.md` (viết ca parity trước, không nới test, hàm chọn bộ luật không rơi về đường lỏng, test drift hằng số). Không đổi code Rust.
* **2026-12-03 (`e649948`):** Option C, cầu nối schema (xếp chồng lên PR #9): `tools/gen_storyboard_schema.py` xuất `schemas/storyboard.schema.json` từ mô hình Pydantic (`--check` chạy trong job `Gate parity golden`); test `crates/izumi-gate/tests/schema_bridge.rs` (ca parity + proptest đột biến từng trường) buộc gate Rust không bao giờ lỏng hơn schema. Cầu nối tìm ra lỗ hổng thật: Rust cho qua `profile`, `style_recipe`, `notes`, `outfit`, `accent_anchor`, `custom_component`, `creative_direction`, `image_prompt(s)`, `sfx_prompts`, `accent_pos` sai kiểu hoặc `null`; đã gõ kiểu các trường này (`StringOrObject`, `present`) và giữ ca cố định. Thêm dep dev `jsonschema` 0.64 (tắt default features). Schema chỉ diễn đạt cấu trúc; luật liên trường vẫn do gate và parity giữ. Quy tắc 13 trong `CLAUDE.md` ghi quy trình.
* **2026-12-03 (`1f189c6`):** Cho mọi agent (Antigravity, Codex...) theo cùng bộ luật với Claude (xếp chồng lên PR #10): viết lại `AGENTS.md` (phần "Quy tắc repo" sinh từ `CLAUDE.md` bằng `tools/sync_agent_rules.py`, kèm quy tắc Rust R1–R13 vốn chưa nằm trong repo và quy trình làm việc chuẩn), thêm `.agent/rules/izumi-repo.md` (rule luôn bật cho Antigravity), `CLAUDE.md` quy tắc 14, và bước `--check` trong job lint của `python-js.yml` (đỏ nếu `AGENTS.md` lệch `CLAUDE.md`). Chưa kiểm được cú pháp `trigger: always_on` trên Antigravity thật.
* **2026-12-03 (`d5713d5`):** Thêm [docs/LO-TRINH-RUST.md](docs/LO-TRINH-RUST.md): lộ trình 9 chặng (0–8) từ khung crate tới chạy sản xuất video bằng `izumi.exe` (golden do Python sinh cho mọi bước, Rust làm nhạc trưởng gọi lại Python trước, native hoá QC/mix/logo, client dịch vụ, chuyển `make_visuals.py` thành ops dữ liệu, cache + song song, hub Rust, cắt Python), kèm kỷ luật chính xác/hiệu năng và 4 quyết định cần chốt. Chỉ đổi tài liệu.
* **2026-12-03 (`d5713d5`):** Chốt 4 quyết định của lộ trình theo đề xuất (giữ textts/IMEJI là dịch vụ HTTP, chuyển `make_visuals.py` bằng ghi ops rồi phát lại, gộp hai workspace Rust ở Chặng 5, xin duyệt đổi lối vào `izumi build` khi shadow 0 lệch); thêm mẫu báo cáo tiến độ và bảng "Tiến độ" vào `docs/LO-TRINH-RUST.md`, quy tắc 15 trong `CLAUDE.md` (đồng bộ sang `AGENTS.md` bằng `tools/sync_agent_rules.py`): mọi AI xong việc phải báo cáo tiến độ và bước tiếp theo. Chỉ đổi tài liệu.
* **2026-12-03 (`4ae4ef4`):** Nạp `CHANG-0-STARTER-PACK` cho Chặng 0 (mục 0.1, 0.4, 0.7): thêm `tests/golden_lessons/README.md` (điền đủ 4 bài chuẩn: `try-n2-48-52`, `try-n2-1-8`, `channel-intro-vn`, `biz-mail-ch4-2`), `tools/capture_lesson_golden.py` (5/5 unittest với FFmpeg thật), `deny.toml` và `.github/scripts/check_rust_arch.py` (5/5 unittest, 8/8 crate workspace PASS); cập nhật bảng Tiến độ trong `docs/LO-TRINH-RUST.md`. (`cargo-deny` và `ruff` chưa cài trên máy Windows nên chưa chạy cục bộ).
* **2026-12-03 (`9c1c025`):** Hoàn thành Chặng 0 mục `0.1`–`0.4` phần code & golden: thêm `--plan-json` và `_build_timing.json` vào `apps/opencut/pipeline/4_build.py`, bổ sung fixture `short-blender-sample` (có `*.short.visuals.json` + `blender_shots/b0_office.json`), sinh `plan.*.json` và `metrics.json` cho các bài chuẩn, sửa `tools/tests/test_capture_lesson_golden.py` dùng `importlib.util` để `tools/test_architecture.py` pass 10/10.
* **2026-12-03 (`aa76ee6`):** Hoàn thành Chặng 0 mục `0.6` & `0.7` (`CHANG-0-0.6-0.7-PACK`): port kế thừa `level/profile/aspect` từ `project.yaml` trong `izumi-gate`, thêm 25 ca parity Gate Coder (`crates/izumi-gate/tests/parity_coder.rs`), gộp `.github/workflows/rust.yml` vào `.github/workflows/ci.yml` kèm `check_rust_arch.py` và job `cargo-deny`; sửa vị trí 3 test mới trong `storyboard.rs` về đúng `mod tests`. Toàn bộ `fmt`, `clippy` (cả strict), `cargo test --workspace`, `cargo doc -D warnings` và `check_rust_arch.py` đều PASS (`cargo-deny` chạy trên CI).
* **2026-12-03 (`1461533`, `006a268`):** `tools/gen_gate_parity_golden.py` bỏ cờ `-I` ở hai subprocess (cờ này bỏ user site-packages nên `pydantic` đã cài không import được); golden check pass 70 ca và 11 nhóm hằng số. Viết lại `CLAUDE.md` cho repo Rust (mô tả crate, ranh giới Rust/Python, lệnh cargo chuẩn, sửa đường dẫn `python_constants.json` và `backup_videos_drive.py`), sinh lại `AGENTS.md` (`sync_agent_rules.py --check` khớp).
* **2026-12-03 (`fa49a10`):** Nợ kỹ thuật mục 5: `run_pipeline_command` (`izumi-cli/src/step4_cmd.rs`) dùng `tokio::fs` thay `is_dir()`/`is_file()`/`canonicalize()` đồng bộ trong hàm async. Kiểm: `fmt`, `clippy -D warnings`, `izumi-cli` 23 test pass; `cargo deny check` pass (gói CI mục 2 đã có sẵn `deny.toml`). Chưa làm: viết lại `CLAUDE.md`/`AGENTS.md` (mục 4), gate Director phần còn lại, `run_build` gọi AivisSpeech.
* **2026-12-03 (`5cc590f`):** Merge `main` (PR #10, #11) vào nhánh lộ trình: quy tắc báo cáo tiến độ đổi số từ 14 thành **15** (số 14 đã thuộc quy tắc đồng bộ `AGENTS.md`); `AGENTS.md` sinh lại bằng `python tools/sync_agent_rules.py` (`--check` khớp), bỏ dòng thêm tay trước đó. Chỉ đổi tài liệu.
* **2026-12-03 (`428b6a5`):** Hoàn tất Chặng 0 (`0.1`–`0.5` -> `DONE`): nạp `CHANG-0-0.5-PARITY-CLI-PACK` (`crates/izumi-cli/src/parity_cmd.rs` + `main.rs`, `izumi parity lesson` chạy tự khớp `11/11` trên `try-n2-1-8` & `try-n2-48-52`, `2/2` trên `channel-intro-vn`), bổ sung đo thời gian + đỉnh VRAM/RAM (`_build_timing.json`) cho `4_build.py` ở cả `izumi-studio-rust` và `D:\AI\izumi-studio`, ghi bảng baseline Chặng 0 vào `README.md` và cập nhật bảng Tiến độ trong `docs/LO-TRINH-RUST.md`. Toàn bộ `fmt`, `clippy` (cả strict) và `cargo test --workspace` đều PASS.
* **2026-12-03 (`d2f260a`):** Mở màn Chặng 1 (`CHANG-1-SLICE-1A-PACK`, Lát cắt 1A: `1.1`–`1.3` nền tảng): thêm `crates/izumi-pipeline/src/{plan,runner,lease_guard}.rs`, `orchestrator::run_plan_steps`, bật `tokio` feature `"fs"` trong `izumi-pipeline/Cargo.toml`, sửa `&conn` ở `step4_cmd.rs`, và sinh `tests/golden_lessons/try-n2-96-99/plan.{full,preview}.json`. Toàn bộ `fmt`, `clippy` (cả strict), `cargo test --workspace` và `check_rust_arch.py` (8/8 crate) đều PASS.
* **2026-12-03 (`543662d`):** Hoàn tất Lát cắt 1B Chặng 1 (`CHANG-1-SLICE-1B-PACK`, mục `1.1`–`1.4`): port 100% `_build_steps_meta` sang `build_lesson_plan` (`plan.rs`), đối chiếu `plan_parity.rs` khớp **0 lệch** với `try-n2-96-99` (`plan.full.json` 20 bước & `plan.preview.json` 11 bước), thêm bảng `job_steps` + `record_step_start`/`record_step_finish`/`list_job_steps` vào `crates/izumi-db/src/lib.rs` và `run_plan_with_db` vào `orchestrator.rs`. Toàn bộ `fmt`, `clippy` (cả strict), `cargo test --workspace` và `check_rust_arch.py` (8/8 crate) đều PASS.
* **2026-12-03 (`2632022`):** Quyết định `Q5` — bỏ hẳn Aoi / Ollama khỏi dự án: cập nhật `docs/LO-TRINH-RUST.md` (mục `1.3`, `1.5`, `6.5`, thêm `Q5`), `CLAUDE.md` (đồng bộ sang `AGENTS.md`), `video-pipeline.md` (và `workspace/gemini-drive-pack`), `4_build.py` (bỏ gọi Ollama `:11434`, đổi preview QC sang kiểm `_preview/*.png` + DOM gate), `izumi-pipeline::lease_guard` (bỏ gọi `evict_ollama_aoi`), và `izumi doctor` (bỏ check `ollama_aoi`). Toàn bộ Rust checks, `sync_agent_rules --check`, `check_rust_arch.py` và `test_architecture.py` (10/10) đều PASS.
* **2026-12-03 (`e5d80f5`):** Hoàn tất Chặng 1 mục `1.5` & nối CLI `izumi pipeline build`: thêm `verify_preview_gate` (+ 4 unit test) trong `orchestrator.rs`, nối `step4_cmd.rs` sang `build_lesson_plan` + `run_plan_with_db` (`--stage`, `--plan-json`, `--list-steps`, `--from`, `--override-preview-gate`, giữ `--bundle-only`), xóa `tools/qwen_mcp_server.py` (cập nhật `tools/test_architecture.py`, `CLAUDE.md` → `AGENTS.md`). Toàn bộ Rust checks, `test_architecture.py` (10/10) và smoke test `izumi pipeline build --list-steps` / `--dry-run` trên `try-n2-96-99` đều PASS.
* **2026-12-03 (`1ebbd55`):** Sửa 4 lỗi GitHub Actions CI trên `main`: cập nhật `deny.toml` (`ignore = ["RUSTSEC-2026-0543"]`, `private = { ignore = true }`, `allow-wildcard-paths = true`), loại trừ fixture `crates/izumi-gate/tests/parity_coder` khỏi `ruff.toml`, cập nhật `test_4_build_hardening.py` & `test_custom_scene_gate.py` theo quyết định `Q5` (không gọi `_inspect_preview_image_with_aoi` và `tools/qwen_mcp_server.py`). Kiểm cục bộ 15/15 OpenCut tests & 10/10 `test_architecture.py` đều PASS.
* **2026-12-03 (`f6002d1`):** Bổ sung `license = "MIT"` vào `[workspace.package]` + `license.workspace = true` & `publish = false` cho 8 crate workspace (làm xanh `cargo-deny`), và cập nhật `test_phase5a.py` bỏ mock `_inspect_preview_image_with_aoi` theo `Q5` (23/23 Hub/OpenCut stdlib tests PASS).
* **2026-12-03 (`84a4554`):** Thêm `"CDLA-Permissive-2.0"` (`webpki-roots`) vào `deny.toml` — toàn bộ 3 workflow GitHub Actions (`assets-wired`, `python-js-ci`, `Izumi Studio Rust CI` gồm `Cargo Deny`) xanh 100% trên `main`.
