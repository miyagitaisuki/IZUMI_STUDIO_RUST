# Lộ trình chuyển sang Rust và chạy sản xuất video

> Lập ngày 2026-12-03, dựa trên hiện trạng repo tại `8759597`. Bản này thay cho mục "Lộ trình Migrate" (Bước 1–5)
> trong `README.md`: các bước đó mới dựng **khung** crate. Phần việc thật (dựng video bằng Rust) bắt đầu từ đây.
>
> **Đích cuối:** `izumi.exe build lessons/<bai>` dựng được video dài + Short ở môi trường sản xuất, kết quả QC
> **không kém** `python pipeline/4_build.py`, nhanh hơn ít nhất 30% thời gian tường (wall time), và tầng điều phối
> không còn cần Python.

## 0. Hiện trạng (đo ngày 2026-12-03)

| Thành phần | Python (đang chạy sản xuất) | Rust (repo này) | Khoảng cách |
|---|---|---|---|
| Gate Director | `2_gate_director.py` (599 dòng) | `izumi-gate` (`storyboard.rs`, `director.rs`), parity **70/70** | Còn kế thừa `project.yaml`, đối chiếu `validate.ts` |
| Gate Coder | `3_gate_coder.py` (438) | `izumi-gate::coder` (oxc) | **Chưa có ca parity** nào cho Coder |
| Nhạc trưởng build | `4_build.py` (707): ~22 bước subprocess, GPU lease, timeout, `--from`, preview QC | `izumi-pipeline::run_build`: gate + ghi `scene_bundle.json` + job DB | Mới là khung (`skeleton_ok`) |
| Giọng, cảnh, render | `opencut_ptc.py` (1605), `scene_cache.py` (761), Remotion `lesson.ts`, CLI Rust `opencut` | `TextTtsClient::synthesize_wav` (chưa dùng) | Gần như chưa có |
| Dựng hình (Coder) | `make_visuals.py` từng bài + `vislib` (~4.400 dòng: `timelock` 1090, `layout_solver` 783...) | `SceneBundle` + `ts-rs` | Chưa có schema tương đương `visuals.json` |
| Âm thanh, logo, QC | `lesson_audio.py` (324), `brand_intro.py` (329), `lesson_qc.py` (1117) | `izumi-media` (LUFS, contact-sheet) | Thiếu mix ducking, logo, QC video |
| Hub | `hub/izumi` (6.300 dòng, 106 test) | `izumi-hub` (GPU lease, `:8700`) | Thiếu registry, supervisor, danh mục lệnh, contracts, dashboard |
| Đăng, backup | `publish_youtube.py`, `backup_videos_drive.py` | `izumi-sync` (handoff) | Chưa có |
| Render gốc Rust | `apps/opencut/crates/{media,project,render}` + CLI `opencut` (edition 2024, workspace riêng) | — | Hai workspace Rust tách nhau |

**Ví von:** hiện giờ ta đã đúc xong khung xe (8 crate) và lắp được bộ phanh (gate). Động cơ (dựng video) vẫn là
máy Python cũ. Lộ trình dưới đây thay **từng chi tiết động cơ trong khi xe vẫn chạy**, không dừng xưởng.

## 1. Ba nguyên tắc xuyên suốt

1. **Cây sung bóp nghẹt (strangler fig).** Rust bọc ngoài Python trước (gọi lại đúng các lệnh Python), rồi thay từng
   bước bên trong. Lúc nào cũng có một đường chạy được video. Không có ngày "big bang".
2. **Golden trước, code sau** (mở rộng quy tắc 13 của `CLAUDE.md` từ gate sang mọi bước): mỗi bước được port phải có
   bộ ca mẫu do **Python sinh ra** trước khi viết Rust. Rust chỉ được thay bước Python khi khớp golden.
   * Bước sinh dữ liệu (JSON, lệnh FFmpeg, kế hoạch build): **khớp từng byte** sau khi chuẩn hoá (sắp khoá, làm tròn số thực).
   * Bước sinh media (wav, mp4): **khớp chỉ số** (độ dài ±1 frame, LUFS ±0,5, đỉnh ±0,5 dB, SSIM khung mẫu ≥ 0,98, cùng kết luận QC).
3. **Đo trước, tối ưu sau.** Không tối ưu bước nào chưa có số đo baseline. Mọi bước ghi thời gian vào `izumi-db`.

**Ví von cho nguyên tắc 2:** như học trò chép bài của thầy: chép xong phải đặt cạnh bản gốc soi từng dòng, khớp rồi
mới được nộp thay bản gốc. Golden chính là "bản gốc của thầy", và chỉ thầy (Python) được viết nó.

## 2. Bản đồ các chặng

```text
Chặng 0  Nền đo & golden        ──►  Chặng 1  Rust làm nhạc trưởng (gọi lại Python)
   (1 tuần)                              (2 tuần)          ◄── từ đây izumi.exe dựng được video thật
                                            │
             ┌──────────────────────────────┼──────────────────────────────┐
             ▼                              ▼                              ▼
Chặng 2  Bước xác định, không GPU   Chặng 3  Client dịch vụ          Chặng 4  make_visuals → dữ liệu
   (QC, mix, logo, gate coder)          (textts, IMEJI, Blender)         (vislib → izumi-vislib)
   (3 tuần)                             (2 tuần)                         (5–6 tuần, khó nhất)
             └──────────────────────────────┬──────────────────────────────┘
                                            ▼
                           Chặng 5  Cảnh, render, cache, song song (3–4 tuần)
                                            ▼
                           Chặng 6  Hub Rust thay hub Python (3 tuần)
                                            ▼
                           Chặng 7  Đăng bài, backup, vận hành (1–2 tuần)
                                            ▼
                           Chặng 8  Cắt Python, đóng gói izumi.exe (2 tuần)
```

Tổng ước lượng: **22–26 tuần** với team 2–3 người + trợ lý AI. Chặng 2, 3, 4 chạy song song được sau Chặng 1.

---

## Chặng 0 — Nền đo và golden (1 tuần)

**Mục tiêu:** có "thước đo" để mọi chặng sau chứng minh mình đúng và nhanh.

| # | Việc | Đầu ra cụ thể |
|---|---|---|
| 0.1 | Chọn **bộ bài chuẩn** (4 bài): `try-n2-48-52` (bài thật, có overlay), `try-n2-1-8`, một micro-lesson (< 120 s), một bài có Short và Blender shot | `tests/golden_lessons/README.md` liệt kê bài + lý do chọn |
| 0.2 | Thêm cờ `--plan-json` vào `4_build.py`: in danh sách bước (`label`, `cmd`, `cwd`, `needs_gpu`) thành JSON, **không chạy** | Golden `plan.<stage>.json` cho từng bài chuẩn |
| 0.3 | Thêm đo thời gian từng bước vào `4_build.py` (ghi `<bai>/_build_timing.json`) | Bảng baseline: thời gian từng bước, đỉnh VRAM/RAM, trên RTX 5060 Ti |
| 0.4 | Viết `tools/capture_lesson_golden.py` (stdlib): chạy trên bài đã build, ghi **chỉ số** (hash `visuals.json`/`project.json`/`markers.json` chuẩn hoá, độ dài, LUFS, đỉnh, hash khung mẫu tại 10%/50%/90%, kết luận `lesson_qc`) | `tests/golden_lessons/<bai>/metrics.json` (không commit mp4) |
| 0.5 | Viết `izumi parity lesson <bai>`: so chỉ số build mới với golden, in bảng lệch | Lệnh CLI + test |
| 0.6 | Đóng nợ gate: kế thừa `level/profile/aspect` từ `project.yaml`; **thêm ca parity cho Gate Coder** (tối thiểu 20 ca: import cấm, hash lệch, tỉ lệ 50/50, TSX lỗi cú pháp) | Parity Coder N/N |
| 0.7 | Gói CI còn lại: `deny.toml` + `cargo deny`, gộp `rust.yml` vào `ci.yml`, kiểm tra kiến trúc Rust (đọc `cargo metadata`: `izumi-gate` không phụ thuộc `izumi-hub`...) | CI xanh, một workflow Rust |

**Tiêu chí xong:** có golden plan + metrics cho 4 bài; baseline thời gian được ghi vào README; parity Coder xanh.

---

## Chặng 1 — Rust làm nhạc trưởng, gọi lại bước Python (2 tuần)

**Mục tiêu:** `izumi build lessons/<bai>` thay `python 4_build.py` làm **lối vào duy nhất**, nhưng bên trong vẫn gọi
đúng các script Python cũ. Kết quả phải giống từng byte (vì cùng lệnh).

**Ví von:** thay người điều phối ga tàu trước, chưa thay đầu máy. Người mới đọc cùng một lịch tàu, bấm cùng các nút.

| # | Việc | Chi tiết kỹ thuật |
|---|---|---|
| 1.1 | `izumi-pipeline::plan` | Port `_build_steps_meta`: `struct Step { label, program, args, cwd, needs_gpu, inputs: Vec<PathBuf>, outputs: Vec<PathBuf> }`. Logic micro-lesson, `brand intro`, Short (`_short_cue`), Blender shots (`_shot_key`, `_shot_is_current`), `_has_imeji_prompts`, `_bgm_mood`. **Test:** plan Rust == `plan.<stage>.json` golden của 4 bài |
| 1.2 | `izumi-pipeline::runner` | Chạy tiến trình con với timeout theo bước (`_step_timeout_s`), **diệt cả cây tiến trình** (Windows Job Object; Unix process group), stream log ra file `<bai>/_logs/<step>.log`, mã thoát |
| 1.3 | GPU lease + nhường VRAM | Trước bước `needs_gpu`: lease qua `izumi-hub`, fallback khi hub tắt như `_acquire_gpu_or_fallback`; `Drop` guard để luôn release kể cả khi panic/Ctrl+C (đã bỏ `evict_ollama_aoi` theo `Q5`) |
| 1.4 | Trạng thái & tiếp tục | Mỗi bước ghi `job_steps` (started/finished/exit/thời gian) vào `izumi-db`; `--from <step>`, `--stage preview`, `--dry-run` (in plan) |
| 1.5 | Preview & DOM gate | Bỏ Aoi/Ollama (`Q5`): kiểm `layout_report.json` 0 lỗi + đủ ảnh `_preview/*.png` (hoặc contact-sheet 3×2 cho người duyệt) |
| 1.6 | Chạy song song "bóng" (shadow) | 5 bài thật dựng bằng cả hai; `izumi parity lesson` phải 0 lệch |
| 1.7 | Đổi lối vào trong `video-pipeline.md` | **Cần thầy duyệt** (quy tắc 11): không phải pipeline mới, chỉ đổi lệnh gọi `4_build.py` → `izumi build`; giữ `4_build.py` làm đường lui |

**Tiêu chí xong:** 5 bài shadow 0 lệch; Ctrl+C giữa bước render không để lại tiến trình mồ côi và lease kẹt (có test);
thời gian không chậm hơn Python quá 2%.

---

## Chặng 2 — Native hoá các bước xác định, không cần GPU (3 tuần)

Mỗi bước dưới đây đi theo cùng một công thức **hai nấc**:

1. **Nấc lệnh:** Rust sinh ra **đúng lệnh FFmpeg** (filtergraph) như Python → so chuỗi lệnh với golden (rẻ, chính xác tuyệt đối).
2. **Nấc kết quả:** chạy thật, so chỉ số media với `metrics.json`.

Thứ tự theo "giá trị cao, rủi ro thấp trước":

| # | Bước Python | Thay bằng | Ca kiểm bắt buộc |
|---|---|---|---|
| 2.1 | `gate coder` (subprocess) | Gọi `izumi_gate` trong tiến trình | Parity Coder từ 0.6 |
| 2.2 | `lesson_qc.py video` | `izumi-media::qc` (ffprobe JSON, `ebur128`, khung đen, câm, sai độ phân giải, lệch A/V) | **Kho video lỗi**: tạo bằng FFmpeg 10 file hỏng (câm, clip đỉnh, sai fps, đen 3 s, thiếu audio...) → Rust và Python cùng kết luận |
| 2.3 | `lesson_audio.py mix` | `izumi-media::mix` (ducking theo markers/ink/sfx events, `-16 LUFS`, BGM delay) | So lệnh; LUFS ±0,5; vị trí duck ±1 frame |
| 2.4 | `brand_intro.py concat/apply` | `izumi-media::brand` | So lệnh; độ dài; khung logo góc SSIM |
| 2.5 | `thumbnail` | Giữ Remotion, Rust chỉ gọi | Hash ảnh |
| 2.6 | Lớp kiểu thời gian | `newtype Frames(u32)`, `Seconds` (số hữu tỉ hoặc ms nguyên) dùng chung cho mọi crate | proptest: đổi qua lại frame↔giây không trôi |

**Tiêu chí xong:** 4 bài chuẩn dựng bằng `izumi build` với 2.1–2.4 native, `izumi parity` 0 lệch; số bước còn gọi
Python giảm từ ~22 xuống ~14.

