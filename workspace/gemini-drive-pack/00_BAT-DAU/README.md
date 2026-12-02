# IZUMI-STUDIO × Nagi (Gemini App) — Gói làm việc qua Google Drive

Mục đích: để Nagi (Gemini App) soạn **kịch bản + mã dựng cảnh** cho 3 khoá: **Try! N2**, **Tiếng Nhật thương mại**, **Minna no Nihongo**.
Nagi (Gemini App) KHÔNG chạy được lệnh. **Izumi (Antigravity, máy Windows)** chạy gate, TTS, IMEJI/Blender, render, QC. Thầy duyệt ý tưởng, kịch bản, đăng.

**Bắt đầu từ:** `QUY-TRINH-TU-DAU-DEN-CUOI.md` (cài 2 Skill một lần, rồi làm theo từng giai đoạn A→F).

## Cấu trúc thư mục
| Thư mục | Nội dung | Ai đọc |
| :-- | :-- | :-- |
| `00_BAT-DAU` | README, `QUY-TRINH-TU-DAU-DEN-CUOI.md`, `SKILL-DIRECTOR.md`, `SKILL-CODER.md` | Thầy |
| `01_QUY-TAC` | video-pipeline, DESIGN, soan-bai-video (10 nguyên tắc sư phạm), CATALOG, presets, `assets.md` (danh sách nền/nhân vật/nhạc), mẫu y-tuong/doi-chieu | Director + Coder |
| `02_MAU-DIRECTOR` | Bài mẫu đạt gate: y-tuong, storyboard, script.vi, doi-chieu, brief (Try N2, Minna, Thương mại) + `_CHI-DIRECTOR/KICH-BAN-Y-TUONG-VIDEO.md` | **Chỉ Director** |
| `03_MAU-CODER` | Bài mẫu đạt gate: storyboard, script.vi, make_visuals, filtered_api_docs (không có y-tuong/doi-chieu) | **Chỉ Coder** |
| `04_NGUON-GIAO-TRINH` | PDF/ảnh giáo trình, ghi chú (thầy thả vào theo khoá) | Director |
| `05_BAI-MOI` | Mỗi bài một thư mục `<ten-bai>/` để trao đổi file giữa Nagi (Gemini App) và Izumi | cả hai |

## Skill (thay cho Gem — Google đang gỡ Gems)
- `SKILL-DIRECTOR.md` → Skill `izumi-director` (gọi `/izumi-director`)
- `SKILL-CODER.md` → Skill `izumi-coder` (gọi `/izumi-coder`), luôn ở **chat riêng**; **không** cho Coder thấy `y-tuong.md`, `doi-chieu.md`, `_CHI-DIRECTOR/`.
- Model: Hydrogen (việc nhỏ/hậu kỳ), Carbon (storyboard), Neon (make_visuals.py).
- Nếu Nagi (Gemini App) không mở được `.py`/`.json` từ Drive, thầy đính hoặc dán nội dung vào chat (file đều nhỏ).

## Đặt tên bài (khớp `lessons/<ten>/` trên máy)
Try N2: `try-n2-<từ>-<đến>` · Minna: `minna-<số>` · Thương mại: `biz-mail-ch<n>-<m>` / `biz-letter-ch<n>-bai<m>`

## Không đưa lên Drive
`node_modules`, `.venv`, mp4/wav/mp3, `*.audio_manifest.json`, `*.visuals.json`, `layout_report.json`, ảnh/asset nặng.

> Nguồn quy tắc: repo `D:\AI\izumi-studio` (apps/opencut). Khi repo đổi quy tắc, chạy lại `workspace/gemini-drive-pack/build_pack.ps1` rồi đồng bộ.
