# Học hỏi từ các dự án tương tự

Cập nhật: 2026-11-25. Tài liệu này ghi lại Izumi học được gì từ các dự án cùng loại, áp dụng ở đâu và
cố ý **không** làm gì. Mục đích: phiên làm việc sau hiểu *vì sao* Izumi được thiết kế như vậy.

## 1. Bài toán của Izumi

Hệ sinh thái OpenCut IMEJI có 5 repo, 4 dịch vụ HTTP, 1 app desktop (AivisSpeech), 4–5 MCP server và
2 CLI. Trước Izumi, muốn làm một video phải: mở 4 cửa sổ terminal theo đúng thứ tự, nhớ 5 cổng
(8765, 8000, 8001, 8790, 10101), khai báo 4–5 MCP server riêng cho Claude, mở 3 dashboard khác nhau
để biết việc gì đang chờ.

Izumi giải quyết 5 việc, mỗi việc đã có dự án nổi tiếng giải quyết riêng:

| Việc | Dự án tham khảo | Izumi |
|---|---|---|
| Biết hệ sinh thái có gì, ở đâu | Backstage (service catalog), Docker Compose | `registry.py` |
| Bật/tắt nhiều tiến trình theo thứ tự | pm2, overmind/honcho (Procfile), Docker Compose | `supervisor.py` |
| Dashboard sức khỏe | Homepage, Homarr, Uptime Kuma | `health.py`, `server.py`, `dashboard.html` |
| Một cổng MCP cho mọi công cụ | MetaMCP, Docker MCP Gateway, IBM ContextForge, Bifrost | `mcp_gateway.py` |
| Kiểm tra môi trường | `flutter doctor`, `brew doctor`, `opencut env` | `doctor.py` |
| Quản lý nhiều repo | gita, mani, meta | `repos.py` |
| Launcher app AI local | Stability Matrix, Pinokio | toàn bộ (xem mục 3) |

## 2. Từng dự án: học gì, áp dụng gì

### Backstage (Spotify): service catalog
- **Ý tưởng:** mỗi dịch vụ có một bản mô tả (`catalog-info.yaml`): chủ sở hữu, repo, API, phụ thuộc.
- **Áp dụng:** `DEFAULT_SERVICES` trong `registry.py` là catalog của hệ sinh thái: repo, lệnh chạy,
  cổng, health, phụ thuộc, MCP. Mặc định đã đúng cho máy của dự án; `izumi.json` chỉ ghi phần khác.
- **Không làm:** plugin, giao diện React lớn, cơ sở dữ liệu catalog. Quá nặng cho 5 repo.

### Docker Compose: `depends_on`, `required: false`, service discovery
- **Ý tưởng:** khai báo phụ thuộc để bật đúng thứ tự; các container tìm nhau qua tên.
- **Áp dụng:**
  - `depends_on` + topological sort (`Registry.start_order`), phát hiện phụ thuộc vòng.
  - Phụ thuộc **mềm** (như `required: false`): `lesson_jobs` vẫn bật khi textts lỗi, chỉ cảnh báo.
    Lý do: server hàng đợi vẫn nhận job, xem quota, duyệt đăng được; chỉ bước TTS mới cần textts.
  - Service discovery bằng biến môi trường: mọi tiến trình con nhận `QBANK_URL`, `TEXTTS_URL`,
    `IMEJI_URL`, `LESSON_JOBS_URL`... tính từ registry. Đổi cổng textts ở một chỗ, OpenCut tự theo.
- **Không làm:** container. Dự án chạy trên Windows với AivisSpeech (app desktop), GPU, Chrome; đóng
  container sẽ khó hơn lợi ích.

### pm2 / overmind / honcho: process manager
- **Ý tưởng:** file khai báo nhiều tiến trình; `start/stop/restart/logs`; pid file; log riêng.
- **Áp dụng:** `.izumi/run/<tên>.json` (pid, lệnh, giờ bật) và `.izumi/logs/<tên>.log`. Tắt cửa sổ rồi
  mở lại vẫn `izumi status`/`izumi down` được. Khi bật lỗi, in 15 dòng log cuối ngay (pm2 bắt người dùng
  tự gọi `pm2 logs`; Izumi đưa luôn nguyên nhân).
- **Học thêm từ honcho `check`:** `izumi doctor` kiểm tra trước khi chạy.
- **Không làm:** tự khởi động lại khi crash (auto-restart). Dịch vụ của dự án crash thường do cấu hình
  (thiếu module, sai cổng); khởi động lại liên tục chỉ che lỗi. Có thể thêm sau nếu thấy cần.

### Homepage / Homarr / Uptime Kuma: dashboard
- **Ý tưởng:** một trang thấy mọi dịch vụ, chấm xanh/đỏ, độ trễ, widget số liệu từ API dịch vụ.
- **Áp dụng:** thẻ dịch vụ (trạng thái, độ trễ, pid, phụ thuộc, nút bật/tắt/log), widget dây chuyền
  (`pipeline.py`: job đang chạy, việc chờ người, quota YouTube, ngân sách ảnh imeji).
- **Điểm khác:** Izumi điều khiển được (bật/tắt), không chỉ xem. Vì vậy cần lớp an toàn (mục 4).

