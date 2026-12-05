# `scripts/vislib` — Visual Component Catalog ("Nhà kho tổng")

Thư viện component chuẩn để tạo `<ten>.visuals.json`, `<ten>.intro.json`, `<ten>.outro.json`, và `<ten>.short.visuals.json` trong OpenCut.
**Quy tắc cho AI:** Mọi bài học mới bắt buộc tạo khung bằng `python -m scripts.vislib init <ten>` (hoặc import `from scripts.vislib import *`). Không tự viết lại các hàm đã có dưới đây; nếu cần mẫu mới, phải bổ sung vào `scripts/vislib/` và cập nhật file này trước khi nộp `make_visuals.py`.

---

## 1. CLI tạo khung & kiểm tra nhanh

```bash
# Tạo khung lessons/<ten>/make_visuals.py chuẩn (chọn outfit xuyên suốt video)
python -m scripts.vislib init <ten> --outfit izumi_casual --title "第19課 〜たことがあります"

# Kiểm tra Guardrail nhanh trên cả thư mục bài học (cả .script.vi.txt lẫn .visuals.json) hoặc file lẻ
python -m scripts.vislib check lessons/<ten>
python -m scripts.vislib check lessons/<ten>/<ten>.visuals.json
```

---

## 2. Khởi tạo bài học & Guardrail (`builder.py`, `guardrails.py`)

**Chữ giải thích trên màn hình viết tiếng Việt** (tiêu đề, `explain`, `note`, nhãn, `marks`, tiêu đề cột); câu ví dụ, mẫu câu,
câu hỏi và lựa chọn quiz giữ tiếng Nhật; thuật ngữ Nhật trong chữ Việt đặt trong 「」 (`DESIGN.md` 2.6). Guardrail cảnh báo khi sai.

```python
import os, sys
sys.path.insert(0, os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..")))
from scripts.vislib import *

L = Lesson(__file__, outfit="izumi_teacher", warn_script=True)
L.intro(title="Bài 19: 「登った」", subtitle="N5 Ngữ pháp & hội thoại", text="...", translation="...", save=True)
L.outro(title="Hẹn gặp lại!", subtitle="Nhớ ôn bài nhé", text="...", translation="...", save=True)
scenes = [
    # L.default_bg tự chọn nền khớp với outfit (qua bg_for_outfit)
]
L.save(scenes, check=True, strict=True)  # Tự chạy Content Guardrail trước khi ghi JSON
```

- `L.vn(cue, until, bg, sprite, board=None, danmaku=None, ink=None, camera=None, bubbles=None, choice=None, accent=None, accent_at=None, hide_sprite=False)`
  - `cue`, `until`: chỉ số câu **gốc** (trước khi split; `Lesson` tự map qua `splits.json`).
  - `hide_sprite=True` (hoặc `sprite=None`): ẩn sprite chibi góc phải khi dùng cảnh điện ảnh / Shot Blender 2.5D toàn khung.
  - `danmaku`: `{cue: ("từ{ふりがな}", "nghĩa <= 6 từ")}` (hoặc list).
  - `bubbles`: `{cue: ("từ", "nghĩa")}` hoặc `{cue: {"word": ..., "meaning": ...}}`.
  - Giới hạn box VN: JP thuần `<= 48` ký tự, VI `<= 82` ký tự, `bubble.word <= 28` ký tự.
- `L.practice(cue, until, question, options, answer, explain, delay=1, title="Trắc nghiệm", think=5)` (`explain` tiếng Việt)
- `L.dialogue(cue, until, background=None, title=None, layout="bubbles", hide_sprite=False)`
- `L.conv(scene_dict, cue, until, hide_sprite=False)`: Gắn `cue` / `until_cue` cho `compare`, `email`, `grammar`, `chart`, `title_card`, `image_scene` (`hide_sprite=True` ẩn sprite chibi ở `BoardStage`).
- `L.intro(...)` / `L.outro(...)`: Tạo `<ten>.intro.json` / `<ten>.outro.json` dùng đúng `outfit` của `L` (tự fallback pose giữa các bộ outfit qua `resolve_sprite`).
- `L.check_script()`: Báo sớm câu trong `<ten>.script.vi.txt` vượt `text > 48` hoặc `vi > 82` ký tự để tách vào `splits.json` trước khi gọi TTS.
- `short(L, start=(a, b), grammar={...}, examples=[...], bg=BG.OFFICE, sprite="explaining.png")`

