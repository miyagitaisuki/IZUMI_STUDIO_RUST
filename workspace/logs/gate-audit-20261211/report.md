# Gate Audit — IZUMI_STUDIO_RUST (bản làm việc ổ D)

- Measured (UTC/local): 2026-12-10T18:44:30Z–18:53Z / 2026-12-11 01:44–01:53 (+07)
- Runner/tools: Aoi (`run_gate_audit.sh`), Rust 1.98.1, Python 3.15.2, ruff 0.17.6; không có `.venv`, không có binary `ruff` trên PATH
- Repo: `D:/AI/izumi-studio-rust`
- HEAD: `f131a6d1daa5dae807dcd07764a374b65589a27d` — `style: format and fix clippy in sprite_prescale.rs`
- Worktree: **22 modified, 19 untracked, 2 staged deletions** — cây đang dở dang, gồm bản vá gate của Izumi và thay đổi của thầy; kết luận dưới đây là của cây hiện tại, không phải HEAD sạch. Baseline đầy đủ: `00-baseline.txt`.
- Env isolation: mọi gate chạy `env -u PYTHONPATH -u PYTHONHOME` (option trước assignment); PATH dùng `/c/Program Files/Git/cmd` cho các lệnh cần spawn `git`; `cargo`/`python` gọi bằng absolute path.
- Official run: `summary.tsv`, `progress.log`, `01-fmt.log` → `07-arch.log`; diagnostics: `reruns/`; các lượt chạy lỗi runner 127 được giữ trong `attempt1/`, `attempt2/` và **không** dùng làm kết quả.
- Lưu ý: `REPORT-FINAL.md` có trong thư mục là bản tổng hợp cũ; kết luận "clippy do API lệch" trong đó đã bị bác bỏ bởi rerun sau `cargo clean -p izumi-db` (xem Gate 2).

## Summary

