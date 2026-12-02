# Director Brief — `try-n2-48-52`

## 1. Cấu hình Dự án (`project.yaml`)
- **Lesson ID:** `try-n2-48-52`
- **Profile:** `grammar` — 
- **JLPT Level:** `N5` (Furigana: `True`, tối đa `25` ký tự/dòng, tốc độ đọc `0.92x`)
- **Aspect mục tiêu:** `16:9` | **Chiến lược Shorts 9:16:** `pinned_top`
- **Component ưu tiên cho profile:** `grammar`, `chalkboard`, `kaiwa`

## 2. Công thức Phong cách (`style_recipes/default.yaml`)
- **Nhịp Hook (0–6s):** `hook_asl_sec = 2.5s` (`hook_energy = medium`)
- **Nhịp Body (>6s):** `body_asl_sec = 4.5s`
- **Mật độ SFX:** `medium` | **Bảng màu:** (mặc định theme)

## 3. Lịch sử Sử dụng Component (Ưu tiên đa dạng hóa)
- **Ít dùng nhất gần đây (nên cân nhắc dùng):** `image_scene` (3), `chart` (4), `title_card` (8), `email` (11), `dialogue` (13)
- **Thống kê tổng:** `compare`:25, `cards`:67, `chalkboard`:38, `kaiwa`:61, `drills`:65, `doc`:22, `email`:11, `grammar`:44, `chart`:4, `practice`:85, `dialogue`:13, `image_scene`:3, `title_card`:8

## 4. Nguồn Thoại / Audio-First Anchors
- **Nguồn:** `(chưa có audio_manifest / script / lesson_ir)` (0 câu)
  - *(Chưa có thoại; hãy chạy `ingest_source.py` hoặc `--stage tts` để tạo `audio_manifest.json`)*

## 5. Danh mục Component rút gọn (KHÔNG cần đọc full `scripts/vislib/`)
- **`title_card`**: Thẻ tiêu đề phân đoạn / mở chương (tiếng Việt: tiêu đề <= 42 ký tự; có badge thì <= 16; subtitle <= 36).
- **`grammar`** ★: Công thức ngữ pháp dạng pill ghép (`parts <= 14` ký tự, `join='+'|'→'`, `result.text <= 11` chữ, `result.label <= 14` ký tự thuần Việt, `note` tiếng Việt).
- **`chalkboard`** ★: Bảng phấn công thức + nghĩa + ghi chú (tự thêm `dust_particles` + `chalk.wav`).
- **`compare`**: So sánh 2 cột (× / ○, trước / sau, tối đa 3 mục/cột; tự Spotlight trên 9:16).
- **`cards`**: Lưới thẻ từ vựng / điểm nhấn (tối đa 6 thẻ; tự thêm `progress_pill` + `pop`).
- **`kaiwa`** ★: Hội thoại ngắn nhiều lượt trên bảng VN (tối đa 8 lượt).
- **`drills`**: Luyện chia thể / trắc nghiệm nhanh (`attach` hoặc `quiz`; tự thêm `pop` + `ting`).
- **`doc`**: Tài liệu / mẫu đơn / đoạn văn có gạch chân & đánh dấu (`marks`, `stamps`).
- **`email`**: Khung email tiếng Nhật thương mại (`to`, `subject`, `body <= 8 dòng`; Focus-Zoom 9:16).
- **`chart`**: Biểu đồ cột/tròn trực quan hóa tần suất/tỷ lệ (`bar` / `donut`, 2–6 mục).
- **`practice`**: Câu hỏi trắc nghiệm JLPT có đếm ngược suy nghĩ & mở đáp án (`ting`).
- **`dialogue`**: Hội thoại toàn màn hình dạng bong bóng hoặc timeline.
- **`image_scene`**: Trình chiếu 1–3 hình minh họa kèm chú thích ngắn.
- **`vn`**: Cảnh nhân vật Izumi thuyết giảng (nền + sprite + hội thoại + danmaku/bubbles/ink).

