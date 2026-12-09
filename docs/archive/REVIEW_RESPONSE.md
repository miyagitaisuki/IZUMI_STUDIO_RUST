# Phản Hồi Đánh Giá Kiến Trúc — OpenCut IMEJI

> **Tài liệu đối chiếu:** Phản hồi cho bản đánh giá kiến trúc (`7.8/10`, ngày 2026-11-24) dựa trên [REPO_OVERVIEW_FOR_REVIEW.md](REPO_OVERVIEW_FOR_REVIEW.md).  
> **Nguyên tắc phản hồi:** Tiếp thu và xử lý dứt điểm các điểm nghẽn có giá trị thực chiến ngay; phân tách rõ các hạng mục lùi theo kỷ luật **4 Cổng (`ROADMAP.md`)** và các đề xuất không phù hợp với bối cảnh vận hành local hiện tại.

---

## 1. Những gì đã tiếp thu và sửa xong ngay

Toàn bộ các lỗi tích hợp lõi và nợ kỹ thuật ưu tiên cao đã được xử lý và kiểm chứng bằng test tự động:

| Hạng mục | Nội dung đã triển khai | File chính |
|---|---|---|
| **QC phát âm tầng Kana (`faster-whisper` + CER)** | Thay thế luồng `lesson.ts words` (Whisper cũ) bằng `faster-whisper` (`int8` cho CPU/Windows) + chuẩn hóa Katakana qua `SudachiPy`/`fugashi` để chấm CER (`kana_cer`, ngưỡng `0.25`, homograph `0.10`), bỏ qua cue rỗng; `opencut_ptc.py:apply_visuals()` gọi thẳng `pron_data(..., transcribe=True)`; `opencut env` bắt buộc kiểm tra `faster-whisper`. | `scripts/lesson_qc.py`, `scripts/opencut_ptc.py`, `apps/cli/src/env.rs` |
| **Gộp SQLite DB thành `workspace/opencut.db`** | Hợp nhất `jobs.db`, `factory_state.sqlite` và `weekly_plans.json` vào một DB duy nhất (WAL, `busy_timeout=5000`, `foreign_keys=ON`), quản lý schema bằng SQL migration `001_init.sql`; tự động backup `.bak` và migrate 1 lần qua marker `legacy_migrated:*` trong `schema_migrations` (không hồi sinh job đã xóa); nối telemetry `job_steps` (`duration_ms`, `cache_hit_rate`) vào `Runner._run()`. | `scripts/migrations/001_init.sql`, `scripts/opencut_db.py`, `scripts/lesson_jobs.py`, `scripts/factory_state.py` |
| **Atomic write & LRU cho `scene_cache`** | Mở rộng ghi nguyên tử (`.tmp` → `os.replace`) cho `put()`, `concat_scene_clips()`, `mux_continuous_audio()`; bổ sung `cleanup_orphan_temps()`, `prune_lru(max_bytes=...)`, `record_render_metrics()`, và nối trực tiếp vào `opencut_ptc.py:apply_visuals()`. | `scripts/scene_cache.py`, `scripts/opencut_ptc.py` |
| **Chuẩn hóa Python bằng `uv` (`pyproject.toml`)** | Thêm `pyproject.toml` giữ lõi `scripts/` thuần stdlib (`dependencies = []`) và tách optional groups (`nlp`, `pipeline`, `media-gen`, `all`); thêm `scripts/python_env.py` tự nhận `.venv` (tương thích ngược `OPENCUT_TAGGER_PYTHON`); chuyển `yaml`/`numpy` trong `profiles.py` và `style_miner.py` sang lazy import; cài hoàn tất `.venv` (48 gói). | `pyproject.toml`, `scripts/python_env.py`, `scripts/vislib/profiles.py`, `scripts/style_miner.py` |
| **Đóng băng luồng cũ & Chống Contract Drift** | Gắn `DeprecationWarning` cho luồng sinh `SceneSpec` cũ trong `opencut_scenes.py` (giữ nguyên helper `list_video_assets`/`pick_video_asset`); bổ sung test kiểm khớp schema `scripts/vislib/` ↔ `apps/intro/src/lesson/types.ts` và vá ngay 4 điểm lệch thực tế (`board.mode`, `TitleScene.tone`, `ChartScene.items[].tone`, `DialogueScene.{background, lines[].vi, lines[].cue}`). | `scripts/opencut_scenes.py`, `apps/intro/src/lesson/types.ts`, `scripts/test_audit_fixes.py` |
| **Đồng bộ `line_cut` `v0.4.1`** | Kiểm tra và xác nhận nhánh `main` và tag `v0.4.1` (commit `f2c9144`) của `line_cut` đã có trên GitHub `origin`, khớp hoàn toàn với `apps/intro/package.json`. | `apps/intro/package.json` |

