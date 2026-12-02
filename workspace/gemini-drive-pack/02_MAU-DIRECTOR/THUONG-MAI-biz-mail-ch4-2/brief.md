# Director Brief — `biz-mail-ch4-2`

## 1. Cấu hình Dự án (`project.yaml`)
- **Lesson ID:** `biz-mail-ch4-2`
- **Profile:** `business_email` — 
- **JLPT Level:** `N2` (Furigana: `rare_kanji_only`, tối đa `36` ký tự/dòng, tốc độ đọc `1.02x`)
- **Aspect mục tiêu:** `16:9` | **Chiến lược Shorts 9:16:** `focus_zoom`
- **Component ưu tiên cho profile:** `email`, `compare`, `chalk`, `cards`

## 2. Công thức Phong cách (`style_recipes/default.yaml`)
- **Nhịp Hook (0–6s):** `hook_asl_sec = 2.5s` (`hook_energy = medium`)
- **Nhịp Body (>6s):** `body_asl_sec = 4.5s`
- **Mật độ SFX:** `medium` | **Bảng màu:** (mặc định theme)

## 3. Lịch sử Sử dụng Component (Ưu tiên đa dạng hóa)
- **Ít dùng nhất gần đây (nên cân nhắc dùng):** `image_scene` (0), `chart` (1), `title_card` (1), `email` (6), `dialogue` (10)
- **Thống kê tổng:** `compare`:16, `cards`:58, `chalkboard`:34, `kaiwa`:58, `drills`:51, `doc`:22, `email`:6, `grammar`:35, `chart`:1, `practice`:75, `dialogue`:10, `image_scene`:0, `title_card`:1

## 4. Nguồn Thoại / Audio-First Anchors
- **Nguồn:** `biz-mail-ch4-2.script.vi.txt` (53 câu)
  - cue 0 [3]: 先輩{せんぱい}、会議{かいぎ}の日程{にってい}をメールで聞{き}いたのに、返事{
  - cue 1 [2]: どれどれ。「来週{らいしゅう}会議{かいぎ}をします。都合{つごう}を教{おし}えて
  - cue 2 [2]: 何時{なんじ}から何時{なんじ}までか、いつまでに返事{へんじ}すればいいか、書{か
  - cue 3 [1]: 今日{きょう}は第{だい}四章{よんしょう}の二{に}、ビジネスメールの文例{ぶんれ
  - cue 4 [1]: 連絡{れんらく}、お礼{れい}、お知{し}らせ。三{みっ}つのメールを、自分{じぶん
  - cue 5 [1]: まず、三{みっ}つのメールに共通{きょうつう}するルールです。
  - cue 6 [1]: 件名{けんめい}を見{み}ただけで、何{なん}のメールか分{わ}かるようにします。
  - cue 7 [1]: 本文{ほんぶん}は短{みじか}く、日時{にちじ}や数字{すうじ}ははっきり書{か}き

## 5. Danh mục Component rút gọn (KHÔNG cần đọc full `scripts/vislib/`)
- **`title_card`**: Thẻ tiêu đề phân đoạn / mở chương (<= 24 ký tự).
- **`grammar`**: Công thức ngữ pháp dạng pill ghép (`parts`, `join='+'|'→'`, `result`, `note`).
- **`chalkboard`**: Bảng phấn công thức + nghĩa + ghi chú (tự thêm `dust_particles` + `chalk.wav`).
- **`compare`** ★: So sánh 2 cột (× / ○, trước / sau, tối đa 3 mục/cột; tự Spotlight trên 9:16).
- **`cards`** ★: Lưới thẻ từ vựng / điểm nhấn (tối đa 6 thẻ; tự thêm `progress_pill` + `pop`).
- **`kaiwa`**: Hội thoại ngắn nhiều lượt trên bảng VN (tối đa 8 lượt).
- **`drills`**: Luyện chia thể / trắc nghiệm nhanh (`attach` hoặc `quiz`; tự thêm `pop` + `ting`).
- **`doc`**: Tài liệu / mẫu đơn / đoạn văn có gạch chân & đánh dấu (`marks`, `stamps`).
- **`email`** ★: Khung email tiếng Nhật thương mại (`to`, `subject`, `body <= 8 dòng`; Focus-Zoom 9:16).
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
5. Mỗi dòng trong `text_lines` (sau khi bỏ furigana) không vượt quá `36` ký tự; cấp độ N5/N4 bắt buộc có furigana cho chữ Kanji.
6. Chỉ sau khi `2_gate_director.py` trả về `PASS` (tạo `build/.approved_hash` và `build/filtered_api_docs.md`) mới được viết `make_visuals.py`!
