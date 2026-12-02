# Bộ Prompt Tạo 28 Lottie Animations — Tông Xanh Biển Nhạt IMEJI

> **Mục đích:** Bộ prompt chi tiết cho cả **28 file Lottie `.json`** (10 file sửa/chuẩn hóa từ kho cũ + 18 file tạo mới) theo chuẩn nhận diện **xanh biển nhạt IMEJI** cho **Izumi Studio**.
>
> **Ngày lập:** 2026-11-27
> **Thư mục đích:** `apps/opencut/apps/intro/public/lottie/`

---

## 1. Quy chuẩn kỹ thuật & Bảng màu bắt buộc

Mọi file xuất ra **bắt buộc** tuân thủ:
- **Định dạng:** Lottie JSON (`v: "5.7.0"` trở lên, tương thích `lottie-web` & `@remotion/lottie`).
- **Tốc độ khung hình:** `60 fps` (`fr: 60`), `ip: 0`.
- **Vector thuần 100%:** `"assets": []` (không nhúng ảnh PNG/base64), **0 JavaScript expressions**, **không dùng Lottie Text Layer (`ty: 5`)** — mọi chữ/số (`5–1`, `OK`, `NG`, `ĐĂNG KÝ`) phải dựng bằng **vector shape paths (`ty: 4`)** để không lỗi font khi render headless.
- **Kích thước & Dung lượng:** Nền trong suốt 100%, artwork chiếm **80–85% khung** và căn giữa chuẩn (`a` / `p` chính xác), dung lượng **`< 150 KB`/file** (lý tưởng `5–60 KB`).
- **Bảng màu chủ đạo (Xanh biển nhạt IMEJI, đối chiếu `DESIGN.md` & `theme.tsx`):**
  - **Xanh biển rất nhạt / Glow:** `#eff6ff` (primary-50)
  - **Xanh biển nhạt / Nền sáng:** `#dbeafe` (primary-100)
  - **Xanh biển pastel:** `#bfdbfe` (primary-200)
  - **Xanh biển chủ đạo / Nét chính:** `#60a5fa` (primary-400), `#2e92d6` (màu logo IZUMI)
  - **Xanh đậm / Viền tương phản:** `#1d4ed8` (primary-700), `#1e3a8a` (primary-900)
  - **Trắng sáng / Highlight:** `#ffffff`
  - **Màu ngữ nghĩa phụ trợ (chỉ dùng đúng chỗ):**
    - Đúng / Tích cực: `#1f8a4c`, `#34d399`, `#d0fae5`
    - Vàng sáng (sao / cúp / cảnh báo nhẹ): `#ffd230`, `#f59e0b`, `#fef3c6`
    - Sai / Tức giận: `#e6353b`, `#ffe4e6`
  - **Cấm dùng:** Tím (`#9b82f3`, `#a57af0`, `#d7c3fa`...) và hồng sakura (`#ffb7ce`...).

---

## 2. Prompt gốc (Global System Prompt — dùng khi chạy hàng loạt)

Nếu thầy dùng AI hoặc công cụ sinh Lottie theo phiên, dán đoạn chỉ dẫn này làm bối cảnh chung trước khi chạy từng prompt bên dưới:

```text
You are generating production-ready Lottie animation JSON files for a Japanese language edutainment video studio ("Izumi Studio").
Strict rules for EVERY output:
1. Output valid Lottie JSON (v5.12.2 / v5.7.0), 60 fps (fr: 60), transparent background, 3D disabled (ddd: 0).
2. Pure vector shape layers ONLY (ty: 4). "assets" MUST be [] (no images), NO expressions ("x"), NO text layers (ty: 5) — represent any numbers or letters as pure vector shape paths.
3. Primary brand palette is LIGHT OCEAN BLUE: #eff6ff (soft glow), #dbeafe (sky tint), #bfdbfe (pastel ocean blue), #60a5fa (primary ocean blue), #2e92d6 (accent blue), #1d4ed8 (deep blue), #1e3a8a (navy outline), #ffffff (crisp white). Semantic accents ONLY when specified: emerald #1f8a4c/#34d399/#d0fae5, gold #ffd230/#f59e0b, coral-red #e6353b. NEVER use purple, lavender, or sakura pink.
4. Artwork must be cleanly centered and fill ~80–85% of the specified w x h canvas (never leave huge empty margins).
5. Use smooth cubic-bezier easing (overshoot/spring feel for anime pop-ins, trim paths for hand-drawn strokes), keep file compact (< 100 KB), no empty invisible trailing frames.
```

