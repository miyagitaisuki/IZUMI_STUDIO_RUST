# Ý tưởng Kịch bản, Góc quay & Hiệu ứng Video theo Giáo trình

> Tài liệu trung tâm để lên ý tưởng kịch bản, bố cục, góc quay và hiệu ứng cho các dự án video bài giảng của `izumi-studio` qua nhiều giáo trình khác nhau (**Minna no Nihongo**, **TRY! N2**, **Tiếng Nhật thương mại**).
>
> Các quy chuẩn kỹ thuật chi tiết khi chạy pipeline nằm tại:
> - Quy trình 3 cổng: [`apps/opencut/.agent/rules/video-pipeline.md`](../apps/opencut/.agent/rules/video-pipeline.md)
> - Skill soạn bài: [`apps/opencut/.claude/skills/soan-bai-video/SKILL.md`](../apps/opencut/.claude/skills/soan-bai-video/SKILL.md)
> - Chuẩn TRY! N2: [`apps/opencut/.claude/skills/soan-bai-video/references/try-n2.md`](../apps/opencut/.claude/skills/soan-bai-video/references/try-n2.md)
> - Đề xuất visual & nghiệm thu: [`DE-XUAT-VISUAL-2026-11-26.md`](DE-XUAT-VISUAL-2026-11-26.md)
> - Mở rộng 2.5D/3D Blender: [`BLENDER-MO-RONG.md`](BLENDER-MO-RONG.md)

---

## 1. Bảng tổng hợp định hướng theo Giáo trình

| Giáo trình | Thời lượng & Nhịp | Cấu trúc kịch bản đặc thù | Góc quay / Bố cục (Visual & Camera) | Hiệu ứng & Âm thanh nổi bật |
| :--- | :--- | :--- | :--- | :--- |
| **Minna no Nihongo (N5/N4)** | 8–12 phút (> 480s) | Intro (Hook) $\rightarrow$ **Mở bài rắc rối thực tế (Hana/Fumi gặp sự cố $\rightarrow$ Cô Izumi vào gỡ rối)** $\rightarrow$ 8–12 từ vựng $\rightarrow$ Ngữ pháp phân vai 3 người & 4 nhịp *(Tình huống/thắc mắc của Hana-Fumi & bản chất $\rightarrow$ Chốt công thức $\rightarrow$ Khai triển `attach` $\rightarrow$ Đặt câu `quiz`)* $\rightarrow$ **Hội thoại 3 bước** *(1. Nghe trọn vẹn `dialogue` $\rightarrow$ 2. Nghe & nhắc lại `Shadowing` $\rightarrow$ 3. Đóng vai `Roleplay`)* $\rightarrow$ Trắc nghiệm 3 câu $\rightarrow$ Văn hóa & Thử thách $\rightarrow$ Outro | • Cảnh `vn` (nền lớp học/bảng đen, Izumi bên phải khi giảng một mình; hiện đúng 2 người khi đối thoại; giữ `bubble` cả ở câu chốt cuối cảnh).<br>• Bảng đen `chalkboard` highlight đỏ `[[...]]`.<br>• Cảnh `dialogue` 2 câu/trang (Fumi & Hana avatar tròn, không gắn Izumi đứng bên phải khi chỉ có cast đối thoại).<br>• Cảnh bảng `L.conv` (`title_card`, `grammar`, `compare`, `chart`, `image_scene`) tự động đổi sprite theo người nói (`lineSprites`) khi có lượt thoại của Fumi/Hana.<br>• Chống rớt 1 chữ lẻ: `title_card` `<= 10` chữ nếu có badge (`subtitle <= 20` chữ); cột `compare` và ô `result` của `grammar` `<= 11` chữ (`result.label <= 14` chữ thuần Việt, không nhồi thêm ví dụ `❌ ...`). | • `ink` (`line_cut`) vẽ công thức/Kanji + `chalk.wav`.<br>• Lottie `accent` tự ẩn sau khi chạy xong & neo đúng vai trò (`badge_*` cạnh đầu cô, `mic_speak`/`timer_ring` khi luyện nói/đếm giờ; `arrow_*`/`underline_*`/`circle_*` chỉ dùng khi có `accent_pos` trúng mục tiêu bảng).<br>• Giảng ngữ pháp theo vai **giáo viên ngoại ngữ giàu kinh nghiệm** + phân vai kiểu *Tiếng Nhật thương mại* (không để cô độc thoại suốt bài). |
| **TRY! N2** | 15–20 phút | Không tách 12 từ vựng đầu bài. Đi thẳng vào ngữ cảnh $\rightarrow$ Mỗi mẫu gồm **3 tình huống** *(Kaiwa 5–6 câu hoặc Độc thoại 4–5 câu + giải thích sắc thái)* $\rightarrow$ Hội thoại tổng hợp $\rightarrow$ Trắc nghiệm chuẩn JLPT N2 (3–4 câu) $\rightarrow$ Văn phong & Giao tiếp | • Nền thay đổi theo 3 tình huống (công sở, quán ăn, nhà ga...).<br>• Sticker Chibi Fumi (`+6deg`) & Hana (`-6deg`) trong `board.kaiwa`.<br>• Thẻ `danmaku` 3s cố định nền trắng bên dưới `board` (hoặc góc phải trên khi bảng cao). | • `danmaku` pop nhẹ giữ rõ 3s không trôi.<br>• `compare` phân biệt 2 mẫu dễ nhầm ở N2.<br>• Tốc độ đọc giữ nguyên `1.0` tự nhiên. |
| **Tiếng Nhật thương mại** (`ビジネス日本語`) | 10–12 phút (> 510s) | **Drama công sở** (Kōhai Hana mắc lỗi $\rightarrow$ Senpai Fumi chặn kịp $\rightarrow$ Cô Izumi chốt quy tắc) $\rightarrow$ Từ vựng cốt lõi $\rightarrow$ Bóc tách từng mục tài liệu/email $\rightarrow$ Hội thoại duyệt bài $\rightarrow$ Trắc nghiệm tình huống $\rightarrow$ Văn hóa doanh nghiệp | • `BoardStage` nền văn phòng + nhân vật đứng bên phải bảng (chỉ hiện thêm người nghe khi cảnh có 2 nhân vật đối thoại; cô giảng một mình thì không chèn Fumi/Hana đứng sau).<br>• `EmailWindow` (`template: "email"`) zoom/glow vào vùng `focus` (`cc`, `subject`, `attachment`, `body`, `signature`).<br>• Email dài tách 2 cảnh. | • `callout` đối chiếu `❌ NG` vs `⭕ OK!`.<br>• Badge số `①–⑤` & tag `A–E`.<br>• `ink` (`line_cut`) cảnh báo lỗi `文字化け` / quy tắc 20 chữ.<br>• Đủ `title_card` + mốc `## Chặng` cho YouTube chapters. |

