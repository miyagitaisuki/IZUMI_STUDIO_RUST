# Filtered `vislib` API Docs — `try-n2-48-52` (N2, 16:9)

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

## 2. API các Component được duyệt (10 component)
### `cards`
- **Signature:** `cards(title, items, tilt=False)`
- **Mô tả:** Card list board (style: 'cards', max 6 items).
- **Guardrail:** Max 6 cards/frame; JP <= 23 chars, VI <= 30 chars; Auto-Enrichment adds `progress_pill` + `pop`.
- **Đặt vào timeline:** `L.vn(cue, until, L.default_bg, L.izumi + 'explaining.png', board=cards(...))`.

### `chalkboard`
- **Signature:** `chalkboard(title, formula, meaning=None, note=None, rows=None)`
- **Mô tả:** Chalkboard grammar formula board (style: 'chalkboard'). Use [[...]] to highlight in red.
- **Guardrail:** Use `[[...]]` for red highlight; Auto-Enrichment adds `dust_particles` + `chalk.wav`.
- **Đặt vào timeline:** `L.vn(cue, until, L.default_bg, L.izumi + 'explaining.png', board=chalkboard(...))`.

### `chart`
- **Signature:** `chart(title, items, kind='bar', highlight=None, unit=None)`
- **Mô tả:** Bar or donut chart scene (template: 'chart', max 6 items).
- **Guardrail:** 2..6 items, `value >= 0`; `kind='bar'|'donut'`.
- **Đặt vào timeline:** `L.conv(chart(...), cue, until)` (hoặc `anchor=L.audio.span(...)`).

### `compare`
- **Signature:** `compare(title, left_title, left_items, right_title, right_items, left_tone='sky', right_tone='sun', wrong=None, left_style=None, right_style=None)`
- **Mô tả:** Side-by-side comparison scene (template: 'compare', max 3 items per side).
- **Guardrail:** Max 3 items/column; Japanese <= 36 chars, Vietnamese <= 48; column titles in Vietnamese; auto Spotlight Carousel on `9:16`.
- **Đặt vào timeline:** `L.conv(compare(...), cue, until)` (hoặc `anchor=L.audio.span(...)`).

### `dialogue`
- **Signature:** `L.dialogue(self, cue=None, until=None, background=None, title=None, layout='bubbles', hide_sprite=False, *, anchor=None)`
- **Mô tả:** Build a dialogue scene across original cues `[cue..until]` or `anchor`.
- **Guardrail:** Use `L.dialogue(cue, until, background=..., title=..., layout='bubbles'|'timeline')`.

### `grammar`
- **Signature:** `grammar(title, parts, join='+', result=None, note=None, background=None)`
- **Mô tả:** Grammar breakdown scene (template: 'grammar'). Wrap with L.conv(..., cue, until).
- **Guardrail:** Pill <= 14 chars; `result.text` <= 11 chars, `result.label` <= 14 chars (concise meaning); `join` must be `'+'` or `'→'`; Pinned Top Bar on `9:16`.
- **Đặt vào timeline:** `L.conv(grammar(...), cue, until)` (hoặc `anchor=L.audio.span(...)`).

### `kaiwa`
- **Signature:** `kaiwa(title, turns, reveal=False, photos=None)`
- **Mô tả:** 2-speaker mini-dialogue board inside a VN scene (board.kaiwa).
- **Guardrail:** Max 8 turns; each turn `(who, text, vi[, at_cue])`.
- **Đặt vào timeline:** `L.vn(cue, until, L.default_bg, L.izumi + 'explaining.png', board=kaiwa(...))`.

### `practice`
- **Signature:** `L.practice(self, cue=None, until=None, question='', options=None, answer=0, explain='', delay=1, title='Trắc nghiệm', think=5, *, anchor=None)`
- **Guardrail:** Use `L.practice(cue, until, question, options, answer, explain, think=5)`; Vertical Stack on `9:16`.

### `title_card`
- **Signature:** `title_card(title, subtitle=None, tone=None)`
- **Mô tả:** Section title card scene (template: 'title'). Wrap with L.conv(..., cue, until).
- **Guardrail:** Title and `subtitle` in Vietnamese: title <= 42 chars (<= 16 when `badge` is present), `subtitle` <= 36 chars; ideal for Hook or chapter open.
- **Đặt vào timeline:** `L.conv(title_card(...), cue, until)` (hoặc `anchor=L.audio.span(...)`).

### `vn`
- **Signature:** `L.vn(self, cue=None, until=None, bg=None, sprite='explaining.png', board=None, danmaku=None, ink=None, camera=None, bubbles=None, choice=None, accent=None, accent_at=None, accent_duration=None, accent_pos=None, overlay=None, sfx=None, hide_sprite=False, *, anchor=None, trigger_line_cut=None, trigger_red_circle=None)`
- **Mô tả:** Build a VN scene across original cues `[cue..until]` or `anchor=L.audio.span(...)`.
- **Guardrail:** Use `L.vn(cue, until, bg, sprite, board=..., danmaku=..., bubbles=..., ink=..., camera=...)`.