### MetaMCP / Docker MCP Gateway / IBM ContextForge / Bifrost: MCP gateway
- **Ý tưởng chung:** một endpoint MCP gộp nhiều server; đặt tiền tố tên công cụ (`github__create_issue`)
  để không trùng; lọc công cụ theo danh sách cho phép/chặn.
- **Áp dụng:**
  - Gộp qbank (37 công cụ), textts (21), imeji (11), opencut, cộng 7 công cụ của hub: một dòng
    `claude mcp add izumi ...` thay cho 4–5 dòng.
  - Tiền tố `<dịch vụ>__`, bỏ tiền tố trùng (`textts_create_audio` → `textts__create_audio`).
  - Chặn mặc định `*publish*`, `*upload*`, thêm được theo từng dịch vụ (`mcp.deny`, `mcp.allow`).
    Đây là **cổng duyệt của người** của OpenCut IMEJI, đặt ở tầng gateway để không server con nào vô tình
    mở ra công cụ đăng video cho agent.
  - Server con lỗi không làm hỏng gateway (cô lập lỗi), lỗi hiện trong `izumi_status`.
- **Học từ systemd (socket activation):** gọi công cụ của dịch vụ đang tắt thì gateway tự bật dịch vụ
  đó (kèm phụ thuộc) rồi chuyển lời gọi. Agent không phải biết dịch vụ nào cần bật trước.
- **Không làm:** gateway HTTP/SSE, OAuth, đa người dùng. Chỉ một người dùng trên một máy: stdio là đủ và
  an toàn hơn (không mở cổng mạng).

### Stability Matrix / Pinokio: launcher app AI local
- **Ý tưởng:** quản lý nhiều app AI, mỗi app một môi trường Python riêng, thư mục dùng chung, một nút
  bật.
- **Áp dụng:** tự dò venv riêng của từng repo (`.venv`, `venv`) để mỗi dịch vụ chạy bằng python của nó
  (textts cần `pyopenjtalk`, `faster-whisper`; OpenCut cần Python 3.10 cho fugashi). `start-izumi.cmd` bấm đúp
  là bật hết và mở dashboard.
- **Bài học ngược:** người dùng Stability Matrix than phiền việc tự cài/cập nhật gói hay lỗi. Izumi
  **không** tự cài đặt hay tự cập nhật: `doctor` chỉ ra lệnh cần chạy, `repos pull` chỉ `--ff-only` trên
  repo sạch.

### gita / mani / meta: nhiều repo
- **Áp dụng:** `izumi repos`: nhánh, số file sửa, ahead/behind, commit cuối của 5 repo trong một bảng.
- **Không làm:** chạy lệnh tùy ý trên mọi repo (`mani exec`). Dễ gây hại, ít lợi.

## 3. Nguyên tắc rút ra

1. **Chỉ thư viện chuẩn Python** (như `scripts/` của OpenCut, MCP server của qbank và textts). Không
   phải cài gì để chạy Izumi; chạy được trên Windows bằng Python có sẵn.
2. **Hub không chứa logic nghiệp vụ.** Izumi không dựng video, không tạo giọng: nó biết dịch vụ ở đâu,
   bật/tắt, gom số liệu và chuyển lời gọi. Logic nằm trong từng repo (giống tháp điều khiển không lái
   máy bay).
3. **Người vẫn là cổng cuối:** không công cụ đăng video qua MCP; hub không tự gắn token lesson_jobs; nút
   Publish vẫn ở dashboard OpenCut.
4. **Lỗi phải đọc được:** bật lỗi thì kèm log; doctor luôn kèm gợi ý sửa.

## 4. An toàn của dashboard (học từ Jupyter)

Dashboard bật/tắt được tiến trình trên máy, nên nếu không chặn thì một trang web lạ đang mở trong trình
duyệt có thể gửi POST tới `127.0.0.1:8700`. Izumi chặn giống Jupyter:
- Chỉ nghe `127.0.0.1`; nghe ngoài phải có `IZUMI_TOKEN` (giống `LESSON_JOBS_TOKEN` của OpenCut).
- Kiểm tra header `Host` (chống DNS rebinding).
- Mọi yêu cầu khác GET phải có header `X-Izumi: 1`; trình duyệt không cho trang lạ tự thêm header này
  mà không qua preflight CORS (Izumi không trả lời CORS), nên không giả lệnh được (chống CSRF).

## 5. Nguồn

- MCP gateway: [MetaMCP](https://github.com/metatool-ai/metamcp), [tổng hợp MCP gateway 2026 (Maxim)](https://www.getmaxim.ai/articles/best-open-source-mcp-gateways-in-2026-2/),
  [hướng dẫn gateway (MCP Playground)](https://mcpplaygroundonline.com/blog/mcp-gateway-guide), [Composio](https://composio.dev/content/best-mcp-gateway-for-developers)
- Launcher: [Stability Matrix](https://github.com/LykosAI/StabilityMatrix), [Pinokio wiki](https://github.com/6Morpheus6/pinokio-wiki)
- Process manager: [overmind](https://github.com/DarthSim/overmind), [honcho](https://honcho.readthedocs.io/en/latest/using_procfiles.html), [pm2](https://pm2.keymetrics.io/docs/usage/pm2-doc-single-page/)