> **Gợi ý hướng mở rộng góc quay (Blender `izumi_blender`):** Với các cảnh mở đầu tình huống hoặc chuyển cảnh drama, có thể kết hợp shot 2.5D (tách lớp tiền cảnh/trung cảnh/hậu cảnh + máy quay Bezier + xóa phông + nhân vật *on twos*) từ `packages/izumi_blender` bằng 6 preset góc quay (`dolly_in`, `low_angle`, `top_down`, `dutch_tilt`, `whip_pan`, `dolly_zoom`) kèm `motion_blur` (`examples/hook_drama.json`).

---

## 2. Nghiên cứu tham khảo: Cấu trúc kịch bản NHK WORLD-JAPAN ("Cùng nhau học tiếng Nhật")

Nguồn tham khảo: [Bài 18: Rất vui ạ. | Cùng nhau học tiếng Nhật | NHK WORLD-JAPAN](https://www3.nhk.or.jp/nhkworld/lesson/vi/lessons/18.html)

### 2.1. Luồng 10 khối của NHK (Can-do trước, Ngữ pháp sau)

1. **`#lesson` — Mục tiêu & Bối cảnh:** Số bài (`#18`), mục tiêu giao tiếp **Can-do** (*Diễn tả cảm tưởng về việc đã trải qua*), 1 câu chủ đề (*すごく楽しかったです*), tóm tắt bối cảnh 1 câu, video 3 chế độ phụ đề (Việt / Nhật / Tắt).
2. **`#skit` — Hội thoại mẫu:** Rất ngắn (~9 lượt thoại, 3 nhân vật: Haru, Mi Ya, Tâm). Hiển thị 3 tầng: **Chữ Nhật $\rightarrow$ Romaji $\rightarrow$ Tiếng Việt**.
3. **`#vocabulary` — Từ vựng theo bài:** Chỉ liệt kê đúng các từ xuất hiện trong Skit (~10–15 từ), không nhồi từ vựng ngoài ngữ cảnh.
4. **`#key` — Mẫu câu cơ bản:** Rút **1 câu đinh** từ Skit. Giải thích quy tắc biến đổi ngắn gọn + bảng đối chiếu trực quan (**Không quá khứ $\leftrightarrow$ Quá khứ** cho A-i, A-na, N) + 1 lưu ý ngoại lệ (`いい` $\rightarrow$ `よかった`).
5. **`#useit` — Luyện tập nghe/nhại:** Chỉ **1 cặp hỏi–đáp** biến thể nhẹ từ Skit (hỏi về Osaka thay vì Nagano) để học viên bắt chước ngữ điệu.
6. **`#tryit` — Thực hành tăng tiến (3 bước):**
   - Câu 1: Trắc nghiệm 3 lựa chọn (nhận diện quy tắc đúng).
   - Câu 2–3: Thay thế từ vựng vào khung mẫu có sẵn để tự nói.
7. **`#bonus` — Mở rộng giao tiếp:** Lấy 1 câu chào/cửa miệng trong Skit (`おかえりなさい`), giải thích sắc thái (thân mật `おかえり` vs trang trọng) + audio nhiều người bản xứ đọc.
8. **`#kanji` — Chữ Hán:** Chỉ dạy **1 chữ Hán** gắn trực tiếp với bối cảnh bài (Bài 18: `山`).
9. **`#culture` — Văn hóa:** Bài đọc ngắn có ảnh minh họa gắn với chi tiết trong Skit (đi Nagano $\rightarrow$ giới thiệu tàu cao tốc Shinkansen).
10. **`#download` — Tài nguyên:** Audio MP3 tổng hợp (~10 phút) + PDF kịch bản.

### 2.2. Ánh xạ cấu trúc NHK vào bài giảng *Minna no Nihongo*

Vì mỗi bài *Minna no Nihongo* có **3–5 mẫu câu (Bunkei)** chứ không chỉ 1 Can-do như NHK, khi áp dụng cần tinh chỉnh như sau:

| Giai đoạn bài giảng Minna | Ánh xạ từ NHK | Cách điều chỉnh cho khớp *Minna no Nihongo* |
| :--- | :--- | :--- |
| **1. Mở đầu & Hook** | `#lesson` | Thay vì liệt kê tên ngữ pháp khô khan, mở bằng **1 mục tiêu giao tiếp (Can-do)** + **1 câu thoại đinh** của bài. |
| **2. Từ vựng dẫn nhập** | `#vocabulary` | Tách từ vựng thành **nhóm cốt lõi** (dùng ngay cho Kaiwa/Bunkei) thay vì đọc hết 40–50 từ một lúc. |
| **3. Hội thoại bối cảnh (Skit)** | `#skit` | Đưa **Kaiwa** lên **trước** phần giải thích ngữ pháp (hoặc dựng tiểu phẩm 6–8 câu lồng ghép 2–3 mẫu Bunkei chính) để người học đoán nghĩa theo ngữ cảnh. |
| **4. Giảng ngữ pháp (Chunking)** | `#key` + `#useit` | Chia nhỏ từng Bunkei theo 3 nhịp: *(1) Rút câu mẫu từ Kaiwa $\rightarrow$ (2) Bảng đối chiếu chia thể ngắn gọn (`compare`) $\rightarrow$ (3) 1 cặp hỏi–đáp mẫu (`board.kaiwa`)*. |
| **5. Thực hành bậc thang** | `#tryit` | Gộp **Renshuu A/B/C** thành 2 tầng:<br>• Tầng 1: Chọn đáp án đúng / chia thể nhanh (`practice` hoặc `quiz` 5s).<br>• Tầng 2: Nhìn từ gợi ý nói thành câu hoàn chỉnh (`attach`). |
| **6. Văn hóa & Sắc thái** | `#bonus` + `#culture` | Chốt bài bằng 1 lưu ý văn hóa/cách nói tự nhiên liên quan đến chủ đề bài Minna đó (ví dụ: tặng quà ở Bài 7, từ chối khéo ở Bài 9...). |

---

## 3. Nghiên cứu tham khảo: Kỹ thuật Edit & Hiệu ứng điện ảnh (`genshin_vodyanitsa`)

Nguồn tham khảo: [Character Trailer — "Vodyanitsa: Tonight, We Sink as One" | Genshin Impact](https://www.youtube.com/watch?v=h_d2YD62xmA) (`1920x1080`, `30 fps`, `178.77s`).
Hồ sơ & công cụ đã tích hợp:
- Phân tích & Blueprint: [`analysis.md`](../apps/opencut/workspace/style_clones/genshin_vodyanitsa/analysis.md) | [`blueprint.json`](../apps/opencut/workspace/style_clones/genshin_vodyanitsa/blueprint.json) | [`genshin_vodyanitsa.yaml`](../apps/opencut/style_recipes/genshin_vodyanitsa.yaml)
- Remotion: [`apps/opencut/apps/intro/src/styles/genshin_vodyanitsa/`](../apps/opencut/apps/intro/src/styles/genshin_vodyanitsa/index.ts)
- Python + FFmpeg: [`genshin_vodyanitsa_ffmpeg.py`](../apps/opencut/scripts/cloned_styles/genshin_vodyanitsa_ffmpeg.py) | [`genshin_vodyanitsa_props.py`](../apps/opencut/scripts/cloned_styles/genshin_vodyanitsa_props.py)

| Kỹ thuật / Hiệu ứng | Mô tả từ trailer gốc | Công cụ có sẵn (Remotion / FFmpeg) | Gợi ý áp dụng cho bài giảng |
| :--- | :--- | :--- | :--- |
| **Eye-Blink POV (`0.0s–3.2s`)** *(chưa dùng được: `EyeBlinkReveal`)* | Màn hình đen mở khe sáng ngang ở giữa kèm blur mờ rồi chớp trắng sang bầu trời/cận mắt. | `EyeBlinkReveal` (Remotion) / `apply_eye_blink_intro()` (FFmpeg) | **Hook 0–3s** cho bài tình huống (nhân vật tỉnh dậy/bắt đầu ngày mới ở Nhật) hoặc mở cảnh hồi tưởng trong **TRY! N2**. |
| **White-Flash Dissolve** | Chớp sáng trắng ngắn (`~0.35s`) nối giữa 2 cảnh tương phản ánh sáng mạnh. | `WhiteFlashDissolve` / `apply_white_flash_transition()` | Chuyển từ **cảnh Intro/Kaiwa** sang **cảnh Bảng đen giảng ngữ pháp** hoặc chuyển qua đoạn hồi ức. |
| **Axis Match-Cut & Tán sắc RGB** *(chưa dùng được: `ChromaticPulse`, `MatchZoomCutWrapper`)* | Cắt nhảy cỡ cảnh (Toàn cảnh thấp $\rightarrow$ Cao nhìn xuống $\rightarrow$ Cận bước chân) giữ hướng chuyển động, rìa có tán sắc RGB nhẹ khi beat drop. | `MatchZoomCutWrapper` + `ChromaticPulse` / `apply_chromatic_aberration()` | Tạo nhịp dồn dập ở **Hook Drama công sở** (lúc Hana bấm nhầm nút gửi mail) hoặc nhấn mạnh lỗi sai hay gặp. |
| **Cinema Letterbox 2.39:1** | Hai dải đen trên/dưới (~12% mỗi cạnh) đóng mở theo nhịp cao trào. | `CinemaLetterbox` / `apply_cinema_letterbox()` | Bật ở đoạn **Kaiwa nhập vai / Drama mở đầu** để tách biệt rõ với phần giảng bảng biểu 16:9 bình thường. |
| **Color Grading 3 Chặng + Ánh sáng** | 1) `ice_bloom` (trắng-xanh dịu); 2) `noir_rim` (đen trắng tương phản + tia sáng chéo); 3) `deep_teal` (xanh ngọc + dải sóng sáng Cyan & điểm nhấn vàng `#FDE68A`). | `GodRaySpotlight`, `LuminousRibbon` / `apply_color_grade()` (`ice_bloom`, `noir_rim`, `deep_teal`) | • `noir_rim` + `GodRaySpotlight`: cảnh "cảnh báo sai lầm / áp lực" (Hana bị sếp nhắc nhở, mẫu câu cấm kỵ).<br>• `deep_teal` + `LuminousRibbon`: cảnh cao trào tổng kết hoặc chốt quy tắc vàng. |

