# Mẫu Coder: TRY! N2 Bài 2 (9〜15), `izumi.visuals.toml/1`

Trích từ bài đã dựng và qua QC. Đường dựng duy nhất: `izumi pipeline build` (thuần Rust, không `make_visuals.py`).

## 1. Cảnh tiêu đề trên shot Blender

```toml
[[scene]]
id = "s01_hook_blender"
call = "conv"
cue = 0
until = 1
hide_sprite = true # shot đã có cô Izumi, không chồng thêm sprite
overlay = { kind = "impact_flash" }
accent = "badge_exclaim"
data = { fn = "title_card", args = ["Bài 2 (9〜15): Lời chào chuyển công tác"], kwargs = { subtitle = "7 mẫu ngữ pháp N2 cho bài phát biểu", background = "blender-shots/try-n2-9-15/shot_01_office_farewell.mp4" } }
```

Nền là video thì bảng tiêu đề tự dạt trái, rộng tối đa `1040 px`, tiêu đề được xuống 2 dòng. Nhân vật trong shot phải ở nửa phải (`x >= 0.42`). **Mở ảnh preview `01-title` và nhìn mặt nhân vật**: DOM audit không thấy nhân vật nằm trong video.

## 2. Shot Blender (đúng schema engine đọc)

```json
{
  "resolution": [1920, 1080],
  "fps": 24,
  "character_fps": 12,
  "format": "mp4",
  "duration": 4.0,
  "background": { "image": "../../../apps/intro/public/scenes/background/<ảnh>.webp", "depth": 14, "cover": 1.3 },
  "layers": [
    { "name": "izumi", "image": "../../../apps/intro/public/izumi-vn/izumi_teacher/O01_explaining.webp", "depth": 6.5, "x": 0.42, "bottom": -0.12, "height": 1.0, "breathe": 0.01 }
  ],
  "props": [],
  "camera": { "preset": "dolly_in", "dof": { "focus_layer": "izumi", "fstop": 2.8 } }
}
```

## 3. `custom_scene`

```toml
[[scene]]
id = "s02_custom_speech_overview"
call = "custom_scene"
component = "SpeechSpotlightCard"
span = [2, 5]
# TODO(Izumi/imeji_v2): imeji-images/ai_01_office_farewell_stage.png (trên Cloud giữ tạm nền stock hợp lệ trong assets.md; ở Local thay đồng bộ cả bg và props.bgImage)
bg = "imeji-images/ai_01_office_farewell_stage.png"
caption_safe = true
overlay = { kind = "shutter_flash" }
accent = "badge_aha"
[scene.props]
variant = "speech_map"
title = "Kịch bản 「転任{てんにん}のあいさつ」"
bgImage = "imeji-images/ai_01_office_farewell_stage.png"
```

- Năm component TSX dùng lại cho 12 cảnh, khác nhau ở `variant` và `props`.
- `bg` và `props.bgImage` phải trùng nhau. Khi làm `custom_scene` dùng layout `right_panel_640px` trên video Blender (như `s10`), gắn `hide_sprite = true` và truyền `transparentBg` cho `CustomSceneShell`.
- Component dựng trên `CustomSceneShell` (`custom-kit`), màu lấy hoàn toàn từ `C` trong `theme.tsx` (`C.navy`, `C.sky`, `C.redSoft`, `C.redBorder`, `C.redText`, `C.checkText`, `C.sunText`...), **không viết tay mã hex** kể cả trong chuỗi CSS `border`.

## 4. Short: đổi khung hình ít nhất mỗi `<= 8` giây

```toml
examples = [
  ["入社{にゅうしゃ}して以来{いらい}、五年間{ごねんかん}お世話{せわ}に", "Từ khi vào công ty đến nay", 8],
  ["日本{にほん}へ来{き}て以来{いらい}、毎日{まいにち}日記{にっき}を書{か}いている", "Từ khi sang Nhật, ngày nào cũng viết nhật ký", 9],
  ["「昨日{きのう}以来{いらい}」とか「さっき以来{いらい}」って言{い}ってもいいんですか？", "Có nói 「昨日以来」 hay 「さっき以来」 được không ạ?", 10],
  ["× 昨日{きのう}以来{いらい}・さっき以来{いらい}", "Cấm dùng cho mốc quá ngắn", 11],
]
```

## 5. Kiểm tra trên máy Local trước khi `--stage all`

1. `izumi gate director <bài>` và `izumi gate coder <bài>`
2. `bunx tsc --noEmit` trong `apps/intro`
3. `izumi pipeline build <bài> --visuals toml --stage preview`, rồi **xem từng ảnh** trong `_preview/`
4. `izumi gate score <bài>` (sửa `visuals.toml` thì preview và chấm lại)