---

## Phần I — 10 Prompt SỬA / LÀM LẠI từ kho cũ

### 01. `audio_wave.json` (`360×120`, 60fps, 1.0s, Loop)
*Sửa từ bản cũ màu tím `#9b82f3` sang xanh biển nhạt.*

```text
Create a seamless looping Lottie JSON animation for `audio_wave.json`.
- Canvas: 360x120, fr: 60, ip: 0, op: 60 (1.0s seamless loop where frame 60 matches frame 0 identically).
- Design: 9 to 11 vertical rounded-pill equalizer bars centered horizontally and vertically across the 360x120 frame, clean flat anime UI style.
- Colors: Alternate and harmonize light ocean blue tones — center tall bars in #60a5fa and #2e92d6, mid bars in #93c5fd / #bfdbfe, outer subtle bars in #dbeafe, optional thin #ffffff highlight glint. NO purple.
- Motion: Smooth organic wave pulsing up and down asynchronously like gentle clear Japanese speech audio, continuous seamless loop.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 30 KB.
```

### 02. `badge_question.json` (`240×240`, 60fps, 1.0s, Play Once)
*Sửa từ bản cũ toàn màu tím sang xanh biển nhạt.*

```text
Create a Lottie JSON animation for `badge_question.json` (anime visual novel emotion badge).
- Canvas: 240x240, fr: 60, ip: 0, op: 60 (1.0s, plays once and stays clearly visible at the end or soft settles).
- Design: Cute bold anime-style question mark "?" centered in the 240x240 canvas (filling ~80% height) with a thick clean #1e3a8a navy outline, #60a5fa ocean blue fill, #ffffff inner specular highlight, soft glowing #dbeafe / #eff6ff circular aura behind it, and 2–3 tiny 4-point sparkles in #bfdbfe and #ffffff.
- Motion: Spring pop-in from scale 0 to 112% to 100% (frames 0–16), playful tilt wiggle (-8deg to +6deg to 0deg) with the dot bouncing slightly, sparkles twinkling softly.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, NO purple, < 40 KB.
```

### 03. `badge_sparkle.json` (`240×240`, 60fps, 1.5s, Play Once)
*Sửa từ bản cũ có tím lavender sang xanh biển nhạt + vàng dịu.*

```text
Create a Lottie JSON animation for `badge_sparkle.json` (anime praise / bright sparkle badge).
- Canvas: 240x240, fr: 60, ip: 0, op: 90 (1.5s, plays once cleanly).
- Design: Cluster of 3 stylized 4-point anime sparkle stars (1 large main star + 2 smaller companion stars) and tiny floating light dots over a soft #eff6ff / #dbeafe ambient glow circle.
- Colors: Main sparkle in warm bright gold #ffd230 with #ffffff center gleam; companion sparkles in light ocean blue #60a5fa and #bfdbfe; NO purple or lavender.
- Motion: Staggered spring pop-in with gentle scale breathing and 15-degree shimmer rotation, subtle twinkle pulse, staying crisp and visible.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 35 KB.
```

### 04. `tap_hand.json` (`240×240`, 60fps, 1.2s, Play Once)
*Sửa từ bản cũ có vòng chạm tím `#967af2` sang xanh biển nhạt.*

