---
name: soan-bai-video
description: Skill hợp nhất cho xưởng OpenCut IMEJI: (1) Soạn video bài giảng tiếng Nhật (Minna, TRY! N2, ビジネス日本語) theo phong cách Visual Novel, (2) Điều phối tách vai Director / Coder bắt buộc (trước đây là `tach-vai-video`), và (3) Reverse-engineer phong cách dựng video từ link YouTube (trước đây là `1-clone-all`). Trigger: soạn bài video, video bài Minna, kịch bản bài giảng, /soan-bai-video, /tach-vai-video, director, coder, 1-clone-all, phân tích style YouTube.
---

# Soạn video bài giảng (Skill hợp nhất: Nội dung · Tách vai · Clone Style)

> **Quy trình cổng dựng chỉ có một bản gốc:** `.agent/rules/video-pipeline.md`.
> Skill này hợp nhất 3 chế độ dùng chung cho cả Claude Code (`.claude/skills/`) và Antigravity/Izumi (junction `.agents/skills/`):
> - **Soạn nội dung & giao diện bài giảng:** đọc trực tiếp tài liệu này (+ `references/maguro-framework.md`, `references/try-n2.md`, `references/short-vn.md`).
> - **Điều phối tách vai Director / Coder** *(gộp từ `tach-vai-video`)*: đọc [`references/tach-vai-video.md`](references/tach-vai-video.md).
> - **Reverse-engineer style từ link YouTube** *(gộp từ `1-clone-all`)*: đọc [`references/clone-style.md`](references/clone-style.md) (kèm `references/blueprint_schema.json` và `scripts/fetch_and_extract.py`).

Đầu ra trong `lessons/<ten>/` (đã gitignore):
- `<ten>.script.vi.txt`: kịch bản textts, mỗi câu một dòng `[vai] câu tiếng Nhật // bản dịch Việt`.
- `<ten>.intro.json` & `<ten>.outro.json`: scene mở đầu & kết bài dùng `avatar: "izumi-vn"`, giọng `1431611904` (không nhắc `QBank` ở outro).
- `visuals.toml`: **nguồn dựng cảnh duy nhất** (dữ liệu thuần, mẫu ở `docs/VISUALS-TOML-MAU.md`); `izumi pipeline build` sinh `<ten>.visuals.json` từ đây (không viết tay `.visuals.json`).
- `<ten>.visuals.json`: cảnh minh họa sinh từ `visuals.toml`, `cue` = số thứ tự dòng nói (0 = dòng nói đầu tiên; dòng `[pause=...]` và dòng `#` không tính).

## 1. Hỏi nhanh (chỉ hỏi phần chưa rõ)
Hỏi số bài Minna (hoặc chủ đề), cấp độ (mặc định N5 với bài 1–25, N4 với bài 26–50), mục tiêu thời lượng (mặc định **> 8 phút / > 480 s** để mở kiếm tiền YouTube), và có câu hỏi QBank để dùng lại hay không.

## 2. Cấu trúc bài chuẩn (Visual Novel + Khung 9 bước マグロヘッド)
Tham khảo chi tiết khung 9 bước và kỹ thuật lời nói trong `references/maguro-framework.md`. Nếu soạn giáo trình **TRY! N2**, áp dụng thêm quy chuẩn riêng (Kaiwa 5–6 câu / Độc thoại 4–5 câu, 3 tình huống cho mỗi mẫu, thẻ từ vựng Danmaku 3s) trong `references/try-n2.md`. Cấu trúc áp dụng thực tế cho OpenCut IMEJI:

1. **Intro (`<ten>.intro.mp4`) + Mở bài phân vai tình huống (KHÔNG để cô độc thoại suốt bài):** Intro đã nêu câu đinh/hook; Mở bài bắt đầu từ **rắc rối giao tiếp thực tế giữa Hana (`[3]`) và Fumi (`[2]`)** (như kiểu *Tiếng Nhật thương mại*: Hana mắc lỗi hoặc lúng túng → Fumi chặn kịp/nhận ra vấn đề) → cô Izumi (`[1]`) bước vào gỡ rối và chốt mục tiêu bài học. Xuyên suốt phần giảng & luyện tập, Fumi và Hana phải chủ động hỏi ngược chỗ dễ nhầm, nhắc bẫy cho nhau hoặc thử đặt câu cùng cô (tránh biến bài thành độc thoại của cô Izumi).
2. **Từ vựng trọng tâm (8–12 từ):** Cảnh `vn` kèm `bubble` / `cards` / `danmaku` (cách xa cô Izumi bên phải, giữ `bubble` tóm tắt ở câu chốt cuối cảnh).
3. **Ngữ pháp (mỗi mẫu đi theo chu trình phân vai & 4 nhịp — dẫn từ tình huống & bản chất trước công thức):**
   - **Nhịp 1 — Tình huống rắc rối/giao tiếp thực tế, lý do cần dùng & bản chất:** Mở bằng câu hỏi tu từ hoặc thắc mắc thật từ Hana/Fumi (`[3]`/`[2]`) → cô Izumi dẫn theo chuỗi suy nghĩ tự nhiên của người nói, **so sánh với cấu trúc gần nhất đã biết** để học viên hiểu bản chất trước khi nhìn công thức.
   - **Nhịp 2 — Cầu nối sang công thức cốt lõi trên bảng đen:** Dùng câu tóm tắt + câu cầu nối tự nhiên nối từ tình huống sang bảng đen (`chalkboard` / `compare` / `grammar`), chốt công thức, **highlight xanh** ngữ pháp bằng `[[...]]`, giữ văn phong lớp học trực tiếp, rồi chốt 1 câu tóm tắt chuyển sang phần luyện tập.
   - **Nhịp 3 — Khai triển từ động + Bình luận dí dỏm:** `board.drills` (`mode: "attach"`) liệt kê 4 từ/cụm thay thế: cô/Fumi/Hana đọc từ gốc → `[pause=3000]` → đọc câu hoàn chỉnh → `[pause=2000]`; kết bằng 1 câu tương tác hài hước giữa Hana/Fumi/cô Izumi và 1 câu chuyển ý sang nhịp sau.
   - **Nhịp 4 — Luyện đặt câu nhanh (2–4 câu):** `board.drills` (`mode: "quiz"`), đọc từ gợi ý → `[pause=5000]` (đồng hồ đếm ngược 5s) → đáp án (có thể để Fumi/Hana đọc hoặc tranh tài trả lời cùng cô), cuối nhịp có câu tóm tắt chuyển sang phần tiếp theo.
4. **Hội thoại 3 bước (bắt buộc sau khi dạy xong ngữ pháp):**
   - **Bước 1 — Nghe trọn vẹn hội thoại mẫu (6–8 lượt, 2 vai Fumi & Hana):** Cảnh `dialogue` với avatar tròn `fumi.png` và `hana.png` (2 câu/trang, **không hiện cô Izumi đứng bên**).
   - **Bước 2 — Nghe & Nhắc lại từng câu (Shadowing, 4–5 câu đinh):** Từng câu mẫu trong hội thoại phát lại chậm rãi, kèm `[pause=3000]` và sticker `mic_speak` để học viên đọc to bắt chước ngữ điệu.
   - **Bước 3 — Đóng vai tương tác (Roleplay, 3 lượt hỏi–đáp):** Fumi (`[2]`) hỏi câu thật → `[pause=5000]` (hiện gợi ý ngắn trên bảng `drills` cho học viên đóng vai Hana tự trả lời) → Hana (`[3]`) hoặc cô Izumi chốt câu mẫu chuẩn.
