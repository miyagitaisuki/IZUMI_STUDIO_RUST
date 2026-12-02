# Hướng Dẫn Toàn Diện Hệ Thống Izumi Studio (OpenCut IMEJI)

> **Tài liệu tổng hợp:** Kiến trúc repo, toàn bộ chức năng theo phân hệ, kho tài nguyên và quy trình chuẩn duy nhất để sản xuất video bài giảng tiếng Nhật (`16:9` & YouTube Shorts `9:16`).
>
> **Cập nhật:** 2026-11-27

---

## 1. Tổng quan & Cấu trúc Repo (`D:\AI\izumi-studio`)

**Izumi Studio** là xưởng sản xuất video bài giảng tiếng Nhật theo phong cách Visual Novel + bảng giảng hiện đại, hợp nhất 5 thành phần vào một monorepo dùng chung **Bun workspace** (`remotion` 4.0.540, `react` 19.2.0) và **Hub Izumi** điều phối.

```text
                      ┌──────────────── Hub Izumi (8700) ────────────────┐
                      │ Dashboard · izumi up/down · doctor · MCP gateway │
                      └──┬───────────┬───────────┬───────────┬──────────┬┘
                         │           │           │           │          │
AivisSpeech (10101) ◄─ textts (8000) │     IMEJI v1 (8001)   │   OpenCut lesson_jobs (8790)
(app desktop)         (TTS + SRT)    │     IMEJI v2 (8002)   │   ├─ Remotion (apps/intro)
                                     │     (Ảnh + SFX 0đ)    │   ├─ opencut CLI (Rust)
                                 QBank (8765)                │   └─ line_cut (nét vẽ phấn)
                                 (App ngoài)         izumi_blender (Blender 4.5 LTS headless)
```

### Bố cục thư mục chính

| Thư mục | Vai trò | Ghi chú |
| :--- | :--- | :--- |
| `hub/` | Tháp điều khiển: Dashboard (`8700`), CLI `izumi.cmd`, MCP gateway, kiểm tra hợp đồng `contracts` | Chỉ dùng stdlib Python |
| `apps/opencut/` | Xưởng dựng video: `pipeline/`, `scripts/vislib/`, `apps/intro/` (Remotion), `assets/`, `lessons/`, Rust crates | Đã chuyển hẳn, sửa trực tiếp tại đây |
| `packages/line_cut/` | Thư viện nét viết tay / Kanji trên bảng đen (`InkBlackboard`) | Đồng bộ từ `D:\AI\LINE_OPEN\line_cut` (`import_repos.py`) |
| `packages/izumi_blender/` | Dựng shot 2.5D/3D headless bằng Blender 4.5 LTS portable | Props `.glb`, preset góc quay, `motion_blur`, hạt môi trường |
| `services/imeji/` | Quản lý tài sản (`v1: 8001`) + sinh ảnh SD & SFX local 0 đồng (`v2: 8002`) | File media nặng (`assets/`) nằm ngoài git, nối qua Junction |
| `services/textts/` | Tổng hợp giọng đọc tiếng Nhật (`8000`) qua AivisSpeech (`10101`), xuất `SRT` & mora timing | Lưu từ điển cách đọc tại `readings.yaml` |
| `docs/` | Tài liệu thiết kế, kịch bản mẫu, hướng dẫn Blender/VRoid, prompt & nghiệm thu | |
| `tools/` | Script bảo trì/đồng bộ (`import_repos.py`, `media_gen/`) | |

> **Dữ liệu ngoài git & Junction:** Ảnh, video, audio nặng được `.gitignore` chặn commit. Trên máy mới dùng `hub\izumi.cmd data seed --from <thư mục>` rồi `hub\izumi.cmd link` để tạo các Junction (`public/backgrounds`, `public/illustrations`, `public/video`, `public/izumi-vn`, `public/izumi-thumbs`, `public/hana-thumbs`, `public/scenes`...).

---

## 2. Quy chuẩn thương hiệu & Chính sách media

