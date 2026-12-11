# Hướng dẫn cho phiên làm việc trong repo này

1. **Đọc [README.md](README.md) trước khi làm bất kỳ việc gì.** Đọc cả mục "Lịch sử thay đổi" để biết trạng thái hiện tại. Sau đó đọc [docs/LO-TRINH-RUST.md](../../docs/LO-TRINH-RUST.md) (lộ trình lịch sử cũ: [docs/archive/OPENCUT-ROADMAP.md](../../docs/archive/OPENCUT-ROADMAP.md)) nếu việc liên quan đến lộ trình.
2. **Sau mỗi thay đổi, ghi vào "Lịch sử thay đổi" trong README.md**: ngày, nội dung, PR hoặc commit.
3. Không commit, push, merge hay publish khi người dùng chưa yêu cầu rõ. Publish YouTube chỉ qua bước duyệt của người.
4. `scripts/`: lõi chạy bằng thư viện chuẩn. **Không import thư viện ngoài ở đầu file**; thư viện nặng (PIL, numpy, librosa, faster_whisper...) import trong hàm và khai báo trong extras của `pyproject.toml`. CI kiểm (`crates/izumi-gate/tests/repo_arch.rs`, xem `docs/ARCHITECTURE.md` ở gốc repo).
5. **Bắt buộc dùng "Nhà kho tổng" `scripts/vislib/` cho mọi video mới:** Mọi file `.visuals.json` / `.short.visuals.json` phải được sinh qua một trong hai đường: `lessons/<ten>/make_visuals.py` (import `from scripts.vislib import *`, tra cứu tại [scripts/vislib/CATALOG.md](scripts/vislib/CATALOG.md)) hoặc `lessons/<ten>/visuals.toml` (viết tay, dữ liệu thuần, dịch bằng `izumi-vislib`, mẫu tại `docs/VISUALS-TOML-MAU.md` ở gốc repo). Bài có cả hai file thì `izumi build` dừng báo lỗi, trừ khi truyền cờ chọn rõ. Không viết `.visuals.json` thủ công hay tự viết lại hàm đã có. Nếu thiếu bảng biểu/hiệu ứng mới, **phải khai báo vào `scripts/vislib/` + cập nhật `CATALOG.md` trước** (hoặc bổ sung bảng dựng sẵn vào `izumi-vislib::boards`), đồng thời nộp `lessons/<ten>/make_visuals.py` hoặc `visuals.toml` dùng component đó.
6. **Nhạc nền (BGM) & Sinh ảnh, SFX local qua IMEJI v2 (`http://127.0.0.1:8002`):** Nhạc nền chính thức dùng các bản **Google Lyria** (`assets/audio/bgm/lyria_*.mp3`, sinh thêm qua `tools/media_gen/gen_bgm.py`). IMEJI v2 (`imeji_sd_generate`, `imeji_audio_generate_sfx`, `imeji_v2_system_status`), client `scripts/imeji_v2.py` và bước `izumi pipeline assets2b lessons/<ten>` (đọc `image_prompt`/`image_prompts`, `sfx_prompts` từ `storyboard.json` → ghi `build/imeji_assets.json`) **chỉ dùng sinh ảnh và sound effect (SFX), không dùng để tạo BGM**.
- **Không tạo pipeline mới khi người dùng chưa cho phép rõ.** Pipeline gồm: quy trình, workflow, skill hay tài liệu các bước thứ hai, script/lệnh dựng video mới, hoặc đường render đi vòng qua `izumi pipeline build`. Thiếu bước thì nêu ra và xin phép; không tự viết đường khác. Quy trình duy nhất: `.agent/rules/video-pipeline.md`.
7. **Quy trình chuẩn cho mọi video bài giảng mới (chốt 2026-11-26): tách vai director / coder** theo skill
   [`soan-bai-video`](.claude/skills/soan-bai-video/SKILL.md) (mục [`tach-vai-video`](.claude/skills/soan-bai-video/references/tach-vai-video.md)), kể cả khi người dùng chỉ nói "tạo/soạn bài giảng".
   - **Cả hai vai đọc toàn bộ [`.agent/rules/video-pipeline.md`](.agent/rules/video-pipeline.md) trước khi bắt đầu**
     (luật 3 cổng; Claude Code không tự nạp file này).
   - **Director:** `python pipeline/status.py lessons/<ten> --init` → đọc `docs/KICH-BAN-Y-TUONG-VIDEO.md` để chọn
     hướng giáo trình/hiệu ứng → điền `lessons/<ten>/y-tuong.md` → **dừng xin người dùng duyệt** → `1_get_brief.py` →
     `storyboard.json` → `2_gate_director.py` (exit 0) → **xin duyệt kịch bản** → gọi subagent `video-coder`. Director không tự viết
     `make_visuals.py`.
   - **Coder (subagent `video-coder`, không dùng fork):** chỉ đọc `storyboard.json`, file kịch bản và
     `build/filtered_api_docs.md`; không đọc `y-tuong.md`, `doi-chieu.md`, `KICH-BAN-Y-TUONG-VIDEO.md`
     (`hook_guard.py` chặn theo `agent_type`); viết `make_visuals.py` và qua `3_gate_coder.py`.
   - Mỗi lúc chỉ một bên giữ vai coder; kịch bản ít nhất 100 dòng nói (mục tiêu > 480 s).
   - **Đường dựng duy nhất:** `izumi pipeline build lessons/<ten>` (đã gồm intro logo và logo góc).
   - Sau khi dựng, director ghi `doi-chieu.md`; mỗi điểm lệch là lỗ hổng kịch bản, vá `storyboard.json`.
   - Không đi đường tắt (viết `make_visuals.py` thẳng từ giáo trình) trừ khi người dùng nói rõ bỏ tách vai cho bài đó.
