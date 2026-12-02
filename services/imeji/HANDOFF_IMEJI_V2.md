# HANDOFF — IMEJI_V2 (Headless Local Asset Generation Engine)

- **Cập nhật lần cuối:** 2026-11-25 18:58 (+07:00)
- **Phiên bản HANDOFF:** v2.2 *(nâng cấp Music engine lên **`acestep_vulkan`** — ACE-Step 1.5 GGML Vulkan 48 kHz Stereo trên RX 6600)*
- **Workspace:** `d:\AI\IMEJI`
- **Trạng thái hiện tại:** **ĐÃ HOÀN THÀNH TOÀN BỘ IMEJI v2 (`PR-01` → `PR-06` + `acestep.cpp` Vulkan)** trên **Windows 10/11 + AMD Radeon RX 6600 8GB + Intel i5-11400F**: cả **Ảnh (`sd_cpp_vulkan`)** lẫn **Nhạc nền 48 kHz Stereo (`acestep_vulkan`)** đều chạy 100% native GGML **Vulkan** trực tiếp trên RX 6600 (không còn phụ thuộc `torch-directml` cho nhạc, không lỗi fallback CPU 87s), kèm `dsp_synth` 0-VRAM cho UI SFX và quản lý VRAM cô lập tuyệt đối.

---

## CẬP NHẬT PHIÊN v2.2 (2026-11-25 18:58 — THAY MUSICGEN BẰNG `acestep.cpp` VULKAN)

### 1. Thay đổi kỹ thuật & hạ tầng mới
- **Plugin mới (`imeji/v2/plugins/audio_acestep.py`):** `AceStepVulkanProvider` (`provider="acestep_vulkan"`, đặt làm **`default_music`** trong `config/imeji.yaml` và `settings.py`; giữ `musicgen_small` làm optional legacy).
  - Quản lý tiến trình persistent `tools/acestep_cpp/ace-server.exe` qua `VRAMManager` (`policy=STRICT` tự nạp/xả từng module LM → Text-Enc → DiT → VAE, đỉnh VRAM ~3.67 GB trên RX 6600 8GB; `taskkill /F /T` trả về `0 MB VRAM` khi đổi sang ảnh hoặc rảnh `120s`).
  - Pipeline 2 bước: `POST /lm` (FSM + 5Hz audio codes, mặc định `lyrics="[Instrumental]"`, `vocal_language="unknown"`, `math.ceil(duration)`) → `POST /synth` (`output_format="wav16"`, 8-step turbo DiT) → giải `multipart/mixed` lấy PCM-16 WAV **48 kHz Stereo** → đi thẳng qua `make_seamless_loop()` + `pyloudnorm_bs1770` (`-14 LUFS`) + OGG Vorbis + Waveform PNG.
  - Mở rộng `AudioMusicRequest` hỗ trợ tùy chọn `lyrics`, `bpm`, `keyscale`, `timesignature`.
- **Binary & GGUF đã cài (`tools/acestep_cpp/`, `models/acestep/` — nằm trong `.gitignore`):**
  - `ace-server.exe` (`acestep.cpp 973517b`, Windows x64 Vulkan `ggml-vulkan.dll`).
  - Bộ 4 GGUF tối ưu 8GB VRAM (`5.38 GB`): `acestep-5Hz-lm-1.7B-Q8_0.gguf`, `Qwen3-Embedding-0.6B-Q8_0.gguf`, `acestep-v15-turbo-Q8_0.gguf`, `vae-BF16.gguf`.