5. **Luyện tập trắc nghiệm (3 câu):** Tách lời dẫn ra khỏi `practice`. Mỗi câu đặt `delay` bằng đúng thời gian cô Izumi đọc xong câu hỏi rồi mới bắt đầu đếm ngược `think: 5` s.
6. **Góc văn hóa & Thử thách giao tiếp cuối bài (để vượt > 8 phút):**
   - 1 fact văn hóa Nhật thú vị liên quan trực tiếp đến bài học (kèm lời giải thích dí dỏm).
   - 2 câu hỏi giao tiếp mở cho người học tự trả lời (`[pause=6000]` + gợi ý đáp án hài hước của cô Izumi).
7. **Tổng kết + Outro (`<ten>.outro.mp4`):** Chốt kiến thức, hẹn gặp lại; **không nhắc `QBank`**.

### Nguyên tắc sư phạm khi giải thích ngữ pháp (bắt buộc)

Hãy đóng vai một **giáo viên ngoại ngữ giàu kinh nghiệm**. Khi viết lời giảng ngữ pháp cho cô Izumi (trong `.script.vi.txt` và `storyboard.json`), **bắt buộc** tuân thủ đủ 10 yêu cầu sau:

1. **Dẫn dắt từ tình huống giao tiếp thực tế trước khi nói đến công thức:** Cho người học gặp bối cảnh đời thật (hoặc Kaiwa ngắn) trước rồi mới rút ra mẫu câu.
2. **Luôn giải thích lý do người học cần điểm ngữ pháp này:** Nói rõ nếu không có mẫu này thì người nói sẽ kẹt ở đâu trong giao tiếp, hoặc dùng mẫu này giải quyết được tình huống gì.
3. **Không chuyển ý đột ngột:** Giữa các đoạn giải thích, ví dụ, so sánh và luyện tập phải có mạch nối liền lạc.
4. **Trước mỗi khái niệm mới phải có câu cầu nối với nội dung vừa học:** Nhắc lại ngắn điều vừa nắm ở ý trước để mở ra ý mới một cách tự nhiên.
5. **Giải thích theo chuỗi suy nghĩ tự nhiên của người nói:** Đi từ điều người nói muốn truyền đạt → cách tư duy trong tiếng Nhật → hình thức câu tương ứng (không đọc vẹt định nghĩa ngữ pháp).
6. **Thường xuyên đặt câu hỏi tu từ để dẫn dắt:**
   - *"Tại sao?"*
   - *"Vậy nếu... thì sao?"*
   - *"Điều gì xảy ra khi..."*
7. **So sánh với cấu trúc gần nhất mà người học đã biết:** Đặt cạnh mẫu cũ cùng cấp độ hoặc bài trước đó để chỉ ra điểm giống và khác cốt lõi (ví dụ: dùng `compare` hoặc đối chiếu trực tiếp trong lời giảng).
8. **Ưu tiên hiểu bản chất trước công thức:** Nắm logic, sắc thái và phạm vi dùng của người bản xứ trước khi ghi nhớ khung ghép chữ.
9. **Văn phong giống lớp học trực tiếp, không giống sách giáo khoa:** Gần gũi, trò chuyện tự nhiên như thầy cô đang đứng lớp hỏi – đáp cùng học viên; tránh giọng liệt kê khô cứng hay thuật ngữ hàn lâm.
10. **Sau mỗi ý đều có câu tóm tắt chuyển sang ý tiếp theo:** Chốt gọn 1 câu ý vừa giảng rồi dẫn mượt sang phần kế tiếp.

## 3. Quy tắc giao diện & nội dung đã chốt
- **Ngôn ngữ chữ trên màn hình (chốt 2026-11-27, `DESIGN.md` 2.6). Lời đọc vẫn bằng tiếng Nhật.**
  - **Tiếng Việt:** tiêu đề cảnh, intro/outro, giải thích đáp án (`explain`), ghi chú (`note`, `meaning`), nhãn, chú thích văn bản (`marks`), tiêu đề cột so sánh, mục so sánh mang tính giải thích, nghĩa từ vựng.
  - **Giữ tiếng Nhật:** câu ví dụ, mẫu câu và công thức, câu hỏi và lựa chọn quiz, email và văn bản mẫu, hội thoại, từ vựng.
  - Thuật ngữ Nhật nằm trong chữ tiếng Việt đặt trong 「」 (chữ Hán vẫn kèm furigana).
  - Ví dụ `explain`: viết `Trước 「ことがあります」 dùng thể 「た」: 「登{のぼ}った」.`, không viết `「ことがあります」の前はた形です。`
  - Director chép đúng chữ sẽ hiện trên bảng vào `storyboard.json`, để coder không phải tự dịch.
- **KHÔNG dùng mascot chibi cũ (`--mascot`) và KHÔNG dùng Cubism/Live2D:**
  - **Thống nhất 1 outfit xuyên suốt toàn bộ video** (từ Intro, Thân bài đến Outro), chỉ thay đổi pose và biểu cảm (`O01_happy.png`, `O01_pointing.png`, `O01_thinking.png`, `O01_cheer.png`...) trong cùng một bộ `apps/intro/public/izumi-vn/<bộ_chủ_đề>/` (ví dụ `izumi_casual/`, `izumi_teacher/`, `izumi_school/`).
  - *(Lưu ý: tạm không dùng `izumi-layers:` cho tới khi `services/imeji/assets/characters/izumi/layers/` (repo gộp) chỉnh xong tọa độ `mouth` và khử viền tách nền.)*
- **Shot Blender làm nền cho bảng (chốt 2026-12-11, bài try-n2-22-29 s11):** khi shot Blender đứng sau bảng/bảng so sánh, nhân vật phải đứng nửa phải (`x >= 0.42`, `height <= 1.0`) để chừa nửa trái cho bảng, và camera dùng `dolly_in` — **không dùng `dolly_zoom`** (engine dạt bảng sang trái, zoom làm vỡ bố cục, tốn 2 vòng duyệt + 1 preview ở bài 22-29).
- **Chỉ định nền từng cảnh, giữ tỷ lệ lặp nền thấp (chốt 2026-12-11, chuẩn vidIQ):** `storyboard.json` phải ghi `background` cụ thể cho từng cảnh, mục tiêu lặp nền `<= 30%`. Gate chặn khi tỷ lệ ref nền lặp trong `visuals.toml` vượt `max_image_reuse_ratio = 35%`, chỉ áp với bài `>= 240s` — phát hiện sớm ở bước soạn, khỏi chờ tới lúc chấm điểm.
- **Video nền Intro/Outro & Ảnh tĩnh giới thiệu bài:**
  - `intro.json` / `outro.json` hỗ trợ `"video_bg"`: video, hoặc tranh `.webp` được zoom chậm. Hook intro được dùng video tả thực (`scenes/intro/*.mp4`, `video/hooks/`); outro giữ tranh nền anime mặc định (`DEFAULT_OUTRO_BG`), xem `DESIGN.md` (Junction `apps/intro/public/scenes/` → `services/imeji/assets/scenes/`).
  - Phần **Mở bài / giới thiệu bài** trong `visuals.json` dùng **ảnh nền tĩnh** (`scenes/background/*.webp`), không loop B-roll ngắn nhiều lần gây loãng. Chỉ dùng B-roll `.mp4` (`video/broll/16x9/*.mp4`) khi thật sự phù hợp với nhịp chuyển cảnh ngắn.
