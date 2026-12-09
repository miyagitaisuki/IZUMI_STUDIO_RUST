# Danh sách Asset Hình Ảnh & Đồ Họa Cần Tạo Bổ Sung

> **Mục đích:** Tài liệu bàn giao cho designer / họa sĩ / AI generation để mở rộng kho hình ảnh cho xưởng video bài giảng tiếng Nhật (**Izumi Studio**), giúp video xuất ra đa dạng, hiện đại và bớt lặp lại.
>
> **Ngày lập:** 2026-11-26

---

## 1. Bối cảnh & Tài nguyên hiện có (Tránh làm trùng)

Hệ thống hiện tại đã có sẵn:
- **Nhân vật chính (Izumi):** 14 bộ outfit (`izumi_apron`, `izumi_baito`, `izumi_beach`, `izumi_casual`, `izumi_doctor`, `izumi_library`, `izumi_rainy`, `izumi_school`, `izumi_sleepwear`, `izumi_sport`, `izumi_teacher`, `izumi_tradition`, `izumi_travel`, `izumi_winter`), mỗi bộ 6–14 pose PNG (`1432 × 2000 px`, `RGBA`), phong cách **chibi 2.5 đầu** (đầu to dễ thương, nét viền mảnh nâu đậm, tô soft cel-shading pastel, má ửng hồng).
- **Nhân vật phụ (Fumi [nam] & Hana [nữ]):** Mỗi nhân vật mới có 2 outfit (`casual`, `office`) × 4 biểu cảm (`happy`, `neutral`, `surprised`, `thinking`), cùng 4 ảnh chibi.
- **3 file Reference chuẩn (Default Outfit):**
  - **Izumi (nữ giáo viên):** `services/imeji/assets/characters/izumi/outfits/izumi_teacher/O01_neutral.png`
  - **Fumi (nam học viên/nhân viên):** `services/imeji/assets/characters/fumi/outfits/fumi_office/O01_neutral.png`
  - **Hana (nữ học viên/nhân viên):** `services/imeji/assets/characters/hana/outfits/hana_office/O01_neutral.png`
- **Background tĩnh:** 67 file `.webp` trong `services/imeji/assets/scenes/background/` (ảnh mới `bg_*.webp` chuẩn `2048 × 1152 px`).
- **Video B-roll & Hook:** 4 clip B-roll (`cafe_study`, `konbini_aisle`, `ramen_shop`, `train_station_platform`) và 3 clip Hook (`classroom_desk`, `izakaya_lanterns`, `tokyo_morning_commute`), có đủ `16x9` và `9x16`.
- **Lottie:** Mới có 3 file (`check.json`, `cross.json`, `star.json`).

---

## 2. Quy chuẩn kỹ thuật chung (Bắt buộc)

| Loại Asset | Định dạng | Kích thước / Tỉ lệ | Nền & Lưu ý |
| :--- | :--- | :--- | :--- |
| **Sprite nhân vật (Full/Half-body)** | `.png` (RGBA) | `1432 × 2000 px` | Nền trong suốt 100%, không viền trắng lem, cùng tỉ lệ đầu/thân với Izumi, góc nhìn hơi 3/4 hoặc chính diện. |
| **Thumbnail Bust-up Portrait** | `.png` (RGBA) | Tối thiểu `1500 × 1500 px` | Nền trong suốt, góc nghiêng năng động, biểu cảm mạnh, ánh sáng rim-light đẹp. |
| **Sticker / Icon từ vựng** | `.png` / `.webp` (RGBA) hoặc `.svg` | `512 × 512 px` (vuông) | Nền trong suốt, phong cách flat-cel / pastel anime hoặc 3D clay tối giản. **Không chứa chữ / watermark.** |
| **Mockup UI đời thực** | `.png` (RGBA) hoặc `.svg` | `1280 × 720 px` trở lên | Khung sạch, phần nội dung để trống hoặc dễ thay chữ. |
| **Background tĩnh / Thumbnail nền** | `.webp` hoặc `.png` (RGB) | `2048 × 1152 px` (16:9) | Không có nhân vật đứng sẵn trong nền, không chữ. |
| **Video Loop / B-roll** | `.mp4` (H.264, 30fps) | `1920 × 1080` (16:9) & `1080 × 1920` (9:16) | Độ dài `4–8s`, ưu tiên seamless loop, chuyển động camera chậm mượt, không chữ trên khung hình. |
| **Lottie Animation** | `.json` (Lottie) | Vector (tỉ lệ 1:1 hoặc 16:9) | Nhẹ `< 150 KB`, không dùng plugin/expression ngoài chuẩn `lottie-web`. |
| **3D Props (Blender)** | `.glb` | Scale chuẩn mét (`~0.2m – 1.5m`) | Kèm texture nhúng sẵn trong `.glb`, mặt tối giản, nhẹ (< 5 MB/model). |