## 6. Luật Bắt buộc cho `storyboard.json` (Stage 2 — `2_gate_director.py`)
1. Lưu file tại `<lesson_dir>/storyboard.json`, sau đó chạy `python pipeline/2_gate_director.py <lesson_dir>/storyboard.json`.
2. Mỗi cảnh bắt buộc đủ **3 lớp**: `background` + `main_component` + `overlay` (không được để rỗng).
3. **Cấm lặp `main_component` liên tiếp** giữa 2 cảnh kề nhau (`scenes[i].main_component != scenes[i-1].main_component`).
4. **Cấm hardcode giây** (`start_s`, `end_s`, `duration_s`) — dùng `anchor` (ví dụ `u00..u02`) hoặc `cue_start`.
5. Mỗi dòng trong `text_lines` (sau khi bỏ furigana): tiếng Nhật không quá `25` ký tự, tiếng Việt không quá `42`; cấp độ N5/N4 bắt buộc có furigana cho chữ Kanji.
6. Chỉ sau khi `2_gate_director.py` trả về `PASS` (tạo `build/.approved_hash` và `build/filtered_api_docs.md`) mới được viết `make_visuals.py`!
7. **Nhạc nền chính thức dùng Google Lyria** (`assets/audio/bgm/lyria_*.mp3`): không viết `bgm` dạng prompt/dict để AI sinh nhạc; chỉ dùng `sfx_prompts` cho sound effect.
8. **Tiểu phẩm & Hội thoại 3 bước (với bài ngữ pháp `minna-*`):** Mở đầu ưu tiên 3 nhân vật (**いずみ先生・ふみ・はな**); ngay sau phần dạy ngữ pháp phải có đủ **Hội thoại 3 bước** (`Dialogue` nghe -> `Shadowing` lặp -> `Roleplay` vào vai); không viết `四課`/`八課` thiếu `第` (viết `第4課`/`第8課`).

### Ngôn ngữ chữ trên màn hình (bắt buộc; DESIGN.md 2.6). Lời đọc vẫn bằng tiếng Nhật.
- **Tiếng Việt:** tiêu đề cảnh (`text_lines`), giải thích đáp án (`explain`), ghi chú (`note`, `meaning`), nhãn, chú thích văn bản (`marks`), tiêu đề cột so sánh, mục so sánh mang tính giải thích, intro/outro.
- **Giữ tiếng Nhật:** câu ví dụ, mẫu câu/công thức, câu hỏi và lựa chọn quiz, email và văn bản mẫu, hội thoại, từ vựng.
- Thuật ngữ hay mẫu câu Nhật nằm trong chữ tiếng Việt thì đặt trong 「」, ví dụ: `Trước 「ことがあります」 dùng thể 「た」`.
- Trong `notes`, chép đúng chữ sẽ hiện trên bảng (đã là tiếng Việt) để coder không phải tự dịch.

## 7. Chuẩn Sư phạm khi Giải thích Ngữ pháp (vai Giáo viên ngoại ngữ giàu kinh nghiệm)
> Chi tiết xem `.claude/skills/soan-bai-video/SKILL.md` và `references/maguro-framework.md`.
1. Dẫn dắt từ **tình huống giao tiếp thực tế** trước khi nói đến công thức.
2. Luôn giải thích **lý do người học cần** điểm ngữ pháp này.
3. **Không chuyển ý đột ngột**; trước mỗi khái niệm mới phải có **câu cầu nối** với nội dung vừa học.
4. Giải thích theo **chuỗi suy nghĩ tự nhiên của người nói**, ưu tiên **hiểu bản chất trước công thức**.
5. Thường xuyên đặt **câu hỏi tu từ** dẫn dắt (*Tại sao? / Vậy nếu... thì sao? / Điều gì xảy ra khi...*).
6. **So sánh với cấu trúc gần nhất** mà người học đã biết.
7. **Văn phong giống lớp học trực tiếp**, không giống sách giáo khoa; sau mỗi ý đều có **câu tóm tắt chuyển sang ý tiếp theo**.