- **Phân loại thư mục asset theo chủ đề (cập nhật bằng nút "Cập nhật SKILL.md" trên Dashboard, `POST /assets/sync-docs` hoặc `python scripts/lesson_jobs.py sync-asset-docs`; mở Dashboard không sửa file này):**
<!-- ASSET_THEMES_START -->
  - `apps/intro/public/izumi-vn/`: `izumi_apron`, `izumi_baito`, `izumi_beach`, `izumi_casual`, `izumi_doctor`, `izumi_library`, `izumi_rainy`, `izumi_school`, `izumi_sleepwear`, `izumi_sport`, `izumi_teacher`, `izumi_tradition`, `izumi_travel`, `izumi_winter`. Khi viết `visuals.json` / `intro.json` / `outro.json` ghi đủ đường dẫn con, ví dụ `izumi-vn/izumi_apron/O01_E01_G01.png`.
  - `apps/intro/public/backgrounds/`: `Home`, `Hospital`, `Office`, `Park`, `Public`, `Restaurant`, `School`, `Shop`, `Travel`. Khi gắn `background` ghi đủ đường dẫn con, ví dụ `backgrounds/Home/<tên_ảnh>`.
<!-- ASSET_THEMES_END -->
- **Khung chat VN dưới cùng:** **tiếng Việt to ở trên (`48px`, tự co xuống `43px`/`40px` khi câu dài kèm `textWrap: "balance"` để không rớt 1 chữ lẻ xuống dòng)**, **tiếng Nhật nhỏ hơn ở dưới (`36px`)**, **căn giữa**, bảng tên **いずみ先生** **căn phải** ngay dưới avatar cô.
- **Các khung còn lại (`bubble`, `board`, `Dialogue`, `Practice`, `EmailScene`):** **tiếng Nhật to nổi bật hơn**, căn trái, dùng `FONT` (`Be Vietnam Pro` + `Noto Sans CJK JP`, kể cả trên bảng đen để không lỗi dấu tiếng Việt). Cảnh `dialogue` tự động phân trang **2 câu/trang** (avatar `108px`, chữ `48px` đậm) để khung `Fit` không thu nhỏ chữ. Khi cảnh `vn` có bảng cao (`kaiwa`/`drills`/`email`/`rows`), thẻ từ vựng `danmaku` 3s tự động neo sang góc phải trên (`left: 1130, top: 56`) để không đè lên bảng.
- **Giao diện Email thương mại (`template: "email"` & `board.email`):** Hỗ trợ các trường `windowTitle`, `to`, `cc`, `bcc`, `subject`, `attachment`, `body` (có `tag`, `tone`, `atLine`), `signature`, `focus`, `badges` (`①`–`⑤`) và thẻ đối chiếu `callout` (`bad` vs `good`).
- **Tránh lặp `ですです`:** viết `「名詞が欲しい」という形です` thay vì `「名詞が欲しいです」です`.
- **Furigana cho mọi chữ Hán** theo cú pháp `漢字{かんじ}`, kể cả trong `visuals.json`. Luôn đặt `{...}` ngay sau chữ Hán (ví dụ `お悩{なや}み`, **cấm** viết `お悩み{なや}み` vì sẽ bị sót dấu ngoặc `{なや}` ra màn hình).
- **Không đưa ghi chú hậu trường vào tiêu đề cho khán giả:** Tuyệt đối không viết nhãn nội bộ như `"3 nhân vật"`, `"2 nhân vật"`, `"Scene 1"` lên `title` của cảnh hay bảng `kaiwa`.
- **Giải thích ngữ pháp phải rõ ràng (ít nhất 2 câu):** Khi giới thiệu mỗi mẫu ngữ pháp, cô Izumi phải giải thích tối thiểu 2 câu (ý nghĩa cốt lõi + cách chia/sắc thái/ngữ cảnh sử dụng), không chỉ nói 1 câu cụt lủn.
- **Highlight xanh mẫu ngữ pháp trong hội thoại ví dụ:** Mọi câu trong `kaiwa` và `dialogue` có chứa mẫu ngữ pháp đang dạy **bắt buộc bọc `[[...]]`** để hiển thị ô xanh navy chữ trắng nổi bật (trên bong bóng xanh đậm `<Jp onDark>` đảo thành ô xanh nhạt chữ navy).
- **Hiệu ứng bề mặt (`DESIGN.md` 3.3):** Không dùng hiệu ứng blend video/ảnh ánh sáng (bokeh, light leak, sunbeam, sparkle_dust — đã gỡ khỏi overlay). Ô sọc kẻ vở (`grid_notebook`) **chỉ dùng trong slide giới thiệu ngữ pháp**, không dùng ngẫu nhiên trong các cảnh ví dụ.
- **Vai cố định:** `[1]` **Izumi** (`1431611904`), `[2]` **ふみ** (`606865152`), `[3]` **はな** (`1325133120`).
- **Tốc độ đọc & Âm thanh (i5-11400F + RTX 5060 Ti 16GB):**
  - Tốc độ đọc mặc định của cô Izumi là **`1.0` (tốc độ tự nhiên)** (mặc định của `izumi pipeline build`, chỉ chậm theo `--level` khi cấu hình riêng), kèm khoảng nghỉ giữa các câu `same_speaker_gap_ms: 1300`, đổi vai `turn_gap_ms: 1800`.
  - Giữa các phần / slide chuyển cảnh trong `.script.vi.txt` đặt `[pause=4000]` đến `[pause=5000]` (4–5 giây) để người học kịp nhìn và theo dõi slide.
  - Luôn build `cargo build --release -p opencut-cli`, `lesson.ts` / `render.ts` dùng `concurrency: 4` (hoặc `REMOTION_CONCURRENCY`).
  - `lesson_audio.py mix` dùng `--mood long` với ducking mượt (`music_db=-7.0`, `threshold=0.025`, `ratio=3.5`, `attack=120`, `release=1400`) để nhạc nền êm đều, không bị giật cục khi chuyển giữa lúc nói và lúc nghỉ.