---

## 4. Nghiên cứu tham khảo: Kỹ thuật Edit Pop-Synthwave & Retro OS (`genshin_citlali`)

Nguồn tham khảo: [Character Trailer — "Citlali: The Gaze of the Stars" | Genshin Impact](https://www.youtube.com/watch?v=aac4tq2Y7MQ) (`1920x1080`, `60 fps`, `103.22s`).
Hồ sơ & công cụ đã tích hợp:
- Phân tích & Blueprint: [`analysis.md`](../apps/opencut/workspace/style_clones/genshin_citlali/analysis.md) | [`blueprint.json`](../apps/opencut/workspace/style_clones/genshin_citlali/blueprint.json) | [`genshin_citlali.yaml`](../apps/opencut/style_recipes/genshin_citlali.yaml)
- Remotion: [`apps/opencut/apps/intro/src/styles/genshin_citlali/`](../apps/opencut/apps/intro/src/styles/genshin_citlali/index.ts)
- Python + FFmpeg: [`genshin_citlali_ffmpeg.py`](../apps/opencut/scripts/cloned_styles/genshin_citlali_ffmpeg.py) | [`genshin_citlali_props.py`](../apps/opencut/scripts/cloned_styles/genshin_citlali_props.py)

| Kỹ thuật / Hiệu ứng | Mô tả từ trailer gốc | Công cụ có sẵn (Remotion / FFmpeg) | Gợi ý áp dụng cho bài giảng |
| :--- | :--- | :--- | :--- |
| **Retro Window Pullback (`23.2s`)** *(chưa dùng được: `PopWindowPullback`)* | Toàn cảnh 16:9 thu nhỏ vào cửa sổ Retro OS viền tím-trắng trên nền lưới pastel, bật các thẻ ghi chú Vàng/Cyan/Hồng xung quanh. | `PopWindowPullback` (Remotion) / `apply_retro_window_pip()` (FFmpeg) | Thu nhỏ **cảnh Kaiwa/tình huống** vào cửa sổ bên trái, bật 2–3 **thẻ ghi chú từ vựng/ngữ pháp** bên phải mà không cắt đứt mạch xem. |
| **Striped Iris Wipe** *(chưa dùng được: `StripedIrisWipe`)* | Vòng tròn đồng tâm sọc ngang đóng/mở gọn trong `0.25s`. | `StripedIrisWipe` / `apply_iris_wipe_transition()` | Chuyển giữa các **tình huống 1–2–3** trong **TRY! N2** hoặc chuyển sang phần **Thực hành/Quiz**. |
| **Speedlines Action Cut** | Vệt tốc độ tím-trắng xé chéo khung hình khi chuyển cảnh gấp. | `SpeedlinesOverlay` | Nhấn mạnh phản ứng bất ngờ/hài hước của **Hana** hoặc câu hỏi Hook tốc độ cao (Shorts). |
| **Impact Frame Flash** | Chớp sáng vàng/hồng/đen cực ngắn (`2–5 frames` @ 60fps) đúng beat nhạc. | `ImpactFlash` / `apply_impact_flash()` | Đánh dấu đúng khoảnh khắc chốt đáp án hoặc bắt lỗi sai. |
| **Synthwave Neon Grid** *(chưa dùng được: `SynthwaveGridBackdrop`)* | Lưới phối cảnh tím-cyan (`#2E1065` + `#22D3EE`) với hiệu ứng comic burst. | `SynthwaveGridBackdrop` / `apply_synthwave_grade()` | Tạo nền năng lượng cao cho **Shorts 9:16**, tổng kết nhanh, hoặc thử thách phản xạ 5s. |

---

## 5. Nghiên cứu tham khảo: Kỹ thuật Edit Tạp chí & Polaroid (`genshin_teyvat_style`)

Nguồn tham khảo: [Outfit Teaser: Teyvat Style – Songs of Hazy Summer Nights | Genshin Impact](https://www.youtube.com/watch?v=m7UYTPzsED8) (`1920x1080`, `60 fps`, `85.52s`).
Hồ sơ & công cụ đã tích hợp:
- Phân tích & Blueprint: [`analysis.md`](../apps/opencut/workspace/style_clones/genshin_teyvat_style/analysis.md) | [`blueprint.json`](../apps/opencut/workspace/style_clones/genshin_teyvat_style/blueprint.json) | [`genshin_teyvat_style.yaml`](../apps/opencut/style_recipes/genshin_teyvat_style.yaml)
- Remotion: [`apps/opencut/apps/intro/src/styles/genshin_teyvat_style/`](../apps/opencut/apps/intro/src/styles/genshin_teyvat_style/index.ts)
- Python + FFmpeg: [`genshin_teyvat_style_ffmpeg.py`](../apps/opencut/scripts/cloned_styles/genshin_teyvat_style_ffmpeg.py) | [`genshin_teyvat_style_props.py`](../apps/opencut/scripts/cloned_styles/genshin_teyvat_style_props.py)

| Kỹ thuật / Hiệu ứng | Mô tả từ trailer gốc | Công cụ có sẵn (Remotion / FFmpeg) | Gợi ý áp dụng cho bài giảng |
| :--- | :--- | :--- | :--- |
| **Camera Viewfinder Frame** | Khung ngắm máy ảnh 4 góc trắng phát sáng + điểm lấy nét giữa màn hình. | `CameraViewfinderOverlay` | Mở đầu phần **Góc văn hóa** hoặc **Từ vựng chủ đề du lịch / đời sống** (bắt trọn khoảnh khắc thực tế tại Nhật). |
| **Vertical Strip Portal** *(chưa dùng được: `VerticalStripPortal`)* | Dải dọc ở giữa tách ra, chớp sáng rồi mở rộng sang 2 bên sang cảnh mới. | `VerticalStripPortal` / `apply_vertical_split_reveal()` | Chuyển cảnh gọn từ **Intro / Hook** sang **Bố cục chia cột**. |
| **Magazine Collage Panels** *(chưa dùng được: `MagazineSplitScene`)* | Chia 2–3 ô chữ nhật trượt chồng lớp trên nền Indigo `#4F46E5`. | `MagazineSplitScene` | Trình bày song song **Ảnh bối cảnh (trái) + Ảnh chi tiết & Thẻ từ khóa (phải)**. |
| **Halftone Tilted Card** *(chưa dùng được: `HalftoneTiltedCard`)* | Thẻ nghiêng nhẹ có nền chấm bi Halftone vàng (`#FBBF24`) / tím (`#6366F1`). | `HalftoneTiltedCard` | Nhấn mạnh **1 mẹo giao tiếp / từ vựng đắt giá** trên nền ảnh thật. |
| **Shutter Flash + Polaroid Stack** *(chưa dùng được: `ShutterFlash`, `PolaroidSnapshotCard`)* | Chớp đèn flash trắng ngắn (`0.2s`) rồi đóng khung ảnh Polaroid viền trắng nghiêng nhẹ. | `ShutterFlash` + `PolaroidSnapshotCard` / `apply_polaroid_frame()` | **Outro / Tổng kết cuối bài** gom các khoảnh khắc Kaiwa vừa học thành album kỷ niệm. |

---

## 6. Kho ý tưởng mở cho các phiên sau

- [ ] **Thử nghiệm format NHK-style cho 1 bài Minna N5** (ví dụ: Bài 12 — quá khứ tính từ, tương ứng trực tiếp với NHK Bài 18): so sánh tỷ lệ giữ chân với format 4 nhịp hiện tại.
- [ ] **Kết hợp shot 2.5D (`izumi_blender`) vào cảnh Skit/Drama mở đầu:** dùng 1 cảnh 3–5 giây có camera Bezier lia nhẹ vào phòng khách/văn phòng trước khi chuyển sang khung `vn` 2D.
- [ ] **Chuẩn hóa bảng định dạng góc quay & chuyển cảnh cho Tiếng Nhật thương mại:** bổ sung thêm mẫu tình huống ngoài Email (nghe điện thoại, tiếp khách, báo cáo `Hō-Ren-Sō`).
- [ ] **Áp dụng bộ hiệu ứng điện ảnh `genshin_vodyanitsa`** (từ trailer *Vodyanitsa*): dùng `EyeBlinkReveal` cho Hook 0–3s POV, `noir_rim` + `GodRaySpotlight` cho cảnh hồi tưởng/nhấn mạnh lỗi sai, `deep_teal` + `LuminousRibbon` cho cao trào chốt bài (`apps/opencut/apps/intro/src/styles/genshin_vodyanitsa/` & `apps/opencut/scripts/cloned_styles/genshin_vodyanitsa_ffmpeg.py`). *(chưa dùng được: `EyeBlinkReveal`)*
