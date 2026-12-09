# Hướng Dẫn Toàn Diện Hệ Thống Izumi Studio (`IZUMI_STUDIO_RUST`)

> **Tài liệu tổng hợp:** Kiến trúc repo, toàn bộ chức năng theo phân hệ, kho tài nguyên và quy trình chuẩn duy nhất để sản xuất video bài giảng tiếng Nhật (`16:9` & YouTube Shorts `9:16`) bằng `izumi.exe`.
>
> **Cập nhật:** 2026-12-09 (sau Chặng 8 Pure-Rust Cutover)

## 1. Tổng quan & Cấu trúc Repo

**Izumi Studio** là xưởng sản xuất video bài giảng tiếng Nhật theo phong cách Visual Novel + bảng giảng hiện đại, hợp nhất lõi điều phối thuần **Rust** (`izumi.exe`) với **Bun workspace** (Remotion `apps/opencut/apps/intro`) và các dịch vụ AI/3D cục bộ.

```text
                       ┌─────────────── izumi-hub (:8700, Rust) ──────────────┐
                       │ Dashboard · GPU Lease · izumi doctor · izumi hub mcp │
                       └──┬───────────┬───────────┬───────────┬──────────────┬┘
                          │           │           │           │              │
AivisSpeech (10101) ◄─ textts (8000)  │     IMEJI v1 (8001)   │   izumi-pipeline (Rust)
(app desktop)         (TTS + SRT)     │     IMEJI v2 (8002)   │   ├─ Remotion (apps/intro)
                                      │     (Ảnh + SFX 0đ)    │   ├─ opencut-render (native)
                                  QBank (8765)                │   ├─ line_cut (nét vẽ phấn)
                                  (App ngoài)         izumi_blender (Blender 4.5 LTS headless)
```

### Bố cục thư mục chính

| Thư mục | Vai trò | Ghi chú |
| :--- | :--- | :--- |
| `crates/` | 9 crate Rust (`izumi-cli`, `izumi-hub`, `izumi-gate`, `izumi-vislib`, `izumi-pipeline`, `izumi-media`, `izumi-db`, `izumi-mcp`, `izumi-sync`) | Đóng gói thành `izumi.exe` duy nhất |
| `apps/izumi-ui/` | Desktop Control Panel (Tauri v2) | Kết nối Hub `:8700`, duyệt TSX, theo dõi job |
| `apps/opencut/` | Xưởng dựng video: `apps/intro/` (Remotion), `crates/opencut-*`, `scripts/vislib/`, `assets/`, `lessons/` | Sửa trực tiếp tại đây |
| `packages/line_cut/` | Thư viện nét viết tay / Kanji trên bảng đen (`InkBlackboard`) | Bun workspace |
| `packages/izumi_blender/` | Dựng shot 2.5D/3D headless bằng Blender 4.5 LTS portable | Props `.glb`, preset góc quay, `motion_blur`, hạt môi trường |
| `services/imeji/` | Quản lý tài sản (`v1: 8001`) + sinh ảnh SD & SFX local 0 đồng (`v2: 8002`) | File media nặng nằm ngoài git, nối qua Junction |
| `services/textts/` | Tổng hợp giọng đọc tiếng Nhật (`8000`) qua AivisSpeech (`10101`), xuất `SRT` & mora timing | Lưu từ điển cách đọc tại `readings.yaml` |
| `docs/` | Kiến trúc, lộ trình Rust, hướng dẫn vận hành, sổ tay Chặng 8 (`docs/archive/` lưu tài liệu lịch sử) | |
| `tools/` | Script kiểm tra kiến trúc, đồng bộ `CLAUDE.md`/`AGENTS.md`, kiểm golden parity | |

## 2. Quy chuẩn thương hiệu & Chính sách media

* **Bảng màu xanh biển nhạt IMEJI (`DESIGN.md` & `theme.tsx`):**
  * Xanh biển nhạt/nền: `#eff6ff` (`pinkSoft`), `#dbeafe` (`sky`), `#bfdbfe` (`pink`), `#f8fafc` (`cream`).
  * Xanh biển nhấn & chữ tiêu đề: `#60a5fa` (`rose`), `#2e92d6` (brand), `#1d4ed8` (`navySoft`), `#1e3a8a` (`navy`), `#0f172a` (`ink`).
  * Phụ trợ ngữ nghĩa: `#d0fae5`/`#1f8a4c` (đúng/OK), `#fef3c6`/`#ffd230` (vàng nổi bật/phụ đề), `#e6353b` (lỗi/NG). **Đã bỏ chủ đề sakura hồng/tím.**
* **Chữ hiển thị:** Nội dung/phụ đề dùng **Be Vietnam Pro** (+ Noto Sans CJK JP); tiêu đề cảnh/intro dùng **Noto Serif JP**. Mọi chữ Hán bắt buộc gắn furigana theo cú pháp `漢字{かんじ}`.
* **Giọng đọc:** Bắt buộc dùng **AivisSpeech** (`engine="aivis"`), không dùng VOICEVOX.
  * `[1]` Cô Izumi (`1431611904`) · `[2]` Fumi (`606865152`) · `[3]` Hana (`1325133120`).