---

## 3. Danh sách Asset cần tạo (Theo thứ tự ưu tiên)

### P1 — Ưu tiên cao (Tạo ngay để nâng chất lượng hình ảnh tức thì)

#### 3.1. Bộ Sticker / Icon minh họa thay thế Emoji thô (40–50 icon)
*Hiện tại các thẻ bài giảng (`cards()`) đang phải dùng emoji hệ điều hành (`🗻`, `🎿`, `🌸`), nhìn cũ và lệch tông anime.*
- **Nơi lưu đề xuất:** `services/imeji/assets/illustrations/icons/`
- **Phong cách:** Clean anime flat-cel shading, nét viền mềm, màu pastel hài hòa, tách nền trong suốt (`512 × 512 px`).
- **Danh mục chi tiết:**
  1. **Đồ ăn & Đồ uống Nhật (10):** Cơm nắm onigiri, tô ramen bốc khói, đĩa sushi, hộp bento, tách trà xanh matcha, ly cà phê đá, chai nước suối/trà đóng chai, kem ốc quế, bánh taiyaki, bia/izakaya.
  2. **Giao thông & Địa điểm (10):** Tàu điện commuter, tàu Shinkansen, xe buýt, xe đạp, máy bay, núi Phú Sĩ, cổng Torii đền thờ, tòa nhà công ty/văn phòng, cửa hàng tiện lợi (konbini), suối nước nóng (onsen).
  3. **Học tập & Công việc (10):** Sổ tay & bút, laptop mở, phong bì thư/email công việc, danh thiếp (meishi), điện thoại smartphone, lịch bàn/đồng hồ, cặp sách/balo, bảng đen lớp học, cúp/huy chương thành tích, kính lúp.
  4. **Thời tiết, Mùa & Biểu tượng ngữ pháp (10):** Hoa anh đào (xuân), mặt trời/biển (hè), lá phong đỏ (thu), bông tuyết/người tuyết (đông), ô dù trời mưa, mũi tên quá khứ/tương lai, bóng đèn ý tưởng, loa phát âm/tai nghe, dấu tích xanh hiện đại, biển cảnh báo lỗi sai.

#### 3.2. Mở rộng dàn Nhân vật Hội thoại (Cast) & Biểu cảm
*Hiện Fumi và Hana chỉ có 2 bộ đồ (`casual`, `office`) với 4 biểu cảm cơ bản, chưa đủ cho ngữ cảnh trường học, đời sống và Business.*
- **Nơi lưu đề xuất:** `services/imeji/assets/characters/`
- **Yêu cầu chi tiết:**
  1. **Fumi & Hana — Outfit mới:**
     - Bộ `school` (đồng phục học sinh/sinh viên) cho cả Fumi và Hana.
     - Bộ `travel` hoặc `apron` / `rainy` (tùy chọn bổ sung).
  2. **Fumi & Hana — Pose & Biểu cảm bổ sung (áp dụng cho các outfit):**
     - `pointing.png` (chỉ tay giảng/nhắc bạn), `worried.png` (bối rối/lo lắng), `shy.png` (ngượng ngùng/cười trừ), `eat_drink.png` (cầm cốc trà/đồ ăn cho cảnh quán xá), `phone.png` (cầm điện thoại nhắn tin/nghe máy).
  3. **Nhân vật phụ mới — Vai chuyên biệt theo ngữ cảnh (tối thiểu 4–6 biểu cảm/bộ, `1432 × 2000 px` RGBA, cùng tỉ lệ chibi 2.5 đầu):**
     - **Sếp / Senpai Nhật (35–45 tuổi, nam):** Mặc vest công sở nghiêm chỉnh (phục vụ các bài Business giao tiếp với cấp trên/khách hàng). Biểu cảm: `neutral`, `happy`, `thinking`, `surprised`, `pointing`, `bow` (cúi chào).
     - **Nhân viên dịch vụ (Ga tàu / Quán ăn / Bác sĩ):** 1–2 biến thể đồng phục nhân viên cửa hàng/nhà ga hoặc áo blouse bác sĩ, phục vụ các đoạn *kaiwa* đi mua sắm, hỏi đường, khám bệnh.

#### 3.3. Ảnh nền Thumbnail cho loạt bài Business (Chương 1–3)
- **Nơi lưu đề xuất:** `apps/opencut/apps/intro/public/thumbnails/biz/`
- **Danh sách (3 ảnh `2048 × 1152 px`):**
  - `ch1.webp`: Bối cảnh chào hỏi / trao danh thiếp tại sảnh công ty Nhật hiện đại.
  - `ch2.webp`: Bối cảnh gọi điện thoại / báo cáo công việc tại bàn làm việc văn phòng Nhật.
  - `ch3.webp`: Bối cảnh phòng họp / thảo luận lịch trình công sở Nhật.

