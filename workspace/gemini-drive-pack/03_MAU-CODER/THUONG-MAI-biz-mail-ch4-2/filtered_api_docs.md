# Filtered `vislib` API Docs — `biz-mail-ch4-2` (N2, 16:9)

> Tự động sinh bởi `pipeline/2_gate_director.py`. Chỉ liệt kê đúng các component có trong `storyboard.json` đã duyệt.

## 1. Khởi tạo bắt buộc (`Lesson` + Audio-First Time-Lock)
```python
import os, sys
sys.path.insert(0, os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..")))
from scripts.vislib import *

L = Lesson(__file__, outfit="izumi_teacher", warn_script=True)
# Audio-First anchors (không hardcode số giây thủ công):
# anchor = L.audio.span("u00", "u02")      # neo theo utterance_id
# trigger = L.audio.word("u01", "漢字")    # mốc mili-giây chính xác từ AivisSpeech
# with L.audio.track("u00") as trk: ...    # VoiceoverTracker + <bookmark/>

# Cuối file BẮT BUỘC gọi:
L.save(scenes, check=True, strict=True)
```

## 2. API các Component được duyệt (8 component)
### `cards`
- **Signature:** `cards(title, items)`
- **Mô tả:** Card list board (style: 'cards', max 6 items).
- **Guardrail:** Max 6 cards/frame; JP <= 23 chars, VI <= 30 chars; Auto-Enrichment adds `progress_pill` + `pop`.
- **Đặt vào timeline:** `L.vn(cue, until, L.default_bg, L.izumi + 'explaining.png', board=cards(...))`.

### `compare`
- **Signature:** `compare(title, left_title, left_items, right_title, right_items, left_tone='sky', right_tone='sun')`
- **Mô tả:** Side-by-side comparison scene (template: 'compare', max 3 items per side).
- **Guardrail:** Max 3 items/column, <= 36 chars each; auto Spotlight Carousel on `9:16`.
- **Đặt vào timeline:** `L.conv(compare(...), cue, until)` (hoặc `anchor=L.audio.span(...)`).

### `drills`
- **Signature:** `drills(title, items, mode='attach')`
- **Mô tả:** Dynamic drill board (board.drills). mode: 'attach' | 'quiz'.
- **Guardrail:** Modes: `'attach'` or `'quiz'`; Auto-Enrichment adds `progress_pill` + `pop` + `ting`.
- **Đặt vào timeline:** `L.vn(cue, until, L.default_bg, L.izumi + 'explaining.png', board=drills(...))`.

### `email`
- **Signature:** `email(title, to, subject, body, window_title='新規メール', cc=None, bcc=None, attachment=None, signature=None, focus=None, badges=None, callout=None)`
- **Mô tả:** Business email scene (template: 'email'). Wrap with L.conv(..., cue, until).
- **Guardrail:** Max 8 body lines; auto Focus-Zoom on `9:16`.
- **Đặt vào timeline:** `L.conv(email(...), cue, until)` (hoặc `anchor=L.audio.span(...)`).

### `image_scene`
- **Signature:** `image_scene(title, images)`
- **Mô tả:** Picture showcase scene (template: 'image', 1..3 entries).
- **Guardrail:** 1..3 images; image file must exist under lesson dir or `apps/intro/public/`.
- **Đặt vào timeline:** `L.conv(image_scene(...), cue, until)` (hoặc `anchor=L.audio.span(...)`).

### `practice`
- **Signature:** `L.practice(self, cue=None, until=None, question='', options=None, answer=0, explain='', delay=1, title='クイズ', think=5, *, anchor=None)`
- **Guardrail:** Use `L.practice(cue, until, question, options, answer, explain, think=5)`; Vertical Stack on `9:16`.

### `title_card`
- **Signature:** `title_card(title, subtitle=None, tone=None)`
- **Mô tả:** Section title card scene (template: 'title'). Wrap with L.conv(..., cue, until).
- **Guardrail:** Title <= 24 chars; ideal for Hook or chapter open.
- **Đặt vào timeline:** `L.conv(title_card(...), cue, until)` (hoặc `anchor=L.audio.span(...)`).

### `vn`
- **Signature:** `L.vn(self, cue=None, until=None, bg=None, sprite='explaining.png', board=None, danmaku=None, ink=None, camera=None, bubbles=None, choice=None, accent=None, accent_at=None, *, anchor=None, trigger_line_cut=None, trigger_red_circle=None)`
- **Mô tả:** Build a VN scene across original cues `[cue..until]` or `anchor=L.audio.span(...)`.
- **Guardrail:** Use `L.vn(cue, until, bg, sprite, board=..., danmaku=..., bubbles=..., ink=..., camera=...)`.

## 3. Lưu ý `3_gate_coder.py` (AST Gate)
- Cấm viết cứng màu hex (`#FF0000`, `#123456`) trong lời gọi component — dùng `tone` (`'pink'|'navy'|'mint'|'sun'|'sky'`).
- Cấm viết cứng số giây (`duration=4.5`, `start=3.2`, `at_s=2.0`) — dùng `L.audio.span(...)` / `L.audio.at(...)` hoặc chỉ số `cue`.
- Phải bao phủ đủ `17` cảnh và gọi đủ các component đã duyệt: `cards`, `compare`, `drills`, `email`, `image_scene`, `practice`, `title_card`, `vn`.

## 4. Assets từ IMEJI v2 (`build/imeji_assets.json`)
- Không cần tự tạo lại đường dẫn — dùng trực tiếp `remotion_src` dưới đây trong `image_scene(...)` hoặc `background`:
- **BGM:** `D:\AI\izumi-studio\services\imeji\assets\audio\aud_1a214fff7ce66b8f9b5.ogg` (tự động nạp khi mix audio)
- **Image `s07_case2_sample_image`[0] (試作品{しさくひん}二冊{にさつ}が到着{とうちゃく}):** `src="imeji-images/img_1a215882833ce46594d.png"`
- **SFX `s01_hook_no_deadline` (`s01_hook_no_deadline_sfx_0`):** `D:\AI\izumi-studio\services\imeji\assets\audio\aud_1a2150209706ecb09b0.ogg`