---

## 3. Presets (`presets.py`)

- `OUTFITS`: `izumi_apron`, `izumi_baito`, `izumi_beach`, `izumi_casual`, `izumi_doctor`, `izumi_library`, `izumi_rainy`, `izumi_school`, `izumi_sleepwear`, `izumi_sport`, `izumi_teacher`, `izumi_tradition`, `izumi_travel`, `izumi_winter`.
- `BG`:
  - Công sở: `OFFICE`, `OFFICE2`, `SEMINAR`, `LOBBY`, `DESK`, `DESK2`, `MEETING`, `MEETING2`, `LOUNGE`, `WORKSPACE`.
  - Trường học & đời sống: `CLASS`, `LIBRARY`, `TRACK`, `KITCHEN`, `BEDROOM`, `CAFE_BG`, `SHOPPING`, `CLINIC`, `SHRINE`, `RAINY`, `SNOWY`, `BEACH`, `PARK`, `STATION_BG`.
  - Video B-roll & Loop: `CAFE`, `STATION`, `SAKURA_WALK`, `CLINIC_WAIT`, `TICKET_GATE`, `SUPERMARKET`, `OFFICE_TYPING`, `MATSURI_SUNSET`, `GRADIENT_SOFT`, `CLASSROOM_SUN`.
- `CAMERA`: `CAMERA.ZOOM_IN`, `CAMERA.ZOOM_OUT`, `CAMERA.PAN_LEFT`, `CAMERA.PAN_RIGHT`.
- `OVERLAY` (đấu nối sẵn tới `Lesson.tsx` / `SceneOverlay` & các hiệu ứng `styles/genshin_*`):
  - `progress_pill` (nhãn tiến độ; ghi tay `{"kind": "progress_pill", "total": n}`, cards/drills/practice tự thêm)
  - `OVERLAY.DUST_PARTICLES` (bụi phấn nhẹ)
  - `OVERLAY.CINEMA_LETTERBOX` (dải đen điện ảnh 2.39:1 — *Vodyanitsa*)
  - `OVERLAY.WHITE_FLASH` (chớp sáng trắng chuyển cảnh — *Vodyanitsa*)
  - `OVERLAY.GOD_RAY` (tia sáng chéo nhấn lỗi/căng thẳng — *Vodyanitsa*)
  - `OVERLAY.LUMINOUS_RIBBON` (dải sóng sáng cyan-vàng — *Vodyanitsa*)
  - `OVERLAY.SPEEDLINES` (vệt tốc độ hành động — *Citlali*)
  - `OVERLAY.IMPACT_FLASH` (chớp sáng vàng đúng nhịp beat — *Citlali*)
  - `OVERLAY.CAMERA_VIEWFINDER` (khung ngắm máy ảnh 4 góc — *Teyvat Style*)
  - `OVERLAY.MAGICAL_TRANSITION` (vòng xoáy sáng mở cảnh 0.9s)
  - `OVERLAY.GRID_NOTEBOOK` (vân vở kẻ ô — chỉ dùng trong slide giới thiệu ngữ pháp)
  - `OVERLAY.WASHI_PAPER` (vân giấy Washi ấm)
  - `OVERLAY.NEXT_STOP_HUD` (hộp HUD terminal gõ `next: <label>` góc trên-trái — *Subway Map 3D*)
  - `OVERLAY.LINE_BADGE` (huy hiệu tròn nảy spring kèm vòng sóng ping góc trên-trái — *Subway Map 3D*)
  - `OVERLAY.SHUTTER_FLASH` (nháy màn trập máy ảnh 10 frame — `anime_dynamic`, `comic_pop`)
  - `OVERLAY.EYE_BLINK_REVEAL` (chớp mắt mở cảnh điện ảnh — `storybook_watercolor`)
  - `OVERLAY.CHROMATIC_PULSE` (xung sắc sai nhấn cao trào/bất ngờ — `anime_dynamic`)
  - `OVERLAY.STRIPED_IRIS_WIPE` (mở khung tròn anime chuyển tình huống — `comic_pop`, `anime_dynamic`)
  - Cách dùng trong `make_visuals.py`: `L.vn(..., overlay=OVERLAY.CINEMA_LETTERBOX, sfx=[{"kind": "sub_bass_drop", "at_s": 0.2}])` hoặc `L.conv(scene_dict, ..., overlay=OVERLAY.CAMERA_VIEWFINDER)`.
