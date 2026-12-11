# Cú pháp `visuals.toml` & 6 Bẫy Thực Chiến (`coder`)

## 1. Quy chuẩn cú pháp `izumi.visuals.toml/1`
- Dòng đầu bắt buộc: `schema = "izumi.visuals.toml/1"`. Tùy chọn: `outfit = "izumi_teacher"` / `"izumi_casual"`.
- Mỗi cảnh là `[[scene]]` với `call = "vn" | "dialogue" | "practice" | "conv" | "custom_scene"`.
- Neo thời gian bằng `cue = <int>`, `until = <int>` (hoặc `span = [c0, c1]` cho `custom_scene`). **Cấm** giây cứng, hex màu tay, và viết `.visuals.json` bằng tay.
- **Cờ cấp `[[scene]]` bắt buộc nhớ:**
  - `allow_static = true`: gắn trực tiếp trên `[[scene]]` cho cảnh luyện đọc/shadowing `> 8s` theo ghi chú của `storyboard.json` (đồng thời tắt Ken Burns trong `.tsx` tương ứng).
  - `caption_safe = true`: bật vùng an toàn phụ đề trên cảnh cần chừa không gian sub.
- Khóa bảng số (`danmaku`, `bubbles`) viết trong dấu nháy kép (`"2" = [...]`).
- Nền: trên `vn` / `dialogue` / `practice` / `custom_scene` dùng khóa `bg` ở top-level với hằng số `BG` (`"CLASS"`, `"OFFICE"`) hoặc đường dẫn có `/` tồn tại trong `assets.md` (riêng `conv` xem Bẫy #1).
- Bảng dựng sẵn (`cards`, `email`, `compare`, `title_card`, `grammar`, `kaiwa`, `chalkboard`...) viết bằng `[scene.data]` / `[scene.board]` (TOML 1.0) hoặc inline table 1 dòng (`{ fn = "...", args = [...], kwargs = {...} }`).
- Tuple: mảng toàn giá trị đơn nằm trong mảng tự thành tuple; tuple đứng riêng viết `{ tuple = [...] }`. TOML không có `null`: dùng `""` cho icon bỏ trống.
- `[intro]`, `[outro]`, `[short]`, `[save]` (`check = true`, `strict = true`) là bảng đơn. Đối chiếu `docs/VISUALS-TOML-MAU.md` khi khai báo `bgm` và `sfx` để bảo toàn đủ `sfx_cues` từ `storyboard.json`.

## 2. 6 Bẫy Thực Chiến Bắt Buộc Tránh
1. **`call = "conv"` + `background`:** KHÔNG đặt `bg` ở top-level của `[[scene]]`; bắt buộc đặt `background` bên trong `[scene.data.kwargs]`.
2. **Khi bài có bảng `[short]` (bài giảng ngữ pháp kèm Short):** `start = [a, b]` BẮT BUỘC thỏa `b < grammar.cue < ex1 < ex2`.
3. **Pose thật `izumi_teacher/` & `[outro].video_bg`:** Ưu tiên 7 file pose có thật trong `assets.md` (`explaining.png`, `pointing.png`, `proud.png`, `clap.png`, `wink.png`, `bow.png`, `worried.png` — luôn đối chiếu lại đuôi file theo `assets.md` hiện hành) thay vì dựa vào fallback (`cheer.png`/`happy.png`). Luôn đặt `[outro].video_bg` là file tồn tại trong `assets.md`.
4. **Ảnh AI (`imeji_v2`) khi ảnh chưa được sinh:** Với các cảnh có khai báo trong `asset_contract.ai_images`, giữ tạm nền stock hợp lệ trong `assets.md` (`izumi vislib assets`; để không vỡ gate trước khi `izumi pipeline assets2b` sinh ảnh) và gắn comment `# TODO(Izumi/imeji_v2): <đường dẫn imeji-images/*.png>` ngay trên cảnh đó.
5. **Nền Blender shot:** Dùng `bg = "blender-shots/<ten>/<shot>.mp4"` ở cảnh thường (hoặc `background = "blender-shots/<ten>/<shot>.mp4"` trong `[scene.data.kwargs]` với `call = "conv"`), trong đó `<ten>` lấy từ trường `lesson` của `project.yaml` và `<shot>` lấy đúng theo tên shot khai báo trong `storyboard.json` (chỉ gắn khi bài có shot).
6. **Guardrails ký tự & Furigana:**
   - KHÔNG lồng `{furigana}` bên trong `[[...]]`.
   - Giữ nguyên nội dung tiếng Việt theo `notes` trong `storyboard.json` (không tự dịch lại); thuật ngữ Nhật trong câu Việt đặt trong `「」`.
   - Trần ký tự: `grammar` pill/label `<= 14`, `result.text <= 11`, `title_card` title `<= 42` / subtitle `<= 36`, `cards` JP `<= 23` / VI `<= 30`.

## 3. 16 Overlay hợp lệ (`crates/izumi-gate/src/presets.rs`)
Lưu ý: gate chấp nhận 16 tên, nhưng bài giảng chỉ dùng 14: KHÔNG dùng `camera_viewfinder`, `next_stop_hud`.
- **12 nền tảng:** `camera_viewfinder`, `dust_particles`, `god_ray`, `grid_notebook`, `impact_flash`, `line_badge`, `luminous_ribbon`, `magical_transition`, `next_stop_hud`, `speedlines`, `washi_paper`, `white_flash`.
- **4 Phase 5C:** `shutter_flash`, `eye_blink_reveal`, `chromatic_pulse`, `striped_iris_wipe`.
- **CẤM TUYỆT ĐỐI:** `cinema_letterbox` / `CinemaLetterbox` và các tên cũ (`sunbeam_diagonal`, `sparkle_dust`, `bokeh_*`, `light_leak_warm`).