### 2. So sánh Benchmark thực tế trên RX 6600 8GB (trước vs sau)
| Hạng mục đo thực tế | Trước (`musicgen_small`) | Sau (`acestep_vulkan` — Vulkan0 RX 6600) | Cải thiện |
| --- | ---: | ---: | --- |
| **Chất lượng đầu ra** | 32 kHz Mono | **48 kHz Stereo** (`pyloudnorm_bs1770` `-14 LUFS`) | Chuẩn studio stereo |
| **10s Seamless Loop (Cold)** | 87.82 s *(CPU fallback)* | **20.38 s** *(LM 3.6s + DiT 1.7s + VAE 3.2s + load)* | **Nhanh hơn 4.3×** |
| **15s Seamless Loop (Warm)** | ~130 s *(ước tính CPU)* | **10.38 s** *(LM 2.0s + DiT 1.5s + VAE 1.0s + load)* | **Nhanh hơn ~8.5×–12×** |
| **Exact-hash Cache Hit** | 9 ms | **7 ms** | `< 10 ms` |
| **Peak VRAM (STRICT mode)** | CPU fallback | **~3.67 GB** (LM 1.88 GB + KV 1.79 GB; DiT 1.60 GB) | Dư hơn 4 GB VRAM trên RX 6600 |
| **Đảo `acestep_vulkan` → `sd_cpp_vulkan` → Unload** | 0 OOM | **0 OOM, `sd-server=0`, `ace-server=0`, RAM `146.7 MB`** | Sạch 100% VRAM |

---

## CẬP NHẬT PHIÊN v2.1 (2026-11-25 18:42 — HOÀN TẤT `PR-06` TRÊN RX 6600)