## 8. Hiệu ứng `overlay` và sticker `accent` (director PHẢI chọn cho từng cảnh)
Không để mặc định: chọn theo **cảm xúc và việc dạy** của cảnh, ưu tiên mục ít dùng.
- Mỗi cảnh ghi: `"overlay": ["<kind>", "sfx:..."]` (tối đa 1 kind), `"accent": "<tên>"` (tối đa 1), `"accent_anchor": "u05"` (câu thoại lúc sticker bật), kèm `"accent_pos"` nếu trỏ bảng (`arrow_*`, `underline_*`, `circle_*`) và optional `"accent_duration"` (s); trong `notes` nói người xem thấy gì, vì sao.
- Mục tiêu: >= 50% cảnh có `accent`, >= 50% cảnh có kind khác `progress_pill`; bài >= 6 cảnh dùng >= 4 accent và >= 3 overlay khác nhau; không lặp một accent ở hai cảnh liền nhau.
- Trần: mỗi cảnh tối đa 1 overlay (không tính `progress_pill`) và 1 sticker (DESIGN.md 3.3).
- Tiết chế: cảnh đọc nhiều chữ (email, doc, compare, quiz) không phủ hạt toàn khung (`dust_particles`, `bokeh_*`, `sparkle_dust`) và không dùng `speedlines` / `impact_flash`; sticker không thay nội dung bảng.
- Hoa anh đào (`bokeh_sakura`) chỉ dùng theo mùa hoặc đúng ngữ cảnh.
- Gate in cảnh báo (không chặn) khi chưa đạt: sửa, hoặc nêu lý do khi xin duyệt kịch bản.

### 8.1 Overlay (20); trong ngoặc là số lần đã dùng trên 664 cảnh cũ
- `dust_particles` (19): bụi sáng nhẹ; giảng bảng phấn, hồi tưởng
- `progress_pill` (80): nhãn tiến độ; danh sách thẻ / bài luyện nhiều mục
- `cinema_letterbox` (0): viền điện ảnh; mở bài bằng tình huống, đoạn kịch tính
- `white_flash` (7): chớp trắng; chuyển chặng, đổi thời điểm
- `god_ray` (3): tia sáng; khoảnh khắc vỡ lẽ, lộ câu đinh
- `luminous_ribbon` (3): dải sáng; tổng kết, chuyển sang phần mới
- `speedlines` (1): vạch tốc độ; hook, bất ngờ, gấp gáp
- `impact_flash` (3): chớp nhấn mạnh; lỗi sai nghiêm trọng, cú chốt
- `camera_viewfinder` (4): khung máy quay; quan sát tình huống thực tế
- `bokeh_warm` (5): đốm sáng ấm; hội thoại thân mật, lời kết
- `bokeh_sakura` (0): video cánh hoa anh đào hồng & bokeh rơi (nền đen screen); chỉ dùng theo mùa xuân hoặc đúng ngữ cảnh
- `bokeh_cool` (1): video bokeh xanh biển/ngọc lấp lánh (nền đen screen); giảng bài, tông thương hiệu IZUMI, ban đêm
- `sunbeam_diagonal` (1): video tia nắng xiên & bụi sáng xoáy (nền đen screen); lớp học, võ đường, mở bài sáng bừng
- `light_leak_warm` (0): video light leak & lens flare vàng cam (nền đen screen); hoàng hôn, chuyển cảnh điện ảnh, lễ hội
- `sparkle_dust` (0): video bụi sáng vàng kim lấp lánh (nền đen screen); thư viện, hồi tưởng, cao trào tổng kết
- `magical_transition` (2): chuyển cảnh phép màu; biến đổi dạng câu, ví dụ tưởng tượng
- `grid_notebook` (6): giấy kẻ ô; ghi chép công thức, luyện viết
- `washi_paper` (6): giấy washi; văn hóa Nhật, thư từ trang trọng
- `next_stop_hud` (2): hộp HUD terminal gõ chữ 'next: ...'; báo hiệu chuyển mục học mới
- `line_badge` (4): huy hiệu tròn nảy spring kèm sóng ping; đánh dấu phân loại mục học (文法, 会話, N5...)