## 3. Lưu ý `3_gate_coder.py` (AST Gate)
- Cấm viết cứng màu hex (`#FF0000`, `#123456`) trong lời gọi component — dùng `tone` (`'pink'|'navy'|'mint'|'sun'|'sky'`).
- Cấm viết cứng số giây (`duration=4.5`, `start=3.2`, `at_s=2.0`) — dùng `L.audio.span(...)` / `L.audio.at(...)` hoặc chỉ số `cue`.
- Phải bao phủ đủ `28` cảnh và gọi đủ các component đã duyệt: `cards`, `chalkboard`, `chart`, `compare`, `dialogue`, `grammar`, `kaiwa`, `practice`, `title_card`, `vn`.

## 4. Hiệu ứng director đã chọn (BẮT BUỘC đưa vào đúng cảnh)
- `L.vn(...)` và `L.conv(...)` đều nhận `overlay=`, `accent=`, `accent_at=`.
- `practice` / `dialogue`: `s = L.practice(c, u, ...)` rồi `L.conv(s, c, u, overlay=..., accent=...)`.
- `progress_pill` cần thêm `total` (số mục của cảnh).
- `s01_title_hook` (title_card): `overlay={'kind': 'impact_flash'}, accent='badge_sweat', accent_at='u00'`
- `s02_kaiwa_intro` (kaiwa): `overlay={'kind': 'sunbeam_diagonal'}, accent='badge_aha', accent_at='u04'`
- `s03_grammar_48` (grammar): `overlay={'kind': 'god_ray'}, accent='badge_sparkle', accent_at='u07'`
- `s04_vn_48_1` (vn): `overlay={'kind': 'camera_viewfinder'}, accent='badge_exclaim', accent_at='u10'`
- `s05_chalk_48_2` (chalkboard): `overlay={'kind': 'dust_particles'}, accent='stamp_ng', accent_at='u20'`
- `s06_kaiwa_48_3` (kaiwa): `overlay={'kind': 'line_badge'}, accent='badge_sigh', accent_at='u24'`
- `s07_vn_49_intro` (vn): `overlay={'kind': 'white_flash'}, accent='badge_question', accent_at='u28'`
- `s08_kaiwa_49_1` (kaiwa): `overlay={'kind': 'bokeh_warm'}, accent='badge_heart', accent_at='u34'`
- `s09_vn_49_2` (vn): `overlay={'kind': 'grid_notebook'}, accent='badge_exclaim', accent_at='u38'`
- `s10_compare_49_3` (compare): `overlay={'kind': 'white_flash'}, accent='swap_arrows', accent_at='u47'`
- `s11_grammar_50` (grammar): `overlay={'kind': 'next_stop_hud'}, accent='badge_sparkle', accent_at='u50'`
- `s12_kaiwa_50_1` (kaiwa): `overlay={'kind': 'sunbeam_diagonal'}, accent='badge_shy', accent_at='u55'`
- `s13_chart_50_2` (chart): `overlay={'kind': 'bokeh_cool'}, accent='star', accent_at='u62'`
- `s14_compare_50_3` (compare): `overlay={'kind': 'line_badge'}, accent='badge_aha', accent_at='u68'`
- `s15_vn_51_intro` (vn): `overlay={'kind': 'speedlines'}, accent='badge_question', accent_at='u70'`
- `s16_chalk_51_1` (chalkboard): `overlay={'kind': 'dust_particles'}, accent='badge_sparkle', accent_at='u74'`
- `s17_kaiwa_51_2` (kaiwa): `overlay={'kind': 'impact_flash'}, accent='badge_angry', accent_at='u80'`
- `s18_vn_51_3` (vn): `overlay={'kind': 'grid_notebook'}, accent='badge_exclaim', accent_at='u89'`
- `s19_grammar_52` (grammar): `overlay={'kind': 'luminous_ribbon'}, accent='star', accent_at='u92'`
- `s20_kaiwa_52_1` (kaiwa): `overlay={'kind': 'bokeh_warm'}, accent='badge_heart', accent_at='u95'`
- `s21_vn_52_2` (vn): `overlay={'kind': 'white_flash'}, accent='badge_sweat', accent_at='u103'`
- `s22_compare_52_3` (compare): `overlay={'kind': 'light_leak_warm'}, accent='badge_aha', accent_at='u110'`
- `s23_vn_lead_dialogue` (vn): `overlay={'kind': 'line_badge'}`
- `s24_dialogue_summary` (dialogue): `overlay={'kind': 'bokeh_warm'}`
- `s25_vn_lead_practice` (vn): `overlay={'kind': 'next_stop_hud'}`
- `s27_cards_register` (cards): `overlay={'kind': 'washi_paper'}, accent='stamp_ng', accent_at='u129'`
- `s28_vn_challenge_outro` (vn): `overlay={'kind': 'sparkle_dust'}, accent='confetti_burst', accent_at='u137'`