### 1. Hạ tầng phần cứng thật đã cài & nối xong
- **Vulkan Image (`tools/sd_cpp/`):** Đã tải và giải nén `sd-master-79dc7ca-bin-win-vulkan-x64.zip` (`sd-server.exe`, `sd-cli.exe`, `ggml-vulkan.dll`). Nhận diện `Vulkan0: AMD Radeon RX 6600 (fp16: 1)`.
- **Model Weights (`models/image/`, 0 bytes dư trên đĩa):** Hardlink từ `D:\StableDiffusion\stable-diffusion-webui-directml\models\Stable-diffusion\` vào `models/image/`:
  - `sd15_fp16` -> `dreamshaper_8.safetensors` (`2.13 GB` FP16, cập nhật trong `config/imeji.yaml`)
  - `sd15_base` -> `v1-5-pruned-emaonly.safetensors` (`4.26 GB`)
- **Isolated Audio Venv (`.venv-audio/`, Python 3.10):** Đã phát hiện & vá lỗi tương thích thực tế (`torch-directml` chốt `torch==2.4.1`, trong khi `transformers 5.x` / `diffusers 0.41+` đòi `torch >= 2.6`) bằng cách ghim phiên bản tương thích trong `.venv-audio` và [setup_windows_rx6600.ps1](file:///d:/AI/IMEJI/deploy/setup_windows_rx6600.ps1) (`transformers==4.46.3`, `diffusers==0.31.0`, `accelerate==1.1.1`, `huggingface-hub<1.0`). Đã cài `pyloudnorm` vào Python chính (3.15) và cache sẵn `facebook/musicgen-small` tại `models/audio/`.
- **Git Hygiene (`.gitignore`):** Đã thêm `.venv-audio/`, `models/`, `assets/{cache,images,audio,thumbnails,metadata}/` vào `.gitignore` (giữ nguyên toàn bộ asset v1).

### 2. Kết quả Benchmark thực tế trên AMD RX 6600 8GB / i5-11400F / Windows
| Hạng mục đo thực tế | Backend / Thiết bị | Độ trễ đo được | Ghi chú kiểm chứng |
| --- | --- | ---: | --- |
| **Idle Engine RAM** | FastAPI + SQLite WAL (`port 8002`) | **67.9 MB** *(sau unload: 144.6 MB)* | Đạt tốt dưới ngưỡng `< 320 MB`, `0 MB VRAM` |
| **Exact-hash Cache Hit** | SQLite + AssetStore (`GET/POST`) | **9 ms** | `cache_hit=True`, `tier=exact` |
| **UI Click (0.3s OGG)** | `dsp_synth` (CPU NumPy, 0 VRAM) | **126 ms** | Bao gồm HTTP + DSP + `-14 LUFS` + OGG + waveform PNG |
| **128x128 Pixel-Art Icon (Warm)** | `sd-server.exe` Vulkan (`384x384`, 16 steps → `128x128` 32 màu) | **4.61 s** *(Cold: 12.89–18.48s)* | `3.95 it/s` GPU, weights ~2.0 GB VRAM, ảnh kiếm sắc nét (`8.1 KB`) |
| **256x256 Flat UI Icon (Warm)** | `sd-server.exe` Vulkan (`512x512`, 18 steps → `256x256`) | **10.19 s** | `2.00 it/s` GPU, ảnh rương kho báu sắc nét (`49.8 KB`) |
| **10s Seamless Music Loop** | `musicgen_small` (`DirectML -> CPU i5-11400F fallback`) | **87.82 s** *(gồm lần probe DML)* | `torch-directml` không hỗ trợ một op của `MusicGen.generate()` → tự fallback sang CPU `float32` không crash; `pyloudnorm_bs1770` `-14 LUFS`, `9940 ms`, `loopable=true` (`95.4 KB` OGG) |
| **Chuyển đổi Ảnh ↔ Nhạc ↔ Unload** | `VRAMManager` + `taskkill /F /T` | **0 OOM / 0 tiến trình rò** | Đã xác minh `sd-server` & `audio_worker` bị dọn sạch 100% |

### 3. Lệnh vận hành hàng ngày
- Chạy nền không cửa sổ: `wscript.exe .\deploy\imeji_v2_bg.vbs` (hoặc foreground: `.\deploy\run_imeji_v2.ps1`, port `8002`).
- Chạy benchmark: `.\deploy\benchmark_windows_rx6600.ps1`.
- Lưu ý: nếu muốn dùng `audioldm2_local` (AI SFX) lần đầu, model `cvssp/audioldm2` sẽ tự tải vào `models/audio/`.

---

## CẬP NHẬT PHIÊN v2.0 (2026-11-25 18:24)

### A. Các quyết định thay đổi so với v1.0 (ĐÃ ÁP DỤNG)
- **[THAY ĐỔI QUAN TRỌNG] Môi trường chạy chính là Windows 10/11 (KHÔNG phải Linux):**
  - Ảnh: Persistent Vulkan **`sd-server.exe`** (`stable-diffusion.cpp`) qua OpenAI-compat `POST /v1/images/generations` kèm `"size": "{w}x{h}"` + `<sd_cpp_extra_args>{...}</sd_cpp_extra_args>` (hỗ trợ cả `sd-cli.exe` fallback, LoRAs, và map VRAM theo từng model).
  - Âm thanh: Isolated PyTorch subprocess worker (`imeji/v2/plugins/audio_worker.py`) chạy trên **`.venv-audio` (Python 3.10–3.12 + `torch-directml`)** với cơ chế **tự động fallback sang CPU `i5-11400F` (`float32`)** nếu DirectML lỗi op/OOM; cộng thêm **`dsp_synth`** (0-VRAM NumPy `<30ms`) cho UI clicks/retro SFX.
  - Cô lập tiến trình trên Windows: `taskkill /F /T /PID` khi teardown/switch modality để giải phóng 100% VRAM.
- **Toàn bộ 4 nhóm góp ý từ Google Doc (`feedback.md`) đã được vá triệt để:**
  1. Persistent `sd-server.exe` thay cho CLI single-shot + `VRAMManager.acquire(..., vram_override_mb, load_kwargs)` chống double-load.
  2. `IsolatedAudioWorkerProxy` + `audio_worker.py`: tách FD 1 riêng cho JSON-RPC (`os.dup(1)` + `sys.stdout = sys.stderr`), chuyển `stderr` ra file log riêng (`audio_musicgen.log`, `audio_audioldm2.log`), timeout IPC đa nền tảng (`queue.Queue`), truyền WAV qua file tạm (không Base64, xóa ngay khi lỗi).
  3. `JobScheduler`: dọn `self._events` chống rò rỉ RAM, crash recovery SQLite lúc `start()` (fail zombie `running`, requeue `queued`), fast-path `uses_gpu=False` đi thẳng `_cpu_pool`, tách GPU inference khỏi CPU post-process, dừng an toàn lúc `stop()`.
  4. Storage & LUFS: `storage.cache_raw_intermediates: false` mặc định (không ghi trùng `raw_blob` gây phình SSD), chuẩn hóa `-14 LUFS` thực sự (`pyloudnorm` -> `ffmpeg loudnorm` -> NumPy RMS bounded `+12 dB`), `delete_asset` xóa DB trước file + retry Windows lock `WinError 5/32`, `run_gc` bỏ qua `.tmp_*`.
- **Cô lập tuyệt đối v1/v2:** Tách `imeji/v2/utils_local.py` (0 import sang `imeji.config` hay `.env` v1; `git diff` trống trên toàn bộ file v1).

### B. Kết quả Kiểm định độc lập `/con-do` (2 vòng)
- **Vòng 1 (3 subagent song song: Requirements · Code/Runtime · Devil's Advocate):** Phát hiện 9 nhóm lỗi `E1–E9` (sai schema `sd-server`, Pydantic defaults đè presets + bug `cfg_scale=0.0`, `setup_windows_rx6600.ps1` dùng Python 3.15 mặc định thay vì 3.10, `audio_worker.py` thiếu fallback CPU thật, raw 500 thay vì 503/507, batch leak & cache-hit poll, `raw_blob` phình đĩa, vết Linux trong plan, thiếu check chéo `task <-> provider`). Đã sửa toàn bộ `E1–E9` sau khi thầy duyệt.
- **Vòng 2 (1 subagent mới độc lập):**
  - `python -m pytest tests/ -v`: **35 passed in 24.75s** (21 v1 + 14 v2).
  - `git diff`: **rỗng** (0 file v1 bị chạm); AST scan `imeji/v2/`: **0 import từ v1**; PowerShell AST: **0 lỗi cú pháp**.
  - Bắt được lỗi cuối ở `E3` (PowerShell 5.1 `$ErrorActionPreference='Stop'` làm `py -3.12 2>$null` throw trước khi rơi xuống `py -3.10`) + 2 chi tiết nhỏ ở `E7` và `audio_worker.py` (`--low-cpu-mem-usage` boolean toggle + `del bundle; gc.collect()`). **Đã vá xong và xác minh live trên máy thầy:** `DISCOVERED_PY=C:\Users\miyag\AppData\Local\Programs\Python\Python310\python.exe`, `14 passed in 5.16s`.
- **Lỗi còn tồn:** Không có lỗi code/test. *(Chỉ còn bước tải binary/weights thật của `PR-06`.)*

### C. Thành phẩm mới nhất đã tạo (v2.0)
- **Tài liệu thiết kế (đã đồng bộ Windows Primary):** [IMEJI_V2_IMPLEMENTATION_PLAN.md](file:///d:/AI/IMEJI/docs/IMEJI_V2_IMPLEMENTATION_PLAN.md) & Artifact [imeji_headless_architecture_plan.md](file:///C:/Users/miyag/.gemini/antigravity/brain/890eb515-cda0-4b42-809e-8708395299af/imeji_headless_architecture_plan.md).
- **Cấu hình & Presets:** [imeji.yaml](file:///d:/AI/IMEJI/config/imeji.yaml), [image_presets.yaml](file:///d:/AI/IMEJI/config/presets/image_presets.yaml), [audio_presets.yaml](file:///d:/AI/IMEJI/config/presets/audio_presets.yaml).
- **Source Code `imeji/v2/` (24 file Python):**
  - Core: `engine.py`, `vram_manager.py`, `scheduler.py`, `image_service.py`, `audio_service.py`, `audio_dsp.py`, `utils_local.py`
  - Plugins: `base.py`, `registry.py`, `image_sd_cpp.py`, `audio_worker.py`, `audio_musicgen.py`, `audio_audioldm2.py`, `audio_dsp_provider.py`, `mock_providers.py`
  - Storage: `db.py` (`assets/metadata/imeji_v2.db` WAL), `asset_store.py`, `cache_manager.py`
  - API: `app.py` (port `8002`, `WEB_CONCURRENCY=1`), `schemas.py`, `router_image.py`, `router_audio.py`, `router_system.py`
- **Windows Deploy Pack (`deploy/`):** [setup_windows_rx6600.ps1](file:///d:/AI/IMEJI/deploy/setup_windows_rx6600.ps1), [run_imeji_v2.ps1](file:///d:/AI/IMEJI/deploy/run_imeji_v2.ps1), [imeji_v2_bg.vbs](file:///d:/AI/IMEJI/deploy/imeji_v2_bg.vbs), [benchmark_windows_rx6600.ps1](file:///d:/AI/IMEJI/deploy/benchmark_windows_rx6600.ps1).
- **Bộ Test v2 (`tests/v2/` — 14 tests):** [test_storage.py](file:///d:/AI/IMEJI/tests/v2/test_storage.py), [test_vram_and_scheduler.py](file:///d:/AI/IMEJI/tests/v2/test_vram_and_scheduler.py), [test_postprocess.py](file:///d:/AI/IMEJI/tests/v2/test_postprocess.py), [test_api_v2.py](file:///d:/AI/IMEJI/tests/v2/test_api_v2.py), [test_providers_and_edges.py](file:///d:/AI/IMEJI/tests/v2/test_providers_and_edges.py).

### D. Bước đầu tiên cho phiên sau (`PR-06` — Chạy phần cứng thật Windows RX 6600)
1. **[BƯỚC 1]** Chạy `.\deploy\setup_windows_rx6600.ps1 -CreateAudioVenv -InstallServerExtras` (tự nhận Python `3.10` tạo `.venv-audio` với `torch-directml`, `transformers`, `diffusers`, `pyloudnorm`).
2. **[BƯỚC 2]** Tải bản Windows Vulkan `stable-diffusion.cpp` (`sd-server.exe`, `sd-cli.exe`) vào `d:\AI\IMEJI\tools\sd_cpp\` và chép `v1-5-pruned-emaonly-fp16.safetensors` vào `d:\AI\IMEJI\models\image\`.
3. **[BƯỚC 3]** Chạy `.\deploy\run_imeji_v2.ps1` (port `8002`) và chạy `.\deploy\benchmark_windows_rx6600.ps1` để đo độ trễ/VRAM thực tế khi chuyển qua lại `128x128` <-> `256x256` <-> `10s MusicGen` <-> `/system/unload`.
4. **[BƯỚC 4 — Tùy chọn]** Commit toàn bộ `config/`, `deploy/`, `docs/`, `imeji/v2/`, `tests/v2/` lên Git.

---

## LỊCH SỬ PHIÊN v1.0 (2026-11-25 17:27 — CÁC MỤC LINUX/CHƯA CODE BÊN DƯỚI ĐÃ LỖI THỜI, ĐƯỢC THAY BỞI MỤC v2.0 Ở TRÊN)

## 1. Mục tiêu & Phạm vi Project (v1.0 — Lịch sử)

- **Mục tiêu dài hạn:** Tiến hóa repo `d:\AI\IMEJI` thành **Headless Local Asset Generation Engine** chạy 100% offline trên 1 máy đơn (ưu tiên Linux) tối ưu cho **AMD RX 6600 8GB / Intel Core i5-11400F / 16GB RAM**:
  - **Images (`128x128`, `256x256`):** Icons, sprites, pixel-art, UI illustrations, simple concept images.
  - **Audio:** Sound Effects (button click, explosion, footstep, laser shot, wind, rain, UI sounds) và Background Music Loops (`10–20s`: fantasy, battle, menu, ambient).
- **Non-Goals:** Không làm ảnh 4K, artwork lớn, sản xuất nhạc chuyên nghiệp/nhạc dài, video generation, hay triển khai quy mô enterprise; không phụ thuộc cloud.
- **Phạm vi phiên hiện tại (ĐÃ XONG):** Chỉ lập bản kế hoạch kỹ thuật chi tiết (`docs/IMEJI_V2_IMPLEMENTATION_PLAN.md`), KHÔNG đụng code runtime hay `imeji.db` v1, KHÔNG tải weights nặng.

---

## 2. Bản chốt (Plan Lock) nguyên văn từ `plan-care`

- **Mục tiêu:** Xây dựng bản kế hoạch triển khai kỹ thuật siêu chi tiết, sẵn sàng làm tài liệu chuẩn cho các phiên code/handoff để tiến hóa repo `d:\AI\IMEJI` thành Headless Local Asset Generation Engine (Ảnh `128x128`/`256x256` + SFX + Nhạc nền loop `10–20s`) tối ưu cho AMD RX 6600 8GB / Intel i5-11400F / 16GB RAM / Linux.
- **Tiêu chí nghiệm thu (`R1`–`R8`):**
  - **R1:** Hoàn thiện đủ 8 phần theo đúng đề bài gốc, bám sát codebase thực tế `d:\AI\IMEJI` (có dẫn chứng file/hàm cụ thể trong Part 1 và chiến lược Strangler Fig không ảnh hưởng v1).
  - **R2:** Có sơ đồ kiến trúc ASCII đầy đủ 9 thành phần + cây thư mục file-by-file cho `imeji/` v2 và `assets/{images,audio,cache,metadata,thumbnails}`.
  - **R3:** Có SQLite DDL v2 hoàn chỉnh (`imeji_v2.db` WAL mode: `assets`, `asset_tags`, `jobs`, `batch_jobs`, `semantic_embeddings`, `cache_entries`), file cấu hình mẫu `imeji.yaml`, và đầy đủ Request/Response JSON schemas cho 8 endpoint (`/image/*`, `/audio/*`) + `/jobs/*`, `/system/*`.
  - **R4:** Có code mẫu rõ ràng, không dùng placeholder rỗng cho: `ImageProvider`, `AudioProvider`, `PluginRegistry`, `VRAMManager` (subprocess isolation + 120s TTL), `JobScheduler` (max 50 queue + Single-GPU Lock), `SDCppVulkanProvider`, `MusicGenSmallProvider`/`AudioLDM2Provider`, và thuật toán `equal-power loop crossfade`.
  - **R5:** Có bảng đánh giá model & benchmark thực tế cho RX 6600 8GB / i5-11400F / 16GB RAM (Image: SD 1.5 Vulkan, SDXL Turbo, FLUX Schnell Q4; Audio: MusicGen Small, AudioLDM2, Stable Audio Open) phản ánh đúng kiến trúc Vulkan + PyTorch.
  - **R6:** Có hướng dẫn cài đặt & vận hành chi tiết trên Linux RX 6600 (cài Vulkan driver, build `stable-diffusion.cpp` bật Vulkan, cài PyTorch ROCm với `HSA_OVERRIDE_GFX_VERSION=10.3.0`, cấu hình `systemd`/Docker và lệnh benchmark kiểm chứng).
  - **R7:** Có lộ trình MVP chia nhỏ theo từng Sprint/PR kèm Task Breakdown, Test Matrix (Windows Mock + Linux RX 6600) và tiêu chí nghiệm thu từng giai đoạn.
  - **R8:** Ghi thành công `d:\AI\IMEJI\docs\IMEJI_V2_IMPLEMENTATION_PLAN.md`, cập nhật đồng bộ Artifact, và không làm thay đổi bất kỳ file code hay DB v1 nào khác trong repo.

---

## 3. Kết quả Kiểm định / QC

- **Kiểm định độc lập (Subagent `research` theo quy trình `can-than`):**
  - **Vòng 1:** Phát hiện `R3 PARTIAL` (thiếu JSON schemas cho `/jobs/*`, `/system/*`, `?meta=true`) và `R4 FAIL` (còn literal `...` ở `JobScheduler._update_job()`, `IsolatedAudioWorkerProxy.load()` và thiếu `IsolatedAudioWorkerProxy.generate()`), kèm số dòng LOC ước lượng hơi lệch ở Part 1.1.
  - **Sau khi sửa & đối chiếu lại:** **8/8 ĐẠT (`R1`–`R8` PASS)**, `SHA_MATCH=True` (`63,682 bytes`) giữa file repo và Artifact, `git status --short` chỉ có `?? docs/` (và nay thêm `HANDOFF_IMEJI_V2.md`).
  - **Lỗi còn tồn:** Không có trong phạm vi bản kế hoạch. (Chưa chạy `con-do` riêng biệt).

---

## 4. Quyết định kiến trúc đã chốt (và phương án đã loại)

| Chủ đề | Quyết định đã chốt | Phương án đã loại |
| --- | --- | --- |
| **Dual-Runtime Inference** | **Vulkan (`stable-diffusion.cpp`)** cho Ảnh + **PyTorch (ROCm 6.x)** cho Audio (`MusicGen Small` cho BGM 10–20s, `AudioLDM2` cho SFX, `dsp_synth` 0-VRAM cho UI clicks). | Loại phương án dùng PyTorch ROCm cho cả Ảnh (tốn RAM hơn) và loại DirectML Automatic1111 WebUI (`sd_local.py`). |
| **Phối hợp 8GB VRAM** | **Cô lập Subprocess Worker:** Giải phóng sạch 100% VRAM (tắt tiến trình `sd.cpp` hoặc kill worker PyTorch ROCm) mỗi khi đổi giữa Ảnh và Âm thanh. | Loại việc giữ đồng thời 2 model hoặc chỉ dùng CPU fallback mặc định. |
| **Tương thích ngược v1** | **Strangler Fig:** Giữ nguyên `/v1/*`, MCP, `imeji.db` v1, OpenCut Junctions; code v2 đặt ở `imeji/v2/` chạy port `8002` (`mount_in_v1: false` mặc định). | Loại việc cắt bỏ legacy v1 hoặc nâng cấp trực tiếp lên `imeji.db` v1. |
| **Storage & DB v2** | Tách riêng `assets/metadata/imeji_v2.db` (SQLite WAL) và thư mục `assets/{images,audio,cache,metadata,thumbnails}`. | Không gộp bảng v2 vào `imeji.db` v1. |
| **Bảo vệ tài nguyên** | Tự động: Single-GPU Lock + Auto-Unload sau `120s` rảnh + giới hạn queue tối đa `50` job (trả `429`) + retry tối đa `1` lần lỗi transient + dọn file tạm atomic. | Loại cơ chế unload thủ công tối giản. |
| **Môi trường phát triển** | Code & test bằng Mock/Unit tests trên Windows hiện tại; đóng gói sẵn deploy Linux RX 6600 (`systemd`, Docker, `benchmark_rx6600.sh`). | Chưa cài model weights nặng trên Windows trong phiên này. |

---

## 5. Yêu cầu & Quy tắc bắt buộc

- **Từ `d:\AI\IMEJI\GEMINI.md`:** Không được làm hỏng ngân sách/DB `imeji.db` v1 (`izumi`-only `258,491 VNĐ`), giữ nguyên các Junction nối sang `D:\AI\OPENCUT\apps\intro\public\` (`izumi-vn`, `fumi-vn`, `hana-vn`, `avatars/*`, `scenes`, `illustrations`).
- **Tối ưu ảnh nhỏ `128x128`/`256x256`:** Bắt buộc sinh ở độ phân giải latent an toàn (`384x384` hoặc `512x512`) rồi downscale (`NEAREST` + palette quantize cho `pixel_art`/`sprite`; `LANCZOS` + unsharp mask cho `icon`/`ui`).
- **Nhạc loop `10–20s`:** Bắt buộc sinh dư `+1.5s` và ghép bằng `make_seamless_loop()` (equal-power $\sin/\cos$ crossfade) để không bị khựng/click ở điểm lặp.
- **Idle footprint:** `< 320 MB RAM`, `0 MB VRAM`.

---

## 6. Đã làm xong

1. **Bản kế hoạch triển khai đầy đủ trong repo:** [IMEJI_V2_IMPLEMENTATION_PLAN.md](file:///d:/AI/IMEJI/docs/IMEJI_V2_IMPLEMENTATION_PLAN.md) (`63,682 bytes`, 8 phần + DDL v2 + `imeji.yaml` + code mẫu + hướng dẫn Linux RX 6600 + lộ trình PR-01..PR-06).
2. **Artifact đồng bộ:** [imeji_headless_architecture_plan.md](file:///C:/Users/miyag/.gemini/antigravity/brain/890eb515-cda0-4b42-809e-8708395299af/imeji_headless_architecture_plan.md).
3. **File bàn giao:** [HANDOFF_IMEJI_V2.md](file:///d:/AI/IMEJI/HANDOFF_IMEJI_V2.md).

---

## 7. Đang làm dở

- Không có việc làm dở. Giai đoạn thiết kế đã khép lại sạch sẽ; giai đoạn code (`PR-01` → `PR-06`) chưa bắt đầu.

---

## 8. Việc cần làm tiếp (Ưu tiên theo thứ tự)

1. **[BƯỚC ĐẦU TIÊN SESSION SAU] Sprint 1 — `PR-01` (Core, Config & Storage DB v2):**
   - Tạo `config/imeji.yaml`, `imeji/v2/config/settings.py`, `imeji/v2/storage/db.py` (SQLite WAL `assets/metadata/imeji_v2.db`), `asset_store.py`, `cache_manager.py` (tái sử dụng `local:char_ngram_256` từ `imeji/embeddings.py`).
   - Viết `tests/v2/test_storage.py` chạy xanh trên Windows.
2. **Sprint 1 — `PR-02` (Plugin System, VRAMManager & JobScheduler):**
   - Triển khai `imeji/v2/plugins/base.py`, `registry.py`, `mock_providers.py`, `core/vram_manager.py`, `core/scheduler.py` + `tests/v2/test_vram_and_scheduler.py`.
3. **Sprint 2 — `PR-03` (Image Service & `/image/*` APIs):**
   - Triển khai `core/image_service.py` (postprocess `128x128`/`256x256`), `plugins/image_sd_cpp.py`, `api/router_image.py`.
4. **Sprint 2 — `PR-04` (Audio DSP, SFX/Music Service & `/audio/*` APIs):**
   - Triển khai `core/audio_dsp.py` (equal-power crossfade + UI synth), `core/audio_service.py`, `audio_rocm_worker.py`, `audio_musicgen.py`, `audio_audioldm2.py`, `api/router_audio.py`.
5. **Sprint 3 — `PR-05` & `PR-06`:**
   - Triển khai `/jobs/*`, `/system/*`, `deploy/` (`Dockerfile.linux-rx6600`, `imeji-v2.service`, `benchmark_rx6600.sh`) và kiểm chứng phần cứng trên Linux RX 6600.

---

## 9. Câu hỏi / Điểm chưa chốt cần quyết định ở phiên sau

- `chưa xác nhận`: Thầy có muốn commit `docs/IMEJI_V2_IMPLEMENTATION_PLAN.md` lên Git trước khi tạo nhánh code `PR-01` không?
- `chưa xác nhận`: Ở `PR-03`, trên bản Windows hiện tại thầy có muốn tải sẵn binary `sd-cli` (Vulkan Windows build) để test ảnh thật luôn không, hay chỉ chạy `MockImageProvider` trên Windows rồi test binary thật trên Linux?

---

## 10. Lỗi đã gặp & Bẫy cần tránh

- **Bẫy 1 (Đã gặp trong QC):** Không để placeholder `...` trong tài liệu thiết kế hoặc code khung (`JobScheduler._update_job`, `IsolatedAudioWorkerProxy.generate`) — luôn viết đủ contract có thể instantiate được.
- **Bẫy 2 (RX 6600 Linux ROCm):** RX 6600 là Navi 23 (`gfx1032`), bắt buộc truyền biến môi trường `HSA_OVERRIDE_GFX_VERSION=10.3.0` cho worker PyTorch ROCm.
- **Bẫy 3 (`stable-diffusion.cpp` binary name):** Các bản build `sd.cpp` mới có thể xuất binary tên `sd-cli` thay vì `sd`; cấu hình đường dẫn binary trong `config/imeji.yaml` để dễ đổi.
- **Bẫy 4 (SQLite per-request DDL):** Không lặp lại lỗi của `imeji/server.py` (v1) gọi `init_db()` trên mọi request — v2 chỉ init DDL duy nhất 1 lần trong FastAPI `lifespan` và dùng WAL mode.

---

## 11. Thông tin kỹ thuật nhanh

- **Repo & V1 baseline:** `d:\AI\IMEJI` (17 file Python trong `imeji/`, ~5,888 LOC; server v1 ở port `8001`; DB v1 `imeji.db`).
- **Biến môi trường v2 cần dùng (không chứa secret):**
  - `IMEJI_CONFIG`: đường dẫn tới `config/imeji.yaml`
  - `HSA_OVERRIDE_GFX_VERSION=10.3.0` (cho worker Audio ROCm trên RX 6600)
- **Lệnh chạy dự kiến sau khi hoàn thành `PR-05`:**
  - Server standalone v2: `uvicorn imeji.v2.api.app:app --host 127.0.0.1 --port 8002 --workers 1`
  - Test v2 (Windows/Linux): `pytest tests/v2/`
  - Regression test v1: `pytest tests/test_*.py`