```text
Create a Lottie JSON animation for `tap_hand.json` (UI pointer hand tapping an answer).
- Canvas: 240x240, fr: 60, ip: 0, op: 72 (1.2s, plays once).
- Design: Clean minimalist anime-UI pointing hand (white fill #ffffff, crisp #1e3a8a navy stroke width 5, subtle #dbeafe finger shadow) positioned slightly angled toward upper-left center, plus two concentric expanding tap ripple rings under the fingertip.
- Colors: Ripple rings in light ocean blue #60a5fa (inner) and #bfdbfe (outer), soft #eff6ff tap flash dot at impact. NO purple.
- Motion: Hand enters smoothly from bottom-right (frames 0–16), dips down to tap (frames 18–26) triggering expanding fading ripple rings (frames 24–62), and rebounds to resting hover.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 35 KB.
```

### 05. `timer_ring.json` (`240×240`, 60fps, 5.0s, Play Once)
*Sửa lỗi canvas cũ `1280×720` bị thu nhỏ + đổi màu tím sang xanh biển nhạt.*

```text
Create a Lottie JSON animation for `timer_ring.json` (5-second quiz countdown progress ring).
- Canvas: STRICTLY 240x240 (NOT 1280x720!), fr: 60, ip: 0, op: 300 (5.0s exact duration, plays once).
- Design: Centered circular countdown ring filling ~85% of the 240x240 canvas (diameter ~196px centered at [120, 120]):
  1. Soft circular base fill #eff6ff (optional 70% opacity) and track ring #dbeafe (stroke width 18).
  2. Animated Trim Paths progress arc starting at top (-90deg / 12 o'clock) with round caps (stroke width 18), sweeping down from 100% to 0% smoothly over 0–300 frames.
  3. Subtle outer pulse ripple ring each second (at frames 0, 60, 120, 180, 240) and small glowing dot on the tip of the arc.
- Colors: Primary progress arc in ocean blue #60a5fa / #2e92d6 (frames 0–239), smoothly transitioning to warm amber #f59e0b / #ffd230 in the final second (frames 240–300) for urgency. NO purple.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 45 KB.
```

### 06. `confetti_burst.json` (`500×500`, 60fps, 2.5s, Play Once)
*Sửa từ bản cũ có tím `#d7c3fa` và hồng `#ffb7ce` sang xanh biển nhạt + vàng + mint.*

```text
Create a Lottie JSON animation for `confetti_burst.json` (celebration burst for correct answers).
- Canvas: 500x500, fr: 60, ip: 0, op: 150 (2.5s, plays once).
- Design: 18–24 lightweight vector confetti pieces (rounded ribbons, small stars, circles, tiny triangles) bursting outward from center [250, 260] in a joyful fountain/radial arc, then fluttering down with gentle rotation and fading out cleanly near frame 145.
- Colors: Light ocean blue dominant palette: #60a5fa, #bfdbfe, #dbeafe, #2e92d6, accented with bright #ffd230 gold, #b5f2da mint, and #ffffff sparkles. NO purple, NO pink.
- Motion: Fast snappy burst out (frames 0–22) with gravity drift, 2D tumble/flutter rotation, and smooth fade-out at frames 115–150.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 60 KB.
```

### 07. `check.json` (`240×240`, 60fps, 1.0s, Play Once)
*Nâng cấp từ `30fps` thô ở `make_lottie.py` lên `60fps` mềm mại, giữ xanh ngọc + glow xanh biển nhạt.*

```text
Create a Lottie JSON animation for `check.json` (modern Japanese edutainment correct-answer checkmark).
- Canvas: 240x240, fr: 60, ip: 0, op: 60 (1.0s, plays once).
- Design: Centered badge filling ~82% of canvas: vibrant emerald green disc (#1f8a4c with subtle #34d399 inner rim) surrounded by a light ocean blue #bfdbfe / #dbeafe soft halo ring, and a bold rounded white #ffffff checkmark drawn with Trim Paths inside, plus 3 tiny #60a5fa / #ffffff celebration dots.
- Motion: Disc pops in with spring bounce (0 -> 114% -> 100% over frames 0–18), ocean-blue outer ripple expands and softens (frames 8–36), checkmark strokes smoothly (frames 10–30), tiny sparkle dots pop around the rim.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 30 KB.
```

