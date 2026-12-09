---
trigger: always_on
description: Quy trình DUY NHẤT để làm video bài giảng trong repo này, cho mọi agent (Claude Code, Antigravity...).
---

# Quy trình làm video bài giảng (bản duy nhất)

Áp dụng cho mọi agent và mọi bài trong `lessons/<ten>/`. Không có quy trình nào khác: file nào nói khác thì file này
đúng. Mọi lệnh chạy trong `apps/opencut`. Dịch vụ bật qua `izumi hub dashboard --up` (hoặc `izumi hub start`). Giọng đọc dùng AivisSpeech
(`engine="aivis"`), không dùng VOICEVOX. Nhạc nền (BGM) chính thức dùng các bản **Google Lyria** (`assets/audio/bgm/lyria_*.mp3`); AI tạo âm thanh (IMEJI v2) **chỉ dùng tạo sound effect (SFX), không dùng tạo BGM**.

**Không tạo pipeline mới khi người dùng chưa cho phép rõ.** Pipeline gồm: quy trình, workflow, skill hay tài liệu các bước thứ hai, script/lệnh dựng video mới, hoặc đường render đi vòng qua `izumi pipeline build`. Thiếu bước thì nêu ra và xin phép; không tự viết đường khác. Quy trình duy nhất: `.agent/rules/video-pipeline.md`.

**Hướng thiết kế:** cả director và coder đọc [`DESIGN.md`](../../DESIGN.md) (nhận diện hình và âm, không quy định cách
dẫn bài). Dòng gắn **[đề xuất]** chưa có hiệu lực.

**Ngoại lệ đã được phép (2026-11-27):** video **giới thiệu, quảng bá, kỷ niệm** không dùng quy trình bài giảng dưới đây
mà theo [`promo/README.md`](../../promo/README.md). Bài giảng vẫn chỉ theo file này.

## Vai và thứ tự

Hai vai, không gộp: **director** (bước 0–2, 5) và **coder** (bước 3–4). Coder dựng chỉ từ kịch bản.

| Bước | Vai | Việc | Cổng |
| :--- | :--- | :--- | :--- |
| 0 | director | `python pipeline/status.py lessons/<ten> --init`, đọc `docs/KICH-BAN-Y-TUONG-VIDEO.md`, viết `y-tuong.md` | người dùng duyệt |
| 1 | director | `python pipeline/1_get_brief.py lessons/<ten>` | **ngừng chờ thầy đổi model lên High** trước bước 2 |
| 2 | director | `storyboard.json` + `<ten>.script.vi.txt`; `python pipeline/2_gate_director.py lessons/<ten>/storyboard.json` | exit 0, rồi người dùng duyệt kịch bản |
| 2b | director | `izumi pipeline assets2b lessons/<ten>` (nếu `storyboard.json` có `image_prompt`/`image_prompts`/`sfx_prompts`) | `build/imeji_assets.json`, **nhắc sang hội thoại mới (High) cho coder** |
| 3 | coder | Bài mới: `visuals.toml` (mục «Nguồn dựng cảnh» bên dưới). Bài cũ: `make_visuals.py` (import `scripts.vislib`). Tùy chọn `blender_shots/*.json` (2.5D/3D) | Bài mới: `izumi pipeline build lessons/<ten> --visuals toml` (bước `vislib_toml`: gate, ghi `.visuals.json`) thay cho `3_gate_coder.py`. Bài cũ: `python pipeline/3_gate_coder.py lessons/<ten>/make_visuals.py` exit 0. **Nhắc có thể hạ Medium** cho bước 4 |
| 4 | coder | `izumi pipeline build lessons/<ten> --stage preview`, xem ảnh; đạt thì `izumi pipeline build lessons/<ten>` | DOM audit 0 lỗi, QC đạt |
| 5 | director | `doi-chieu.md`, ghi "Lịch sử thay đổi" trong README | |

## Điểm dừng đổi model (tránh chạy một mạch)