---

## Chặng 3 — Client dịch vụ: giọng, ảnh, Blender (2 tuần)

| # | Việc | Chi tiết |
|---|---|---|
| 3.1 | Client có kiểu từ danh mục lệnh | Sinh struct request/response từ `izumi.commands.json` / OpenAPI của textts và IMEJI v2 (build script hoặc sinh tay + test drift như `python_constants.json`) |
| 3.2 | Bước `tts` của `opencut_ptc.py` | Rust gọi textts, ghi mp3 + srt + timeline; cache theo hash (văn bản + giọng + từ điển cách đọc) để không đọc lại câu cũ. ✅ Đã làm (PR #37, squash `526b310`): `tts.rs`, cờ `--engine` trong `opencut_ptc.py`; QC vẫn ở Python |

| 3.3 | `2b_gen_assets.py` | Client IMEJI v2 + GPU lease; idempotent theo hash prompt |
| 3.4 | Blender shot | Giữ `packages/izumi_blender/cli.py`, Rust chỉ quản cache key + lease. ✅ Đã làm (PR #35, squash `9350e46`): khóa nội dung v2, cache `blender:`, lease theo lô; chưa chạy Blender thật |
| 3.5 | Test không cần GPU | Mock server bằng `axum` (đã có trong workspace) trả wav mẫu; test lỗi mạng, timeout, 5xx, retry có giới hạn |

**Tiêu chí xong:** bước `tts` và `imeji assets` native, wav khớp hash với Python khi cùng đầu vào (textts tất định);
lần build thứ hai không gọi lại textts cho câu không đổi.

---

## Chặng 4 — `make_visuals.py` thành dữ liệu (5–6 tuần, khó nhất)

**Vấn đề:** mỗi bài có một file Python (`make_visuals.py`) do Nagi viết, gọi `vislib` (timelock, layout solver,
guardrails, enrichment) để sinh `<bai>.visuals.json`. Không bỏ được Python khi bài học còn là code Python.

| # | Việc | Chi tiết |
|---|---|---|
| 4.1 | Chốt schema `visuals.json` | Struct Rust + `ts-rs`, đối chiếu `apps/intro/src/lesson/validate.ts`; mọi `visuals.json` đang có trong `lessons/` phải parse được (test trên toàn bộ kho bài) |
| 4.2 | Ghi "công thức" | Cài vào `vislib.builder` chế độ ghi: mỗi lời gọi API (`add_scene`, `board`, `effect`...) được ghi thành một op JSON → `visuals.ops.json`. Chạy lại cho **mọi bài cũ** → kho golden (ops vào, visuals ra) |
| 4.3 | `izumi-vislib` | Port lần lượt: `presets`/`profiles` → `guardrails` → `timelock` → `layout_solver` → `enrichment`. Mỗi module có golden riêng (vào/ra của hàm Python) trước khi port |
| 4.4 | Phát lại ops | `izumi vislib replay visuals.ops.json` sinh `visuals.json` **khớp byte** (sau chuẩn hoá) với Python trên toàn kho bài |
| 4.5 | Định dạng cho Nagi | `visuals.toml` (dễ viết tay) = cùng ops; gate Coder kiểm tra; mẫu mới vào `workspace/gemini-drive-pack/03_MAU-CODER` (**cần thầy duyệt**, chạy `build_pack.ps1` + `upload_pack.ps1 -Update`) |
| 4.6 | Thời kỳ hai định dạng | `izumi build` nhận cả `make_visuals.py` (gọi Python) lẫn `visuals.toml` (Rust); ít nhất 5 bài mới làm bằng `visuals.toml` trước khi ngừng nhận `.py` |

**Ví von:** thay vì bắt đầu bếp học công thức mới, ta đặt máy quay trong bếp ghi lại từng thao tác (ops). Đầu bếp
Rust chỉ cần nấu lại đúng từng thao tác đã ghi, và món ăn phải giống y món cũ.

**Tiêu chí xong:** 100% bài trong kho phát lại khớp; 5 bài mới dùng `visuals.toml` qua gate và lên sóng.

---

## Chặng 5 — Cảnh, render, cache và song song (3–4 tuần)

| # | Việc | Chi tiết |
|---|---|---|
| 5.1 | Gộp hai workspace Rust | Đưa `apps/opencut/crates/{media,project,render}` + `apps/cli` vào workspace gốc (nâng edition hoặc giữ per-crate), một `Cargo.lock`, một CI |
| 5.2 | Bước `scenes`/`render` của `opencut_ptc.py` | Rust sinh props/`project.json`, gọi Remotion (`lesson.ts`, `render.ts`) và `opencut-render` trong tiến trình (không qua CLI) |
| 5.3 | `scene_cache` | Port `scene_cache.py` sang bảng `izumi-db` khoá bằng hash nội dung (props + mã TSX + phiên bản Remotion); sửa một cảnh chỉ render lại cảnh đó |
| 5.4 | Song song có kiểm soát | Semaphore theo tài nguyên: CPU (cảnh Remotion), GPU (lease), RAM 16GB. Intro/outro/scenes không phụ thuộc nhau chạy đồng thời (DAG từ `inputs/outputs` ở 1.1) |
| 5.5 | Bộ mã hoá | Dùng số đo `bench_encoders.py`: NVENC cho bản nháp/preview, x264/OpenH264 cho bản cuối nếu chất lượng cần |
| 5.6 | DOM audit + preview | Giữ `lesson.ts check/preview` (Remotion), Rust gọi và đọc kết quả có kiểu |

**Tiêu chí xong:** wall time build đủ một bài giảm ≥ 30% so với baseline 0.3; build lại sau khi sửa một cảnh giảm ≥ 70%.

---

## Chặng 6 — Hub Rust thay hub Python (3 tuần)

| # | Việc | Chi tiết |
|---|---|---|
| 6.1 | Lấy 106 test của `hub/tests` làm đặc tả | Mỗi nhóm test Python → test Rust tương ứng trước khi port module |
| 6.2 | Registry + supervisor | Bật/tắt dịch vụ theo thứ tự, cấp biến `*_URL`, health check, log pump |
| 6.3 | Danh mục lệnh (P4) + `contracts` | `izumi commands -q`, `izumi call`, `izumi contracts` 0 lệch; `--write-skill` |
| 6.4 | `lesson_jobs` (8790) | Hàng đợi vào `izumi-db` (WAL, `write_tx`) |
| 6.5 | Dashboard + MCP gateway | Dashboard tĩnh do axum phục vụ; dùng `izumi-mcp` (không gộp `qwen_mcp_server.py` theo `Q5`) |
| 6.6 | Shadow rồi cắt | Hub Rust chạy `:8701` song song, so đáp ứng `/commands`, `/health`; sổ tay cắt kiểu `CUTOVER.md` + đường lui |

**Tiêu chí xong:** một tuần sản xuất chỉ dùng hub Rust; `izumi contracts` 0 lệch.

---

## Chặng 7 — Đăng bài, backup, vận hành (1–2 tuần)

* `backup_videos_drive.py` → `izumi-sync` (resumable upload, kiểm hash sau upload).
* `publish_youtube.py`/`publish_facebook.py`, `youtube_quota.py`: port sau cùng (ít chạy, nhiều API). **Cổng duyệt
  của thầy giữ nguyên**: Rust chỉ đăng khi QC PASSED và có xác nhận người.

---

## Chặng 8 — Cắt Python khỏi điều phối, đóng gói (2 tuần)

* Điều kiện cắt: **10 bài liên tiếp** dựng bằng `izumi.exe` không lệch QC, không cần sửa tay.
* Xoá `4_build.py`, `opencut_ptc.py` (phần đã port), `vislib` (sau khi ngừng nhận `make_visuals.py`); cập nhật
  `CLAUDE.md`, `AGENTS.md`, `video-pipeline.md`, gói Drive.
* Release profile (`lto = "thin"`, `codegen-units = 1`), một `izumi.exe` + Remotion bundle; `izumi doctor` kiểm đủ
  FFmpeg/bun/AivisSpeech/GPU.

---

## 3. Kỷ luật "chính xác mã code" áp cho mọi chặng

| Lớp | Công cụ | Áp khi nào |
|---|---|---|
| Đặc tả | Golden do Python sinh + `--check` trong CI | Mọi bước port (đã có cho gate) |
| Đơn vị | Test thường + `insta` snapshot | Mọi hàm public |
| Bất biến | `proptest` (thời gian, hash, layout không chồng, không panic) | Timelock, layout, parser |
| Fuzz | `cargo fuzz` cho parser storyboard/TSX/visuals | Chặng 4 trở đi, chạy theo lịch |
| Đột biến | `cargo mutants --in-diff` (báo cáo, không chặn) | PR đụng gate/vislib/QC |
| Kiểu | Newtype `Frames`, `Seconds`, `LessonCode`, `SceneId`; không `unwrap` ở production; `thiserror` cho lib | Ngay từ Chặng 1 |
| Kiến trúc | Script đọc `cargo metadata` chặn phụ thuộc sai tầng | Chặng 0 |

## 4. Kỷ luật hiệu năng

* Mỗi bước có `tracing` span + ghi thời gian vào DB → bảng so sánh với baseline tự sinh sau mỗi build.
* `criterion` bench cho gate, timelock, layout solver (CI chỉ báo cáo).
* Cache theo hash nội dung (blake3) ở 3 tầng: giọng (3.2), ảnh (3.3), cảnh (5.3).
* Song song có giới hạn theo tài nguyên, không bao giờ vượt VRAM 16GB (lease là luật, không phải gợi ý).
* Bỏ chi phí khởi động tiến trình: bước nào đã native thì gọi trong tiến trình, không spawn.

## 5. Quyết định đã chốt (2026-12-03, thầy áp dụng các đề xuất)

| # | Câu hỏi | Đã chốt | Hệ quả |
|---|---|---|---|
| Q1 | `services/textts`, `services/imeji` (FastAPI Python) có port sang Rust không? | **Giữ là dịch vụ HTTP** (như AivisSpeech, ComfyUI) | "Zero-Python" chỉ áp cho tầng điều phối. Chặng 3 viết client Rust có kiểu, không port dịch vụ |
| Q2 | Cách chuyển `make_visuals.py` | **Ghi ops rồi phát lại** (4.2–4.4) | Chặng 4 bắt đầu bằng chế độ ghi trong `vislib.builder`, kiểm trên toàn kho bài cũ |
| Q3 | Hai workspace Rust | **Gộp ở Chặng 5** (mục 5.1) | Chặng 0–4 không đụng `apps/opencut/crates`; Rust gọi CLI `opencut` như hiện nay |
| Q4 | Đổi lối vào `4_build.py` → `izumi build` (1.7) | **Xin thầy duyệt khi Chặng 1 shadow đạt 0 lệch** | Tới lúc đó `4_build.py` vẫn là lối vào chính thức; `izumi build` chỉ chạy shadow |
| Q5 | Aoi / Ollama (`qwen-local`) | **Bỏ hẳn Aoi/Ollama khỏi dự án** (chốt 2026-12-03) | Bỏ `evict_ollama_aoi` / `OllamaEvictor`, bỏ check `:11434` ở `izumi doctor`, thay Aoi preview QC (`1.5`) bằng kiểm tra `dom audit` + `_preview/*.png` |

## 6. Báo cáo tiến độ (bắt buộc với mọi AI)

Khi xong một việc (một mục như 0.6, một PR, hoặc hết phiên), AI (Claude Code, Izumi/Antigravity, Nagi, Codex...)
phải báo cáo cho thầy theo mẫu dưới đây, **và** cập nhật bảng "Tiến độ" ở mục 7 trong cùng PR.

```markdown
## Báo cáo tiến độ — <ngày> — <AI>
**Chặng / mục:** <vd Chặng 0 · 0.6>
**Đã xong:** <việc đã làm, commit/PR>
**Kiểm chứng:** <lệnh đã chạy và kết quả thật: test N/N, parity, số đo; bước nào bỏ qua thì nói rõ>
**Chưa xong / lệch:** <điều chưa đạt tiêu chí xong của mục, rủi ro mới>
**Bước tiếp theo:** <1–3 việc cụ thể, theo đúng thứ tự lộ trình; việc nào cần thầy duyệt thì đánh dấu ⚠️>
```

## 7. Tiến độ

| Chặng | Mục | Trạng thái | Commit / PR | Ghi chú |
|---|---|---|---|---|
| 0 | 0.1–0.5 | DONE | `4ae4ef4`, `9c1c025`, `428b6a5` | Đã xong `0.1`–`0.5`: `tests/golden_lessons/README.md` (4 bài chuẩn + fixture `short-blender-sample`), `--plan-json` + `_build_timing.json` (có `peak_vram_mb`/`peak_ram_mb`) trong `4_build.py` ở cả hai repo, đã sinh `plan.*.json` + `metrics.json`, và `izumi parity lesson` chạy tự khớp 0 lệch (`11/11`, `11/11`, `2/2` PASS). (`_build_timing.json` chạy thực tế chờ Hub hết lỗi `Registry.env_exports`). |
| 0 | 0.6 (parity Coder, `project.yaml`) | DONE | `aa76ee6` | Đã port kế thừa `level/profile/aspect` từ `project.yaml` + 4 test mới (`storyboard.rs`, `gate_tests.rs`) và 25 ca parity Gate Coder (`tests/parity_coder.rs`) |
| 0 | 0.7 (gói CI) | DONE | `aa76ee6` | Đã gộp `rust.yml` vào `ci.yml` (xóa `rust.yml`), tích hợp `check_rust_arch.py` + job `cargo-deny` (`deny.toml`); `fmt`, `clippy -D warnings`, `strict clippy`, `cargo test`, `cargo doc -D warnings`, `check_rust_arch.py` đều PASS (`cargo-deny` chạy trên CI do máy local chưa cài) |
| 1 | 1.1–1.5 (+ test 1.2, 1.3, 1.4) | Đang làm | `d2f260a`, `543662d`, `e5d80f5`, `8bf092a`, `4582e19`, `d3ad450` | Mục `1.4` xong: `tests/job_steps.rs` (3 test) xác nhận bước lỗi ghi `failed` + exit code và job `failed`, `--from b` chỉ chạy `b`, `c` và chạy lại từ bước lỗi hoàn tất job. Test 1.2 tìm ra lỗi thật: `kill_on_drop` chỉ diệt tiến trình trực tiếp, cháu (`sleep` do `sh` mở) sống sót, và hết giờ thì `run_step` treo tới 30 giây. Nay mỗi bước là một nhóm tiến trình, được diệt cả nhóm khi hết giờ, khi bị huỷ (`StepGroupGuard`) và khi xong; 2 test mới chạy 1,1 giây. Chưa làm: `1.6` (cần máy). Đã xong `1.1`–`1.5`: port `_build_steps_meta` (`20`/`11` bước 0 lệch), `runner.rs`, `lease_guard.rs`, `job_steps`, `verify_preview_gate` (`1.5`, không dùng Ollama theo `Q5`), và nối CLI `izumi pipeline build` (`--stage`, `--plan-json`, `--list-steps`, `--from`, `--override-preview-gate`); còn `1.6` (5 bài shadow), `1.7` (⚠️ xin duyệt đổi lối vào) |
| 3 | 3.1 (client textts có kiểu: `health`, `speakers`, `assemble`, `check-audio`, `dialogue`, `lesson`), 3.5 (test giả lập Aivis, textts) | Đang làm | `8bf092a`, `4582e19`, `d0b2908`, `95aae2f` | PR #31 (nhánh `claude/chang3-imeji-textts-client`, squash `c6b07c6`): client IMEJI v2 có kiểu (`imeji.rs`, drift với `schemas.py`); retry GET tối đa 3 lần gọi dùng chung cho textts và IMEJI (`clients::get_with_retry`), POST không retry; 13 ca test mock đếm số lần gọi (`service_clients_mock.rs`). Không sửa `izumi.commands.json`: textts/imeji là HTTP, không phải lệnh CLI. PR #33 (nhánh `claude/zen-faraday-7y08vv`, squash `27f0743`): mục 3.3 bước 2b native (`assets2b.rs`, lệnh `izumi pipeline assets2b`, cờ `--engine` trong `2b_gen_assets.py`, golden 7 ca `parity_2b`, INTENTIONAL_STRICTNESS: lease cả batch, cache đủ tham số, kiểm file tồn tại, validate trước gửi, retry GET). PR #35 (nhánh `claude/chang3-3-4-blender-shot-cache`, squash `9350e46`): mục 3.4 shot Blender (`blender.rs`, khóa băm nội dung v2 đồng bộ `_shot_key` Python qua golden `parity_blender` 6 ca, cache `scene_cache` khóa `blender:`, một lease GPU cho cả lô, lệnh `izumi pipeline blender-shots`, cờ `--engine` trong `4_build.py`). Mục 3.2 (PR #37, squash `526b310`): bước tts native (`tts.rs`, lệnh `izumi pipeline tts`, cờ `--engine rust` trong `opencut_ptc.py`, khóa `tts:` băm JSON + từ điển, golden `parity_tts` 6 ca, mock textts axum 7 test). Chưa làm: vòng QC sang Rust; Blender và textts/Aivis thật chưa kiểm trên máy Windows. Mục 3.1 có kiểu cho `assemble`, `check-audio`, `dialogue`, `lesson`; chặn lỗi luật server phía client; test drift với `server.py` và `core/models.py`. Chưa làm: đối chiếu `izumi.commands.json` (catalog chưa có lệnh textts), 3.2–3.4. (Ghi chú cũ bên dưới)  `src/textts.rs` + `tests/textts_mock.rs` (5 test): kiểu theo `server.py`, trường thừa bỏ qua. Chưa làm: endpoint ghi (`/dialogue`, `/lesson`, `/assemble`, `/check-audio`), đối chiếu với `izumi.commands.json`, 3.2–3.4. Trước đó: `crates/izumi-pipeline/tests/mock_services.rs`: 5 test server `axum` giả cho `AivisClient` (thành công, lỗi audio_query/synthesis, JSON hỏng, dịch vụ không chạy). Sửa lỗi thật: JSON `audio_query` hỏng trước đây bị thay bằng `{}` rồi vẫn gọi `/synthesis`, nay báo `InvalidResponse`. Chưa làm: 3.1–3.4 (client sinh từ danh mục lệnh, tts, imeji, Blender). Timeout 30 s chưa test (quá lâu). |
| 2 | 2.2 (QC âm thanh, phần thuần), 2.3 (chuỗi mix/sidechain), 2.4 (đối số brand), 2.6 (`Frames`/`Seconds`) | Đang làm | `c89e3a2`, `3ac42cb`, `1bd40fe`, `bdd0b65`, `1d71bd0`, `5565b6c`, `8967337`, `4fd375a`, `d2e8660`, `4f73181` | `izumi-media::qc` chấm LUFS/true-peak từ số đo `loudnorm` (4 test). `izumi-media::mix` port đúng `MUSIC_FILTER`/`DUCK_FILTER` của `lesson_audio.py` với golden từ Python (4 test). `izumi-media::units` đổi giây↔khung hình qua fps, test đi-về trên lưới (4 test). Mục 2.4 xong (`1d71bd0`): đối số brand có golden từ `brand_intro.py`. Mục 2.1 mới có plumbing (`bdd0b65`) và bộ 12 ca parity Coder sinh từ `3_gate_coder.py` (`5565b6c`). Port luật 1/4 (hash duyệt) ở `1bd40fe`, luật 2/4 (độ phủ storyboard) ở `3ac42cb`, luật 3/4 (lane `factory`) ở `c89e3a2`, cả ba có parity Python. Luật `tsc` (`4f73181`) xong: đủ 4/4 luật 2.1, `tsc` thật qua `izumi-gate::tsc`, parity `golden_tsc.json` (19 PASS, 20 TSX_TSC); 4 ca cũ `parity_coder/01-04` đổi kỳ vọng sang trượt, đã đối chiếu Python. Mục 2.1 xong (PR #25, `97c5949`): `build_lesson_plan` dùng bước native làm mặc định sau khi parity tổng `parity_full` (24 ca) xanh; luật AST bằng `ruff_python_parser` (MIT, `cargo deny` đạt); TSX giữ `oxc` với ánh xạ mã và pass AST bổ sung. ⚠️ Cần thầy duyệt: đổi mặc định sang native (đã thực hiện theo yêu cầu 'chỉ khi parity xanh'); quyết định giữ luật `CODER_DYNAMIC_IMPORT` (Rust chặt hơn Python). Khác biệt có chủ đích: `CODER_EMPTY_SCENES` (Rust) báo bài có `make_visuals.py` nhưng 0 lời gọi cảnh; Python không có luật này. Giữ làm guardrail chặn khung rỗng trước khi render. Kiểm tra cấu trúc `scripts.vislib` / `Lesson(...)` / `L.save` đã port (`3bc31c6`, PR #24). PR #28: lệnh `izumi gate approve-tsx` (#11 hoàn tất), độ phủ bỏ nhánh chết bằng AST (#10); #5 giữ cảnh báo; #6/#7/#8 không theo dõi biến trung gian (quyết định). P2 xong. Giao diện duyệt TSX trên Tauri (PR draft, nhánh `claude/tauri-ui-approve-tsx`): mục 5 "Custom Scenes Approval" gọi `preview_tsx_approval` và `confirm_tsx_approval` (đều dùng `izumi_gate::tsx_approval`); 5 test Rust xanh; trạng thái và nút duyệt theo gate TSX. ⚠️ Cần thầy duyệt: `confirm` nhận thêm `expected_digest` (chống TSX đổi giữa lúc xem và lúc duyệt), khác tên tham số trong yêu cầu gốc. PR #27 (Bước C, nhóm P1 của 12 lỗ hổng gate Python, chỉ siết Rust): #7, #6, #9, #8, và khóa duyệt TSX #11 (`build/.approved_tsx_hash`, chờ thầy chỉ định cách duyệt). P2 còn lại: #5, #10. PR #26 (hardening sau audit): luật accent fail-closed (thiếu Lottie thì chặn), chặn tên trần `CustomSceneShell` bằng test bất biến, `run_build` chuyển job `failed` khi lỗi sau khi tạo job (trước đây kẹt `building`), khôi phục test đường lỗi, ngưỡng BGM 48 khớp Python. Chưa làm: 2.2 chạy thật với FFmpeg, 2.5 (chạy thật, cần máy). ⚠️ `build_auto_duck_args` trong `lib.rs` là bản nháp không có nơi dùng và lệch Python: đề xuất xóa, chờ thầy duyệt. |
| 4 | 4.2 (ghi `visuals.ops.json`: `recorder.py`, golden 6 ca, khảo sát 38 thư mục kho bài cũ, `izumi-vislib::ops`) — Xong (`fd62881`). 4.1 (schema `VisualsFile` + ts-rs, luật Q2 mirror `validate.ts`, `izumi vislib validate` / `export-ts`) | Đang làm (chưa commit) | — | Crate `izumi-vislib`. Schema khớp `types.ts`; 102 file `visuals.json` (74 kho bài + 4 trong git + 24 shadow) parse 100%. Luật đợt 1 là phần không cần ngữ cảnh ngoài; port đầy đủ còn lại: cue theo SRT, accent theo lottie, file ảnh/sprite, `ink`. Golden: `scripts/vislib_golden.ts` sinh từ chính `validate.ts` (6 fixture); test kiểm lỗi Rust = lỗi TS trên fixture. Kho bài thật: 17 lỗi, 10 do `overlay.kind` ngoài danh sách TS (`bokeh_cool`, `bokeh_warm`, `sparkle_dust`, `sunbeam_diagonal`) và 7 do `join` ký tự rộng (`、／＋・`). ⚠️ Cần thầy duyệt: sửa dữ liệu bài hay mở rộng danh sách TS. |
| 4 | 4.3a PR 1 (`py`, `presets`, `profiles`, `guardrails`, golden `vislib_core`) | DONE (PR #42, merge `01b336d`) | `3ab37ce`, `e81d7b5` | Port nền vislib, PR 1 trong 2 PR xếp chồng (D9) |
| 4 | 4.3a PR 2 (`timepoint`, `boards`, `effects_menu`, `asset_index`) | Đang làm (PR draft) | `3f9c49b`, `af6d038` | Golden 4 module khớp tuyệt đối Python (1700 ca). Rust chặt hơn Python ở các ca `Unsupported` (D7), golden không sinh các ca đó |
| 4 | 4.3b (`timelock` → `izumi-vislib`, 2 PR: hàm thuần + tracker + manifest trong bộ nhớ; loader đọc file + `save`) | PR 1 xong (`e617e9c`), PR 2 xong (`4df80fa`), chờ CI và duyệt | `beece91`, `e617e9c`, `4df80fa` | Python vẫn là đường chạy thật (chỉ port). Quyết định đã duyệt: Unsupported cho NaN/Infinity, chữ số ngoài ASCII; `\s` mô phỏng đủ ``–`` |
| 4 | 4.3c PR 1 (`layout_solver`, golden `vislib_layout` 1433 ca) | Đã merge (PR #47, merge `2d8cc50`) | `ae48b03` | Port bố cục 16:9/9:16 khớp Python trên mọi ca không thuộc D-A/D-B. Ngoại lệ đã duyệt: drill (int/float/bool qua `py_str`), `answer` int của `practice`, bỏ qua quét `custom_props` của `custom_scene`. Còn 41 ca D-B và 3 ca D-A (đều là ca viết tay cố ý). Không còn ca D-A thật trong kho bài |
| 4 | 4.3c PR 2 (`enrichment`, golden `vislib_enrichment` 1289 ca) | Đang làm (chưa push) | `cf0bf5d` | Golden sinh từ `enrichment.py` (38 ca viết tay, 591 bài thật, 660 fuzz; 72 ca D-A). Port `izumi-vislib::enrichment` khớp tuyệt đối các ca không D-A; D-A: `float()` nhận bool/chuỗi, `utterance_id` không phải chuỗi. Hết 4.3c khi PR 2 merge |
| 4 | 4.4 PR 1 (`izumi-vislib::builder` + golden Python `vislib_builder`) | Đang làm (Draft PR 1) | — | Port `Lesson` (vn, practice, dialogue, conv, intro/outro, compile). Chưa có custom_scene/check/save/short (PR 2 gồm replay + CLI `izumi vislib replay`) |
| 4 | 4.4 PR 2 (`custom_scene`, `check`, `save`, `short`, `izumi-vislib::replay`, CLI `izumi vislib replay`, golden `vislib_ops` 16 ca) | Đang làm (Draft PR #51) | `3438cc1` | Phát lại 16 ca khớp byte (sha256 + `expected/`); `synth-05-raises` đúng kiểu lỗi. Chưa có: `TimePoint` làm `span` của `custom_scene`, `compile`/`cast`/`bg_for_outfit` trong replay. Hai script tools đỏ có sẵn (xem báo cáo) |
| 4 | 4.5 PR 1 (`visuals.toml` viết tay → ops 4.4 → `visuals.json`; gate `visuals_toml::check`) | Đang làm (Draft PR #52) | `8a171fe` | Phạm vi: vn, dialogue, practice, conv, custom_scene, intro/outro, short, save (boards chờ PR 2). Hai ca viết tay `synth-03`/`synth-04` khớp byte `expected/` Python. Gate chặn lỗi dịch và mọi luật `validate_visuals`; `synth-04` bị chặn đúng luật `parts` của Python (ca dựng builder, không phải bài hợp lệ). |
| 4 | 4.5 PR 2 (boards qua `{ fn, args, kwargs }`; `synth-01` và `biz-mail-ch4-2` sang `visuals.toml`; mẫu `docs/VISUALS-TOML-MAU.md`) | Đang làm (Draft PR #53) | `d0b7074` | Hai ca mới khớp byte `expected/` Python (17 cảnh, intro/outro, email/compare/chalk/drills, short). Chưa có ca Python riêng cho 8 hàm boards; chưa chạy `upload_pack.ps1`. |
| 4 | 4.6 PR 1 (`izumi build` dựng `visuals.toml` qua bước native `vislib_toml`; gate `visuals_toml::check`; log `_logs/vislib_toml.log`) | Đang làm (Draft PR) | `30e3836` | Chọn nguồn bằng `--visuals auto\|make\|toml`; có cả hai file thì lỗi. 5 bài thật do Nagi soạn sau khi merge; log bật mặc định tới khi nghiệm thu. |
| 4 | 4.6 PR 2 (tài liệu và gói Drive: `video-pipeline.md` và `SKILL-CODER.md` ưu tiên `visuals.toml` cho bài mới; `VISUALS-TOML-MAU.md` vào `01_QUY-TAC/`; mẫu `biz-mail-ch4-2/visuals.toml` vào `03_MAU-CODER/`) | Đang làm (Draft PR) | `58d93da` | Chưa chạy `upload_pack.ps1`; chờ PR xanh và merge rồi mới đồng bộ Drive. |
| — | Skill Remotion cho vai Coder (ngoài lộ trình Rust) | Đang làm (Draft PR) | `a4e4a0c` | Đồng bộ skill Remotion 4.0.548, thêm `remotion-coder.md`, con trỏ trong `video-pipeline.md`, `build_pack.ps1` và gói Drive. Chờ CI xanh và merge rồi mới `upload_pack.ps1 -Update`. |
| 5 | 5.1 (gộp workspace Rust: `apps/opencut/apps/cli` và `crates/{media,project,render}` vào `Cargo.toml` gốc, một `Cargo.lock`, một config FFmpeg ở gốc, `target/` ở gốc, `opencut-*` trong `check_rust_arch.py`) | Code đã merge (PR #57 `778f353`). Nợ nghiệm thu chạy thật trên Windows: gom vào đợt tổng duyệt giữa kỳ trước Chặng 6 | `f247f06`, `778f353` | Edition 2024 khai báo riêng 4 crate OpenCut; izumi giữ 2021; resolver 3; toolchain 1.98.1 (`.prototools` đồng bộ). Job Windows loại `opencut-media/render/cli` vì cần FFmpeg; job Linux `opencut-rust` build FFmpeg đúng bản ghim từ mã nguồn (prebuilt trên release trả 404). Chưa chạy được job Linux trên máy này. |
| 5 | 5.2 (render trong tiến trình qua `opencut-render`, feature `native-render`; `scenes` vẫn Python) | Code đã merge (PR #58 `2543bfc`). Nợ nghiệm thu chạy thật trên Windows: gom vào đợt tổng duyệt giữa kỳ trước Chặng 6 | `78a01bf`, `2543bfc` | Golden `plan.*.json` không đổi. Python không bỏ qua render theo tên file: chỉ nhận `IZUMI_NATIVE_RENDERED_MP4` do Rust đặt. Checklist: tắt llama-server/Ollama trước khi render (máy 16 GB). Nghiệm thu byte `project.json`/sidecar và ±1 frame: chưa chạy trên bài thật. |
| 5 | 5.3 (scene_cache sang Rust: băm, plan, kho clip; PR 1 + PR 2) | Code đã merge (PR 1 #59 `8689a3b`, PR 2 #60 `bcf8f77`). Nợ nghiệm thu chạy thật trên Windows: gom vào đợt tổng duyệt giữa kỳ trước Chặng 6 | `8689a3b`, `bcf8f77` | Golden khớp `scene_cache.py`; tỷ lệ render lại 1 cảnh: 1.41%–12.99% (≤ 30%). PR 2 nối vào luồng thật. |
| 5 | 5.4 (song song có kiểm soát: Remotion tối đa 2 cảnh, RAM đang dùng từ 12 GB hạ về 1 cảnh, cờ `--scene-concurrency`; GPU = lease hub 1) | Xong: code đã merge (PR #61 `4c04f56`); số đo chốt và chuyển Xong ở #63 `c1cf466` (benchmark: 1,29×, xem báo cáo 5.4). Nợ nghiệm thu chạy thật trên Windows: gom vào đợt tổng duyệt giữa kỳ trước Chặng 6 | `0fcdce3`, `4c04f56`, `c1cf466` | Pool 2 cảnh: 280,1 s → 216,6 s (−22,7%); warm cache 1,7 s (19/19 hit); peak RAM đang dùng 10,76 GB (tuần tự) / 11,37 GB (song song); 0 lần backpressure; `--verify` pass |
| 5 | 5.5 (bộ mã hoá: NVENC HQ cq19 cho preview, NVENC HQ cq25 cho bản cuối, x264 khi không có GPU/lease) | Code đã merge (PR #64 `91c293b`, PR #65 `96d3503`). Nợ nghiệm thu native-render trên bài thật: gom vào đợt tổng duyệt giữa kỳ trước Chặng 6 | `91c293b`, `96d3503` | Số đo: báo cáo 5.5 PR 1. Nghiệm thu native-render trên bài thật: chưa chạy |
| 5 | 5.6 (DOM audit + preview: Rust đọc có kiểu `layout_report.json`, `preview_manifest`) | Code đã merge (PR #66 `382888f`, PR #67 `3e078cc`, PR #68 `fa3004d`). Nợ nghiệm thu chạy thật trên Windows: gom vào đợt tổng duyệt giữa kỳ trước Chặng 6 | `382888f`, `3e078cc`, `fa3004d` | Golden layout thật từ `lesson.ts check --audit-mode` (6/6 cảnh, 0 lỗi); `preview --manifest` chạy thật trên `lesson-sample` (6 PNG); schema + CI `--check`. |
| 6 | 6.1a (bỏ evictor; đặc tả 106 ca `tests/parity/*.json`, khung `parity_spec`) | Đang làm (PR chờ CI) | `0a013fb` | Phân loại 106 ca: 6.0 = 20 · 6.2 = 25 · 6.3 = 18 · 6.4 = 9 · 6.5 = 21 · 1.2/1.3 = 10 · bỏ theo Q5 = 3. Chốt 2026-12-06: tách `test_machine` sang 6.0; GPU ở 1.3; xóa evictor ở 6.1a; shadow 6.6 chỉ thầy duyệt cắt sau 1 tuần sản xuất. Chưa làm: 6.2–6.6. |
| 5 | Tổng duyệt 1 (nghiệm thu thật trên Windows, RTX 5060 Ti, bài `biz-mail-ch4-2`): 2.2, 5.2, 5.5, 5.6 | PASS | PR «tổng duyệt 1 + 4 bản vá» (commit ghi sau khi merge) | 2.2: -15.96 LUFS, 6/6 ok. 5.2: 0 frame lệch. 5.5: `h264_nvenc` cq25 + lease hub. 5.6: 7/7 PNG, manifest v1. Bốn bản vá theo đường chạy thật: `strip_win_verbatim` (WinError 123), không xin lease kép khi `native-render`, bỏ `stage_scenes` khi có `IZUMI_NATIVE_RENDERED_MP4` và `<name>.project.json`, và `tracing` cho `izumi pipeline`. |
| — | Pha 3.3 Golden Canary (PR draft) | Đang làm (Draft PR) | `78d8b16` | `izumi-pipeline::canary` + `izumi gate canary freeze`/`run`; N=2 drift ±3/±5; gitignore `workspace/canary`. Chưa merge. |
| — | Pha 3.5 Adaptive & Settled-Frame Critic Sampling (PR draft) | Đang làm (Draft PR) | `7f319d8` | `preview-sampling.ts` + manifest v1 + Gemini File API fallback + gate preview jpg/webp; PR 1 không đụng rubric, bump `japanese_lesson_v1` 1.1 để PR 2. Chưa merge; local còn tồn đọng FFmpeg 8.1.3 404 và ca parity `19_tsc_valid`. |
| 8 | Bước 1/4 trước khi cắt Python: vá cổng preview (layout report, manifest, vân tay đầu vào), gắn điểm chất lượng với đầu vào, khóa `is_micro_lesson`, `lesson.ts audit-preview` | Đang làm (Draft PR) | `dfe11b6`, `3c7bd2a` | `audit-preview` chưa nối `plan.rs` (Bước 3). Còn Bước 2–4. |
| 8 | Bước 2/4: media native (brand, mix, âm thanh, QC video), brand tĩnh | Đang làm | `3b65324` | Còn `assets2b`, chuyển script phụ; xóa script Python dồn sang bước 3. |
| 8 | Bước 2 phần 2: assets2b + script phụ | Xong trên nhánh `feat/ch8-assets2b-callers` | `6994ac5` | 2026-12-08 |
| 8 | Bước 3 (3a–3d): QC video `freezedetect` + sidecar Whisper, `izumi media qc-report`, render fail-closed + hậu kiểm MP4, bước gộp `audit preview` (cờ `--audit-preview`) | Đã merge (PR #118–#121) | `89b257c`, `86f1a1a`, `6fb0a62`, `8b9774f` | `audit preview` mặc định tắt để giữ `plan_parity`. |
| 8 | Bước 3 (3e–3g): `qc-report --json` + MCP `qc_project` gọi `izumi`; `NativeStep::BlenderShot` (kèm sửa log và `cwd`); bước `tts` mặc định engine Rust | Đã merge (PR #122–#125), đang làm tiếp | `0137609`, `896de13`, `1db1137`, `a4f2306` | MCP `qc_project` không còn kiểm giọng so với furigana (AivisSpeech). Engine Rust chỉ là mặc định khi chạy qua `runner.rs`; `IZUMI_TTS_ENGINE=python` để quay lại. 3e–3g mới kiểm bằng unit test và CI, chưa chạy bài thật. Chưa xong Chặng 8. |
| 8 | Bước 3h: bỏ qua đuôi Python `opencut_ptc.py --render` sau `opencut-render` native khi không có `--short`/QBank/`factory_db` (tự ghi `<name>.qc.json` bằng Rust) | PR #127 | `feat/ch8-skip-python-render-tail` | Giữ fallback an toàn về `opencut_ptc.py` khi có `--short`, `questions` QBank hoặc `OPENCUT_FACTORY_TRACK=1`; sẵn sàng vào burn-in 10 bài liên tiếp trước khi cắt script Python cũ. |
| 6 | Cắt Hub Python (xóa `hub/izumi/*.py`, `hub/tests/`, `hub/izumi.cmd`; `start-izumi.cmd` gọi `izumi.exe hub dashboard --up --open`) | DONE | PR #132–#133 | Hub Rust (`izumi-hub`) thay thế 100% Hub Python. |
| 8 | Bước 3i–3l: port `tts_stage.rs`, `scenes_stage.rs`, `qbank.rs` (`izumi pipeline qbank`), `short.rs`, `izumi-db::factory` | DONE | PR #134–#137 (`eb72203`, `9eca813`) | Cắt hoàn toàn fallback sang `opencut_ptc.py` cho cả bài thường, QBank, `--short` và `--factory-db`. |
| 8 | Bước 4–5: xóa `opencut_ptc.py`, `4_build.py`, `2b_gen_assets.py`; dọn mã chết `runner.rs` & đồng bộ tài liệu/quy tắc AI | DONE | PR #138–#139 | Giữ nguyên ML/3D/Remotion engines (`textts`, `imeji`, `izumi_blender`, `apps/intro`, `whisper_sidecar.py`) và parity fixtures Rust. |

**Ghi chú Chặng 5 (cập nhật):** toàn bộ code Chặng 5 (5.1–5.6) đã vào `main`. Bốn dịch vụ thật trên máy Windows RTX 5060 Ti đã qua smoke-test: AivisSpeech (4 giọng), `textts`, `imeji_v2` (CUDA 12), Blender 4.5.17 LTS (EEVEE Next/OptiX). Phần nghiệm thu end-to-end trên máy thật (5.2/5.5 `native-render`, 1.6 shadow, 2.2/2.5 FFmpeg, 4.6 năm bài `visuals.toml`) gom vào đợt Tổng duyệt giữa kỳ trước Chặng 6.

## Báo cáo tiến độ — 2026-12-05 — Claude Code
**Chặng / mục:** Chặng 4 · 4.2
**Đã xong:** bộ ghi ops (`apps/opencut/scripts/vislib/recorder.py`, bật bằng `IZUMI_RECORD_OPS`, strict bằng `IZUMI_RECORD_OPS_STRICT=1`); lõi kiểm ba bước (`tools/vislib_ops.py`); golden 6 ca `tests/golden_lessons/fixtures/vislib_ops/` (`tools/gen_vislib_ops_golden.py`); driver khảo sát kho bài (`tools/record_vislib_ops.py`); crate `izumi-vislib::ops` (`src/ops.rs`, `tests/ops_fixtures.rs`).
**Kiểm chứng:** `python -m unittest discover -s tools/tests -p "test_vislib_ops.py"` 8/8 (sau đó 10 test tổng); `gen_vislib_ops_golden.py --check` OK; `cargo fmt --check`, `clippy -D warnings`, `cargo test --workspace`, `cargo doc -D warnings`, `cargo deny check` đều pass; test `#[ignore]` trên kết quả khảo sát pass. Khảo sát 38 thư mục: 13 OK, 10 script lỗi (đã ghi và phát lại đúng), 15 không có `make_visuals.py`, 0 lệch byte.
**Chưa xong / lệch:** (1) Đầu ra hiện có trong kho bài cũ không khớp byte với bản dựng lại bằng vislib hiện tại (ví dụ `biz-letter-ch1`: schema_version, layout, lineSprites khác), nên không dùng được làm "đáp án" cho 4.4; cần dựng lại bằng vislib hiện tại. (2) 10 bài lỗi do preset đã cấm (`BOKEH_WARM`, `SUNBEAM_DIAGONAL`), `short()` đặt span sai, và ảnh thiếu (`imeji-images/...`). Chưa sửa bài theo đúng quyết định Q2/Q9. (3) Thông báo lỗi khi phát lại ops bị sửa là `KeyError`, không phải "kết quả khác bản ghi"; việc phát hiện vẫn đúng nhưng cần làm rõ trong `recorder.py`. (4) Chưa nối CI.
**Bước tiếp theo:** (1) Nối `gen_vislib_ops_golden.py --check` và unittest `test_vislib_ops.py` vào CI (`.github/workflows/`). (2) ⚠️ Cần thầy duyệt: 10 bài lỗi preset/short()/ảnh xử lý thế nào (sửa bài, hay chấp nhận ghi lỗi làm golden). (3) Làm rõ thông báo lỗi khi phát lại mismatch trong `recorder.py`, rồi commit nhánh `claude/chang4-2-vislib-ops` (không gồm `lease_guard.rs`, `runner.rs`).

## Báo cáo tiến độ — 2026-12-05 — Claude Code (4.3a PR 1)
**Chặng / mục:** Chặng 4 · 4.3a, PR 1 (PR #42, draft).
**Đã xong:** `izumi-vislib::{py, presets, profiles, guardrails}`, `assets_fs`; golden `tests/golden_lessons/fixtures/vislib_core/` sinh bởi `tools/gen_vislib_core_golden.py` (py 2289 ca, presets 253, profiles 45, guardrails 2292 gồm 19 ca Python crash); `tests/core_golden.rs` (mọi ca khớp tuyệt đối, kể cả thứ tự cảnh báo), `tests/core_constants.rs` (drift hằng), `tests/core_props.rs` (proptest); bước CI `gen_vislib_core_golden.py --check`; `IZUMI_VISLIB_LOTTIE_DIR` trong `guardrails.py`, golden ops 4.2 sinh lại (chỉ đổi `vislib_sha256`).
**Kiểm chứng:** `tools/review.ps1 -StrictUnwrap` pass (fmt, clippy `-D warnings`, test + doctest workspace, doc `-D warnings`, `cargo audit` chỉ cảnh báo `chrono` có sẵn, machete sạch); clippy nghiêm `unwrap_used/panic/todo/unimplemented` pass; `check_rust_guardrails.ps1` 0 lỗi (5 cảnh báo CLONE_REASON ở crate khác, có sẵn); `check_rust_arch.py` pass; `cargo deny check` pass; `ruff check .` pass; `python tools/test_architecture.py` 10/10; `gen_vislib_core_golden.py --check` và `gen_vislib_ops_golden.py --check` OK, kể cả khi giả lập FS phân biệt hoa/thường như Linux CI.
**Chưa xong / lệch:** `boards`, `timepoint`, `effects_menu`, `asset_index` (PR 2). Golden lộ một lệch thật đã sửa: `repr(float)` khi giá trị nằm đúng giữa hai dãy ngắn nhất (Rust làm tròn lên, Python nửa-chẵn). CI của PR #42 chưa xem kết quả.
**Bước tiếp theo:** (1) ⚠️ Thầy xem, chuyển PR #42 khỏi draft và merge. (2) Sau merge, mở PR 2 từ `main` (`timepoint` → `boards` → `effects_menu` → `asset_index`). (3) Nếu CI của PR #42 đỏ thì sửa trên cùng nhánh trước khi merge.

## Báo cáo tiến độ — 2026-12-05 — Claude Code (4.3a PR 2)
**Chặng / mục:** Chặng 4 · 4.3a, PR 2 (draft, nhánh `chang4-3a-pr2`).
**Đã xong:** `izumi-vislib::{timepoint, boards, effects_menu, asset_index}` và `py::seq`; golden `vislib_core/{timepoint,boards,effects_menu,asset_index}` sinh bởi `tools/gen_vislib_core_golden.py` (`3f9c49b`: 14 + 1183 + 488 + 15 ca, gồm fuzz đối số sai cho `boards` và cảnh từ storyboard parity cho `effects_menu`); code `af6d038`; `tests/core_golden.rs` (mọi ca khớp tuyệt đối, có test buộc golden `boards` phủ đủ 13 hàm và mọi loại ngoại lệ), `tests/core_constants.rs` (drift hằng `effects_menu`, `asset_index`), `tests/core_props.rs` (không panic với đối số bất kỳ, bất biến `chalk`, cảnh báo trần đứng đầu, `TimePoint` đi-về JSON, `scan_group` tên gốc duy nhất và đã sắp).
**Kiểm chứng:** `tools/review.ps1 -StrictUnwrap` pass (fmt, clippy `-D warnings`, test workspace, doc `-D warnings`, `cargo audit` chỉ cảnh báo có sẵn, `unwrap()` = 0); clippy nghiêm `unwrap_used/panic/todo/unimplemented` trên `izumi-vislib` pass; `cargo test -p izumi-vislib` (55 unit, 6 constants, 10 golden, 11 props); `cargo deny check` pass; `ruff check .` pass; `python tools/test_architecture.py` 11/11; `gen_vislib_core_golden.py --check` và `gen_vislib_ops_golden.py --check` OK trên Python 3.10 và 3.15.
**Chưa xong / lệch:** (1) API `boards` là một cửa `call(name, args, kwargs)` cộng `chalk` công khai, không phải 13 hàm có kiểu riêng: giữ đúng binder và loại lỗi của Python. (2) Rust chặt hơn Python (D7, `VislibError::Unsupported`): `TimePoint` sai kiểu trường, `float()` trên chữ số ngoài ASCII, `dict.update` với khóa không phải chuỗi; golden fuzz không sinh các ca này. (3) Vòng lặp symlink trong `asset_index` báo lỗi `Walk` (D10). (4) Golden `asset_index.scan_group` gọi với `folder` là chuỗi nên Python không cắt nhánh `prune` (`str == Path` là False); harness Rust truyền `prune` rỗng để mô phỏng đúng, còn `scan()` vẫn cắt. (5) `guardrails.rs` còn `py_iter` riêng trùng `py::seq::py_iter`. (6) CI của PR chưa xem kết quả.
**Bước tiếp theo:** (1) ⚠️ Thầy xem PR 2, chuyển khỏi draft và merge. (2) Gộp `py_iter` của `guardrails.rs` vào `py::seq` (PR nhỏ sau). (3) ⚠️ Thầy duyệt có giữ các ca `Unsupported` (D7) chặt hơn Python không, rồi mở 4.3b.

## Báo cáo tiến độ — 2026-12-05 — Claude Code (4.3b PR 1)
**Chặng / mục:** Chặng 4 · 4.3b, PR 1 (nhánh `chang4-3b`, commit `e617e9c`).
**Đã xong:** `izumi-vislib::timelock`: `text.rs` (clean_text_for_tts, ruby, bookmark, katakana), `interp.rs` (TimeInterpolator), `audio_query.rs` (audio_query_duration, mora_timings, moras_from_audio_query), `mod.rs` (WordTiming, Utterance, TimeAnchor, attach_words, interpolate_words), `tracker.rs` (VoiceoverTracker), `manifest.rs` (AudioManifest trong bộ nhớ: resolve, span, at, track, word, to_dict; normalize_utterance_index). `guardrails.rs` dùng `py::seq::py_iter` (`c837b1a`). Golden: harness ép float `start_s`/`end_s`/`xs`/`ys`, sinh lại `expected.json` (1745 ca); `tests/timelock_golden.rs`.
**Kiểm chứng:** `cargo test --workspace` pass (gồm `timelock_golden`: 1655 ca PR 1 khớp Python, 90 ca PR 2 bỏ qua; 16 unit test timelock); `cargo fmt --check` OK; `cargo clippy --workspace --all-targets -D warnings` OK; `RUSTDOCFLAGS="-D warnings" cargo doc` OK; `cargo deny check` OK; `tools/review.ps1 -StrictUnwrap` (unwrap = 0); `python -m ruff check .` OK; `tools/test_architecture.py` 11/11; `tools/sync_agent_rules.py --check` OK; `gen_vislib_core_golden.py --check` OK.
**Chưa xong / lệch:** (1) Chưa port `from_audio_queries` và `from_script_fallback` (trong bộ nhớ, không đọc file); chúng nằm ngoài golden Rust hiện tại, nên chưa được kiểm. (2) Các loader đọc file, `save`, `parse_script_lines_for_manifest` thuộc PR 2 như kế hoạch. (3) Harness coi `start_s`/`end_s` là float, Rust nhận f64; lệch kiểu int/float của Python không được mô phỏng (đã nêu trong tài liệu module). (4) `normalize_utterance_index` với đầu vào số nguyên là đồng nhất, test runner xử lý trực tiếp vì API Rust chỉ nhận chuỗi. (5) Chưa chạy trên CI.
**Bước tiếp theo:** (1) Thầy duyệt chuyển `from_audio_queries` và `from_script_fallback` sang PR 2 (nhóm khởi tạo và loader của `AudioManifest`). (2) Viết PR 2: `from_audio_queries`, `from_script_fallback`, `from_audio_manifest`, `from_timeline`, `from_project`, `from_lesson_dir`, `save`, `parse_script_lines_for_manifest`, kèm golden các ca tương ứng. (3) ⚠️ Khi CI PR 1 (#44) xanh toàn bộ, thầy duyệt merge.

## Báo cáo tiến độ — 2026-12-05 — Claude Code (4.3c PR 1)
**Chặng / mục:** Chặng 4 · 4.3c, PR 1 (nhánh `claude/chang4-3c-pr1`; commit golden `ef31e4e`).
**Đã xong:** `izumi-vislib::layout_solver` (16:9 và 9:16: compare, grammar, email, vn, generic; đo chữ; `allocate_cue_slices`; `slice_anchor`); golden `vislib_layout` do `tools/gen_vislib_layout_golden.py` sinh (1424 ca, `--check` trong CI trên 3.10/3.12/3.15); `tests/layout_golden.rs` (khớp tuyệt đối, kiểm drift hằng và regex); `tests/layout_props.rs` (proptest: không panic, `font_scale` thuộc `FONT_SCALE_STEPS`, cắt cue liền nhau không chồng lấn).
**Kiểm chứng:** `cargo fmt --all -- --check` OK; `cargo clippy --workspace --all-targets -- -D warnings` OK; `cargo test --workspace` OK; `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` OK; `cargo deny check` OK. Python 3.10 và 3.15 chạy được cục bộ, 3.12 chưa chạy được cục bộ (CI sẽ kiểm).
**Chưa xong / lệch:**
(1) ✅ Đã duyệt và làm: `answer` int của cảnh `practice` không thuộc D-A; `custom_props` của cảnh `custom_scene` không bị quét D-A (dữ liệu tự do của component, layout chỉ pass-through). Không còn ca D-A thật trong kho bài; 3 ca D-A còn lại là ca viết tay cố ý.
(2) 11/16 ca ops 4.2 chưa chạy lại được cục bộ (thiếu `yaml`, thiếu `BOKEH_WARM`/`SUNBEAM_DIAGONAL`).
(3) Trường email 16:9 có override `atLine` chạm D-B ở mức cấp phát.
(4) Rust chặt hơn Python ở các trường số không thuộc NUM (`x`, `y`, `size`, `atLine`) khi nhận chuỗi → `Unsupported` (D7).
(5) `TypeError`/`AttributeError` chỉ so loại ngoại lệ, không so thông điệp.
(6) `solve_scenes` chỉ nhận list/tuple.
(7) `.github/workflows/python-js.yml` chưa được kiểm YAML cục bộ.
**Bước tiếp theo:** (1) ⚠️ Thầy quyết D-A của `practice` ở mục (1) trên; nếu nới, đổi bộ sinh golden và `layout_solver` rồi sinh lại `expected.json`. (2) ⚠️ Thầy quyết định có chấp nhận các mục (4)–(6) như khác biệt có chủ đích không. (3) Sau khi thầy duyệt, mở draft PR và chạy CI; PR 2 (`enrichment.py`) làm sau khi PR 1 merge.

## Báo cáo tiến độ — 2026-12-05 — Claude Code (4.3b PR 2)
**Chặng / mục:** Chặng 4 · 4.3b, PR 2 (nhánh `chang4-3b-pr2`, commit `4df80fa`, từ `origin/main` `0b9c7b1`).
**Đã xong:** `timelock/load.rs`: `from_audio_queries`, `from_script_fallback`, `from_audio_manifest`, `from_timeline`, `from_project`, `from_lesson_dir`, `build_audio_manifest_from_timeline`. `timelock/save.rs`: `dumps_indent2` và `AudioManifest::save`. `timelock/script.rs`: `parse_script_lines_for_manifest`. Golden: `tests/timelock_golden.rs` chạy đủ 1745 ca, không còn bỏ qua ca nào.
**Kiểm chứng:** `cargo test --workspace` (55 suite, 0 lỗi); `timelock_golden` 1745/1745 khớp Python; `cargo fmt --check`, `clippy --workspace --all-targets -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc`, `cargo deny check` đều pass; `tools/review.ps1 -StrictUnwrap` exit 0 (unwrap = 0); `python -m ruff check .` pass; `tools/test_architecture.py` OK; `tools/gen_vislib_core_golden.py --check` OK.
**Chưa xong / lệch (thầy đã duyệt):** (1) JSON hỏng và byte UTF-8 hỏng trả `ValueError` (Python: `JSONDecodeError`/`UnicodeDecodeError`, đều là `ValueError`); đọc file dùng UTF-8 nghiêm, không còn `from_utf8_lossy` (`decode_utf8_sig`, có unit test). (2) `save` từ chối NaN/Infinity (D7), Python ghi `NaN`. (3) Chưa chạy CI trên PR.
**Bước tiếp theo:** (1) Khi CI PR #45 xanh toàn bộ, báo thầy duyệt Ready + merge. (2) Sau merge: chuyển sang 4.3c (`layout_solver` + enrichment) theo lộ trình.

## Báo cáo tiến độ — 2026-12-05 — Claude Code (4.3c PR 2)
**Chặng / mục:** Chặng 4 · 4.3c, PR 2 (nhánh `claude/chang4-3c-pr2`; commit golden `cf0bf5d`).
**Đã xong:** golden `vislib_enrichment` (`tools/gen_vislib_enrichment_golden.py`, 1289 ca) và port `izumi-vislib::enrichment` (`enrich_scene`, `enrich_scenes`, `_append_sfx`, `_line_offset_s`, `_utterance_for_line`, `SFX_KINDS`); `tests/enrichment_golden.rs` (khớp tuyệt đối, kiểm `SFX_KINDS`); `tests/enrichment_props.rs` (proptest: không panic, dedupe 0.25 giây, sắp không giảm).
**Kiểm chứng:** `cargo fmt --all -- --check` OK; `cargo clippy --workspace --all-targets -- -D warnings` OK; `cargo test --workspace` OK; `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` OK; `cargo deny check` OK; `tools/gen_vislib_enrichment_golden.py --check` OK trên Python 3.10 và 3.15 (3.12 chờ CI); `tools/test_architecture.py` 11/11 OK; guardrail CLONE_REASON không còn cảnh báo ở `enrichment.rs`.
**Chưa xong / lệch:**
(1) D-A là ngoại lệ dynamic: `float()` chỉ bị từ chối khi đường chạy Python thật sự gọi nó trên bool/chuỗi; `utterance_id` không phải chuỗi bị từ chối cả đầu vào (quét tĩnh, đúng golden). Vì vậy một số đầu vào Python chạy được vẫn bị Rust từ chối.
(2) `max(0.0, x)` với chuỗi/`None`/list ném `TypeError` (không phải D-A), theo Python; `max(0.0, False)` trả `0.0`, `max(0.0, True)` là D-A.
(3) Golden 5.1 MB (bài thật được chạy hai lần: có và không audio). Có thể rút gọn nếu thầy thấy nặng.
(4) `utterance_id` có chữ `0`/`false` cũng bị coi là D-A (quét đầu vào trước, không phân biệt giá trị sai).
**Bước tiếp theo:** (1) ⚠️ Thầy duyệt golden 5.1 MB hoặc yêu cầu rút gọn. (2) ⚠️ Thầy duyệt Ready + merge PR 2 khi CI xanh toàn bộ (3.10/3.12/3.15). (3) Sau merge PR 2 đóng 4.3c; chuyển sang 4.3d theo lộ trình.

## Báo cáo tiến độ — 2026-12-05 — Claude Code (4.4 PR 2)
**Chặng / mục:** Chặng 4 · 4.4, PR 2 (Draft PR #51, commit `3438cc1`, nhánh `claude/chang4-4-4-pr2-1edfdd`, base `main`; PR #49 đã merge nên không dùng nhánh `claude/chang4-4-4-pr1` làm base).
**Đã xong:** `izumi-vislib::builder`: `custom_scene`, `check`, `save`, `short` (`intro`/`outro` nhận thêm `video_bg`; `custom_scene` kiểm thư mục bài bằng đĩa thật, như `os.listdir`). `izumi-vislib::replay` phát lại `izumi.vislib.ops/1` (port `recorder.py`: replay, `_replay_op`, `_apply`, `_Codec`). Lệnh `izumi vislib replay <visuals.ops.json> <thư mục làm việc>`. Tài nguyên giả `tests/golden_lessons/fixtures/vislib_ops/assets.json` (159 tệp, `gen_assets.py` quét golden `expected/` và `*.visuals.ops.json`). Repo không có `AssetProbe`; test dùng `FakeAssets` (hermetic). Golden `vislib_ops` do Python sinh từ trước, không sửa tay.
**Kiểm chứng:** `cargo fmt --all -- --check` OK; `cargo clippy --workspace --all-targets -- -D warnings` OK; `cargo test --workspace` OK; `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` OK; `cargo deny check` OK; `vislib_ops_replay`: 3/3 (16 ca khớp byte sha256 và `expected/` sau CRLF→LF; `synth-05-raises` phát lại đúng kiểu lỗi; sha256 bị sửa làm báo cáo không ok); `tools/gen_gate_parity_golden.py --check` OK; `tools/sync_agent_rules.py --check` OK.
**Chưa xong / lệch:** (1) `tools/test_architecture.py` đỏ: `tools/gen_vislib_builder_golden.py:42` có `import scripts` (từ `a395b7c`, PR 1; PR này không sửa `tools/`). (2) `tools/gen_storyboard_schema.py --check` đỏ: script trỏ `pipeline/2_gate_director.py` ở gốc repo, file nay ở `apps/opencut/pipeline/` (từ `e649948`). (3) Replay chưa hỗ trợ: `TimePoint` làm `span` của `custom_scene` (trả `Unsupported`), `Lesson.compile`/`cast`/`bg_for_outfit` chưa có trong dispatch, lane luôn `creative`, so kết quả theo giá trị chứ không theo định danh đối tượng. (4) Chưa chạy `izumi vislib replay` trên bài thật (kho bài không nằm trong worktree); không ghi `visuals.json` vào kho bài.
**Bước tiếp theo:** (1) ⚠️ Thầy duyệt sửa hai script tools đỏ ở trên (PR riêng hoặc gộp vào PR này). (2) Chạy `izumi vislib replay` trên một bài thật và so với `visuals.json` đã có, chỉ đọc. (3) ⚠️ Thầy duyệt Draft PR; chưa merge.
## Báo cáo tiến độ — 2026-12-05 — Claude Code (Remotion cho Coder)
**Chặng / mục:** Ngoài lộ trình Rust · skill Remotion cho vai Coder (theo quyết định của thầy: Coder, có, có, nhánh riêng + Draft PR)
**Đã xong:** đồng bộ `apps/opencut/.claude/skills/remotion-*` lên upstream 4.0.548; thêm `apps/opencut/.agent/rules/remotion-coder.md`; thêm con trỏ vào mục Coder của `video-pipeline.md`; `build_pack.ps1` chép `remotion-coder.md`; `SKILL-CODER.md` trỏ tới file này; gói Drive đã làm mới. Commit: `a4e4a0c` (và `1cc49c2` ghi hash). PR: xem Draft PR.
**Kiểm chứng:** `python -m unittest tools/test_architecture.py` 11/11 OK (chạy trước và sau khi sửa). `python -m unittest discover -p "test_*.py"` trong `workspace/gemini-drive-pack` 9/9 OK. `python -m unittest scripts/test_assets.py` (trong `apps/opencut`) 5/5 OK. `build_pack.ps1` chạy bằng PowerShell 7.4.6 trên Linux qua bản sao tạm (chỉ đổi đường dẫn Windows sang Linux): thoát 0, 65 file. Bản sao trong gói khớp nguồn (`cmp`).
**Chưa xong / lệch:** (1) `01_QUY-TAC/assets.md` không sinh lại được trên Linux (nó quét kho media của máy Windows); đã khôi phục từ git, cần chạy `build_pack.ps1` trên máy Windows để sinh lại nếu muốn. (2) `apps/opencut/skills-lock.json` vẫn ghi commit `6f55706` và mã băm cũ, vì đồng bộ làm thủ công và chưa xác minh được công thức băm; cần `npx skills` hoặc quyết định riêng. (3) Chưa upload gói Drive (chờ merge theo yêu cầu của thầy).
**Bước tiếp theo:** 1. ⚠️ Thầy duyệt Draft PR và xem CI. 2. ⚠️ Sau khi merge vào `main`: chạy `upload_pack.ps1 -Update` để đẩy gói Drive. 3. ⚠️ Quyết định về `skills-lock.json` và `assets.md` (chạy trên máy Windows).

## Báo cáo tiến độ — 2026-12-05 — Claude Code (4.5 PR 1)
**Chặng / mục:** Chặng 4 · 4.5, PR 1 (Draft PR, nhánh `claude/chang4-4-5-pr1`, base `main`).
**Đã xong:** `izumi-vislib::visuals_toml` (đọc TOML, dịch sang ops 4.4, phát lại qua `replay::compile_ops`); `izumi-vislib::visuals_toml::check`; hai bản `visuals.toml` viết tay cho `synth-03` và `synth-04`; `toml_edit` vào `izumi-vislib`.
**Kiểm chứng (lệnh thật):** `cargo fmt --all -- --check` xanh; `cargo clippy --workspace --all-targets -- -D warnings` xanh; `cargo test --workspace` xanh (63 suite `ok`); `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` xanh; `cargo deny check` xanh; `python tools/test_architecture.py` OK (11 test); `gen_vislib_builder_golden.py --check`, `gen_vislib_ops_golden.py --check`, `sync_agent_rules.py --check` OK.
**Chưa xong / lệch:** (1) `synth-01-basic` không chuyển được trong PR 1 vì dùng bảng `cards` (D2 để sang PR 2); `try-n2-48-52` không đưa vào (đang RAISED, D6). (2) Chưa có boards, chưa so với bài thật `expected/` của 4.2, chưa cập nhật `03_MAU-CODER`, chưa chạy `upload_pack.ps1` (theo D4). (3) `short()` nằm ngoài danh sách D2 nhưng cần cho `synth-04`; đã đưa vào PR 1 và nêu ở đây để thầy xem. (4) Gate chưa nối vào `3_gate_coder.py` hay `izumi gate`; hiện là hàm thư viện có test.
**Bước tiếp theo:** 1. ⚠️ Thầy duyệt phạm vi `short()` trong PR 1 (hoặc tách sang PR riêng). 2. PR 2: thêm boards (`cards` và các bảng khác), chuyển `synth-01` và bài thật, đối chiếu `expected/` của 4.2. 3. ⚠️ Thầy duyệt trước khi cập nhật `03_MAU-CODER` và chạy `upload_pack.ps1 -Update`.

## Báo cáo tiến độ — 2026-12-06 — Claude Code (4.5 PR 2)
**Chặng / mục:** Chặng 4 · 4.5, PR 2 (Draft PR, nhánh `claude/chang4-4-5-pr2`, base `main`).
**Đã xong:** đường chung cho mọi hàm `boards` (`board`, `ink`, `conv.data`); `save.strict`; golden `synth-01-basic` và `biz-mail-ch4-2` khớp byte `expected/`; mẫu `docs/VISUALS-TOML-MAU.md`.
**Kiểm chứng:** `cargo fmt --check`, `cargo clippy --workspace -D warnings`, `cargo test --workspace`, `RUSTDOCFLAGS=-D warnings cargo doc`, `cargo deny check`, `check_rust_arch.py` đều xanh; `tools/test_architecture.py` OK.
**Chưa xong / lệch:** (1) 8 hàm boards (`doc`, `kaiwa`, `chalkboard`, `reveal_rows`, `chart`, `grammar`, `title_card`, `image_scene`) chỉ kiểm được tên, chưa có ca Python riêng; ngoài `biz-mail-ch4-2` dùng `title_card`/`image_scene`, còn lại chưa có golden. (2) Chưa chuyển bài thật thứ hai; `try-n2-48-52` vẫn ngoài phạm vi (RAISED). (3) `03_MAU-CODER` và `upload_pack.ps1` chưa chạm (theo yêu cầu).
**Bước tiếp theo:** 1. ⚠️ Thầy duyệt phạm vi kiểm 8 boards còn lại (thêm ca Python hay chấp nhận kiểm tên). 2. Sau khi PR xanh và merge: ⚠️ thầy duyệt cập nhật `03_MAU-CODER` từ `docs/VISUALS-TOML-MAU.md`, rồi chạy `build_pack.ps1` và `upload_pack.ps1 -Update`.

## Báo cáo tiến độ — 2026-12-06 — Claude Code (4.6 PR 1)
**Chặng / mục:** Chặng 4 · 4.6, PR 1 (Draft PR, nhánh `claude/chang4-4-6-pr1`, base `main` 5c3c0a2; làm trong worktree sạch `izumi-wt-4-6`, WIP cũ của `runner.rs`/`lease_guard.rs` không bị đụng).
**Đã xong:** bước native `vislib_toml` trong `BuildPlan` (`NativeStep::VislibToml`, `runner.rs`, `izumi-pipeline::vislib_toml`); chọn nguồn `VisualsSource` (`auto`/`make`/`toml`, cờ `izumi build --visuals`); cả hai file là lỗi khi `auto`; `scene_labels` cho log (chỉ số cảnh + nhãn, không dùng số dòng TOML); log `_logs/vislib_toml.log` JSON lines + một dòng tóm tắt; quy tắc 5 `CLAUDE.md` và dòng trỏ trong `AGENTS.md` của OpenCut; `izumi-pipeline → izumi-vislib` trong `check_rust_arch.py` (đã duyệt).
**Kiểm chứng (lệnh thật):** `cargo fmt --all -- --check` xanh; `cargo clippy --workspace --all-targets -- -D warnings` xanh; `cargo test --workspace` xanh (không FAILED); `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` xanh; `cargo deny check` xanh; `check_rust_arch.py` PASSED; `tools/test_architecture.py` 11 test OK; `gen_vislib_builder_golden.py --check` và `gen_vislib_ops_golden.py --check` khớp; `sync_agent_rules.py --check` khớp. Smoke `izumi build`: bài có cả hai file → lỗi exit 2; bài chỉ `visuals.toml` → `vislib_toml` đứng đầu; `--visuals make` → `gate coder` + `make_visuals`.
**Chưa xong / lệch:** (1) Ca fixture `synth-01-basic` qua bước native bị chặn đúng bởi gate asset (fixture public không có file cast/nền thật): test khẳng định chặn và không ghi file; byte khớp vẫn do `visuals_toml_golden` (FakeAssets) khoá. Nghiệm thu thật cần chạy trên kho asset đầy đủ. (2) Chưa có số dòng TOML trong log (chỉ chỉ số cảnh + nhãn), vì chưa kiểm span của `toml_edit`. (3) `--verbose` chưa làm (theo kế hoạch, log bật mặc định).
**Bước tiếp theo:** 1. ⚠️ Thầy duyệt PR 4.6 và merge. 2. ⚠️ Nagi soạn 5 bài thật bằng `visuals.toml`, rồi `izumi build` nghiệm thu trên kho asset đầy đủ. 3. Sau nghiệm thu: Chặng 4 DONE, chuyển log sang `--verbose`; `03_MAU-CODER` và `upload_pack.ps1` chỉ sau khi PR xanh và merge.


## Báo cáo tiến độ — 2026-12-06 — Claude Code (4.6 PR 2)
**Chặng / mục:** Chặng 4 · 4.6, PR 2 (Draft PR, nhánh `claude/chang4-4-6-docs-pack`, base `origin/main` 0021aca; làm trong worktree `izumi-wt-46-docs`, không đụng thay đổi dở của `runner.rs`, `lease_guard.rs`, `.gitignore`, `assets.md` trong checkout chính).
**Đã xong:** `video-pipeline.md` có mục «Nguồn dựng cảnh» (bài mới `visuals.toml`, bài cũ `make_visuals.py`, log `_logs/vislib_toml.log`); `SKILL-CODER.md` có luật riêng cho `visuals.toml`; `build_pack.ps1` chép `VISUALS-TOML-MAU.md` và mẫu `biz-mail-ch4-2/visuals.toml`; gói Drive trong worktree đã đồng bộ hai file quy tắc và hai file mới.
**Kiểm chứng (lệnh thật):** `python -m unittest discover -p "test_*.py"` trong `workspace/gemini-drive-pack`: 11 test OK; `python -m unittest tools/test_architecture.py`: OK; `python tools/sync_agent_rules.py --check`: khớp. Không chạy lại `build_pack.ps1` trong worktree vì nó sinh lại `assets.md` từ kho media trên máy; các file được chép thủ công theo đúng dòng `CopyTo`.
**Chưa xong / lệch:** (1) `upload_pack.ps1 -Update` chưa chạy (chờ PR xanh và merge). (2) `izumi build` vẫn chạy song song; lối vào chính thức là `4_build.py` tới khi thầy duyệt Q4 (ghi trong `video-pipeline.md`).
**Bước tiếp theo:** 1. ⚠️ Thầy duyệt PR 4.6 PR 2 và merge. 2. Sau merge: chạy `build_pack.ps1` trên máy để sinh lại `assets.md`, rồi `upload_pack.ps1 -Update`. 3. ⚠️ Nagi soạn 5 bài thật bằng `visuals.toml`.

## Báo cáo tiến độ — 2026-12-06 — Claude Code (5.4 benchmark wall time)
**Chặng / mục:** Chặng 5 · 5.4 (đã merge PR #61 `4c04f56`), đo trên `main` `49b8943`; bài `biz-mail-ch4-2` (19 cảnh, 8695 frame).
**Đã xong:** 3 lượt đo, bảng dưới lấy từ `summary.json` của từng lượt.

| Lượt | Cấu hình | Wall time | Cache hit/miss | Peak RAM đang dùng | `--verify` |
|---|---|---|---|---|---|
| 1. Cold, tuần tự | xóa cache, `--scene-concurrency 1` | 280,1 s | 0 / 19 | 10,76 GB | pass |
| 2. Cold, pool mặc định | xóa cache, không cờ | 216,6 s | 0 / 19 | 11,37 GB | pass |
| 3. Warm | giữ cache Lượt 2, không sửa file | 1,7 s | 19 / 0 | 8,69 GB | pass |

- Speedup Lượt 2 so với Lượt 1: **1,29×** (nhanh hơn 22,7%).
- Lượt 2 log `song song 2 cảnh (default)` cho cả 19 cảnh; **0 lần backpressure** (peak 11,37 GB, chưa đạt ngưỡng 12 GB).
- Lượt 3: 19/19 cache hit, 0 cảnh render lại.

**Ghi chú minh bạch:**
1. **Ảnh thay thế:** `imeji-images/img_1a215882833ce46594d.png` không có trên đĩa (thiếu trong nguồn). Bản thử nghiệm dùng ảnh `img_1a2127fb834523e0a7a.png` thay vào. Cảnh đó không đúng nội dung bài gốc; ba lượt dùng cùng ảnh nên so sánh nội bộ hợp lệ, nhưng số tuyệt đối không phải bản production.
2. **Cách đo RAM:** lấy mẫu mỗi giây `Win32_OperatingSystem` (tổng − `FreePhysicalMemory`), lấy đỉnh. Đây là RAM hệ thống đang dùng, không phải riêng tiến trình; Windows không tính bộ nhớ đệm standby, nên số có thể cao hơn thực tế một chút.
3. **Khoảng đo wall time:** từ lúc gọi `izumi scene-plan` đến khi `--verify` xong (gồm plan + render + verify). Máy đo: Windows 11, 16 GB RAM, đã tắt llama-server/Ollama và imeji_v2; `izumi` build release từ `49b8943`.

**Chưa xong / lệch:** (1) Backpressure chỉ được kiểm bằng unit test, chưa có lần nào kích hoạt khi render thật. (2) Chưa đo thử trường hợp RAM đạt 12 GB để xem hành vi hạ về 1 khi render thật.
**Bước tiếp theo:** 1. ⚠️ Thầy duyệt phương án 5.5 (dưới). 2. ⚠️ Thầy quyết định có cần ép thử backpressure (ví dụ chạy thêm app ngốn RAM) để kiểm chứng nhánh hạ về 1 cảnh.

## Đề xuất 5.5 — Bộ mã hoá (chờ thầy duyệt, chưa code)
- **Tiền đề:** `tools/bench_encoders.py` không có trong repo (đã kiểm tra). Phải tạo hoặc xác nhận nguồn số đo trước khi chọn bộ mã hoá.
- **Phạm vi đề xuất:** đo NVENC, x264, OpenH264 trên bài `biz-mail-ch4-2`: thời gian, kích thước, PSNR/VMAF so với bản x264.
- **Mặc định đề xuất:** preview/bản nháp dùng NVENC nếu máy có GPU NVIDIA và chất lượng đạt; bản cuối dùng x264.
- **Ràng buộc:** NVENC xin lease GPU của hub như các bước GPU khác (1 holder), không chạy song song với Blender/imeji; không thêm pipeline mới (quy tắc 11), chỉ đổi lựa chọn encoder trong `izumi-media`.
- **Câu hỏi thầy:** (a) máy có GPU NVIDIA để đo NVENC không; (b) ngưỡng chất lượng bản cuối (PSNR/VMAF tối thiểu) để chọn encoder.

## Báo cáo tiến độ — 2026-12-06 — Claude Code (5.5 PR 1)

- **Chặng/mục:** 5.5 Bộ mã hoá, PR 1 (benchmark + module chọn encoder + docs). Nối vào `opencut-media` là PR 2.
- **Đã xong:** mở rộng `apps/opencut/scripts/bench_encoders.py` (xoá bản tạo trùng `tools/bench_encoders.py`); thêm `izumi-media::video_encoder` và `izumi-pipeline::video_encode`, có test không cần GPU.
- **Kiểm chứng:**
  - Benchmark toàn clip biz-mail-ch4-2 (290 s), RTX 5060 Ti 16 GB, ffmpeg Gyan 9.0.2 (có libx264, h264_nvenc, libvmaf).
  - `cargo test -p izumi-media -p izumi-pipeline video_encod`: 5 + 4 test pass.
  - `cargo clippy --workspace --all-targets -- -D warnings`: sạch.
  - `cargo test --workspace --no-fail-fast`: 73 suite pass; 3 suite `izumi-gate` (`approve_tsx`, `parity_full`, `parity_tsc`) lỗi vì worktree thiếu `node_modules` (`bun install` chưa chạy). Trên main `49b8943` (có `node_modules`) cùng crate pass toàn bộ. Không liên quan đến thay đổi.
- **Bảng đo** (VMAF/PSNR so với x264 crf18 medium; ngưỡng bản cuối VMAF ≥ 93, PSNR ≥ 40):

| Ứng viên | Mã hoá (s) | MB | kbps | VMAF | PSNR (dB) | Đạt |
|---|---|---|---|---|---|---|
| x264 crf18 medium (tham chiếu) | 58.05 | 102.13 | 2819 | — | — | — |
| NVENC HQ p6 cq19 + cuda decode | 27.65 | 198.63 | 5483 | 97.62 | 48.93 | có |
| NVENC HQ p6 cq23 + cuda decode | 27.76 | 126.93 | 3503 | 97.35 | 47.72 | có |
| NVENC HQ p6 cq25 + cuda decode | 27.71 | 96.49 | 2663 | 97.11 | 46.77 | có |
| libopenh264 4M | — | — | — | — | — | bỏ qua: build Gyan không có encoder |

  - Cuda decode nhanh hơn không cuda khoảng 3% với đầu ra y hệt (cq19: 27.65 s so với 28.44 s).
  - Cq25 (96,5 MB) gần dung lượng x264 (102 MB) và vẫn đạt ngưỡng; cq19 đạt chất lượng cao nhất nhưng gấp đôi dung lượng. Khác biệt bitrate làm so sánh chất lượng ở cùng dung lượng thiên về NVENC cq25.
  - libopenh264 chưa đo: build LGPL 8.1.3 (`OPENCUT_FFMPEG` cũ) có libopenh264 nhưng không có libx264, nên không thể so với tham chiếu x264 trong cùng lần chạy.
  - Môi trường: `OPENCUT_FFMPEG` trên máy trỏ tới build LGPL 8.1.3 không có libx264. Benchmark dùng Gyan 9.0.2. `media:setup` không tải được (404 từ release repo cá nhân); build FFmpeg 8.1.3 cục bộ được dùng qua `FFMPEG_DIR` chỉ cho lệnh cargo.
- **Chưa xong / lệch:** nối NVENC vào `opencut-media` (PR 2); libopenh264 chưa đo; `bun install` để chạy `izumi-gate` trong worktree.
- **Quyết định đã chốt (thầy duyệt, 2026-12-06):** bản cuối mặc định NVENC HQ p6 cq25 + cuda decode; preview NVENC HQ cq19 + cuda decode. Không có NVIDIA GPU, ffmpeg thiếu `h264_nvenc`, hoặc không lấy được GPU lease: rơi về x264 crf18 medium. `FinalPolicy::X264` ép x264.
- **Bước tiếp theo:**
  1. Thầy duyệt merge PR #64 sau khi CI xanh (head SHA báo trong PR).
  2. Mở PR 2: `VideoCodec::NvencHq` trong `opencut-media` (native-render), gọi từ `izumi-pipeline` sau khi có lease.
  3. Chạy `bun install` ở gốc repo để test `izumi-gate` đầy đủ trong worktree.

## Báo cáo tiến độ — 2026-12-06 — Claude Code (5.5 PR 2)

- **Chặng/mục:** 5.5 Bộ mã hoá, PR 2 (nối NVENC vào `opencut-media` và `izumi-pipeline`).
- **Đã xong:**
  - `apps/opencut/crates/media`: `VideoCodec::NvencHq { cq }`, `VideoCodec::X264`, `nvenc_options(cq)`, chuỗi candidate có fallback, `has_encoder`, `Error::MissingStream`.
  - `apps/opencut/crates/render`: cảnh báo khi yêu cầu NVENC nhưng chạy bằng encoder khác.
  - `crates/izumi-media`: `nvidia_gpu_present`.
  - `crates/izumi-pipeline`: `video_encode.rs` (`decide` thuần, `pick_preview_encoder`, `pick_final_encoder`, `FinalPolicy`, 7 test); `runner.rs` giữ lease qua `spawn_blocking` (feature `native-render`).
  - Test không cần GPU: `apps/opencut/crates/media/tests/encoder_choice.rs` (3 test: NVENC cq19, NVENC cq25, x264).
- **Kiểm chứng** (lệnh thật):
  - `cargo fmt --all -- --check`: sạch.
  - `cargo clippy --workspace --all-targets -- -D warnings`: sạch, sau khi sửa 2 lỗi (`needless_borrows` trong test, `collapsible_if` trong render).
  - `cargo test -p izumi-pipeline --lib video_encode`: 7/7; có `--features native-render`: 7/7; `native-render --lib`: 53/53.
  - `cargo test --workspace --no-fail-fast`: mọi suite pass trừ 3 suite `izumi-gate` (`approve_tsx`, `parity_full`, `parity_tsc`) khi target nằm ngoài worktree (tsc không thấy `node_modules`). Sau `bun install` ở gốc worktree (393 package), `cargo test -p izumi-gate` với target trong worktree pass toàn bộ.
  - `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`: sạch.
  - `cargo deny check`: advisories, bans, licenses, sources đều ok.
  - `.github/scripts/check_rust_arch.py`: PASSED, 13 crate. (`tools/check_rust_arch.py` không tồn tại trong repo.)
  - `python -m unittest tools/test_architecture.py`: 11/11 OK.
- **Chưa xong / lệch:**
  - Nghiệm thu native-render trên bài thật (RTX 5060 Ti, `biz-mail-ch4-2`: project.json/sidecar, ±1 khung, thời gian): chưa chạy.
  - `expect`/`unwrap` có sẵn trong code production, không thuộc PR này, chưa sửa: `apps/opencut/crates/render/src/lib.rs` (dòng 209, 481, 502, 529, 767), `apps/opencut/crates/media/src/audio.rs:83`, `apps/opencut/crates/media/src/decode.rs:232`.
  - `label.clone()` trong `crates/izumi-pipeline/src/runner.rs` là code cũ được fmt di chuyển, chưa có `// CLONE_REASON:`.
  - libopenh264 chưa đo (từ PR 1).
- **Bước tiếp theo:**
  1. ⚠️ Thầy duyệt bài và cho chạy nghiệm thu native-render trên RTX 5060 Ti (tắt llama-server/Ollama trước khi render).
  2. Dọn 5 `expect`/`unwrap` production trong `render/src/lib.rs`, 2 chỗ trong `media` và thêm `CLONE_REASON` cho `runner.rs`.
  3. Mở Draft PR từ `claude/chang5-5-pr2` và báo head SHA.

## Báo cáo tiến độ — 2026-12-06 — Claude Code (5.5 PR 2, gọn)

- **Chặng/mục:** 5.5 Bộ mã hoá, PR 2. Lần này chỉ đối chiếu và hoàn thiện phần còn thiếu trên `claude/chang5-5-pr2` (PR #65), không tạo nhánh mới.
- **Đã xong:** tách ánh xạ `VideoEncoder` → `VideoCodec` thành hàm `codec_for` (feature `native-render`) có 2 unit test: NVENC giữ cq 19/25, x264 chỉ khi có `libx264` và H.264, ngược lại `Auto`. `render_before_step` dùng hàm này; lease vẫn giữ tới khi render xong.
- **Kiểm chứng:**
  - `cargo fmt --all -- --check`: sạch.
  - `cargo clippy --workspace --all-targets -- -D warnings` và `cargo clippy -p izumi-pipeline --features native-render --all-targets -- -D warnings`: sạch.
  - `cargo test -p izumi-pipeline --features native-render --lib`: 55/55 (gồm 2 test mới).
  - `cargo test -p izumi-pipeline`: pass.
  - `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`: sạch.
  - `cargo deny check`: ok.
  - `.github/scripts/check_rust_arch.py`: PASSED (13 crate).
- **Chưa xong / lệch:**
  - Không dùng `pick_*_probed`: `render_before_step` dò NVENC trong tiến trình bằng `has_encoder` và `nvidia_gpu_present`, cùng kết quả mà không cần đường dẫn ffmpeg riêng. Các hàm `_probed` vẫn còn trong `video_encode.rs`, chưa được gọi.
  - Chưa có test khẳng định lease không bị drop sớm: cần hub giả, chưa làm.
  - Các `expect`/`unwrap` production có sẵn và `label.clone()` chưa có `CLONE_REASON` vẫn còn (báo cáo PR 2 trước).
  - Không chạy nghiệm thu native-render trên bài thật (theo phạm vi).
- **Bước tiếp theo:**
  1. Thầy duyệt PR #65.
  2. Dọn các `expect`/`unwrap` production và thêm `CLONE_REASON`.
  3. ⚠️ Quyết định: giữ dò trong tiến trình hay chuyển sang `pick_*_probed`.

## Báo cáo tiến độ — 2026-12-08 — Claude Code (Chặng 8, bước 1/4: vá cổng)

- **Chặng/mục:** Chặng 8, bước 1 trong kế hoạch 4 bước đã chốt.
- **Đã xong:** `verify_preview_gate` fail-closed (`layout_report.json`, `_preview/manifest.json`, `_preview/inputs.sha256.json`); điểm chất lượng gắn `inputs_hash`; đường `scene_bundle.json` qua cùng hai cổng; `is_micro_lesson` theo `project.yaml`; `lesson.ts audit-preview`; intro/outro bỏ vòng lặp 4 s.
- **Kiểm chứng:**
  - `cargo test` các crate `izumi-*`: 625 pass, 0 fail.
  - `cargo clippy -D warnings` và `cargo doc -D warnings` các crate `izumi-*`: sạch; guardrails 0 lỗi, 36 cảnh báo.
  - `audit-preview` chạy thật trên `try-n2-1-8`: 24 khung, 83 s (hai bước cũ khoảng 102 s).
  - `bun test`: 84 pass, 1 fail có sẵn (`pv.test.ts` thiếu file trong `public`).
- **Chưa xong / lệch:**
  - Không chạy được lệnh `--workspace` trên máy này (`opencut-media` thiếu header FFmpeg); feature `native-render` chưa kiểm.
  - `audit-preview` chưa nối `plan.rs`.
  - Golden Canary `try-n2-1-8` (kỳ vọng 85, chạy lại 80) đang FAIL, đóng băng lại ở Bước 4.
- **Bước tiếp theo:**
  1. ⚠️ Thầy duyệt PR bước 1.
  2. Bước 2: runner media/assets native và brand tĩnh.
  3. Bước 3: cắt `opencut_ptc.py` và `4_build.py`, nối `audit-preview`.

## Báo cáo tiến độ — 2026-12-08 — Claude Code (Chặng 8, bước 2/4: media)

- **Chặng/mục:** Chặng 8, bước 2, phần media.
- **Đã xong:** brand, mix, sinh âm thanh, QC video chạy trong Rust; nối vào `plan.rs`/`runner.rs`; 5 lệnh `izumi media`; 3 file brand tĩnh.
- **Kiểm chứng:**
  - `cargo clippy -D warnings`, `cargo test` cho `izumi-media`, `izumi-pipeline`, `izumi-cli`: xanh.
  - Golden `mix_args.json` (9 ca, sinh từ `lesson_audio.py`) khớp.
  - Trên bài thật: `mix`, `brand-apply --short`, `brand-concat` ra file trùng md5 với Python; báo cáo QC trùng nội dung.
- **Chưa xong / lệch:**
  - Chưa chạy `brand-apply` bản dài và `izumi pipeline build --stage all` trọn bài.
  - `assets2b` (tự bật IMEJI, `resolve_visuals_assets`) và script phụ chưa chuyển.
  - Không xóa được `lesson_qc.py` ở bước 2: `opencut_ptc.py` còn import phần đọc/phát âm. `brand_intro.py`, `lesson_audio.py`, `2b_gen_assets.py` còn được `4_build.py` gọi.
- **Bước tiếp theo:**
  1. `assets2b`: tự bật IMEJI và `resolve_visuals_assets`.
  2. Chuyển script phụ sang `izumi media`.
  3. Bước 3: xóa 4 script Python cùng lúc cắt `4_build.py` (thầy đã duyệt 2026-12-08).

## Báo cáo tiến độ — 2026-12-08 — Claude Code (Chặng 8 · bước 2 phần 2)

- **Chặng/mục:** Chặng 8, bước 2: assets2b và script phụ.
- **Đã xong:** tự bật IMEJI; `resolve_visuals`; bước `imeji assets` native (không xin GPU lease kép); script phụ và catalog gọi `izumi`.
- **Kiểm chứng:** `cargo fmt/clippy/test/doc` cho mọi crate `izumi-*` đạt; guardrails 0 lỗi, 36 cảnh báo; `check_rust_arch.py` đạt; test hub 107 ca đạt; `izumi contracts` 0 lệch; `izumi_bin.py media mix` + `qc-video` trên clip thử PASSED.
- **Chưa xong/lệch:** chưa chạy với IMEJI thật; `test_post_rejected_without_token_over_http` chập chờn (WinError 10053); `lesson_qc.py` còn các lệnh `pron/engine/layout/report` chưa port (`opencut_ptc.py`, `mcp.rs`, `publish_*` còn dùng) nên bước 3 chưa xóa được file này.
- **Bước tiếp theo:** ⚠️ quyết định port `lesson_qc report/engine/pron/layout` trong bước 3 hay giữ Python; sau đó cắt `opencut_ptc.py`/`4_build.py`.

