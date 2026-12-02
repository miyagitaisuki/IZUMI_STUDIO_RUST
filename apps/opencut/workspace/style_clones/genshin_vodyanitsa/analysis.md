# Phân tích Style: Genshin Impact — *"Vodyanitsa: Tonight, We Sink as One"*

- **Nguồn:** <https://www.youtube.com/watch?v=h_d2YD62xmA>
- **Thông số gốc:** `1920x1080` (16:9), `30 fps`, `178.77s` (`5363 frames`)
- **Style ID:** `genshin_vodyanitsa`

## 1. Kỹ thuật Edit & Nhịp cắt nổi bật
1. **Mở đầu POV Mở Mắt (`Eye-Blink Reveal` — `0.0s–3.2s`):**
   - Khung hình đen mở dần theo khe sáng ngang ở giữa, kèm blur mờ ảo rồi chớp trắng (`fadewhite`) sang bầu trời và cận mắt nhân vật.
   - *Ứng dụng cho OpenCut:* Dùng làm **Hook 0–3s** cho video tình huống/truyện chêm (Minna hoặc TRY! N2) hoặc cảnh chuyển từ quá khứ/giấc mơ sang thực tế.
2. **Cắt khớp trục & nhảy cỡ cảnh (`Axis Match-Cut` — `25s–30s`):**
   - Từ toàn cảnh góc thấp (low-angle) cắt thẳng sang góc cao từ trên xuống (high-angle) rồi cắt tiếp sang cận cảnh bước chân (`kf_0008`), giữ nguyên hướng di chuyển của nhân vật.
3. **Khung điện ảnh (`Cinema Letterbox 2.39:1`):**
   - Dải đen trên/dưới (~12% mỗi cạnh) giúp tập trung ánh nhìn vào trung tâm và tạo cảm giác trailer cao cấp.

## 2. Hệ thống Màu sắc & Ánh sáng 3 Chặng
- **Chặng 1 — Ice Memory (`#E6F0F8`):** Tông trắng-xanh băng dịu, bloom sáng nhẹ ở vùng highlights.
- **Chặng 2 — Noir Rim-Light (`#070B12`):** Rút bão hòa (gần như đen trắng), đẩy contrast cao, giữ **viền sáng trắng (rim light)** và **tia sáng chéo (God-ray spotlight)** chiếu vào chủ thể.
- **Chặng 3 — Deep Teal Climax (`#0F4C5C` + `#38BDF8` + `#FDE68A`):** Nền xanh ngọc sâu, kết hợp dải sóng sáng Cyan (`LuminousRibbon`) và điểm nhấn vàng ấm ở trung tâm.

## 3. Công cụ tái sử dụng đã tích hợp
- **Remotion (`apps/opencut/apps/intro/src/styles/genshin_vodyanitsa/`):**
  - `EyeBlinkReveal`, `WhiteFlashDissolve`, `CinemaLetterbox`, `GodRaySpotlight`, `LuminousRibbon`, `ChromaticPulse`.
  - 4 template cảnh: `CinematicIntroScene`, `NoirRimScene`, `TealClimaxScene`, `CinematicOutroScene`.
- **Python + FFmpeg (`apps/opencut/scripts/cloned_styles/`):**
  - `genshin_vodyanitsa_ffmpeg.py`: Pure stdlib gọi FFmpeg xử lý `apply_cinema_letterbox`, `apply_color_grade` (`ice_bloom` / `noir_rim` / `deep_teal`), `apply_white_flash_transition`, `apply_chromatic_aberration`, `apply_eye_blink_intro`.
  - `genshin_vodyanitsa_props.py`: Sinh `inputProps.json` cho Remotion.
- **Style Recipe:** `apps/opencut/style_recipes/genshin_vodyanitsa.yaml`.
