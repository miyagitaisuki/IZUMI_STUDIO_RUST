# Phân tích kỹ thuật Style: `atri_pv`

- **Nguồn:** `https://youtu.be/KoCfaCxDTp0?si=iINw5iVpBjRTITnX`
- **Thông số gốc:** `1920×1080` (16:9), `23.976 fps`, thời lượng `96.054 s` (`96054 ms` / `2303 frames`), Audio AAC `44.1 kHz` stereo.

## 1. Cấu trúc & Nhịp điệu (Pacing)
1. **Intro sáng rực (`0 – 418 frames` | `0 – 17.43 s`):** Nền trời biển sáng, 2 nhân vật đi vào trung tâm, bokeh rơi dọc, chữ tiêu đề tracking siêu rộng (`letter-spacing: 18px`).
2. **Watercolor Title Reveal (`418 – 547 frames` | `17.43 – 22.81 s`):** Flash trắng `#FFFFFF` (6 frames) → vết màu nước pastel loang dần tạo khung quanh logo.
3. **High-Contrast Verse (`547 – 1042 frames` | `22.81 – 43.46 s`):** Hard cut sang đáy biển sâu `#071A2B`. Nhịp cắt đều `36–53 frames` (`1.5–2.2 s`).
4. **Cao trào & Match-cut (`1042 – 2110 frames` | `43.46 – 88.00 s`):** Whip-pan cực nhanh (`4 frames`), montage ký ức tông vàng ấm `#FFB74D` xen kẽ match-cut bước chân.
5. **Outro (`2110 – 2303 frames` | `88.00 – 96.05 s`):** Cận mắt → vệt khói tên lửa vút lên trời xanh.

## 2. Typography & Màu sắc
- **Bảng màu:** Nền biển sâu `#071A2B`, Xanh đại dương `#00A8E8`, Accent ngọc `#64FFDA`, Pastel hồng `#F48FB1`, Trắng giấy `#FFFFFF`, Vàng hoàng hôn `#FFB74D`.
- **Lyric Overlay:** Font Serif thanh mảnh (`34px`) ở vùng đáy `y = 88%`, chữ cái đầu nhấn màu `#A5F3FC` + glow nhẹ.
- **Kanji Watermark:** Chữ Kanji cỡ lớn (`96px`, opacity `0.25–0.35`) đặt chìm góc trái dưới (`x = 3%`, `y = 78%`).
