# Phân tích Style: Genshin Impact — *"Citlali: The Gaze of the Stars"*

- **Nguồn:** <https://www.youtube.com/watch?v=aac4tq2Y7MQ>
- **Thông số gốc:** `1920x1080` (16:9), `60 fps`, `103.22s` (`6193 frames`)
- **Style ID:** `genshin_citlali`

## 1. Ý tưởng Edit & Hiệu ứng nổi bật (Pop-Synthwave + Retro OS)
Khác với `genshin_vodyanitsa` (điện ảnh trầm lắng), trailer *Citlali* mang nhịp **60fps siêu năng động**, kết hợp **UI Retro OS + Comic Pop + Synthwave Neon**:

1. **Retro Window Pullback (`PopWindowPullback` — `23.2s`):**
   - Toàn cảnh 16:9 đột ngột thu nhỏ vào **khung cửa sổ Retro OS viền tím-trắng** trên nền lưới pastel, đồng thời **các thẻ sticky note màu Vàng (`#FDE047`), Cyan (`#22D3EE`), Hồng (`#F472B6`)** bật `pop-in` xung quanh.
   - *Ứng dụng cho OpenCut:* Cực hợp cho cảnh **tách từ Kaiwa sang giảng bảng / chú thích từ vựng / sửa lỗi Email** mà không làm đứt mạch thị giác.
2. **Striped Iris Wipe (`StripedIrisWipe`):**
   - Chuyển cảnh bằng vòng tròn đồng tâm có sọc ngang retro, đóng/mở gọn trong `15 frames` (`0.25s`).
3. **Speedlines Action Cut (`SpeedlinesOverlay`):**
   - Vệt tốc độ tím-trắng xé chéo khung hình khi chuyển cảnh gấp hoặc nhân vật phản ứng bất ngờ/hài hước.
4. **Impact Frame Flash (`ImpactFlash`):**
   - Chớp khung hình trắng/vàng/đen cực ngắn (`2–5 frames` @ 60fps) đúng nhịp beat drop.
5. **Synthwave Neon Grid + Comic Pop Burst:**
   - Lưới phối cảnh neon tím-cyan (`#2E1065` + `#22D3EE`) kết hợp tia sét / hiệu ứng comic bật theo nhịp nhạc ở đoạn cao trào.

## 2. Công cụ tái sử dụng đã tích hợp
- **Remotion (`apps/opencut/apps/intro/src/styles/genshin_citlali/`):**
  - `PopWindowPullback`, `StripedIrisWipe`, `SpeedlinesOverlay`, `ImpactFlash`, `SynthwaveGridBackdrop`.
  - 3 template cảnh: `CitlaliPopIntroScene`, `RetroWindowLessonScene`, `SynthwaveClimaxScene`.
- **Python + FFmpeg (`apps/opencut/scripts/cloned_styles/`):**
  - `genshin_citlali_ffmpeg.py`: Pure stdlib gọi FFmpeg xử lý `fit_to_16_9` (60fps), `apply_synthwave_grade`, `apply_impact_flash`, `apply_retro_window_pip`, `apply_iris_wipe_transition`.
  - `genshin_citlali_props.py`: Sinh `inputProps.json` cho Remotion.
- **Style Recipe:** `apps/opencut/style_recipes/genshin_citlali.yaml`.
