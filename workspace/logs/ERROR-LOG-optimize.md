# Error Log — để optimize sau này (thầy dặn 2026-12-11)

File này gom các lỗi đã gặp khi chạy gate, kèm log gốc, để sau này rà lại và tối ưu.
Log gốc: `workspace/logs/gate-audit-20261211-b/` (01-fmt.log → 07-arch.log, summary.tsv, report.md).

## 2026-12-11 — Gate audit `-b` (cây `0fb639e`): 5/7 xanh

### E1 — `subprocess_timeout_triggers_cleanly` FAIL (gate test, exit 101)
- Log: `03-test.log` — `test doctor::tools::tests::subprocess_timeout_triggers_cleanly ... FAILED`
- Panic: `crates/izumi-cli/src/doctor/tools.rs:145:9` — `expected command to time out`
- Nghĩa: test sinh tiến trình con kỳ vọng bị timeout-kill, nhưng nó thoát trước hạn.
- Nghi ngờ: margin timeout quá sát trên máy này, hoặc hành vi timeout Windows/MSYS khác CI.
- Chưa kết luận flaky hay thật. Hướng xử lý sau: chạy lẻ test này 3 lần + rerun `--no-fail-fast` toàn workspace.
- Ghi chú: cargo dừng ở target `izumi-bin` đỏ đầu tiên → các crate sau chưa chạy (chưa có toàn cảnh).

### E2 — Gate `arch` OBSOLETE (exit 2)
- Log: `07-arch.log` — `python tools/test_architecture.py` trỏ file đã bị xóa có chủ đích ở `0f421cf`.
- Không phải regression. Guard thay thế `check_rust_guardrails.ps1` hôm qua PASS.
- Hướng xử lý sau: xin thầy duyệt cập nhật danh sách gate (thay test_architecture.py bằng guardrails), vì đổi gate phải duyệt.

### E3 — Quota Drive `rateLimitExceeded` (lặp lại nhiều lần trong ngày)
- Triệu chứng: `gdrive ... Error 403: Quota exceeded ... defaultPerMinutePerProject`, xen kẽ 404 thoáng qua.
- Cách đã vượt qua: giãn lệnh (sleep 20–60s), retry, mkdir trước khi upload, kiểm tra listing sau mỗi bước.
- Đã ghi vào skill `izumi-lesson-drive-import` (DriveLs retry, DriveMap WARN+rỗng, khoảng giãn).

### E4 — Push treo do credential helper (máy Windows này)
- `git push` treo ở prompt tương tác do `credential.helper=helper-selector`.
- Cách đúng: `git -c credential.helper= GIT_TERMINAL_PROMPT=0` + token trong URL (đã lưu memory).

### E5 — `tsconfig` thiếu paths `custom-kit` → 21 lỗi TS2307 (ngoài batch vidIQ)
- Ghi trong `batch-qc-0d43989.md` lưu ý 1. Commit `f8b2ac5` (15:51) đã sửa tsconfig + ngưỡng nền Drive 30/35.

### E6 — Gate director FAIL: accent mới trong văn bản Drive không có trong lottie (2026-12-11, bài 30-36)
- Lệnh: `./target/debug/izumi.exe gate director apps/opencut/lessons/try-n2-30-36` → FAIL 24 errors `DIR_SB_ACCENT`, exit 1.
- Nguyên nhân: storyboard dùng 3 tên accent theo văn bản Drive mới (`arrow_point`, `underline_key`, `circle_mark`) nhưng `check_accent` (`storyboard.rs`) đòi file lottie tương ứng trong `apps/opencut/apps/intro/public/lottie/` — cả 3 đều không tồn tại. Tên pointer hợp lệ: `arrow_handdrawn[_blue]`, `circle_highlight[_blue]`, `underline_draw[_blue]` (xác minh bằng `ls` đủ 34 file — lần đầu xem bị `head -30` cắt ngọn nên tưởng thiếu).
- Văn bản Drive (prefix + `accent_pos`) và gate trên máy (registry lottie) lệch nhau.
- 2 hướng: (a) đổi 24 accent sang tên lottie có thật (giữ `accent_pos`), cập nhật hash chốt; (b) bổ sung 3 file lottie mới (đổi engine, cần duyệt riêng).
- Trạng thái: thầy chọn (a). Haru sửa 24+12+12 chỗ (storyboard) + 22 chỗ (visuals.toml); Izumi bổ sung registry tên accent hợp lệ vào gate-rules repo + Drive mirror (chốt 2026-12-11) để chặn tái phát. Còn tồn gốc: 3 tên sai nằm trong Google Docs Cloud (SKILL-DIRECTOR/CODER) — cần Nagi Cloud sửa.