- **Bảng màu xanh biển nhạt IMEJI (`DESIGN.md` & `theme.tsx`):**
  - Xanh biển nhạt/nền: `#eff6ff` (`pinkSoft`), `#dbeafe` (`sky`), `#bfdbfe` (`pink`), `#f8fafc` (`cream`).
  - Xanh biển nhấn & chữ tiêu đề: `#60a5fa` (`rose`), `#2e92d6` (`brand_intro.py`), `#1d4ed8` (`navySoft`), `#1e3a8a` (`navy`), `#0f172a` (`ink`).
  - Phụ trợ ngữ nghĩa: `#d0fae5`/`#1f8a4c` (đúng/OK), `#fef3c6`/`#ffd230` (vàng nổi bật/phụ đề), `#e6353b` (lỗi/NG). **Đã bỏ chủ đề sakura hồng/tím.**
- **Chữ hiển thị:** Nội dung/phụ đề dùng **Be Vietnam Pro** (+ Noto Sans CJK JP); tiêu đề cảnh/intro dùng **Noto Serif JP**. Mọi chữ Hán bắt buộc gắn furigana theo cú pháp `漢字{かんじ}`.
- **Giọng đọc:** Bắt buộc dùng **AivisSpeech** (`engine="aivis"`), không dùng VOICEVOX.
  - `[1]` Cô Izumi (`1431611904`) · `[2]` Fumi (`606865152`) · `[3]` Hana (`1325133120`).
- **Nhạc nền (BGM) & SFX:**
  - BGM chính thức dùng **Google Lyria** (`apps/opencut/assets/audio/bgm/lyria_*.mp3`).
  - **IMEJI v2 (`8002`) chỉ dùng sinh ảnh SD và Sound Effect (SFX), không dùng tạo BGM.**
- **Nhận diện kênh (`brand_intro.py`):** Mọi video dài đều tự động ghép **Intro logo `泉 IZUMI project` 6 giây** ở đầu (BGM giữ im lặng trong 6s đầu rồi fade-in mượt) và **logo góc trên trái** xuyên suốt video.

---

## 3. Quy trình làm Video Bài giảng chuẩn (Luật 3 Cổng & Tách vai)

Quy trình **duy nhất** được quy định tại `apps/opencut/.agent/rules/video-pipeline.md`. Không tạo pipeline khác hoặc render vòng qua `pipeline/4_build.py`.

### Hai vai độc lập (không gộp)
1. **Director (Bước 0 → 2b, và Bước 5):** Lên ý tưởng, soạn kịch bản sư phạm, tạo storyboard, sinh asset phụ trợ, đối chiếu sau dựng.
2. **Coder (Bước 3 → 4):** Chỉ đọc `storyboard.json`, `<ten>.script.vi.txt`, `build/filtered_api_docs.md` (bị `hook_guard.py` chặn đọc `y-tuong.md`, `doi-chieu.md`, `KICH-BAN-Y-TUONG-VIDEO.md`); viết `make_visuals.py` từ `scripts/vislib/` và chạy dựng video.

### 6 bước thực hiện từ đầu đến cuối

