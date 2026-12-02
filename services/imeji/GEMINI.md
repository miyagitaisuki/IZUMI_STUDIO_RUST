# IMEJI — Project Rules & Architecture Guide

> **"Sinh 1 lần – Dùng mọi nơi – Không lố credit"**

## 1. Quy tắc Ngân sách & Phạm vi (`izumi`-only)
- **Hard Cap tháng:** `258,491 VNĐ` trong `imeji.db`. Hiện tại **100% hạn mức dành riêng cho asset Izumi** (`izumi = 258,491 VNĐ`, `illustrations = 0 VNĐ`, `experimental = 0 VNĐ`).
- **Không dùng quỹ ảnh `imeji` cho QBank** (`plan_qbank_batch` tự động trả `blocked_izumi_only` khi `illustrations = 0`).
- **Ưu tiên Resolve `0 VNĐ` trước:** `concept_aliases -> exact_hash -> smart_crop (16:9 -> 1:1/4:3) -> semantic_cache` (`local:char_ngram_256` trong `semantic_embeddings`).
- **Batch API mặc định (`-50%`):** dùng `gemini-3-pro-image` (`batch_pro`, `1,750 VNĐ`) cho Izumi, `gemini-2.5-flash-image` (`batch_flash`, `450 VNĐ`) cho batch nhanh (lưu ý: `batch_flash_31` hiện chưa mở trong CHECK constraint của `imeji.db`). Luôn giữ `dry_run=True` khi lập kế hoạch.

## 2. Cấu trúc Asset & Kết nối OpenCut
- **Quy tắc tự động nối OpenCut (BẮT BUỘC):** Từ giờ về sau, ngay khi tạo xong bất kỳ bộ asset mới nào (character outfits `1432x2000`, chibi avatars, layers, scenes...), **phải tự động kiểm tra và tạo Junction nối sang `D:\AI\OPENCUT\apps\intro\public\`** (không cần đợi nhắc) và xác minh đường dẫn truy cập hoạt động.
- **Character Outfits (`izumi`, `fumi`, `hana` — `assets/characters/{char}/outfits/`):** `1432x2000` PNG + WebP, style preset `izumi_chibi_v2` (3.5-head-tall, `foot_y = 1980`), tách nền `chroma_green` + tỉa viền trắng kẽ tóc, nối sang `D:\AI\OPENCUT\apps\intro\public\{char}-vn` (`izumi-vn`, `fumi-vn`, `hana-vn`).
- **Chibi Dialogue Characters (`fumi`, `hana`):** Style preset `chibi_dialogue_v1` (`styles/chibi_dialogue_v1.json`, chibi 2 đầu `1024x1024` RGBA tách nền `chroma_green`), style ref `raw/references/chibi_dialogue_style_ref.jpg` + character refs từ `D:\AI\OPENCUT\apps\intro\public\avatars\chars\{fumi,hana}.png`, dùng chung bucket `izumi`. Bộ PNG + `avatar.json` chuẩn OpenCut lưu tại `assets/characters/{fumi,hana}/chibi/` (`neutral_smile`, `thinking`, `surprised`, `happy_cheer`), nối sang `D:\AI\OPENCUT\apps\intro\public\avatars\{fumi,hana}` bằng Junction.
- **Izumi 5-Layer Lip-Sync Rig (`assets/characters/izumi/layers/slots.json` v2.0.0):**
  - `layer_order`: `body -> outfit -> eyes -> eyebrows -> mouth` (`18` body bases + `4` eyes + `4` eyebrows + `6` mouth visemes `closed/a/i/u/e/o` khớp `textts`).
  - Endpoint ghép động: `GET /v1/characters/izumi/compose?body=...&outfit=...&eyes=...&eyebrows=...&mouth=...`.
- **Google Flow Scenes (`assets/scenes/{intro,outro,background}/`):**
  - Nhập `0 VNĐ` (video `.mp4/.webm` qua `ffprobe/ffmpeg` trích thumbnail `.webp` + ảnh `.png/.webp` + tự giải nén `.zip`) từ `raw/google_flow/`.
  - Nối sang `D:\AI\OPENCUT\apps\intro\public\scenes`.

## 3. Giao tiếp chuẩn (REST / MCP / PTC / CLI)
- **REST & Web UI (`port 8001`):** chạy ngầm qua `dist/imeji.exe` + `imeji_bg.vbs` (`config.py` tự nạp `.env`).
- **PTC (`imeji/ptc_client.py`):** `ImejiClient` (`budget_status`, `search`, `izumi_catalog`, `resolve_scenes`, `estimate`, `queue_batch`, `submit_batch`, `collect_batch`, `import_flow`, `validate_izumi_layers`, `system_status`, `sd_status`, `sd_start`, `sd_stop`, `sd_generate`).
- **MCP (`imeji/mcp_server.py`):** 13 tools đồng bộ với REST & PTC (`imeji_search_assets`, `imeji_get_izumi_catalog`, `imeji_budget_status`, `imeji_estimate_cost`, `imeji_queue_batch`, `imeji_generate_now`, `imeji_plan_izumi_sheet`, `imeji_collect_batch`, `imeji_import_flow`, `imeji_validate_izumi_layers`, `imeji_system_status`, `imeji_sd_control`, `imeji_sd_generate`).
- **Local Stable Diffusion (`imeji/sd_local.py` — `0 VNĐ`):** Dùng `D:\StableDiffusion\stable-diffusion-webui-directml` với style `irasutoya_sd15_v1` (`meinamix_v12Final.safetensors` + `<lora:Irasutoya:0.8>`), nối Junction sang `D:\AI\OPENCUT\apps\intro\public\illustrations`. Chỉ bật khi người dùng xác nhận (`sd_start`) và tự động tắt (`sd_stop`) ngay sau khi sinh xong để giải phóng VRAM/RAM.