| # | Gate | Command | Time | Exit | Status | Main issue |
|---|---|---|---|---|---|---|
| 1 | fmt | `cargo fmt --all -- --check` | 1,461 s | 0 | **PASS** | — |
| 2 | clippy | `cargo clippy --workspace --all-targets -- -D warnings` | 8,125 s | 101 | **FAIL** | 7 lỗi biên dịch trong `izumi-pipeline`; nguyên nhân là rlib `izumi-db` cũ trong `target`; rerun sau `cargo clean -p izumi-db` PASS 6,340 s |
| 3 | test | `cargo test --workspace` | 296,795 s | 101 | **FAIL (blocked ở link, 0 test)** | `target/debug/izumi.exe` bị khoá bởi `izumi.exe` PID 12836 đang chạy; diagnostic với target riêng: 2 test fail trong `izumi-cli` |
| 4 | doc | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` | 12,975 s | 101 | **FAIL** | intra-doc link `0,255` ở `apps/opencut/crates/render/src/bin/sprite_prescale.rs:136:88` |
| 5 | deny | `cargo deny check` | 1,396 s | 1 | **FAIL (runner/PATH)** | `failed to spawn git: Access is denied`; rerun với POSIX PATH PASS 2,401 s |
| 6 | ruff | `python -m ruff check .` (thay thế vì thiếu binary `ruff`) | 399 ms | 0 | **PASS** | — |
| 7 | arch | `python tools/test_architecture.py` | 134 ms | 2 | **OBSOLETE / FAIL** | file đã bị xoá có chủ đích trong `0f421cf`; guard hiện hành `check_rust_guardrails.ps1` PASS 1,731 s |

## Findings

### Gate 2 — clippy — FAIL (stale artifact, không phải lệch API source)

- Log: `02-clippy.log`; 7 lỗi, tất cả trong `crates/izumi-pipeline`:
  - `short.rs:9` — `unresolved import izumi_db::factory` (E0432)
  - `blender.rs:324` — `SceneCacheEntry` không có `render_duration_ms` (E0609)
  - `blender.rs:357`, `tts.rs:183`, `assets2b.rs:827` — không có method `IzumiDb::put_scene_cache_timed` (E0599)
  - `assets2b.rs:798`, `tts.rs:232` — `SceneCacheEntry` không có `render_duration_ms` (E0609)
- Tuy nhiên `crates/izumi-db/src/lib.rs` có `pub mod factory` (độ 9), `render_duration_ms` (độ 43) và `pub fn put_scene_cache_timed` (độ 334). Nghịch lý này chỉ giải thích được bằng rlib/fingerprint cũ.
- Xác nhận: `cargo clean -p izumi-db` rồi `cargo clippy --workspace --all-targets -- -D warnings` → **PASS 6,340 ms** (`reruns/02-clippy-after-clean.log`).
- Classification: **stale Cargo artifact/fingerprint**. Không sửa source.
- Action: nếu máy/CI vẫn còn target cũ, chạy `cargo clean -p izumi-db` (hoặc clean workspace) trước gate; ghi vào runbook. Không kết luận "API lệch" từ lượt có stale artifact.

### Gate 3 — test — FAIL (official không chạy test; diagnostic cho 2 lỗi thật)

- Log chính: `03-test.log`. Stage: `Compiling` → `error: failed to remove file target\debug\izumi.exe ... Access is denied (os error 5)`; `warning: build failed`. **0 test được chạy**.
- `tasklist` cho thấy `izumi.exe` PID 12836 đang chạy (16 K) và giữ file exe; Windows không cho cargo thay thế file đang chạy. Đây là **lock**, không phải lỗi test.
- Diagnostic 1 (target riêng `target/audit-gate`, `CARGO_TARGET_DIR`): `03-test-isolated.log` — compile 9m47s, chạy `izumi-bin`: 33 tests, **31 passed, 2 failed**; cargo dừng ở target fail.
- Diagnostic 2 (`--no-fail-fast`, cùng target): `03-test-isolated-noffail.log` — 93,7 s incremental; **88 dòng `test result: ok`**, 1 target fail (`-p izumi-cli --bin izumi`); mọi target/unit/doctest khác pass.
- 2 lỗi fail:
  - `quality_cmd::tests::promote_anchor_enforces_size_limit_count_limit_and_writes_sha256` — panic `quality_cmd.rs:993`
  - `quality_cmd::tests::promote_anchor_rejects_zero_max_kb_and_handles_same_target_safely` — panic `quality_cmd.rs:1112`
  - Thông báo: `promote-anchor blocked: latest run '7e5bf574-...' for 'try-n2-16-21' ... used quality gate override (... PENDING_HUMAN_REVIEW ...)`
- Nguyên nhân: test gọi `promote_anchor_impl` với `db: None`, nhưng `check_promote_anchor_override_guard` → `resolve_explicit_or_default_db` tìm `workspace/opencut.db` trong workspace và đọc run/override thật. Test không cô lập DB → phụ thuộc state của workspace. Đây là **test isolation defect** (hoặc hành vi default DB không phù hợp cho programmatic call), không phải dữ liệu test bị sai.
- Action: cho test dùng temp DB (`db: Some(temp_db)` hoặc `IZUMI_DB_PATH` trỏ temp), hoặc đổi guard để không đọc default DB khi không phải CLI; sau đó chạy lại `-p izumi-cli`. Không nới test.

### Gate 4 — doc — FAIL (real source/doc issue)

- Log: `04-doc.log`: `error: unresolved link to '0,255'` tại `apps/opencut/crates/render/src/bin/sprite_prescale.rs:136:88`; rustdoc hiểu `[0,255]` trong comment là link, fail với `-D warnings`.
- Classification: **real doc/source issue** (không phải stale artifact/lock).
- Action: đổi `[0,255]` thành `` `[0,255]` `` hoặc viết lại câu; chạy lại `cargo doc`. Lỗi nhỏ nhưng làm gate doc đỏ.

### Gate 5 — deny — FAIL (runner/PATH; diagnostic PASS)

- Log: `05-deny.log`: `failed to spawn git: Access is denied (os error 5)` khi reset/fetch `RustSec/advisory-db`.
- Cause: runner đặt PATH kiểu Windows; cargo/MSYS không spawn đúng `git` (hoặc chọn `/ucrt64/bin/git` không chạy được). Không phải lỗi advisory/license.
- Rerun: `PATH='/c/Program Files/Git/cmd:/c/Users/miyag/.cargo/bin:/usr/local/bin:/usr/bin:/bin'` → **PASS 2,401 ms**, output `advisories ok, bans ok, licenses ok, sources ok` (có cảnh báo duplicate/yanked/license allowance trong cây dependency, không fail).
- Classification: **environment/PATH**. Action: ghi exact PATH vào runner; cân nhắc snapshot advisory-db offline để audit không phụ thuộc mạng/git.

### Gate 6 — ruff — PASS

- Log: `06-ruff.log`; `python -m ruff check .` → exit 0, 399 ms (ruff 0.17.6).
- Lưu ý: không có binary `ruff` trên PATH và không có `.venv` ở gốc; lệnh chuẩn `ruff check .` không chạy được trên máy này. CI/local đang lệch cách gọi. Không sửa code; ghi rõ lệnh thay thế.

### Gate 7 — architecture — OBSOLETE (file đã bị xoá có chủ đích)

- Log: `07-arch.log`: `can't open file '.../tools/test_architecture.py'` (exit 2, 134 ms).
- `git log`/tree: `tools/test_architecture.py` không còn trong current tree; bị xoá trong `0f421cf` (`feat(ch8): remove 133 redundant .py files and port CI guards to Bash/Rust`). Đây là **obsolete gate list**, không phải file bị làm hỏng.
- Guard hiện hành: `.github/scripts/check_rust_guardrails.ps1` (rules unsafe/SAFETY, `thread::sleep`, `.clone()`/CLONE_REASON) → **PASS 1,731 s** (`reruns/07-guardrails-replacement.log`).
- Lưu ý: guard PowerShell là lint rule, không chắc tương đương đầy đủ các assertion architecture của `test_architecture.py` cũ; cần chốt coverage trước khi thay gate 7 bằng nó.
- Action: cập nhật danh sách 7 gate (thay lệnh cũ bằng guard hiện hành hoặc guard Rust/Bash mới do ch8 port), và cập nhật `AGENTS.md`/`review.ps1` nếu còn trỏ file cũ.