### 08. `cross.json` (`240×240`, 60fps, 1.0s, Play Once)
*Nâng cấp từ `30fps` thô ở `make_lottie.py` lên `60fps` mềm mại.*

```text
Create a Lottie JSON animation for `cross.json` (modern wrong-answer cross badge).
- Canvas: 240x240, fr: 60, ip: 0, op: 60 (1.0s, plays once).
- Design: Centered rounded badge filling ~82% of canvas: soft coral-red disc (#e6353b with subtle #fb7185 rim highlight and thin outer #ffe4e6 ring) and two crisp rounded white #ffffff strokes forming an X drawn sequentially with Trim Paths.
- Motion: Disc pops in (frames 0–14), first stroke draws (frames 10–22), second stroke draws (frames 18–30), followed by a brief playful horizontal micro-shake (-6px -> +6px -> -3px -> 0px over frames 28–46) before settling.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 30 KB.
```

### 09. `star.json` (`240×240`, 60fps, 1.2s, Play Once)
*Nâng cấp từ `30fps` lên `60fps` + ánh lấp lánh xanh biển nhạt.*

```text
Create a Lottie JSON animation for `star.json` (praise / milestone gold star sticker).
- Canvas: 240x240, fr: 60, ip: 0, op: 72 (1.2s, plays once).
- Design: Cute softly-rounded 5-point anime star centered (~78% canvas) in warm bright gold #ffd230 with #f59e0b outline and glossy #fffbeb top-left shine, framed by a subtle #eff6ff glow and 3 tiny 4-point light ocean blue sparkles (#60a5fa, #bfdbfe).
- Motion: Spins gently from -45deg to 0deg while scaling with spring overshoot (0 -> 120% -> 100%, frames 0–24), then sparkles twinkle outward (frames 18–56).
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 30 KB.
```

### 10. `badge_sweat.json` (`240×240`, 60fps, 1.2s, Play Once)
*Sửa bản cũ bị tàng hình mất 1.2s ở cuối (`op=120` nhưng mờ về 0 tại frame 48).*

```text
Create a Lottie JSON animation for `badge_sweat.json` (anime sweat drop emotion badge).
- Canvas: 240x240, fr: 60, ip: 0, op: 72 (1.2s, plays once — visible through most of the clip, NO long empty tail!).
- Design: Classic anime nervous sweat drop centered (~75% canvas) with deep ocean navy outline #1e3a8a, gradient-look layered fills in #60a5fa / #bfdbfe / #dbeafe, crisp white #ffffff glossy highlight oval, and soft #eff6ff aura behind.
- Motion: Pops in near top-center (frames 0–12) with slight squash-and-stretch, glides smoothly downward ~36px while gently swaying (-4deg to +2deg, frames 12–56), then fades out softly only in the final frames (58–72).
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 30 KB.
```

---

## Phần II — 18 Prompt TẠO MỚI

### Nhóm A — Cảm xúc hội thoại & VN (`5 file`)

#### 11. `badge_thinking.json` (`240×240`, 60fps, 1.5s, Loop)
```text
Create a seamless looping Lottie JSON animation for `badge_thinking.json` (anime thinking bubble).
- Canvas: 240x240, fr: 60, ip: 0, op: 90 (1.5s seamless loop).
- Design: Cute cloud/pill thought bubble centered (~82% width) with crisp white #ffffff fill, #60a5fa ocean blue border (width 5), #eff6ff soft outer halo, two small trailing thought circles below-left, and 3 centered dots inside in #1e3a8a navy.
- Motion: Bubble floats gently up and down by 5px continuously; the 3 dots bounce sequentially left-to-right in a smooth wave (dot 1, dot 2, dot 3), looping seamlessly back to frame 0.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, NO purple/pink, < 35 KB.
```

