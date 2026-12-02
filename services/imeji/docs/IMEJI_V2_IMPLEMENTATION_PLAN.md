# IMEJI v2 — Headless Local Asset Generation Engine
## Complete Technical Implementation Blueprint

> **Target Hardware:** AMD Radeon RX 6600 (8GB VRAM, RDNA2 `gfx1032`) · Intel Core i5-11400F (6C/12T) · 16GB System RAM  
> **Target Deployment:** Single machine, **Windows 10/11 (Primary)**, self-hosted, 100% local inference, zero cloud dependency, low memory footprint *(Linux ROCm supported as optional secondary target)*  
> **Dual-Runtime Strategy:** **Vulkan (`stable-diffusion.cpp` -> `sd-server.exe`)** for Images + **PyTorch (`torch-directml` GPU with automatic `i5-11400F` CPU fallback)** for Audio, strictly isolated via Subprocess Workers (`0 MB` residual VRAM when switching modalities)  
> **Migration Strategy:** Strangler Fig — v2 runs side-by-side with v1 (`imeji/v2/` + `assets/metadata/imeji_v2.db`), leaving `/v1/*`, `imeji.db`, MCP, and OpenCut Junctions completely untouched.

---

## Table of Contents

1. [PART 1 — Repository Analysis & Migration Strategy](#part-1--repository-analysis--migration-strategy)
2. [PART 2 — New Modular Architecture & File-by-File Layout](#part-2--new-modular-architecture--file-by-file-layout)
3. [PART 3 — Image Generation (128x128 & 256x256, Vulkan `sd-server.exe`)](#part-3--image-generation-128x128--256x256-vulkan-sd-serverexe)
4. [PART 4 — Audio Generation (SFX & 10–20s Loops, PyTorch DirectML / CPU Fallback)](#part-4--audio-generation-sfx--1020s-loops-pytorch-directml--cpu-fallback)
5. [PART 5 — Plugin Architecture, VRAMManager & JobScheduler Code](#part-5--plugin-architecture-vrammanager--jobscheduler-code)
6. [PART 6 — Storage Design, SQLite DDL v2 & `imeji.yaml`](#part-6--storage-design-sqlite-ddl-v2--imejiyaml)
7. [PART 7 — Performance Targets & Windows RX 6600 Operations Guide](#part-7--performance-targets--windows-rx-6600-operations-guide)
8. [PART 8 — MVP Roadmap, PR Breakdown & Test Matrix](#part-8--mvp-roadmap-pr-breakdown--test-matrix)

---

## PART 1 — Repository Analysis & Migration Strategy

### 1.1. Current Codebase Audit (`d:\AI\IMEJI`)

The current repository contains **17 Python files (~5,888 LOC including `__init__.py`)** inside `imeji/`, built around a cloud-first Gemini Batch API architecture with a rudimentary Windows DirectML Stable Diffusion wrapper added later:

| Module | LOC | Current Role | Classification for v2 |
| --- | ---: | --- | --- |
| `imeji/cache.py` | 393 | 2-tier cache (`exact_hash` SHA-256 + cosine `semantic_embeddings`) + `concept_aliases` | **Reuse (Generalize)** — adapt hash key for image + audio parameters |
| `imeji/embeddings.py` | 107 | `local:char_ngram_256` (blake2b, NumPy-only, ~0 MB RAM) | **Reuse Direct** — ideal for 16GB RAM machines |
| `imeji/postprocess.py` | 400 | `compute_phash`, `remove_bg_chroma_green`, `remove_bg_rembg`, PNG/WebP export | **Reuse & Extend** — add `downscale_pixel_art`, `quantize_palette`, `make_thumbnail` |
| `imeji/config.py` | 92 | `.env` loader + `load_styles()` JSON/YAML preset loader | **Refactor** — replace with Pydantic v2 `Settings` + `imeji.yaml` |
| `imeji/server.py` | 646 | FastAPI app (`port 8001`), `/v1/*` routes, `FileResponse`, WebUI HTML | **Keep untouched (Optional Mount)** — v2 runs standalone on `port 8002`, opt-in mount into v1 |
| `imeji/sd_local.py` | 342 | Spawns Windows `D:\StableDiffusion\stable-diffusion-webui-directml\venv\Scripts\python.exe launch.py` via `subprocess.Popen` + `taskkill` | **Replace Completely** — superseded by `SDCppVulkanProvider` (`stable-diffusion.cpp` Vulkan) |
| `imeji/generator.py` | 1,033 | Tightly coupled Gemini Cloud API (`google-genai`), batch polling, prompt builder, ingest | **Leave in v1 Legacy** — do not import from v2 Core Engine |
| `imeji/db.py` | 404 | SQLite schema with rigid `CHECK` constraints (`asset_type` lacks audio/icons; `derivation_method` hardcoded to Gemini tiers; budget triggers) | **Keep untouched for v1** — create clean `assets/metadata/imeji_v2.db` for v2 |
| `imeji/budget.py` | 340 | Monthly VND hard-cap (`258,491 VNĐ`) & ledger triggers for cloud billing | **Skip in v2** — local inference costs 0 VNĐ |
| `imeji/layers.py`, `scenes.py`, `qbank_bridge.py`, `ptc_client.py`, `mcp_server.py`, `webui.py`, `cli.py`, `__init__.py` | ~2,131 | OpenCut/Izumi/QBank domain workflows & clients | **Keep untouched for v1** — preserve 100% backward compatibility |

### 1.2. Architectural Bottlenecks & Performance Concerns

1. **Blocking Synchronous I/O in FastAPI (`imeji/sd_local.py`):** `_sd_http_json("POST", "/sdapi/v1/txt2img", timeout=600.0)` blocks request threads synchronously with no cancellation, progress tracking, or queue backpressure.
2. **Heavy WebUI Overhead on 16GB RAM:** Launching Automatic1111 (`--medvram --api --nowebui`) consumes **25–60s cold-start** and **2.5–3.5 GB RAM** just for Gradio/Python extensions before generating a single pixel, and uses Windows-only paths (`venv/Scripts/python.exe`, `taskkill /F /T`).
3. **No VRAM Orchestration Across Modalities:** On an **8GB VRAM RX 6600**, holding an Image model and an Audio model simultaneously causes immediate OOM. Furthermore, mixing **Vulkan** (`sd-server.exe`) and **DirectML/PyTorch** in the same process risks driver memory fragmentation; strict **subprocess isolation + process-tree teardown** (`taskkill /F /T` on Windows) is required.
4. **Per-Request Schema Init (`imeji/server.py`):** `get_conn()` calls `init_db(target_db)` (re-executing DDL) on every HTTP request instead of initializing once in `lifespan` with WAL mode enabled.
5. **Missing Core Abstractions:** No `ImageProvider` / `AudioProvider` contracts, no `JobScheduler` with bounded queue (`max 50`), no `VRAMManager` with idle TTL unload (`120s`), and no audio storage/DSP pipeline.

### 1.3. Strangler Fig Migration Strategy (Zero Risk to v1)

- **Isolation Boundary:** All v2 code lives in `imeji/v2/` (mounted into FastAPI via `app.include_router(...)` or runnable standalone via `uvicorn imeji.v2.api.app:app --port 8002`).
- **Database Isolation:** v1 continues using `d:\AI\IMEJI\imeji.db`. v2 creates and owns `d:\AI\IMEJI\assets\metadata\imeji_v2.db` (SQLite WAL mode).
- **Filesystem Isolation:** v1 retains `assets/characters/`, `assets/illustrations/`, `assets/scenes/` (preserving all OpenCut Junctions). v2 owns `assets/images/`, `assets/audio/`, `assets/cache/`, `assets/metadata/`, `assets/thumbnails/`.
- **Zero Cloud Coupling:** `imeji/v2/` has zero imports from `google-genai`, `imeji/budget.py`, or `imeji/generator.py`.

---

## PART 2 — New Modular Architecture & File-by-File Layout

### 2.1. ASCII Architecture Diagram (All 9 Components)

```text
+-------------------------------------------------------------------------------+
|                     CLIENTS / GAMES / AUTOMATION / PIPELINES                  |
+---------------------------------------+---------------------------------------+
                                        | HTTP/JSON + Binary FileResponse
                                        v
+-------------------------------------------------------------------------------+
|  [1] REST API LAYER (FastAPI — imeji/v2/api/)                                 |
|  POST /image/generate | POST /image/batch | GET/DEL /image/{id}               |
|  POST /audio/sfx      | POST /audio/music | GET/DEL /audio/{id}               |
|  GET  /jobs/{id}      | GET /jobs/batch/{id}                                  |
|  GET  /system/health  | POST /system/unload | POST /system/gc                 |
+---------------------------------------+---------------------------------------+
                                        |
                                        v
+-------------------------------------------------------------------------------+
|  [2] CORE ENGINE (imeji/v2/core/engine.py)                                    |
|                                                                               |
|  +----------------------------------+    +---------------------------------+  |
|  |  [3] ASSET MANAGER               |<-->|  [9] CONFIGURATION LAYER        |  |
|  |  - Exact Hash + Char-Ngram Cache |    |  - imeji.yaml + IMEJI_* env     |  |
|  |  - Atomic Commit & Sidecar JSON  |    |  - Hardware profile: RX6600 8GB |  |
|  |  - LRU/TTL Garbage Collector     |    |  - Image/Audio Style Presets    |  |
|  +----------------+-----------------+    +---------------------------------+  |
|                   | Cache Miss                                                |
|                   v                                                           |
|  +-------------------------------------------------------------------------+  |
|  |  [8] JOB SCHEDULER (imeji/v2/core/scheduler.py)                         |  |
|  |  - SQLite Persistent Queue (Hard Limit: max 50 queued jobs -> HTTP 429) |  |
|  |  - 1x GPU Worker (Single-GPU Exclusive Lock) + 2x CPU Postprocess Pool  |  |
|  |  - 1x Transient Retry + Atomic Temp Cleanup on Failure                  |  |
|  +-------------------+---------------------------------+-------------------+  |
|                      |                                 |                      |
|                      v                                 v                      |
|  +-----------------------------------+   +---------------------------------+  |
|  |  [4] IMAGE GENERATOR              |   |  [5] AUDIO GENERATOR            |  |
|  |  - Preset/Prompt Compiler         |   |  - SFX / Music Prompt Compiler  |  |
|  |  - Latent-Safe Size (384/512px)   |   |  - Duration Padding (+1.5s loop)|  |
|  |  - Pixel-Art Nearest + Quantize   |   |  - Silence Trim + -14 LUFS Norm |  |
|  |  - Icon Lanczos + BG Removal      |   |  - Equal-Power Loop Crossfade   |  |
|  |  - 64/128px WebP Thumbnail        |   |  - WAV/OGG Encode + Waveform PNG|  |
|  +-----------------+-----------------+   +----------------+----------------+  |
+--------------------|--------------------------------------|-------------------+
                     v                                      v
+-------------------------------------------------------------------------------+
|  [6] PLUGIN SYSTEM & VRAM LIFECYCLE MANAGER (imeji/v2/plugins/ & vram.py)     |
|  - Hot-Swappable PluginRegistry (entry_points + plugins/ drop-in)             |
|  - Strict Modality Switch: Teardown active subprocess -> 0 MB VRAM residual   |
|  - Idle Auto-Unload Timer: 120s idle -> unload & reclaim 100% VRAM/RAM        |
|                                                                               |
|  +---------------------------------+     +---------------------------------+  |
|  | ImageProvider (Vulkan Runtime)  |     | AudioProvider (PyTorch Runtime) |  |
|  |  * sd_cpp_vulkan (sd-server.exe)|     |  * musicgen_small (DML/CPU wkr) |  |
|  |  * flux_schnell_q4 (Opt. Vulkan)|     |  * audioldm2_local (DML/CPU wkr)|  |
|  |  * mock_image (Windows/CI test) |     |  * stable_audio_open (Opt.)     |  |
|  |                                 |     |  * dsp_synth (0-VRAM CPU UI SFX)|  |
|  |                                 |     |  * mock_audio (Windows/CI test) |  |
|  +----------------+----------------+     +----------------+----------------+  |
+-------------------|---------------------------------------|-------------------+
                    | Subprocess HTTP (Vulkan)              | Subprocess IPC (DirectML/CPU)
                    v                                       v
+-------------------------------------------------------------------------------+
|     HARDWARE: AMD RX 6600 (8GB VRAM) | Intel i5-11400F | 16GB RAM (Windows)   |
+-------------------------------------------------------------------------------+
                    |
                    v
+-------------------------------------------------------------------------------+
|  [7] STORAGE LAYER (imeji/v2/storage/)                                        |
|  assets/{images, audio, cache, metadata/imeji_v2.db, metadata/items, thumbs}  |
+-------------------------------------------------------------------------------+
```

### 2.2. File-by-File Repository Layout (v2)

```text
d:\AI\IMEJI\
├── config/
│   ├── imeji.yaml                        # Master configuration (hardware, paths, limits)
│   └── presets/
│       ├── image_presets.yaml            # pixel_art_16bit, rpg_icon, ui_flat, concept_mini
│       └── audio_presets.yaml            # ui_click, sfx_combat, bgm_fantasy, bgm_ambient
├── deploy/
│   ├── setup_windows_rx6600.ps1          # Windows setup: Vulkan sd-server.exe + isolated .venv-audio
│   ├── run_imeji_v2.ps1                  # Foreground launcher (enforces WEB_CONCURRENCY=1)
│   ├── imeji_v2_bg.vbs                   # Windows silent background daemon (matches v1 imeji_bg.vbs)
│   └── benchmark_windows_rx6600.ps1      # PowerShell latency & VRAM switch benchmark
├── docs/
│   └── IMEJI_V2_IMPLEMENTATION_PLAN.md   # This blueprint
├── imeji/
│   ├── ... (v1 legacy modules untouched) ...
│   └── v2/
│       ├── __init__.py
│       ├── config/
│       │   ├── settings.py               # Pydantic BaseModel + YAML/env loader
│       │   └── presets.py                # Image/Audio preset resolver
│       ├── core/
│       │   ├── models.py                 # Dataclasses: ImageRequest/Result, AudioRequest/Result, Job
│       │   ├── engine.py                 # CoreEngine facade (cache -> schedule -> execute -> store)
│       │   ├── vram_manager.py           # Single-GPU Lock, Subprocess Teardown, 120s Idle TTL
│       │   ├── scheduler.py              # SQLite Persistent JobScheduler (max 50, GPU+CPU fast-path)
│       │   ├── image_service.py          # Latent-safe sizing, pixel-art/icon postprocess, thumbnails
│       │   ├── audio_service.py          # Loop padding, silence trim, -14 LUFS, crossfade, waveform
│       │   └── audio_dsp.py              # Pure NumPy/SciPy DSP: equal-power crossfade + UI synth
│       ├── plugins/
│       │   ├── base.py                   # BaseProvider, ImageProvider, AudioProvider, Capabilities
│       │   ├── registry.py               # PluginRegistry (hot-swap, drop-in, entry points)
│       │   ├── image_sd_cpp.py           # SDCppVulkanProvider (persistent sd-server.exe / cli fallback)
│       │   ├── audio_worker.py           # Isolated PyTorch worker (auto: DirectML -> ROCm -> CPU)
│       │   ├── audio_musicgen.py         # MusicGenSmallProvider (deadlock-free proxy to audio_worker)
│       │   ├── audio_audioldm2.py        # AudioLDM2Provider (deadlock-free proxy to audio_worker)
│       │   ├── audio_dsp_provider.py     # DSPSynthProvider (0-VRAM procedural UI clicks/beeps)
│       │   └── mock_providers.py         # Deterministic MockImageProvider & MockAudioProvider
│       ├── storage/
│       │   ├── db.py                     # SQLite WAL connection factory & DDL v2 initializer
│       │   ├── asset_store.py            # Atomic file writes, sidecar JSON, delete, GC/LRU
│       │   └── cache_manager.py          # Exact hash + raw intermediate cache + opt-in semantic lookup
│       └── api/
│           ├── app.py                    # Standalone FastAPI factory + lifespan + single-worker guard
│           ├── schemas.py                # Pydantic v2 Request/Response schemas (incl. LoRA)
│           ├── router_image.py           # POST /image/generate, /image/batch, GET/DEL /image/{id}
│           ├── router_audio.py           # POST /audio/sfx, /audio/music, GET/DEL /audio/{id}
│           └── router_system.py          # GET /jobs/{id}, /system/health, /unload, /gc
├── plugins/                              # External user drop-in plugins (*.py)
└── tests/
    └── v2/                               # Isolated pytest suite for v2 (runs on Windows & Linux)
```

---

## PART 3 — Image Generation (`128x128` & `256x256`, Vulkan `sd-server.exe`)

### 3.1. Latent-Safe Small Asset Pipeline

Denoising directly at `128x128` produces severe structural artifacts because SD 1.5/SDXL VAEs compress pixels by `8x` (`128 / 8 = 16x16` latent grid). IMEJI v2 uses a two-stage pipeline:

1. **Stage 1 — Persistent Vulkan `sd-server` (`stable-diffusion.cpp`) Generation:**
   - Runs `sd-server` as a persistent GPU subprocess managed by `VRAMManager` so weights stay hot in VRAM across batches and consecutive requests (achieving true Warm latency `1.5–2.4s`), and terminates cleanly on `120s` idle TTL or modality switch (`0 MB` VRAM residual). An optional `mode: cli` fallback (`sd-cli`) is also supported for single-shot environments.
   - Target `128x128` (`icon`, `pixel_art`, `sprite`): Generate at **`384x384`** (or `512x512` when `quality=high`) using SD 1.5 FP16 / Q8_0 GGUF.
   - Target `256x256` (`ui_illustration`, `concept`, `sprite`): Generate at **`512x512`**.
   - **Extensibility (`>= 512px`):** Request validation allows `64 <= width, height <= 1024`; when target dimensions are `>= 512px`, the downscale step is skipped automatically so the same local engine can serve larger illustrations or `16:9` frames if desired.
   - **LoRA Support:** Supports `loras: [{"name": "...", "weight": 0.8}]` both inline in requests and via `config/presets/image_presets.yaml` (e.g., LCM-LoRA for `6 steps`, pixel-art LoRA, RPG icon LoRA).
2. **Stage 2 — CPU Post-Processing (`image_service.py`):**
   - `pixel_art` / `sprite`: Crisp downscale via `PIL.Image.Resampling.NEAREST` (after optional box-grid alignment) + adaptive palette quantization (`16 / 32 / 64` colors, `dither=Image.Dither.NONE`) + optional background removal (`chroma_green` or `rembg` ONNX CPU).
   - `icon` / `ui_illustration` / `concept`: High-quality `LANCZOS` downscale + subtle `UnsharpMask(radius=0.8, percent=80, threshold=2)` to preserve crisp edges at `128x128`.
   - Generate `64x64` or `128x128` WebP preview thumbnail into `assets/thumbnails/`.

### 3.2. Image Model Comparison on RX 6600 8GB (Windows Vulkan `sd-server.exe`)

| Model | Priority | Weight Format (`sd.cpp`) | VRAM Peak | RAM Peak | Expected Speed (RX 6600 8GB, Windows Vulkan) | Quality for 128/256px | Complexity |
| --- | --- | --- | ---: | ---: | --- | --- | --- |
| **Stable Diffusion 1.5** | **Priority 1 (Default)** | FP16 (`.safetensors`, 2.0 GB) or Q8_0 GGUF (1.2 GB) | **2.0 – 2.6 GB** | **1.0 – 1.5 GB** | `384x384`, 16 steps Euler a: **1.8 – 2.8s**<br>`512x512`, 18 steps: **3.0 – 4.5s**<br>LCM-LoRA (6 steps): **0.9 – 1.5s** | **Very Good.** Best ecosystem of pixel-art, RPG icon, and flat UI LoRAs. | **Low.** Native `sd-server.exe` Vulkan binary, zero Python ML deps. |
| **SDXL Turbo** | **Priority 2** | FP16 or Q8_0 GGUF (3.6–5.2 GB) | **5.2 – 6.8 GB** | **1.8 – 2.8 GB** | `512x512`, 2–4 steps (`cfg 1.0`): **2.2 – 3.8s** (warm) | **Excellent** for clean modern UI icons & concept thumbnails with minimal prompting. | **Medium.** Requires `--vae-on-cpu` or `--vae-tiling` safety guard if RAM/VRAM spikes. |
| **FLUX.1 Schnell** | **Optional** | GGUF `Q4_K_S` (6.8 GB) + T5-XXL Q4_K (CPU offload) | **6.4 – 7.6 GB** | **5.5 – 7.5 GB** | `512x512`, 4 steps: **14 – 24s** (via `sd.cpp` `--offload-to-cpu`) | **Top-tier** composition, but overkill latency/weight for 128/256px sprites. | **High.** Tight fit on 8GB VRAM + 16GB RAM; strictly optional plugin. |

### 3.3. Image REST APIs & Schemas

#### `POST /image/generate`
- **Request (`ImageGenerateRequest`):**
```json
{
  "prompt": "medieval iron sword game icon, centered, dark outline, plain background",
  "negative_prompt": "blurry, text, watermark, frame, photorealistic",
  "width": 128,
  "height": 128,
  "asset_kind": "icon",
  "style_preset": "pixel_art_16bit",
  "provider": "sd_cpp_vulkan",
  "model": "sd15_fp16",
  "loras": [
    { "name": "pixel_art_sd15", "weight": 0.8 }
  ],
  "steps": 16,
  "cfg_scale": 7.0,
  "seed": 42,
  "transparent_bg": true,
  "bg_mode": "chroma_green",
  "palette_colors": 32,
  "format": "png",
  "use_cache": true,
  "semantic_reuse": false,
  "wait": true,
  "wait_timeout_sec": 30
}
```
> **Note on `semantic_reuse`:** Defaults strictly to `false` for both Image and Audio because `char_ngram_256` can falsely match structurally similar game prompts (e.g., `"red health potion"` vs `"blue health potion"`). Enable explicitly only for rapid prototyping or when backed by a semantic embedding model.
- **Response `200 OK` (when `wait=true` completes or cache hit):**
```json
{
  "asset_id": "img_01J9X4K8M2P7",
  "job_id": "job_01J9X4K8M0A1",
  "status": "completed",
  "cache_hit": false,
  "cache_tier": "miss",
  "provider": "sd_cpp_vulkan",
  "model": "sd15_fp16",
  "width": 128,
  "height": 128,
  "format": "png",
  "seed_used": 42,
  "latency_ms": 2180,
  "urls": {
    "asset": "/image/img_01J9X4K8M2P7",
    "meta": "/image/img_01J9X4K8M2P7?meta=true",
    "thumbnail": "/image/img_01J9X4K8M2P7?thumb=true"
  },
  "metadata": {
    "exact_hash": "a9f1c3...",
    "bytes": 14820,
    "transparent_bg": true,
    "palette_colors": 32
  }
}
```
- **Response `202 Accepted` (when `wait=false` or timeout exceeded):** Returns `{"job_id": "...", "status": "queued", "poll_url": "/jobs/..."}`.
- **Response `429 Too Many Requests` (queue depth >= 50):** `{"error_code": "QUEUE_FULL", "detail": "Job queue reached max capacity (50).", "retry_after_sec": 10}`.

#### `POST /image/batch`
- **Request (`ImageBatchRequest`, max 32 items per request):**
```json
{
  "provider": "sd_cpp_vulkan",
  "model": "sd15_fp16",
  "defaults": {
    "width": 128,
    "height": 128,
    "asset_kind": "icon",
    "style_preset": "pixel_art_16bit",
    "transparent_bg": true,
    "format": "png"
  },
  "items": [
    { "key": "potion_hp", "prompt": "red ruby health potion bottle" },
    { "key": "potion_mp", "prompt": "blue sapphire mana potion bottle" }
  ]
}
```
- **Response `202 Accepted`:**
```json
{
  "batch_id": "bat_01J9X5001",
  "total": 2,
  "cache_hits": 0,
  "queued": 2,
  "jobs": [
    { "key": "potion_hp", "job_id": "job_01J9X5002", "status": "queued", "asset_id": null },
    { "key": "potion_mp", "job_id": "job_01J9X5003", "status": "queued", "asset_id": null }
  ],
  "status_url": "/jobs/batch/bat_01J9X5001"
}
```

#### `GET /image/{id}`
- Default (`?raw=true` or binary accept): `FileResponse` (`image/png` or `image/webp`) + bumps `usage_count` and `last_used_at`.
- `?meta=true`: JSON metadata record.
- `?thumb=true`: `FileResponse` from `assets/thumbnails/img_{id}_thumb.webp`.
- `404 Not Found` if `id` does not exist or `media_kind != 'image'`.

#### `DELETE /image/{id}`
- Deletes SQLite row (`CASCADE` removes tags & embeddings), `assets/images/{id}.*`, `assets/thumbnails/img_{id}_thumb.webp`, and `assets/metadata/items/{id}.json`.
- **Response `200 OK`:** `{"deleted": true, "asset_id": "img_01J9X4K8M2P7", "freed_bytes": 18432}`.

---

## PART 4 — Audio Generation (SFX & 10–20s Loops, PyTorch DirectML / CPU Fallback)

### 4.1. Sound Effects & Seamless Loop Music Architecture

1. **Sound Effects (`0.5s – 5.0s`):**
   - **AI SFX (`audioldm2`):** Explosions, footsteps, laser shots, wind, rain, ambient foley.
   - **Zero-VRAM Procedural DSP (`dsp_synth`):** Crisp UI clicks, hover ticks, menu confirm/cancel chimes, retro 8-bit coin/jump blips generated via pure NumPy waveforms (`< 30ms`, `0 MB VRAM`, never triggers GPU switching).
   - **Post-processing:** Leading/trailing silence trim (`-45 dBFS` threshold), true **ITU-R BS.1770 loudness normalization (`-14.0 LUFS`)** via `pyloudnorm` (with `ffmpeg loudnorm` fallback, plus a `-1.0 dBFS` true-peak ceiling limiter — explicitly distinct from simple peak normalization), fade-in/out (`10ms`) to prevent DC clicks, WAV/OGG encoding, waveform PNG preview.
2. **Background Music Loops (`10.0s – 20.0s`):**
   - **AI Music (`musicgen_small`):** Fantasy loops, battle loops, menu themes, ambient beds.
   - **Seamless Crossfade Loop:** Requesting `T` seconds (`10 <= T <= 20`) with `loopable=true` instructs the provider to generate `T + crossfade_sec` (default `+1.5s`). `audio_dsp.py` slices the trailing `1.5s` and blends it over the first `1.5s` using an **equal-power cosine/sine curve** ($\cos(\theta)$ / $\sin(\theta)$) so loudness stays flat across the loop seam with zero click/pop.
   - **Explicit Duration Conversion & Safety Caps (OOM Guard):**
     - `MusicGen Small`: `max_new_tokens = min(int(round(gen_duration_sec * 50)), 1200)` (~50 EnCodec tokens/sec; hard cap `1200` tokens = `24.0s` max including crossfade padding).
     - `AudioLDM2`: `audio_length_in_s = min(gen_duration_sec, 10.0)`.

### 4.2. Audio Model Comparison on RX 6600 8GB (Windows `torch-directml` + CPU Fallback)

| Model | Primary Role | VRAM Peak | System RAM Peak | Expected Speed (RX 6600 Windows DirectML / CPU fallback) | Audio Quality | Suitability for RX 6600 |
| --- | --- | ---: | ---: | --- | --- | --- |
| **MusicGen Small (300M)** (`transformers`: `facebook/musicgen-small`) | **BGM Loops (10–20s)** | **2.8 – 3.6 GB** | **3.8 – 5.0 GB** | 10s loop: **11 – 18s** *(CPU: 22–35s)*<br>20s loop: **22 – 35s** *(CPU: 45–70s)* | **Good** (32kHz mono; strong for indie game BGM, fantasy, chiptune, ambient). | **High (Recommended Default for Music).** Stable on Windows `.venv-audio` (Python 3.10–3.12). |
| **AudioLDM2** (`diffusers`: `cvssp/audioldm2`) | **SFX & Ambient (1–5s)** | **4.8 – 6.0 GB** (FP16; auto-fallback CPU FP32 if op unsupported) | **5.0 – 6.8 GB** | 3s SFX (28 steps): **6.5 – 11.0s** *(CPU: 18–28s)* | **Good** (16kHz; realistic footsteps, wind, rain, explosions, sci-fi FX). | **High (Recommended Default for SFX).** Isolated worker with automatic CPU fallback prevents OOM. |
| **Stable Audio Open 1.0** (`stabilityai/stable-audio-open-1.0`) | **Stereo SFX + Music (44.1kHz)** | **6.6 – 7.8 GB** (very tight) | **6.2 – 8.2 GB** | 10–20s audio (50 steps): **18 – 32s** | **Very Good** (44.1kHz stereo). | **Medium (Optional).** Close to 8GB VRAM ceiling + gated HF license. |
| **DSP Synth** (Built-in NumPy) | **UI Clicks / Retro SFX** | **0 MB** | **< 20 MB** | **< 0.03s** | **Crisp & deterministic** for UI clicks, ticks, chimes, retro beeps. | **Essential.** Eliminates GPU switching latency for micro UI sounds. |

### 4.3. Audio REST APIs & Schemas

#### `POST /audio/sfx`
- **Request (`AudioSFXRequest`):**
```json
{
  "prompt": "heavy sci-fi laser blaster shot, punchy synth zap",
  "negative_prompt": "music, singing, speech, muffled",
  "category": "game_fx",
  "duration_sec": 3.0,
  "provider": "audioldm2_local",
  "steps": 28,
  "seed": 101,
  "trim_silence": true,
  "normalize_lufs": -14.0,
  "format": "ogg",
  "use_cache": true,
  "wait": true,
  "wait_timeout_sec": 45
}
```
- **Response `200 OK`:**
```json
{
  "asset_id": "aud_01J9X6A1B2C3",
  "job_id": "job_01J9X6A1B000",
  "status": "completed",
  "cache_hit": false,
  "kind": "sfx",
  "provider": "audioldm2_local",
  "duration_ms": 2860,
  "sample_rate": 16000,
  "channels": 1,
  "loopable": false,
  "format": "ogg",
  "seed_used": 101,
  "latency_ms": 4820,
  "urls": {
    "asset": "/audio/aud_01J9X6A1B2C3",
    "meta": "/audio/aud_01J9X6A1B2C3?meta=true",
    "waveform": "/audio/aud_01J9X6A1B2C3?waveform=true"
  }
}
```

#### `POST /audio/music`
- **Request (`AudioMusicRequest` — `duration_sec` validated `10.0 <= d <= 20.0`):**
```json
{
  "prompt": "upbeat 16-bit fantasy village tavern loop, lute and flute, cheerful",
  "style_preset": "bgm_fantasy",
  "duration_sec": 15.0,
  "loopable": true,
  "crossfade_ms": 1500,
  "provider": "musicgen_small",
  "guidance_scale": 3.0,
  "seed": 777,
  "format": "ogg",
  "use_cache": true,
  "wait": false
}
```
- **Response `202 Accepted`:** `{"job_id": "job_01J9X6D9E111", "status": "queued", "estimated_sec": 14, "poll_url": "/jobs/job_01J9X6D9E111"}`.

#### `GET /audio/{id}` & `DELETE /audio/{id}`
- `GET /audio/{id}`: Returns `FileResponse` (`audio/ogg` or `audio/wav`, HTTP Range supported), `?waveform=true` for `assets/thumbnails/aud_{id}_wave.png`, and `?meta=true` for JSON metadata (same shape as `GET /image/{id}?meta=true` with `duration_ms`, `sample_rate`, `channels`, `loopable` populated):
```json
{
  "asset_id": "aud_01J9X6A1B2C3",
  "media_kind": "audio",
  "asset_kind": "music",
  "provider": "musicgen_small",
  "model": "facebook/musicgen-small",
  "prompt": "upbeat 16-bit fantasy village tavern loop, lute and flute, cheerful",
  "seed_used": 777,
  "format": "ogg",
  "file_bytes": 194520,
  "duration_ms": 15000,
  "sample_rate": 32000,
  "channels": 1,
  "loopable": true,
  "usage_count": 3,
  "created_at": "2026-11-25T10:15:00Z"
}
```
- Note: When `POST /audio/music` is called with `wait=true` and completes within `wait_timeout_sec`, it returns `200 OK` with the same completed envelope as `POST /audio/sfx` (`asset_id`, `job_id`, `status: "completed"`, `loopable: true`, `urls`).
- `DELETE /audio/{id}`: Deletes DB record, audio file, waveform PNG, and sidecar JSON; returns `{"deleted": true, "asset_id": "...", "freed_bytes": ...}`.

### 4.4. Jobs & System Control REST APIs (`/jobs/*`, `/system/*`)

#### `GET /jobs/{job_id}`
```json
{
  "job_id": "job_01J9X6D9E111",
  "batch_id": null,
  "media_kind": "audio",
  "provider": "musicgen_small",
  "status": "completed",
  "asset_id": "aud_01J9X6D9E999",
  "retry_count": 0,
  "latency_ms": 12450,
  "error_message": null,
  "created_at": "2026-11-25T10:14:48Z",
  "updated_at": "2026-11-25T10:15:00Z"
}
```

#### `GET /jobs/batch/{batch_id}`
```json
{
  "batch_id": "bat_01J9X5001",
  "media_kind": "image",
  "total": 2,
  "completed": 1,
  "running": 1,
  "queued": 0,
  "failed": 0,
  "jobs": [
    { "job_id": "job_01J9X5002", "status": "completed", "asset_id": "img_01J9X5010" },
    { "job_id": "job_01J9X5003", "status": "running", "asset_id": null }
  ]
}
```

#### `GET /system/health`
```json
{
  "status": "ok",
  "hardware_profile": "rx6600_8gb_windows",
  "active_gpu_provider": "sd_cpp_vulkan",
  "queue_depth": 0,
  "queue_max": 50,
  "idle_unload_ttl_sec": 120,
  "providers": [
    { "name": "sd_cpp_vulkan", "media_kind": "image", "loaded": true, "vram_estimate_mb": 2800 },
    { "name": "musicgen_small", "media_kind": "audio", "loaded": false, "vram_estimate_mb": 3000 }
  ]
}
```

#### `POST /system/unload`
Immediately terminates the active GPU subprocess (`sd.cpp` or PyTorch ROCm worker) to reclaim 100% VRAM.
```json
{
  "unloaded_provider": "musicgen_small",
  "active_gpu_provider": null,
  "status": "idle"
}
```

#### `POST /system/gc`
- **Request:** `{"max_cache_mb": 2048, "delete_orphans": true, "dry_run": false}`
- **Response `200 OK`:**
```json
{
  "dry_run": false,
  "evicted_cache_entries": 14,
  "removed_orphan_files": 2,
  "freed_bytes": 48234496
}
```

---

## PART 5 — Plugin Architecture, VRAMManager & JobScheduler Code

### 5.1. Provider Interfaces (`imeji/v2/plugins/base.py`)

```python
from __future__ import annotations

from abc import ABC, abstractmethod
from dataclasses import dataclass, field
from typing import Any, Literal


@dataclass(frozen=True)
class ProviderCapabilities:
    name: str
    media_kind: Literal["image", "audio"]
    runtime: Literal["vulkan_subprocess", "pytorch_subprocess", "cpu_inprocess", "mock"]
    supported_tasks: tuple[str, ...]
    vram_estimate_mb: int
    ram_estimate_mb: int
    uses_gpu: bool = True


@dataclass
class ImageRequest:
    prompt: str
    negative_prompt: str = ""
    width: int = 512           # Internal latent-safe generation width
    height: int = 512          # Internal latent-safe generation height
    model: str = "sd15_fp16"
    steps: int = 16
    cfg_scale: float = 7.0
    seed: int = -1
    extra: dict[str, Any] = field(default_factory=dict)


@dataclass
class ImageResult:
    image_bytes: bytes         # Raw PNG bytes from provider
    width: int
    height: int
    seed_used: int
    provider_meta: dict[str, Any] = field(default_factory=dict)


@dataclass
class AudioRequest:
    prompt: str
    negative_prompt: str = ""
    task: Literal["sfx", "music"] = "sfx"
    duration_sec: float = 3.0
    steps: int = 28
    guidance_scale: float = 3.0
    seed: int = -1
    extra: dict[str, Any] = field(default_factory=dict)


@dataclass
class AudioResult:
    wav_bytes: bytes           # Uncompressed PCM-16 WAV bytes
    sample_rate: int
    channels: int
    duration_ms: int
    seed_used: int
    provider_meta: dict[str, Any] = field(default_factory=dict)


class BaseProvider(ABC):
    @property
    @abstractmethod
    def capabilities(self) -> ProviderCapabilities: ...

    @property
    @abstractmethod
    def is_loaded(self) -> bool: ...

    @abstractmethod
    def load(self) -> None:
        """Start worker subprocess / load weights into VRAM."""

    @abstractmethod
    def unload(self) -> None:
        """Terminate worker subprocess or release weights -> 0 MB VRAM residual."""


class ImageProvider(BaseProvider):
    @abstractmethod
    def generate(self, req: ImageRequest) -> ImageResult: ...


class AudioProvider(BaseProvider):
    @abstractmethod
    def generate(self, req: AudioRequest) -> AudioResult: ...
```

### 5.2. Hot-Swappable Plugin Registry (`imeji/v2/plugins/registry.py`)

```python
from __future__ import annotations

import importlib.metadata
import importlib.util
from pathlib import Path
from typing import Callable

from .base import AudioProvider, BaseProvider, ImageProvider


class PluginRegistry:
    """Hot-swappable registry supporting built-ins, entry points, and drop-in files."""

    def __init__(self) -> None:
        self._image: dict[str, ImageProvider] = {}
        self._audio: dict[str, AudioProvider] = {}

    def register(self, provider: BaseProvider) -> None:
        cap = provider.capabilities
        if cap.media_kind == "image" and isinstance(provider, ImageProvider):
            self._image[cap.name] = provider
        elif cap.media_kind == "audio" and isinstance(provider, AudioProvider):
            self._audio[cap.name] = provider
        else:
            raise TypeError(f"Provider {cap.name} mismatched media_kind={cap.media_kind}")

    def unregister(self, name: str) -> None:
        prov = self._image.pop(name, None) or self._audio.pop(name, None)
        if prov is not None and prov.is_loaded:
            prov.unload()

    def discover_entry_points(self, group: str = "imeji.v2.providers") -> int:
        loaded = 0
        for ep in importlib.metadata.entry_points(group=group):
            factory: Callable[[], BaseProvider] = ep.load()
            self.register(factory())
            loaded += 1
        return loaded

    def discover_directory(self, plugins_dir: Path) -> int:
        if not plugins_dir.is_dir():
            return 0
        loaded = 0
        for py_file in sorted(plugins_dir.glob("*.py")):
            if py_file.name.startswith("_"):
                continue
            spec = importlib.util.spec_from_file_location(f"imeji_ext_{py_file.stem}", py_file)
            if spec and spec.loader:
                mod = importlib.util.module_from_spec(spec)
                spec.loader.exec_module(mod)
                if hasattr(mod, "register_plugins"):
                    mod.register_plugins(self)
                    loaded += 1
        return loaded

    def get_image(self, name: str) -> ImageProvider:
        if name not in self._image:
            raise KeyError(f"Unknown ImageProvider: {name}")
        return self._image[name]

    def get_audio(self, name: str) -> AudioProvider:
        if name not in self._audio:
            raise KeyError(f"Unknown AudioProvider: {name}")
        return self._audio[name]

    def list_all(self) -> list[dict[str, object]]:
        items = list(self._image.values()) + list(self._audio.values())
        return [
            {
                "name": p.capabilities.name,
                "media_kind": p.capabilities.media_kind,
                "runtime": p.capabilities.runtime,
                "loaded": p.is_loaded,
                "vram_estimate_mb": p.capabilities.vram_estimate_mb,
            }
            for p in items
        ]
```

### 5.3. VRAM Lifecycle Manager (`imeji/v2/core/vram_manager.py`)

Enforces **Strict Single-GPU Ownership** and **100% Subprocess Teardown** when switching between Vulkan (`sd.cpp`) and PyTorch ROCm Audio, plus **120s Idle Auto-Unload**:

```python
from __future__ import annotations

import gc
import threading
import time
from contextlib import contextmanager
from typing import Iterator

from ..plugins.base import BaseProvider


class VRAMManager:
    """Guarantees <= 1 GPU provider active at a time on RX 6600 8GB."""

    def __init__(self, idle_ttl_sec: int = 120, vram_budget_mb: int = 7400) -> None:
        self._lock = threading.RLock()
        self._active_gpu_provider: BaseProvider | None = None
        self._last_used_monotonic: float = 0.0
        self._idle_ttl_sec = idle_ttl_sec
        self._vram_budget_mb = vram_budget_mb
        self._stop_event = threading.Event()
        self._reaper = threading.Thread(target=self._reaper_loop, daemon=True, name="vram-reaper")

    def start(self) -> None:
        self._reaper.start()

    def stop(self) -> None:
        self._stop_event.set()
        self.unload_active()

    def unload_active(self) -> str | None:
        with self._lock:
            if self._active_gpu_provider is None:
                return None
            name = self._active_gpu_provider.capabilities.name
            try:
                self._active_gpu_provider.unload()
            finally:
                self._active_gpu_provider = None
                gc.collect()
            return name

    @contextmanager
    def acquire(self, provider: BaseProvider) -> Iterator[BaseProvider]:
        if not provider.capabilities.uses_gpu:
            # CPU-only providers (e.g., dsp_synth, mock) bypass GPU lock
            if not provider.is_loaded:
                provider.load()
            yield provider
            return

        with self._lock:
            if provider.capabilities.vram_estimate_mb > self._vram_budget_mb:
                raise MemoryError(
                    f"Provider {provider.capabilities.name} requires "
                    f"{provider.capabilities.vram_estimate_mb}MB > budget {self._vram_budget_mb}MB"
                )
            # Switching modality or provider -> full teardown of previous subprocess (0 MB VRAM residual)
            if self._active_gpu_provider is not None and self._active_gpu_provider is not provider:
                self.unload_active()

            if not provider.is_loaded:
                provider.load()
            self._active_gpu_provider = provider
            self._last_used_monotonic = time.monotonic()
            try:
                yield provider
            finally:
                self._last_used_monotonic = time.monotonic()

    def _reaper_loop(self) -> None:
        while not self._stop_event.wait(timeout=10.0):
            with self._lock:
                if self._active_gpu_provider is not None:
                    idle = time.monotonic() - self._last_used_monotonic
                    if idle >= self._idle_ttl_sec:
                        self.unload_active()
```

### 5.4. Bounded Persistent SQLite Job Scheduler (`imeji/v2/core/scheduler.py`)

- Hard queue limit: **`MAX_QUEUED_JOBS = 50`** (raises `QueueFullError` -> HTTP `429`).
- **Fast-path CPU routing:** Providers with `uses_gpu=False` (such as `dsp_synth` and CPU mocks) bypass the GPU queue entirely and run directly on `self._cpu_pool` (`< 30ms` latency even when MusicGen is busy).
- **Decoupled GPU -> CPU Pipeline:** GPU worker acquires `VRAMManager` only for raw generation, releases the GPU lock immediately, and dispatches heavy CPU post-processing (pixel-art quantization, `rembg`, LUFS normalization, OGG encoding, waveform rendering, atomic DB commit) to `self._cpu_pool`.
- **Crash Recovery (`start()`):** Scans `imeji_v2.db` on startup: marks interrupted `running` zombie jobs as `failed` (`"Interrupted by server restart"`) and re-enqueues pending `queued` jobs into the worker.
- **Leak-free `self._events`:** Waiters call `wait_for_job(job_id, timeout)` which cleans up completed events automatically (`_release_event`), plus periodic TTL sweep prevents dictionary growth on long-running daemons.
- **1 transient retry** on recoverable subprocess/I/O errors; permanent errors mark `failed` and unlink temporary files atomically.

```python
from __future__ import annotations

import concurrent.futures
import json
import queue
import threading
import time
from dataclasses import dataclass
from typing import Any, Callable


class QueueFullError(RuntimeError):
    pass


@dataclass
class ScheduledJob:
    job_id: str
    media_kind: str
    provider: str
    uses_gpu: bool
    payload: dict[str, Any]
    done_event: threading.Event


class JobScheduler:
    def __init__(
        self,
        db_factory: Callable[[], Any],
        generate_fn: Callable[[ScheduledJob], dict[str, Any]],
        postprocess_fn: Callable[[ScheduledJob, dict[str, Any]], str],
        max_queue_size: int = 50,
        cpu_workers: int = 2,
    ) -> None:
        self._db_factory = db_factory
        self._generate_fn = generate_fn
        self._postprocess_fn = postprocess_fn
        self._max_queue_size = max_queue_size
        self._q: queue.Queue[ScheduledJob] = queue.Queue(maxsize=max_queue_size)
        self._events_lock = threading.Lock()
        self._events: dict[str, tuple[threading.Event, float]] = {}
        self._cpu_pool = concurrent.futures.ThreadPoolExecutor(max_workers=cpu_workers)
        self._stop = threading.Event()
        self._gpu_thread = threading.Thread(target=self._gpu_loop, daemon=True, name="gpu-worker")

    def start(self) -> None:
        self._recover_unfinished_jobs()
        self._gpu_thread.start()

    def stop(self) -> None:
        self._stop.set()
        self._cpu_pool.shutdown(wait=False)

    def _recover_unfinished_jobs(self) -> None:
        conn = self._db_factory()
        try:
            conn.execute(
                """
                UPDATE jobs
                SET status = 'failed',
                    error_message = 'Interrupted by server restart',
                    updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                WHERE status = 'running'
                """
            )
            queued_rows = conn.execute(
                "SELECT job_id, media_kind, provider, request_json FROM jobs WHERE status = 'queued' ORDER BY created_at ASC"
            ).fetchall()
            conn.commit()
        finally:
            conn.close()
        for r in queued_rows:
            payload = json.loads(r["request_json"])
            ev = self._register_event(r["job_id"])
            job = ScheduledJob(
                job_id=r["job_id"],
                media_kind=r["media_kind"],
                provider=r["provider"],
                uses_gpu=bool(payload.get("_uses_gpu", True)),
                payload=payload,
                done_event=ev,
            )
            if job.uses_gpu:
                self._q.put_nowait(job)
            else:
                self._cpu_pool.submit(self._run_job, job)

    def _register_event(self, job_id: str) -> threading.Event:
        ev = threading.Event()
        with self._events_lock:
            now = time.monotonic()
            # Sweep expired finished events (>300s old) to prevent memory leaks
            stale = [jid for jid, (e, ts) in self._events.items() if e.is_set() and (now - ts) > 300]
            for jid in stale:
                self._events.pop(jid, None)
            self._events[job_id] = (ev, now)
        return ev

    def wait_for_job(self, job_id: str, timeout: float) -> bool:
        with self._events_lock:
            entry = self._events.get(job_id)
        if entry is None:
            return True
        done = entry[0].wait(timeout=timeout)
        if done:
            with self._events_lock:
                self._events.pop(job_id, None)
        return done

    def submit(
        self,
        job_id: str,
        media_kind: str,
        provider: str,
        payload: dict[str, Any],
        *,
        uses_gpu: bool = True,
        batch_id: str | None = None,
    ) -> threading.Event:
        if uses_gpu and self._q.qsize() >= self._max_queue_size:
            raise QueueFullError(f"Queue full ({self._max_queue_size})")
        ev = self._register_event(job_id)
        stored_payload = {**payload, "_uses_gpu": uses_gpu}
        job = ScheduledJob(
            job_id=job_id,
            media_kind=media_kind,
            provider=provider,
            uses_gpu=uses_gpu,
            payload=stored_payload,
            done_event=ev,
        )
        conn = self._db_factory()
        try:
            conn.execute(
                """
                INSERT INTO jobs (job_id, batch_id, media_kind, provider, status, request_json)
                VALUES (?, ?, ?, ?, 'queued', ?)
                """,
                (job_id, batch_id, media_kind, provider, json.dumps(stored_payload, ensure_ascii=False)),
            )
            conn.commit()
        finally:
            conn.close()

        if not uses_gpu:
            # 0-VRAM providers (e.g., dsp_synth) execute immediately on CPU pool
            self._cpu_pool.submit(self._run_job, job)
            return ev

        try:
            self._q.put_nowait(job)
        except queue.Full as exc:
            with self._events_lock:
                self._events.pop(job_id, None)
            self._update_job(job_id, status="cancelled", error_message="Queue full")
            raise QueueFullError(f"Queue full ({self._max_queue_size})") from exc
        return ev

    def _gpu_loop(self) -> None:
        while not self._stop.is_set():
            try:
                job = self._q.get(timeout=0.25)
            except queue.Empty:
                continue
            try:
                raw_artifact = self._run_generate_with_retry(job)
                if raw_artifact is not None:
                    # Release GPU worker immediately; offload post-processing & DB commit to CPU pool
                    self._cpu_pool.submit(self._finish_postprocess, job, raw_artifact)
            finally:
                self._q.task_done()

    def _run_job(self, job: ScheduledJob) -> None:
        raw_artifact = self._run_generate_with_retry(job)
        if raw_artifact is not None:
            self._finish_postprocess(job, raw_artifact)

    def _run_generate_with_retry(self, job: ScheduledJob) -> dict[str, Any] | None:
        attempts = 0
        last_err = ""
        while attempts < 2:  # Initial try + 1 transient retry
            attempts += 1
            self._update_job(job.job_id, status="running", retry_count=attempts - 1)
            try:
                return self._generate_fn(job)
            except (TimeoutError, ConnectionError, OSError) as exc:
                last_err = f"Transient error (attempt {attempts}): {exc}"
            except Exception as exc:
                last_err = str(exc)
                break
        self._update_job(job.job_id, status="failed", error_message=last_err)
        self._mark_event_done(job.job_id, job.done_event)
        return None

    def _finish_postprocess(self, job: ScheduledJob, raw_artifact: dict[str, Any]) -> None:
        try:
            asset_id = self._postprocess_fn(job, raw_artifact)
            self._update_job(job.job_id, status="completed", asset_id=asset_id)
        except Exception as exc:
            self._update_job(job.job_id, status="failed", error_message=str(exc))
        finally:
            self._mark_event_done(job.job_id, job.done_event)

    def _mark_event_done(self, job_id: str, ev: threading.Event) -> None:
        ev.set()
        with self._events_lock:
            if job_id in self._events:
                self._events[job_id] = (ev, time.monotonic())

    def _update_job(self, job_id: str, **fields: Any) -> None:
        allowed = {"status", "asset_id", "retry_count", "latency_ms", "error_message"}
        updates = {k: v for k, v in fields.items() if k in allowed}
        if not updates:
            return
        set_sql = ", ".join(f"{col} = ?" for col in updates)
        params = [*updates.values(), job_id]
        conn = self._db_factory()
        try:
            conn.execute(
                f"UPDATE jobs SET {set_sql}, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE job_id = ?",
                params,
            )
            conn.commit()
        finally:
            conn.close()
```

### 5.5. Persistent Vulkan `sd-server` Image Provider (`imeji/v2/plugins/image_sd_cpp.py`)

Runs `stable-diffusion.cpp`'s **`sd-server`** as a persistent local HTTP subprocess managed by `VRAMManager`:
- Model stays hot in RX 6600 VRAM across consecutive requests and `/image/batch` jobs -> achieves true **Warm latency (`1.5–2.4s`)**.
- Supports switching models cleanly (restarts `sd-server` with the requested checkpoint) and passes LoRA tags (`<lora:name:weight>`) using `--lora-model-dir`.
- Redirects `stderr`/`stdout` to a dedicated log file (`assets/metadata/sd_server.log`) to avoid pipe deadlocks.
- `unload()` terminates the subprocess (`SIGTERM` -> `SIGKILL`), freeing **100% VRAM** before PyTorch ROCm Audio starts or after `120s` idle TTL.
- Optional `mode="cli"` fallback (using `sd-cli` / `sd`) remains selectable via `imeji.yaml` (trade-off: always Cold latency).

```python
from __future__ import annotations

import base64
import json
import secrets
import subprocess
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import IO

from .base import ImageProvider, ImageRequest, ImageResult, ProviderCapabilities


class SDCppVulkanProvider(ImageProvider):
    """Persistent Vulkan sd-server subprocess managed by VRAMManager."""

    def __init__(
        self,
        server_binary: Path,
        models_dir: Path,
        model_map: dict[str, str],
        *,
        loras_dir: Path | None = None,
        log_path: Path | None = None,
        listen_port: int = 8188,
        startup_timeout_sec: float = 60.0,
        request_timeout_sec: float = 120.0,
    ) -> None:
        self._bin = server_binary
        self._models_dir = models_dir
        self._model_map = model_map
        self._loras_dir = loras_dir
        self._log_path = log_path
        self._port = listen_port
        self._startup_timeout = startup_timeout_sec
        self._request_timeout = request_timeout_sec
        self._proc: subprocess.Popen[bytes] | None = None
        self._log_fh: IO[bytes] | None = None
        self._loaded_model: str | None = None

    @property
    def capabilities(self) -> ProviderCapabilities:
        return ProviderCapabilities(
            name="sd_cpp_vulkan",
            media_kind="image",
            runtime="vulkan_subprocess",
            supported_tasks=("icon", "sprite", "pixel_art", "ui_illustration", "concept"),
            vram_estimate_mb=2800,
            ram_estimate_mb=1400,
            uses_gpu=True,
        )

    @property
    def is_loaded(self) -> bool:
        return self._proc is not None and self._proc.poll() is None

    def load(self, model_key: str = "sd15_fp16") -> None:
        if self.is_loaded and self._loaded_model == model_key:
            return
        if self.is_loaded:
            self.unload()
        if not self._bin.is_file():
            raise FileNotFoundError(f"sd-server binary not found: {self._bin}")
        model_file = self._models_dir / self._model_map[model_key]
        if not model_file.is_file():
            raise FileNotFoundError(f"Model weight not found: {model_file}")

        cmd = [
            str(self._bin),
            "--listen-ip", "127.0.0.1",
            "--listen-port", str(self._port),
            "-m", str(model_file),
        ]
        if self._loras_dir and self._loras_dir.is_dir():
            cmd.extend(["--lora-model-dir", str(self._loras_dir)])

        if self._log_path:
            self._log_path.parent.mkdir(parents=True, exist_ok=True)
            self._log_fh = self._log_path.open("ab")
            out_sink = self._log_fh
        else:
            out_sink = subprocess.DEVNULL

        self._proc = subprocess.Popen(cmd, stdout=out_sink, stderr=subprocess.STDOUT)
        self._loaded_model = model_key
        self._wait_ready()

    def _wait_ready(self) -> None:
        deadline = time.monotonic() + self._startup_timeout
        url = f"http://127.0.0.1:{self._port}/"
        while time.monotonic() < deadline:
            if self._proc is None or self._proc.poll() is not None:
                self.unload()
                raise RuntimeError("sd-server exited prematurely during startup.")
            try:
                with urllib.request.urlopen(url, timeout=1.5):
                    return
            except urllib.error.HTTPError:
                return  # HTTP server is accepting connections (even 404 on / means ready)
            except OSError:
                time.sleep(0.25)
        self.unload()
        raise TimeoutError(f"sd-server failed to start within {self._startup_timeout}s")

    def unload(self) -> None:
        proc = self._proc
        self._proc = None
        self._loaded_model = None
        if proc is not None and proc.poll() is None:
            try:
                proc.terminate()
                proc.wait(timeout=3.0)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=2.0)
        if self._log_fh is not None:
            try:
                self._log_fh.close()
            finally:
                self._log_fh = None

    def generate(self, req: ImageRequest) -> ImageResult:
        self.load(req.model)
        seed = req.seed if req.seed >= 0 else secrets.randbelow(2**31 - 1)
        prompt = req.prompt
        for lora in req.extra.get("loras") or []:
            prompt += f" <lora:{lora['name']}:{lora['weight']}>"
        body = json.dumps({
            "prompt": prompt,
            "negative_prompt": req.negative_prompt,
            "width": req.width,
            "height": req.height,
            "steps": req.steps,
            "cfg_scale": req.cfg_scale,
            "seed": seed,
            "n": 1,
            "response_format": "b64_json",
        }).encode("utf-8")
        http_req = urllib.request.Request(
            f"http://127.0.0.1:{self._port}/v1/images/generations",
            data=body,
            method="POST",
            headers={"Content-Type": "application/json"},
        )
        try:
            with urllib.request.urlopen(http_req, timeout=self._request_timeout) as resp:
                data = json.loads(resp.read().decode("utf-8"))
        except (TimeoutError, urllib.error.URLError, OSError) as exc:
            self.unload()  # Reset hung Vulkan server before retry
            raise TimeoutError(f"sd-server request failed: {exc}") from exc

        b64_png = data["data"][0]["b64_json"]
        return ImageResult(
            image_bytes=base64.b64decode(b64_png),
            width=req.width,
            height=req.height,
            seed_used=seed,
            provider_meta={"backend": "sd-server-vulkan", "model": req.model},
        )
```

### 5.6. Deadlock-Free Isolated PyTorch ROCm Audio Worker (`imeji/v2/plugins/audio_musicgen.py`)

Fixes all 3 IPC failure modes:
1. **No `stderr` pipe deadlock:** Redirects `stderr` directly to `assets/metadata/audio_worker.log` (never an unread `subprocess.PIPE`).
2. **Hard IPC timeout:** Reads `stdout` via a dedicated daemon reader thread pushing lines into `queue.Queue`, allowing cross-platform `queue.get(timeout=...)` on both Linux & Windows. On timeout (ROCm GPU hang), kills the worker immediately and raises `TimeoutError`.
3. **Zero Base64 bloat:** Worker writes PCM-16 WAV directly to a temp file (prefers `/dev/shm` on Linux when writable, else system temp) and returns `{"wav_path": "...", "sample_rate": ..., "channels": ..., "duration_ms": ...}` over JSON-RPC. Proxy reads bytes and unlinks temp file atomically in `finally`.
4. **Memory & MIOpen hardening inside `audio_worker.py`:** Enforces `low_cpu_mem_usage=True`, `torch_dtype=torch.float16`, persistent `MIOPEN_USER_DB_PATH`, and strict duration caps (`MusicGen`: `max_new_tokens = min(int(round(duration_sec * 50)), 1200)`; `AudioLDM2`: `audio_length_in_s = min(duration_sec, 10.0)`).

```python
from __future__ import annotations

import json
import os
import queue
import secrets
import subprocess
import threading
from pathlib import Path
from typing import IO

from .base import AudioProvider, AudioRequest, AudioResult, ProviderCapabilities


class IsolatedAudioWorkerProxy(AudioProvider):
    """Deadlock-free ROCm venv subprocess proxy with hard IPC timeout & temp-file transfer."""

    def __init__(
        self,
        python_exe: Path,
        worker_script: Path,
        model_id: str,
        cap: ProviderCapabilities,
        *,
        log_path: Path | None = None,
        miopen_cache_dir: Path | None = None,
        startup_timeout_sec: float = 120.0,
        request_timeout_sec: float = 180.0,
    ) -> None:
        self._python = python_exe
        self._script = worker_script
        self._model_id = model_id
        self._cap = cap
        self._log_path = log_path
        self._miopen_cache_dir = miopen_cache_dir
        self._startup_timeout = startup_timeout_sec
        self._request_timeout = request_timeout_sec
        self._proc: subprocess.Popen[str] | None = None
        self._stderr_fh: IO[str] | None = None
        self._stdout_q: queue.Queue[str | None] = queue.Queue()
        self._reader_thread: threading.Thread | None = None

    @property
    def capabilities(self) -> ProviderCapabilities:
        return self._cap

    @property
    def is_loaded(self) -> bool:
        return self._proc is not None and self._proc.poll() is None

    def _stdout_reader(self, pipe: IO[str], target_q: queue.Queue[str | None]) -> None:
        try:
            for line in pipe:
                target_q.put(line)
        finally:
            target_q.put(None)

    def _readline_timeout(self, timeout_sec: float) -> str:
        try:
            line = self._stdout_q.get(timeout=timeout_sec)
        except queue.Empty as exc:
            self.unload()
            raise TimeoutError(f"Audio worker IPC timed out after {timeout_sec}s") from exc
        if line is None:
            self.unload()
            raise ConnectionError("Audio worker closed stdout unexpectedly.")
        return line

    def load(self) -> None:
        if self.is_loaded:
            return
        env = {**os.environ, "HSA_OVERRIDE_GFX_VERSION": "10.3.0"}
        if self._miopen_cache_dir:
            self._miopen_cache_dir.mkdir(parents=True, exist_ok=True)
            env["MIOPEN_USER_DB_PATH"] = str(self._miopen_cache_dir)

        if self._log_path:
            self._log_path.parent.mkdir(parents=True, exist_ok=True)
            self._stderr_fh = self._log_path.open("a", encoding="utf-8")
            err_sink = self._stderr_fh
        else:
            err_sink = subprocess.DEVNULL

        self._stdout_q = queue.Queue()
        self._proc = subprocess.Popen(
            [str(self._python), str(self._script), "--model", self._model_id],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=err_sink,
            text=True,
            env=env,
            bufsize=1,
        )
        assert self._proc.stdout is not None
        self._reader_thread = threading.Thread(
            target=self._stdout_reader,
            args=(self._proc.stdout, self._stdout_q),
            daemon=True,
        )
        self._reader_thread.start()

        ready_line = self._readline_timeout(self._startup_timeout)
        msg = json.loads(ready_line)
        if msg.get("status") != "ready":
            self.unload()
            raise RuntimeError(f"Audio worker handshake failed: {msg}")

    def generate(self, req: AudioRequest) -> AudioResult:
        if not self.is_loaded:
            self.load()
        assert self._proc is not None and self._proc.stdin is not None
        seed = req.seed if req.seed >= 0 else secrets.randbelow(2**31 - 1)
        rpc_req = {
            "prompt": req.prompt,
            "negative_prompt": req.negative_prompt,
            "task": req.task,
            "duration_sec": req.duration_sec,
            "steps": req.steps,
            "guidance_scale": req.guidance_scale,
            "seed": seed,
        }
        self._proc.stdin.write(json.dumps(rpc_req, ensure_ascii=False) + "\n")
        self._proc.stdin.flush()

        resp_line = self._readline_timeout(self._request_timeout)
        resp = json.loads(resp_line)
        if "error" in resp:
            raise RuntimeError(f"Audio worker error: {resp['error']}")

        wav_path = Path(resp["wav_path"])
        try:
            wav_bytes = wav_path.read_bytes()
        finally:
            wav_path.unlink(missing_ok=True)

        return AudioResult(
            wav_bytes=wav_bytes,
            sample_rate=int(resp["sample_rate"]),
            channels=int(resp["channels"]),
            duration_ms=int(resp["duration_ms"]),
            seed_used=seed,
            provider_meta={"model_id": self._model_id, "runtime": "pytorch_subprocess"},
        )

    def unload(self) -> None:
        proc = self._proc
        self._proc = None
        if proc is not None and proc.poll() is None:
            try:
                proc.terminate()
                proc.wait(timeout=3.0)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=2.0)
        if self._stderr_fh is not None:
            try:
                self._stderr_fh.close()
            finally:
                self._stderr_fh = None
```

### 5.7. Equal-Power Seamless Loop Crossfade (`imeji/v2/core/audio_dsp.py`)

```python
import numpy as np


def make_seamless_loop(samples: np.ndarray, sample_rate: int, crossfade_ms: int = 1500) -> np.ndarray:
    """
    Create a click-free loop of length (len(samples) - fade_samples).
    Input must be float32 array of shape (N,) or (N, C) generated with +crossfade_ms padding.
    """
    fade_n = int(sample_rate * crossfade_ms / 1000)
    if fade_n <= 0 or samples.shape[0] <= fade_n * 2:
        return samples

    body = samples[:-fade_n].copy()
    tail = samples[-fade_n:]

    # Equal-power curve: sin^2(t) + cos^2(t) == 1.0 -> constant perceived loudness across seam
    t = np.linspace(0.0, np.pi / 2.0, fade_n, dtype=np.float32)
    fade_in = np.sin(t)
    fade_out = np.cos(t)
    if samples.ndim == 2:
        fade_in = fade_in[:, None]
        fade_out = fade_out[:, None]

    body[:fade_n] = body[:fade_n] * fade_in + tail * fade_out
    return np.clip(body, -1.0, 1.0)
```

---

## PART 6 — Storage Design, SQLite DDL v2 & `imeji.yaml`

### 6.1. Local Storage Layout & Lifecycle

```text
assets/
├── images/                  # Immutable final images: {asset_id}.{png|webp} (deduplicated via assets.exact_hash)
├── audio/                   # Immutable final audio:  {asset_id}.{ogg|wav} (deduplicated via assets.exact_hash)
├── cache/                   # Raw pre-postprocess intermediate blobs ONLY ({sha256[:2]}/{sha256}.bin)
│                            # (e.g., raw 512x512 PNG before downscale/palette or raw un-looped WAV)
│                            # Never duplicates final assets/; bounded by cache_max_mb LRU GC
├── metadata/
│   ├── imeji_v2.db          # SQLite WAL database (strictly separate from v1 imeji.db)
│   ├── sd_server.log        # Vulkan sd-server subprocess log (avoids stderr pipe deadlock)
│   ├── audio_worker.log     # ROCm PyTorch worker log (avoids stderr pipe deadlock)
│   └── items/
│       └── {asset_id}.json  # Portable JSON sidecar for game engines / backups
└── thumbnails/
    ├── img_{asset_id}_thumb.webp
    └── aud_{asset_id}_wave.png
```

**Asset Lifecycle:**
```text
Request -> [Exact Hash / Semantic Cache]
             |-- HIT  --> Bump usage_count & last_used_at -> 200 OK (<5ms)
             '-- MISS --> Enqueue Job (max 50) -> Acquire GPU Lock (Teardown other runtime)
                          -> Run Provider -> CPU Postprocess -> Atomic temp->rename write
                          -> Commit SQLite + Sidecar JSON + Embedding -> 200 OK
                          -> [Cleanup: DELETE /{id} or /system/gc LRU/TTL/Orphan sweep]
```

### 6.2. Complete SQLite DDL v2 (`assets/metadata/imeji_v2.db`)

```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;

CREATE TABLE IF NOT EXISTS assets (
    asset_id         TEXT PRIMARY KEY,
    media_kind       TEXT NOT NULL CHECK (media_kind IN ('image', 'audio')),
    asset_kind       TEXT NOT NULL,          -- icon, sprite, pixel_art, ui_illustration, concept, sfx, music
    exact_hash       TEXT NOT NULL UNIQUE,
    provider         TEXT NOT NULL,
    model            TEXT NOT NULL,
    style_preset     TEXT,
    prompt           TEXT NOT NULL,
    negative_prompt  TEXT,
    seed_used        INTEGER NOT NULL,
    file_relpath     TEXT NOT NULL,
    thumb_relpath    TEXT,
    sidecar_relpath  TEXT,
    mime_type        TEXT NOT NULL,
    format           TEXT NOT NULL,          -- png, webp, wav, ogg
    file_bytes       INTEGER NOT NULL DEFAULT 0,
    width            INTEGER DEFAULT 0,      -- image only
    height           INTEGER DEFAULT 0,      -- image only
    duration_ms      INTEGER DEFAULT 0,      -- audio only
    sample_rate      INTEGER DEFAULT 0,      -- audio only
    channels         INTEGER DEFAULT 0,      -- audio only
    loopable         INTEGER NOT NULL DEFAULT 0 CHECK (loopable IN (0, 1)),
    pinned           INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
    meta_json        TEXT,
    usage_count      INTEGER NOT NULL DEFAULT 1,
    last_used_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    created_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_v2_assets_kind_lru ON assets(media_kind, pinned, last_used_at);
CREATE INDEX IF NOT EXISTS idx_v2_assets_provider ON assets(provider, model);

CREATE TABLE IF NOT EXISTS asset_tags (
    asset_id TEXT NOT NULL REFERENCES assets(asset_id) ON DELETE CASCADE,
    tag      TEXT NOT NULL,
    PRIMARY KEY (asset_id, tag)
);
CREATE INDEX IF NOT EXISTS idx_v2_tags ON asset_tags(tag);

CREATE TABLE IF NOT EXISTS batch_jobs (
    batch_id     TEXT PRIMARY KEY,
    media_kind   TEXT NOT NULL CHECK (media_kind IN ('image', 'audio')),
    total_items  INTEGER NOT NULL,
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE TABLE IF NOT EXISTS jobs (
    job_id        TEXT PRIMARY KEY,
    batch_id      TEXT REFERENCES batch_jobs(batch_id) ON DELETE SET NULL,
    media_kind    TEXT NOT NULL CHECK (media_kind IN ('image', 'audio')),
    provider      TEXT NOT NULL,
    status        TEXT NOT NULL DEFAULT 'queued' CHECK (status IN (
                      'queued', 'running', 'completed', 'failed', 'cancelled'
                  )),
    request_json  TEXT NOT NULL,
    asset_id      TEXT REFERENCES assets(asset_id) ON DELETE SET NULL,
    retry_count   INTEGER NOT NULL DEFAULT 0,
    latency_ms    INTEGER DEFAULT 0,
    error_message TEXT,
    created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
CREATE INDEX IF NOT EXISTS idx_v2_jobs_status ON jobs(status, created_at);
CREATE INDEX IF NOT EXISTS idx_v2_jobs_batch  ON jobs(batch_id) WHERE batch_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS semantic_embeddings (
    asset_id       TEXT PRIMARY KEY REFERENCES assets(asset_id) ON DELETE CASCADE,
    media_kind     TEXT NOT NULL,
    style_preset   TEXT,
    source_text    TEXT NOT NULL,
    model_name     TEXT NOT NULL DEFAULT 'local:char_ngram_256',
    dims           INTEGER NOT NULL DEFAULT 256,
    embedding_blob BLOB NOT NULL,
    l2_norm        REAL NOT NULL CHECK (l2_norm > 0.0)
);
CREATE INDEX IF NOT EXISTS idx_v2_emb_kind ON semantic_embeddings(media_kind, style_preset);

CREATE TABLE IF NOT EXISTS cache_entries (
    cache_key    TEXT PRIMARY KEY,
    relpath      TEXT NOT NULL,
    size_bytes   INTEGER NOT NULL,
    last_hit_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
```

### 6.3. Master Configuration (`config/imeji.yaml`)

```yaml
server:
  host: "127.0.0.1"
  port: 8002
  uvicorn_workers: 1         # HARD REQUIREMENT: >1 worker breaks in-process VRAMManager & JobScheduler
  mount_in_v1: false         # Opt-in only; keeps imeji/server.py untouched by default

hardware:
  profile: "rx6600_8gb_windows"
  vram_budget_mb: 7400
  ram_soft_limit_mb: 12000
  idle_unload_ttl_sec: 120
  audio_device: "auto"       # Windows: directml -> cpu (Linux: cuda/rocm -> cpu)

scheduler:
  max_queue_size: 50
  gpu_workers: 1
  cpu_postprocess_workers: 2
  transient_retries: 1

storage:
  assets_root: "assets"
  db_path: "assets/metadata/imeji_v2.db"
  cache_max_mb: 2048
  cache_raw_intermediates: false
  semantic_reuse_default: false
  semantic_threshold: 0.90

providers:
  default_image: "sd_cpp_vulkan"
  default_sfx: "audioldm2_local"
  default_music: "musicgen_small"
  sd_cpp_vulkan:
    mode: "server"           # "server" (persistent sd-server.exe, warm 1.8-2.8s) or "cli" (sd-cli.exe)
    server_binary: "tools/sd_cpp/sd-server.exe"
    cli_binary: "tools/sd_cpp/sd-cli.exe"
    listen_port: 8188
    models_dir: "models/image"
    loras_dir: "models/loras"
    models:
      sd15_fp16: "v1-5-pruned-emaonly-fp16.safetensors"
      sdxl_turbo: "sdxl_turbo_q8_0.gguf"
      flux_schnell_q4: "flux1-schnell-q4_k_s.gguf"
    model_vram_mb:
      sd15_fp16: 2600
      sdxl_turbo: 6400
      flux_schnell_q4: 7200
  audio_local:
    python_exe: ".venv-audio/Scripts/python.exe"
    hf_cache_dir: "models/audio"
    musicgen_model: "facebook/musicgen-small"
    audioldm2_model: "cvssp/audioldm2"
    musicgen_max_tokens: 1200
    audioldm2_max_sec: 10.0
    low_cpu_mem_usage: true
```

---

## PART 7 — Performance Targets & Windows RX 6600 Operations Guide

### 7.1. Realistic Benchmarks (RX 6600 8GB / i5-11400F / 16GB RAM / Windows 10/11)

| Benchmark Target | Runtime & Pipeline (Windows Primary) | Latency (Warm) | Latency (Cold / Modality Switch) | Peak VRAM | Peak System RAM |
| --- | --- | ---: | ---: | ---: | ---: |
| **128x128 Image** | `sd-server.exe` Vulkan — SD 1.5 FP16 (`384x384`, 16 steps -> Nearest/Lanczos `128x128`) | **1.8 – 2.8s**<br>*(0.9 – 1.5s w/ LCM)* | **3.5 – 5.2s** | **2.0 – 2.6 GB** | **1.0 – 1.5 GB** |
| **256x256 Image** | `sd-server.exe` Vulkan — SD 1.5 FP16 (`512x512`, 18 steps -> `256x256`) | **3.0 – 4.5s**<br>*(1.3 – 2.0s w/ LCM)* | **4.8 – 6.8s** | **2.2 – 2.8 GB** | **1.1 – 1.6 GB** |
| **3-second SFX** | PyTorch `torch-directml` (RX 6600) — AudioLDM2 FP16 (28 steps) *(CPU fallback: ~18–28s)* | **6.5 – 11.0s** | **13.0 – 19.0s** | **4.8 – 6.0 GB** | **5.0 – 6.8 GB** |
| **UI Click (0.3s)** | Built-in `dsp_synth` (Windows CPU NumPy) | **< 0.03s** | **< 0.03s** | **0 MB** | **< 20 MB** |
| **10-second Music Loop** | PyTorch `torch-directml` — MusicGen Small (`11.5s` gen + `1.5s` crossfade) *(CPU fallback: ~22–35s)* | **11.0 – 18.0s** | **16.0 – 24.0s** | **2.8 – 3.6 GB** | **3.8 – 5.0 GB** |
| **20-second Music Loop** | PyTorch `torch-directml` — MusicGen Small (`21.5s` gen + `1.5s` crossfade) *(CPU fallback: ~45–70s)* | **22.0 – 35.0s** | **27.0 – 41.0s** | **3.0 – 3.9 GB** | **4.2 – 5.5 GB** |
| **Idle Engine** | FastAPI + SQLite + All GPU workers unloaded | **< 5ms** (cache hit) | — | **0 MB** | **160 – 280 MB** |

> **Note on Windows DirectML vs Linux ROCm:** Vulkan (`sd-server.exe`) performs near-identically on Windows and Linux (~10% difference). For PyTorch Audio, Windows `torch-directml` is ~1.5x–1.8x slower than Linux ROCm but runs natively on Windows 10/11 without dual-booting or WSL2. Automatic fallback to `i5-11400F` CPU ensures Audio never crashes if a specific op is unsupported on DirectML.

### 7.2. Windows 10/11 RX 6600 Installation & Operations Guide

#### Step 1 — Install Vulkan `stable-diffusion.cpp` Prebuilt Windows Binary
1. Ensure latest **AMD Software: Adrenalin Edition** driver is installed (includes Vulkan runtime for RX 6600).
2. Download the official Windows Vulkan release zip (`sd-master-...-bin-win-vulkan-x64.zip`) from `https://github.com/leejet/stable-diffusion.cpp/releases` and extract `sd-server.exe` + `sd-cli.exe` into `d:\AI\IMEJI\tools\sd_cpp\`.
3. Place SD 1.5 FP16 (`v1-5-pruned-emaonly-fp16.safetensors`) in `d:\AI\IMEJI\models\image\` and optional LoRAs in `d:\AI\IMEJI\models\loras\`.

#### Step 2 — Create Isolated Audio Venv (Windows DirectML + CPU Fallback)
```powershell
# Run deploy\setup_windows_rx6600.ps1 or manually:
python -m venv d:\AI\IMEJI\.venv-audio
d:\AI\IMEJI\.venv-audio\Scripts\pip.exe install --upgrade pip
d:\AI\IMEJI\.venv-audio\Scripts\pip.exe install torch-directml transformers diffusers accelerate soundfile scipy numpy pyloudnorm

# Verify DirectML sees RX 6600:
d:\AI\IMEJI\.venv-audio\Scripts\python.exe -c "import torch_directml; print(torch_directml.device_name(0))"
```

#### Step 3 — Run IMEJI v2 on Windows (Foreground or Silent Background)
```powershell
# Foreground (PowerShell, enforces WEB_CONCURRENCY=1):
.\deploy\run_imeji_v2.ps1

# Background daemon (same convention as v1 imeji_bg.vbs):
wscript.exe .\deploy\imeji_v2_bg.vbs
```

#### Step 4 — Windows Benchmark & Teardown Verification
```powershell
.\deploy\benchmark_windows_rx6600.ps1
```

---

## PART 8 — MVP Roadmap, PR Breakdown & Test Matrix

### 8.1. Practical Sprint & PR Breakdown

| Sprint / PR | Scope & Deliverables | Acceptance Criteria |
| --- | --- | --- |
| **Sprint 1 — PR-01:** Core, Config & DB v2 | `imeji/v2/config/`, `imeji/v2/storage/db.py`, `asset_store.py`, `cache_manager.py`, `config/imeji.yaml` | `imeji_v2.db` initializes in WAL mode; exact + semantic cache hit returns `< 5ms`; v1 `imeji.db` untouched. |
| **Sprint 1 — PR-02:** Plugin System, VRAMManager & JobScheduler | `plugins/base.py`, `registry.py`, `mock_providers.py`, `core/vram_manager.py`, `core/scheduler.py` | Single-GPU lock verified under concurrent load; queue > 50 raises `QueueFullError` (429); idle TTL unloads cleanly; 1 transient retry works. |
| **Sprint 2 — PR-03:** Image Service & `/image/*` APIs | `core/image_service.py`, `plugins/image_sd_cpp.py`, `api/router_image.py` | `POST /image/generate`, `/image/batch`, `GET/DELETE /image/{id}` pass with Mock + real `128x128`/`256x256` Nearest/Lanczos/palette/thumbnail post-processing. |
| **Sprint 2 — PR-04:** Audio DSP, SFX/Music Service & `/audio/*` APIs | `core/audio_dsp.py`, `core/audio_service.py`, `plugins/audio_dsp_provider.py`, `audio_worker.py`, `audio_musicgen.py`, `audio_audioldm2.py`, `api/router_audio.py` | Seamless crossfade loop passes seam continuity test; `dsp_synth` generates UI click in `< 50ms` (0 VRAM); `/audio/sfx`, `/audio/music`, `GET/DELETE /audio/{id}` pass. |
| **Sprint 3 — PR-05:** System APIs, GC & Windows Deploy Pack | `api/router_system.py`, `api/app.py`, `deploy/*.ps1`, `deploy/imeji_v2_bg.vbs` | `/system/health`, `/system/unload`, `/system/gc` operational; existing v1 `tests/` remain 100% green. |
| **Sprint 3 — PR-06:** Windows RX 6600 Hardware Smoke & Benchmark | Run `deploy/benchmark_windows_rx6600.ps1` on Windows RX 6600 with `sd-server.exe` + `.venv-audio` | All benchmarks meet Part 7.1 latency/VRAM targets; Image <-> Audio modality switch completes with 0 OOM errors across alternating runs. |

### 8.2. Test Matrix (Windows Dev CI vs Windows RX 6600 Real Hardware)

| Test Category | Windows Dev CI (No GPU Weights) | Windows RX 6600 Real Hardware | Verification Tool |
| --- | --- | --- | --- |
| Unit: Cache, DDL v2, Sidecars, GC | **Run (Mandatory)** | **Run** | `python -m pytest tests/v2/test_storage.py` |
| Unit: VRAMManager Lock, Modality Teardown, 120s TTL | **Run (Mock clock/providers)** | **Run** | `python -m pytest tests/v2/test_vram_and_scheduler.py` |
| Unit: Queue Limit (`>50 -> 429`), Retry & Crash Recovery | **Run (Mandatory)** | **Run** | `python -m pytest tests/v2/test_vram_and_scheduler.py` |
| Unit: Image `128/256` Pixel-Art/Icon Postprocess & Audio Crossfade/LUFS | **Run (Mandatory)** | **Run** | `python -m pytest tests/v2/test_postprocess.py` |
| Unit: `sd-server` OpenAI+ExtraArgs Payload, Audio IPC Timeout & Presets | **Run (Fake HTTP & Subprocess)** | **Run** | `python -m pytest tests/v2/test_providers_and_edges.py` |
| Integration: All 8 Image/Audio Endpoints + `/jobs/*` + `/system/*` | **Run (Mock + `dsp_synth`)** | **Run** | `python -m pytest tests/v2/test_api_v2.py` |
| Regression: Existing IMEJI v1 Test Suite | **Run (Mandatory)** | **Run** | `python -m pytest tests/` |
| Hardware Smoke: `sd-server.exe` Vulkan + `.venv-audio` DirectML/CPU | Skip when weights absent | **Run (Mandatory)** | `.\deploy\benchmark_windows_rx6600.ps1` |