---

### P2 — Nâng cấp tính "Hiện đại" (Motion Graphics, UI Mockups & Video Loop)

#### 3.4. Bộ Lottie Animations (12–15 file `.json`)
- **Nơi lưu đề xuất:** `apps/opencut/apps/intro/public/lottie/`
- **Danh sách:**
  - **Nhãn cảm xúc gắn cạnh đầu nhân vật (VN Emotion Badges):** `badge_aha.json` (bóng đèn sáng), `badge_question.json` (dấu `?` nảy), `badge_exclaim.json` (dấu `!` giật mình), `badge_sweat.json` (giọt mồ hôi anime), `badge_sparkle.json` (lấp lánh khen ngợi), `badge_angry.json` (gân tức giận hài hước).
  - **Quiz & Tương tác:** `timer_ring.json` (vòng đếm ngược 5 giây hiện đại), `confetti_burst.json` (pháo giấy chúc mừng trả lời đúng), `audio_wave.json` (sóng âm thanh cho phần nghe mẫu), `tap_hand.json` (bàn tay chạm chọn đáp án).
  - **Chú thích bài giảng:** `arrow_handdrawn.json` (mũi tên cong vẽ tay chỉ từ khóa), `circle_highlight.json` (khoanh tròn mực đỏ/vàng quanh chữ), `underline_draw.json` (gạch chân highlight mượt).

#### 3.5. Mockup UI Đời thực tách nền (8–10 khung)
*Giúp thay thế các bảng chữ đơn điệu trong `image_scene` và `board` bằng giao diện quen thuộc ở Nhật.*
- **Nơi lưu đề xuất:** `services/imeji/assets/illustrations/mockups/`
- **Danh sách:**
  1. Khung **Smartphone hiện đại** (mặt trước trong suốt, màn hình trắng/tối để ghép khung chat LINE tiếng Nhật).
  2. Khung **Thẻ IC giao thông Nhật** (phong cách Suica/Pasmo tối giản, không logo bản quyền).
  3. Khung **Bảng điện tử chỉ dẫn ga tàu Nhật** (màu xanh/đen kiểu JR/Metro, để trống vùng chữ).
  4. Khung **Menu quán ăn / Thực đơn nhà hàng Nhật** (kiểu bảng gỗ hoặc menu giấy tối giản).
  5. Khung **Vé tàu Shinkansen / Hóa đơn konbini mẫu** (vector sạch, dễ đọc).
  6. Khung **Cửa sổ trình duyệt / App Mail hiện đại** (phong cách macOS/glassmorphism sạch).

#### 3.6. Video Loop & B-roll hiện đại (8–10 clip, bản `16x9` và `9x16`)
- **Nơi lưu đề xuất:** `apps/opencut/assets/video/broll/` và `apps/opencut/assets/video/loops/`
- **Nhóm 1 — Nền Ambient Loop cho cảnh giảng bài dài (4–6 clip, 6–8s seamless loop):**
  - `loop_gradient_soft.mp4`: Nền gradient mesh chuyển động cực chậm (tông kem/xanh pastel/hồng nhạt hợp màu thương hiệu Izumi) để đặt sau bảng ngữ pháp/quiz không bị rối mắt.
  - `loop_lofi_desk_night.mp4`: Bàn học ban đêm đèn vàng ấm, hơi nước bốc lên từ tách trà, lá cây đung đưa nhẹ ngoài cửa sổ.
  - `loop_classroom_sunbeams.mp4`: Lớp học Nhật nắng chiều nhẹ, rèm cửa sổ lay khẽ, hạt bụi nắng bay chậm.
  - `loop_cafe_rain.mp4`: Nhìn qua kính quán cà phê ấm áp khi bên ngoài mưa nhẹ lất phất.
- **Nhóm 2 — B-roll ngữ cảnh Minna & Business (4–6 clip, 5–6s):**
  - `broll_office_typing.mp4`: Cận cảnh tay gõ laptop trong văn phòng Nhật sáng sủa (bài email/công sở).
  - `broll_ticket_gate.mp4`: Cổng soát vé tàu điện Nhật hiện đại, người đi lại mượt mà.
  - `broll_supermarket_checkout.mp4`: Giỏ hàng / quầy thực phẩm tươi sống siêu thị Nhật.
  - `broll_clinic_waiting.mp4`: Phòng khám sạch sẽ, sáng sủa tại Nhật.
  - `broll_sakura_walk.mp4`: Con đường hoa anh đào Nhật nắng nhẹ, lá hoa rơi chậm.

