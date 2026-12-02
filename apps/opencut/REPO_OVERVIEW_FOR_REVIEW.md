# OpenCut IMEJI — Tài Liệu Tổng Quan Hệ Thống (Phục Vụ Review & Định Hướng Phát Triển)

> **Mục đích tài liệu:** Cung cấp bức tranh toàn diện về kiến trúc, toàn bộ tính năng đã triển khai, quy trình vận hành, hạ tầng kiểm thử, trạng thái hiện tại và các điểm kỹ thuật cần đánh giá để người review có thể nhận xét chất lượng repo và đề xuất hướng phát triển tiếp theo.

---

## 1. Định vị & Triết lý thiết kế

**OpenCut IMEJI** là một **xưởng sản xuất video bài giảng tiếng Nhật tự động (Headless Video Factory)** — **không phải** phần mềm biên tập video GUI.
*(Các thành phần GUI/Editor cũ như `apps/desktop`, `apps/web`, `apps/api` đã được gỡ bỏ khỏi nhánh chính để tập trung hoàn toàn vào pipeline tự động).*

* **Đầu vào:** Kịch bản bài giảng (`.script.vi.txt`), câu hỏi từ QBank, hoặc tài liệu Word/PDF (`ingest_source.py`).
* **Đầu ra:** Video bài giảng 16:9 (`1920×1080`), video ngắn Shorts 9:16 (`1080×1920`), Thumbnail (`1280×720` / `1080×1920`), phụ đề `.srt`/`.vtt` (có furigana `<ruby>`), mô tả YouTube, và Character PV song ngữ.
* **Giao diện tương tác:** CLI (`opencut`), MCP Server (`opencut mcp` với 12 tools), Pipeline Python (`scripts/opencut_ptc.py`), Web Dashboard vận hành (`lesson_dashboard.html`), và AI Agent Gatekeepers (`pipeline/`).
* **Nguyên tắc cốt lõi:**
  * **Audio-First & Time-Lock:** Thời lượng cảnh bám theo mốc âm thanh thực tế (`textts` + `AivisSpeech`), không hardcode giây.
  * **Human-in-the-loop (Cổng duyệt an toàn):** AI tự động hóa khâu soạn cảnh, dựng, render, QC; nhưng **bước Publish (YouTube/Facebook)** và **ghi đè cách đọc Kanji** bắt buộc có người duyệt.
  * **Stdlib-first cho `scripts/`:** Giữ các script điều phối lõi trong `scripts/` chỉ dùng thư viện chuẩn Python để giảm phụ thuộc môi trường.

---

## 2. Kiến trúc tổng thể & Bản đồ thư mục

### 2.1. Luồng xử lý End-to-End

```text
[Nguồn: Script / QBank / Word-PDF]
        │
        ▼ (Stage 0: ingest_source.py + Sudachi/MeCab)
[lesson_ir.json + audio_manifest.json]
        │
        ▼ (TTS: textts + AivisSpeech engine)
[Audio .mp3/.wav + .srt + .timeline.json]
        │
        ▼ (Stage 1-3: pipeline/ Gatekeepers + scripts/vislib/)
[storyboard.json] ──► [make_visuals.py] ──► [.visuals.json + .intro/.outro.json]
        │
        ▼ (Stage 4: DOM Audit & Validate)
[lesson.ts check --audit-mode] (0 lỗi tràn khung, safe-zone, glyph)
        │
        ▼ (Stage 5: Render & Cache)
[Remotion (apps/intro) + scene_cache.py] ──► [Video thô]
        │
        ▼ (Mix & Encode: lesson_audio.py + crates/media)
[Auto-Ducking BGM Lyria + SFX + Ink Chalk] ──► [final.mp4 (-16 LUFS, H.264)]
        │
        ▼ (QC: lesson_qc.py)
[Whisper pron + engine + layout + video QC]
   ├── FAIL ──► QUARANTINE (Dashboard / pron_review.py sửa đọc & retry)
   └── PASS ──► [Cổng duyệt người dùng] ──► [publish_youtube.py / publish_facebook.py]
```

### 2.2. Cấu trúc thư mục chính