#### 12. `badge_heart.json` (`240×240`, 60fps, 1.2s, Play Once)
```text
Create a Lottie JSON animation for `badge_heart.json` (warm friendly praise heart badge in ocean-blue style).
- Canvas: 240x240, fr: 60, ip: 0, op: 72 (1.2s, plays once).
- Design: Cute plump anime heart centered (~75% canvas) in pastel ocean blue #60a5fa with #bfdbfe inner highlight, crisp #1e3a8a dark navy outline, #ffffff glossy shine mark, soft #eff6ff halo glow, and 2 tiny ascending mini-hearts / sparkles in #dbeafe and #ffd230.
- Motion: Spring pop-in (0 -> 115% -> 100%, frames 0–18) with a happy double heartbeat pulse around frames 28–48 while mini sparkles drift slightly upward.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 35 KB.
```

#### 13. `badge_shy.json` (`240×240`, 60fps, 1.2s, Play Once)
```text
Create a Lottie JSON animation for `badge_shy.json` (anime shy / flustered / bashful reaction badge).
- Canvas: 240x240, fr: 60, ip: 0, op: 72 (1.2s, plays once).
- Design: Cute anime reaction motif combining a soft #eff6ff / #dbeafe rounded aura badge, playful wavy bashful sweat/swirl accent in #60a5fa & #bfdbfe, and 3 diagonal anime blush-style hatch lines in soft coral-peach #fda4af framed with tiny #60a5fa sparkles (representing shy/awkward humor in Japanese dialogue).
- Motion: Pops in with a cute rapid wiggle/tilting bounce (frames 0–22), gentle sway settle (22–60), subtle fade at 62–72.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 35 KB.
```

#### 14. `badge_sigh.json` (`240×240`, 60fps, 1.2s, Play Once)
```text
Create a Lottie JSON animation for `badge_sigh.json` (anime comic sigh puff).
- Canvas: 240x240, fr: 60, ip: 0, op: 72 (1.2s, plays once).
- Design: Stylized Japanese manga sigh puff (curved billowing breath cloud + two gentle swirling wind curls) in very light ocean blue #dbeafe / #eff6ff with clean #60a5fa sky-blue outline (stroke width 4) and #ffffff soft highlight.
- Motion: Starts compact at lower-left, puffs outward and drifts diagonally up-right while rotating slightly (-8deg) and scaling up gently (frames 0–48), then softly dissolves (frames 48–72).
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 30 KB.
```

#### 15. `speech_typing.json` (`240×120`, 60fps, 1.2s, Loop)
```text
Create a seamless looping Lottie JSON animation for `speech_typing.json` (LINE / chat typing indicator).
- Canvas: 240x120, fr: 60, ip: 0, op: 72 (1.2s seamless loop).
- Design: Clean rounded chat pill with a small speech tail on the bottom-left, filled #eff6ff / #ffffff with #60a5fa border (width 4), containing 3 round typing dots centered inside (#2e92d6, #60a5fa, #1d4ed8).
- Motion: Each dot hops upward sequentially (staggered by 12 frames) with soft scale squash-stretch and opacity pulse, returning cleanly to frame 0 state at frame 72.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, NO purple, < 25 KB.
```

---

### Nhóm B — Chú thích bảng giảng & Ngữ pháp (`6 file`)

#### 16. `arrow_handdrawn_blue.json` (`300×200`, 60fps, 0.8s, Play Once)
```text
Create a Lottie JSON animation for `arrow_handdrawn_blue.json` (hand-drawn teacher marker curved arrow in ocean blue).
- Canvas: 300x200, fr: 60, ip: 0, op: 48 (0.8s, plays once).
- Design: Organic hand-drawn curved pointer arrow sweeping from bottom-left toward top-right (filling ~80% of canvas), rounded brush-marker caps, primary stroke in #1d4ed8 / #2e92d6 (width 9) with a subtle offset light ocean blue glow stroke #bfdbfe behind it.
- Motion: Smooth fast Trim Paths draw from tail to tip (frames 0–22), arrowhead strokes draw cleanly (frames 18–30), followed by a subtle energetic 2-pixel marker wiggle settle (frames 30–48).
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 20 KB.
```

