# 1-clone-all: Video Style Reverse-Engineer (Tích hợp OpenCut IMEJI)

Skill này phân tích một đoạn video YouTube mẫu và viết kết quả **thử nghiệm** vào `workspace/style_clones/` của repo **OpenCut IMEJI (`D:\AI\izumi-studio\apps\opencut`)**, tham số hóa hoàn toàn (không hardcode nội dung video mẫu).

**Luật chỗ ghi:** khi nhái style chỉ được ghi trong `.cache/` và `workspace/style_clones/<style_id>/`. Không tạo hay sửa file trong `apps/intro/src/`, `apps/intro/public/`, `scripts/`, `style_recipes/`. Việc đưa vào pipeline là bước riêng (mục "Chuyển vào pipeline").

## Tài nguyên đi kèm
- Script trích xuất: `scripts/fetch_and_extract.py`
- Schema chuẩn: `references/blueprint_schema.json`

## Bản đồ tích hợp vào Repo OpenCut (`D:\AI\izumi-studio\apps\opencut`)
Đặt `<style_id>` dạng `snake_case` hoặc `kebab-case` (VD: `kenji_fast`, `vox_explainer`):
- **Dữ liệu tạm & Keyframes:** `D:\AI\izumi-studio\apps\opencut\.cache\style_clones\<style_id>\` (`source.mp4`, `metadata.json`, `keyframes/`, `transitions/`)
- **Hồ sơ phân tích:** `D:\AI\izumi-studio\apps\opencut\workspace\style_clones\<style_id>\` (`blueprint.json`, `analysis.md`)
- **Style recipe (bản nháp):** `D:\AI\izumi-studio\apps\opencut\workspace\style_clones\<style_id>\style.yaml` (đồng bộ cấu trúc `recipe_id`, `pacing`, `visual_rules`, `audio_rhythm` như `style_recipes/default.yaml`)
- **Remotion (bản nháp):** `D:\AI\izumi-studio\apps\opencut\workspace\style_clones\<style_id>\remotion\` (`style.ts`, `transitions.tsx`, `effects.tsx`, `scenes.tsx`, `index.ts`), dùng chung font (`@fontsource/be-vietnam-pro`)
- **Python + FFmpeg (bản nháp, thuần stdlib):** `D:\AI\izumi-studio\apps\opencut\workspace\style_clones\<style_id>\scripts\<style_id>_ffmpeg.py` và `<style_id>_props.py`

---

## Quy trình thực thi (3 Giai đoạn bắt buộc)

### Giai đoạn 1: Tải video & Trích xuất khung hình (Ingest & Inspection)
1. Chạy script trích xuất (tải thẳng vào `.cache/style_clones/<style_id>` trong OpenCut):
   ```powershell
   python "D:\AI\izumi-studio\apps\opencut\.claude\skills\soan-bai-video\scripts\fetch_and_extract.py" "<YOUTUBE_URL>" --section "00:15-01:00" --out-dir "D:\AI\izumi-studio\apps\opencut\.cache\style_clones\<style_id>"
   ```
   - Bỏ `--section` nếu phân tích toàn bộ video ngắn.
   - Nếu `yt-dlp` chưa có trên máy, báo người dùng cài `pip install -U yt-dlp` (hoặc `winget install yt-dlp.yt-dlp`).
2. Đọc `D:\AI\izumi-studio\apps\opencut\.cache\style_clones\<style_id>\metadata.json` lấy `width`, `height`, `fps`, `aspect_ratio`, `duration_ms`, `total_frames`, `audio`.
3. Dùng `read_file` quan sát trực tiếp:
   - `keyframes_sheet.jpg` (toàn cảnh nhịp điệu & bố cục).
   - Các ảnh `keyframes/kf_*.png` (typography, màu sắc, safe-zone).
   - Các ảnh `transitions/trans_*_sheet.jpg` (chuỗi 12 fps quanh điểm chuyển cảnh để đọc hướng chuyển động và easing).

### Giai đoạn 2: Phân tích kỹ thuật (Deconstruction)
1. Đọc `references/blueprint_schema.json` để đảm bảo đúng cấu trúc dữ liệu.
2. Xuất vào `D:\AI\izumi-studio\apps\opencut\workspace\style_clones\<style_id>\`:
   - `blueprint.json`: Mọi mốc thời gian đều ghi **cả `ms` lẫn `frame`** (theo `fps` từ `metadata.json`), đầy đủ `layout` (normalized + pixels + safe-zone), `typography_and_colors` (Hex, font, stroke, shadow, keyword emphasis), `transitions` (easing / spring `damping`, `stiffness`, `mass`), `effects_and_motion` (Ken Burns, zoom/pan, scale pop, blur, `sfx_sync`), và `scenes`.
   - `analysis.md`: Tóm tắt trực quan dễ đọc cho thầy.
3. Xuất thêm `D:\AI\izumi-studio\apps\opencut\workspace\style_clones\<style_id>\style.yaml` theo chuẩn YAML của OpenCut (`recipe_id`, `pacing`, `visual_rules`, `audio_rhythm`).

### Giai đoạn 3: Sinh mã nguồn tích hợp vào OpenCut (Code Generation)
Từ `blueprint.json`, sinh code sạch, tham số hóa 100% qua props/config:

1. **Nhóm Remotion (`D:\AI\izumi-studio\apps\opencut\workspace\style_clones\<style_id>\remotion\`):**
   - `style.ts`: Token màu sắc (`PALETTE`), font (`FONTS` ưu tiên `@fontsource/be-vietnam-pro` + fallback JP), layout (`LAYOUT`, `SAFE_ZONE`), `FPS`, `SPRING_CONFIGS`.
   - `transitions.tsx`: Các hàm/component chuyển cảnh dùng `interpolate` / `spring` hoặc `@remotion/transitions`.
   - `effects.tsx`: Các component hiệu ứng (`TextHighlight`, `KenBurns`, `PopIn`, `BlurBackdrop`...) nhận `startFrame`, `durationInFrames`, `children`.
   - `scenes.tsx`: Các template cảnh chuẩn (`IntroScene`, `MainContentScene`, `SplitScreenScene`, `OutroScene`...) nhận dữ liệu qua `inputProps`.
   - `index.ts`: Export tập trung.

2. **Nhóm Python + FFmpeg (`D:\AI\izumi-studio\apps\opencut\workspace\style_clones\<style_id>\scripts\`):**
   - `<style_id>_ffmpeg.py`: Các hàm Python **thuần stdlib** gọi `ffmpeg` (`filter_complex`) bằng `subprocess.run([...], shell=False)` cho cắt ghép, scale/crop đúng aspect ratio, audio ducking hoặc hiệu ứng nền.
   - `<style_id>_props.py`: Script Python **thuần stdlib** đọc dữ liệu đầu vào và xuất `inputProps.json` chuẩn đẩy thẳng vào `apps/intro` (`npx remotion render` / `node`).

---

## Checklist kiểm tra & Nghiệm thu OpenCut
- [ ] **Đúng chỗ ghi:** `git status` không có file mới hay sửa ngoài `workspace/style_clones/<style_id>/` và nhật ký README.
- [ ] **Báo đúng trạng thái:** nói rõ đây là bản nháp, lesson **chưa dùng được**; không báo "đã tích hợp".
- [ ] **FPS & Aspect Ratio:** Khớp `fps` (30/60) và kích thước (`1920x1080` hoặc `1080x1920`) với `blueprint.json`.
- [ ] **Kiểm Python stdlib & Windows:** Các file Python bản nháp không import thư viện ngoài stdlib, dùng `pathlib.Path`, `encoding="utf-8"`, `shell=False`; chạy `python -m py_compile` sạch.
- [ ] **Không hardcode nội dung mẫu:** Mọi chữ, ảnh, video truyền qua props/config.
- [ ] **Nhật ký OpenCut:** Ghi tóm tắt thay đổi vào mục `## Lịch sử thay đổi` trong `D:\AI\izumi-studio\apps\opencut\README.md` theo đúng quy ước repo.

---

## Chuyển vào pipeline (chỉ khi người dùng yêu cầu)

Chọn từng hiệu ứng, không chép cả bộ. Một hiệu ứng chỉ được chuyển vào `apps/intro/src/` khi trong cùng một việc đó:
1. Lesson gọi được nó (làm theo mục Định nghĩa "xong" trong `.agent/rules/video-pipeline.md`).
2. Đã ghi vào `scripts/vislib/CATALOG.md`.
3. `python scripts/test_assets.py` đạt và `bunx tsc --noEmit` trong `apps/intro` không lỗi.

Không thêm mục mới vào `chua-dung.json` để lách: chưa nối được thì để nguyên trong `workspace/`.