- Xem mọi asset đang có (kể cả chưa có hằng số): `python -m scripts.vislib assets`; ảnh nền / video dùng thẳng đường dẫn, trang phục mới chỉ cần thư mục `izumi-vn/izumi_<tên>/`.
- `ACCENT` (`apps/intro/public/lottie/*.json`, dùng với `accent=ACCENT.<TÊN>` hoặc `accent="<tên file>"`; thả file mới vào thư mục là dùng được, đuôi `_loop` thì tự lặp):
  - Cơ bản: `CHECK`, `CROSS`, `STAR`.
  - Cảm xúc VN: `BADGE_AHA`, `BADGE_ANGRY`, `BADGE_EXCLAIM`, `BADGE_QUESTION`, `BADGE_SPARKLE`, `BADGE_SWEAT`.
  - Chú thích & Quiz: `ARROW_HANDDRAWN`, `AUDIO_WAVE`, `CIRCLE_HIGHLIGHT`, `CONFETTI_BURST`, `TAP_HAND`, `TIMER_RING`, `UNDERLINE_DRAW`.
  - Cảm xúc hội thoại (mới): `BADGE_THINKING`, `BADGE_HEART`, `BADGE_SHY`, `BADGE_SIGH`, `SPEECH_TYPING`.
  - Bảng giảng (mới): `ARROW_HANDDRAWN_BLUE`, `UNDERLINE_DRAW_BLUE`, `CIRCLE_HIGHLIGHT_BLUE`, `STAMP_OK`, `STAMP_NG`, `SWAP_ARROWS`.
  - Quiz/Shorts (mới): `COUNTDOWN_5S`, `MIC_SPEAK`, `CROWN_PERFECT`, `SWIPE_UP`.
  - Nền & CTA (mới): `WATER_RIPPLE_LOOP`, `SPARKLE_AMBIENT_LOOP`, `SUBSCRIBE_CTA_VI` (`SPARKLE_AMBIENT_LOOP` phủ toàn khung).
  - Tự lặp: `AUDIO_WAVE`, `BADGE_THINKING`, `SPEECH_TYPING`, `MIC_SPEAK`, `SWIPE_UP`, `WATER_RIPPLE_LOOP`, `SPARKLE_AMBIENT_LOOP`; còn lại chạy một lần.
- `THUMBS` (`izumi-thumbs/*`, `hana-thumbs/*`): portrait anime độ phân giải cao chuyên dùng cho `Thumbnail` / Hook (`izumi_confident`, `izumi_confused`, `izumi_fullbody`, `izumi_secret`, `izumi_surprise`, `izumi_whiteboard`, `hana_peace`).
- `MOCKUPS` (`illustrations/mockups/*`): mockup UI/vật dụng Nhật cho `image_scene` (`browser`, `receipt_konbini`, `menu_paper`, `email_app`, `ic_card`, `station_board`, `menu_wood`, `shinkansen_ticket`, `smartphone_desk`).
- `CHARACTER_ART` (`illustrations/character_art/*`): bộ 11 artwork anime tỉ lệ chuẩn của bộ ba Izumi/Fumi/Hana (`izumi_fullbody`, `fumi_fullbody`, `hana_fullbody` RGBA tách nền + `izumi_classroom_board`, `izumi_calligraphy`, `fumi_kendo`, `hana_sunset_walk`, `hana_library_nap`, `trio_library`, `trio_festival`, `duo_sakura_walk`).
- `SFX_KINDS` (`assets/audio/sfx/*.wav`, tự mix bởi `lesson_audio.py`):
  - Cơ bản: `whoosh`, `pop`, `ting`, `click`, `chalk`.
  - Điện ảnh & Beat (sinh qua IMEJI v2): `camera_shutter`, `sub_bass_drop`, `ui_window_snap`, `anime_speed_whoosh`, `ethereal_swell`, `impact_flash_hit`.
- `WHO`, `IZUMI`, `CAST`, `cast(who, text)`.

---

## 4. Boards & Scene Templates (`boards.py`)

