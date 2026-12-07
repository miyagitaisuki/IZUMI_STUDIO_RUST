# Sổ tay Chuyển đổi Hub Python ➔ Hub Rust (`CUTOVER` — Chặng 6.6)

Tài liệu này khóa quy trình chạy song song (shadow `:8701`), điều kiện nghiệm thu **0 lệch**, bước chuyển cổng mặc định `:8700` (chỉ thực hiện khi thầy duyệt), và đường lui tức thì về Hub Python trong vòng 30 giây.

## 1. Điều kiện tiền kiểm (Pre-flight)

Chỉ mở pha Shadow khi toàn bộ các mục sau đều **XANH** trên `main`:

- [ ] Toàn bộ 106 ca parity trong `crates/izumi-hub/tests/parity/*.json` đã có bản test Rust xanh (`6.0`, `6.2`, `6.3`, `6.4`, `6.5`, `1.x`; 3 ca bỏ theo `Q5`).
- [ ] `cargo test -p izumi-hub` và `cargo clippy -p izumi-hub --all-targets -- -D warnings` xanh trên Windows 11.
- [ ] `powershell.exe -File .github/scripts/check_rust_guardrails.ps1` đạt `0 error(s)`.
- [ ] 4 dịch vụ thật (`AivisSpeech :10101`, `textts :8000`, `imeji_v2 :8002`, `Blender 4.5.17 LTS`) đang hoạt động bình thường trong `D:\AI\izumi-studio-rust`.

## 2. Pha 1 — Chạy song song Shadow (`:8700` Python vs `:8701` Rust)

Giữ Hub Python chạy bình thường ở cổng sản xuất `:8700`, bật Hub Rust ở cổng bóng `:8701`:

```powershell
# Terminal 1 — Hub Python (sản xuất hiện tại)
python -m izumi serve --port 8700

# Terminal 2 — Hub Rust (cổng shadow)
cargo run -p izumi-cli -- hub up --port 8701

# Terminal 3 — Đối chiếu tự động 8 endpoint chỉ đọc
cargo run -p izumi-cli -- hub shadow --python-url http://127.0.0.1:8700 --rust-url http://127.0.0.1:8701
```

Các endpoint được kiểm tra mặc định (loại bỏ các trường biến thiên như `latency_ms`, `pid`, `version`, `_cache`):
`/api/health`, `/api/registry`, `/api/status`, `/api/commands`, `/api/contracts?scan=0`, `/api/lessons`, `/api/mcp-config`, `/api/repos`.

**Ngưỡng đạt Pha 1:** `izumi hub shadow` trả mã thoát `0` (`drifted = 0`) trên ít nhất **3 lần chạy liên tiếp** (trước, trong và sau khi bật `textts` + `imeji_v2`).

## 3. Pha 2 — Chuyển cổng mặc định `:8700` (Cần thầy duyệt)

> **Cổng duyệt bắt buộc:** Không tự ý đổi cổng mặc định hay tắt Hub Python nếu thầy chưa xác nhận kết quả Pha 1.

1. Dừng Hub Python (`Ctrl+C` ở Terminal 1) và kiểm tra cổng `:8700` đã trống.
2. Khởi động Hub Rust ở cổng chính `:8700`:
   ```powershell
   cargo run -p izumi-cli -- hub up --port 8700
   ```
3. Mở dashboard `http://127.0.0.1:8700/`, kiểm tra nút Start/Stop `textts` và `imeji_v2`, kiểm tra GPU lease (`izumi hub lease --holder test --ttl-sec 60` rồi `izumi hub release --force`), và dựng thử 1 bài hoàn chỉnh.
4. Giữ Hub Rust chạy sản xuất tối thiểu **7 ngày** (hoặc **3 bài thật liên tiếp**) với `0` sự cố kẹt lease / rò tiến trình trước khi đánh dấu Chặng 6 hoàn tất hoàn toàn.

## 4. Pha 3 — Đường lui tức thì (Rollback < 30 giây)

Nếu phát sinh bất kỳ lỗi nào trên Hub Rust ở cổng `:8700`:

1. Dừng tiến trình `izumi` đang giữ cổng `:8700` (`Ctrl+C` hoặc `Stop-Process -Name izumi`).
2. Bật lại Hub Python ngay lập tức (không đụng tới dữ liệu `lessons/`, `state/`, hay `opencut.db`):
   ```powershell
   python -m izumi serve --port 8700
   ```
3. Ghi lại log lỗi tại `state/logs/` và kết quả `izumi hub shadow --json` để xử lý dứt điểm trước khi thử chuyển lại.
