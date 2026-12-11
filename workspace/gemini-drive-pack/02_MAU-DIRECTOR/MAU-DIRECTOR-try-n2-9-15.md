# Mẫu Director: TRY! N2 Bài 2 (9〜15), 転任のあいさつ

Bài đã được thầy chấp nhận (video 13 phút, 24 cảnh, QC đạt, `gate score` 85/100). Học **cấu trúc và cách ghi**, không chép lời.

## 1. Khung bài

| Khối | Cảnh | Vai trò |
| :---- | :---- | :---- |
| Mở đầu | `s01_hook_blender` (shot Blender + bảng tiêu đề), `s02` bản đồ 7 mẫu | Tình huống thật: Fumi tập phát biểu chia tay |
| Mỗi mẫu 9〜15 | 1 cảnh khái niệm (`grammar` / `kaiwa` / `vn` / `chalkboard`) + 1 cảnh ví dụ hoặc đối chiếu (`custom_scene`) | Công thức rồi tới bẫy thi |
| Tổng hợp | `s17` hội thoại tổng duyệt | Lồng đủ 7 mẫu vào một bài nói |
| Luyện tập | `s18`–`s19` trắc nghiệm, `s20` shadowing | Người học tự trả lời trước khi xem đáp án |
| Kết | `s21` văn phong, `s22`–`s23` thử thách đặt câu, `s24` tổng kết | Nối sang phần (2) |

Trục xương sống (`creative_direction.visual_metaphor`): mỗi mẫu được rút thẳng từ bài phát biểu của Fumi.

## 2. Một cảnh trong `scenes[]`

```json
{
  "scene_id": "s02_custom_speech_overview",
  "background": "scenes/background/modern_japanese_office_interior___072c8801.webp",
  "main_component": "custom_scene",
  "image_prompt": "Bright clean anime-style Japanese modern corporate office hall with a sleek podium and microphone ready for a farewell speech, crisp sky-blue and clean white palette, bright cool daylight through tall windows, sharp architectural lines, 16:9 visual novel background",
  "overlay": ["shutter_flash"],
  "sfx_prompts": ["soft microphone tap"],
  "text_lines": ["Kịch bản 「転任のあいさつ」", "Bản đồ 7 mẫu ngữ pháp (9〜15)"],
  "notes": "Custom scene (SpeechSpotlightCard): tờ kịch bản với 7 thẻ đánh số 9〜15 bật lần lượt. accent='badge_aha' tại u04."
}
```

- `notes` nói rõ **component nào, hiện gì, nhấn ở câu nào** để coder không phải đoán.
- `image_prompt` bắt buộc có `"16:9 visual novel background"` (để engine chọn đúng preset `bg_anime` `1024×576`), tả ánh sáng xanh–trắng mát dương tính (không nền cam, không ấm toàn khung, không nhồi cụm phủ định `no sunset...`).
- `overlay` chỉ dùng trong **14 loại hợp lệ** (tách riêng `sfx_prompts` ra trường riêng trong `scenes[]`, không trộn lẫn vào `overlay`).

## 3. `asset_contract` ghi tên thật (đủ 4 lớp cho `japanese_lesson_v1`)

```json
{
  "blender_shots": ["shot_01_office_farewell", "shot_02_business_desk"],
  "ai_images": ["ai_01_office_farewell_stage.png", "ai_02_mentor_guidance_desk.png", "ai_03_team_farewell_bouquet.png"],
  "illustrations": ["GrammarFormulaDeck", "NuanceCompareMatrix", "SpeechSpotlightCard", "SummaryCheatSheet", "TimelineNuanceCard"],
  "sfx_cues": ["soft microphone tap", "gentle page turn", "subtle chime highlight"]
}
```

- `illustrations` ghi tên component TSX thật, `blender_shots` ghi tên `<shot>` thật, không đặt tên tượng trưng (lỗi `E12` của bài này).
- Mọi ảnh AI và SFX trong `asset_contract` phải có `image_prompt` / `sfx_prompts` tương ứng ngay trong `scenes[]` để `assets2b` sinh được.

## 4. Bố cục & độ dài (tránh `W01` và đè nhân vật)

- Cảnh tiêu đề dùng shot Blender: **nhân vật đứng nửa phải khung** (`x` từ `0.42`, `height` tối đa `1.0`), nửa trái để trống cho bảng tiêu đề. Tiêu đề ngắn, tối đa 2 dòng (`<= 42` ký tự). Engine tự dạt bảng sang trái khi nền là video, nhưng director vẫn phải ghi vị trí nhân vật trong `notes`.
- Nền shot đã vẽ sẵn bàn/đạo cụ thì để `"props": []` (cốc, điện thoại 3D đặt lên nền 2D dễ bị lơ lửng).
- Giữ lời giải thích tiếng Việt `<= 82` ký tự/câu, dòng Nhật trên thẻ `<= 48` ký tự, hội thoại `<= 5` dòng.

## 5. Short

- Một ý duy nhất: ở đây là bẫy 「昨日以来」.
- **Khung hình phải đổi ít nhất mỗi `<= 8` giây**: gắn thẻ ví dụ vào các câu thoại liền nhau. Chỉ có 2 thẻ cách xa nhau thì Short đứng hình 18 giây và rớt QC.
- Đủ 4 thẻ: ví dụ đúng, ví dụ thứ hai, câu hỏi gợi bẫy, câu cấm dùng (`×`).

## 6. Kiểm tra trên máy Local trước khi giao Coder / Render

1. `izumi gate director <bài> --json --strict`
2. `izumi pipeline assets2b <bài> --dry-run` (phải có `has_requests=true`)
3. Xin thầy duyệt kịch bản. Đổi bản kịch bản thì duyệt lại `.approved_hash`.