| Thư mục / File | Công nghệ | Vai trò |
|---|---|---|
| `crates/media`, `crates/project`, `crates/render` | Rust (Edition 2024) | Lõi xử lý media (FFmpeg 8.1.3), mô hình project, phụ đề furigana, render |
| `apps/cli` | Rust (`opencut`) | CLI hợp nhất & MCP Server (12 tools) cho AI Agent |
| `apps/intro` | TypeScript, React 19, Remotion 4.0.540 | Engine dựng hình 2D/Visual Novel, Intro/Outro, Shorts, Thumbnail, Character PV, DOM Audit |
| `scripts/vislib/` | Python (stdlib) | "Nhà kho tổng" API dựng cảnh, Audio-First Time-Lock, Layout Solver, Content Guardrails |
| `pipeline/` | Python | Hệ thống kiểm duyệt 3 cổng cho AI (`1_get_brief`, `2_gate_director`, `3_gate_coder`, `hook_guard`) |
| `scripts/` | Python (stdlib) & HTML | Điều phối PTC, Audio mix/ducking, QC (Whisper/Fugashi), SQLite Job Queue, Dashboard, Publish |
| `tools/media_gen/` | Python | Sinh BGM sạch bản quyền (Gemini Lyria 3.5) và Hook/B-roll (Gemini Omni 1.2 Flash) |
| `style_recipes/` | YAML | Cấu hình nhịp dựng, mật độ chữ, năng lượng hook (`default.yaml`, `fast_kenji_style.yaml`) |
| `assets/` & `brand/` | Audio/Video/SVG | Kho SFX (`whoosh`, `pop`, `click`, `ting`, `chalk.wav`), BGM Lyria, Hook/B-roll, logo OpenCut |
| `lessons/` | Local (git-ignored) | Workspace chứa từng bài giảng, kịch bản, JSON, file render và `jobs.db` |
| `Dockerfile`, `compose.yaml` | Docker | Đóng gói toàn bộ pipeline (FFmpeg từ source + Rust + Node 24 + Bun 1.3.11 + Python + Chromium) |
| `.prototools`, `.moon/` | Proto & Moonrepo | Ghim phiên bản `moon 2.3.3`, `bun 1.3.11`, `rust 1.97.0` |

---

## 3. Chi tiết toàn bộ tính năng theo từng phân hệ

### 3.1. Lõi Media & CLI/MCP Server (Rust)

* **Quản lý FFmpeg ghim phiên bản (`crates/media`):**
  * Tự động tải/build FFmpeg 8.1.3 cố định (`.cache/media/`), hỗ trợ `libopenh264` và `h264_mf` (MediaFoundation trên Windows).
  * Chuẩn hóa âm lượng (Loudness normalization) mặc định **-16 LUFS**, True Peak không vượt quá **-1 dBTP**.
* **Xử lý dự án & Ngôn ngữ (`crates/project`, `crates/render`):**
  * Parse cú pháp furigana `駅{えき}` → xuất thẻ `<ruby>駅<rt>えき</rt></ruby>` cho `.vtt` và text thuần cho `.srt`.
  * Hỗ trợ dịch nghĩa song ngữ (cú pháp ` // `) và **burn-in subtitles** trực tiếp vào khung hình (kèm furigana phía trên, nghĩa Việt phía dưới) cho nền tảng không hỗ trợ WebVTT ruby như YouTube.
  * Tự động gắn Mascot theo cảm xúc từng câu thoại (`mascot.rs`).
* **CLI `opencut` (`apps/cli/src/main.rs`):**
  * Các lệnh chính: `probe`, `frame`, `thumbnails`, `import-textts`, `mascot`, `check`, `render`, `render-batch`, `h264`, `env`, `mcp`.
  * `opencut env` kiểm tra đủ bộ công cụ: `fugashi` + từ điển trong `OPENCUT_TAGGER_PYTHON`, kết nối `textts` (`TEXTTS_URL`), và encoder `h264_mf`.
* **MCP Server (`apps/cli/src/mcp.rs`) — 12 tools:**
  * Media & Project: `probe_media`, `extract_frame`, `generate_thumbnails`, `import_textts`, `set_mascot`, `check_project`, `qc_project`, `render_project`, `render_batch`.
  * Điều phối Job (cố ý **không** có tool tự đăng video): `submit_lesson_job`, `get_job_status`, `list_quarantine`.

