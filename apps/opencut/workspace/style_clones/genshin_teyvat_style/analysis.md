# Phân tích Style: Genshin Impact — *"Teyvat Style: Songs of Hazy Summer Nights"*

- **Nguồn:** <https://www.youtube.com/watch?v=m7UYTPzsED8>
- **Thông số gốc:** `1920x1080` (16:9), `60 fps`, `85.52s` (`5131 frames`)
- **Style ID:** `genshin_teyvat_style`

## 1. Ý tưởng Edit & Hiệu ứng nổi bật (Magazine Lookbook + Camera Polaroid)
1. **Camera Viewfinder Frame (`kf_0004–0005`):**
   - Khung ngắm máy ảnh 4 góc trắng phát sáng + điểm lấy nét ở giữa, tạo cảm giác "ngắm & bắt trọn khoảnh khắc".
2. **Vertical Strip Portal Cut (`trans_008`):**
   - Một dải dọc ở giữa màn hình tách ra, chớp sáng nhẹ rồi mở rộng sang 2 bên để chuyển sang cảnh mới.
3. **Magazine Collage Panels (`kf_0011–0020`):**
   - Chia màn hình thành 2–3 ô chữ nhật (strips/panels) trượt vào chồng lớp trên nền tím Indigo `#4F46E5`, vừa hiện toàn cảnh vừa phóng to chi tiết phụ bên cạnh.
4. **Halftone Tilted Cards (`trans_003`):**
   - Thẻ ảnh/chú thích nghiêng nhẹ với họa tiết chấm bi Halftone vàng (`#FBBF24`) và tím (`#6366F1`).
5. **Camera Shutter Flash + Polaroid Stack (`kf_0023–0028`):**
   - Chớp flash trắng ngắn (`0.2s`) kèm tiếng màn trập $\rightarrow$ đóng khung thành ảnh **Polaroid viền trắng nghiêng nhẹ (`-3.5deg` / `+3.5deg`)** xếp chồng lên nhau.

## 2. Công cụ tái sử dụng đã tích hợp
- **Remotion (`apps/opencut/apps/intro/src/styles/genshin_teyvat_style/`):**
  - `CameraViewfinderOverlay`, `VerticalStripPortal`, `MagazineCollagePanel`, `PolaroidSnapshotCard`, `HalftoneTiltedCard`.
  - 3 template cảnh: `ViewfinderIntroScene`, `MagazineSplitScene`, `PolaroidOutroScene`.
- **Python + FFmpeg (`apps/opencut/scripts/cloned_styles/`):**
  - `genshin_teyvat_style_ffmpeg.py`: `fit_to_16_9` (60fps), `apply_summer_pastel_grade`, `apply_polaroid_frame`, `apply_vertical_split_reveal`.
  - `genshin_teyvat_style_props.py`: Sinh `inputProps.json` cho Remotion.
- **Style Recipe:** `apps/opencut/style_recipes/genshin_teyvat_style.yaml`.