#### 17. `underline_draw_blue.json` (`320×80`, 60fps, 0.7s, Play Once)
```text
Create a Lottie JSON animation for `underline_draw_blue.json` (hand-drawn double underline highlight in ocean blue).
- Canvas: 320x80, fr: 60, ip: 0, op: 42 (0.7s, plays once).
- Design: Slightly arched hand-drawn marker underline across the horizontal width (x from -135 to +135), consisting of a bold main stroke in #60a5fa (width 8, round cap) and a thinner playful second underline slightly beneath it in #bfdbfe / #1d4ed8 (width 4).
- Motion: Main line sweeps left-to-right via Trim Paths (frames 0–22), second line sweeps right after (frames 10–32) with subtle elastic settle (32–42).
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 18 KB.
```

#### 18. `circle_highlight_blue.json` (`240×240`, 60fps, 1.0s, Play Once)
```text
Create a Lottie JSON animation for `circle_highlight_blue.json` (hand-drawn marker highlight circle in ocean blue).
- Canvas: 240x240, fr: 60, ip: 0, op: 60 (1.0s, plays once).
- Design: Slightly irregular hand-drawn oval/circle (~180x165 centered) with overlapping ends like a real marker loop, stroke in #60a5fa / #2e92d6 (width 8, round cap), plus 3 tiny #dbeafe / #ffd230 accent sparkles popping near the top-right arc when closed.
- Motion: Trim Paths draws continuously 0% -> 100% counterclockwise (frames 0–34), sparkles pop out as the loop finishes (frames 32–56).
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 25 KB.
```

#### 19. `stamp_ok.json` (`240×240`, 60fps, 1.0s, Play Once)
```text
Create a Lottie JSON animation for `stamp_ok.json` (Japanese hanko-style "〇 OK" approval stamp).
- Canvas: 240x240, fr: 60, ip: 0, op: 60 (1.0s, plays once).
- Design: Crisp Japanese rubber stamp centered (~82% canvas): bold double outer circle ring (emerald #1f8a4c with light ocean blue #bfdbfe outer shimmer ring, inner fill #d0fae5 at 90% opacity), inside containing a clean bold vector circle-O symbol above vectorized geometric letters "OK" in #1f8a4c / #1e3a8a. NO Lottie text layer — draw "O" and "K" purely with vector shape paths.
- Motion: Stamp slams down from scale 160% -> 92% -> 104% -> 100% (frames 0–18) with slight -6deg tilt and a soft #dbeafe impact ripple ring expanding outward (frames 12–40).
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 40 KB.
```

#### 20. `stamp_ng.json` (`240×240`, 60fps, 1.0s, Play Once)
```text
Create a Lottie JSON animation for `stamp_ng.json` (Japanese teacher "× NG" error stamp).
- Canvas: 240x240, fr: 60, ip: 0, op: 60 (1.0s, plays once).
- Design: Rounded square rubber stamp tilted +6deg (~80% canvas): bold border #e6353b (width 8), soft #ffe4e6 interior fill, containing a crisp cross "X" above vectorized geometric letters "NG" in #e6353b. NO Lottie text layer — draw "N" and "G" purely with vector shape paths.
- Motion: Stamp slams down from scale 155% -> 95% -> 100% (frames 0–16), then performs a snappy 3-beat horizontal shake (frames 18–36) before resting cleanly.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 40 KB.
```

#### 21. `swap_arrows.json` (`240×240`, 60fps, 1.2s, Play Once)
```text
Create a Lottie JSON animation for `swap_arrows.json` (grammar transformation / comparison curved arrows).
- Canvas: 240x240, fr: 60, ip: 0, op: 72 (1.2s, plays once).
- Design: Two thick rounded curved arrows arranged in a circular swap pair around a soft #eff6ff center disc: upper arc arrow pointing right-to-left in #60a5fa, lower arc arrow pointing left-to-right in #1e3a8a / #2e92d6, with crisp rounded arrowheads and #dbeafe highlight accents.
- Motion: Pops in with scale spring (frames 0–14), rotates smoothly 180 degrees with snappy ease-out (frames 16–48) with slight bounce overshoot, settling crisp at frame 60.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 30 KB.
```

