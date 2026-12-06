# Preset Blender (tự sinh, KHÔNG sửa tay)

Nguồn: `packages/izumi_blender/presets/presets.json` và file mẫu cùng thư mục.
Sinh bởi `tools/gen_blender_presets_md.py` (chạy qua `build_pack.ps1`).

| Tên preset | Thời lượng (s) | Góc quay | Safe zone | Ánh sáng | Prop | Mô tả |
|---|---|---|---|---|---|---|
| `office_dialogue` | 4.0 | `dolly_in` | `bottom_subtitle_180px` | `—` | — | Hội thoại văn phòng 2.5D (dolly_in nhẹ, xóa phông nền) |
| `cafe_morning_props` | 2.5 | `dolly_in` | `bottom_subtitle_180px` | `morning` | mug, book | Góc ban mai + đạo cụ 3D cà phê & sách + hoa anh đào |
| `hook_drama` | 2.5 | `dutch_tilt` | `center_upper_title` | `—` | — | Mở đầu cao trào / tình huống bất ngờ (dutch_tilt + motion_blur) |
| `grammar_focus_book` | 3.0 | `low_angle` | `right_panel_640px` | `morning` | book, clock | Nhấn điểm ngữ pháp với sách & đồng hồ 3D (low_angle + sparkle) |
| `chapter_whip_transition` | 2.0 | `whip_pan` | `center_title_band` | `morning` | sign | Chuyển chương tốc độ cao (whip_pan + bảng 3D + confetti) |
| `emotional_story_zoom` | 3.5 | `dolly_zoom` | `bottom_subtitle_180px` | `morning` | — | Cao trào cảm xúc / văn hóa Nhật (dolly_zoom + hoa anh đào) |
| `business_desk_mail` | 3.0 | `dolly_in` | `right_panel_640px` | `business` | desk, phone, mug | Bàn làm việc + điện thoại + cốc 3D (business, dolly_in) cho bài email/kinh doanh |
| `daily_japan_props` | 2.5 | `low_angle` | `bottom_subtitle_180px` | `morning` | bento, ic_card, torii | Đạo cụ đời sống Nhật: bento + thẻ IC + torii (morning, low_angle) cho Minna / N2 / Shorts |

## Góc quay có sẵn (`camera.preset`)

- `dolly_in`
- `low_angle`
- `top_down`
- `dutch_tilt`
- `whip_pan`
- `dolly_zoom`

## Prop `.glb` có sẵn (`kind` → file trong `assets/props/`)

- `bento` → `prop_bento_box.glb`
- `bento_box` → `prop_bento_box.glb`
- `ic_card` → `prop_ic_card.glb`
- `lantern` → `prop_lantern_chochin.glb`
- `lantern_chochin` → `prop_lantern_chochin.glb`
- `ramen` → `prop_ramen_bowl.glb`
- `ramen_bowl` → `prop_ramen_bowl.glb`
- `phone` → `prop_smartphone.glb`
- `smartphone` → `prop_smartphone.glb`
- `desk` → `prop_study_desk.glb`
- `study_desk` → `prop_study_desk.glb`
- `torii` → `prop_torii_mini.glb`
- `torii_mini` → `prop_torii_mini.glb`

Prop vẽ bằng code (không có `.glb`): `mug`, `book`, `clock`, `sign`, `box`.