### Kết quả kiểm thử xác nhận sau khi sửa
* **Python (`python -m unittest discover -s scripts -p "test_*.py"`):** **141/141 OK** (`46.43s`, 0 fail, 0 error).
* **TypeScript (`apps/intro`):** `bun test` **54/54 pass** (255 assertions), `tsc --noEmit` **0 lỗi**.
* **Rust (`apps/cli`):** `cargo check -p opencut-cli` và `cargo test -p opencut-cli` **4/4 pass**.

---

## 2. Những gì đang cân nhắc (lùi đúng lộ trình)

Các đề xuất hợp lý nhưng cần dữ liệu thực tế hoặc bước xác nhận vận hành trước khi triển khai:

1. **Khóa Cổng 1 (`v1.0-rc1`) & chạy thực nghiệm Cổng 2 (5–10 bài chuẩn):**
   * *Trạng thái:* Code và test đã sẵn sàng. Theo quy ước dự án, người dùng sẽ tự build release `opencut`, kiểm tra `opencut env`, review diff, rồi tự merge về `main` và gắn tag `v1.0-rc1` trước khi đo thực nghiệm Cổng 2 (đặc biệt là hiệu chuẩn `faster-whisper` CER với tai người dạy trên 30–50 câu có nhãn).
2. **Tự động hóa cài đặt trên máy mới (`setup_windows.ps1` / cập nhật `Dockerfile` dùng `uv sync`):**
   * *Cân nhắc:* Hiện `uv sync --python 3.12 --extra all` đã giải quyết phần Python trên máy hiện tại. Sẽ gom thành 1 script cài đặt (`setup_windows.ps1`) và cập nhật `Dockerfile` khi cần dựng trên máy thứ hai hoặc CI.
3. **Nâng cấp Dashboard thành Interactive Web Review (`lesson_dashboard.html`):**
   * *Cân nhắc:* Nhất trí với định hướng *Triage-Only Human-in-the-Loop*, nhưng xếp vào **Cổng 3** đúng theo `ROADMAP.md` để thiết kế UX dựa trên đúng các lỗi phát sinh thật từ Cổng 2.
4. **Codegen JSON Schema tự động 2 chiều Python ↔ TypeScript:**
   * *Cân nhắc:* Hiện tại `TestR5VislibTypesSchemaContract` trong `scripts/test_audit_fixes.py` đã đủ nhẹ và bắt trực tiếp lỗi lệch prop mà không cần thêm bước build codegen. Chỉ chuyển sang codegen khi số lượng template vượt ngưỡng bảo trì thủ công.

---

## 3. Những gì không làm (theo bối cảnh vận hành thực tế)

Một số khuyến nghị mang tư duy *cloud CI / team nhiều người* sẽ tạo chi phí bảo trì dư thừa (**over-engineering**) cho xưởng sản xuất local một người vận hành, nên chủ động **không áp dụng**:

1. **Không bỏ Windows Junction `D:\AI\IMEJI` để chuyển sang `assets.manifest.json` + S3/R2/NAS:**
   * *Lý do:* Toàn bộ khâu sinh nhân vật/bối cảnh (`IMEJI`) và dựng video (`OpenCut`) đang chạy chung trên một máy Windows local. Junction giúp ảnh mới sinh ở `IMEJI` xuất hiện tức thì bên `OpenCut` với **0 MB dung lượng trùng lặp** và **0 độ trễ sync**. Chỉ xây dựng cơ chế manifest/remote sync nếu sau này tách render sang server Linux/Cloud CI độc lập.
2. **Không đổi JS runtime từ `Bun` sang `pnpm + vitest`:**
   * *Lý do:* `.prototools` và `Dockerfile` đã ghim `bun 1.3.11`, toàn bộ 54 unit test chạy trong ~0.2 giây. Chỉ cần giữ đúng quy ước phân vai: dùng `node` cho `lesson.ts` (tránh lỗi treo headless Chromium dưới Bun) và dùng `bun` cho `test` / `render.ts`.
3. **Không refactor lớn ranh giới Rust CLI (`apps/cli`) vs Python:**
   * *Lý do:* `apps/cli` hiện đã giữ đúng vai trò Media Kernel (FFmpeg, subtitle/ruby, loudness) + MCP Gateway mỏng; các nghiệp vụ điều phối (Job Queue, QC, Publish, Quota) đã nằm ở Python. Việc tách/viết lại giao tiếp lúc này không mang lại giá trị sản lượng tương xứng.
4. **Chưa triển khai sớm các tính năng Cổng 4+ (Closed-Loop YouTube Analytics, Component Plugin Spec, Multi-Locale i18n):**
   * *Lý do:* Tuân thủ kỷ luật **4 Cổng** trong `ROADMAP.md` — không mở rộng kiến trúc đa kênh/đa ngôn ngữ hay vòng phản hồi Analytics trước khi có số liệu thực tế từ 10–20 video đầu tiên và ổn định thời gian can thiệp thủ công dưới 5 phút/bài.