* **Nhạc nền (BGM) & SFX:**
  * BGM chính thức dùng **Google Lyria** (`apps/opencut/assets/audio/bgm/lyria_*.mp3`).
  * **IMEJI v2 (`8002`) chỉ dùng sinh ảnh SD và Sound Effect (SFX), không dùng tạo BGM.**
* **Nhận diện kênh (`izumi-media::brand`):** Mọi video dài đều tự động ghép **Intro logo `泉 IZUMI project` 6 giây** ở đầu (BGM giữ im lặng trong 6s đầu rồi fade-in mượt) và **logo góc trên trái** xuyên suốt video.

## 3. Quy trình làm Video Bài giảng chuẩn (Luật 3 Cổng & Tách vai)

Quy trình **duy nhất** được quy định tại `apps/opencut/.agent/rules/video-pipeline.md`. Không tạo pipeline khác hoặc render vòng qua `izumi pipeline build`.

### Hai vai độc lập (không gộp)

1. **Director (Bước 0 → 2b, và Bước 5):** Lên ý tưởng, soạn kịch bản sư phạm, tạo storyboard, sinh asset phụ trợ, đối chiếu sau dựng.
2. **Coder (Bước 3 → 4):** Chỉ đọc `storyboard.json`, `<ten>.script.vi.txt`, `build/filtered_api_docs.md` (bị `hook_guard.py` chặn đọc `y-tuong.md`, `doi-chieu.md`, `KICH-BAN-Y-TUONG-VIDEO.md`); viết `visuals.toml` (ưu tiên) hoặc `make_visuals.py` và chạy dựng video.

### 6 bước thực hiện từ đầu đến cuối

| Bước | Vai | Lệnh / Việc cần làm | Cổng kiểm soát |
| :--- | :--- | :--- | :--- |
| **0** | Director | `python apps/opencut/pipeline/status.py apps/opencut/lessons/<ten> --init`, đọc `docs/KICH-BAN-Y-TUONG-VIDEO.md`, viết `y-tuong.md` | **Người dùng duyệt `y-tuong.md`** |
| **1** | Director | `python apps/opencut/pipeline/1_get_brief.py apps/opencut/lessons/<ten>` (sinh `build/brief.md` + `build/filtered_api_docs.md`) | — |
| **2** | Director | Viết `<ten>.script.vi.txt` + `storyboard.json`; chạy `izumi gate director apps/opencut/lessons/<ten>` | **`exit 0` + Người dùng duyệt kịch bản** |
| **2b** | Director | `izumi pipeline assets2b apps/opencut/lessons/<ten>` (nếu `storyboard.json` có `image_prompt`/`image_prompts`/`sfx_prompts`) → ghi `build/imeji_assets.json` | `build/imeji_assets.json` |
| **3** | Coder | Viết `visuals.toml` (hoặc `make_visuals.py`) + tùy chọn `custom_scenes/*.tsx`, `blender_shots/*.json`; chạy `izumi gate coder apps/opencut/lessons/<ten>` và duyệt TSX qua `izumi gate approve-tsx apps/opencut/lessons/<ten> --yes` | **`exit 0` + duyệt TSX** |
| **4a** | Coder | `izumi pipeline build apps/opencut/lessons/<ten> --stage preview` → chạy `izumi gate score apps/opencut/lessons/<ten>` | Preview sạch, 0 lỗi DOM, Critic PASS |
| **4b** | Coder | `izumi pipeline build apps/opencut/lessons/<ten> --stage all` (dựng shot Blender nếu có, render 16:9 & 9:16 bằng `opencut-render` native, mix BGM Lyria + SFX, ghép brand intro 6s + logo góc, QC, Thumbnail, Short) | **QC đạt chuẩn** |
| **5** | Director | `izumi diag export apps/opencut/lessons/<ten>`, viết `doi-chieu.md`, cập nhật bảng nghiệm thu bằng `izumi gate handover` | Chờ duyệt đăng YouTube |

### Định hướng theo 3 giáo trình (`docs/KICH-BAN-Y-TUONG-VIDEO.md`)

* **Minna no Nihongo (N5/N4):** Mục tiêu `> 480s` (`>= 100` dòng nói): Intro → Mở bài 2 câu → 8–12 từ vựng (`bubble`) → Ngữ pháp 4 nhịp theo **10 nguyên tắc sư phạm** → Hội thoại mẫu 8–10 lượt (`dialogue`) → Trắc nghiệm 3 câu (`practice`) → Văn hóa & Thử thách mở → Outro.
* **TRY! N2:** `15–20 phút`, đi thẳng vào ngữ cảnh với **3 tình huống/mẫu**, thẻ từ vựng `danmaku` 3s, dùng `compare` phân biệt mẫu dễ nhầm.
* **Tiếng Nhật thương mại (`ビジネス日本語`):** `> 510s`, mở bằng **Drama công sở** (Hana lỗi → Fumi chặn → Izumi chốt), `EmailWindow` (`template: "email"`) zoom/glow từng vùng `focus` + thẻ `callout` (`❌ NG` vs `⭕ OK!`), dùng mẫu thumbnail riêng `BusinessThumbnail.tsx` (`thumbnails/biz/ch<N>.webp`).

