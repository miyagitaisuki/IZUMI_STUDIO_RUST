# izumi-studio

Repo gộp của xưởng video bài giảng tiếng Nhật: OpenCut, line_cut, IMEJI, textts và hub Izumi trong một
repo, giữ nguyên lịch sử git của từng repo cũ.

Remote: [miyagitaisuki/IMEJI_STUDIO](https://github.com/miyagitaisuki/IMEJI_STUDIO) (riêng tư). Thư mục trên máy: `D:\AI\izumi-studio`.

> **Phiên làm việc (người hoặc AI) đọc file này trước khi bắt đầu.** Sau mỗi thay đổi, ghi vào mục
> [Lịch sử thay đổi](#lịch-sử-thay-đổi).
>
> Kiến trúc (các tầng, luồng video, ai được gọi ai, core/lab): [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Bố cục

| Thư mục | Nguồn (repo cũ) | Vai trò |
|---|---|---|
| `apps/opencut/` | `D:\AI\OPENCUT` (`miyagitaisuki/Opencut`), **đã chuyển hẳn** | Xưởng dựng video: Rust crates, Remotion `apps/intro`, `scripts/`, `pipeline/`, lesson_jobs (8790) |
| `packages/line_cut/` | `D:\AI\LINE_OPEN\line_cut` | Thư viện nét vẽ tay (Remotion), dùng bởi OpenCut |
| `services/imeji/` | `D:\AI\IMEJI`, **đã chuyển hẳn** | Tài sản hình ảnh/âm thanh: v2 (8002). v1 (8001) **đã ngừng** (chỉ bật khi `IMEJI_V1_ALLOW=1`), xóa hẳn sau một chu kỳ chạy ổn trên RTX 5060 Ti |
| `services/textts/` | `D:\AI\ttts\textts` | Giọng đọc (8000) qua AivisSpeech (10101), GUI Electron |
| `hub/` | `D:\AI\IMEJI_IZUMI` + `D:\AI\LINE_OPEN\hub` | Izumi: dashboard (8700), `izumi up/down/doctor`, MCP gateway, `izumi setup/link/data` (dựng máy). **Đã chuyển hẳn sang repo này** |
| `tools/import_repos.py` | | Nhập/đồng bộ lịch sử từ repo cũ |
| `package.json`, `bunfig.toml`, `bun.lock` | | Bun workspace (P1): `apps/opencut/apps/intro` + `packages/line_cut`, linker `hoisted`, ghim một bản `remotion` 4.0.540, `react` 19.2.0 |

Cài thư viện JS/TS: `bun install` ở gốc repo (hoặc `hub\izumi.cmd setup --deps`). `line_cut` tự build `dist/`
(script `prepare`).

QBank không thuộc Izumi (từ P4): app độc lập, tự chạy ở cổng 8765; bài làm từ câu hỏi QBank đọc qua `QBANK_URL`
khi QBank đang chạy.

## Ảnh và video của IMEJI nằm ngoài git

Khi nhập, mọi file ảnh/video/âm thanh trong `assets/` của IMEJI được lọc khỏi lịch sử (khoảng 460 MB),
chỉ giữ file cấu hình (`.json`). `.gitignore` chặn commit lại. Bản dùng thật nằm ở `services/imeji/assets`
của repo gộp (đã dời từ `D:\AI\IMEJI\assets` khi chuyển hẳn, 2026-11-25); OpenCut thấy qua junction (`hub\izumi.cmd link`).
Máy mới: chép từ ổ khác hoặc máy cũ bằng `hub\izumi.cmd data seed --from <thư mục>` (không ghi đè), rồi `izumi link`.

## Đồng bộ từ repo cũ (trước cutover)

```powershell
python tools/import_repos.py            # mọi repo
python tools/import_repos.py opencut    # một repo
```

Script chỉ đọc repo cũ (`git fast-export` nhánh đã cấu hình trong `REPOS`), viết lại đường dẫn vào thư
mục con, rồi merge vào nhánh hiện tại. Cùng đầu vào cho cùng mã commit, nên chạy lại chỉ thêm commit mới.
Phần **chưa commit** ở repo cũ không được nhập. Tag được đổi tên `<repo>/<tag>` (ví dụ `line_cut/v0.4.1`).

## Lộ trình

| Giai đoạn | Việc |
|---|---|
| **Nhập** (xong) | Nhập 5 repo kèm lịch sử, lọc asset nặng của IMEJI |
| **P0** (xong) | Gộp phần dựng máy của hub cũ (junction, danh sách dữ liệu, `setup.ps1`, kiểm tra khóa) vào Izumi; một cổng 8700 |
| **P1** (xong) | `packages/line_cut` thành bun workspace của OpenCut, bỏ `git+ssh` và junction `node_modules/line_cut` |
| **P2** (xong) | Registry sinh `.mcp.json` (`izumi mcp-config`) và biến môi trường (`izumi env`); kiểm lệch hợp đồng (`izumi contracts`) |
| **P3** (xong) | Giữ junction (`izumi link`); IMEJI v1/v2 giữ 2 cổng, bật/tắt chung; vòng đời `lessons/` (`izumi lessons`); chuyển hẳn OpenCut + IMEJI ([CUTOVER.md](CUTOVER.md), bước 0–6), bỏ 4 thư mục ảnh trùng |
| **P4** (xong) | Danh mục lệnh tự gom từ OpenAPI/MCP của dịch vụ (69 lệnh); `izumi commands`, `izumi call`, `/api/call`; MCP gateway sinh từ danh mục; OpenCut gọi qua `izumi_client`; QBank thành app ngoài ([docs/HOP-NHAT.md](docs/HOP-NHAT.md)) |
| **P5** (đề xuất) | Một cửa 8700 (hub chuyển tiếp; bên trong tiến trình tách nhóm core/gpu/tool, cổng nội bộ ẩn), một MCP `izumi`. **Hoãn** (2026-12-02): làm khi cần truy cập từ máy khác/điện thoại (cần một cổng xác thực chung) |
| **P6** (đề xuất) | Một ứng dụng `IzumiStudio.exe` (cửa sổ quản lý + CLI headless), 2 môi trường `uv` (core, gpu). **Hoãn** (2026-12-02): gộp .exe khi có người thứ hai cần cài; gộp môi trường Python khi textts bỏ được `numpy<2`. 6 SQLite tách theo dịch vụ giữ nguyên (cô lập sự cố), gộp khi có giao dịch phải ghi nhất quán qua 2 DB |
| **P7** (đề xuất) | Một bộ cài `IzumiStudio-Setup.exe` + `izumi models pull` |
| **Nâng cấp vận hành Pha 0–5B** (xong) | Chuỗi bản vá độc lập với P5–P7 (PR #4–#14, 2026-12-02): CI gốc, gộp skill `soan-bai-video`, tách monolith, khóa lạc quan Drive, `izumi doctor`/SQLite `write_tx` (Pha 4A), GPU lease + timeout process-tree + watchdog (Pha 4B), Creative Studio Loop + Aoi Hard Gate + RealESRGAN (Pha 5A), 6 Blender presets + CLI `preset` (Pha 5B) |
| **Sau cutover** (còn lại) | Một tuần chạy ổn thì đổi tên `D:\AI\OPENCUT`, `D:\AI\IMEJI` vào `_frozen`, archive repo GitHub cũ; gộp các `ptc_client` (phiên refactor riêng). Đã dọn địa chỉ/đường dẫn ghi cứng trong code chạy thật (2026-11-28); `izumi contracts` còn 6 file gắn cờ vì docstring và hằng mặc định, giữ có chủ ý, chạy thử một bài, archive repo cũ |

> Lưu ý phân biệt đánh số: `P0–P7` là lộ trình kiến trúc đóng gói (`P5–P7` vẫn ở trạng thái đề xuất); còn `Pha 0–5B` là chuỗi nâng cấp pipeline/hạ tầng vận hành đã merge ngày 2026-12-02.

## Trạng thái nhập

Xem mục Lịch sử thay đổi (nhánh nguồn và commit cuối của mỗi lần nhập).

## Lịch sử thay đổi

Ghi theo ngày, từ mới đến cũ.

### 2026-12-02: cổng 2 kiểm cấu trúc bài: hook, quiz, CTA, `source` (cảnh báo) (commit `58a43e85`)

- `apps/opencut/pipeline/2_gate_director.py`: cảnh có thêm `role` (`hook`/`content`/`quiz`/`recap`/`cta`) và `source` (mã giáo trình `<SÁCH>-<bài>[-<trang/mục>]`, vd `MNN-L12-p3`; sai định dạng thì FAIL). `structure_warnings` (bài từ 4 cảnh) **cảnh báo, chưa chặn**: thiếu cảnh quiz (`role: quiz` hoặc `drills`/`practice`), thiếu CTA, hook ước > 15 s (đếm âm tiết tiếng Việt 4/s và ký tự tiếng Nhật 7/s từ `<ten>.script.vi.txt` theo `anchor`), cảnh kiến thức thiếu `source`.
- `1_get_brief.py` luật 9 hướng dẫn Nagi ghi `role`/`source`. Chuyển sang chặn cứng sau khi Nagi quen (một vài bài).
- Kiểm thử: `apps/opencut/scripts/test_gate2_structure.py` (6 test), đưa vào CI; `test_phase4/5a/5b` OK.

### 2026-12-02: nhật ký duyệt trong `handoff.json` và `upload_pack.ps1 -Check` (commit `0ecd9a7c`)

- `workspace/gemini-drive-pack/drive_handoff.py`: mỗi lần `pull`/`push-fix`/`fail`/`done` ghi thêm một dòng vào `history` (chỉ thêm, không sửa dòng cũ): thời điểm, ai, hành động, trạng thái trước → sau, hash 16 ký tự của `y-tuong.md`/`storyboard.json`/`make_visuals.py`. Lệnh mới `approve <bai> --step y-tuong|kich-ban|video|dang-bai [--note]` ghi lượt duyệt của thầy (không đổi trạng thái), `log <bai>` in nhật ký. `fail` nay nhận `--force` như các lệnh khác.
- `workspace/gemini-drive-pack/pack_check.py` + `upload_pack.ps1 -Check`: so gói trên máy với Drive (md5, không có md5 thì so size): `OK`/`DIFF`/`MISSING`/`UNVERIFIED`, file chỉ có trên Drive là `EXTRA`; exit 1 khi lệch. Bắt được cả thư mục mới chưa từng tải lên (`upload_pack.ps1` chỉ đi vào thư mục đã có trên Drive).
- `apps/opencut/.agent/rules/video-pipeline.md` thêm mục nhật ký duyệt; đã chép vào gói Drive (**cần `upload_pack.ps1 -Update` trên máy thầy**).
- Kiểm thử: `test_drive_handoff.py` 8 test (5 mới), `test_pack_check.py` 1 test (Drive giả lập); `tools/test_architecture.py` OK.

### 2026-12-02: CI chặn client HTTP lẻ trong `apps` (`tools/test_architecture.py`, lớp `NoStrayHttp`) (commit `ea0a85bb`)

- Mọi file trong `apps` tự gọi HTTP (`urllib.request`, `http.client`, `requests`, `httpx`, `aiohttp`) phải có tên trong `HTTP_CLIENTS` kèm lý do (hiện 10 file: đường dự phòng của `call_or`, API ngoài, GPU lease của hub). File nào nhắc tới textts/IMEJI v2 (`TEXTTS_URL`, `IMEJI_V2_URL`, cổng 8000/8002) phải gọi qua `izumi_client.call`/`call_or`; ngoại lệ có tên: `4_build.py` (dỡ VRAM khi hub tắt). Danh sách có mục thừa thì CI cũng nhắc xóa.
- Rà lại: `imeji_v2.py` đã đi qua Izumi từ trước (`_via_izumi`), không cần chuyển. `docs/ARCHITECTURE.md` mục 4 thêm luật này.
- Kiểm thử: `tools/test_architecture.py` 10/10; thử vi phạm (file mới gọi textts thẳng, bỏ một dòng khỏi danh sách) thì đỏ đúng test.

### 2026-12-02: QC video đo được: khung đen + báo cáo `*.qc-video.json` (`lesson_qc.py video`) (commit `a28d80d8`)

- `apps/opencut/scripts/lesson_qc.py video`: thêm kiểm khung đen (`ffmpeg blackdetect`, đen ≥ 0.5 s, độ sáng < 10%; bỏ fade trong 1 s đầu/cuối) bên cạnh các kiểm sẵn có (khung hình, H.264, có tiếng, −16 ±1.5 LUFS, true peak ≤ −1 dBTP). Kết quả đo và pass/fail ghi ra `<video>.qc-video.json` (hoặc `--json`). Không sửa `4_build.py`: bước `qc video` vốn đã gọi lệnh này.
- Kiểm thử: `apps/opencut/scripts/test_lesson_qc_video.py` (2 test, clip tổng hợp bằng ffmpeg), đưa vào job CI có ffmpeg.

### 2026-12-02: LoRA nhân vật Izumi, Nagi, Hana trong IMEJI v2 (preset `char_*`) (commit `a2cda1e0`)

- `services/imeji/config/presets/image_presets.yaml`: thêm `char_izumi`, `char_nagi`, `char_hana` (trigger `*_char`, LoRA 0.85, 28 bước, CFG 6.5, 1024×1024, theo notebook train trên Drive). Izumi, Nagi dùng epoch 4; Hana dùng bản cuối (epoch 8). `config/imeji.yaml`: khóa model `illustrious_xl` (Illustrious-XL v1.1).
- Khóa cache ảnh gồm sha256 của file LoRA (`lora_fingerprints`): train lại cùng tên hay đổi epoch thì sinh mới. Thiếu file LoRA thì sd.cpp báo `PROVIDER_NOT_READY` thay vì vẽ người lạ.
- `services/imeji/README.md` mục "LoRA nhân vật" (file, epoch, Drive id, cách cài); `apps/opencut/DESIGN.md` mục 2.3 và brief (`1_get_brief.py`) hướng dẫn Nagi dùng `style_preset` `char_*` (Fumi chưa có LoRA). Gói Drive: chép `DESIGN.md` vào `01_QUY-TAC/` (**cần chạy `upload_pack.ps1 -Update` trên máy thầy**).
- Kiểm thử: `tests/v2/test_character_loras.py` (6 test), IMEJI 43/43, `test_phase4/5a/5b` OK, `tools/test_architecture.py` OK.

### 2026-12-02: hardening `apps/opencut/pipeline/4_build.py` (GPU lease, `--from-step`, Aoi `num_ctx`, CI) (commit `fd89e7bf`)

- Áp dụng bản vá `4_build-hardening-v2.patch`: gia cố `apps/opencut/pipeline/4_build.py` (dừng ngay khi `409` GPU bận, `try/finally` nhả GPU lease kể cả khi bước lỗi và chỉ nhả sớm khi không render Short, báo rõ `HTTP 401`, `--from-step` luôn chạy `gate coder` trước, chuẩn hóa `num_ctx` Aoi về `4096` khi không hợp lệ), cập nhật `apps/opencut/.agent/rules/video-pipeline.md` và đồng bộ `workspace/gemini-drive-pack/01_QUY-TAC/video-pipeline.md` lên Drive.
- Thêm bộ kiểm thử `apps/opencut/scripts/test_4_build_hardening.py` (8 test) và đưa vào `.github/workflows/ci.yml`. Kiểm thử: `test_4_build_hardening.py` + `test_phase4b.py` + `test_phase5a.py` 17/17 OK, `tools/test_architecture.py` (`DrivePackInSync`) 7/7 OK.

### 2026-12-02: Command Runner sinh Form trực quan tự động từ `input_schema` (`hub/izumi/dashboard.html`) (`a9935c73`, PR #29)

- Nâng cấp tab **Command Runner** trong `hub/izumi/dashboard.html`: tự động đọc `input_schema` của từng lệnh (hỗ trợ `string`, `textarea` cho `prompt`/`text`/`script`, `enum` dropdown, `boolean` checkbox, `integer`/`number`, `array`/`object`, và tách nhóm `Tùy chọn nâng cao` khi nhiều tham số) kèm chuyển đổi đồng bộ 2 chiều `Form trực quan` ↔ `JSON thô`.
- Kiểm thử: `tools/test_architecture.py` 7/7 OK; kiểm tra trực quan tại `http://127.0.0.1:8700/` với `imeji_v2.generate_image` (21 tùy chọn + `Prompt *`) và `blender.check` (0 tham số) đều hiển thị sạch, 0 lỗi JS.

### 2026-12-02: nâng cấp `hub/izumi/dashboard.html` lên Stitch v2 (8 tab, thẻ GPU Lease & ngăn chat Aoi) (`1ddc8ad6`, PR #28)

- Áp dụng bản vá `hub-dashboard-v2-stitch.patch` cho `hub/izumi/dashboard.html`: giao diện 8 tab (`Tổng quan & Dịch vụ`, `Dây chuyền bài học`, `Kho tài sản IMEJI`, `Command Runner`, `Trợ lý Aoi (Local)`, `Izumi Doctor`, `Contracts & Sức chứa`, `Git & Môi trường`), thẻ trạng thái GPU Lease live, nút `Bật`/`Tắt`/`Log` dịch vụ và ngăn chat Aoi trượt phải.
- Vá thêm 2 lỗi phát hiện khi kiểm tra trực quan tại `http://127.0.0.1:8700/`: dùng `.view-panel:not(.active) { display: none !important; }` để các tab dùng `.grid` không lộ xuống tab khác và giữ nguyên bố cục 2–3 cột khi mở; Command Runner đọc `c.name || c.id` theo đúng schema `/api/commands`.
- Kiểm thử: `tools/test_architecture.py` 7/7 OK, `hub/tests` đạt, giao diện 8 tab hiển thị sạch không lỗi JS.

### 2026-12-02: `docs/ARCHITECTURE.md` và test kiến trúc trong CI (commit `59951e63`)

- Thêm `docs/ARCHITECTURE.md` (một trang): mục tiêu, các tầng (`hub`, `apps`, `services`, `packages`, `tools`, gói Drive), vai Nagi/Izumi/Aoi/thầy, luồng một video theo `video-pipeline.md`, luật ai được gọi ai, bảng core/beta/lab/deprecated, chỗ đặt file mới. README dẫn link ở đầu.
- Thêm `tools/test_architecture.py` (stdlib, đọc AST, không chạy code) vào CI, 7 test:
  - `hub/`, `tools/`, `packages/izumi_blender/cli.py` chỉ dùng thư viện chuẩn; ngoại lệ có tên `tools/qwen_mcp_server.py` (gói `mcp`), ngoại lệ hết dùng thì test nhắc xóa.
  - `apps/opencut/scripts/` không import thư viện ngoài ở cấp module (thư viện nặng import trong hàm, khai báo trong extras).
  - `services` không import `izumi`; `apps` không import `imeji`/`textts`/`ai_tools`; `apps` chỉ chạm hub qua `izumi_client.py`.
  - Gói Drive `workspace/gemini-drive-pack/` khớp bản gốc, đọc danh sách chép từ `build_pack.ps1` (14 cặp).
  - Đã thử vi phạm từng luật trên bản sao repo: cả 7 trường hợp đều làm test đỏ đúng chỗ.
- `apps/opencut/scripts/brand_intro.py`: `PIL` chuyển vào trong 5 hàm vẽ (chú thích kiểu qua `TYPE_CHECKING`); import được khi chưa cài Pillow, vẽ logo/intro như cũ (chạy thử với font giả lập).
- Sửa câu chữ cho đúng thực tế: `CLAUDE.md` điều 6 (`hub/` và `tools/` stdlib-only, ngoại lệ `qwen_mcp_server.py`, link luật tầng) và `apps/opencut/CLAUDE.md` điều 4 (bỏ "scripts/ chỉ dùng thư viện chuẩn", vốn đã sai: 10 thư viện ngoài được import lười; thay bằng "không import thư viện ngoài ở đầu file").
- Không đổi tên `hub/`, không tách `workspace/`, không chia `tools/` (đã cân nhắc theo góp ý review: tốn nhiều, ít lợi; ranh giới giữ bằng luật + CI).

### 2026-12-02: đồng bộ gói Drive Pha 5C cho Nagi, điền hash `5e8d1af` và bỏ `clipPath` dư ở `StripedIrisWipe`

- Chạy `workspace/gemini-drive-pack/{build_pack.ps1,upload_pack.ps1 -Update}` đồng bộ `presets.py` (4 hằng `OVERLAY.SHUTTER_FLASH`, `EYE_BLINK_REVEAL`, `CHROMATIC_PULSE`, `STRIPED_IRIS_WIPE`) và `CATALOG.md` lên Drive `IZUMI-STUDIO-GEMINI/01_QUY-TAC/`.
- Cập nhật `apps/opencut/apps/intro/src/styles/genshin_citlali/effects.tsx`: `StripedIrisWipe` bỏ `clipPath` khi `radiusPct >= 119.5` (giống `EyeBlinkReveal`) để tránh giữ khung cắt tròn suốt phần còn lại của cảnh.
- Điền bổ sung hash `5e8d1af` cho mục Pha 5C (PR #25) ở `README.md` gốc và `apps/opencut/README.md`.

### 2026-12-02: Pha 5C — đấu nối 4 hiệu ứng style vào `SceneView`, `vislib` và `CATALOG.md`, dọn 11 nhánh cũ và khóa quy tắc README trước khi push/merge (commit `5e8d1af`, PR #25)

- Áp dụng bản vá `phase5c-styles-wiring.patch`: đấu nối 4 style overlays (`SceneView` trong `apps/opencut/apps/intro/src/lesson/scenes.tsx`, `types.ts`, `validate.ts`, `genshin_vodyanitsa/effects.tsx`, `styles/chua-dung.json`) và đồng bộ `apps/opencut/scripts/vislib/{CATALOG.md,effects_menu.py,guardrails.py,presets.py}`.
- Bổ sung vào `CLAUDE.md` (mục 2) quy tắc cố định: mọi PR trước khi push và merge **bắt buộc** cập nhật mục "Lịch sử thay đổi" trong `README.md` gốc (và `apps/opencut/README.md` nếu có thay đổi trong OpenCut).
- Xóa 11 nhánh remote cũ đã hoàn tất/squash vào `main` trên GitHub. Kiểm thử trên Windows: `test_assets.py` 5/5 OK, `bun test` 59 pass / 1 fail có sẵn (`pv.test.ts` thiếu asset PV local), `tsc --noEmit` 0 lỗi trên các file trong git.

### 2026-12-02: quy cách đặt tiêu đề YouTube Option A (tiếng Việt trước) & đồng bộ gói Drive (commit `153db728`, PR #23)

- Áp dụng bản vá `youtube-title-option-a.patch`: chuẩn hóa quy cách tiêu đề YouTube đặt tiếng Việt lên trước trong `apps/opencut/.claude/skills/soan-bai-video/SKILL.md`, cập nhật parser trong `apps/opencut/scripts/opencut_ptc.py` và định dạng caption trong `apps/opencut/scripts/publish_facebook.py` (gỡ tiền tố loạt bài Option A).
- Bổ sung kiểm thử `test_option_a_vietnamese_titles_parse_business_and_try_n2` (`test_publish_youtube.py` 9/9 OK) và `test_facebook_caption_strips_option_a_series_headers` (`test_publish_facebook.py` 12/12 OK), `test_assets.py` 5/5 OK.
- Đồng bộ lại gói Drive cho Nagi qua `workspace/gemini-drive-pack/{build_pack.ps1,upload_pack.ps1}` (`60` file, `663 KB`, `fail=0`; cập nhật `workspace/gemini-drive-pack/01_QUY-TAC/{soan-bai-video/SKILL.md,soan-bai-video/clone-style.md,video-pipeline.md}`).

### 2026-12-02: textts `core.normalize` đọc/ghi UTF-8 trên Windows (commit `9aba11cd`)

- `services/textts/core/normalize.py`: `main()` ép stdin/stdout sang UTF-8. Trên Windows, pipe mặc định dùng cp1252/cp932, mà GUI Electron (`gui/electron/main.cjs`) gọi `python -m core.normalize` không kèm `PYTHONUTF8`, nên nút gợi ý cách đọc có thể báo lỗi mã hóa hoặc ra kana lỗi. Đây là nguyên nhân gốc của lỗi `test_cli_roundtrip_json` trên Windows (commit `5c039407` mới sửa phía test).
- Test `test_cli_is_utf8_even_on_a_non_utf8_console`: giả lập console cp1252 (`PYTHONIOENCODING=cp1252`); đỏ khi chưa sửa, xanh khi đã sửa. textts 187/187.

### 2026-12-02: kiểm trên Windows thật, dọn import thừa, sửa đóng gói textts (commit `5c039407`)

- Kiểm Windows: `izumi doctor` 45 ổn · 10 cảnh báo · 0 lỗi; `izumi call textts.levels` và `textts.get_readings` qua Izumi tự bật textts (8000) và trả đúng. **Chưa thử** đăng Facebook kèm `--captions` (hành động đăng thật, chờ thầy duyệt).
- `ruff --select B023`: 12 chỗ (brand_intro, opencut_scenes, vislib/layout_solver) đều là hàm/lambda gọi đồng bộ ngay trong vòng lặp (`_pick_scale` gọi estimator tức thì), không phải bug; không đổi code.
- Xóa 43 import thừa (`ruff --select F401 --fix`, 31 file). Test sau khi xóa: hub 106, textts 186, IMEJI 37, các bộ OpenCut liên quan đạt; `ruff check .` sạch.
- textts: test `test_cli_roundtrip_json` lỗi trên Windows (mã hóa mặc định cp1252) → ép UTF-8 trong test. Thêm `[tool.uv] package = false` vào `pyproject.toml`, chạy lại `uv lock` (chỉ đổi `editable` → `virtual`); CI bỏ `--no-install-project`.
- Hub test chạy được từ gốc repo bằng `python -m unittest discover -s hub/tests -t hub -p "test_*.py"` (CI dùng đúng lệnh này).

### 2026-12-02: textts trong 3 script OpenCut gọi qua `izumi_client`, giữ đường HTTP dự phòng; ghi trạng thái IMEJI v1 và hoãn P5/P6 (commit `f1ce6dbf`)

- `apps/opencut/scripts/izumi_client.py`: thêm `call_or(tên, tham_số, fallback)`, `routable(tên)` và công tắc `IZUMI_CLIENT=off`. Gọi qua danh mục khi đi được (Izumi tự bật textts nếu đang tắt). Đi đường HTTP cũ tới `TEXTTS_URL` khi: không có hub; danh mục chưa có lệnh (textts chưa chạy lần nào nên chưa đọc được OpenAPI: máy mới, CI); hoặc `IZUMI_CLIENT=off` (unit test cô lập, chạy script lẻ không muốn Izumi tự bật dịch vụ). Danh mục chỉ đọc lại một lần cho riêng dịch vụ đó trong mỗi tiến trình. Lệnh đã chạy mà lỗi (ví dụ HTTP 500) thì báo lỗi, **không** gọi lại qua HTTP (tránh sinh hội thoại hai lần); lệnh bị chặn không lách qua HTTP.
- Chuyển các lời gọi textts sang danh mục: `opencut_ptc.py` (`textts.generate_dialogue`, `check_audio`, `preview_script`; kiểm `health` trước khi dựng chỉ chạy khi đi đường HTTP), `lesson_qc.py` (`textts.get_readings`, `add_reading`), `pron_review.py` (`textts.add_reading`). `TEXTTS_URL` lấy theo registry khi chưa đặt biến môi trường. Giữ nguyên: tải file `/files/...`, `opencut_ptc doctor` (thăm dò `TEXTTS_URL`), API ngoài (YouTube, Facebook, Gemini, Anthropic), QBank (app ngoài), AivisSpeech (engine).
- Không gộp `services/imeji/imeji/ptc_client.py` (cụm v1 đã ngừng) và `services/textts/ai_tools/ptc_client.py` (SDK của chính textts, dùng `mcp_server.call_api`, đi qua hub sẽ đảo chiều phụ thuộc).
- Bảng thư mục: IMEJI v1 (8001) ghi là đã ngừng (chỉ bật khi `IMEJI_V1_ALLOW=1`), xóa hẳn sau một chu kỳ chạy ổn trên RTX 5060 Ti; khi xóa thì bỏ luôn `services/imeji/tests/test_ptc_client.py`, các đường v1 trong `opencut_ptc.py` và cổng 8001 trong registry.
- Lộ trình: P5 (một cửa 8700) và P6 (gộp .exe, gộp môi trường Python) **hoãn**, kèm ngưỡng xem lại. 3 môi trường Python (textts cần `numpy<2`) và 6 SQLite tách theo dịch vụ giữ nguyên để cô lập sự cố trên máy đơn.
- Test: `apps/opencut/scripts/test_izumi_client.py` (9 test: đi danh mục, `IZUMI_CLIENT=off`, không hub, danh mục thiếu lệnh, lỗi dịch vụ không gọi lại, lệnh bị chặn, 3 script cho cùng kết quả qua hai đường), đã thêm vào CI.

### 2026-12-02: `_lesson_jobs` bỏ late-binding `_mod()`, import thẳng giữa các module (commit `34369230`)

- `apps/opencut/scripts/_lesson_jobs/`: 315 chỗ `_mod().<tên>` (tra tên qua `sys.modules["lesson_jobs"]` lúc chạy) đổi thành `from _lesson_jobs.<module> import <tên>`. Thứ tự phụ thuộc một chiều, không vòng: `paths`, `errors` → `config` → `store` → `publish` → `runner` → `http_api`; facade `lesson_jobs.py` chỉ còn re-export và `main()`.
- Thêm `_lesson_jobs/paths.py` (nơi duy nhất định nghĩa `FROZEN`, `REPO`, `SCRIPTS`, `LESSONS`, `JOBS_DIR`, `DEFAULT_MASCOT`, `CONFIG_PATH`; trước có 2 bản `CONFIG_PATH`) và `_lesson_jobs/errors.py` (`JobError`, tách khỏi `store` để `config` không import vòng). Đường dẫn đọc qua `paths.REPO`... nên vẫn trỏ server sang thư mục khác được bằng `mock.patch.object(paths, "LESSONS", ...)`.
- Bỏ import thừa chép từ monolith (argparse, hmac, sqlite3... ở mỗi module). Hành vi chạy thật không đổi.
- Test: vá đúng nơi tra tên (`paths.*`, `_lesson_jobs.runner.send_webhook`, `_lesson_jobs.http_api.send_webhook`, `_lesson_jobs.runner.resolve_quota_warn_pct`) thay cho vá facade `lesson_jobs.*` (vá facade giờ không còn tác dụng). Thêm `ModuleWiring`: chặn `_mod()` quay lại và kiểm vá `paths` tới được `Runner`. `test_lesson_jobs` 64/64, `test_publish_{youtube,facebook,slots}` đạt; `ruff check .` sạch.

### 2026-12-02: thêm lint Python (`ruff`) vào CI (commit `8f4d4ce9`)

- `ruff.toml` ở gốc repo + job CI `lint` (`ruff==0.17.6`, `ruff check .`) cho toàn bộ 266 file Python đã track. Chỉ bật luật lỗi chạy thật, không bắt kiểu dáng: `E9` (cú pháp), `F63` (so sánh sai), `F7` (`return`/`break` sai chỗ), `F82` (tên chưa định nghĩa).
- Repo hiện sạch 0 lỗi. Thử trên `_lesson_jobs/{runner,http_api}.py` trước commit `918826b6`: bắt đủ 16 lỗi (14 `NameError` sau đợt tách monolith + `Any`/`Store`), tức lint này chặn được loại lỗi đó mà không cần test.
- Chạy ở máy: `ruff check .` (đọc `ruff.toml`; bỏ qua `.venv`, `node_modules` theo `.gitignore`).

### 2026-12-02: đưa test `textts`, IMEJI và `promo` vào CI (commit `cfd1599b`)

- `.github/workflows/ci.yml`: job mới `services` (uv theo `uv.lock` của từng dịch vụ, Python 3.12, ffmpeg) chạy `services/textts` (186 test) và `services/imeji` (37 test, gồm `tests/v2`); job hub chạy thêm `apps/opencut/promo/test_build.py` (4 test). Trước đây cả ba chưa có trong CI.
- `textts`: 186/186 đạt ngay khi đủ thư viện; không sửa code. `uv sync` mặc định **không cài được** vì `pyproject.toml` để setuptools tự dò package mà thư mục có nhiều package cấp gốc (`gui`, `core`, `ai_tools`, `providers`); CI dùng `--no-install-project` (textts chạy dạng script). Chưa sửa `pyproject.toml`/`uv.lock` (cần `uv lock` lại trên Windows).
- IMEJI: 4 test đọc art thật của Izumi (layer PNG, thư mục outfit, ngoài git; trong git chỉ có `slots.json`). Thêm `services/imeji/tests/conftest.py` với fixture `izumi_base_dir`: máy có art thì dùng art thật như cũ; máy không có thư mục art nào (CI) thì dựng bản thay thế tạm (layer gốc từ `ensure_starter_layers`, outfit giả). Có art một phần thì vẫn dùng art thật, để thiếu art vẫn báo lỗi.
- Kiểm: `textts` 186/186, IMEJI 37/37, `promo` 4/4.

### 2026-12-02: thêm `numpy` vào extra `pipeline` (và `all`) của `apps/opencut/pyproject.toml` (commit `656224e0`)

- `numpy>=1.26.0` dùng bởi `lesson_qc.py` (độ tương phản WCAG), `style_miner.py`, `ingest_source.py`; trước đây không có trong extra nào nên máy mới phải cài tay. `uv.lock` cập nhật (`uv lock`).

### 2026-12-02: sửa 8 bộ test OpenCut còn lại, 2 lỗi thật (`CREDITS.md`, registry custom scene) và job CI `opencut-media` (commit `25674e29`)

- **Lỗi thật 1, `scripts/lesson_audio.py`**: `make()` (tự chạy khi thiếu `soft-pad.wav` hay SFX) ghi đè `assets/audio/CREDITS.md` và xóa mục ghi công nhạc Lyria. Giờ chỉ viết lại phần sinh tự động, giữ nguyên mọi dòng dưới câu "A recorded track…". Test mới `test_make_default_audio_keeps_lyria_credits` (lỗi khi chưa sửa, đạt khi đã sửa).
- **Lỗi thật 2, `apps/intro/scripts/bundle.ts`**: `scenes.tsx` import `_custom_registry.generated.ts` (gitignore, do `4_build.py` sinh), nên máy vừa clone không bundle được Remotion (`lesson.ts check --audit`, render) cho tới khi chạy `4_build.py` một lần. `bundleApp` tự ghi registry rỗng (đúng mẫu của `4_build.py`) khi file chưa có; không ghi đè.
- Test cập nhật theo code hiện tại:
  - `test_phase4`: luật "cấm `main_component` lặp liền nhau" chỉ áp cho `lane: factory` từ 2026-12-01, test đặt `lane: factory` và kiểm thêm `creative` không báo; nhạc Lyria dùng 2 file mp3 sinh tạm (bản thật ngoài git); thêm `sys.path` để `from scripts import ...` chạy ở mọi thư mục.
  - `test_vislib`: giả lập `_asset_exists` cho 2 test builder (sprite ngoài git); kiểm wiring `BG.MATSURI_SUNSET` + `CREDITS.md` thay cho file `.mp4` thật; thêm `test_guardrail_reports_missing_asset_files` để luật "sprite not found" vẫn được kiểm.
  - `test_vislib_v2_short`: DOM audit Remotion thật vẫn chạy; ảnh thiếu được thay bằng PNG 1×1 chỉ khi cả thư mục chưa tồn tại (CI), xóa sau test, không bao giờ ghi vào thư mục asset có sẵn.
  - `test_phase2a`, `test_phase2b`, `test_lesson_tools`, `test_custom_scene_gate`, `test_line_cut_ptc`: không sửa, chỉ cần thư viện (`pydantic`, `pillow`, `numpy`, `sudachipy`, `python-docx`, `pymupdf`), ffmpeg và `bun install`.
- `.github/workflows/ci.yml`: job mới `opencut-media` (Python + các thư viện trên, ffmpeg, Node 22, Bun) chạy 8 bộ này. CI giờ chạy cả 23 bộ test của `apps/opencut/scripts/`.
- Kiểm: 23/23 bộ đạt trong venv sạch; `bun test` (apps/intro) 60/60; `tsc --noEmit` sạch.

### 2026-12-02: sửa 9 test hỏng của OpenCut và đưa thêm 11 bộ test `scripts/` vào CI (commit `16cfa192`)

- Cả 9 lỗi nằm ở test (mock lỗi thời hoặc phụ thuộc máy), code chạy thật không đổi:
  - 6 test `StagedBuild` (`test_lesson_jobs.py`): runner giả chưa giả lập `_brand_intro` (thêm ngày 2026-11-26) nên gọi `brand_intro.py` thật, cần font Windows và `assets/brand/` ngoài git. Thêm `_brand_intro` giả.
  - 2 test cập nhật YouTube và backfill link Short (`test_import_local_batch_and_youtube_update`, `test_r2_backfill_...`): Pha 4B đổi `subprocess.run` sang `_run_with_timeout` (Popen) nhưng test vẫn mock `subprocess.run`, nên chạy `python publish_youtube.py` thật. Mock đúng `_lesson_jobs.runner._run_with_timeout`.
  - `test_scan_assets_lists_subfolders` (`test_publish_slots.py`): đọc thư mục asset thật (ngoài git). Đổi sang dựng cây thư mục tạm và vá `lesson_jobs.REPO`.
- `.github/workflows/ci.yml`: thêm bước chạy `test_lesson_jobs`, `test_publish_slots`, `test_publish_facebook`, `test_publish_youtube`, `test_youtube_quota`, `test_pron_review`, `test_homograph_suggest`, `test_line_qc_cache`, `test_scene_spec`, `test_audit_fixes`, `test_phase3` (thêm vào 4 bộ đã có, tổng 15 bộ của `scripts/`). Đã thử trong venv sạch chỉ có `pyyaml` (giống CI): đạt hết.
- Chưa đưa vào CI (lỗi hoặc cần thư viện/asset ngoài, phiên sau xem): `test_vislib`, `test_vislib_v2_short`, `test_phase4`, `test_phase2a`, `test_line_cut_ptc`; `test_phase2b`, `test_lesson_tools`, `test_custom_scene_gate` đạt trên máy có đủ thư viện nhưng lỗi trong venv sạch.

### 2026-12-02: sửa đăng Facebook — MIME phụ đề SRT và tên mất sau khi tách `lesson_jobs` (commit `918826b6`)

- `apps/opencut/scripts/publish_facebook.py`: `upload_caption` gửi SRT dạng `application/octet-stream` (hằng `CAPTION_MIME`) thay cho `application/x-subrip`, vốn bị Graph API trả 400 (lỗi ghi nhận ngày 2026-11-27). Tên file vẫn `<tên>.<locale>.srt`. Thêm test `test_upload_caption_uses_octet_stream_and_locale_filename`.
- `apps/opencut/scripts/_lesson_jobs/{runner,http_api}.py`: sau đợt tách monolith (Pha 1–3), 14 chỗ gọi tên không còn được import (`has_facebook_auth`, `validate`, `youtube_accounts_status`, `IMEJI_LICENSE_BLOCK`, `resolve_*`, `normalize_playlist_rules`) nên báo `NameError` khi chạy tới, ví dụ duyệt đăng có đích `facebook`. Đổi sang `_mod().<tên>` như phần còn lại của gói; `Any`/`Store` cho chú thích kiểu. `pyflakes _lesson_jobs/` hết `undefined name`.
- Kiểm: `test_publish_facebook` 11/11 (trước: 1 lỗi `NameError`), `test_publish_youtube`, `test_opencut_db_tx` đạt. `test_lesson_jobs` (1 fail, 7 error) và `test_publish_slots` (1 fail) lỗi y như trước khi sửa (cần Remotion/asset máy thật, đường dẫn `publish_youtube.py` trong test); hai bộ này chưa có trong CI.
- README: thêm commit `1f408c1` cho mục thumbnail TRY! N2 (2026-11-29); mục `try-n2-43-47` ghi `lessons/` nằm ngoài git thay cho "Chưa commit".

### 2026-12-02: cài `pyyaml` trên CI Python (`946beb2e`, PR #14)

- Cập nhật `.github/workflows/ci.yml`: thêm bước `python -m pip install --disable-pip-version-check pyyaml` trong job `Hub stdlib tests & contracts` (commit `29ed0a7c`) để chạy đủ `test_phase5a.py` và `test_phase5b.py` trên GitHub Actions.

### 2026-12-02: Pha 5B — thư viện 6 Blender presets, CLI `preset` và mục 10 brief (`dda069ad`, PR #13)

- Thêm 6 preset shot templates và danh mục `presets.json` tại `packages/izumi_blender/presets/` (`cafe_morning_props`, `chapter_whip_transition`, `emotional_story_zoom`, `grammar_focus_book`, `hook_drama`, `office_dialogue`), cùng lệnh `preset` trong `packages/izumi_blender/cli.py` (commit `84e0b36d`).
- Tích hợp mục 10 đọc preset Blender vào `apps/opencut/pipeline/1_get_brief.py`; bổ sung kiểm thử `apps/opencut/scripts/test_phase5b.py` và đưa vào CI.

### 2026-12-02: Pha 5A — Creative Studio Loop, Aoi Preview Hard Gate, RealESRGAN và dọn tool thừa (`3190c795`, PR #12)

- Nâng cấp `apps/opencut/pipeline/1_get_brief.py` (Creative Brief Guard, gợi ý `mood_pack`/`creative_level` tránh lặp), `2_gate_director.py` (cảnh báo pacing và Blender), `4_build.py` (Aoi Preview Hard Gate theo hash + lý do override) (commit `d5270c3c`).
- Thêm hậu xử lý RealESRGAN trong `services/imeji/imeji/v2/core/image_service.py`; gỡ `tools/inkling_mcp_server.py` và `tools/ollama_mcp_agent.py`; bổ sung `apps/opencut/scripts/test_phase5a.py` vào CI.

### 2026-12-02: Pha 4B — Runtime Guards chống deadlock GPU, timeout process-tree và Watchdog (`6d777a70`, PR #11)

- Bổ sung GPU Lease guard, kiểm tra VRAM qua `nvidia-smi`, timeout diệt cây tiến trình (`process-tree`) và Supervisor Watchdog cho dịch vụ (commit `550207aa`).

### 2026-12-02: Pha 4A — Low-Risk Hardening (`96954dbb`, PR #10)

- Bổ sung kiểm tra `izumi doctor` preflight (`realesrgan`, `nvidia-gpu`), `izumi contracts`, SQLite `write_tx` (`apps/opencut/scripts/test_opencut_db_tx.py`), logging và CI (commit `bdcb4741`).

### 2026-12-02: Hoàn tất Pha 0–3 — tách monolith, khóa lạc quan Drive và junction `skills` (`382f400f`, PR #9; `fc274428`, PR #5; `99299044`, PR #4)

- Pha 0 (`99299044`, `fc274428`): hợp nhất 3 skill thành `soan-bai-video`, thêm root CI, SQLite timeout, bỏ fallback trỏ repo đóng băng (`02e04b5e`, `18349c51`).
- Pha 1–3 (`382f400f`): gỡ track 257 file trùng trong `apps/opencut/.agents/skills/` (`e9a1eab2`, thay bằng junction qua `izumi link`), tách monolith, `uv.lock`, GPU readiness và khóa lạc quan `rev` trong `workspace/gemini-drive-pack/drive_handoff.py` (`4bbbf4eb`).
- Merge nhánh `claude/cool-babbage-h5khga` (`74a1eb1e`): thêm motion grammar cho `custom-kit`/`sketch-kit` và whitelist `3_gate_coder.py` (`215cfe3f`), cờ `--no-short` trong `4_build.py` và cập nhật `readings.yaml` (`c24e10a2`).

### 2026-12-01: phân vai Nagi (Gemini App) (Director/Coder) – Izumi (Render/QC/Backup/Đăng) & script backup Drive (`4d0a7a48`)

- Cập nhật `apps/opencut/.agent/rules/video-pipeline.md`, `CLAUDE.md`, `QUY-TRINH-TU-DAU-DEN-CUOI.md`: Nagi (Gemini App) đảm nhiệm Director & Coder; Izumi chỉ kéo bài, chạy gate, render, QC, **backup video lên Drive `youtube` (`<Giao_Trinh>/<Long|Short>/`)** rồi mới xác nhận đăng YouTube/Facebook.
- Thêm `apps/opencut/scripts/backup_videos_drive.py` để phân loại tự động theo giáo trình (`MINNA`, `THUONG-MAI`, `tryn2`) và `Long`/`Short`. (Cùng các commit đồng bộ `657c1fc7`, `0428ae1c`, `e5b6c865`).

### 2026-12-01: nâng cấp `lane: creative` 50/50 (`custom_scene` + QC đầu ra), khóa Drive `handoff.json`, và chuẩn bị Aoi RTX 5060 Ti 16GB (`8dfc3696`)

- Nâng cấp `vislib` (`profiles.py`, `builder.py`, `guardrails.py`), `2_gate_director.py`, `3_gate_coder.py` (`custom-kit.ts`, AST + `tsc --noEmit`), `scene_cache.py`, `4_build.py` (lock + namespace sync, micro-lesson < 120s, tự giải phóng VRAM), `scenes.tsx`/`CustomSceneShell.tsx`, `DomAudit` (`TreeWalker`) và `lesson_qc.py` (WCAG PNG contrast + `allow_static`).
- Thêm `workspace/gemini-drive-pack/drive_handoff.py` (`handoff.json`, chống Split-Brain `local_fix_rounds <= 2`) và cập nhật `build_pack.ps1`, `upload_pack.ps1`.
- Chuẩn bị cấu hình Aoi (`tools/Modelfile.izumi-qwen` placeholder `Qwen 3.8 27B IQ3_XXS`, `tools/qwen_mcp_server.py` có `think="low"` và `qwen_unload` an toàn) cùng kỷ luật RAM 16GB trong `CLAUDE.md`.

### 2026-11-30: thêm `.claude/settings.json` cho phép công cụ Grep (`c54233be`)

- Tạo `.claude/settings.json` với `permissions.allow = ["Grep"]`, để phiên Claude Code mở trong repo này tìm kiếm bằng Grep không cần hỏi quyền.

### 2026-11-29: thêm mẫu thumbnail chính thức cho loạt TRY! N2 (`TryN2Thumbnail`) & cập nhật các tập (commit `1f408c1`)

- Lưu ảnh nền lễ hội pháo hoa yukata vào `apps/opencut/apps/intro/public/thumbnails/try-n2/bg.webp`; tạo `TryN2Thumbnail.tsx` (bố cục 4 góc chữ: `TRY! N2` vàng + vệt cọ, `第N課 (X〜Y)` xanh dương, tiêu đề Nhật đỏ hồng, tiêu đề Việt tím hồng, hỗ trợ cả 16:9 và Short 9:16), đấu nối vào `Thumbnail.tsx` và tự động nhận diện `try-n2-*` trong `scripts/opencut_ptc.py`.
- Dựng lại thumbnail chuẩn mới cho cả 4 tập `try-n2-43-47`, `try-n2-48-52`, `try-n2-53-59`, `try-n2-61-65` và cập nhật thumbnail mới lên các video TRY! N2 đã đăng trên YouTube.
- Ghi quy tắc mẫu thumbnail TRY! N2 vào `DESIGN.md` (3.5), `soan-bai-video/SKILL.md` (4) và `references/try-n2.md` (4).

### 2026-11-29: hoàn tất bài giảng `try-n2-43-47` (bước 0–5, TRY! N2 Bài 5 phần 2)

- Soạn mới và hoàn tất quy trình 5 bước (tách vai director / coder) cho `apps/opencut/lessons/try-n2-43-47` (ngoài git): `y-tuong.md`, `project.yaml` (`level: N2`, `aivis_speed: 1.02`, `outfit: izumi_library`), `try-n2-43-47.script.vi.txt` (`147` dòng nói, tương tác 3 nhân vật Izumi–Fumi–Hana, mỗi mẫu 3 tình huống), `storyboard.json` (`28` cảnh, `9` component, vượt `2_gate_director.py` 0 lỗi/0 cảnh báo), `make_visuals.py` và bản dựng cuối.
- Bản dựng đạt QC: `try-n2-43-47.final.mp4` (`1920x1080`, `998.5 s`, `-16.1 LUFS`, peak `-2.5 dBFS`, 5/5 đạt), `try-n2-43-47.short.final.mp4` (`1080x1920`, `26.3 s`, `-16.1 LUFS`, peak `-4.0 dBFS`, 6/6 đạt), `layout_report.json` (`30/30` cảnh pass, 0 lỗi, 0 cảnh báo).
- Đối chiếu trực tiếp ảnh preview & thumbnail, ghi `lessons/try-n2-43-47/doi-chieu.md` (`0` lỗi chặn, `3` vết thẩm mỹ nhỏ + lưu ý tránh ký tự Latin `Vる` trong lời đọc TTS); soạn `try-n2-43-47.description.txt` và `try-n2-43-47.short.description.txt`. (`lessons/` nằm ngoài git, không commit).

### 2026-11-28: đồng bộ README với trạng thái commit và số liệu thực tế (commit `c61faa8`)

- Gỡ "Chưa commit" ở các mục đã nằm trong commit: Aoi/`qwen-local` (`621cb94`, `8a9fe40`), trailer kênh và `CHARACTER_ART` (`45f7324`), `docs/HUONG-DAN-IMEJI-STUDIO.md`. Mục bài giảng `try-n2-48-52`, `minna-20`, `minna-19` ghi rõ `lessons/` nằm ngoài git. Quy ước mới (`CLAUDE.md` mục 2): không ghi "Chưa commit"; ghi hash sau khi commit.
- Số liệu hiện tại gom về một chỗ: mục "Số liệu hiện tại" của `hub/README.md` (đo 2026-11-28). Các số cũ trong nhật ký lịch sử giữ nguyên vì đúng tại thời điểm ghi.
- Hàng "Sau cutover" ở bảng lộ trình và `CUTOVER.md` bỏ mục ghi cứng đã làm; `hub/README.md` cập nhật ghi chú `ptc_client` (4 client, chưa gộp).

### 2026-11-28: dọn địa chỉ ghi cứng `127.0.0.1:<cổng>` và đường dẫn `D:\AI\...` trong code chạy thật (Nhóm A; commit `182ddbf`)

- Đọc `*_URL` / tính đường dẫn tương đối thay cho giá trị ghi cứng ở 12 file: `services/imeji/imeji/{cli,qbank_bridge,webui,server}.py` (`QBANK_URL`; link v1 <-> v2 điền lúc render từ `IMEJI_V2_URL`/`IMEJI_URL`), `services/imeji/imeji/v2/api/{webui,app}.py`, `services/textts/ai_tools/example_agent.py` (`TEXTTS_URL`), `apps/opencut/apps/intro/scripts/speak.ts` (`AIVIS_URL`), `apps/opencut/scripts/{imeji_v2,opencut_ptc}.py` và `scripts/vislib/guardrails.py` (fallback `D:\AI\IMEJI` -> `services/imeji` tính từ vị trí file), `scripts/lesson_dashboard.html` (placeholder).
- Không đụng `hub/`, `packages/line_cut/`, tài liệu, test, docstring/comment (Nhóm C) và các fallback cùng dòng với `os.environ.get` hay hằng `*_DEFAULT_URL` đã đọc biến trước (Nhóm B), `apps/opencut/.mcp.json` (cấu hình MCP riêng của máy Windows).
- `izumi contracts -v`: 11 -> 10 cảnh báo (`hardcoded` 6 -> 5, số file bị gắn cờ 12 -> 6); 0 lệch. Còn lại là docstring/comment (Nhóm C) và hằng `DEFAULT_URL` (Nhóm B). Test hub 86/86 đạt.

### 2026-11-28: hoàn tất bài giảng `try-n2-48-52` (bước 0–5, TRY! N2 Bài 6 phần 1)

- Soạn mới và hoàn tất quy trình 5 bước (tách vai director / coder) cho `apps/opencut/lessons/try-n2-48-52` (ngoài git): `y-tuong.md`, `project.yaml` (`level: N2`, `aivis_speed: 1.02`, `outfit: izumi_casual`), `try-n2-48-52.script.vi.txt` (`139` dòng nói, tương tác 3 nhân vật Izumi–Fumi–Hana, mỗi mẫu 3 tình huống), `storyboard.json` (`28` cảnh, `10` component, vượt `2_gate_director.py` 0 lỗi/0 cảnh báo), `make_visuals.py` và bản dựng cuối.
- Bản dựng đạt QC: `try-n2-48-52.final.mp4` (`1920x1080`, `857.7 s`, `-16.0 LUFS`, peak `-1.4 dBFS`, 5/5 đạt), `try-n2-48-52.short.final.mp4` (`1080x1920`, `20.9 s`, `-16.2 LUFS`, peak `-4.0 dBFS`, 6/6 đạt), `layout_report.json` (`30/30` cảnh pass, 0 lỗi).
- Đối chiếu ảnh preview & ghi `lessons/try-n2-48-52/doi-chieu.md` (`2` vết thẩm mỹ nhỏ về độ dài `badge` `title_card` và nhãn `chart`); soạn `try-n2-48-52.description.txt` và `try-n2-48-52.short.description.txt`. (`lessons/` nằm ngoài git, không commit).

### 2026-11-28: hoàn tất bài giảng `minna-20` (bước 0–5, đối chiếu Qwen)

- Soạn mới và hoàn tất quy trình 5 bước (tách vai director / coder) cho `apps/opencut/lessons/minna-20` (ngoài git): `y-tuong.md`, `minna-20.script.vi.txt` (`131` dòng nói, thuần N5), `storyboard.json` (`27` cảnh, `12` component, ngôn ngữ màn hình tiếng Việt theo `DESIGN.md` 2.6, vượt `2_gate_director.py` 0 lỗi/0 cảnh báo), `make_visuals.py` và bản dựng cuối.
- Bản dựng đạt QC: `minna-20.final.mp4` (`1920x1080`, `872.5 s`, `-15.9 LUFS`, peak `-1.4 dBFS`, 5/5 đạt), `minna-20.short.final.mp4` (`1080x1920`, `24.3 s`, `-16.1 LUFS`, peak `-4.4 dBFS`, 6/6 đạt), `layout_report.json` (`29/29` cảnh pass, 0 lỗi).
- Đối chiếu trực tiếp 23 khung hình + `qwen3-vl:4b` và ghi `lessons/minna-20/doi-chieu.md` (6 vết thẩm mỹ nhỏ về wrap chữ/bubble đè listener + 1 lưu ý nghe lại TTS ở `ＮＧ` và `うん／ううん`); cập nhật `minna-20.thumb.json` → render lại `minna-20.thumb.png` đúng chủ đề tổng Bài 20 và soạn `minna-20.description.txt`, `minna-20.short.description.txt`. (`lessons/` nằm ngoài git, không commit).

### 2026-11-27: đăng ký MCP `qwen-local`, chặn lệnh xóa cho Aoi

- `.mcp.json` sinh thêm server `qwen-local` (`tools/qwen_mcp_server.py`) để Claude Code dùng `qwen_*`.
- Chat Aoi trong hub không chạy được lệnh xóa/dọn dữ liệu và công cụ không được cấp (xem `hub/README.md`).

### 2026-11-27: lưu đường dựng video quảng bá/kỷ niệm, dựng trailer kênh bản cuối

- Người dùng cho phép lưu thành pipeline: `apps/opencut/promo/` (`README.md` quy trình 4 mốc, `build.py`, `_kit/` Remotion, `upscale.py`, `test_build.py`). Nội dung mỗi video nằm ở `promo/<tên>/video.json`; `trailer-kenh` chuyển sang dạng này.
- Trailer có thêm giọng ba nhân vật (textts/AivisSpeech), nhạc Google Lyria hạ dưới giọng (`lesson_audio.py mix`), tiếng vút khi đổi cảnh, mờ dần nhạc cuối. Ánh sáng loé dùng khung hình tách sẵn (`public/_promo/`, ngoài git) vì giải mã video trong Remotion lỗi chập chờn.
- `apps/opencut/.agent/rules/video-pipeline.md` ghi ngoại lệ cho video quảng bá/kỷ niệm. Bước chặn nhầm cửa trong `CLAUDE.md`/skill vẫn để phiên sau.
- Bản cuối `promo/trailer-kenh/out/trailer-kenh.mp4` (ngoài git): 1920×1080, 90 s, -17,2 LUFS, đỉnh -1,6 dBFS, QC đạt. Sửa hai lỗi khi dựng: render chạy bằng `node` thay `bun` (hai lần treo đều dưới bun) và tự ngắt nếu đứng quá 180 s; thêm bộ chặn đỉnh âm vì lần mã hóa AAC thứ hai đẩy đỉnh lên -0,7 dBFS.
- Commit `e0db684e` gồm mục này. Các mục trailer bên dưới ghi "Chưa commit" đã nằm trong commit `45f7324a`.

### 2026-11-27: trailer giới thiệu kênh (video thí điểm)

- Người dùng cho phép dựng thí điểm **một** video giới thiệu kênh ngoài `pipeline/4_build.py` (90 giây, chỉ giới thiệu ba nhân vật, ghim trang đầu kênh YouTube, cho người xem lần đầu). Bản yêu cầu: `apps/opencut/promo/trailer-kenh/brief.md`, chờ duyệt. Chưa dựng. Bước chặn nhầm cửa (video không phải bài giảng không đi pipeline bài giảng) để phiên sau.
- Mốc 2: ảnh tĩnh 10 cảnh (artwork mới) bằng composition riêng `apps/opencut/promo/trailer-kenh/{src/,stills.ts}`, không đụng app bài giảng; tạo hai bản sao artwork đã xóa chữ lạc đề (`character_art/*_trailer.png`, ngoài git). Chờ duyệt.
- Theo góp ý (tham khảo opening visual novel): cận mặt rồi lùi ra, hạt vàng và bokeh chừa vùng mặt, tên chữ lớn, chớp trắng. Artwork phóng 4× bằng Real-ESRGAN anime sẵn có ở repo cũ (`character_art/trailer/`, ngoài git). `stills.ts` thay bằng `build.ts` (`stills` / `draft`). Chưa có nhạc, giọng.

### 2026-11-27: nhập bộ 11 artwork nhân vật anime (`character_art`) vào kho asset IMEJI

- Nhập trọn bộ `11` artwork nhân vật bộ ba Izumi/Fumi/Hana (`3` sprite toàn thân RGBA tách nền `izumi/fumi/hana_fullbody.png` và `8` key visual `izumi_classroom_board.png`, `izumi_calligraphy.jpg`, `fumi_kendo.jpg`, `hana_sunset_walk.png`, `hana_library_nap.png`, `trio_library.png`, `trio_festival.jpg`, `duo_sakura_walk.jpg`, ngoài git) vào `services/imeji/assets/illustrations/character_art/` (tự quét qua `asset_index.py` dưới `illustrations/character_art/`).
- Đăng ký `CHARACTER_ART` trong `apps/opencut/scripts/vislib/{presets.py,__init__.py,CATALOG.md}` và bổ sung kiểm thử trong `apps/opencut/scripts/test_vislib.py`; xóa sạch dự án thử `lessons/izumi-project-intro` đã hủy.

### 2026-11-27: chữ giải thích trên màn hình bằng tiếng Việt

- Commit `6c30cc8d` (nhánh `feat/design-bible-va-chu-tieng-viet`) gồm mục này và các mục ngày 2026-11-27 từ overlay ánh sáng trở lên. Asset ngoài git (tranh nền, video đã bỏ dấu) chỉ có trên máy này.
- Quy tắc (lời đọc vẫn tiếng Nhật): giải thích, tiêu đề, nhãn, chú thích viết tiếng Việt; ví dụ, mẫu câu, quiz, email giữ tiếng Nhật; thuật ngữ Nhật trong 「」. Ghi ở `DESIGN.md` 2.6, skill `soan-bai-video`, `1_get_brief.py`, `CATALOG.md`, `lesson/prompt.ts`.
- `2_gate_director.py`: dòng `text_lines` tiếng Việt được 42 ký tự (tiếng Nhật giữ 25/30/36) và cảnh báo khi tiêu đề còn tiếng Nhật ngoài 「」. `guardrails.py` và `validate.ts`: cảnh báo ô giải thích còn tiếng Nhật ngoài 「」; giới hạn tiếng Việt cho tiêu đề (42), mục so sánh (48), chú thích văn bản (28); có test.
- Chữ viết cứng đổi sang tiếng Việt: 「正解！」, 「れんしゅう」, hai nhãn outro, 「悪い例／良い例」, tiêu đề mặc định quiz và ví dụ, mẫu `vislib init` và phụ đề mặc định của profile. Bài đã soạn trước không sửa chữ; riêng nhãn viết cứng sẽ hiện tiếng Việt khi render lại.
- Thử với chữ tiếng Việt dài tối đa (`minna-19`, `biz-mail-ch4-2`, `biz-letter-ch1-bai2`, bản sao) ban đầu bị đè khung thoại do tiêu đề xuống hai dòng: `theme.tsx` cho tiêu đề cảnh tự co một dòng, `scenes.tsx` cho tiêu đề cột so sánh co nhỏ hơn; sau đó kiểm bố cục 0 lỗi. `test_vislib`, `test_vislib_v2_short`, `test_phase4`, `test_assets` đạt; `bun test` 56 đạt, 1 lỗi có sẵn.

### 2026-11-27: gỡ loop `lofi_desk_night` hỏng, đổi chữ xanh nhạt sang xanh đậm

- Gỡ `loops/{16x9,9x16}/loop_lofi_desk_night.mp4` (cả hai bản có khung nhiễu màu quanh giây thứ 3, không bài nào dùng): chuyển sang `data/backup/lofi-hong-2026-11-27/`, bỏ `BG.DESK_NIGHT`, cập nhật `CATALOG.md`, `CREDITS.md`, `docs/HUONG-DAN-IMEJI-STUDIO.md`.
- Chữ cái đáp án quiz, dấu `+` / `＝` của bảng ngữ pháp và chữ trong Short (tên người nói, chân trang, đếm ngược) đổi từ `rose` sang `navySoft`.

### 2026-11-27: sửa code và asset theo `DESIGN.md`

- Khung thoại intro/outro đổi sang khung sáng (`Intro.tsx`), `video_bg` nhận thêm tranh tĩnh zoom chậm; outro mặc định đổi sang `scenes/background/bg_residential_street_sunset.webp`. Chữ đang đọc đổi sang `navySoft`, furigana khung thoại 0,5, người nghe sáng hơn; các mã màu trùng token chuyển về `C`.
- Gate director cảnh báo khi một cảnh có hơn 1 overlay hoặc phủ hạt trên cảnh nhiều chữ (`effects_menu.ceiling_warnings`, có test).
- Asset (ngoài git): bỏ dấu hiển thị của công cụ sinh ở 128 tranh nền, 7 video intro/outro và 7 ảnh xem trước (cắt viền 10–12,5%), 7 B-roll/loop (cắt 3,5%), 5 mockup (vá tại chỗ). Mẫu thumbnail Minna (`thumbnail-template.png`, trong git) bỏ hoa và cánh hoa anh đào. Bản gốc ở `data/backup/dau-ai-2026-11-27/` (ngoài git).
- Kiểm: `tsc` đạt; `test_vislib`, `test_phase4`, `test_assets` đạt; `izumi contracts` 0 lệch; DOM audit `minna-19` và `biz-mail-ch4-2` 0 lỗi; `bun test` 55 đạt, 1 lỗi có sẵn (thiếu `voices/channel-intro-vn.voice.mp3`). Chưa render lại video.

### 2026-11-27: design bible video (`apps/opencut/DESIGN.md`)

- Viết lại `apps/opencut/DESIGN.md` theo 3 tầng (cốt lõi / mặc định / mở), đối chiếu code và khung hình đang chạy; thay các quy tắc cũ đã lệch (mascot chibi, khung phụ đề tối).
- Người dùng chốt: giữ mức hiệu ứng 50% kèm trần mỗi cảnh; video tả thực chỉ cho hook và chuyển ý ngắn; thống nhất khung thoại sáng; hoa anh đào chỉ dùng theo mùa, không phải nhận diện kênh. Code chưa theo (mục 6.1); còn 6 điểm chờ quyết (mục 6.2).
- `apps/opencut/.agent/rules/video-pipeline.md`: thêm đoạn trỏ tới `DESIGN.md`. Không đổi code.

### 2026-11-27: tùy chọn `hide_sprite` cho cảnh toàn khung (làm ở phiên khác)

- `hide_sprite=True` (hoặc `sprite=None` ở `L.vn`) ẩn sprite chibi cho cảnh điện ảnh / shot Blender 2.5D: `lesson/{types.ts,validate.ts,validate.test.ts,scenes.tsx}`, `vislib/{builder.py,guardrails.py,enrichment.py,CATALOG.md}`.

### 2026-11-27: nhập và đấu nối 5 video overlay ánh sáng (`screen`) và B-roll lễ hội `broll_matsuri_sunset`

- Chuyển đổi từ `ADM\Thiết kế\Asset` qua `ffmpeg` (tắt tiếng `-an`, H.264 `yuv420p`, xóa sạch logo góc): 5 video overlay ánh sáng nền đen vào `services/imeji/assets/illustrations/overlays/{light_bokeh_sakura,light_bokeh_cool,light_sunbeam_diagonal,light_leak_warm,light_sparkle_dust}.mp4` và 1 B-roll lễ hội Nhật hoàng hôn vào `apps/opencut/assets/video/broll/{16x9,9x16}/broll_matsuri_sunset.mp4` (ngoài git).
- Đấu nối 5 overlay mới (`bokeh_sakura`, `bokeh_cool`, `sunbeam_diagonal`, `light_leak_warm`, `sparkle_dust`, phủ `Loop` + `OffthreadVideo` `mixBlendMode: "screen"`) và `BG.MATSURI_SUNSET` vào `apps/opencut/apps/intro/src/lesson/{types.ts,validate.ts,scenes.tsx,validate.test.ts}`, `apps/opencut/scripts/vislib/{guardrails.py,presets.py,effects_menu.py,CATALOG.md}`, `apps/opencut/assets/video/CREDITS.md` và `apps/opencut/scripts/test_vislib.py`.

### 2026-11-27: đưa 4 mục rút kinh nghiệm từ đối chiếu `minna-19` vào pipeline sản xuất

- `apps/opencut/apps/intro/src/lesson/{types.ts,scenes.tsx}` & `apps/opencut/scripts/vislib/builder.py`: bổ sung `lineSprites` cho các cảnh bảng `L.conv(...)` và cập nhật `BoardStage` tự động đổi sprite theo người nói (`cast/`) khi có lượt thoại của Fumi hoặc Hana; thêm `fitText` + `textWrap: "balance"` cho `Title.subtitle` và `Grammar.result.label` để không ngắt chữ lẻ giữa từ.
- `apps/opencut/scripts/opencut_ptc.py`: nâng cấp `build_thumbnail_spec` ưu tiên lấy highlight `[[...]]` ở vế đích sau dấu `→` (khắc phục lỗi lấy vế cầu nối `〜て` trong `[[て]] → [[た]]`), tự mở rộng 1 ký tự kana thành `〜<tên>形` khi tiêu đề bảng có tên thể, và giữ dạng `word → tail` cho các dòng `drills` chia từ ngắn.
- `docs/KICH-BAN-Y-TUONG-VIDEO.md`, `apps/opencut/pipeline/{1_get_brief.py,2_gate_director.py}` & `apps/opencut/scripts/vislib/CATALOG.md`: bổ sung quy chuẩn `title_card.subtitle <= 20` chữ (khi có `badge`) và `grammar.result.label <= 14` chữ thuần Việt; kiểm thử đạt `28/28` Python tests, `42/42` lesson tests và `tsc --noEmit`.

### 2026-11-27: soạn mới, dựng hoàn chỉnh và đối chiếu `minna-19` (`795.6 s`, phân vai 3 người + hội thoại 3 bước + QBank + 2 ảnh thật)

- `apps/opencut/lessons/minna-19/` (ngoài git): Director hoàn thành `y-tuong.md`, `build/brief.md`, `storyboard.json` (`27` cảnh, `12` component, `izumi_casual`, qua `2_gate_director.py` `0` lỗi, `0` cảnh báo), `minna-19.script.vi.txt` (`123` câu thoại, `46` khoảng nghỉ `177.0 s`, đủ tiểu phẩm 3 vai + 10 nguyên tắc sư phạm + Hội thoại 3 bước + 2 câu QBank `8602`/`8594`) và `minna-19.description.txt`; nhập 2 ảnh `services/imeji/assets/images/{minna19_sumo.webp,minna19_fujisan.webp}`.
- Coder hoàn thành `make_visuals.py` (qua `3_gate_coder.py`) và dựng qua `pipeline/4_build.py`: `minna-19.final.mp4` (`1920x1080`, `795.6 s` ≈ `13p15s`, `-16.0 LUFS`, QC `5/5` đạt), `minna-19.short.final.mp4` (`1080x1920`, `23.6 s`, `-16.1 LUFS`, QC `6/6` đạt), `layout_report.json` (`29/29` cảnh pass, `0` lỗi).
- Director chỉnh `minna-19.thumb.json` (đổi ruy-băng `〜て` tự trích sang `〜た形` + 3 mẫu câu chính) và render lại `minna-19.thumb.png`; đối chiếu trực tiếp `9` ảnh `_preview/` và `10` khung hình video `_check_frames/` tại `apps/opencut/lessons/minna-19/doi-chieu.md` (`5/5` bước hoàn tất). (`lessons/` nằm ngoài git, không commit).

### 2026-11-27: cập nhật thumbnail trên kênh YouTube `viet` (19 video, người dùng yêu cầu)

- Short TRY! N2 61–65 (ảnh cũ bị tên file đè): soạn `thumb.json`, render lại rồi đặt lên kênh.
- Short `minna-15` 2, 3 (chưa có thumbnail riêng); `biz-letter` ch2-4, ch2-5, ch3-1…5 và 5 Short ch3 (đặt lại theo mẫu business, video riêng tư nên chưa xem được ảnh cũ).
- Kiểm bằng YouTube Studio: 5 Short ch3 lần đầu đẩy nhầm ảnh cũ "BÀI 3 / Minna no Nihongo" (file local chưa làm lại) → soạn `short.thumb.json` mẫu business, render, đặt lại. `E-GSC3ikvUQ` (Minna 13) chưa có thumbnail → tạo và đặt.
- Giữ nguyên: `aUFeWF47y8o` (TRY! N2 bài 7) và `pjQWR1TATrI` (Minna 17) dùng ảnh đúng; `6VHTTPJUW84` (jobtest) không đụng.

### 2026-11-27: sửa thumbnail các video trong hàng chờ (file local, chưa đổi gì trên YouTube/Facebook)

- Soạn lại `<ten>.thumb.json` và render lại `minna-14` (trước thiếu), `minna-18` (mẫu ghi "〜る"), `try-n2-53-59`, `try-n2-61-65` (ghi nhầm "Minna no Nihongo", bảng trống).
- Nén các thumbnail Short vượt 2 MB (giới hạn YouTube): `biz-letter-*`, `minna-16`/`17` short 1–4 (posterize 7 bit). Bản cũ ở `apps/opencut/lessons/_check/thumb-backup-20261127/`.

### 2026-11-27: đăng tay `biz-mail-ch4-1`, `biz-mail-ch4-2` (người dùng yêu cầu; thao tác trên YouTube, không có thay đổi trong git)

- YouTube công khai (kênh `viet`, playlist "Tiếng Nhật thương mại", kèm description, thumbnail, SRT): https://youtu.be/ASOtia2mQe8, https://youtu.be/_6TNQAEeFWA. `ch4-1` bỏ qua QC (không có báo cáo).
- Facebook Page: video `3562265420612996`, `1484262929799687`. Bình luận đầu (link YouTube) bị từ chối do thiếu quyền `pages_manage_engagement`.
- Xoá job `20261124-205326-330234` (`biz-mail-ch4-1`) khỏi hàng chờ, đánh dấu auto-watch đã thấy cả hai `final.mp4`.
- Còn lỗi: `apps/opencut/scripts/publish_facebook.py` gửi SRT dạng `application/x-subrip` nên Facebook trả 400; lần này gửi lại bằng `application/octet-stream`, chưa sửa code.

### 2026-11-27: sửa triệt để lỗi pipeline từ đối chiếu `minna-12` (không render lại)

- `apps/opencut/apps/intro/src/styles/subway_map_3d/effects.tsx`: dời `LineBadgeOverlay` và `NextStopHudOverlay` từ góc trên trái (`left: 48, top: 22`) sang góc trên phải (`right: 56, top: 22` / Shorts `right: 216, top: 208`) để không bao giờ đè lên logo góc `泉 IZUMI`.
- `apps/opencut/apps/intro/src/lesson/scenes.tsx`: hạ `top` của `DocumentBoard` (`108`), `CardsBoard` (`96`), `VnBoard` thẻ kính mờ (`98`) và `line.bubble` (`102`) xuống dưới vùng logo góc `泉 IZUMI` (`y=24..88`) mà vẫn giữ khoảng cách an toàn trên hộp thoại đáy.
- `apps/opencut/apps/intro/src/lesson/Short.tsx` & `apps/opencut/scripts/vislib/builder.py`: thêm `sprite` theo từng dòng thoại trong `ShortVn` (`short()` gắn sprite `cast(who, text)` khi Fumi/Hana nói; `VnCard` dùng `line.sprite ?? scene.sprite`), sửa lỗi nhân vật nói khác nhưng vẫn hiện hình cô Izumi.
- `apps/opencut/apps/intro/src/lesson/Thumbnail.tsx`: dời cụm tiêu đề `lessonLabel` trên trái (`top: 22`) tránh cắt dấu thanh tiếng Việt ở mép trên; tinh chỉnh đo độ rộng chữ CJK/Latin và khóa `whiteSpace: "nowrap"` cho các dòng ví dụ bảng đen để không rớt 1 ký tự lẻ xuống dòng.
- `apps/opencut/pipeline/1_get_brief.py`, `apps/opencut/pipeline/2_gate_director.py`, `apps/opencut/scripts/vislib/guardrails.py` & `CATALOG.md`: bổ sung trường `accent_duration`/`accent_pos`, chặn accent trỏ bảng (`arrow_*`, `underline_*`, `circle_*`) thiếu `accent_pos` và cảnh báo/chặn `四課`/`八課` thiếu `第` (tránh AivisTTS đọc nhầm `よっか`/`ようか`), đồng thời nhắc rõ yêu cầu tiểu phẩm 3 vai và Hội thoại 3 bước trong `brief.md`.
- Kiểm tra (`test_vislib.py`, `test_phase4.py`, `bun test src/lesson`, `tsc --noEmit`, `2_gate_director.py lessons/minna-12/storyboard.json`): toàn bộ đạt, không render lại video.

### 2026-11-27: đối chiếu bản dựng vòng 3 `minna-12` (`684.1 s`, phân vai 3 người + hội thoại 3 bước + Lottie mới)

- `apps/opencut/lessons/minna-12/`: Coder hoàn thành dựng lại `make_visuals.py` (`25` cảnh, `114` câu thoại), render `minna-12.final.mp4` (`684.1 s`, `-16.1 LUFS`, QC đạt), `minna-12.short.final.mp4` (`34.8 s`, `-16.2 LUFS`, QC đạt), `minna-12.thumb.png`, `layout_report.json` (`25/25` pass, `0` lỗi).
- Director đối chiếu trực tiếp qua `11` khung hình video (`_v3_frames/`) tại `apps/opencut/lessons/minna-12/doi-chieu.md`: xác nhận Lottie `Accent` nằm đúng vị trí và tự biến mất sau khi chạy xong, 3 nhân vật tương tác tự nhiên, và đủ Hội thoại 3 bước (Nghe → Nhắc lại → Đóng vai); ghi nhận `3` vết nhỏ (`line_badge` đè logo góc ở `s16b`, `VnCard` ở cuối Short vẫn hiện sprite cô Izumi khi Fumi nói, mép hộp `drills` chạm nhẹ logo góc).

### 2026-11-27: sửa Lottie `Accent.tsx`, bổ sung phân vai 3 người & hội thoại 3 bước

- `apps/opencut/apps/intro/src/lesson/{Accent.tsx,types.ts,scenes.tsx}` và `apps/opencut/scripts/vislib/{builder.py,effects_menu.py}`: sửa `Accent` tự đặt `durationInFrames` và fade-out mượt khi chạy xong (không còn đóng băng đứng im suốt cảnh), định vị theo nhóm vai trò (`badge_*` cạnh đầu cô, `mic_speak`/`audio_wave` trên góc hộp thoại, `timer_ring`/`countdown_5s` góc bảng, hỗ trợ `accent_duration` & `accent_pos`), không dùng `arrow_*`/`underline_*`/`circle_*` thiếu tọa độ; kiểm đạt `42/42` lesson tests, `tsc --noEmit` và `7/7` `test_vislib.py`.
- Cập nhật quy chuẩn tại `apps/opencut/.claude/skills/soan-bai-video/SKILL.md` và `docs/KICH-BAN-Y-TUONG-VIDEO.md`: mở bài & giảng bài phân vai 3 nhân vật chủ động kiểu *Tiếng Nhật thương mại* (Hana/Fumi gặp rắc rối → cô Izumi gỡ rối), bổ sung **Hội thoại 3 bước** sau ngữ pháp (Nghe trọn vẹn → Nghe & nhắc lại `Shadowing` → Đóng vai `Roleplay`).
- Viết lại `apps/opencut/lessons/minna-12/{y-tuong.md,storyboard.json,minna-12.script.vi.txt,minna-12.description.txt}` (`23` cảnh, `114` câu thoại, qua `2_gate_director.py` `0` lỗi, `0` cảnh báo). Chờ Coder dựng lại.

### 2026-11-27: sửa `Short.tsx` parse furigana ở `note` và hoàn thiện `minna-12` (Thumbnail + Short)

- `apps/opencut/apps/intro/src/lesson/Short.tsx`: bọc `<Jp text={note} />` cho phần `note` của cảnh Grammar trên Short (trước render text thô làm lộ `{...}`), kiểm tra `42/42` lesson tests & `tsc --noEmit` đạt.
- `apps/opencut/lessons/minna-12/`: sửa ví dụ dòng 2 `minna-12.thumb.json` thành `いい → よかったです`, dựng lại `minna-12.thumb.png` và `minna-12.short.final.mp4` (`22.2 s`, `-16.5 LUFS`, QC đạt), kiểm tra trực tiếp ảnh đều sạch, cập nhật `doi-chieu.md` (`5/5` bước hoàn tất).

### 2026-11-27: đối chiếu bản dựng hoàn chỉnh `minna-12` (vòng 2)

- `apps/opencut/lessons/minna-12/`: Coder hoàn thành render trọn gói `minna-12.final.mp4` (`1920x1080`, `619.1 s`, `-16.0 LUFS`, QC đạt), `minna-12.short.final.mp4` (`1080x1920`, `22.2 s`, `-16.5 LUFS`, QC đạt), `minna-12.thumb.png`, `layout_report.json` (`22/22` pass, `0` lỗi, `0` cảnh báo).
- Director kiểm tra trực tiếp video/ảnh và cập nhật `apps/opencut/lessons/minna-12/doi-chieu.md`: toàn bộ lỗi vòng 1 trên video dài (trống `s15_dialogue_full`, rớt chữ `s01`/`s10`, trống cuối `s03`/`s05`, phát âm `第{だい}四課{よんか}`/`第{だい}八課{はちか}`/`「つらい」は`) đã sạch; phát hiện `Short.tsx` dòng 140 render thô `{note}` làm lộ `{さむ}`/`{れいがい}` trên Short và `minna-12.thumb.json` dòng 2 rớt chữ `た`.

### 2026-11-27: đối chiếu và vá lỗi bản dựng `minna-12` (Director + mẫu Remotion)

- `apps/opencut/apps/intro/src/lesson/scenes.tsx`: sửa `Dialogue` phân trang bám `beats` và hiện ngay đầu trang (khắc phục cảnh `s15_dialogue_full` trống bong bóng), ẩn sprite cô Izumi ở `BoardStage` khi cảnh `dialogue` chỉ gồm nhân vật `cast/`; bổ sung `fitText` + `whiteSpace: "nowrap"` cho `Title` và tiêu đề cột `Column`/`Compare`, cùng `fitText` cho `Grammar` `result` và nền mờ trắng cho `note` (`42/42` lesson tests & `tsc --noEmit` đạt).
- `apps/opencut/lessons/minna-12/`: ghi nhận `7` điểm lệch ở `doi-chieu.md`; vá `storyboard.json` + `minna-12.script.vi.txt` (rút gọn chữ chống rớt 1 chữ lẻ ở `s01`/`s06`/`s08`/`s11`, giữ `bubble` câu chốt cuối cảnh `s03`/`s05`, sửa cách viết `第{だい}四課{よんか}`/`第{だい}八課{はちか}` cho TTS) qua `2_gate_director.py`, và cập nhật quy chuẩn vào `docs/KICH-BAN-Y-TUONG-VIDEO.md`. Chờ Coder cập nhật `make_visuals.py` và dựng lại.

### 2026-11-27: thêm tài liệu tổng hợp cấu trúc, quy trình và chức năng Izumi Studio

- Thêm [docs/HUONG-DAN-IMEJI-STUDIO.md](docs/HUONG-DAN-IMEJI-STUDIO.md): tổng hợp kiến trúc repo gộp (`hub`, `apps/opencut`, `packages/line_cut`, `packages/izumi_blender`, `services/imeji`, `services/textts`), quy trình làm video chuẩn 6 bước tách vai director/coder, và đầy đủ chức năng + kho tài nguyên (34 Lottie xanh biển nhạt, 10 video B-roll/Loop, 9 mockup UI, 13 overlay, 11 SFX, 7 prop `.glb`).

### 2026-11-27: nhập 7 video B-roll/Loop và 9 mockup UI vào pipeline

- Chuyển đổi và nhập 7 clip từ `ADM\Thiết kế\Asset` qua `ffmpeg` (bỏ tiếng `-an`, bản `16x9` `1280×720` và `9x16` `720×1280`, ngoài git): `loop_gradient_soft.mp4`, `loop_classroom_sunbeams.mp4`, `broll_sakura_walk.mp4`, `broll_clinic_waiting.mp4`, `broll_ticket_gate.mp4`, `broll_supermarket_checkout.mp4`, `broll_office_typing.mp4`.
- Nhập 9 mockup UI (`1376×768`) vào `services/imeji/assets/illustrations/mockups/` (ngoài git).
- Đăng ký `BG.*` mới và `MOCKUPS` trong `apps/opencut/scripts/vislib/{presets.py,__init__.py,CATALOG.md}`, `apps/opencut/assets/video/CREDITS.md` và `apps/opencut/scripts/test_vislib.py`.

### 2026-11-27: nhập 2 clip B-roll & Ambient Loop mới (`broll_sakura_walk`, `loop_lofi_desk_night`)

- Chuyển đổi từ `ADM\Thiết kế\Asset` qua `ffmpeg` (tắt tiếng `-an`, nén H.264 `yuv420p` bản `16x9` `1280×720` và crop `9x16` `720×1280`): `apps/opencut/assets/video/broll/{16x9,9x16}/broll_sakura_walk.mp4` và `apps/opencut/assets/video/loops/{16x9,9x16}/loop_lofi_desk_night.mp4` (ngoài git).
- Đăng ký `BG.SAKURA_WALK`, `BG.DESK_NIGHT` trong `apps/opencut/scripts/vislib/presets.py`, cập nhật `CATALOG.md` và `apps/opencut/assets/video/CREDITS.md`.

### 2026-11-27: sửa vị trí `Accent` cho Shorts `9:16` và CTA Outro

- `apps/opencut/apps/intro/src/lesson/Accent.tsx`: tự căn theo `SHORTS_SAFE` khi `width < height` (tránh lệch khỏi khung dọc `1080×1920`), đặt `subscribe_cta_vi` ở giữa đáy vùng an toàn, và phủ hết chiều cao `9:16` cho overlay toàn khung (`sparkle_ambient_loop`).
- Bổ sung kiểm thử 18 `accent` mới tại `apps/opencut/apps/intro/src/lesson/validate.test.ts` và `apps/opencut/scripts/test_vislib.py`.

### 2026-11-27: tự quét asset

- `scripts/vislib/asset_index.py`: quét ảnh nền, B-roll, intro/outro, nhân vật, minh họa, nhạc, đồ 3D. Brief thêm mục 9 và sinh `build/assets.md`; lệnh `python -m scripts.vislib assets` in cùng danh sách.
- Thư mục `izumi-vn/izumi_<tên>/` mới dùng được ngay làm `outfit`.

### 2026-11-27: thử nghiệm style ở `workspace/`, kiểm asset trên GitHub Actions

- Skill `1-clone-all` (bản repo và bản toàn cục): chỉ ghi vào `workspace/style_clones/<style_id>/`; đưa vào `apps/intro/src/` là bước riêng, phải đấu nối trong cùng việc.
- `test_assets.py`: thư mục style mới trong `src/styles/` phải được lesson gọi.
- `.github/workflows/assets.yml` chạy test khi push `main` và khi có PR. Chỉ báo đỏ, chưa bật branch protection.

### 2026-11-27: skill `1-clone-all` trỏ vào repo gộp

- `apps/opencut/.agents/skills/1-clone-all/SKILL.md`: đổi mọi đường dẫn từ repo đã đóng băng `D:\AI\OPENCUT` sang `D:\AI\izumi-studio\apps\opencut`; script trích khung hình gọi bản trong repo.

### 2026-11-27: chặn asset làm dở

- `apps/opencut/scripts/test_assets.py`: component trong `styles/*` phải được lesson dùng hoặc ghi vào `apps/intro/src/styles/chua-dung.json`; tài liệu director không được mời dùng thứ chưa nối; overlay phải khai đủ chỗ và được vẽ.
- `.githooks/pre-commit` chạy test này. Mỗi bản clone bật một lần: `git config core.hooksPath .githooks`.
- Thêm định nghĩa "xong" vào `video-pipeline.md` và skill `1-clone-all`; sửa mẫu `y-tuong.md`, đánh dấu "chưa dùng được" trong `docs/KICH-BAN-Y-TUONG-VIDEO.md`.

### 2026-11-27: prompt director chọn overlay và accent cho từng cảnh

- Brief (`pipeline/1_get_brief.py`) thêm mục 8: 13 overlay, 34 accent, khi nào dùng, số lần đã dùng (`scripts/vislib/effects_menu.py`); skill `tach-vai-video` và `video-pipeline.md` yêu cầu director chọn.
- `storyboard.json` nhận `accent`, `accent_anchor`; gate chặn tên accent sai, cảnh báo (không chặn) khi bài dùng ít hiệu ứng, và ghi lựa chọn vào `filtered_api_docs.md` cho coder. `L.conv` nhận `accent`/`accent_at`.
- Không khóa số lượng asset: danh sách accent (`guardrails.py`, `validate.ts`, brief, gate) đọc từ `public/lottie/`; `AccentKind` là `string`; `Accent.tsx` tự tính khung theo tỉ lệ file, đuôi `_loop` thì lặp.

### 2026-11-27: tạo 28 Lottie xanh biển nhạt theo bộ prompt

- `apps/opencut/apps/intro/scripts/make_lottie.py`: viết lại để sinh đủ 28 file vào `public/lottie/` (làm lại 10 file cũ, thêm 18 file mới; 60 fps, chỉ shape layer, không asset/text/expression). Đã xem ảnh khung hình bằng `lottie-web` trên Edge headless, chưa render trong video.
- Đăng ký 18 tên mới làm `accent` (`types.ts`, `validate.ts`, `vislib` + `CATALOG.md`); `Accent.tsx` thêm kích thước riêng, lặp cho file loop, phủ toàn khung cho `sparkle_ambient_loop`.

### 2026-11-27: xuất bộ prompt chi tiết 28 file Lottie xanh biển nhạt IMEJI

- Thêm [docs/PROMPT-LOTTIE-2026-11-27.md](docs/PROMPT-LOTTIE-2026-11-27.md): quy chuẩn vector/màu sắc xanh biển nhạt (`#eff6ff`–`#1e3a8a`) và 28 prompt chi tiết (sửa 10 file Lottie cũ bị lệch tím/hồng, lỗi canvas `1280×720` của `timer_ring.json`, nâng `30fps` → `60fps`, cắt đuôi trống `badge_sweat.json`; bổ sung 18 file mới cho cảm xúc VN, chú thích ngữ pháp, quiz/Shorts và overlay).

### 2026-11-26: bỏ quy tắc bắt buộc hiện 2 nhân vật khi cô Izumi giảng bài một mình

- `apps/opencut/apps/intro/src/lesson/scenes.tsx`: bỏ fallback tự chèn `cast/hana/hana_office/O01_neutral.png` đứng sau trong `Vn` và `BoardStage`; chỉ hiện người nghe khi cảnh thực sự có nhân vật khác đối thoại hoặc truyền rõ `listenerSprite`.
- Cập nhật quy chuẩn tại `apps/opencut/.claude/skills/soan-bai-video/SKILL.md` và `docs/KICH-BAN-Y-TUONG-VIDEO.md`; cập nhật ghi chú `apps/opencut/lessons/minna-12/storyboard.json` (và khởi tạo ý tưởng/kịch bản `minna-12` qua cổng `2_gate_director.py`, chưa commit).

### 2026-11-26: giữ phần intro logo IZUMI project không có nhạc nền

- `apps/opencut/scripts/lesson_audio.py`: thêm tham số `bgm_delay_s` / `--bgm-delay` để giữ im lặng nhánh BGM trong đoạn intro logo và fade-in mượt (`0.4 s`) khi vào video chính.
- `apps/opencut/pipeline/4_build.py` và `apps/opencut/scripts/lesson_jobs.py`: truyền `--bgm-delay 6` (khớp `brand_intro.INTRO_SECONDS = 6.0`) cho bước `mix` video dài; giữ nguyên `short mix` vì Shorts nối intro dọc sau khi mix.
- `apps/opencut/scripts/test_phase4.py`: bổ sung test kiểm tra cờ `--bgm-delay` và đo âm lượng thực tế qua FFmpeg `volumedetect` (`7/7` `test_phase4`, `61/61` `test_lesson_jobs`).

### 2026-11-26: thêm 2 bản BGM Lyria mới (`lyria_starry_night_drift.mp3`, `lyria_morning_science_lab.mp3`)

- Đổi tên theo chuẩn `lyria_*` và chuyển `Starry Night Drift.mp3` (179 s) → `apps/opencut/assets/audio/bgm/lyria_starry_night_drift.mp3`, `Morning_Science_Lab.mp3` (63 s) → `apps/opencut/assets/audio/bgm/lyria_morning_science_lab.mp3` (file `.mp3` nằm ngoài git theo `apps/opencut/.gitignore`).
- Ghi nhận vào `apps/opencut/assets/audio/CREDITS.md` và `apps/opencut/CREDITS.md`.

### 2026-11-26: chốt BGM chính thức dùng Google Lyria, AI âm thanh chỉ tạo SFX

- Chuyển 6 bản BGM Google Lyria (`lyria_*.mp3`) vào `apps/opencut/assets/audio/bgm/`, cập nhật `apps/opencut/assets/audio/CREDITS.md`, `apps/opencut/CREDITS.md` và `hub/izumi/machine.py` (`DEFAULT_DATA`).
- Cập nhật pipeline OpenCut (`scripts/lesson_audio.py`, `scripts/imeji_v2.py`, `pipeline/2_gate_director.py`, `pipeline/2b_gen_assets.py`, `pipeline/4_build.py`, `pipeline/1_get_brief.py`, `scripts/lesson_jobs.py`): bỏ tự động sinh BGM qua IMEJI v2, luôn chọn BGM Google Lyria trong `assets/audio/bgm/lyria_*.mp3` (hỗ trợ mood/track string trong `storyboard.json` và `--mood`), từ chối `bgm` dạng prompt/dict ở Stage 2, và đổi mẫu ghi công sang Google Lyria.
- Giới hạn AI âm thanh IMEJI v2 chỉ dùng cho sound effect (SFX): vô hiệu hóa `imeji_audio_generate_music` trong `services/imeji/imeji/mcp_server.py` (`BGM_POLICY_DISABLED`), chuyển WebUI (`services/imeji/imeji/v2/api/webui.py`) sang chỉ tạo SFX, cập nhật mô tả route `/audio/music`, `apps/opencut/izumi.commands.json`, `apps/opencut/CLAUDE.md`, `apps/opencut/.agent/rules/video-pipeline.md` và `.claude/skills/soan-bai-video/` (đồng bộ qua `izumi commands --write-skill`). Chưa commit.

### 2026-11-26: tích hợp bộ asset mới (Lottie, Overlays, Thumbnails, Blender GLB props) vào pipeline

- Mở rộng `ACCENTS` (`16` Lottie) và `OVERLAY_KINDS` (`bokeh_warm`, `magical_transition`, `grid_notebook`, `washi_paper`) đồng bộ trên Python (`scripts/vislib/guardrails.py`, `presets.py`, `__init__.py`, `CATALOG.md`) và Remotion (`apps/intro/src/lesson/types.ts`, `validate.ts`, `Accent.tsx`, `scenes.tsx`).
- Thêm junction `izumi-thumbs`, `hana-thumbs` (`hub/izumi/machine.py`) cùng `THUMBS` preset trong `vislib` và cập nhật `.gitignore` cho `.glb`/`.gltf`/`.obj`/`.fbx`/`.blend` trong `packages/izumi_blender/assets/`.
- Tích hợp 7 model `.glb` (`bento_box`, `ic_card`, `lantern_chochin`, `ramen_bowl`, `smartphone`, `study_desk`, `torii_mini`) vào `packages/izumi_blender/blender/shot.py` kèm chuẩn hóa tâm/tỉ lệ mesh.
- Sửa assertion `Path(out_path).exists()` trong `apps/opencut/scripts/test_vislib.py` và bổ sung test; kiểm tra đạt `bun test` (42/42), `tsc --noEmit`, `hub/tests` (84 tests OK, 1 skipped), `test_vislib` + `test_vislib_v2_short` (10 tests OK) và `izumi contracts` (0 lệch).

### 2026-11-26: cập nhật nguyên tắc sư phạm giảng ngữ pháp cho skill tạo video

- Cập nhật `.claude/skills/soan-bai-video/SKILL.md` (đảo Nhịp 1–2 sang dẫn từ tình huống thực tế & bản chất trước công thức, bổ sung mục "Nguyên tắc sư phạm khi giải thích ngữ pháp" gồm vai giáo viên ngoại ngữ giàu kinh nghiệm và 10 quy tắc bắt buộc), `references/maguro-framework.md` (tích hợp khung 9 bước Magurohead theo thứ tự Tình huống & Bản chất → Công thức kèm bảng ánh xạ kỹ thuật lời nói), `.claude/skills/tach-vai-video/SKILL.md`, `.agent/rules/video-pipeline.md`, `pipeline/1_get_brief.py` (thêm mục 7 checklist sư phạm vào `build/brief.md`) và `docs/KICH-BAN-Y-TUONG-VIDEO.md`. Trên máy tạo Junction `soan-bai-video`, `tach-vai-video` từ `~/.gemini/config/skills/` trỏ về `.claude/skills/`. Chưa commit.

### 2026-11-26: dựng lại và đối chiếu Minna 19 (`495,2 s`)

- Cập nhật `apps/opencut/lessons/minna-19/make_visuals.py` theo `storyboard.json` 20 cảnh (99 câu thoại: thêm hội thoại tổng hợp `s15_dialogue` và 4 câu đặt câu nhanh `s16_drills`), qua `3_gate_coder.py`.
- Dựng qua `pipeline/4_build.py lessons/minna-19` (`REMOTION_CONCURRENCY=2`): `minna-19.final.mp4` 495,2 s (QC đạt, 24/24 cảnh DOM audit 0 lỗi), `minna-19.thumb.png`, `minna-19.short.final.mp4` 19,0 s (QC đạt).
- Ghi đối chiếu mới vào `apps/opencut/lessons/minna-19/doi-chieu.md` (phát hiện 4 điểm lệch: logo góc đè tiêu đề `SceneFrame`, ảnh Sumo cũ có dây dựng đứng, Short thiếu 2 ví dụ + câu hỏi, ngắt dòng lẻ ở `Dialogue`).
- Sửa các điểm lệch trong code & kịch bản: dịch `Heading` của `SceneFrame` (`apps/opencut/apps/intro/src/lesson/theme.tsx`) tránh logo góc `泉 IZUMI`, thêm `textWrap: "balance"` cho bong bóng `Dialogue` (`apps/opencut/apps/intro/src/lesson/scenes.tsx`), và bổ sung `image_prompts` cho ảnh Sumo trong `lessons/minna-19/storyboard.json`. Chưa render lại.

### 2026-11-26: nhập lô asset mới (Lottie, GLB props, Thumbnail portraits, Overlays)

- Nhập 13 file Lottie (chuẩn hóa tên `badge_aha.json`, `badge_question.json`) vào `apps/opencut/apps/intro/public/lottie/`.
- Nhập 7 model 3D `.glb` (`prop_*`) vào `packages/izumi_blender/assets/props/`.
- Nhập 6 ảnh bust-up/pose anime của Izumi (đổi tên `izumi_surprise.png`) vào `services/imeji/assets/characters/izumi/thumbnails/`, 1 ảnh Hana vào `services/imeji/assets/characters/hana/thumbnails/`, và 4 file texture/bokeh vào `services/imeji/assets/illustrations/overlays/`. Chưa commit.

### 2026-11-26: xuất danh sách asset hình ảnh cần bổ sung

- Thêm [docs/ASSET-CAN-TAO-2026-11-26.md](docs/ASSET-CAN-TAO-2026-11-26.md): tổng hợp quy chuẩn kỹ thuật, danh sách sticker/icon, nhân vật cast (Fumi/Hana mở rộng + nhân vật nam), B-roll/ambient loop, Lottie, mockup UI, portrait thumbnail và 3D props `.glb` kèm prompt mẫu để bàn giao generate. Chưa commit.

### 2026-11-26: xóa tài nguyên lỗi thời

- `.github/` của `apps/opencut` và `services/textts` (GitHub không đọc thư mục con). Giữ `media-deps.yml` vì
  `crates/media/setup` dẫn tới nó là công thức dựng FFmpeg đã ghim.
- Script background service cũ của OpenCut (thay bằng `hub`), biến `R2_BUCKET` trong `.env.example`.
- Người dùng không cần Docker: xóa `Dockerfile`, `compose.yaml`, `.dockerignore` của OpenCut và `apps/intro/bun.lock`.
- Giữ `.agents/skills/remotion-*` (Antigravity đọc).

### 2026-11-26: sửa bước IMEJI và shot Blender trong `4_build.py`

- IMEJI chạy cả khi chỉ khai báo `image_prompt`/`sfx_prompts` theo cảnh.
- Shot Blender xuất vào `apps/intro/public/blender-shots/<bài>/`, không dựng lại khi không đổi; cách dùng ghi ở
  `video-pipeline.md`. Chưa dựng shot thật, chưa commit.

### 2026-11-26: gộp quy trình làm video thành một

- Tài liệu duy nhất: `apps/opencut/.agent/rules/video-pipeline.md`. Thêm `AGENTS.md` (gốc repo và `apps/opencut`)
  cho Antigravity; `make-video.md` chỉ còn trỏ về.
- Đường dựng duy nhất `pipeline/4_build.py` (gồm intro logo, logo góc). Mới thử `--dry-run` và test, **chưa dựng thật**. Người dùng đã duyệt giữ.
- Xóa `pipeline/WORKFLOW.md`, skill `ap-dung-skill-video`; script một lần trong `lessons/` chuyển vào `lessons/_archive/`.
- Trên máy: `ap-dung-skill-video` toàn cục chuyển sang `~/.gemini/config/skills_archive/`; `1-clone-all` trỏ về repo gộp.
  Thêm quy tắc không tạo pipeline mới khi chưa được phép (`CLAUDE.md`, `AGENTS.md`, `video-pipeline.md`).
  Project Antigravity đang trỏ `D:\AI\OPENCUT` cần người dùng mở lại bằng `D:\AI\izumi-studio`.

### 2026-11-26: đúc kết phiên Minna 19–21 vào hướng dẫn, dừng dựng

- Người dùng hủy việc dựng tiếp: Minna 19 có bản render cũ (339,7 s, chưa có logo), 20 và 21 chưa dựng.
- Skill `tach-vai-video`, `apps/opencut/CLAUDE.md`: độ dài kịch bản, một bên giữ vai coder, hook theo đường dẫn
  tương đối, nhận diện kênh. Commit các thay đổi của phiên này (không gồm `hub/`, `packages/izumi_blender/`,
  `start-izumi.cmd` đang dở từ trước). Các mục dưới ghi "Chưa commit" về video-coder, textts, vislib đã nằm trong commit này.

### 2026-11-26: kéo dài Minna 19–21, sửa khoảng nghỉ textts, thêm bước nhận diện kênh

- `services/textts/server.py`: `DialogueRequest` nhận `timing` (trước bị bỏ qua); `tests/test_request_timing.py`.
  185/186 test đạt, 1 lỗi cp1252 ở `test_cli_roundtrip_json`. `izumi contracts` 0 lệch.
- Kịch bản Minna 19, 20, 21 thêm hội thoại tổng hợp và quiz 4 câu (99/104/94 dòng), qua gate director. Chờ duyệt.
- Skill `soan-bai-video`: thêm `brand_intro.py concat` và `apply` vào các bước render. Bản render Minna 19 cũ
  chưa có intro logo và logo góc. Chưa commit.

### 2026-11-26: render Minna 19 bằng agent `video-coder`

- `lessons/minna-19/`: video 339,7 s và Short 12,1 s, QC video đạt (ngoài git). Dưới mục tiêu 480 s.
- Sửa `scripts/vislib/`, `apps/intro/src/lesson/` (thành phần cho kịch bản, danh sách SFX); textts tự thêm cách đọc vào `readings.yaml`.
- Lỗi chưa sửa: textts bỏ qua `timing` do `opencut_ptc.py` gửi. Chưa commit.

### 2026-11-26: agent `video-coder` và chặn đọc ý tưởng theo `agent_type`

- `.claude/agents/video-coder.md` (hook trong frontmatter); `hook_guard.py` nhận `agent_type`, chặn thêm lệnh quét
  hàng loạt và `Grep` trên thư mục chứa file director; thêm test (`scripts/test_phase4.py`, 4 đạt).
- `CLAUDE.md`, `apps/opencut/CLAUDE.md`, skill `tach-vai-video`, `soan-bai-video`, `video-pipeline.md`, `status.py`
  sửa theo quy trình subagent. Chưa chạy thử với subagent `video-coder` thật. Chưa commit.

### 2026-11-26: vai coder chuyển sang subagent

- Người dùng đổi quy trình: coder chạy bằng subagent. Đã giao Minna 19 (tới preview, chưa render). `CLAUDE.md` và skill `tach-vai-video` chưa sửa theo. Chưa commit.

### 2026-11-26: ý tưởng bài giảng Minna 19, 20, 21 (vai director)

- `apps/opencut/lessons/minna-{19,20,21}/y-tuong.md` (ngoài git). Đã duyệt. Mỗi bài có `storyboard.json` và `<tên>.script.vi.txt`, qua `2_gate_director.py`. Chờ phiên coder; chưa lồng tiếng, chưa dựng, chưa commit.

### 2026-11-26: bổ sung Stage 2b (`2b_gen_assets.py`) và Blender shots vào `pipeline/4_build.py`

- `apps/opencut/pipeline/4_build.py` & `apps/opencut/.agent/rules/video-pipeline.md`: tự động chạy `2b_gen_assets.py` khi `storyboard.json` có `bgm`/`image_prompts`/`sfx_prompts` và dựng các file `blender_shots/*.json` (qua `izumi_blender`) trước `make_visuals`/`scenes`. Chưa commit.

### 2026-11-26: mở rộng `izumi_blender` với đồ vật 3D (`props`) và ánh sáng/hạt môi trường (`atmosphere`)

- `packages/izumi_blender/blender/shot.py`: bổ sung `props` 3D minh họa (`mug`, `book`, `clock`, `sign`, `box` hoặc import `.glb`/`.obj` kèm chuyển động `spin`/`bob`) và `atmosphere` (9 preset ánh sáng `morning`, `sunset`, `night`, `warm_studio`, `dramatic`, `cheerful`, `melancholy`, `business`, `winter`; 6 loại hạt `sakura`, `dust`, `rain`, `snow`, `sparkle`, `confetti`; và 9 `mood` theo tâm trạng bài giảng).
- Thêm ví dụ `packages/izumi_blender/examples/cafe_props.json` và cập nhật `packages/izumi_blender/README.md`. Chưa commit.

### 2026-11-26: nâng cấp Hub điều khiển trung tâm (giao diện phong cách Magnific)

- `hub/izumi/dashboard.html`: thiết kế lại toàn bộ giao diện điều khiển theo phong cách tối hiện đại (lấy cảm hứng từ Magnific): thanh bên trái (Sidebar), Hero Search + Command Palette (`Ctrl+K`), Quick Tool Tiles cho từng dịch vụ (`textts`, `imeji`, `imeji_v2`, `lesson_jobs`, `blender`), Command Runner gọi trực tiếp 69+ lệnh từ danh mục, quản lý thư mục `lessons/` (Archive/Dry-run), **tab Tài sản (Assets)** duyệt ảnh theo thư mục, xem lớn Lightbox, xóa file hoặc duyệt QC qua IMEJI DB, và bảng Hệ thống (Capacity, Git Repos, Junctions, Contracts, Doctor, MCP Gateway).
- `hub/izumi/server.py` & `hub/tests/test_server.py`: bổ sung các API quản trị (`/api/contracts`, `/api/machine`, `/api/links/fix`, `/api/lessons`, `/api/lessons/archive`, `/api/lessons/restore`, `/api/assets`, `/api/assets/file`, `/api/assets/delete`) và unit test tương ứng.
- Thêm `start-izumi.cmd` ở gốc repo (`D:\AI\izumi-studio\start-izumi.cmd`) để mở nhanh Hub từ thư mục gốc. Chưa commit.

### 2026-11-26: tách vai director / coder thành quy trình chuẩn

- `CLAUDE.md` (mục 10), `apps/opencut/CLAUDE.md` (mục 7), đầu skill `soan-bai-video` và mô tả skill `tach-vai-video`:
  mọi video bài giảng mới đi qua director (`status.py --init` → `KICH-BAN-Y-TUONG-VIDEO.md` → `y-tuong.md`, xin duyệt →
  `1_get_brief.py` → `storyboard.json` → `2_gate_director.py`) rồi coder (`IZUMI_ROLE=coder`, `3_gate_coder.py`).
- Cả hai vai bắt buộc đọc toàn bộ `apps/opencut/.agent/rules/video-pipeline.md` (Claude Code không tự nạp `.agent/rules/`);
  file đó cũng ghi tách vai là chuẩn.
- Lý do: phiên soạn Minna Bài 19 đã đi đường tắt (viết thẳng `make_visuals.py` từ giáo trình) vì chưa có chỗ nào ghi
  tách vai là bắt buộc. Chưa có chặn bằng code (`L.save()` chưa kiểm `y-tuong.md` đã duyệt). Chưa commit.

### 2026-11-26: nâng giới hạn tạo âm thanh IMEJI v2 lên 90s & nút Tạo lại BGM/SFX

- `services/imeji/imeji/v2/api/schemas.py` (`AudioSFXRequest.duration_sec` nâng `le=90.0` đồng bộ với Music) và `api/webui.py` (nâng `max="90"` cho ô nhập thời lượng, thêm nút **Tạo lại** BGM/SFX với seed mới + `use_cache=false`). Chưa commit.

### 2026-11-26: bổ sung preset góc quay & motion blur cho `izumi_blender`

- `packages/izumi_blender/blender/shot.py`: thêm 6 preset góc quay `camera.preset` (`dolly_in`, `low_angle`, `top_down`, `dutch_tilt`, `whip_pan`, `dolly_zoom`), keyframe `pitch`/`roll`/`lens`, và bật `motion_blur` (EEVEE `use_motion_blur` + `motion_blur_shutter`).
- Thêm `packages/izumi_blender/examples/hook_drama.json`; cập nhật `packages/izumi_blender/README.md` và `docs/KICH-BAN-Y-TUONG-VIDEO.md`. Chưa commit.

### 2026-11-26: bổ sung kho SFX IMEJI v2 & đấu nối hiệu ứng Genshin vào `vislib`

- Sinh 6 SFX mới qua IMEJI v2 (`dsp_synth`) vào `apps/opencut/assets/audio/sfx/`: `camera_shutter.wav`, `sub_bass_drop.wav`, `ui_window_snap.wav`, `anime_speed_whoosh.wav`, `ethereal_swell.wav`, `impact_flash_hit.wav`; cập nhật `scripts/lesson_audio.py` và `enrichment.py` (`SFX_KINDS`).
- Đấu nối 7 overlay hiệu ứng (`cinema_letterbox`, `white_flash`, `god_ray`, `luminous_ribbon`, `speedlines`, `impact_flash`, `camera_viewfinder`) vào `OverlaySpec`/`SceneOverlay` (`types.ts`, `validate.ts`, `scenes.tsx`), `presets.py` (`OVERLAY`), `builder.py` (`L.vn`/`L.conv` nhận `overlay`/`sfx`), và `scripts/vislib/CATALOG.md` để editor AI tra cứu dùng ngay. Chưa commit.

### 2026-11-26: phân tích & tích hợp bộ công cụ style `genshin_teyvat_style`

- Reverse-engineer teaser *"Teyvat Style: Songs of Hazy Summer Nights"* (`1920x1080`, `60fps`) thành `apps/opencut/workspace/style_clones/genshin_teyvat_style/{blueprint.json,analysis.md}` và `apps/opencut/style_recipes/genshin_teyvat_style.yaml`.
- Thêm module Python + FFmpeg thuần stdlib `apps/opencut/scripts/cloned_styles/genshin_teyvat_style_ffmpeg.py` (`fit_to_16_9`, `apply_summer_pastel_grade`, `apply_polaroid_frame`, `apply_vertical_split_reveal`) và `genshin_teyvat_style_props.py`.
- Thêm bộ component Remotion `apps/opencut/apps/intro/src/styles/genshin_teyvat_style/` (`CameraViewfinderOverlay`, `VerticalStripPortal`, `ShutterFlash`, `PolaroidSnapshotCard`, `HalftoneTiltedCard`, `MagazineSplitScene`).
- Cập nhật `docs/KICH-BAN-Y-TUONG-VIDEO.md` và `apps/opencut/pipeline/templates/y-tuong.md`. Chưa commit.

### 2026-11-26: phân tích & tích hợp bộ công cụ style `genshin_citlali`

- Reverse-engineer trailer Genshin Impact *"Citlali: The Gaze of the Stars"* (`1920x1080`, `60fps`) thành `apps/opencut/workspace/style_clones/genshin_citlali/{blueprint.json,analysis.md}` và `apps/opencut/style_recipes/genshin_citlali.yaml`.
- Thêm module Python + FFmpeg thuần stdlib `apps/opencut/scripts/cloned_styles/genshin_citlali_ffmpeg.py` (`fit_to_16_9`, `apply_synthwave_grade`, `apply_impact_flash`, `apply_retro_window_pip`, `apply_iris_wipe_transition`) và `genshin_citlali_props.py`.
- Thêm bộ component Remotion `apps/opencut/apps/intro/src/styles/genshin_citlali/` (`PopWindowPullback`, `StripedIrisWipe`, `SpeedlinesOverlay`, `ImpactFlash`, `SynthwaveGridBackdrop`).
- Cập nhật `docs/KICH-BAN-Y-TUONG-VIDEO.md` và `apps/opencut/pipeline/templates/y-tuong.md` với ý tưởng edit `genshin_citlali`. Chưa commit.

### 2026-11-26: phân tích & tích hợp bộ công cụ style `genshin_vodyanitsa`

- Reverse-engineer trailer Genshin Impact *"Vodyanitsa: Tonight, We Sink as One"* thành hồ sơ `apps/opencut/workspace/style_clones/genshin_vodyanitsa/{blueprint.json,analysis.md}` và `apps/opencut/style_recipes/genshin_vodyanitsa.yaml`.
- Thêm module Python + FFmpeg thuần stdlib `apps/opencut/scripts/cloned_styles/genshin_vodyanitsa_ffmpeg.py` (letterbox 2.39:1, 3 preset màu `ice_bloom`/`noir_rim`/`deep_teal`, eye-blink POV, tán sắc RGB, chớp trắng `fadewhite`) và `genshin_vodyanitsa_props.py`.
- Thêm bộ component Remotion `apps/opencut/apps/intro/src/styles/genshin_vodyanitsa/` (`EyeBlinkReveal`, `WhiteFlashDissolve`, `CinemaLetterbox`, `GodRaySpotlight`, `LuminousRibbon`, `ChromaticPulse`, các scene template).
- Cập nhật `docs/KICH-BAN-Y-TUONG-VIDEO.md`, `apps/opencut/pipeline/templates/y-tuong.md` (bổ sung bảng/gợi ý hiệu ứng `genshin_vodyanitsa`) và thêm **Bước 0 (`y-tuong.md`)** vào `apps/opencut/.agent/rules/video-pipeline.md`. Chưa commit.

### 2026-11-26: tách vai director / coder cho video bài giảng

- `apps/opencut/pipeline/templates/`: mẫu `y-tuong.md` (ý đồ riêng của director, viết trước `1_get_brief`) và
  `doi-chieu.md` (điểm lệch giữa bản dựng và ý tưởng, mỗi điểm lệch là lỗ hổng của kịch bản).
- `apps/opencut/pipeline/status.py lessons/<ten> [--init] [--json]`: in 5 bước (y-tuong, brief, storyboard,
  make_visuals, doi-chieu), bước hiện tại, vai làm tiếp và lệnh tiếp theo. Đăng ký lệnh `opencut.lesson_status`
  trong `izumi.commands.json` (`izumi contracts`: 28 khớp, 0 lệch).
- Chặn coder đọc ý tưởng: `hook_guard.py` chặn Read/Grep/Glob/Bash/PowerShell chạm `y-tuong.md`, `doi-chieu.md`,
  `KICH-BAN-Y-TUONG-VIDEO.md` khi `IZUMI_ROLE=coder` (matcher PreToolUse trong `.claude/settings.json` mở rộng);
  `3_gate_coder.py` báo lỗi nếu `make_visuals.py` nhắc `y-tuong`/`doi-chieu`.
- Kiểm: status chạy trên `Minna-15-short-1` và qua `izumi call`; hook trả exit 2 khi coder đọc y-tuong, 0 khi không
  đặt vai; gate coder bắt tham chiếu. Chưa commit.
- Skill `apps/opencut/.claude/skills/tach-vai-video/SKILL.md`: `/tach-vai-video director <bài>` (y-tuong → brief →
  storyboard → gate director, in lệnh mở phiên coder) và `/tach-vai-video coder <bài>` (kiểm `IZUMI_ROLE=coder`,
  chỉ đọc storyboard + filtered_api_docs, chỗ mơ hồ ghi `build/cau-hoi-coder.md`); nội dung soạn bài theo
  soan-bai-video.

### 2026-11-26: tài liệu ý tưởng kịch bản, góc quay & hiệu ứng theo giáo trình

- Thêm `docs/KICH-BAN-Y-TUONG-VIDEO.md`: tổng hợp định hướng kịch bản, góc quay/bố cục và hiệu ứng cho 3 giáo trình (Minna no Nihongo, TRY! N2, Tiếng Nhật thương mại) kèm phân tích cấu trúc kịch bản NHK WORLD-JAPAN (Bài 18) và cách ánh xạ vào bài giảng Minna no Nihongo. Chưa commit.

### 2026-11-26: dự án mở rộng Blender, bước B0 và B1

- Cài Blender 4.5.17 LTS portable (SHA-256 khớp trang chính thức) vào `data/tools/blender/` và VRM Add-on 4.10.5.
- Gói mới `packages/izumi_blender`: `cli.py` (thư viện chuẩn: `check`, `install`, `shot`), script trong Blender
  `blender/check.py`, `blender/shot.py` (shot 2.5D: lớp ảnh theo độ sâu, máy quay Bezier, xóa phông, nhân vật on twos),
  `izumi.commands.json`, ví dụ `examples/b0_office.json`. Đo B0: 0,107 giây/khung 1080p.
- Hub: repo `izumi_blender` (MONO_PATHS), dịch vụ `blender` (kind tool, CLI manifest), `Registry.blender_bin()` và
  `{blender_bin}`, `izumi doctor` kiểm Blender; test hợp đồng thêm `blender` vào nhóm tắt.
- `docs/VROID-NHAN-VAT.md`: thông số dựng Hana, Fumi, Izumi bằng VRoid Studio (người dùng tự làm), nơi lưu `.vrm`;
  `.gitignore` chặn `*.vrm`, `*.vroid` trong assets. Chưa commit.

### 2026-11-26: nghiên cứu dự án mở rộng Blender (hướng video kiểu anime)

- `docs/BLENDER-MO-RONG.md`: Blender chạy headless như công cụ của hub (CLI manifest, không cổng), Remotion vẫn ghép chữ
  và bảng; ba hướng (2.5D tấm ảnh, nhân vật 3D toon VRM, Grease Pencil); nhép miệng dùng lại `visemes.ts`; ghim
  Blender 4.5 LTS; lộ trình B0–B5. Chưa cài, chưa viết code, chưa commit.
- Bổ sung mục 9–10: cách làm nhân vật 3D bớt "nhựa" (toon cắt cứng, SDF mặt, bản đồ ngưỡng bóng, viền, cử động
  on twos/threes 24 fps, nhép miệng 3 khẩu hình) và chi phí model 3D cho 3 nhân vật (VRoid tự làm, đặt làm, AI 3D).

### 2026-11-26: nâng chất lượng hình và cổng kiểm bố cục theo góp ý sau nghiệm thu

- **Cảnh có bảng & phụ đề (`apps/opencut/apps/intro/src/lesson/`)**:
  - `scenes.tsx`, `theme.tsx`, `Lesson.tsx`: mọi cảnh bảng 16:9 (`email`, `compare`, `practice`, `grammar`, `title`, `image`, `examples`, `chart`, `dialogue`) dựng qua `BoardStage` có nền + 2 nhân vật đứng bên phải (người nói sáng và nhún nhẹ, người nghe làm tối rõ `brightness(0.68) saturate(0.75)` với `opacity: 1`); bảng mở rộng thành `SAFE = { left: 60, top: 36, width: 1320, height: 740 }`; bỏ `CameraDrift` làm tràn khung an toàn.
  - `EmailWindow`/`Email`: chữ thân email tăng lên `34–42 px`, tự tô sáng và phóng nhẹ dòng đang giảng theo `atLine` (hoặc `focus`); `LayoutSolver._solve_email` tự tách email dài (`> 5` dòng thân) thành 2 cảnh cho cả 16:9 và 9:16.
  - `Captions.tsx`: hợp nhất hộp phụ đề các cảnh bảng về cùng kiểu hộp thoại sáng (`vn-dialogue-box`) của cảnh VN ở đáy khung (`bottom: 28` trên 16:9, `SHORTS.coveredBottom + 10` trên 9:16), không đè lên bảng.
  - `Short.tsx`: hạ thấp `VnCard` (`bottom: 260`) và cột ngữ pháp/ví dụ (`bottom: 360`), tăng cỡ chữ và chiều cao thẻ để lấp vùng trống phía dưới; `vislib.builder.short()` chặn lỗi `start=(a, b)` đè lên `grammar["cue"]`.
- **Kiểm bố cục DOM tự động (`dom-audit-core.ts`, `DomAudit.tsx`, `dom-audit.ts`, `lesson_qc.py`)**:
  - Đo trực tiếp 4 chỉ số người xem thấy: cỡ chữ nhỏ nhất (`min_font_size_px`, `FONT_TOO_SMALL`), phụ đề đè bảng (`subtitle_overlaps_board`), chữ đè mặt nhân vật (`text_covers_face`), tỉ lệ vùng trống (`empty_space_ratio`, `EXCESS_EMPTY_SPACE`); `lesson_qc.py` tự nhận diện ảnh có nhân vật (`_is_photo_still`).
- **Dây chuyền & bài `biz-mail-ch4-2`**:
  - `izumi.commands.json`: thêm `get_brief`, `gate_director`, `gate_coder` (`izumi contracts`: 27 khớp, 0 lệch); đồng bộ `.claude/skills/soan-bai-video/SKILL.md`.
  - `opencut_ptc.py`: bước `line_cut` gom các mục `ink` thành cảnh `line_cut` hợp lệ trước khi kiểm; `parse_lesson_script` nhận cả `##` và `# Chặng N:`; `apply_chapters` giữ lại mốc `outro`.
  - Bài `biz-mail-ch4-2`: thêm `image_prompt` sinh ảnh SD local 0 đồng qua IMEJI v2 (`opencut.gen_assets`), thêm `image_scene`, `title_card` cho từng trường hợp, đổi nền B-roll (`BG.CAFE`, `BG.STATION`), cập nhật 9 chương YouTube trong `markers.json`, đạt `19/19 scenes passed (0 errors, 0 warnings)` khi chạy `opencut.lesson_check audit=true`.

### 2026-11-26: đề xuất nâng chất lượng hình

- `docs/DE-XUAT-VISUAL-2026-11-26.md`: 8 đề xuất từ bài thử `biz-mail-ch4-2`, ưu tiên cảnh có bảng (chữ email quá nhỏ
  trên điện thoại, cảnh bảng mất nhân vật và trống, phụ đề đè bảng), kiểm bố cục tự động đo đúng thứ người xem thấy,
  người nói/người nghe, ảnh minh họa và B-roll, thẻ tiêu đề chặng (kèm mốc chương YouTube), Short trống phía dưới. Chưa làm.

### 2026-11-26: mẫu thumbnail mới cho loạt ビジネス日本語 (theo mẫu người dùng)

- `apps/opencut/apps/intro/src/lesson/BusinessThumbnail.tsx`: nền minh họa theo chương (`public/thumbnails/biz/ch4.webp`
  do người dùng gửi), cột trái tiêu đề Nhật xếp dòng, cột phải tiêu đề Việt in hoa, chữ trắng viền tím; bản Short có
  nền mờ và ảnh 16:9 ở giữa để chữ không che nhân vật.
- `opencut_ptc._business_spec`: chữ lấy từ `lessons/<bài>/thumbnail.json` (hoặc `storyboard.json` > `thumbnail`), không
  có thì tách từ tiêu đề. Đã soạn chữ cho 17 bài và làm lại 24 thumbnail job chưa đăng. Chương 1–3 tạm dùng nền chương 4.
- Skill `soan-bai-video`: thêm quy tắc thumbnail loạt biz. Test OpenCut 170 đạt (commit `d9ce103c`).
- `biz-mail-ch4-1`: người dùng quyết giữ nguyên email mẫu của sách và lịch đăng (ghi trong biên bản nghiệm thu).

### 2026-11-26: sửa 3 lỗi chặn của nghiệm thu

- Thumbnail loạt ビジネス日本語 (`opencut_ptc.build_thumbnail_spec`, `Thumbnail.tsx` cho chữ xuống dòng); làm lại 30
  thumbnail job biz chưa đăng (bản cũ `.izumi-old`, ngoài git).
- Job `biz-mail-ch4-1`: tiêu đề và dòng đầu mô tả đổi sang 【ビジネス日本語】 (API `POST /jobs/<id>/schedule` nhận
  `title`). Phát hiện video này chép email mẫu của sách: chưa sửa nội dung, chờ người dùng quyết.
- Cổng đăng `lesson_qc.py report`: Whisper chỉ cảnh báo khi engine đọc đúng; kiểm điểm ảnh tối bỏ qua ảnh nền `vn` và
  ô đếm của quiz. Bài thử `PASSED`.
- OpenCut: venv `uv sync --python 3.12 --extra all` (Pillow cho cổng QC); `tzdata` trong extra `nlp`/`all` (lesson_jobs
  Windows). lesson_jobs khởi động lại bằng venv mới (tắt khoảng 1 phút, 50 job còn nguyên).
- Test: OpenCut 169, hub 83 đạt.

### 2026-11-26: nghiệm thu sản xuất video tự động (bài thử biz-mail-ch4-2)

- `docs/NGHIEM-THU-2026-11-26.md`: chạy headless toàn bộ dây chuyền qua danh mục lệnh, ra video 5:10 và Short 0:28
  đạt QC kỹ thuật. Kết luận: chưa tự động hoàn toàn; còn 3 lỗi chặn (thumbnail viết cho Minna, tiêu đề job
  `biz-mail-ch4-1` dùng tên sách, cổng Whisper luôn báo lỗi) và 7 điểm cần người.
- Sửa trong lúc chạy: tạo lại `.venv` của OpenCut từ `uv.lock` (sót khi chuyển hẳn; `izumi setup --deps` giờ tạo nó,
  `doctor` kiểm `faster_whisper`/`fugashi`); registry thêm `~/.proto/bin` (bun) vào PATH của tiến trình Izumi bật.
- textts: bước TTS tự thêm 26 cách đọc vào `services/textts/readings.yaml`. Chưa commit.

### 2026-11-26: sửa README theo trạng thái sau chuyển hẳn

- Mục "Ảnh và video của IMEJI": bản dùng thật ở `services/imeji/assets` (không còn ở `D:\AI\IMEJI\assets`).
- QBank: app độc lập, không thuộc Izumi (dòng cũ ghi repo `demix` do hub gọi).

### 2026-11-25: P4 phần 2, lệnh còn thiếu vào danh mục

- Nguồn thứ ba `cli`: `apps/opencut/izumi.commands.json` khai báo 18 lệnh dòng lệnh của quy trình soạn bài
  (`lesson_check`, `lesson_preview`, `lesson_short_preview`, `lesson_build_scenes`, `lesson_short`, `intro_speak`,
  `intro_render`, `ptc_lesson`, `audio_mix`, `qc_video`, `qc_report`, `gen_assets`, `vislib_check`...). Đường dẫn
  tham số tương đối với `apps/opencut`; chạy với biến môi trường của Izumi. `izumi contracts` kiểm từng lệnh con và cờ
  có trong script.
- IMEJI: thêm endpoint cho 3 công cụ trước chỉ có ở MCP riêng (`imeji.izumi_catalog`, `imeji.plan_izumi_sheet`,
  `imeji.generate_now`); MCP và API dùng chung `imeji/izumi_sheet.py`.
- Hồ sơ MCP `video` lọc bỏ việc quản trị: 74 công cụ thay vì 99. Danh mục: 90 lệnh (opencut 30, IMEJI 25, IMEJI v2 14,
  textts 21).
- Skill `soan-bai-video`: bảng lệnh mới; sửa 3 đường dẫn còn trỏ `D:\AI\IMEJI`.
- Kiểm: hub 83 test, IMEJI 37 test đạt; `izumi contracts` 0 lệch. Chạy thật `opencut.lesson_check`,
  `opencut.vislib_check`, `opencut.qc_video` trên bài `biz-letter-ch1-bai2`.

### 2026-11-25: P4, danh mục lệnh (sửa "OpenCut không biết lệnh mới")

- Hub: `izumi/commands.py` gom lệnh tự động từ OpenAPI (textts, IMEJI v1, IMEJI v2) và MCP (`opencut`): 69 lệnh.
  CLI `izumi commands` / `izumi call`, HTTP `/api/call/<lệnh>`, MCP gateway sinh công cụ từ danh mục (78 công cụ).
  `izumi contracts` kiểm lệnh code gọi có trong danh mục, lệnh có mô tả, bảng lệnh trong skill khớp. Chi tiết:
  `hub/README.md`.
- IMEJI: thêm `summary=` tiếng Việt cho 36 endpoint (v1, v2) để AI đọc được.
- OpenCut: `scripts/izumi_client.py`; `imeji_v2.py` gọi qua danh mục và lấy `IMEJI_ROOT` theo registry; sửa
  `line_cut_ptc.py`, `lesson_jobs.scan_assets` còn trỏ bố cục cũ; bảng lệnh trong skill `soan-bai-video`.
- QBank ra khỏi Izumi (dịch vụ `external`). Build lại `opencut.exe` trong repo gộp (chép `.cache/media` FFmpeg ghim
  46 MB và DLL từ repo cũ).
- Kiểm: hub 81 test, OpenCut `scripts/` 168 test đạt; `izumi contracts` 0 lệch (6 cảnh báo địa chỉ ghi cứng có từ
  trước). Chưa commit.

### 2026-11-25: chuyển hẳn textts sang repo gộp

- `D:\AI\ttts\textts` đóng băng ở `c456fe6` (đã nhập hết, không cần nhập lại); bỏ `textts` khỏi `tools/import_repos.py`.
- Dời `.venv` và `cache/` (1,4 GB) sang `services/textts/`; `output/` đã có sẵn (lấy lại `mcp-api.log` mới hơn).
- `hub/izumi.json` bỏ dòng trỏ textts về repo cũ: Izumi chạy textts bằng `services/textts/.venv`.
- Kiểm: `izumi up textts` xanh, `/api/v1/health` ok (cache ở repo gộp, AivisSpeech nối được); `doctor` 0 lỗi.
- `CLAUDE.md` mục 4: textts sửa trực tiếp ở đây. Chưa commit.

### 2026-11-25: chốt 3 giọng AivisSpeech mặc định

- `docs/HOP-NHAT.md` (P7): bộ cài chỉ cài 3 model まい, fumifumi, 花音 (khoảng 0,8 GB, khớp `lesson_voices.json`);
  model khác cài tay (`izumi voices pull <uuid>` hoặc app AivisSpeech). Chưa làm, chưa commit.

### 2026-11-25: sửa kế hoạch hợp nhất (lần 1)

- `docs/HOP-NHAT.md`: QBank ra khỏi hệ sinh thái Izumi (app độc lập; Izumi chỉ đọc qua `QBANK_URL` nếu đang chạy).
  Thêm mục "Học từ đâu" (Home Assistant, ComfyUI, Ollama, Stability Matrix, LSP/MCP stdio). P5 đổi hướng: không gộp
  một tiến trình, mà một cửa 8700 + tiến trình tách nhóm core/gpu/tool, cổng nội bộ ẩn. P6: cửa sổ WebView2 + khay.
  Chưa làm, chưa commit.

### 2026-11-25: đề xuất hợp nhất thành một ứng dụng (P4–P7)

- Thêm `docs/HOP-NHAT.md`: 5 vấn đề (OpenCut không biết lệnh mới, nhiều exe, nhiều cổng, cài máy mới khó, GUI lẫn
  với lệnh) và lộ trình P4 (danh mục lệnh) → P5 (một cổng, một MCP) → P6 (một exe) → P7 (một bộ cài). Chưa làm.
  Chưa commit.

### 2026-11-25: chuyển hẳn OpenCut + IMEJI sang repo gộp (CUTOVER.md bước 0–6)
- Dây chuyền giờ chạy từ `D:\AI\izumi-studio` qua Izumi (`hub\izumi.cmd up`); OPENCUT đóng băng ở `f52981b1`, IMEJI ở
  `eb8eb2f`. textts, line_cut, QBank chưa chuyển.
- Dời khoảng 40 GB dữ liệu lúc chạy, sửa 241 đường dẫn tuyệt đối (JSON của bài và DB lesson_jobs), bỏ 4 thư mục ảnh
  trùng (thay bằng junction), `apps/opencut/.mcp.json` trỏ `services/imeji`.
- Kiểm: 6 dịch vụ xanh, `doctor` 0 lỗi, `contracts` 0 lệch, 50 job còn nguyên, 13/13 ảnh preview giống từng byte với
  app cũ. Hub: 75 test đạt 3 lần liên tiếp (một lần chạy trước đó có 1 lỗi không lặp lại, chưa rõ nguyên nhân).
- Hub sửa thêm: `data seed --move` bỏ qua file git đang theo dõi và giữ repo tự khai báo (qbank_prod); `contracts` tìm
  bằng chứng theo thư mục làm việc (repo + cwd); `.gitignore` chặn `.izumi-relocate-backup/`, `*.izumi-old`.
- Chi tiết từng bước: `CUTOVER.md` mục "Đã làm".

### 2026-11-25: P3 phần hub và sổ tay chuyển hẳn
- Chốt với người dùng: chuyển hẳn OpenCut + IMEJI; giữ junction (không lấy ảnh qua HTTP); dọn `lessons/` bằng kho lưu
  trữ (không xóa); IMEJI v1/v2 giữ 2 cổng, bật/tắt chung.
- Hub: nhóm dịch vụ, biến đường dẫn dùng chung, `izumi lessons` (report/archive/restore/relocate), `data seed --move`.
  Chi tiết: `hub/README.md`.
- `CUTOVER.md`: các bước chuyển hẳn. **Chưa chạy**: lúc khảo sát dây chuyền đang chạy từ repo cũ (hub cũ ở 8700,
  `OpenCutLessons.exe`, `imeji.exe`, IMEJI v2, textts, QBank) và còn sửa dở ở OPENCUT (1 file) và IMEJI (3 file).
- 4 thư mục ảnh trùng trong git OpenCut: 174 file giống từng byte với IMEJI (bỏ ở bước 5 của CUTOVER).

### 2026-11-25: P2, registry sinh `.mcp.json` và kiểm lệch hợp đồng
- `hub\izumi.cmd mcp-config --write`: sinh `.mcp.json` ở gốc repo (một server `izumi` gateway; file theo máy, trong
  `.gitignore`); đã sinh trên máy này với hồ sơ `full`. `izumi env --shell dotenv`.
- `hub\izumi.cmd contracts`: registry ↔ code thật 15 khớp, 0 lệch; 6 cảnh báo địa chỉ `127.0.0.1:<cổng>` ghi cứng
  trong 14 file (12 trong repo gộp, 2 ở QBank riêng; sửa lúc cutover). `doctor` có nhóm `contracts`.
- Gộp `ptc_client` dời sang cutover (code nằm trong thư mục còn đồng bộ). Chi tiết: `hub/README.md`.

### 2026-11-25: đẩy lên GitHub `miyagitaisuki/IMEJI_STUDIO` (riêng tư)
- `main` (đến `56750ae9`) và 13 tag `<repo>/<tag>`. Các nhánh `import/*` chỉ dùng trên máy, không đẩy.
- Trước khi đẩy: không có blob nào trên 50 MB; không thấy mẫu khóa bí mật (AWS, Google, Anthropic, GitHub, khóa riêng) trong cây `main`. 5 repo nguồn cũng đều riêng tư.

### 2026-11-25: P1, line_cut thành bun workspace của OpenCut
- Gốc repo: `package.json` (workspaces `apps/opencut/apps/intro`, `packages/line_cut`; `overrides` ghim `remotion`,
  `@remotion/*` 4.0.540, `react`/`react-dom` 19.2.0, `@types/react` ^19.2.0; `esbuild` vì `prepare` của line_cut cần
  mà chưa khai báo), `bunfig.toml` (`linker = "hoisted"`, giữ `minimumReleaseAge` 7 ngày), `bun.lock`.
- `apps/opencut/apps/intro/package.json`: `line_cut` từ `git+ssh://...#v0.4.1` thành `workspace:*` (ngoại lệ duy nhất
  với quy tắc không sửa thư mục còn đồng bộ, xem `CLAUDE.md`). `apps/intro/bun.lock` cũ không còn dùng.
- Izumi: junction `node_modules/line_cut` chỉ còn cho bố cục `workspace`; bố cục gộp cài bằng `bun install` ở gốc;
  `doctor` kiểm "bun workspace" (đã liên kết và đã build `dist/`). 14 test `test_machine` đạt.
- Kiểm: một bản `remotion`/`react` trong `node_modules`; line_cut 56/56 test (vitest), `tsc` đạt ở line_cut và
  `apps/intro`; `lesson check` cùng kết quả với OPENCUT cũ; `bundleApp` đóng gói được; `lesson preview` bài
  `biz-letter-ch1-bai2` (có cảnh ink): 13/13 ảnh giống từng byte với OPENCUT cũ.
- Ghi nhận: `bundle()` của Remotion gọi thẳng lỗi EPERM vì junction trong `public/` (có sẵn ở OPENCUT cũ;
  `scripts/bundle.ts` đã né bằng `publicDir` rỗng + junction).

### 2026-11-25: chép dữ liệu ngoài git sang repo gộp (máy này)
- `izumi data seed --from D:/AI`: database IMEJI, 630 file ảnh IMEJI (482 MB), 67 bối cảnh Google Flow, 15 video
  OpenCut, OAuth YouTube, bài textts; khớp nguồn (dung lượng, số file, database giống từng byte). Model IMEJI chưa chép.
- `izumi link`: tạo 11 junction. `izumi doctor --quick`: 0 lỗi. `git status` sạch (junction và dữ liệu đều bị ignore).
- `apps/intro/public/scenes` (trong git của OpenCut) có đúng danh sách file như `IMEJI/assets/scenes`: ứng viên bỏ
  bản trùng ở P3.

### 2026-11-25: P0, một hub duy nhất
- `hub/` chuyển hẳn sang repo này; `import_repos.py` không nhập lại `izumi` (repo `IMEJI_IZUMI` đóng băng ở `01ab5b4`,
  thay đổi chưa commit của nó, dịch vụ `imeji_v2`, đã mang sang).
- Hub cũ `LINE_OPEN\hub` gộp vào Izumi: `izumi setup/link/data/data seed/env`, `hub/setup.ps1`, `doctor` kiểm junction và
  khóa bí mật. Bỏ bản chụp `tools/legacy/line_open_hub/` (xem commit `8797fb8e`). Chi tiết: `hub/README.md`.
- Izumi tự nhận bố cục repo gộp (`layout`). Trước cutover, chạy dây chuyền thật từ repo cũ bằng
  `hub/izumi.json`: `{"layout": "workspace", "workspace": "D:/AI"}`.
- `.gitignore`: chặn 10 đường dẫn junction trong `apps/opencut/apps/intro/public` để git không commit ảnh qua junction.
- Test hub: 56 (44 cũ + 12 mới).

### 2026-11-25: tạo repo gộp, nhập 5 repo kèm lịch sử (chỉ cục bộ, chưa có remote)
- `tools/import_repos.py` (thư viện chuẩn + `git fast-export/fast-import`, không cần git-filter-repo).
- Nhánh nguồn đã nhập và kết quả kiểm:

  | Repo | Nhánh nguồn | Commit | Cây file so với nguồn |
  |---|---|---|---|
  | opencut | `feat/architecture-audit` | 1695/1695 | trùng khớp (cùng mã tree) |
  | line_cut | `main` | 23/23 | trùng khớp |
  | imeji | `main` | 17/17 | trùng khớp trừ 588 file ảnh/video trong `assets/` (đã lọc) |
  | textts | `main` | 150/150 | trùng khớp |
  | izumi | `claude/epic-allen-b3dhuc` | 6/6 | trùng khớp |

- Lọc khỏi lịch sử: 694 lần ghi ảnh/video của IMEJI `assets/`; 1 file rác
  `apps/web/public/landing-page-dark.png:Zone.Identifier` của OpenCut (tên có `:`, Windows không nhận).
- 13 tag, đổi tên `<repo>/<tag>`. `.git` sau `gc`: 276 MB (5 repo cũ cộng lại khoảng 780 MB).
- Chạy lại script: không sinh commit mới (đã kiểm).
- **Chưa nhập:** 16 file chưa commit của OPENCUT và 2 commit của `origin/main` chưa có trong
  `feat/architecture-audit` (`696bad9b`, `eab38f50`); 1 file chưa commit ở IMEJI và ở IMEJI_IZUMI.
- Còn đường dẫn cứng `D:\AI\...`: opencut 15 file, hub 5, imeji 4 (sửa lúc cutover).