### 3.2. Engine Dựng Hình & Hoạt Hình (`apps/intro` — Remotion)

* **Hệ thống Design Tokens IMEJI (`DESIGN.md`, `theme.tsx`):**
  * Chuẩn hóa bảng màu `C` đạt tương phản WCAG AA trên khung `1920×1080` (`navy`, `rose`, `pink`, `sky`, `mint`, `sun`, `ink`, `muted`, `cream`), loại bỏ hex rải rác trong component.
  * Font đóng gói cục bộ không cần internet: **Be Vietnam Pro** (400–800) cho Latin/Việt, **Noto Serif JP** cho tiêu đề, hỗ trợ dấu câu tiếng Nhật không bị mồ côi đầu dòng khi gắn ruby.
* **Các Composition (`Root.tsx`):**
  1. `Intro` (1920×1080): Mở đầu có hook, hỗ trợ nền video (`video_bg`) và Lottie stickers.
  2. `Lesson` (1920×1080) & `LessonShort` (1080×1920): Bài giảng chính với chuyển cảnh `springTiming` và `CameraDrift` (zoom/pan nhẹ cho cảnh tĩnh).
  3. `Short` (1080×1920): Định dạng dọc tối ưu vùng an toàn (`shorts.ts`, tránh 20% đáy và dải phải UI YouTube/TikTok).
  4. `Thumbnail` (1280×720) & `ShortThumbnail` (1080×1920): Sinh ảnh bìa tự động đồng bộ pose mascot và nhãn cấp độ (`N5`–`N1`, `BIZ`).
  5. `CharacterPV` (1920×1080) & `CharacterPVThumb` (1280×720): Trailer giới thiệu nhân vật phong cách Visual Novel Opening (hỗ trợ song ngữ `locale: "vi" | "en"`, silhouette reveal, profile card 5 mục, triple split-screen, cảnh hội ngộ).
  6. `DomAudit` (`DomAudit.tsx`): Composition chuyên dụng chạy kiểm tra DOM thực tế.
* **Các mẫu cảnh & Bảng biểu (`scenes.tsx`, `types.ts`):**
  * **Scene Templates:** `vn` (Visual Novel 1 hoặc 2 nhân vật, người nghe làm mờ bên trái), `dialogue` (hội thoại phân trang 2 câu/trang, avatar lớn), `practice` (quiz trắc nghiệm có đồng hồ đếm ngược 170px, dấu 「正解！」 kèm giải thích), `compare` (so sánh 2 cột A vs B), `email` (`EmailWindow` mô phỏng email công sở), `grammar` (công thức ghép thẻ `+` / `→`), `chart` (biểu đồ cột `bar` / tròn `donut`), `title`, `image`, `keyword`.
  * **Board Styles (lớp bảng trong `vn`):** `cards` (thẻ từ vựng tối đa 6 thẻ, sáng dần theo `atLine`), `document` (`DocumentBoard` tờ văn bản A4 có ô đóng dấu, highlight vàng + số ①② theo tiến trình giảng), `chalkboard` (công thức highlight `[[...]]`), `kaiwa` (cửa sổ trượt 2 dòng cho hội thoại dài), `drills` (luyện tập phản xạ), `danmaku` (thẻ từ vựng cố định góc an toàn hiện 3s).
* **Hệ thống Nhân vật & Lip-Sync:**
  * **Izumi:** 36 tư thế chibi (`public/avatars/izumi/`), cộng thêm **5-layer rig (`IzumiLayered.tsx`)** tách `body`, `eyes` (tự chớp mắt), `eyebrows`, `mouth` (nhép miệng theo `visemes` từ AivisSpeech/mora).
  * **Cast mở rộng (Fumi, Hana):** Nối từ `D:\AI\IMEJI` qua Windows Directory Junction (`public/cast/`, `public/avatars/fumi`, `public/avatars/hana`) với nhiều outfit và biểu cảm.