## 4. Chức năng đầy đủ theo từng phân hệ

### A. Hub Điều khiển Trung tâm (`izumi-hub` — `http://127.0.0.1:8700`)

* **Khởi động nhanh:** `.\start-izumi.cmd` ở gốc repo (gọi `izumi.exe hub dashboard --up --open`).
* **CLI chính (`izumi hub`):**
  * `izumi hub up` / `izumi hub start` / `izumi hub down` / `izumi hub status` / `izumi hub logs <dv>`: bật/tắt dịch vụ và quản lý GPU Lease.
  * `izumi doctor` / `izumi hub contracts` / `izumi hub capacity` / `izumi hub repos`: kiểm tra môi trường, hợp đồng lệnh CLI và dung lượng.
  * `izumi hub dashboard --up --open`: bật Hub + dịch vụ nền và mở Dashboard nhúng trong binary Rust.
  * `izumi hub mcp`: chạy MCP server (stdio/JSON-RPC) cho trợ lý AI.

### B. Thư viện Visual (`izumi-vislib` / `apps/opencut/scripts/vislib/` & Remotion `apps/intro/`)

* **10 Template cảnh:** `title`, `grammar`, `compare`, `chart` (`bar`/`donut`), `dialogue`, `email`, `image`, `practice`, `examples`, `vn` (+ `keyword`).
* **Hệ thống bảng (`boards`):** `cards` (tối đa 6 thẻ), `doc`, `chalkboard`, `kaiwa`, `drills` (`attach`/`quiz`), `chalk` (`line_cut`).
* **Tự động hóa & Bảo vệ:** `izumi-vislib` (`timelock`, `layout_solver`, `enrichment`, `guardrails`), `DomAudit.tsx`, `izumi-media` (`qc-video`, `qc-report` kèm `whisper_sidecar.py`), và `izumi-gate` (Rubric + Gemini Blind Critic).
* **Kho Presets (`presets.py` & `CATALOG.md`):** 14 bộ `OUTFITS` Izumi, cast Fumi & Hana, 23 ảnh nền tĩnh + 10 video B-roll/Ambient Loop, 9 `MOCKUPS`, 12 `OVERLAY`, 34 `ACCENT` Lottie xanh biển nhạt `60 fps`, 11 `SFX_KINDS`.

### C. Dịch vụ Giọng đọc (`services/textts/` — `8000`) & Tài sản (`services/imeji/` — `8001`, `8002`)

* **textts (`8000`):** Nạp kịch bản `.script.vi.txt`, gọi AivisSpeech (`10101`), xuất file `.wav`, `.srt`, timeline từng câu/từ, tự động học cách đọc mới vào `readings.yaml`.
* **IMEJI v1 (`8001`):** Lưu trữ, phân loại, duyệt QC, quản lý ngân sách/catalog nhân vật & bối cảnh.
* **IMEJI v2 (`8002`):** Sinh ảnh minh họa (SD local 0đ) và tạo SFX (`dsp_synth`) trực tiếp từ `storyboard.json` qua `izumi pipeline assets2b` hoặc MCP.

### D. Mở rộng 2.5D/3D (`packages/izumi_blender/`)

* Render cảnh 2.5D/3D tốc độ cao (~`0.107 s/khung` 1080p EEVEE) từ `lessons/<ten>/blender_shots/<shot>.json` qua `izumi pipeline blender-shots` hoặc bước tự động trong `izumi pipeline build`.
* Hỗ trợ 6 preset góc quay (`dolly_in`, `low_angle`, `top_down`, `dutch_tilt`, `whip_pan`, `dolly_zoom`), `motion_blur`, 7 model `.glb`, 9 preset ánh sáng và 6 loại hạt.

## 5. Bảng lệnh hay dùng hàng ngày

```powershell
# 1. Build release binary (bắt buộc kèm native-render để ghép MP4 trong tiến trình)
cargo build --release -p izumi-cli --features native-render

# 2. Bật toàn bộ hệ thống & kiểm tra sức khỏe
.\start-izumi.cmd
.\target\release\izumi.exe doctor
.\target\release\izumi.exe hub contracts

# 3. Quy trình dựng một bài giảng mới (từ gốc repo)
python apps/opencut/pipeline/status.py apps/opencut/lessons/<ten> --init
python apps/opencut/pipeline/1_get_brief.py apps/opencut/lessons/<ten>
izumi gate all apps/opencut/lessons/<ten>
izumi gate approve-tsx apps/opencut/lessons/<ten> --yes
izumi pipeline assets2b apps/opencut/lessons/<ten>
izumi pipeline build apps/opencut/lessons/<ten> --stage preview
izumi gate score apps/opencut/lessons/<ten>
izumi pipeline build apps/opencut/lessons/<ten> --stage all
izumi diag export apps/opencut/lessons/<ten>

# 4. Kiểm tra nhanh thành phần & bộ test
izumi vislib validate apps/opencut/lessons/<ten>/<ten>.visuals.json
bun --cwd apps/opencut/apps/intro test
```