- **Kho BGM chính thức (Google Lyria) & Sinh ảnh/SFX local qua IMEJI v2 (`http://127.0.0.1:8002`):**
  - **Nhạc nền chính thức là Google Lyria (`assets/audio/bgm/lyria_*.mp3`):** `lesson_audio.py mix` tự chọn từ `assets/audio/bgm/lyria_*.mp3` theo `--mood long|shorts|<mood>` (sinh thêm bằng `python tools/media_gen/gen_bgm.py`). Không dùng AI tạo nhạc (IMEJI v2) để tạo BGM.
  - **IMEJI v2 chỉ dùng sinh ảnh & sound effect (SFX) (`0 VNĐ`):** Dùng MCP `imeji_sd_generate` (sinh ảnh), `imeji_audio_generate_sfx` (sinh SFX), hoặc khai báo `image_prompt`/`image_prompts` / `sfx_prompts` trong `storyboard.json` rồi chạy `izumi pipeline assets2b lessons/<ten>`. Kết quả ghi vào `lessons/<ten>/build/imeji_assets.json` và dùng đường dẫn `imeji-images/...`, `imeji-audio/...` trong Remotion.
  - Kho Hook (4s) & B-roll (6s) không tiếng nằm tại `assets/video/{hooks,broll}/{16x9,9x16}/*.mp4` (truy vấn qua `opencut_scenes.py` `list_video_assets` / `pick_video_asset`); sinh thêm bằng `python tools/media_gen/gen_broll.py`.
  - Bối cảnh `apps/intro/public/backgrounds/` trỏ Junction sang `services/imeji/raw/google_flow/background` (`izumi link`; `scan_assets()` tự tìm ở `IMEJI_BG_DIR` hoặc thư mục đó nếu chưa có Junction).

## 4. Dựng, mô tả và thumbnail
Dựng bằng **một lệnh duy nhất** (xem `.agent/rules/video-pipeline.md`):
```bash
izumi pipeline build lessons/<ten> --stage preview   # giọng, cảnh, kiểm DOM, ảnh tĩnh
izumi pipeline build lessons/<ten>                   # render, mix, intro/logo, QC, thumbnail, Short
```
- Giới hạn hộp thoại VN: `vi <= 82` ký tự, `text <= 48` ký tự (để khung chat không che cô Izumi).
- Sau preview kiểm `qc.engine.ok` và `qc.voice`: từ đọc lệch (ví dụ `て形` đọc `てかたち`) thì nạp từ điển đọc vào
  textts rồi chạy lại preview, trước khi render.
   - Soạn kèm `lessons/<ten>/<ten>.description.txt` (không ghi mốc chương thủ công vì `publish_youtube.py --markers` tự ghép từ `<ten>.markers.json`).
   - Thumbnail do `izumi pipeline build` tạo từ `<ten>.visuals.json`; chữ lặp hoặc sai thì sửa `<ten>.thumb.json`.
   - **Loạt 【ビジネス日本語】 (bài `biz-*`) dùng mẫu thumbnail riêng** (duyệt 2026-11-26): nền minh họa theo chương
     `apps/intro/public/thumbnails/biz/ch<N>.webp` (chưa có thì dùng ảnh có sẵn), cột trái tiêu đề tiếng Nhật xếp
     dòng, cột phải tiêu đề tiếng Việt in hoa, chữ trắng viền tím. Soạn chữ trong `lessons/<ten>/thumbnail.json`
     (hoặc khối `"thumbnail"` của `storyboard.json`): `{"jp": ["第4章 ②", "メールの", "文例"], "vi": ["Chương 4 ②:",
     "Mẫu email", "công việc"]}`; mỗi dòng Nhật ≤ 5 ký tự, dòng Việt ≤ 11 ký tự. Bản Short dùng cùng chữ.
   - **Loạt TRY! N2 (bài `try-n2-*`) dùng mẫu thumbnail riêng** (duyệt 2026-11-29, `TryN2Thumbnail.tsx`, tự nhận diện bởi `izumi-pipeline::thumbnail`): nền lễ hội pháo hoa cô Izumi mặc yukata (`apps/intro/public/thumbnails/try-n2/bg.webp`), 4 khối chữ ở 4 góc chừa nhân vật ở giữa: trên trái `TRY! / N2` (vàng + vệt cọ vàng), dưới trái `第N課 / (X〜Y)` (xanh dương), trên phải tiêu đề Nhật 1–2 dòng (đỏ hồng, mỗi dòng ≤ 6 ký tự), dưới phải tiêu đề Việt 1–2 dòng (tím hồng, mỗi dòng ≤ 13 ký tự). Tùy biến chữ qua `lessons/<ten>/thumbnail.json` hoặc `storyboard.json["thumbnail"]` (`{"lesson": ["第5課", "(43〜47)"], "jp": ["就職活動", "(2)"], "vi": ["Hoạt động", "xin việc (2)"]}`).
   - Quy cách **Title YouTube chuẩn vidIQ (chốt 2026-12-11, thay Option A cũ):** `<Lợi ích tiếng Việt> | <Series> Bài X` (ví dụ `Thể て trong 11 phút: 〜てください・〜ています | Minna no Nihongo Bài 14`; giữ tên giáo trình theo thầy chốt). Đặt từ khóa tiếng Việt có lượt tìm trong ~60 ký tự đầu để dễ search; **bỏ đuôi lặp `| Tiếng Nhật cho người Việt`** (đã có ở tên kênh và dòng `Dự án:`).
   - **Template chuẩn bắt buộc** cho `<ten>.description.txt` (video dài — `publish_youtube.py` sẽ chặn upload nếu thiếu `Cách học hiệu quả:`, `Những việc không nên làm` hoặc `Giấy phép và ghi công`):
```text
【Minna no Nihongo】Bài <N> | <Nội dung tiếng Việt> (<mẫu Nhật>)

Xin chào các bạn, mình là cô giáo Izumi.
Trong bài này, chúng ta sẽ học <tóm tắt ngắn các mẫu ngữ pháp>, qua các đoạn hội thoại ngắn và bài luyện tập.

Video được giảng hoàn toàn bằng tiếng Nhật, có phụ đề và lời dịch tiếng Việt, để các bạn vừa nghe vừa hiểu dần cách người Nhật nói.

Cách học hiệu quả:
- Đọc to theo cô sau mỗi câu, đừng chỉ nghe thầm.
- Dừng video khi có phần luyện tập và tự trả lời trước khi xem đáp án.
- <1 gạch đầu dòng mẹo riêng cho bài này>.

Dự án: dạy tiếng Nhật bằng tiếng Nhật cho người Việt (OpenCut IMEJI).
Nếu bạn thấy bài học hữu ích, hãy đăng ký kênh để xem các bài tiếp theo nhé.

――― Những việc không nên làm ―――
- <2 gạch đầu dòng lỗi hay gặp riêng của bài này>.
- Không bỏ qua phần luyện tập và phần đọc theo; đây là phần giúp bạn phản xạ nhanh nhất.
- Không tải lại, cắt ghép, đăng lại hoặc bán lại video dưới bất kỳ hình thức nào khi chưa được phép.
- Không dùng nội dung bài giảng cho mục đích thương mại hoặc đăng lên kênh khác dưới tên của mình.
- Không sao chép hình ảnh, nhân vật cô Izumi hoặc nhạc nền ra khỏi bối cảnh bài học.

――― Giấy phép và ghi công ―――
- Nhạc nền: Track nhạc không lời từ kho BGM chính thức OpenCut IMEJI (Google Lyria).
- Âm thanh hiệu ứng (chuông chương, tiếng chuyển cảnh, SFX): Giấy phép CC0 1.0 (phạm vi công cộng), tạo riêng cho dự án.
- Mã nguồn dự án: Giấy phép MIT (xem file LICENSE trong repo).
- Nhân vật cô Izumi, hình minh họa và sprite: thuộc về tác giả dự án; không sử dụng lại khi chưa được phép.
```
   - Với **Shorts** (`<ten>.short-<k>.description.txt`), bắt buộc có phần giới thiệu mẫu câu + ví dụ, dòng `Dự án: dạy tiếng Nhật bằng tiếng Nhật cho người Việt (OpenCut IMEJI).` và khối `――― Giấy phép và ghi công ―――` (Nhạc nền BGM Google Lyria, Âm thanh hiệu ứng CC0 1.0, Nhân vật cô Izumi). Khi đăng hoặc cập nhật Short truyền thêm `--short`.

