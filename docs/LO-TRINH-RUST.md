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
| 6.6 | Shadow rồi cắt | Hub Rust chạy `:8701` song song, so đáp ứng `/commands`, `/health`; sổ tay cắt kiểu `docs/archive/CUTOVER-2026-11.md` + đường lui |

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

## 7. Tiến độ (cập nhật 2026-12-09)

> **Lưu trữ nhật ký chi tiết các phiên `2026-12-05` → `2026-12-08`:** xem [docs/archive/LO-TRINH-NHAT-KY-2026-12.md](archive/LO-TRINH-NHAT-KY-2026-12.md).

| Chặng | Mục | Trạng thái | Commit / PR | Ghi chú |
| --- | --- | --- | --- | --- |
| **0** | `0.1`–`0.7` (Nền golden, parity Coder, `project.yaml`, gói CI) | DONE | `4ae4ef4`, `9c1c025`, `aa76ee6`, `428b6a5` | Đủ 4 bài chuẩn + `izumi parity lesson`, `check_rust_arch.py`, `cargo-deny`, `ci.yml` hợp nhất. |
| **1** | `1.1`–`1.7` (`izumi-pipeline` plan/runner/lease/job_steps/preview gate) | DONE | `d2f260a`, `543662d`, `e5d80f5`, `4582e19`, `d3ad450` | Đã thay `4_build.py` làm lối vào duy nhất `izumi pipeline build`; diệt cả cây tiến trình khi timeout/huỷ. |
| **2** | `2.1`–`2.6` (Gate Coder native, `izumi-media` QC/mix/brand, `Frames`/`Seconds`) | DONE | `97c5949`, `1d71bd0`, `3b65324`, PR #116–#118 | Đủ 4 luật Gate Coder (`oxc` + `ruff_python_parser` + `tsc` + `approve-tsx`), `izumi-media` native brand/mix/qc-video/qc-report. |
| **3** | `3.1`–`3.5` (Client `textts`, `imeji`, `assets2b`, `blender-shots`, `tts`, mock tests) | DONE | PR #31, #33, #35, #37, #100 | Client HTTP có kiểu, retry GET 3 lần, cache `scene_cache` (`tts:`, `imeji:`, `blender:`), GPU lease theo lô. |
| **4** | `4.1`–`4.6` (`izumi-vislib`, `visuals.ops.json`, `timelock`, `layout_solver`, `enrichment`, `visuals.toml`) | DONE | PR #42–#53, `30e3836`, `58d93da` | `izumi-vislib` khớp byte Python trên golden; hỗ trợ `visuals.toml` native (`--visuals auto\|make\|toml`) và đồng bộ `VISUALS-TOML-MAU.md`. |
| **5** | `5.1`–`5.6` (Gộp workspace `opencut-*`, `native-render`, `scene_cache`, song song, NVENC, DOM audit + preview) | DONE | PR #57–#68, Tổng duyệt 1 | Đã gộp 4 crate `opencut-*` vào workspace gốc; nghiệm thu thật trên RTX 5060 Ti (`biz-mail-ch4-2`: -15.96 LUFS, 0 frame lệch, `h264_nvenc` cq25). |
| **6** | `6.1`–`6.6` (`izumi-hub` thay Hub Python 100%) | DONE | PR #132–#133 | Nhúng `dashboard.html` vào binary Rust, `start-izumi.cmd` gọi `izumi.exe hub dashboard --up --open`; đã xóa sạch `hub/izumi/*.py`, `hub/tests/`, `hub/izumi.cmd`. |
| **7** | `7.1`–`7.2` (`izumi-sync`: backup Drive resumable, quota, gated YouTube/Facebook publish) | DONE | PR 7.1–7.2 | Giữ nguyên cổng duyệt người thật + QC PASSED trước khi publish. |
| **—** | Quality Engine (Q1–Q3, Pha 2, Pha 3.3 Golden Canary, Pha 3.5 Settled-Frame Critic) | DONE | PR Q1–Q3, #101–#102, `e532f2b`, `7f319d8`, `78d8b16` | Rubric TOML fail-closed, Gemini Blind Critic (24 frames, File API fallback), `izumi gate score/handover/canary`, `inputs.sha256.json`. |
| **—** | Telemetry & Diagnostics (`izumi diag export`, AI cost, FFmpeg, Queue/Cache/ResourceSampler) | DONE | PR #128–#131 | Ghi `timeline.json`/`perf.json`/`cost.json`/`retries.json`/`bottleneck.md` tại `workspace/logs/jobs/<bai>/<job_id>/`. |
| **8** | Bước 1–3 (`preview` hardening, media/assets2b/thumbnail/qc-report/blender/tts/scenes/qbank/short/factory native) | DONE | PR #116–#127, #134–#137 (`9eca813`) | Toàn bộ pipeline dựng bài dài, Short, QBank và factory DB đã chạy native trong Rust. |
| **8** | Bước 4–5 (Xóa script Python điều phối cũ, dọn mã chết, đồng bộ tài liệu/quy tắc AI & tối ưu CI) | DONE | PR #138–#140 | Đã xóa `opencut_ptc.py`, `4_build.py`, `2b_gen_assets.py`; giữ nguyên ML/3D/Remotion engines (`textts`, `imeji`, `izumi_blender`, `apps/intro`, `whisper_sidecar.py`). |
| **8** | **Nghiệm thu vận hành (Burn-in 10 bài liên tiếp thuần Rust)** | Đang chạy | [docs/CUTOVER-CH8.md](CUTOVER-CH8.md) | Bước tiếp theo trên máy Windows RTX 5060 Ti: build `--features native-render` và chạy đủ 10 bài liên tiếp ghi vào `CUTOVER-CH8.md` qua `izumi gate handover`. |
| **8** | Nghiệm thu #1 (`try-n2-1-8`): chốt lỗi ổn định pipeline | DONE | `dd6f56d`, `cb991c9`, `0c89810`, `2eedec2`, `6356880` | Video chính và Short đạt QC. Đã sửa: tốc độ render, timeout `scenes`, đồng hồ trắc nghiệm, đọc lặp số, bản Short, khoá GPU treo. |
| **8** | Nghiệm thu #2 (`try-n2-9-15`): hợp đồng tài sản, `visuals.toml`, Short | Xong: đã gộp #148, hẹn đăng 12/12 và 13/12 | `122c3b8` | Còn lại cho chặng Optimize: SFX chưa được mix vào audio, DOM audit 9:16 chưa nằm trong `--stage all`, gate chưa kiểm khung hình đứng của Short trước khi render. |