* **Tích hợp Viết Tay & Bảng Đen (`line_cut` v0.4.1):**
  * Component `InkBlackboard.tsx` tạo vùng bảng đen `#2b3a33` riêng cho cả 16:9 và 9:16 (tránh đè phụ đề/mascot).
  * Hỗ trợ `InkWrite` (chữ viết tay Yomogi/Kaisei Decol), `InkMark` (gạch chân, khoanh tròn, mũi tên, highlight), `InkKanji` (thứ tự nét KanjiVG có furigana), `InkDraw`, và tự động xuất `<name>.ink-events.json` để trộn tiếng phấn `chalk.wav`.
* **Kiểm định DOM & Tối ưu Render:**
  * **DOM Audit (`dom-audit-core.ts`, `scripts/dom-audit.ts`):** Render các frame đại diện trong headless browser để đo bounding box thực tế, phát hiện tràn chữ, đè mascot, vi phạm Safe-Zone trên cả 16:9 và 9:16.
  * **Scene Cache (`scene-cache.ts`):** Băm hash từng segment để tái sử dụng video cảnh không đổi giữa các lần render.

### 3.3. Thư viện Dựng Cảnh "Nhà Kho Tổng" (`scripts/vislib/`)

* Viết bằng **Python thuần (stdlib)**, bắt buộc sử dụng cho mọi bài học mới qua `from scripts.vislib import *`.
* **CLI tích hợp (`python -m scripts.vislib`):** `init <ten>` (tạo khung `make_visuals.py` chuẩn) và `check <path>` (kiểm tra guardrail).
* **Audio-First Time-Lock (`timelock.py`):** Cho phép neo cảnh theo anchor audio (`L.audio.span(...)`, `L.audio.word(...)`) hoặc chỉ số câu gốc (tự ánh xạ qua `splits.json` khi tách câu dài).
* **Layout Solver & Guardrails (`layout_solver.py`, `guardrails.py`):**
  * Tự động kiểm tra giới hạn trước khi ghi JSON: câu JP `<= 48` ký tự, VI `<= 82` ký tự, `cards <= 6` thẻ, `doc <= 16` dòng, `compare <= 3` mục/cột, cấm ký tự lỗi font (`→`, `①②`, Katakana 1-byte) trong `chalk()`.
* **Presets (`presets.py`):** Quản lý 14 bộ trang phục Izumi (`OUTFITS`) với cơ chế `resolve_sprite` fallback thông minh, ánh xạ nền mặc định khớp trang phục (`bg_for_outfit`), 20+ bối cảnh công sở/trường học/đời sống và B-roll video.

### 3.4. Hệ thống Kiểm duyệt 3 Cổng cho AI Agent (`pipeline/`)

Được thiết kế để **khóa chặt quy trình sinh code của AI** (dùng chung cho Claude Code hooks qua `.claude/settings.json` và Antigravity qua `.agent/rules/video-pipeline.md`):

1. **Stage 1 — `1_get_brief.py`:** Sinh `build/brief.md` tóm tắt `project.yaml`, `style_recipe`, lịch sử component ít dùng (tránh lặp nhàm chán) và danh mục API rút gọn. AI bị cấm đọc toàn bộ `vislib` trước bước này.
2. **Stage 2 — `2_gate_director.py`:** Kiểm duyệt `storyboard.json` (đủ 3 lớp `background` + `main_component` + `overlay`, không lặp `main_component` liên tiếp, cấm hardcode `start_s`/`duration_s`). Đạt mới sinh `build/.approved_hash` và `build/filtered_api_docs.md`.
3. **Stage 3 — `3_gate_coder.py`:** Phân tích AST của `make_visuals.py`, chặn đứng việc hardcode mã màu hex `#RRGGBB` hoặc hardcode giây thủ công; kiểm tra import `scripts.vislib` và gọi `L.save(..., strict=True)`.
4. **Hook Guard (`hook_guard.py`):** Chặn AI ghi đè file `make_visuals.py` khi chưa có `.approved_hash` hợp lệ từ Stage 2.

### 3.5. Điều phối Pipeline, Âm thanh, QC, Job Queue & Publish (`scripts/`)