### 8.2 Accent (34)
- `arrow_handdrawn` (0): mũi tên (bản cũ; BẮT BUỘC kèm accent_pos)
- `arrow_handdrawn_blue` (0): chỉ vào phần cần nhìn (BẮT BUỘC kèm accent_pos trúng mục tiêu trên bảng)
- `audio_wave` (3): nghe mẫu phát âm
- `badge_aha` (6): vỡ lẽ
- `badge_angry` (0): nhân vật bực, lỗi thất lễ
- `badge_exclaim` (4): lưu ý bất ngờ
- `badge_heart` (4): lời khen ấm áp
- `badge_question` (5): đặt câu hỏi tu từ
- `badge_shy` (0): ngại ngùng, khó nói
- `badge_sigh` (0): thở dài, thất vọng
- `badge_sparkle` (5): ý hay, mẹo
- `badge_sweat` (5): bối rối, lỡ lời
- `badge_thinking` (1): cho người xem suy nghĩ
- `check` (6): đáp án đúng
- `circle_highlight` (0): khoanh tròn (bản cũ; BẮT BUỘC kèm accent_pos)
- `circle_highlight_blue` (0): khoanh tròn trọng tâm (BẮT BUỘC kèm accent_pos trúng chữ trên bảng)
- `confetti_burst` (3): ăn mừng cuối bài / câu khó đúng
- `countdown_5s` (0): đếm ngược 5-4-3-2-1
- `cross` (1): đáp án sai
- `crown_perfect` (0): làm đúng hết, học xong bài
- `mic_speak` (3): mời người xem đọc theo
- `sparkle_ambient_loop` (0): phủ toàn khung ở tiêu đề / kết
- `speech_typing` (0): đang soạn tin / chờ câu trả lời
- `stamp_ng` (1): đóng dấu câu cấm dùng
- `stamp_ok` (1): đóng dấu câu dùng được
- `star` (41): khen, mốc đạt được
- `subscribe_cta_vi` (0): kêu gọi đăng ký ở cảnh kết
- `swap_arrows` (4): biến đổi câu, so sánh hai chiều
- `swipe_up` (0): Short 9:16: mời vuốt
- `tap_hand` (0): mời chọn đáp án
- `timer_ring` (3): đếm ngược 5 giây không số
- `underline_draw` (0): gạch chân (bản cũ; BẮT BUỘC kèm accent_pos)
- `underline_draw_blue` (0): gạch chân từ khóa (BẮT BUỘC kèm accent_pos trúng chữ trên bảng)
- `water_ripple_loop` (0): nhấn nhẹ thương hiệu Izumi, đoạn lắng

## 9. Asset hình / video / nhạc / 3D (tự quét thư mục)
Đọc `build/assets.md` khi chọn nền, B-roll, pose, nhạc; ghi đúng đường dẫn vào `storyboard.json`. Ưu tiên cân nhắc thứ mới thêm.
- Số lượng: Ảnh nền 67, Ảnh nền anime (SD) 10, B-roll / loop / hook 30, Video intro 4, Video outro 3, Nhân vật Izumi (trang phục/pose) 158, Nhân vật phụ 16, Minh họa khác 45, Nhạc nền 10, Đồ vật 3D 7
- Mới thêm gần đây:
  - Minh họa khác: `character_art/trailer/hana_fullbody.png`
  - Minh họa khác: `character_art/trailer/fumi_fullbody.png`
  - Minh họa khác: `character_art/trailer/izumi_fullbody.png`
  - Minh họa khác: `character_art/trailer/trio_festival.jpg`
  - Minh họa khác: `character_art/trailer/hana_library_nap.jpg`
  - Minh họa khác: `character_art/trailer/hana_sunset_walk.jpg`
  - Minh họa khác: `character_art/trailer/fumi_kendo.jpg`
  - Minh họa khác: `character_art/trailer/izumi_calligraphy.jpg`
  - Minh họa khác: `character_art/trailer/izumi_classroom_board.png`
  - Minh họa khác: `character_art/trailer/trio_library.jpg`