#### 3.7. Overlay Texture & Lighting (5–6 file)
- **Nơi lưu đề xuất:** `services/imeji/assets/illustrations/overlays/`
- **Danh sách:**
  - `tex_washi_paper.png`: Vân giấy Washi Nhật bản nhẹ (dùng blend-mode phủ nền bảng viết tay).
  - `tex_grid_notebook.png`: Nền vở kẻ ô vuông (học Kanji / ghi chú ngữ pháp).
  - `light_bokeh_warm.png` & `light_leak_pastel.mp4`: Vệt sáng bokeh và light leak chuyển cảnh dịu mắt.

---

### P3 — Chiều sâu 3D & Tăng tỷ lệ Click (Thumbnail / Blender)

#### 3.8. Bộ Portrait Cận Cảnh / Góc Nghiêng cho Thumbnail & Hook (8–10 ảnh)
*Tránh lặp dáng đứng thẳng `O01_*` trên thumbnail YouTube.*
- **Nơi lưu đề xuất:** `services/imeji/assets/characters/izumi/thumbnails/` (và `fumi`, `hana`)
- **Mô tả:** Bust-up (từ ngực trở lên), nền trong suốt, biểu cảm rõ nét từ xa:
  - `thumb_shocked_point.png`: Izumi giật mình chỉ tay sang bên (dùng cho chủ đề "Coi chừng sai câu này!").
  - `thumb_secret_whisper.png`: Đặt ngón tay lên môi ra hiệu bí mật ("Mẹo nhớ cực nhanh").
  - `thumb_confident_ok.png`: Nghiêng người tự tin giơ tay OK / Peace sign.
  - `thumb_confused_head.png`: Ôm đầu bối rối với dấu `?` (chủ đề phân biệt ngữ pháp dễ nhầm).
  - `thumb_holding_board.png`: Hai tay nâng bảng trắng/bảng phấn nhỏ hướng về camera.

#### 3.9. Kho 3D Props `.glb` cho `izumi_blender` (8–10 model)
*Phục vụ render shot 2.5D/3D ở đầu mục hoặc hook 3 giây đầu qua `packages/izumi_blender/blender/shot.py`.*
- **Nơi lưu đề xuất:** `packages/izumi_blender/assets/props/`
- **Danh sách (stylized / anime-friendly, poly nhẹ, texture nhúng sẵn):**
  - `prop_ramen_bowl.glb` (Tô ramen Nhật có đũa & trứng)
  - `prop_bento_box.glb` (Hộp cơm bento)
  - `prop_ic_card.glb` (Thẻ tàu điện IC)
  - `prop_lantern_chochin.glb` (Đèn lồng giấy Nhật phát sáng ấm)
  - `prop_torii_mini.glb` (Cổng Torii tối giản)
  - `prop_study_desk.glb` (Bàn học gỗ kèm đèn bàn & sách vở)
  - `prop_smartphone.glb` (Điện thoại thông minh khung bo tròn)
  - `prop_briefcase.glb` (Cặp tài liệu công sở Nhật)

---

## 4. Gợi ý Prompt mẫu (Cho AI Image / Video Generator)

### Mẫu Prompt Sticker / Icon tách nền (Flux / SDXL / GPT Image / Gemini)
```text
Cute modern anime flat-cel icon of [OBJECT, e.g. a steaming bowl of Japanese ramen with chopsticks], clean soft dark-brown outlines, pastel vibrant colors, centered composition, isolated on a solid pure white background (or transparent PNG), no text, no letters, no watermark, Japanese edutainment app sticker style, high clarity.
```

### Mẫu Prompt Nhân vật Cast (Giữ đồng bộ với Izumi/Fumi/Hana `1432x2000` RGBA)
```text
Full body cute chibi anime character illustration standing upright, 2.5-head chibi proportion matching reference style, [CHARACTER DESCRIPTION, e.g. friendly Japanese male manager in his late 30s wearing a neat navy suit and striped tie], clean thin dark-brown lineart, soft pastel cel-shading, subtle warm blush marks on cheeks, [EXPRESSION & POSE, e.g. smiling warmly and pointing to the side with one hand], isolated on transparent background, no shadow on floor, no text, 1432x2000 PNG.
```

### Mẫu Prompt Video Ambient Loop (Veo / Kling / Runway / Lyria+Video)
```text
Seamless looping background animation of a cozy sunlit Japanese classroom / minimalist wooden study desk, soft golden morning sunbeams slowly shifting, gentle dust motes floating in the air, calm lo-fi anime aesthetic, static camera with ultra-subtle breathing motion, clean uncluttered composition suitable for placing text overlays, no characters, no readable text, 16:9.
```