---

### Nhóm C — Quiz, Luyện nghe/nói & Shorts (`4 file`)

#### 22. `countdown_5s.json` (`240×240`, 60fps, 5.0s, Play Once)
```text
Create a Lottie JSON animation for `countdown_5s.json` (5-second quiz timer with vector digits 5-4-3-2-1).
- Canvas: 240x240, fr: 60, ip: 0, op: 300 (5.0s exact, plays once).
- Design: Clean circular countdown widget filling ~85% of canvas: soft #eff6ff disc, track ring #dbeafe (width 14), animated Trim Paths progress ring in #60a5fa (turning #f59e0b amber on the final second 240–300), and bold rounded vector numerals "5", "4", "3", "2", "1" at the center in #1e3a8a navy. NO Lottie text layers — build each digit 5, 4, 3, 2, 1 as pure vector shape paths (ty: 4) with clean rounded caps.
- Motion: Digit "5" shows frames 0–59, "4" frames 60–119, "3" frames 120–179, "2" frames 180–239, "1" frames 240–299; each second change triggers a crisp 115% -> 100% scale pop on the numeral and a subtle #bfdbfe outer pulse ripple.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, NO purple, < 65 KB.
```

#### 23. `mic_speak.json` (`240×240`, 60fps, 1.2s, Loop)
```text
Create a seamless looping Lottie JSON animation for `mic_speak.json` ("repeat after sensei" speaking prompt icon).
- Canvas: 240x240, fr: 60, ip: 0, op: 72 (1.2s seamless loop).
- Design: Cute minimalist studio microphone icon centered (capsule in #60a5fa with #ffffff shine, stand cradle & base in #1e3a8a, soft #eff6ff circular backdrop) flanked by 2 symmetrical curved soundwave arcs on left and right in #bfdbfe and #60a5fa.
- Motion: Microphone pulses subtly (100% -> 106% -> 100%) while the left/right soundwave arcs radiate outward and fade seamlessly in a continuous 72-frame loop.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 35 KB.
```

#### 24. `crown_perfect.json` (`240×240`, 60fps, 1.4s, Play Once)
```text
Create a Lottie JSON animation for `crown_perfect.json` (quiz mastery / lesson clear crown badge).
- Canvas: 240x240, fr: 60, ip: 0, op: 84 (1.4s, plays once).
- Design: Cute royal anime-style crown centered (~80% canvas) in warm gold #ffd230 with #f59e0b outline, decorated with 3 ocean-blue sapphire gems (#60a5fa & #dbeafe highlights) on the tips/band, resting above a soft #eff6ff glow and 4 twinkling #bfdbfe / #ffffff sparkles.
- Motion: Drops lightly from -30px above with spring bounce and slight tilt wobble (-10deg -> +5deg -> 0deg, frames 0–28), gems gleam and sparkles pop around frames 24–72.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 40 KB.
```

#### 25. `swipe_up.json` (`240×240`, 60fps, 1.2s, Loop)
```text
Create a seamless looping Lottie JSON animation for `swipe_up.json` (vertical swipe prompt for YouTube Shorts).
- Canvas: 240x240, fr: 60, ip: 0, op: 72 (1.2s seamless loop).
- Design: Clean minimalist hand pointer (#ffffff fill, #1e3a8a outline width 5) positioned below a double upward chevron / vertical motion trail in light ocean blue #60a5fa and #bfdbfe.
- Motion: Hand glides smoothly upward ~45px (frames 10–42) leaving the ocean-blue trail glowing, fades slightly and resets invisibly/smoothly back to start for a seamless loop.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, NO purple, < 30 KB.
```

---

### Nhóm D — Phủ nền nhẹ & CTA Outro (`3 file`)