Không tự ý chạy thông qua bước kế tiếp ở các điểm chuyển pha sau; phải **dừng lại, báo xong bước hiện tại và đề xuất mức suy luận cho bước tiếp theo** để thầy chọn trên UI:

- **Sau bước 1 (trước khi viết `storyboard.json` ở bước 2):** Dừng lại và đề xuất thầy chuyển model lên mức **High** (vì bước 2 đòi hỏi giữ đồng thời nhiều ràng buộc sư phạm, hội thoại và 3 lớp cảnh).
- **Sau bước 2 / 2b (trước bước 3 - Coder):** Dừng lại, nhắc thầy mở **hội thoại mới** cho vai Coder và chọn sẵn mức **High** để viết `make_visuals.py`.
- **Sau bước 3 (trước bước 4 - Build & Preview):** Sau khi `3_gate_coder.py` exit 0, có thể nhắc thầy hạ xuống mức **Medium** nếu muốn chạy `izumi pipeline build --stage preview` và render nhanh hơn.

**`izumi pipeline build` là đường dựng duy nhất của bài có kịch bản.** Nó gồm TTS, intro/outro, intro logo IZUMI
project, cảnh, kiểm DOM, preview, render, mix, logo góc, QC, thumbnail và Short. Không gõ tay từng lệnh rời
thay cho nó; thiếu bước thì sửa `izumi-pipeline`.
Khi cần chạy nối tiếp từ bước lỗi, dùng `--list-steps` và `--from <bước>` (cổng `3_gate_coder.py` luôn tự chạy đầu tiên).
`scripts/lesson_jobs.py` chỉ là máy chủ hàng đợi cho Dashboard (QBank, lịch đăng), không dùng để dựng bài mới.
Publish chỉ qua bước duyệt của người.

## Nguồn dựng cảnh: `visuals.toml` (bài mới) và `make_visuals.py` (bài cũ)