| Bước | Vai | Lệnh / Việc cần làm | Cổng kiểm soát |
| :--- | :--- | :--- | :--- |
| **0** | Director | `python pipeline/status.py lessons/<ten> --init`, đọc `docs/KICH-BAN-Y-TUONG-VIDEO.md`, viết `lessons/<ten>/y-tuong.md` | **Người dùng duyệt `y-tuong.md`** |
| **1** | Director | `python pipeline/1_get_brief.py lessons/<ten>` (sinh `build/brief.md` + `build/filtered_api_docs.md`) | — |
| **2** | Director | Viết `<ten>.script.vi.txt` + `storyboard.json`; chạy `python pipeline/2_gate_director.py lessons/<ten>/storyboard.json` | **`exit 0` + Người dùng duyệt kịch bản** |
| **2b** | Director | `python pipeline/2b_gen_assets.py lessons/<ten>` (nếu `storyboard.json` có `image_prompt`/`image_prompts`/`sfx_prompts`) → ghi `build/imeji_assets.json` | `build/imeji_assets.json` |
| **3** | Coder | Viết `make_visuals.py` (`from scripts.vislib import *`) + tùy chọn `blender_shots/*.json`; chạy `python pipeline/3_gate_coder.py lessons/<ten>/make_visuals.py` | **`exit 0`** |
| **4a** | Coder | `python pipeline/4_build.py lessons/<ten> --stage preview` (chạy TTS, cắt cảnh, DOM audit, ảnh tĩnh; kiểm `qc.engine.ok` & `readings.yaml`) | Preview sạch, 0 lỗi DOM |
| **4b** | Coder | `python pipeline/4_build.py lessons/<ten>` (dựng shot Blender nếu có, render 16:9 & 9:16, mix BGM Lyria + SFX, ghép brand intro 6s + logo góc, QC, Thumbnail, Short) | **QC đạt chuẩn** |
| **5** | Director | Viết `doi-chieu.md` (mỗi điểm lệch là lỗ hổng kịch bản → vá `storyboard.json`), ghi `README.md` | Chờ duyệt đăng YouTube |

### Định hướng theo 3 giáo trình (`docs/KICH-BAN-Y-TUONG-VIDEO.md`)
- **Minna no Nihongo (N5/N4):** Mục tiêu `> 480s` (`>= 100` dòng nói): Intro → Mở bài 2 câu → 8–12 từ vựng (`bubble`) → Ngữ pháp 4 nhịp theo **10 nguyên tắc sư phạm** (Tình huống & bản chất trước công thức → Chốt bảng đen `chalkboard` + highlight `[[...]]` → `drills` `attach` + bình luận hài hước → `drills` `quiz` 5s) → Hội thoại mẫu 8–10 lượt (`dialogue`) → Trắc nghiệm 3 câu (`practice`) → Văn hóa & Thử thách mở → Outro.
- **TRY! N2:** `15–20 phút`, đi thẳng vào ngữ cảnh với **3 tình huống/mẫu**, thẻ từ vựng `danmaku` 3s, dùng `compare` phân biệt mẫu dễ nhầm.
- **Tiếng Nhật thương mại (`ビジネス日本語`):** `> 510s`, mở bằng **Drama công sở** (Hana lỗi → Fumi chặn → Izumi chốt), `EmailWindow` (`template: "email"`) zoom/glow từng vùng `focus` + thẻ `callout` (`❌ NG` vs `⭕ OK!`), dùng mẫu thumbnail riêng `BusinessThumbnail.tsx` (`thumbnails/biz/ch<N>.webp`).

---

## 4. Chức năng đầy đủ theo từng phân hệ

### A. Hub Điều khiển Trung tâm (`hub/` — `http://127.0.0.1:8700`)
- **Khởi động nhanh:** `start-izumi.cmd` ở gốc repo bật dịch vụ và mở Dashboard.
- **CLI chính (`hub\izumi.cmd`):**
  - `up` / `down` / `restart <dv>` / `status` / `logs <dv> -f`: bật/tắt dịch vụ đúng thứ tự phụ thuộc.
  - `doctor` / `contracts` / `link` / `capacity`: kiểm tra môi trường, độ lệch danh mục lệnh (`28+ khớp, 0 lệch`), tạo lại Junction, đo dung lượng.
  - `commands [-q <từ>]` & `call <lệnh> [tham số]`: tra cứu và gọi thống nhất **90+ lệnh** từ OpenAPI (textts, IMEJI v1/v2), MCP (opencut) và CLI (`izumi.commands.json`).
  - `lessons report|archive|restore`: dọn dẹp thư mục `lessons/` vào kho lưu trữ an toàn.
