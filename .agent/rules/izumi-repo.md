---
trigger: always_on
description: Quy tắc chung của repo IZUMI_STUDIO_RUST cho mọi agent (Antigravity, Codex...). Luôn áp dụng.
---

Trước khi làm bất cứ việc gì trong repo này:

1. Đọc `AGENTS.md` ở gốc repo (bộ luật đầy đủ, dùng chung với Claude) và `README.md` (mục "Lịch sử thay đổi",
   "Việc tiếp theo"). File này chỉ là lối tắt cho Antigravity, không có luật riêng.
2. **Không commit, push, merge hay publish khi người dùng chưa yêu cầu rõ.**
3. **Không tạo pipeline mới khi người dùng chưa cho phép.** Video bài giảng chỉ theo
   `apps/opencut/.agent/rules/video-pipeline.md`.
4. Mã Rust theo quy tắc R1–R13 trong `AGENTS.md`; sửa xong chạy fmt, clippy `-D warnings`, test và báo trung thực kết quả.
5. Không nới test cho khớp code; đổi kỳ vọng phải đối chiếu nguồn và ghi lý do.