## 6. Hook 0–6s, B-roll & Nhịp Dựng Chuyên Nghiệp

- **Hook 0–6s (Curiosity Gap)**: Ưu tiên dùng `video/hooks/16x9/*.mp4` (hoặc `9x16/*.mp4` cho Shorts) trong `<name>.intro.json` (`"video_bg"`) kèm 1 câu hỏi bẻ gãy kỳ vọng ở 6 giây đầu. Nếu `.intro.json` chưa có `video_bg`, pipeline sẽ tự động chọn 1 clip trong `assets/video/hooks/`.
- **Khung 20 giây mở đầu video dài (chốt 2026-12-11, chuẩn vidIQ — 5 video mất người xem ở giây 11–22):** **0–3s:** một câu sai hoặc câu hỏi bất ngờ, chữ to trên màn hình; không logo, không nhạc chờ. **3–10s:** cô Izumi nói hết video người xem làm được gì. **10–20s:** vào ngay mẫu ngữ pháp đầu tiên; từ vựng lồng vào ví dụ hoặc rút còn ~30 giây. Kiểm tra: 14 giây đầu phải đã có lời (bài Minna 12 mất người xem ở giây 11 vì 14s đầu chưa có lời).
- **Nhịp visual 2–3.5s & chống nhồi chữ**: Không để một thẻ đứng yên quá lâu; giữ text trên thẻ/pill ngắn gọn (tránh cảnh báo Content Guardrail trong `validate.ts`: pill ngữ pháp `<= 14` ký tự, item `compare` tiếng Nhật `<= 7` từ (tiếng Việt `<= 48` ký tự), `danmaku.meaning` `<= 6` từ).
- **Khai thác đủ asset đã có**: Mỗi bài dài nên có ít nhất 1–2 đoạn B-roll (`"background": "video/broll/16x9/*.mp4"` hoặc `"broll": "auto"` trên cảnh `vn` để pipeline tự điền) ở phần chuyển ý và 1–2 cảnh `ink` (`line_cut`) nhấn mạnh công thức/Kanji trên bảng đen (`"sound": true` để tự trộn tiếng phấn + SFX `whoosh`/`pop`).
- **Quy tắc tọa độ `ink` (`line_cut`) không tràn bảng đen (`LESSON_BOARD_RECT: left=70, top=56, width=1120, height=680`):**
  - Bảng đen 16:9 kết thúc ở `x ≈ 0.62`. Vì vậy mọi dòng `write` phải đặt `x` trong khoảng `0.09..0.24`, cỡ chữ `size: 0.036..0.046` và câu ngắn gọn (`<= 24` ký tự) để 100% nét phấn nằm gọn trong lòng bảng xanh `#2b3a33`.
  - Font viết tay Yomogi không có glyph cho số khoanh tròn (`①②③`) và Katakana 1 byte (`ｶﾀｶﾅ`), nên trong `ink.text` luôn dùng số thường `1. 2. 3.` hoặc `(1)(2)` và Katakana 2 byte. `mark` dùng `target: { x, y, w, h }` và `color: "#rrggbb"`.

## 7. Chuẩn hình ảnh bắt buộc (chốt 2026-11-24)

Áp dụng **bắt buộc** cho mọi video bài giảng mới theo mô hình **"Nhà kho tổng"** `scripts/vislib/` (xem bảng tra cứu tại `scripts/vislib/CATALOG.md`):
- Mọi bài học mới **bắt buộc** nộp `lessons/<ten>/visuals.toml` (không viết `.visuals.json` thủ công, không tự chế lại `cards`, `doc`, `chalk`, `BG`...), kiểm bằng `izumi gate coder lessons/<ten>` rồi dựng bằng `izumi pipeline build lessons/<ten> --visuals toml`; Content Guardrail chạy trong gate và bước dựng.
- **Khi thiếu bảng biểu hoặc hiệu ứng mới:** phải (1) thêm component vào `visuals.toml` hoặc `custom_scenes/*.tsx`, (2) cập nhật `scripts/vislib/CATALOG.md`, rồi (3) chạy lại `izumi gate coder lessons/<ten>`.

1. **Khung liệt kê = thẻ to** (`board.style: "cards"`): tối đa 6 thẻ/khung (10 mục thì chia 5+5), mỗi thẻ có `icon` emoji theo nhóm và `atLine` để sáng lần lượt theo câu đang đọc. Chữ tự co để nằm 1 dòng (`fitSize`), nhưng vẫn giữ JP ≤ 23 ký tự, VI ≤ 30.
2. **Văn bản mẫu = tờ giấy thật** (`board.document`, `doc()`): dùng cho 稟議書, 報告書, 議事録, thông báo… Có `stamps`/`decision` (ô đóng dấu, ô quyết định), các dòng có `id`; `marks` (target, nhãn ngắn, cue) làm phần đang giảng tô vàng + số ①② + chú thích bên phải. Tờ tự thu nhỏ khi nhiều dòng (~16 dòng tối đa, mỗi dòng ≤ 30 ký tự).
3. **Không để bảng đứng yên lâu:** mỗi bài 1 cảnh phấn `ink` (`chalk()`; font Yomogi không có "→", "①": dùng "：" và "1."), 2–3 thẻ từ vựng `danmaku` (`danmaku={cue: (từ, nghĩa)}`).
4. **Nhân vật:** Fumi = tiền bối nam (giọng `fumifumi`, không dùng 「〜わ」「〜のよ」), Hana = hậu bối; sprite toàn thân `cast/{fumi,hana}/<bộ>/O01_*.png`. **Không tự chèn thêm Fumi/Hana đứng sau khi cô Izumi giảng bài một mình** (hủy bỏ quy tắc luôn phải có 2 người): chỉ hiện thêm người nghe khi cảnh đó thực sự có 2 nhân vật đối thoại hoặc truyền rõ `listenerSprite`; người nói nhún nhẹ khi nói.
5. **Nền đa dạng:** xoay vòng văn phòng, lớp học, sảnh lễ tân, phòng hội thảo, bàn làm việc, phòng họp, lounge (`BG.*`); B-roll (`BG.STATION`, `BG.CAFE`) cho cảnh chuyển ý hợp ngữ cảnh.
6. **So sánh & quiz:** cột so sánh ≤ 3 mục (nhiều hơn thì dùng thẻ); quiz chữ to, đồng hồ đếm lớn, dấu "Đúng!" và tiếng `ting` (tự thêm vào `sfx-events`), thẻ/đánh dấu hiện kèm tiếng `pop`.
7. **Hook mở đầu:** câu intro (`<ten>.intro.json` → `text`) là một lỗi sai thật + câu hỏi (ví dụ 「『営業部長様』。この宛名、どこが間違いでしょう？」).
8. **Kiểm trước khi render:** `bun scripts/lesson.ts check` (báo thẻ quá 6, thẻ dài, bảng tràn, tờ văn bản tràn, so sánh > 3 mục) rồi xem ảnh tĩnh `node scripts/lesson.ts preview … -o …`.
9. **Đi kèm mỗi bài:** `<ten>.thumb.json` (+ `--name <ten>.short --short`), 1 Short dọc từ `<ten>.short.visuals.json` (`short()` trong `_vislib`, render `node scripts/lesson.ts short … --grammar <cue> --badge ビジネス日本語`), mô tả `.description.txt` và `.short.description.txt`.