- **Dashboard Web (`dashboard.html`):** Thanh tìm kiếm Hero & Command Palette (`Ctrl+K`), Quick Tool Tiles, Command Runner, quản lý `lessons/`, **tab Tài sản** (duyệt ảnh theo thư mục, Lightbox, xóa file, duyệt QC IMEJI DB) và bảng Hệ thống.

### B. Thư viện Visual OpenCut (`apps/opencut/scripts/vislib/` & Remotion `apps/intro/`)
- **10 Template cảnh:** `title`, `grammar`, `compare`, `chart` (`bar`/`donut`), `dialogue` (tự phân trang 2–5 dòng), `email` (`EmailWindow` + `focus` + `callout`), `image`, `practice` (trắc nghiệm + đếm ngược + giải thích), `examples`, `vn` (+ `keyword`).
- **Hệ thống bảng (`boards.py`):** `cards` (tối đa 6 thẻ), `doc` (tài liệu đánh dấu), `chalkboard`, `kaiwa`, `drills` (`attach`/`quiz`), `chalk` (`line_cut`).
- **Tự động hóa & Bảo vệ (`timelock.py`, `layout_solver.py`, `enrichment.py`, `guardrails.py`, `DomAudit.tsx`):**
  - `timelock.py`: căn thời điểm từng dòng thoại/từ theo âm thanh AivisSpeech thực tế.
  - `LayoutSolver`: tự tính cỡ chữ, xuống dòng an toàn, tách email dài cho cả `16:9` và `9:16`.
  - `enrichment.py`: tự gắn nền khớp outfit (`bg_for_outfit`), `dust_particles`/`progress_pill` và SFX (`whoosh`, `pop`, `ting`, `chalk`) theo nhịp.
  - `DomAudit.tsx` + `lesson_qc.py`: kiểm tra trực tiếp cỡ chữ nhỏ nhất, phụ đề đè bảng, chữ che mặt nhân vật, vùng trống thừa, và chất lượng Whisper/audio/video sau render.
- **Kho Presets phong phú (`presets.py` & `CATALOG.md`):**
  - **Nhân vật:** 14 bộ `OUTFITS` Izumi (`izumi-vn/*`), bộ cast Fumi & Hana (`fumi-vn/*`, `hana-vn/*`), 7 ảnh `THUMBS` bust-up độ phân giải cao.
  - **Nền (`BG`):** 23 ảnh nền tĩnh (`OFFICE`, `CLASS`, `CAFE_BG`, `CLINIC`, `STATION_BG`...) + **10 video B-roll & Ambient Loop** đủ `16x9` và `9x16` (`CAFE`, `STATION`, `SAKURA_WALK`, `CLINIC_WAIT`, `TICKET_GATE`, `SUPERMARKET`, `OFFICE_TYPING`, `MATSURI_SUNSET`, `GRADIENT_SOFT`, `CLASSROOM_SUN`).
  - **Mockups (`MOCKUPS`):** 9 mockup UI/vật dụng Nhật đã cắt nền sạch & xóa watermark (`browser`, `receipt_konbini`, `menu_paper`, `email_app`, `ic_card`, `station_board`, `menu_wood`, `shinkansen_ticket`, `smartphone_desk`).
  - **Hiệu ứng phủ (`OVERLAY` — 13 loại):** `dust_particles`, `progress_pill`, hiệu ứng điện ảnh/anime chuyển từ bộ `styles/genshin_*` (`cinema_letterbox`, `white_flash`, `god_ray`, `luminous_ribbon`, `speedlines`, `impact_flash`, `camera_viewfinder`) và texture/ánh sáng (`bokeh_warm`, `magical_transition`, `grid_notebook`, `washi_paper`).
  - **Sticker Lottie (`ACCENT` — 34 loại xanh biển nhạt, `60 fps`):** Đủ bộ cơ bản (`check`, `cross`, `star`), cảm xúc VN (`badge_aha`, `badge_angry`, `badge_exclaim`, `badge_question`, `badge_sparkle`, `badge_sweat`, `badge_thinking`, `badge_heart`, `badge_shy`, `badge_sigh`, `speech_typing`), chú thích bảng (`arrow_handdrawn`, `arrow_handdrawn_blue`, `circle_highlight`, `circle_highlight_blue`, `underline_draw`, `underline_draw_blue`, `stamp_ok`, `stamp_ng`, `swap_arrows`), quiz/nghe/Shorts (`audio_wave`, `confetti_burst`, `tap_hand`, `timer_ring`, `countdown_5s`, `mic_speak`, `crown_perfect`, `swipe_up`), phủ nền & CTA (`water_ripple_loop`, `sparkle_ambient_loop`, `subscribe_cta_vi`) — tự động căn vùng an toàn cho cả `16:9` và `9:16` (`Accent.tsx`).
  - **Âm thanh (`SFX_KINDS` — 11 loại):** 5 SFX cơ bản + 6 SFX điện ảnh (`camera_shutter`, `sub_bass_drop`, `ui_window_snap`, `anime_speed_whoosh`, `ethereal_swell`, `impact_flash_hit`).