* **Ingest & Style Mining:**
  * `ingest_source.py`: Chuyển đổi tài liệu Word/PDF thành cấu trúc trung gian `lesson_ir.json` + `audio_manifest.json` (hỗ trợ phân tích tiếng Nhật bằng Sudachi/MeCab).
  * `style_miner.py` & `tools/style_extractor.py`: Trích xuất và áp dụng `style_recipes/*.yaml` (nhịp độ `avg_scene_duration_sec`, mật độ SFX, năng lượng BGM).
* **PTC & Scene Generation:**
  * `opencut_ptc.py`: Script tổng hợp chạy toàn bộ luồng bài giảng, tích hợp `ensure_hook_and_broll()`, kiểm tra `check_vislib_submission` (`--strict-vislib`), và hỗ trợ `--scene-cache`.
  * `opencut_scenes.py`: Gọi Claude sinh `SceneSpec` theo `scene_spec.schema.json`, tự động retry tối đa 2 lần nếu sai schema/layout trước khi đẩy vào `QUARANTINE`.
  * `scene_cache.py` & `factory_state.py`: Quản lý cache theo content-hash và trạng thái nhà máy trên SQLite.
* **Âm thanh (`lesson_audio.py`):**
  * Tổng hợp giọng đọc qua `textts` (bắt buộc engine **AivisSpeech**).
  * Tự động trộn BGM từ kho Lyria (`--mood long|shorts`), áp dụng **Sidechain Auto-Ducking** (đo thực tế giảm ~21.8 dB khi có giọng, threshold 0.025, attack 120ms, release 1400ms).
  * Tự động trộn SFX theo sự kiện (`whoosh` chuyển cảnh, `pop` hiện thẻ/accent, `ting` đáp án quiz, `chalk.wav` theo nét vẽ `ink-events`).
* **Kiểm định Chất lượng (`lesson_qc.py`, `homograph_suggest.py`, `pron_review.py`):**
  * `pron`: Dùng **Whisper** độc lập để đối chiếu lại âm thanh TTS nhằm bắt lỗi đọc sai Kanji (tránh tự chấm mình).
  * `engine`: Kiểm tra tỷ lệ khớp furigana với textts.
  * `layout` & `video`: Kiểm tra safe-zone, độ phân giải, codec H.264, loudness (~-16 LUFS, peak < -1 dBTP).
  * `homograph_suggest.py`: Dùng `fugashi` (MeCab/UniDic) gợi ý cách đọc cho các từ đồng hình dị âm (homographs) chưa có furigana để người dạy duyệt.
  * `pron_review.py`: Giao diện/công cụ nghe lại đoạn bị Whisper flag lỗi và nhập override cách đọc cho `textts`.
* **Job Queue & Web Dashboard (`lesson_jobs.py`, `lesson_dashboard.html`):**
  * State machine trên **SQLite (WAL)**: `QUEUED → TTS → SCENES → MIX → RENDER → QC → PUBLISH` (và `QUARANTINE`).
  * Bảo mật: Mặc định bind `127.0.0.1`; nếu bind ra ngoài loopback bắt buộc đặt `LESSON_JOBS_TOKEN` (Bearer token cho mọi request POST).
  * Dashboard hỗ trợ: Lập **Kế hoạch tuần** (preset Thứ 3-5-7 cho Long, Thứ 2-4-6 cho Shorts), tự quét asset từ `izumi-vn/` & `backgrounds/`, xem trước video MP4 (hỗ trợ HTTP `Range`), xử lý `QUARANTINE`, theo dõi Quota YouTube, và nút **Duyệt & Hẹn giờ** đăng bài.
* **Xuất bản (`publish_youtube.py`, `youtube_quota.py`, `publish_facebook.py`):**
  * **Publish Gate:** Từ chối upload nếu job chưa đạt `QC PASSED`.
  * Quản lý Quota YouTube theo ngày giờ Pacific (10.000 units/ngày, ~1.600 units/video), hỗ trợ `waiting_quota` và hẹn giờ `--publish-at`.

### 3.6. Sinh Media Phụ trợ (`tools/media_gen/`)

