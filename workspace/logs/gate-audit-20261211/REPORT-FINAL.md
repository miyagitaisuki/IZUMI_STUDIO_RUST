# Báo cáo Gate Audit — IZUMI_STUDIO_RUST (bản làm việc ổ D)

- Ngày đo: 2026-12-11 01:44–01:49 (+07), tức 2026-12-10T18:44–18:49Z
- Runner: Aoi (`@hermes`) — script `run_gate_audit.sh`, log thô `01-fmt.log` → `07-arch.log`, `summary.tsv`, `progress.log`, `00-baseline.txt`
- Tổng hợp: Izumi (điều phối) từ log thô trên đĩa
- Baseline: `D:/AI/izumi-studio-rust`, HEAD `f131a6d1daa5dae807dcd07764a374b65589a27d`
- **Cảnh báo baseline:** cây làm việc đang có nhiều thay đổi chưa commit (gồm bản vá gate của Izumi ngày 2026-12-10 và loạt thay đổi của thầy). Mọi kết luận dưới đây là về **cây làm việc hiện tại**, không phải HEAD sạch.

## 1. Trạng thái tổng — 2/7 gate xanh

| # | Gate | Lệnh | Thời gian | Exit | Trạng thái |
|---|------|------|-----------|------|-----------|
| 1 | fmt | `cargo fmt --all -- --check` | 1,5 s | 0 | **PASS** |
| 2 | clippy | `cargo clippy --workspace --all-targets -- -D warnings` | 8,1 s | 101 | FAIL |
| 3 | test | `cargo test --workspace` | 297 s | 101 | FAIL (chưa chạy test nào) |
| 4 | doc | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` | 13 s | 101 | FAIL |
| 5 | deny | `cargo deny check` | 1,4 s | 1 | FAIL (môi trường) |
| 6 | ruff | `python -m ruff check .` (thay thế, xem mục 3) | 0,4 s | 0 | **PASS** |
| 7 | architecture | `python tools/test_architecture.py` | 0,13 s | 2 | FAIL (thiếu file) |

## 2. Chi tiết lỗi theo gate

### Gate 2 — clippy: cây làm việc không biên dịch được (API `izumi-db` lệch pha)
- `crates/izumi-pipeline/src/short.rs:9` — unresolved import `izumi_db::factory`
- `crates/izumi-pipeline/src/blender.rs:324,357` — `SceneCacheEntry` thiếu trường `render_duration_ms`; `IzumiDb` thiếu method `put_scene_cache_timed`
- Cùng lỗi ở `tts.rs:183`, `assets2b.rs:798,827`
- Nhận định: phía `izumi-pipeline` đã gọi API mới của `izumi-db` nhưng phía định nghĩa chưa có (hoặc đã bị đổi tên). Đây là trạng thái dở dang của cây chưa commit, không phải lỗi logic đã phát hành.

### Gate 3 — test: chết ở khâu link, 0 test được chạy (artifact của chính lượt audit)
- `error: failed to remove file target\debug\izumi.exe — Access is denied (os error 5)` sau khi compile `izumi-cli`.
- Nguyên nhân: tiến trình Hub debug (`target/debug/izumi.exe hub up`, PID 12836) do Izumi bật cho lượt render trước vẫn đang giữ file exe, Windows không cho cargo thay thế file đang chạy.
- Kết luận: **gate test lượt này không có giá trị kết luận** về chất lượng test. Phải chạy lại sau khi dừng Hub debug (hoặc cho Hub chạy bằng bản release).

### Gate 4 — doc: lỗi intra-doc link
- `apps/opencut/crates/render/src/bin/sprite_prescale.rs:136` — comment `RGB [0,255]` bị rustdoc hiểu là link `[0,255]` → `unresolved link to '0,255'`, fail với `-D warnings`.
- Lỗi nhỏ, sửa bằng cách thoát link (backtick) hoặc viết lại câu.

### Gate 5 — deny: không khởi động được git
- `failed to spawn git: Access is denied (os error 5)` khi fetch advisory-db từ GitHub.
- Đây là lỗi môi trường của phiên chạy gate (PATH/quyền spawn tiến trình), không phải kết quả kiểm tra advisory.

### Gate 7 — architecture: file đã không còn trong cây làm việc
- `tools/test_architecture.py`: **No such file or directory**.
- Kiểm tra thực tế: `tools/` ở bản ổ D hiện chỉ còn `review.ps1`, `tests/`, `Modelfile.izumi-qwen` và `__pycache__` (còn sót `test_architecture.cpython-*.pyc`). Loạt file `tools/*.py` gốc đã bị xoá khỏi working tree (chưa commit).
- Lệnh chuẩn trong AGENTS.md vì thế trỏ vào file không tồn tại.

## 3. Lỗ hổng môi trường/lệnh chuẩn (quan sát thêm)

1. **Thiếu ruff binary và `.venv` ở gốc repo:** lệnh chuẩn `ruff check .` không chạy được trên máy này; lượt audit phải dùng `python -m ruff check .` (0.17.6, PASS). CI và máy local đang lệch cách gọi.
2. **`PYTHONPATH` nhiễm từ terminal agent:** venv của repo từng nạp nhầm thư viện của Hermes gây lỗi DLL (đã gặp ở bước Whisper của pipeline bài `try-n2-16-21`). Mọi runner gate nên chủ động tách biến này.
3. **Thiếu `git` trên PATH sạch của phiên audit:** `cargo deny` không spawn được git.

## 4. Hướng fix — ưu tiên giảm dần

- **P0 — Chốt trạng thái cây ổ D:** hoặc bổ sung API còn thiếu cho `izumi-db` (`factory`, `SceneCacheEntry.render_duration_ms`, `IzumiDb::put_scene_cache_timed`) cho khớp các lời gọi trong `izumi-pipeline`, hoặc gỡ các lời gọi đó — chọn một chiều để cây biên dịch xanh. Đây là nút thắt khiến clippy/test/doc đỏ dây chuyền.
- **P0 — Chạy lại gate test đúng cách:** dừng Hub debug trước khi `cargo test`, hoặc đặt `CARGO_TARGET_DIR` riêng cho audit; tốt hơn nữa cho Hub chạy bằng bản release để target debug trống cho cargo.
- **P1 — Rà soát việc xoá `tools/*.py`:** xác nhận chủ đích; khôi phục `test_architecture.py` (và các file đã xoá khác nếu cần) hoặc cập nhật lệnh chuẩn trong AGENTS.md + `review.ps1` theo tên file mới.
- **P1 — Chuẩn hoá môi trường gate:** đưa `git` vào PATH cho mọi phiên chạy gate; thống nhất một cách gọi ruff (cài binary hoặc dùng `python -m ruff` trong `review.ps1`); với `cargo deny`, cân nhắc advisory-db snapshot offline để không phụ thuộc mạng/git lúc audit.
- **P2 — Sửa doc link:** `sprite_prescale.rs:136` đổi `[0,255]` thành `` `[0,255]` `` (backtick).

## 5. Hướng tối ưu (đề xuất để Nagi phân tích sâu từ bộ log này)

1. **Song song hoá theo nhóm:** fmt/ruff/deny/architecture độc lập, chạy song song; clippy/test/doc dùng chung target khoá nên giữ tuần tự trong nhóm nặng. Tổng thời gian audit lý tưởng giảm còn ~thời gian của gate nặng nhất thay vì cộng dồn.
2. **Tách target cho audit:** `CARGO_TARGET_DIR` riêng cho các lượt đo để không đụng file exe đang chạy (Hub/dashboard) và giữ cache ổn định giữa các lần đo.
3. **Hai tầng gate:** tầng nhanh (<30 s: fmt, ruff, arch, unit test crate vừa đổi) chạy mỗi commit; tầng đầy đủ (clippy + test + doc toàn workspace) chạy nightly/PR.
4. **Đo theo xu hướng:** giữ `summary.tsv` theo tuần, theo dõi p95 thời gian từng gate để phát hiện gate chậm dần (hiện test compile lại toàn bộ từ đầu khi đổi feature/exe — 297 s rồi chết ở khâu link).
5. **Audit định kỳ với `--no-fail-fast`** cho `cargo test` để lộ toàn bộ lỗi trong một lượt thay vì dừng ở lỗi compile/linker đầu tiên.
6. **Một lệnh `review.ps1` duy nhất tự phòng thủ môi trường:** tự tách `PYTHONPATH`, kiểm tra trước `git`/`ruff`/file script tồn tại và báo rõ thiếu gì thay vì để từng gate chết riêng lẻ khó hiểu.

## 6. Kết luận và bước tiếp

- Trên cây làm việc hiện tại: **2/7 gate xanh** (fmt, ruff). Ba gate Rust đỏ chủ yếu vì cây đang dở dang ở API `izumi-db` (P0) và một artifact do chính lượt audit gây ra (Hub debug khoá exe). Chưa thể kết luận chất lượng của HEAD sạch từ lượt này.
- Bước tiếp khi máy bật lại: (1) chốt P0 để cây biên dịch xanh, (2) audit lại gate test sau khi dừng Hub debug, (3) gửi thư mục log này cho Nagi phân tích tĩnh sâu và đối chiếu mục 5.
