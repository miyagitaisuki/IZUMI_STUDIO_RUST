# Checklist Tự Kiểm Tier-1 & Chuẩn Hậu Kỳ (`director`)

Rà soát toàn bộ mục dưới đây **trước khi** chạy `izumi gate director` và `izumi pipeline assets2b --dry-run` trên `apps/opencut/lessons/<ten>/` (ghi file thẳng vào đó, không tải lên Drive):

## 1. Luật Gate Tĩnh (`izumi gate director`)
- **Neo thời gian:** Cấm giây cứng (`start_s`, `end_s`, `duration_s`). Mọi cảnh bắt buộc neo bằng `anchor` (`u00..u02`) hoặc `cue_start`.
- **Chống thiếu dẫn nhập Quiz (`DIR_QUIZ_MISSING_INTRO` — Phase 3.1):** Mọi cảnh luyện tập/quiz (`practice`) phải có câu dẫn/ngữ cảnh mở trước khi hiện câu hỏi, không nhảy thẳng vào đề trắc nghiệm khô khan.
- **Chống thời tiết ngoài trời trong nhà (`DIR_INDOOR_WEATHER_PARTICLES` — Phase 3.1):** Không gắn hiệu ứng/hạt thời tiết ngoài trời (mưa, tuyết, cánh hoa rơi dày) cho bối cảnh trong nhà (`CLASS`, `OFFICE`, phòng họp).
- **Pointer accent:** Mọi `accent` bắt đầu bằng `arrow_`, `underline_`, `circle_` **BẮT BUỘC phải có `accent_pos` khác rỗng**. Nếu không cần trỏ tọa độ, đổi sang `badge_*`, `stamp_*`, `swap_arrows`, `confetti_burst`.
- **Registry tên accent hợp lệ (đối chiếu `apps/opencut/apps/intro/public/lottie/`, chốt 2026-12-11):** pointer trỏ tọa độ dùng `arrow_handdrawn[_blue]`, `circle_highlight[_blue]`, `underline_draw[_blue]`; badge: `badge_aha/angry/exclaim/heart/question/shy/sigh/sparkle/sweat/thinking`; stamp: `stamp_ng`, `stamp_ok`; khác: `swap_arrows`, `star`, `confetti_burst`. Ba tên `arrow_point`/`circle_mark`/`underline_key` là sai (không tồn tại). Gate `DIR_SB_ACCENT` chặn mọi tên ngoài registry.
- **Đồng bộ `custom_scene` (~50/50):** Khai báo thẳng `"main_component": "custom_scene"` trong `storyboard.json` cho ~50% số cảnh tùy biến để khớp `storyboard coverage`.
- **Cảnh luyện đọc / shadowing (`> 8s`):** Ghi chú rõ trong cảnh để Coder gắn `allow_static = true` trong `visuals.toml`.
- **3 lớp cảnh & không lặp liên tiếp:** Mỗi cảnh đủ `background`, `main_component`, `overlay` (nếu dùng phải thuộc 16 tên hợp lệ); không lặp cùng một `main_component` ở 2 cảnh liền kề.
- **Khối `creative_direction` & `asset_contract` (`AssetContract`):** Có đủ `mood`, `visual_metaphor`, `palette_bias`, `pacing_notes` và khóa JSON `asset_contract` cam kết các lớp tài sản theo ngưỡng `quality_profile` (`blender_shots`, `ai_images`, `illustrations`, `sfx_cues` — bảng kiểm đếm ID/tên tài sản).
- **Bắt buộc đặt prompt sinh tài sản ngay trong `scenes[]` (cho `izumi pipeline assets2b`):** Mọi ảnh AI trong `asset_contract.ai_images` phải có `image_prompt` (hoặc `image_prompts`) ở đúng cảnh tương ứng trong `scenes[]` (kèm `scene_id`), và mọi SFX trong `asset_contract.sfx_cues` phải có `sfx_prompts` ở đúng cảnh tương ứng trong `scenes[]`. **CẤM chỉ để prompt trong `asset_contract`** (sẽ khiến `assets2b --dry-run` báo `has_requests=false`, `imeji_assets.json` rỗng).
- **Đồng bộ bàn giao sang Coder (`<ten>` & `<shot>`):** Quy ước `<ten>` = giá trị trường `lesson` trong `project.yaml`. Nếu bài có shot Blender, mỗi mục trong `blender_shots` của `storyboard.json` **bắt buộc ghi tường minh tên `<shot>` khớp 1-1** với file `blender_shots/<shot>.json` để Coder trỏ đúng đường dẫn dù không nhận file `.json` shot.

## 2. Chuẩn Hậu Kỳ YouTube / Short (`<ten>.description.txt`)
- **Định dạng tiêu đề YouTube chuẩn vidIQ (chốt 2026-12-11, thay Option A cũ):**
  `<Lợi ích tiếng Việt> | <Series> Bài X` (ví dụ `Thể て trong 11 phút: 〜てください・〜ています | Minna no Nihongo Bài 14`)
  - Series chuẩn: `【Minna no Nihongo】`, `【TRY! N2】`, `【Tiếng Nhật thương mại】` — giữ tên giáo trình (thầy chốt).
  - Đặt từ khóa tiếng Việt quan trọng (ưu tiên từ khóa có lượt tìm: `Minna no Nihongo`, `học tiếng Nhật`, `JLPT N2`) trong ~60 ký tự đầu; cắt 100 ký tự.
  - **KHÔNG** gắn đuôi lặp `| Tiếng Nhật cho người Việt`.
- **Nội dung đi kèm:** Mô tả ngắn gọn, mốc chia chương YouTube/Facebook, kịch bản/hook Short (nếu có).