Chạy trọn một bài: `izumi pipeline build lessons/<ten>`.

## 8. Bản quyền khi soạn từ sách

- Dạy kiến thức của sách bằng lời của mình; **không chép** văn bản mẫu, tình huống, hội thoại luyện tập, tên người, sản phẩm, con số của sách — tự soạn tình huống riêng cho mọi ví dụ (tờ trình, báo cáo, biên bản, thư…).
- Tiêu đề YouTube mở đầu bằng `【Tiếng Nhật thương mại】Chương <N> ① | <Nội dung tiếng Việt> (<mẫu Nhật>)` (tên series, không dùng tên sách; bỏ đuôi lặp `| Tiếng Nhật cho người Việt`); mô tả có một dòng "Tham khảo: …" ghi tác giả, sách, người dịch, NXB và ghi rõ ví dụ do kênh tự soạn. Không đưa ảnh scan trang sách vào video.

## Danh mục lệnh Izumi

<!-- izumi:commands:start -->
<!-- Sinh tự động bởi `izumi commands --write-skill`; đừng sửa tay. -->

Gọi: công cụ MCP `<dịch vụ>__<tên>` của gateway `izumi hub mcp`, hoặc `izumi_client.call("<lệnh>", {...})` trong script Python. Kiểm hợp đồng lệnh: `izumi hub contracts`.