* Tách riêng khỏi `scripts/` để không phá vỡ quy ước stdlib-only của `scripts/`.
* `gen_bgm.py`: Sinh nhạc nền không lời theo mood bằng **Gemini Lyria 3.5** (`lyria-3.5` cho bài dài, `lyria-3-clip-preview` cho Shorts).
* `gen_broll.py`: Sinh video Hook (4s) & B-roll (6s) tỉ lệ `16:9` và `9:16` qua **Gemini Omni 1.2 Flash**, tự động strip audio bằng `ffmpeg`.

---

## 4. Hạ tầng Kiểm thử (Testing)

Repo duy trì hệ thống unit test và integration test ở cả 2 tầng chính:

* **TypeScript / Remotion (`apps/intro` — `bun test`):**
  * `src/lesson/*.test.ts`: `validate.test.ts`, `validate.ink.test.ts`, `dom-audit.test.ts`, `scene-cache.test.ts`, `shorts.test.ts`, `karaoke.test.ts`, `plan.test.ts`, `practice.test.ts`, `script.test.ts`.
  * `src/pv/pv.test.ts`: Kiểm thử Character PV.
  * `src/poses.test.ts`, `src/visemes.test.ts`, `scripts/speak.test.ts`.
* **Python (`scripts/` — `unittest` / `pytest`):**
  * `test_vislib.py`, `test_vislib_v2_short.py`: Kiểm thử builder, outfits, guardrails, layout solver, CLI `init`/`check`.
  * `test_phase2a.py`, `test_phase2b.py`, `test_phase3.py`, `test_phase4.py`: Kiểm thử các pha của Video Factory (Time-Lock, DOM Audit, Ingest, Style Miner, Scene Cache, Pipeline Gatekeepers).
  * `test_lesson_jobs.py`, `test_lesson_tools.py`, `test_scene_spec.py`, `test_line_cut_ptc.py`, `test_line_qc_cache.py`, `test_homograph_suggest.py`, `test_pron_review.py`.
  * `test_publish_youtube.py`, `test_publish_facebook.py`, `test_publish_slots.py`, `test_youtube_quota.py`.
* **Công cụ đo đạc chuyên biệt:** `bench_encoders.py` (đo PSNR/tốc độ encoder), `measure_ducking.py` (đo độ giảm dB thực tế của auto-ducking), `eval_homographs.py`.

---

## 5. Trạng thái hiện tại & Lộ trình 4 Cổng (`ROADMAP.md`)

Từ ngày 2026-11-20, dự án áp dụng kỷ luật **4 Cổng kiểm định** (không mở tính năng mới đại trà nếu cổng trước chưa đạt số liệu thực tế):

| Cổng | Nội dung chính | Trạng thái |
|---|---|---|
| **Cổng 1: Đóng băng & Khóa an toàn** | Bảo mật token cho `lesson_jobs.py`, kiểm tra môi trường qua `opencut env`, hợp nhất PR về `main` & gắn tag `v1.0-rc1` | Bảo mật & `env` đã xong; **đang chờ người dùng xác nhận merge/tag** |
| **Cổng 2: Đo trên tập bài chuẩn (5–10 bài)** | Đo tỷ lệ `SceneSpec` pass lần 1, hiệu chuẩn `Whisper pron` với tai người dạy (30–50 câu có nhãn để đo False Positive/Negative), kiểm tra `h264_mf` đọc furigana trên điện thoại, đo phút can thiệp thủ công | **Đang mở** (cần người dạy nghe & đánh giá thực tế) |
| **Cổng 3: Tinh chỉnh theo log Cổng 2** | Siết ngân sách ký tự nếu còn tràn, nạp override phát âm đã rà soát, gắn preview Thumbnail cạnh nút Publish | Chờ Cổng 2 |
| **Cổng 4: Mở rộng sản lượng** | Cắt Shorts 9:16 tự động từ bài dài, tự động hóa đóng gói `OPENCUT_TAGGER_PYTHON`, vòng phản hồi CTR/Retention từ YouTube | Chờ Cổng 3 |

