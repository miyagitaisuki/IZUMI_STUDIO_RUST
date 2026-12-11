# Gate Audit — IZUMI_STUDIO_RUST (bản ổ D, cây `0fb639e`)

- Measured (UTC/local): 2026-12-11T08:28:04Z–08:34:04Z / 2026-12-11 15:28–15:34 (+07)
- Repo: `D:/AI/izumi-studio-rust`; HEAD `0fb639e417c4332b5ed61db874b53c803dff71dd` — `docs: ghi 0d43989 vao Lich su thay doi` (hơn `origin/main` 2 commit; đã `fetch`, không pull vì HEAD đã mới nhất)
- Worktree: có thay đổi chưa commit (`workspace/gemini-drive-pack/...`, `IDEA.md`, patch files, `workspace/logs/`, `workspace/opencut.db`, ...); baseline đầy đủ: `00-baseline.txt`
- Runner: `workspace/logs/gate-audit-20261211-b/run_gate_audit.sh` (copy từ runner hôm qua; giữ nguyên 7 lệnh gate; chỉ sửa LOG dir + POSIX git PATH). Log thô `01-fmt.log`→`07-arch.log`, `summary.tsv`, `progress.log`.
- Env: mọi gate `env -u PYTHONPATH -u PYTHONHOME`; Hub debug không chạy nên không lock exe.
- So sánh: audit hôm qua (run 3, cây `f131a6d`): **2/7 xanh** (fmt, ruff). Hôm nay: **5/7 xanh**.

## Summary

| # | Gate | Command | Time | Exit | Status | Main issue |
|---|---|---|---|---|---|---|
| 1 | fmt | `cargo fmt --all -- --check` | 1,388 ms | 0 | **PASS** | — |
| 2 | clippy | `cargo clippy --workspace --all-targets -- -D warnings` | 10,181 ms | 0 | **PASS** | — (P0 hôm qua đã hết) |
| 3 | test | `cargo test --workspace` | 328,886 ms | 101 | **FAIL** | `izumi-bin`: 32 passed / 1 failed (`doctor::tools::tests::subprocess_timeout_triggers_cleanly`); cargo dừng ở target đầu đỏ nên các crate sau chưa chạy |
| 4 | doc | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` | 17,894 ms | 0 | **PASS** | — (link `[0,255]` đã được sửa) |
| 5 | deny | `cargo deny check` | 2,738 ms | 0 | **PASS** | `advisories ok, bans ok, licenses ok, sources ok` (POSIX git PATH, không còn lỗi spawn git) |
| 6 | ruff | `python -m ruff check .` (thay thế vì thiếu binary `ruff`) | 463 ms | 0 | **PASS** | — |
| 7 | arch | `python tools/test_architecture.py` | 135 ms | 2 | **FAIL (OBSOLETE)** | file đã bị xoá có chủ đích ở `0f421cf`, không phải regression |

## So với hôm qua — P0 đã hết chưa

- **P0 clippy/API `izumi-db` — HẾT.** Hôm qua run chính đỏ 7 lỗi `izumi-pipeline` (thiếu `factory`/`render_duration_ms`/`put_scene_cache_timed`) nhưng rerun sau `cargo clean -p izumi-db` đã PASS, kết luận stale artifact. Hôm nay clippy **PASS ngay từ đầu (10,2 s)**, không cần clean. Không còn lệch API.
- **Doc link — HẾT.** `sprite_prescale.rs:136` đã sửa, doc PASS 17,9 s.
- **Deny/PATH — HẾT.** Với POSIX git PATH, deny PASS 2,7 s, advisories/bans/licenses/sources đều ok.
- **Test — ĐỔI DẠNG LỖI, chưa xanh.** Hôm qua: chết ở link (0 test, do exe bị Hub giữ). Hôm nay: compile + chạy được, `izumi-bin` 32/33 pass; 2 test `promote_anchor` từng đỏ hôm qua **nay đã PASS** (test-isolation đã được sửa hoặc DB state đổi). Lỗi còn lại là 1 test khác (xem dưới).
- **Gate 7 — vẫn đỏ nhưng là OBSOLETE**, không phải regression: lệnh chuẩn trỏ file không còn tồn tại. Guard thay thế `check_rust_guardrails.ps1` hôm qua chạy PASS.

## Lỗi còn lại

### Gate 3 — test: 1 fail `subprocess_timeout_triggers_cleanly`
- Log: `03-test.log`. `test doctor::tools::tests::subprocess_timeout_triggers_cleanly ... FAILED`; panic tại `crates/izumi-cli/src/doctor/tools.rs:145:9` — `expected command to time out`.
- Nghĩa: test sinh một tiến trình con và kỳ vọng nó bị timeout-kill, nhưng tiến trình con đã thoát trước hạn nên không timeout. Nhóm nguyên nhân: môi trường máy nhanh/chậm khác kỳ vọng, lệnh sleep dùng trong test, hoặc hành vi timeout trên Windows/MSYS khác CI. Không liên quan promote-anchor/DB.
- Hạn chế kết luận: cargo (không `--no-fail-fast`) dừng ở target `izumi-bin` đỏ đầu tiên — **các crate/test sau chưa chạy**. Muốn toàn cảnh phải rerun `--no-fail-fast` (hôm qua rerun kiểu này cho 88 ok / 1 target fail).
- Đề xuất: chạy lại riêng test này (`cargo test -p izumi-cli --bin izumi doctor::tools::tests::subprocess_timeout_triggers_cleanly`) để xem flaky hay ổn định; nếu ổn định đỏ thì sửa test (tăng margin timeout hoặc dùng lệnh chắc chắn treo), không nới test cho qua.

## Bottlenecks
- Test 329 s, hầu hết là compile workspace từ đầu; phần chạy test `izumi-bin` chỉ ~0,5 s. Nếu cache ấm hoặc `--no-fail-fast` + target riêng, tổng thời gian chẩn đoán giảm mạnh.
- Doc 17,9 s (tăng từ 13 s do document toàn workspace khi cây đã xanh).
- Clippy 10,2 s; deny 2,7 s; fmt/ruff/arch < 1,5 s.

## Not run / caveats
- Không rerun `--no-fail-fast` trong lượt này (để log chính phản ánh đúng lệnh chuẩn). Toàn cảnh các crate sau `izumi-bin` chưa có.
- Gate 7 giữ lệnh cũ để so sánh; guard thay thế không chạy trong lượt này (hôm qua đã PASS 1,7 s).
- Chỉ đo + ghi log; không sửa source, không commit/push. Không đụng tiến trình của thầy (Hub vốn đã không chạy).

## Conclusion
- Cây `0fb639e`: **5/7 xanh** (fmt, clippy, doc, deny, ruff). Mọi P0 hôm qua (clippy/API, doc link, deny/PATH) đã hết; 2 test promote-anchor cũng đã xanh.
- Còn **1 test đỏ** (`subprocess_timeout_triggers_cleanly`) + **1 gate obsolete** (arch). Việc tiếp theo: xác định test timeout là flaky hay thật (chạy lẻ + rerun `--no-fail-fast`), cập nhật danh sách gate 7, rồi mới kết luận suite xanh.