#### 26. `water_ripple_loop.json` (`400×400`, 60fps, 3.0s, Loop)
```text
Create a seamless looping Lottie JSON animation for `water_ripple_loop.json` (Izumi spring-water ripple accent).
- Canvas: 400x400, fr: 60, ip: 0, op: 180 (3.0s seamless loop).
- Design: Delicate minimal water surface ripples (3 concentric thin ellipses/circles + 4 tiny rising water-drop bubbles) in very soft light ocean blue #dbeafe, #bfdbfe, and #60a5fa (low opacity 35–65%, delicate stroke widths 2–4px) — graceful and non-distracting to match "泉 Izumi" (spring water).
- Motion: Concentric ripple rings expand smoothly from small center outward while fading cleanly to 0% opacity in staggered 60-frame intervals, seamlessly looping at frame 180.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 35 KB.
```

#### 27. `sparkle_ambient_loop.json` (`1920×1080`, 60fps, 4.0s, Loop)
*(Nếu thầy làm thêm bản dọc cho Shorts 9:16 thì chỉnh canvas thành `1080×1920` và lưu tên `sparkle_ambient_loop_9x16.json` nhé ạ.)*

```text
Create a seamless looping Lottie JSON overlay for `sparkle_ambient_loop.json` (gentle ocean-blue ambient sparkles for Title / Intro scenes).
- Canvas: 1920x1080, fr: 60, ip: 0, op: 240 (4.0s seamless loop).
- Design: 12 to 14 sparse, soft ambient particles (4-point thin stars and soft bokeh circles, 10–36px size) scattered artfully near the edges and upper corners (keeping the center clean for readable text).
- Colors: Ultra-soft light ocean blue #eff6ff, #dbeafe, #bfdbfe, #60a5fa, and crisp #ffffff at gentle opacity (25–75%). NO purple, NO pink.
- Motion: Slow dreamy upward/diagonal float (15–30px drift) combined with gentle sinusoidal opacity twinkle, returning smoothly to exact starting positions and opacities at frame 240.
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 50 KB.
```

#### 28. `subscribe_cta_vi.json` (`600×180`, 60fps, 2.5s, Play Once)
```text
Create a Lottie JSON animation for `subscribe_cta_vi.json` (clean YouTube Subscribe & Notification Bell CTA bar for Outro).
- Canvas: 600x180, fr: 60, ip: 0, op: 150 (2.5s, plays once).
- Design: Sleek pill-shaped glass-card button centered (~90% width): crisp #eff6ff / #ffffff fill, #60a5fa border (width 5), left circle badge in #2e92d6 containing a white play/youtube-like rounded triangle, bold geometric vectorized letters "ĐĂNG KÝ" (or clean "SUBSCRIBE" / checkmark icon + bell icon on the right in #1e3a8a & #ffd230) plus a tiny cursor hand clicking the bell. IMPORTANT: NO Lottie text layers (ty: 5) — draw all text/icons purely with vector shape paths (ty: 4) or use clean universal Subscribe + Bell + Check icon motif so Vietnamese diacritics never break.
- Motion: Pill pops in smoothly (frames 0–20), cursor slides in and clicks the bell (frames 38–54) turning the pill highlight to #dbeafe / #bfdbfe with bell ringing wobble (-15deg to +15deg, frames 54–84) and 4 ocean-blue/gold celebratory sparkles bursting around the bell (frames 56–110).
- Technical: Pure shape layers (ty: 4), assets: [], no expressions, < 55 KB.
```

---

## 3. Checklist nhanh trước khi bàn giao vào kho

- [ ] Tất cả **28 file** đặt đúng tên trong `apps/opencut/apps/intro/public/lottie/`.
- [ ] Không còn file nào chứa màu tím/hồng sakura (trừ điểm má hồng rất nhẹ ở `badge_shy.json` và màu ngữ nghĩa đỏ ở `cross`/`stamp_ng`/`badge_angry`).
- [ ] `timer_ring.json` đúng kích thước `240×240` (không còn `1280×720`).
- [ ] `badge_sweat.json` không còn khoảng trống vô hình `> 0.3s` ở cuối clip.
- [ ] Toàn bộ file có `"assets": []`, không có expression `"x"`, không có layer chữ `"ty": 5`, dung lượng mỗi file `< 150 KB`.