*(Song song đó, nhánh vừa hoàn tất PR #51 và PR #52 bổ sung mạnh mẽ cho Video Factory: Character PV song ngữ, `DocumentBoard`, `EmailScene`, `scripts/vislib/`, Pipeline Gatekeepers 3 tầng, Audio-First Time-Lock, Dual-Aspect DOM Audit, Scene Cache và SQLite `factory_state`).*

---

## 6. Các điểm kỹ thuật đáng lưu ý (Gợi ý cho người Review)

Dưới đây là những điểm đặc thù trong repo rất cần góc nhìn phản biện của người review để tối ưu kiến trúc và khả năng bảo trì:

1. **Phụ thuộc cục bộ ngoài repo (Local Junctions & Sibling Repos):**
   * `apps/intro/public/cast/`, `avatars/{fumi,hana}`, `izumi-layers` đang trỏ bằng **Windows Directory Junction** tới `D:\AI\IMEJI`.
   * `apps/intro/node_modules/line_cut` đang trỏ Junction cục bộ tới `D:\AI\LINE_OPEN\line_cut` (vì tag `v0.4.1` chưa push lên GitHub, dù `package.json` ghi `git+ssh://...#v0.4.1`).
   * *Câu hỏi review:* Nên đóng gói các asset/package này qua npm private registry, Git LFS, hay artifact bundle như thế nào để CI/Docker và máy khác chạy không bị đứt gãy?

2. **Độ phức tạp của ma trận Runtime (Rust + Node + Bun + 2 môi trường Python):**
   * Trên Windows, `lesson.ts` (Remotion `selectComposition`) phải chạy bằng **Node** (do lỗi treo headless browser dưới **Bun**), trong khi `render.ts` và test chạy bằng **Bun**.
   * Python chính dùng **stdlib-only** trong `scripts/`, nhưng `fugashi`/UniDic phải tách sang biến môi trường `OPENCUT_TAGGER_PYTHON` (Python 3.10 có wheel), còn `pipeline/` và `tools/` có thể có phụ thuộc riêng.
   * *Câu hỏi review:* Có nên hợp nhất hoàn toàn JS runtime về Node (hoặc Dockerize chuẩn hóa) và quản lý phụ thuộc Python bằng `uv`/`pyproject.toml` thay vì giữ quy ước stdlib-only thủ công không?

3. **Sự chồng chéo giữa hai luồng dựng cảnh (Legacy `opencut_scenes.py` vs New `pipeline/` + `vislib/`):**
   * Hiện tại trong repo tồn tại song song luồng `opencut_scenes.py` (Claude sinh `SceneSpec` JSON trực tiếp) và luồng mới `pipeline/` 3-gate (`storyboard.json` → `make_visuals.py` dùng `scripts/vislib/`).
   * *Câu hỏi review:* Nên hợp nhất hoặc loại bỏ luồng cũ như thế nào để tránh phân mảnh code và giảm chi phí bảo trì test?

4. **Kiến trúc lưu trữ trạng thái (2 SQLite DBs & JSON files):**
   * Có `lessons/_jobs/jobs.db` (`lesson_jobs.py`), `weekly_plans.json`, và `factory_state.py` (`factory_state.sqlite`) + `scene_cache.py`.
   * *Câu hỏi review:* Có nên gộp schema quản lý job, kế hoạch tuần và factory state/cache vào một cơ sở dữ liệu thống nhất không?

5. **Tách biệt trách nhiệm Rust CLI (`apps/cli`) và Python (`scripts/`):**
   * Một số logic nghiệp vụ (như QC, audio mixing, job queue, YouTube upload) nằm ở Python, trong khi `apps/cli` (Rust) vừa làm media engine vừa bọc lại các lệnh gọi sang Python (`qc_project`) hoặc HTTP (`jobs_client.rs`).
   * *Câu hỏi review:* Ranh giới phân chia Rust vs Python hiện tại đã hợp lý chưa, hay nên thu gọn Rust về thuần media/render engine?

6. **Độ tin cậy của QC tự động (`Whisper` vs Tai người):**
   * Như ghi nhận ở `ROADMAP.md` (Bước 4 & Cổng 2), `AivisSpeech` trả độ dài mora = 0 và Whisper `base` có độ lệch nhất định, dẫn đến nguy cơ False Positive khi chặn bài.
   * *Câu hỏi review:* Hướng cải thiện cơ chế QC phát âm (nâng model Whisper, dùng forced alignment khác, hay thiết kế lại ngưỡng `QUARANTINE`) để giảm gánh nặng review thủ công?