- **Bài mới:** coder viết `lessons/<ten>/visuals.toml` (dữ liệu thuần, không viết `make_visuals.py`). Luật và mẫu: `docs/VISUALS-TOML-MAU.md` (trong gói Drive: `01_QUY-TAC/VISUALS-TOML-MAU.md`); ví dụ đầy đủ: `03_MAU-CODER/THUONG-MAI-biz-mail-ch4-2/visuals.toml`.
- **Bài cũ** đã có `make_visuals.py`: giữ đường `make_visuals.py` + `3_gate_coder.py`. Không chuyển bài cũ sang `visuals.toml` khi chưa có yêu cầu.
- **Bài có cả hai file:** `izumi pipeline build` dừng báo lỗi. Chọn nguồn bằng `--visuals toml` hoặc `--visuals make`.
- **Đọc log trước khi sửa:** `lessons/<ten>/_logs/vislib_toml.log` (JSON lines, dòng cuối là tóm tắt). Lỗi gate ghi kèm chỉ số cảnh và nhãn (`id` hoặc `template`). Log bật mặc định tới khi nghiệm thu 5 bài thật.
- `.visuals.json` là đầu ra của bước dịch: không viết tay.
- `izumi pipeline build` là lối vào chính thức duy nhất (lớp điều phối Python cũ `4_build.py`, `opencut_ptc.py`, `2b_gen_assets.py` đã bị gỡ ở PR #138).

## Shot Blender (tùy chọn)

Mỗi shot là một file `lessons/<ten>/blender_shots/<shot>.json` (mẫu: `packages/izumi_blender/examples/`).
`izumi pipeline build` dựng ra `apps/intro/public/blender-shots/<ten>/<shot>.mp4` trước khi chạy `make_visuals.py`, và bỏ qua
shot không đổi. Muốn shot xuất hiện trong video thì `make_visuals.py` phải đặt nó làm nền cảnh:
`background="blender-shots/<ten>/<shot>.mp4"`. Shot không được cảnh nào trỏ tới thì không có trong video.

## Định nghĩa "xong" cho asset / hiệu ứng mới (mọi agent)

Tạo xong chưa phải là xong. Một việc thêm asset, overlay, transition hay component chỉ xong khi:
1. Lesson gọi được: đấu vào `apps/intro/src/lesson/` và `scripts/vislib/` (sticker: thả vào `public/lottie/` là đủ);
2. Có trong `scripts/vislib/CATALOG.md`;
3. `python scripts/test_assets.py` đạt (git pre-commit chạy test này; không dùng `--no-verify`).

Thử nghiệm làm trong `workspace/style_clones/`, không làm trong `apps/intro/src/`. Chưa đấu nối được thì để nguyên ở đó và nói rõ với người dùng. `apps/intro/src/styles/chua-dung.json` chỉ ghi nợ cũ, không thêm mục mới.

## Kịch bản (director)

- 3 lớp mỗi cảnh (`background`, `main_component`, `overlay`), không lặp `main_component` liên tiếp, neo bằng
  `anchor`/`cue_start`, không viết giây cứng.
- Director chọn `overlay`/`accent` cho từng cảnh theo mục 8 của `build/brief.md`; coder đưa đúng lựa chọn (mục 4 của `build/filtered_api_docs.md`) vào cảnh.
- Mục tiêu > 480 s: ít nhất 100 dòng nói, có một hội thoại 8–10 lượt và 4 câu đặt câu nhanh.
- Tự đủ: mô tả hình bằng lời, tiêu chí đạt từng cảnh, bảng hiện gì ở câu dẫn, nội dung Short, mô tả ảnh cụ thể.
- Khi giải thích ngữ pháp: đóng vai giáo viên ngoại ngữ giàu kinh nghiệm, tuân thủ đầy đủ 10 nguyên tắc sư phạm trong `.claude/skills/soan-bai-video/SKILL.md` (tình huống giao tiếp thực tế & lý do cần dùng trước công thức, hiểu bản chất trước, câu cầu nối, câu hỏi tu từ, so sánh cấu trúc đã biết, văn phong lớp học trực tiếp, câu tóm tắt chuyển ý sau mỗi ý).
- Không viết `make_visuals.py`, không nhắc `y-tuong` trong kịch bản.

## Coder

- **Không đọc, tìm hay đoán** `y-tuong.md`, `doi-chieu.md`, `docs/KICH-BAN-Y-TUONG-VIDEO.md`.
- Đọc: `storyboard.json`, `<ten>.script.vi.txt`, `build/filtered_api_docs.md`, và quy cách giao diện trong
  `.claude/skills/soan-bai-video/SKILL.md`.
- Bài mới: `visuals.toml` theo mục «Nguồn dựng cảnh». Bài cũ: `make_visuals.py`. Không viết `.visuals.json` tay; dùng `L.audio.span/word` hoặc cue, không hex màu, không giây cứng. Thiếu thành phần
  thì thêm vào `scripts/vislib/` và `CATALOG.md` trước.
- Chỗ mơ hồ ghi vào `build/cau-hoi-coder.md`.
- Khi viết cảnh Remotion (`custom_scenes/*.tsx`) hoặc đọc API Remotion: đọc thêm `.agent/rules/remotion-coder.md`. Luật trong file đó ghi đè các hướng dẫn render và studio của skill Remotion.
- Mỗi lúc chỉ một bên giữ vai coder cho một bài.

## Phân công mới & Backup video bắt buộc trước khi đăng

- **Nagi (Gemini App) (trên Drive `IZUMI-STUDIO-GEMINI`):** đảm nhiệm toàn bộ vai **Director** (bước 0–2, 5) và **Coder** (bước 3).
- **Izumi / Antigravity (trên máy Windows):** chỉ thực hiện kéo bài về (`drive_handoff.py pull`), chạy gate (`2_gate_director.py`, `3_gate_coder.py`), sinh tài sản (`izumi pipeline assets2b`), **render & QC (`izumi pipeline build`)**, **upload backup video lên Drive `youtube` (`1J9YwznWigSZeSr0MB71R_JxvvTrGSyKl`)**, rồi mới xác nhận đăng YouTube / Facebook (chỉ đăng khi thầy duyệt).
- **Cổng bắt buộc trước khi xác nhận đăng YouTube / Facebook:** khi làm xong video nào phải chạy ngay `python scripts/backup_videos_drive.py lessons/<ten>` để upload thành phẩm (`*.final.mp4`, phân theo `<Giao_Trinh>/<Long|Short>/`) lên Drive backup xong rồi mới được xác nhận đăng.

## Kỷ luật bộ nhớ & đồng bộ Drive (`handoff.json`)

- **Chế độ mặc định `lane: creative` (tỷ lệ 50/50):** kết hợp ~50% template `vislib` và ~50% `L.custom_scene(...)` + `lessons/<ten>/custom_scenes/<Component>.tsx` (chỉ khóa bảng màu `DESIGN.md`/`custom-kit.ts` và bố cục Visual Novel; bài cũ khai báo `lane: factory` giữ nguyên). Overlay mới có thể mở rộng trong `presets.py`, cấm tên cũ (`bokeh_*`, `sunbeam_diagonal`, `light_leak_warm`, `sparkle_dust`).
- **Kỷ luật PC 16GB RAM:** ưu tiên chạy Antigravity qua CLI (`agy`). Trước khi chạy `izumi pipeline build` hoặc Blender, luôn tắt/unload `imeji_v2` (đã bỏ Aoi/Ollama theo `Q5`).
- **Đồng bộ Drive qua `handoff.json`:** dùng `workspace/gemini-drive-pack/drive_handoff.py` (`TODO` → `READY_FOR_CODER` → `READY_FOR_GATE` → `IN_LOCAL_BUILD` → `DONE` / `NEEDS_CLOUD_FIX`). Tự sửa tại chỗ tối đa 2 vòng (`local_fix_rounds <= 2`) và phải copy ngược file sửa lên Drive trước khi đổi trạng thái; quá 2 vòng thì xuất `loi-gate.md` và chuyển `NEEDS_CLOUD_FIX`.
- **Nhật ký duyệt (`history` trong `handoff.json`):** mỗi lần đổi trạng thái tự ghi một dòng (ai, làm gì, lúc nào, hash `y-tuong.md`/`storyboard.json`/`make_visuals.py`). Khi thầy duyệt thì Izumi ghi `python workspace/gemini-drive-pack/drive_handoff.py approve <Ma_Bai> --step y-tuong|kich-ban|video|dang-bai [--note "..."]`; xem bằng `drive_handoff.py log <Ma_Bai>`. Không sửa hay xóa dòng cũ.

## Tách vai theo từng công cụ

- **Claude Code:** director gọi subagent `video-coder` (hook chặn file ý tưởng). Chi tiết: skill `soan-bai-video` (`references/tach-vai-video.md`).
- **Antigravity và agent khác:** coder làm trong **một hội thoại mới**, chỉ nhận đường dẫn bài. Không có hook chặn,
  nên coder tự tuân thủ danh sách cấm đọc ở trên. Hội thoại đã làm director thì không làm coder cho bài đó.

## Quality Engine & lệnh `izumi gate` (Q1–Q3)

Chi tiết kiến trúc và tham số đầy đủ xem tại `docs/IZUMI_QUALITY_ENGINE_DESIGN.md` (gói Drive: `01_QUY-TAC/IZUMI_QUALITY_ENGINE_DESIGN.md`):
- `izumi gate profiles [--rubrics-dir <dir>] [--json]` — liệt kê rubric profile (`japanese_lesson_v1`, `code_review_v1`, `personal_memory_pet`, `experimental`).
- `izumi gate score <lesson_dir> [--profile <name>] [--json]` — chấm điểm Tier-1 (media budget + asset contract) & Tier-2 Blind Critic, ghi `quality_scores` ledger.
- `izumi gate promote-anchor <image_path> --profile <name> [--yes]` — đưa ảnh tham chiếu (`<= 150 KiB`, tối đa 3 ảnh/profile) vào `crates/izumi-gate/rubrics/anchors/` (dry-run nếu thiếu `--yes`).