## Bottlenecks / slow points

- `cargo test --workspace` chính: 296,8 s, gần như toàn bộ là compile; sau compile chết ở link vì exe đang chạy → 0 test. Đây là điểm chậm/nhầm lẫn lớn nhất của lượt chính.
- Diagnostic test: 9m47s compile (target mới), phần test chỉ ~0.5 s; `--no-fail-fast` incremental 93,7 s.
- clippy: 8,1 s khi fail sớm; 6,3 s sau khi clean `izumi-db` (và vẫn fail sớm/đầy đủ tùy trạng thái target).
- doc: 13,0 s, dừng ở lỗi link sau khi document vài crate.
- fmt/ruff/deny/guardrails: 0,4–2,4 s; không phải điểm chậm.
- Cargo chạy tuần tự, chung target; không có `--timings`, nên không có breakdown theo crate. Nên thêm `--timings`/nextest để tìm crate chậm.

## Reruns & diagnostics

| Purpose | Command/log | Result |
|---|---|---|
| Clean stale `izumi-db` + clippy | `cargo clean -p izumi-db`; `cargo clippy --workspace --all-targets -- -D warnings` → `reruns/02-clippy-after-clean.log` | **PASS 6,340 s** |
| deny với POSIX git PATH | `env -u ... PATH='/c/Program Files/Git/cmd:...' cargo deny check` → `reruns/05-deny-fixed.log` | **PASS 2,401 s** |
| Guard arch hiện hành | `powershell ... check_rust_guardrails.ps1` → `reruns/07-guardrails-replacement.log` | **PASS 1,731 s** |
| Test isolation (target riêng) | `CARGO_TARGET_DIR=target/audit-gate cargo test --workspace` → `reruns/03-test-isolated.log` | exit 101, 588,794 ms; `izumi-bin` 31 pass/2 fail |
| Test no-fail-fast | `cargo test --workspace --no-fail-fast` (cùng target) → `reruns/03-test-isolated-noffail.log` | exit 101, 93,700 ms; 88 ok, 1 target fail |
| Lượt 1–2 (runner bug) | `attempt1/`, `attempt2/` | toàn bộ exit 127 do `env` đặt option sau assignment; **không** là kết quả repo |