| Lệnh | Việc | Tham số (* = bắt buộc) |
|---|---|---|
| `blender.check` | Kiểm Blender headless: phiên bản, engine render, add-on VRM đã bật chưa, đường dẫn blender.exe đang dùng. |  |
| `blender.shot` | Dựng một shot 2.5D từ spec JSON (ảnh nền + nhân vật trên các lớp độ sâu, máy quay đẩy/lia mượt, xóa phông, ... | `spec`*, `out`*, `still`, `timeout` |
| `imeji.budget_status` | Chi tiêu sinh ảnh tháng này so với trần ngân sách và các hạn mức (miễn phí) | `month` |
| `imeji.collect_batch` | Thu kết quả Gemini Batch job đã gửi, hậu xử lý và đăng ký ảnh đạt vào imeji.db (miễn phí) | `job_id`, `qc_status` |
| `imeji.compose_izumi` | Ghép một ảnh Izumi từ các lớp (body, outfit, mắt, lông mày, miệng) | `body`, `outfit`, `eyes`, `eyebrows`, `mouth`, `format` |
| `imeji.delete_asset` | Xóa một tài sản khỏi imeji.db (tùy chọn xóa cả file) | `asset_id`*, `delete_files` |
| `imeji.enqueue_batch` | Xếp mục vào hàng đợi sinh ảnh theo lô (cần estimate_token, có kiểm ngân sách) | `items`*, `estimate_token`*, `bucket`, `tier`, `request_source`, `dry_run` |
| `imeji.estimate` | Ước tính chi phí sinh ảnh Gemini cho danh sách mục, trả estimate_token dùng khi xếp hàng | `items`*, `tier`, `bucket`, `request_source` |
| `imeji.export_bundle` | Xuất gói tài sản cho một đích (ví dụ opencut) theo tag | `target`*, `tag` |
| `imeji.generate_now` | Sinh ảnh Gemini ngay (chỉ khi gấp, tốn tiền): cần estimate_token, confirm_spend=true và lý do; mặc định dry... | `item`*, `estimate_token`*, `confirm_spend`*, `reason`*, `bucket`, `tier`, `request_source`, `dry_run` |
| `imeji.get_asset_file` | Tải file ảnh của một tài sản (chọn định dạng, tỉ lệ khung) | `asset_id`*, `format`, `ratio` |
| `imeji.import_flow_scene` | Nhập ảnh cảnh/nền từ Google Flow vào kho tài sản | `scan_inbox`, `file_path`, `category`, `concept_id`, `tags`, `qc_status` |
| `imeji.izumi_catalog` | Mọi trang phục, biểu cảm và lớp ghép của Izumi đang có (lọc theo trang phục; miễn phí) | `outfit`, `include_layers` |
| `imeji.izumi_manifest` | Danh mục nhân vật Izumi: trang phục, biểu cảm, các lớp ghép (miễn phí) |  |
| `imeji.list_batch_queue` | Xem hàng đợi sinh ảnh theo lô (lọc theo trạng thái) | `status`, `limit` |
| `imeji.plan_izumi_sheet` | Lập kế hoạch sprite sheet Izumi 1-9 biểu cảm cho một trang phục: ước tính chi phí, tùy chọn xếp hàng lô | `outfit_name`*, `expressions`*, `background`, `submit_to_batch`, `request_source` |
| `imeji.resolve_asset` | Resolve-First: tìm tài sản có sẵn khớp yêu cầu; chỉ khi không có mới đề xuất sinh mới (kèm ước tính chi phí) | `concept_id`*, `prompt_hint`, `style_preset`*, `aspect_ratio`, `variant_key`, `tags`, `semantic_threshold`, `policy`, `bucket`, `allow_smart_crop`, `idempotency_key` |
| `imeji.review_asset` | Duyệt QC một tài sản: đạt / loại kèm ghi chú | `asset_id`*, `action`*, `reason` |
| `imeji.sd_generate` | Sinh ảnh bằng Stable Diffusion local cho một concept (miễn phí, chạy trên GPU máy) | `concept_id`*, `prompt_hint`, `style_preset`, `aspect_ratio`, `variant_key`, `tags`, `auto_start`, `auto_stop`, `hires_scale`, `qc_status`, `seed` |
| `imeji.sd_start` | Bật Stable Diffusion WebUI local (chờ tới khi sẵn sàng) | `timeout_s` |
| `imeji.sd_status` | Trạng thái Stable Diffusion WebUI local |  |
| `imeji.sd_stop` | Tắt Stable Diffusion WebUI local |  |
| `imeji.search_assets` | Tìm tài sản hình ảnh đã có trong imeji.db theo từ khóa, concept, loại, tag, style, trạng thái QC (miễn phí) | `query`, `concept_id`, `asset_type`, `tags`, `style_preset`, `qc_status`, `limit` |
| `imeji.submit_batch` | Gửi các mục đang chờ thành một Gemini Batch job (tốn tiền, có chặn ngân sách) | `bucket`, `limit`, `dry_run`, `request_source` |
| `imeji.sync_batch_job` | Cập nhật trạng thái một Gemini Batch job (tùy chọn chờ đến khi xong) | `job_id`*, `poll` |
| `imeji.system_status` | Tình trạng imeji: số tài sản, embedding, hàng đợi, khóa GEMINI_API_KEY |  |
| `imeji.validate_izumi_layers` | Kiểm bộ 5 lớp ghép Izumi (body, outfit, eyes, eyebrows, mouth) theo slots.json |  |
| `imeji_v2.delete_audio` | Xóa một asset âm thanh khỏi thư viện IMEJI v2 | `asset_id`* |
| `imeji_v2.delete_image` | Xóa một asset ảnh khỏi thư viện IMEJI v2 | `asset_id`* |
| `imeji_v2.generate_image` | Sinh một ảnh local (SD) từ prompt, tùy chọn nền trong suốt; trả job hoặc asset | `prompt`*, `negative_prompt`, `width`, `height`, `asset_kind`, `style_preset`, `provider`, `model`, `loras`, `steps`, `cfg_scale`, `seed`, `transparent_bg`, `bg_mode`, `palette_colors`, `downscale_method`, `format`, `tags`, `use_cache`, `semantic_reuse`, `wait`, `wait_timeout_sec` |
| `imeji_v2.generate_image_batch` | Xếp nhiều ảnh cần sinh thành một lô (chạy nền), trả batch_id | `provider`, `model`, `defaults`, `items`* |
| `imeji_v2.generate_music` | Sinh hoặc lấy lại từ cache một đoạn nhạc nền lặp liền mạch (48 kHz stereo, tới 90 giây) | `prompt`*, `negative_prompt`, `lyrics`, `bpm`, `keyscale`, `timesignature`, `style_preset`, `duration_sec`, `loopable`, `crossfade_ms`, `provider`, `guidance_scale`, `seed`, `normalize_lufs`, `format`, `tags`, `use_cache`, `semantic_reuse`, `wait`, `wait_timeout_sec` |
| `imeji_v2.generate_sfx` | Sinh hoặc lấy lại từ cache một hiệu ứng âm thanh (SFX) từ mô tả; trả asset và đường dẫn file | `prompt`*, `negative_prompt`, `category`, `style_preset`, `duration_sec`, `provider`, `steps`, `guidance_scale`, `seed`, `trim_silence`, `normalize_lufs`, `format`, `tags`, `use_cache`, `semantic_reuse`, `wait`, `wait_timeout_sec` |
| `imeji_v2.get_audio` | Lấy file âm thanh (hoặc metadata, dạng sóng) của một asset | `asset_id`*, `meta`, `waveform` |
| `imeji_v2.get_batch_status` | Trạng thái một lô sinh ảnh | `batch_id`* |
| `imeji_v2.get_image` | Lấy file ảnh (hoặc metadata, ảnh thu nhỏ) của một asset | `asset_id`*, `meta`, `thumb` |
| `imeji_v2.get_job_status` | Trạng thái một job sinh ảnh/âm thanh (queued, running, done, failed) và kết quả | `job_id`* |
| `imeji_v2.list_audio` | Liệt kê thư viện âm thanh IMEJI v2 (SFX, nhạc nền) theo từ khóa, loại, tag, có lặp được | `query`, `kind`, `tag`, `loopable`, `limit`, `offset` |
| `imeji_v2.system_gc` | Dọn file tạm và asset hết hạn của IMEJI v2 | `max_cache_mb`, `delete_orphans`, `dry_run` |
| `imeji_v2.system_health` | Sức khỏe IMEJI v2: GPU đang dùng, hồ sơ phần cứng, độ dài hàng đợi, preset âm thanh |  |
| `imeji_v2.system_unload` | Nhả model khỏi VRAM (giải phóng GPU cho việc khác, ví dụ render) |  |
| `opencut.audio_mix` | Trộn nhạc nền dưới giọng (ducking), chuông chương, tiếng phấn/SFX, chuẩn -16 LUFS -> video final. | `video`*, `out`*, `markers`, `bgm`, `mood`, `music_db`, `ink_events`, `sfx_events` |
| `opencut.check_project` | Check a project.json: its duration, counts, and every problem (missing files, bad times, bad canvas) that w... | `project`* |
| `opencut.extract_frame` | Decode the video frame showing at a time and return it as a PNG image, to see what is on screen there. Opti... | `max_size`, `output_path`, `path`*, `time_seconds`* |
| `opencut.gate_coder` | Bước 3 dây chuyền: kiểm tra AST make_visuals.py (import scripts.vislib, cấm mã màu hex cứng, cấm số giây cứ... | `make_visuals`*, `storyboard`, `no_require_approval`, `hook` |
| `opencut.gate_director` | Bước 2 dây chuyền: kiểm duyệt storyboard.json (3 lớp hình, cấm lặp component liên tiếp, đa dạng >=3, furiga... | `storyboard`*, `hook`, `gen_assets` |
| `opencut.gen_assets` | Sinh ảnh và sound effect (SFX) cho bài theo storyboard.json (image_prompt, sfx_prompts) qua IMEJI v2; ghi b... | `target`*, `dry_run`, `keep_vram` |
| `opencut.generate_thumbnails` | Sample frames spread evenly over a video, to get an overview of its content. Returns them as PNG images, or... | `count`, `max_size`, `output_dir`, `path`* |
| `opencut.get_brief` | Bước 1 dây chuyền: sinh build/brief.md cho bài học (cấu hình project.yaml, style_recipe, lịch sử component,... | `lesson_dir`*, `lessons_root`, `stdout` |
| `opencut.get_job_status` | Status of one lesson job: status (queued, running, quarantine, awaiting_approval, done, failed, cancelled..... | `job_id`* |
| `opencut.import_textts` | Build a lesson project (project.json) from what textts made for a dialogue: its audio, .srt subtitles (spea... | `audio`*, `background`, `fps`, `height`, `intro`, `loudness_lufs`, `outro`, `project`*, `script`, `slides`, `srt`, `timeline`, `title`, `width` |
| `opencut.intro_render` | Render intro/outro (Remotion) từ file props do intro_speak tạo. | `props`*, `out` |
| `opencut.intro_speak` | Lồng tiếng một cảnh intro/outro bằng AivisSpeech và tính khẩu hình; ghi public/voices/<ten>.wav và scenes/<... | `scene`* |
| `opencut.lesson_build_scenes` | Render nền cảnh Visual Novel (Remotion) từ .visuals.json rồi gắn làm hình nền của project. In đường dẫn vid... | `visuals`*, `project`*, `out` |
| `opencut.lesson_check` | Kiểm file cảnh .visuals.json với kịch bản: thẻ, độ dài hộp thoại (vi <= 82, text <= 48 ký tự), ảnh thiếu, i... | `visuals`*, `script`*, `audit`, `short`, `out` |
| `opencut.lesson_ink_events` | Ghi <ten>.ink-events.json (mốc nét phấn) để lesson_audio mix chèn tiếng phấn. | `visuals`*, `project`*, `grammar`, `out` |
| `opencut.lesson_preview` | Xuất ảnh tĩnh từng cảnh (PNG) để kiểm bằng mắt trước khi render: sprite, khung chat, chữ tràn. sample=true:... | `visuals`*, `project`*, `sample`, `at`, `out` |
| `opencut.lesson_prompt` | Lời nhắc (prompt) để mô hình ngôn ngữ viết file cảnh .visuals.json từ kịch bản hoặc project (bước soạn cảnh). | `source`* |
| `opencut.lesson_short` | Render video Short 9:16 (< 60 giây) quanh cảnh ngữ pháp. In đường dẫn video. | `visuals`*, `project`*, `grammar`*, `out` |
| `opencut.lesson_short_preview` | Ảnh tĩnh kiểm bố cục cho bản Short 9:16 quanh cảnh ngữ pháp. | `visuals`*, `project`*, `grammar` |
| `opencut.lesson_status` | Trạng thái bài theo mô hình tách vai: 5 bước (y-tuong, brief, storyboard, make_visuals, doi-chieu), bước hi... | `lesson_dir`*, `init`, `json` |
| `opencut.list_quarantine` | Lesson jobs waiting for a person: status quarantine (the scenes or the engine check still fail after the au... |  |
| `opencut.probe_media` | Read a media file's container, duration, bit rate and streams (video size, frame rate, codecs; audio sample... | `path`* |
| `opencut.qc_engine` | Kiểm cách đọc của AivisSpeech so với furigana trong project; fix=true dạy textts cách đọc đúng. | `project`*, `fix` |
| `opencut.qc_project` | Quality check of a lesson project.json before rendering: the voice against the furigana (AivisSpeech), Whis... | `fix_readings`, `project`*, `stills`, `words` |
| `opencut.qc_report` | Mọi bước QC một lần, trả JSON: phát âm, engine, bố cục (với ảnh preview). out: ghi báo cáo cho cổng duyệt đ... | `project`*, `words`, `stills`, `dom_report`, `fix`, `transcribe`, `out` |
| `opencut.qc_video` | QC video cuối: kích thước, thời lượng, âm lượng, khung đen/đứng hình (Short: 1080x1920, < 60 s). | `file`*, `short` |
| `opencut.render_batch` | Render many lesson projects in one run: a folder of *.project.json or a manifest listing them. Renders one ... | `burn_subtitles`, `codec`, `fail_fast`, `fonts`, `jobs`, `output_dir`, `skip_existing`, `source`* |
| `opencut.render_project` | Render a project.json to a video (MP4 by default); burn_subtitles draws the subtitles with furigana and tra... | `burn_subtitles`, `codec`, `fonts`, `output`, `project`* |
| `opencut.set_mascot` | Put a chibi mascot in a corner of a lesson project, changing pose with each subtitle sentence (poses picked... | `avatar`, `corner`, `height`, `project`*, `remove` |
| `opencut.submit_lesson_job` | Submit a lesson to the lesson job server (scripts/lesson_jobs.py serve): from QBank question ids, a QBank c... | `chapter`, `dry_run`, `level`, `name`, `questions`, `script_path`, `title` |
| `opencut.vislib_check` | Kiểm kịch bản, .visuals.json hoặc cả thư mục bài theo Nhà kho tổng scripts/vislib. | `target`*, `cues`, `short` |
| `textts.add_reading` | Thêm hoặc sửa cách đọc trong từ điển readings.yaml / aivis_dict.yaml | `word`*, `reading`*, `accent` |
| `textts.assemble` | Ghép nhiều đoạn (lời đọc, file có sẵn, khoảng lặng) thành một file, ví dụ đề nghe | `filename`, `engine`, `voice`, `segments`*, `format`, `lufs`, `level` |
| `textts.characters` | Nhân vật cố định của giáo trình (giọng + tính cách) để dùng lại giữa các bài | `engine` |
| `textts.check_audio` | Tự kiểm tra phát âm: nghe lại từng câu và so với kịch bản | `script`*, `engine`, `roles`, `threshold` |
| `textts.create_exam` | Tạo đề thi nghe JLPT hoàn chỉnh (Mondai, câu hỏi, tiếng chuông, khoảng lặng, phiếu đáp án) | `title`, `filename`, `engine`, `level`, `format`, `lufs`, `bell`, `roles`, `mondai`*, `auto_qc`, `qc_threshold` |
| `textts.delete_output` | Xóa thư mục bài nghe đã tạo | `name`* |
| `textts.generate_dialogue` | Sinh âm thanh hội thoại trọn gói cho bài học | `title`, `filename`, `script`*, `engine`, `roles`, `options`, `timing` |
| `textts.generate_lesson` | Gói bài học trọn bộ: bài nghe, bản chậm, shadowing, đóng vai, từ vựng, câu hỏi, phiếu | `title`, `filename`, `script`*, `engine`, `roles`, `options`, `timing`, `vocab`, `questions`, `roleplay`, `shadowing` |
| `textts.get_output` | Xem chi tiết một bài nghe đã tạo | `name`* |
| `textts.get_readings` | Xem từ điển cách đọc chữ Hán (readings.yaml & aivis_dict.yaml) |  |
| `textts.get_speakers` | Liệt kê danh sách giọng và phong cách nhân vật (AivisSpeech) | `engine` |
| `textts.levels` | Gợi ý soạn kịch bản và nhịp đọc theo trình độ JLPT |  |
| `textts.list_outputs` | Liệt kê các bài nghe/đề thi đã tạo trong thư mục xuất | `q` |
| `textts.preview_script` | Phân tích kịch bản và gợi ý Furigana cho chữ Hán | `script`*, `level` |
| `textts.remove_character` | Xóa nhân vật cố định theo tên | `name`* |
| `textts.rename_output` | Đổi tên thư mục bài nghe đã tạo | `name`*, `new_name`* |
| `textts.sounds` | Mục lục âm thanh: nhạc/âm nền (bgm) và hiệu ứng (sfx), tìm theo nghĩa | `kind`, `q` |
| `textts.sounds_catalog` | Mục lục thư viện âm thanh dạng Markdown (cho AI đọc) |  |
| `textts.update_voice_bank` | Thêm hoặc cập nhật ghi chú giọng trong Ngân hàng giọng | `voice`*, `engine`, `label`, `nickname`, `gender`, `age`, `styles`, `personality`, `description`, `favorite`, `hidden` |
| `textts.upsert_character` | Tạo hoặc cập nhật nhân vật cố định của giáo trình | `name`*, `voice`*, `engine`, `emotion`, `speed`, `pitch`, `description` |
| `textts.voice_bank` | Ngân hàng giọng: ghi chú của giáo viên (biệt danh, giới tính, tuổi, chất giọng) | `engine`, `q` |
<!-- izumi:commands:end -->
