# Kiến trúc IZUMI STUDIO

> Một trang để trả lời: repo này là gì, gồm những tầng nào, video đi qua những bước nào, **ai được gọi ai**, và
> thành phần nào là lõi hay thử nghiệm. Luật phụ thuộc ở mục 4 được CI kiểm tự động
> (`tools/test_architecture.py`): vi phạm thì CI đỏ, không cần nhớ.

## 1. Mục tiêu

Xưởng làm **video bài giảng tiếng Nhật** (Minna no Nihongo, TRY! N2, Tiếng Nhật thương mại) cho người Việt, chạy
trên **một máy Windows** (RTX 5060 Ti 16GB, RAM 16GB): từ giáo trình ra video dài + Short, có giọng đọc, phụ đề,
hình minh họa, rồi đăng YouTube/Facebook **sau khi người duyệt**.

Ưu tiên theo thứ tự: đúng nội dung (JLPT, cách đọc) → không mất việc đang làm → dễ sửa → nhanh.

## 2. Các tầng

| Tầng | Thư mục | Là gì | Chạy ở đâu |
|---|---|---|---|
| **Điều phối** | `hub/` (gói `izumi`) | Tháp điều khiển: sổ đăng ký dịch vụ, bật/tắt theo thứ tự, danh mục lệnh (P4), `doctor`, dashboard, MCP gateway. **Không làm nghiệp vụ video.** | Cổng 8700 |
| **Ứng dụng** | `apps/opencut/` | Xưởng dựng video: `pipeline/` (các bước và cổng kiểm), `scripts/` (công cụ Python), `apps/intro` (Remotion), `crates/` (Rust CLI), `lesson_jobs` (hàng đợi + dashboard) | lesson_jobs 8790 |
| **Dịch vụ** | `services/textts/` | Giọng đọc qua AivisSpeech (engine ngoài, 10101), từ điển cách đọc, kiểm phát âm | 8000 |
| | `services/imeji/` | Ảnh và SFX: **v2** (8002, sinh local trên GPU); v1 (8001) đã ngừng | 8002 |
| **Thư viện** | `packages/line_cut/` | Nét vẽ tay cho Remotion (JS). Đồng bộ từ repo cũ: **không sửa ở đây** | Trong bun workspace |
| | `packages/izumi_blender/` | Blender headless (`cli.py` stdlib; `blender/` chạy trong Blender) | Lệnh qua danh mục |
| **Công cụ repo** | `tools/` | Việc bảo trì repo: nhập lịch sử repo cũ, MCP trợ lý cục bộ Aoi, test kiến trúc | Tay / CI |
| **Gói cho Nagi** | `workspace/gemini-drive-pack/` | Bản chép rule/preset/mẫu bài đưa lên Drive cho Nagi (Gemini). **Sinh bằng `build_pack.ps1`, không sửa tay** | Drive |

Ngoài repo (gọi qua HTTP, không thuộc Izumi): **QBank** (8765, ngân hàng câu hỏi), **AivisSpeech** (10101).

### Vai (agent)

| Vai | Ai | Làm gì |
|---|---|---|
| Director, Coder | **Nagi** (Gemini App, trên Drive) | Ý tưởng, kịch bản, `storyboard.json`, `make_visuals.py` |
| Vận hành | **Izumi** (Antigravity / Claude Code) | Kéo bài về, chạy cổng, render, QC, backup; không viết `make_visuals.py` từ giáo trình |
| Trợ lý cục bộ | **Aoi** (Qwen qua Ollama) | Hỏi nhanh, xem ảnh; không thay bước 2/3, không kiểm JLPT |
| Duyệt | **Thầy** | Duyệt ý tưởng, kịch bản, video; bấm đăng |

## 3. Luồng một video

Quy trình duy nhất: [`apps/opencut/.agent/rules/video-pipeline.md`](../apps/opencut/.agent/rules/video-pipeline.md).
Không đi đường vòng qua `pipeline/4_build.py`.

```text
y-tuong.md ──(thầy duyệt)──► 1_get_brief.py ──► storyboard.json ──► 2_gate_director.py ──(thầy duyệt)
   │                                                                                   │
   ▼                                                                                   ▼
[2b_gen_assets.py: ảnh/SFX qua IMEJI v2]                        make_visuals.py ──► 3_gate_coder.py
                                                                                       │
                                                                                       ▼
4_build.py: giọng (textts) → cảnh (vislib) → render (Remotion) → trộn âm → QC → intro/logo
   │
   ▼
doi-chieu.md (lệch = lỗ hổng kịch bản) ──► backup Drive ──(thầy duyệt)──► đăng YouTube / Facebook
```

## 4. Ai được gọi ai

```text
            ┌──────────────── hub (izumi) ────────────────┐
            │  chỉ stdlib · gọi dịch vụ qua HTTP/tiến trình │
            └──────▲───────────────────────┬───────────────┘
   izumi_client.py │ (cửa duy nhất)        │ HTTP / subprocess
            ┌──────┴──────┐          ┌─────▼──────────────┐
            │ apps/opencut │── HTTP ─►│ services (textts,  │
            │              │ (dự phòng)│ imeji v2)          │
            └──────┬───────┘          └────────────────────┘
                   │ import / bun workspace
            ┌──────▼───────┐
            │  packages     │
            └──────────────┘
```

