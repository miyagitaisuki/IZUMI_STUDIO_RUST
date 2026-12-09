# Hướng dẫn cho mọi agent (Antigravity, Codex...)

- Repo làm việc là `D:\AI\izumi-studio`. `D:\AI\OPENCUT`, `D:\AI\IMEJI` đã đóng băng: không đọc để lấy quy trình,
  không sửa.
- Đọc `CLAUDE.md` (quy tắc chung của repo).
- **Làm video bài giảng:** chỉ theo `.agent/rules/video-pipeline.md`.
- **Visuals:** `.visuals.json` sinh từ `make_visuals.py` hoặc `visuals.toml` (không cả hai trong một bài). Xem quy tắc 5 trong `CLAUDE.md`.
- **Không tạo pipeline mới khi người dùng chưa cho phép rõ.** Pipeline gồm: quy trình, workflow, skill hay tài liệu các bước thứ hai, script/lệnh dựng video mới, hoặc đường render đi vòng qua `izumi pipeline build`. Thiếu bước thì nêu ra và xin phép; không tự viết đường khác. Quy trình duy nhất: `.agent/rules/video-pipeline.md`.