| Hàm | Kiểu | Tham số chính | Guardrail (tự kiểm trong `L.save`) |
| :--- | :--- | :--- | :--- |
| `cards(title, items)` | `board.style="cards"` | `items=[(jp, vi, icon, at_cue), ...]` | Tối đa **6 thẻ**/khung; JP `<= 23`, VI `<= 30`, cao `<= 750px`. |
| `doc(kind, lines, marks, stamps=None, decision=None)` | `board.document` | `lines=[(id_or_None, text[, opts])]`, `marks=[(id, label, at_cue)]` | Tối đa ~16 dòng (`boxes + lines*36 <= 690`), dòng `<= 30`, label tiếng Việt `<= 28`. |
| `chalkboard(title, formula, meaning=None, note=None)` | `board.style="chalkboard"` | Công thức ngữ pháp | Dùng `[[...]]` để highlight đỏ. |
| `kaiwa(title, turns)` | `board.kaiwa` | `turns=[(who, text, vi[, at_cue]), ...]` | Tối đa 8 lượt. |
| `drills(title, items, mode="attach")` | `board.drills` | `items=[(prompt, answer[, at_cue]), ...]`, `mode="attach"\|"quiz"` | Luyện từ động / đặt câu nhanh. |
| `compare(title, left_title, left_items, right_title, right_items, ...)` | `template="compare"` | Mỗi bên list string | Tối đa **3 mục**/cột, tiêu đề cột tiếng Việt; mục tiếng Nhật `<= 7` từ / `<= 36` ký tự, tiếng Việt `<= 48`. |
| `email(title, to, subject, body, ...)` | `template="email"` | `body=[(tag, text, tone[, atLine]), ...]` | `body <= 8` dòng. |
| `grammar(title, parts, join="+", result=None, note=None)` | `template="grammar"` | `parts=[(text, label, tone), ...]`, `result=(text, label)` | Pill `<= 14` ký tự, `result.text <= 11` chữ, `result.label <= 14` ký tự thuần Việt, nhãn và `note` tiếng Việt, `join` là `"+"` hoặc `"→"`. |
| `chart(title, items, kind="bar", highlight=None, unit=None)` | `template="chart"` | `items=[(label, value[, tone]), ...]`, `kind="bar"\|"donut"` | `2..6` mục, `value >= 0`. |
| `title_card(title, subtitle=None, tone=None)` | `template="title"` | Tiêu đề phân đoạn | Tiếng Việt: tiêu đề `<= 42` ký tự (`<= 16` nếu có `badge`), `subtitle <= 36`. |
| `image_scene(title, images)` | `template="image"` | `images=[(src[, caption]), ...]` | `1..3` ảnh, kiểm tra tồn tại file ảnh. |
| `chalk(*items)` | `ink` (`line_cut`) | `("kanji", text, furi, cue_s)` / `("write", text, cue_s)` | `x <= 0.62`, **cấm** `→`, `①②`, Katakana 1-byte trong `write` (raise `ValueError`). |

### Quy tắc `accent`, `accent_pos`, `accent_duration` & TTS
- Truyền `accent_at` (theo `L.audio.at(...)`) và optional `accent_duration` (mặc định tự ẩn sau ~2.5–3.5s, không đóng băng cuối cảnh).
- Sticker trỏ bảng (`arrow_*`, `underline_*`, `circle_*`) **bắt buộc có `accent_pos`** (ví dụ `{"left": ..., "top": ...}` hoặc preset vị trí) để trỏ đúng vào thẻ/mục trên bảng.
- Số bài luôn viết có `第` (`第4課`, `第8課`), không viết trần `四課`/`八課` vì AivisTTS đọc nhầm thành `よっか`/`ようか`.

## 5. Ghi ops (`visuals.ops.json`, Chặng 4 · 4.2)

- Bật ghi: `IZUMI_RECORD_OPS=1` (ghi cạnh bài) hoặc `IZUMI_RECORD_OPS=<đường dẫn .json>` (ghi đúng file đó). Thêm `IZUMI_RECORD_OPS_STRICT=1` để dừng ngay khi không ghi được op.
- Tắt thì `scripts/vislib/__init__.py` không import `recorder`: đường chạy cũ không đổi.
- Ghi những gì: các hàm và phương thức công khai của `vislib` (`RECORDED_FUNCS`, `RECORDED_METHODS` trong `recorder.py`), thuộc tính `Lesson.audio`, và các thay đổi dict toàn cục (`CAST`, `WHO`, `OUTFIT_DEFAULT_BG`).
- Phát lại để kiểm: `run_replay` trong `tools/vislib_ops.py` (công cụ kiểm chứng, không nối vào `4_build.py`; không có lệnh CLI riêng).
- Golden và khảo sát: `tools/gen_vislib_ops_golden.py`, `tools/record_vislib_ops.py`.
