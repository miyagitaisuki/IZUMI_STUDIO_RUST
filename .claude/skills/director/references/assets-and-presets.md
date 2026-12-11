# Danh mục Preset Blender 3D, Overlay & Audio (`director`)

## 1. 8 Preset Blender 3D hợp lệ (`packages/izumi_blender/presets/presets.json`)

| Tên preset | Thời lượng (s) | Góc quay | Safe zone | Ánh sáng | Prop | Dùng tốt nhất cho |
|---|---:|---|---|---|---|---|
| `office_dialogue` | 4.0 | `dolly_in` | `bottom_subtitle_180px` | — | — | Hội thoại văn phòng 2.5D, xóa phông nền |
| `cafe_morning_props` | 2.5 | `dolly_in` | `bottom_subtitle_180px` | `morning` | `mug`, `book` | Góc ban mai, đạo cụ 3D cà phê & sách + hoa anh đào |
| `hook_drama` | 2.5 | `dutch_tilt` | `center_upper_title` | — | — | Mở đầu cao trào / tình huống bất ngờ |
| `grammar_focus_book` | 3.0 | `low_angle` | `right_panel_640px` | `morning` | `book`, `clock` | Nhấn điểm ngữ pháp với sách & đồng hồ 3D |
| `chapter_whip_transition` | 2.0 | `whip_pan` | `center_title_band` | `morning` | `sign` | Chuyển chương tốc độ cao + bảng 3D + confetti |
| `emotional_story_zoom` | 3.5 | `dolly_zoom` | `bottom_subtitle_180px` | `morning` | — | Cao trào cảm xúc / văn hóa Nhật |
| `business_desk_mail` | 3.0 | `dolly_in` | `right_panel_640px` | `business` | `desk`, `phone`, `mug` | Bài email / tiếng Nhật thương mại |
| `daily_japan_props` | 2.5 | `low_angle` | `bottom_subtitle_180px` | `morning` | `bento`, `ic_card`, `torii` | Đời sống Nhật (Minna / N2 / Shorts) |

- **Góc quay (`camera.preset`):** `dolly_in`, `low_angle`, `top_down`, `dutch_tilt`, `whip_pan`, `dolly_zoom`.
- **Prop `.glb` có sẵn (`packages/izumi_blender/assets/props/`):** `bento`/`bento_box`, `ic_card`, `lantern`/`lantern_chochin`, `ramen`/`ramen_bowl`, `phone`/`smartphone`, `desk`/`study_desk`, `torii`/`torii_mini`. Prop vẽ bằng code: `mug`, `book`, `clock`, `sign`, `box`.
- **Đường dẫn trong `blender_shots/<shot>.json`:** Khi đặt tại `apps/opencut/lessons/<ten>/blender_shots/`, tiền tố `../../../` đã lùi về gốc `apps/opencut/` (nơi chứa `apps/intro/public/...`), nên viết tương đối **`../../../apps/intro/public/...`** (KHÔNG lặp thêm `apps/opencut/`). Luôn giữ đúng đuôi file thực tế khai báo trong `assets.md` (`izumi vislib assets` hoặc `lessons/<ten>/build/assets.md`) (ảnh nền/sprite dùng `.webp` hay `.png` đúng theo `assets.md`, không tự ý đổi đuôi).

## 2. 16 Overlay hợp lệ (`crates/izumi-gate/src/presets.rs`)
Lưu ý: gate chấp nhận 16 tên, nhưng bài giảng chỉ dùng 14: KHÔNG dùng `camera_viewfinder`, `next_stop_hud`.
- **12 nền tảng:** `camera_viewfinder`, `dust_particles`, `god_ray`, `grid_notebook`, `impact_flash`, `line_badge`, `luminous_ribbon`, `magical_transition`, `next_stop_hud`, `speedlines`, `washi_paper`, `white_flash`.
- **4 hiệu ứng Phase 5C:** `shutter_flash`, `eye_blink_reveal`, `chromatic_pulse`, `striped_iris_wipe`.
- **CẤM TUYỆT ĐỐI:** `cinema_letterbox` và các tên cũ (`bokeh_*`, `sunbeam_diagonal`, `light_leak_warm`, `sparkle_dust`).

## 3. Audio (BGM & SFX)
- **BGM:** Chỉ chọn file có sẵn trong `assets.md` (`izumi vislib assets`) (`assets/audio/bgm/lyria_*.mp3`). Không viết BGM dạng prompt.
- **SFX:** Viết `sfx_prompts` (tối thiểu `>= 3` cue cho `japanese_lesson_v1`) đặt tại điểm nhấn/chuyển cảnh/đáp án đúng-sai để `imeji_v2` sinh SFX.