| Luật | Vì sao | Kiểm |
|---|---|---|
| `hub/` chỉ dùng thư viện chuẩn | Chạy được trên máy mới trước khi cài gì; hub hỏng là mọi thứ dừng | CI |
| `tools/` chỉ dùng thư viện chuẩn. **Ngoại lệ:** `tools/qwen_mcp_server.py` cần gói `mcp`; các bộ sinh golden `tools/gen_vislib_core_golden.py`, `tools/gen_vislib_layout_golden.py`,  `tools/gen_vislib_enrichment_golden.py` và `tools/gen_vislib_builder_golden.py`, `tools/gen_scene_cache_golden.py` import gói `scripts` (code Python cần đối chiếu, trong repo, chỉ dùng stdlib) | Công cụ bảo trì phải chạy được ở mọi nơi | CI (ngoại lệ có tên; hết dùng thì CI nhắc xóa) |
| `packages/izumi_blender/cli.py` chỉ dùng thư viện chuẩn | Hub gọi nó bằng python của hub | CI |
| `apps/opencut/scripts/`: **không** import thư viện ngoài ở đầu file; thư viện nặng (PIL, numpy, librosa, faster_whisper...) import **trong hàm** và khai báo trong extras của `apps/opencut/pyproject.toml` | Lõi chạy bằng python trơn (job CI `hub-tests` chạy các bộ test lõi không cài thư viện nào); tính năng nặng chỉ cần khi dùng | CI |
| `services` **không** import `hub` | Dịch vụ chạy độc lập được (có GUI, có test riêng); hub gọi chúng qua HTTP | CI |
| `apps` **không** import code của `services` (`imeji`, `textts`, `ai_tools`) | Mỗi dịch vụ có môi trường Python riêng (textts cần `numpy<2`) | CI |
| `apps` chỉ chạm tới `hub` qua `apps/opencut/scripts/izumi_client.py` | Một cửa: đổi hub không phải sửa khắp nơi. Không có hub thì client tự đi HTTP thẳng (`IZUMI_CLIENT=off` để ép) | CI |
| Hub không import code của `apps`/`services` | Hệ quả của luật stdlib-only | CI |
| `apps` không có client HTTP lẻ: file tự gọi HTTP phải có tên trong `HTTP_CLIENTS` (`tools/test_architecture.py`) kèm lý do; gọi textts/IMEJI v2 phải qua `izumi_client.call`/`call_or` (HTTP thẳng chỉ là đường dự phòng) | Danh mục lệnh là cửa duy nhất tới dịch vụ; API ngoài (YouTube, Facebook, Gemini, QBank, AivisSpeech) được liệt kê có tên | CI |
| Gói Drive khớp bản gốc | Bản chép được commit nên dễ lệch (đã xảy ra ở PR #25) | CI |

**Môi trường Python tách theo dịch vụ** (hub: python hệ thống; OpenCut: `apps/opencut/.venv`; textts, imeji: `uv`
riêng) và **SQLite tách theo dịch vụ**: cố ý, để sự cố ở một dịch vụ không lan. Xem lại khi có giao dịch phải ghi
nhất quán qua hai DB hoặc textts bỏ được `numpy<2` (README, lộ trình P5–P6).

## 5. Lõi hay thử nghiệm

| Trạng thái | Nghĩa | Thành phần |
|---|---|---|
| **core** | Đường chạy thật mỗi bài; sửa phải có test, CI xanh | `hub/izumi`, `apps/opencut/{pipeline,scripts,apps/intro/src/lesson}`, `services/textts`, `services/imeji` (v2), `packages/line_cut` |
| **beta** | Dùng được, đang hoàn thiện | `packages/izumi_blender`, các style đã nối vào bài (`OVERLAY.*` trong `vislib/CATALOG.md`), trợ lý Aoi |
| **lab** | Thử nghiệm, không bài nào phụ thuộc | Hiệu ứng trong `apps/opencut/apps/intro/src/styles/chua-dung.json`, `apps/opencut/workspace/style_clones/`, `apps/opencut/style_recipes/` |
| **deprecated** | Chờ xóa, không thêm tính năng | IMEJI v1 (8001, chỉ bật khi `IMEJI_V1_ALLOW=1`; xóa sau một chu kỳ chạy ổn trên RTX 5060 Ti, kèm `services/imeji/tests/test_ptc_client.py` và các đường v1 trong `opencut_ptc.py`) |

Thử nghiệm **mới** ghi vào bảng này ở hàng `lab` ngay từ đầu (hoặc vào một danh sách kiểu `chua-dung.json`); lên
`core` khi có bài thật dùng và có test.

## 6. Đặt file mới ở đâu

| Thứ cần thêm | Chỗ |
|---|---|
| Chức năng của một dịch vụ | Endpoint FastAPI trong `services/<dv>/` (có `summary=`), tự thành lệnh trong danh mục |
| Script OpenCut gọi dịch vụ | `izumi_client.call_or("<dv>.<lệnh>", ..., fallback)`; không viết client HTTP mới |
| Hiệu ứng / bảng biểu cho bài | `apps/opencut/scripts/vislib/` + `CATALOG.md` trước, rồi mới dùng trong `make_visuals.py` |
| Bước mới trong quy trình video | **Hỏi thầy trước** (không tạo pipeline mới khi chưa được phép) |
| Việc bảo trì repo | `tools/` (stdlib) |
| Thử nghiệm | Hàng `lab` ở mục 5 |