## Not run / caveats

- `cargo test --workspace` chính **không phải** kết quả test: chết ở link vì lock. Kết luận test chỉ có từ diagnostic target riêng (khác target/artifact của lượt chính).
- Gate 7 lệnh cũ không tồn tại; guard PowerShell đã chạy là diagnostic, chưa chứng minh tương đương coverage của file cũ.
- deny diagnostic vẫn phụ thuộc mạng/advisory-db; chưa chạy offline snapshot.
- Không sửa source, không commit/push/merge. Đã thêm `target/audit-gate/` và thư mục logs (build artifact/log, không phải source).
- `REPORT-FINAL.md` (bản cũ) kết luận clippy do API lệch; báo cáo này bác bỏ bằng clean rerun.

## Preliminary optimization suggestions

1. **Two-tier gate:** fast tier (fmt, ruff, guardrails, deny offline) mỗi commit/PR; full tier (clippy + test + doc) nightly hoặc khi đổi Rust/core.
2. **Isolated target cho audit:** `CARGO_TARGET_DIR` riêng để không đụng `target/debug/izumi.exe` đang chạy; hoặc dừng/để Hub chạy release trước khi test debug. Không kill process của thầy.
3. **Test isolation:** cho `promote_anchor`/test dùng temp DB hoặc `IZUMI_DB_PATH`; tránh đọc `workspace/opencut.db` mặc định khi gọi programmatic. Đây là việc làm 2 test đỏ.
4. **Doc:** backtick `[0,255]` ở `sprite_prescale.rs:136`; thêm pre-commit/CI check doc link.
5. **Gate list:** thay `tools/test_architecture.py` bằng guard hiện hành/Rust-Bash port sau khi chốt coverage; thống nhất cách gọi `ruff` (binary hoặc `python -m ruff`) và có `.venv`/toolchain rõ.
6. **Build cache:** chuẩn hoá `cargo clean -p`/fingerprint khi đổi API cross-crate; tránh để rlib cũ gây red giả.
7. **Đo thời gian:** `cargo ... --timings`/nextest, lưu p95 theo crate; tách fast gates song song bằng target riêng (chỉ khi RAM/CPU cho phép).
8. **deny offline:** snapshot advisory-db hoặc cấu hình offline để audit không phụ thuộc git/network.

## Conclusion

- Lượt chính: **2/7 xanh** (fmt, ruff); clippy/deny đỏ do artifact cũ/PATH runner (đều PASS khi rerun đúng); test chính đỏ do lock exe (không chạy test); doc đỏ thật ở 1 chỗ; gate 7 lệnh cũ đã bị xoá.
- Diagnostic: test với target riêng cho thấy **2 lỗi thật trong `izumi-cli`** do test isolation (default `workspace/opencut.db` có override); mọi target khác pass. Đây là việc cần sửa trước khi kết luận `cargo test` xanh.
- Ưu tiên: (1) cô lập DB cho test, (2) sửa doc link, (3) cập nhật gate 7/danh sách gate, (4) chuẩn hoá runner/PATH và clean artifact; rồi audit lại toàn bộ 7 gate trên cây đã chốt.