- **Hàng đợi & Xuất bản (`lesson_jobs.py`, `publish_youtube.py`):** Chạy cổng `8790` quản lý lịch dựng/đăng, tự chèn YouTube chapters từ `markers.json`, bắt buộc qua bước duyệt thủ công trước khi publish.

### C. Dịch vụ Giọng đọc (`services/textts/` — `8000`) & Tài sản (`services/imeji/` — `8001`, `8002`)
- **textts (`8000`):** Nạp kịch bản `.script.vi.txt`, gọi AivisSpeech (`10101`), xuất file `.wav`, `.srt`, timeline từng câu/từ, tự động học cách đọc mới vào `readings.yaml`.
- **IMEJI v1 (`8001`):** Lưu trữ, phân loại, duyệt QC, quản lý ngân sách/catalog nhân vật & bối cảnh.
- **IMEJI v2 (`8002`):** Sinh ảnh minh họa (SD local 0đ) và tạo SFX (`dsp_synth`) trực tiếp từ `storyboard.json` qua `2b_gen_assets.py` hoặc MCP.

### D. Mở rộng 2.5D/3D (`packages/izumi_blender/`)
- Render cảnh 2.5D/3D tốc độ cao (~`0.107 s/khung` 1080p EEVEE) từ file mô tả `lessons/<ten>/blender_shots/<shot>.json` khi chạy `4_build.py`.
- Hỗ trợ 6 preset góc quay (`dolly_in`, `low_angle`, `top_down`, `dutch_tilt`, `whip_pan`, `dolly_zoom`), `motion_blur`, 7 model `.glb` (`bento_box`, `ic_card`, `lantern_chochin`, `ramen_bowl`, `smartphone`, `study_desk`, `torii_mini`), 9 preset ánh sáng và 6 loại hạt (`sakura`, `dust`, `rain`, `snow`, `sparkle`, `confetti`).

---

## 5. Bảng lệnh hay dùng hàng ngày

```powershell
# 1. Bật toàn bộ hệ thống & kiểm tra sức khỏe
.\start-izumi.cmd
.\hub\izumi.cmd doctor
.\hub\izumi.cmd contracts

# 2. Quy trình dựng một bài giảng mới (từ thư mục apps/opencut)
python pipeline/status.py lessons/<ten> --init
python pipeline/1_get_brief.py lessons/<ten>
python pipeline/2_gate_director.py lessons/<ten>/storyboard.json
python pipeline/2b_gen_assets.py lessons/<ten>
python pipeline/3_gate_coder.py lessons/<ten>/make_visuals.py
python pipeline/4_build.py lessons/<ten> --stage preview
python pipeline/4_build.py lessons/<ten>

# 3. Kiểm tra nhanh thành phần & bộ test
python -m scripts.vislib check lessons/<ten>
python -m unittest scripts/test_vislib.py
bun --cwd apps/intro test
```
