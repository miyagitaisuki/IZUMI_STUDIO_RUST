# Hợp nhất thành một ứng dụng (P4–P7)

Đề xuất ngày 2026-11-25. Chưa làm. Sửa lần 1 cùng ngày: QBank ra khỏi hệ sinh thái; P5 chọn hướng sau khi đối
chiếu dự án nguồn mở (mục "Học từ đâu").

## Phạm vi

Ứng dụng chung gồm: hub Izumi, OpenCut (dựng video), IMEJI v1 + v2 (ảnh, SFX, nhạc nền), textts (giọng đọc), line_cut.

**QBank không thuộc Izumi nữa:** là app độc lập, tự chạy, tự cài, giữ cổng và MCP riêng. Izumi không bật/tắt, không
kiểm, không cài QBank. Chỗ còn dùng đến QBank chỉ là *nguồn dữ liệu bên ngoài*, như AivisSpeech:
`lesson_jobs`/`opencut_ptc.py` lấy câu hỏi theo id hoặc chương qua `QBANK_URL` (nếu QBank đang chạy), và
`imeji/qbank_bridge.py` lên kế hoạch minh họa. Thiếu QBank thì các lệnh đó báo "QBank không chạy", phần còn lại
(bài từ kịch bản thô) vẫn chạy. Việc phải làm ở P4: đổi `qbank` trong registry thành `kind: external` (bỏ `repo`,
`command`, `mcp`), bỏ `qbank` khỏi `depends_on` của `lesson_jobs`, bỏ QBank khỏi `doctor`, `contracts`, `machine`
(dữ liệu, junction), `mcp_gateway`.

## Năm vấn đề cần sửa và nguyên nhân

| # | Vấn đề | Nguyên nhân hiện tại |
|---|---|---|
| 1 | Thêm chức năng mới thì OpenCut "không biết lệnh", không dùng được | Mỗi dịch vụ có API riêng và OpenCut có client viết tay cho từng dịch vụ (`scripts/imeji_v2.py` gọi thẳng `POST /audio/sfx`...; 10 file gọi `IMEJI_URL`/`TEXTTS_URL`). Thêm một endpoint ở IMEJI thì phải viết thêm client, thêm công cụ MCP, sửa skill, nếu không thì AI không thấy. Không có nơi nào liệt kê "hệ thống làm được gì". |
| 2 | Mỗi app một file exe | `imeji.exe`, `OpenCutLessons.exe`, GUI textts, hub cũ: mỗi cái tự đóng gói, tự mở cửa sổ. |
| 3 | Mở nhiều cổng | 5 cổng HTTP của Izumi (8000, 8001, 8002, 8790, 8700) và nhiều MCP server riêng (`imeji`, `textts`, `opencut`). |
| 4 | Cài máy mới khó | Mỗi dịch vụ một venv, một cách cài; 18 GB model, AivisSpeech, bun, Rust, ffmpeg cài tay. |
| 5 | GUI và lệnh lẫn nhau | Một số việc chỉ làm được qua giao diện; AI phải đoán API. |

## Nguyên tắc

- **Lệnh trước, giao diện sau.** Mọi chức năng là một *lệnh* (tên, mô tả, JSON Schema vào/ra). AI gọi lệnh (headless:
  CLI hoặc MCP), GUI cũng chỉ gọi lệnh. GUI là nơi xem tổng quan, duyệt đăng, bật/tắt; không có chức năng chỉ GUI mới làm được.
- **Một danh mục lệnh.** Dịch vụ tự khai báo lệnh của nó trong code; hub gom lại. Thêm lệnh ở IMEJI thì OpenCut, MCP và
  CLI thấy ngay, không viết client tay.
- **Một cửa.** Một MCP server (`izumi`), một cổng HTTP (8700), một lệnh CLI (`izumi`), một exe.

## P4. Danh mục lệnh (sửa vấn đề 1 và 5) — làm trước, lợi nhất

> **Đã làm 2026-11-25.** Khác với đề xuất ban đầu: dịch vụ *không* phải viết `commands.py` hay decorator; danh mục gom
> tự động từ OpenAPI của FastAPI (textts, IMEJI v1, v2) và từ MCP server (`opencut`), như `/object_info` của
> ComfyUI. Mô tả lệnh là `summary=` của endpoint. Phần 2 (cùng ngày): nguồn `cli` cho lệnh dòng lệnh dựng bài
> (`apps/opencut/izumi.commands.json`, 18 lệnh), 3 endpoint IMEJI cho công cụ trước chỉ có ở MCP, hồ sơ `video` lọc
> còn 74 công cụ. Ghi chú cũ: lệnh dựng bài (`lesson check/preview/render`) chưa vào
> danh mục vì chưa có endpoint hay công cụ MCP; vài công cụ chỉ có ở MCP của IMEJI (`plan_izumi_sheet`,
> `get_izumi_catalog`) chưa có endpoint tương ứng; hồ sơ `video` còn nạp đủ 78 công cụ (cần lọc).

- Mỗi dịch vụ có file `commands.py` khai báo lệnh bằng decorator dùng chung (`@command("imeji.sfx", schema=...)`),
  bọc hàm có sẵn (không viết lại logic). FastAPI hiện có vẫn chạy song song trong thời gian chuyển.
- Hub gom thành danh mục: `izumi commands` (liệt kê, kèm schema), `izumi call imeji.sfx --json '{...}'` (chạy, trả JSON).
- MCP: `izumi mcp` sinh công cụ từ danh mục, nên lệnh mới tự hiện cho AI; thay cho các MCP server riêng.
- OpenCut gọi qua một hàm `izumi_client.call("imeji.sfx", ...)` thay cho client tay (`imeji_v2.py`, các `ptc_client`).
- `izumi contracts` thêm kiểm: lệnh OpenCut gọi phải có trong danh mục; lệnh mới phải có mô tả và schema; skill
  `soan-bai-video` có bảng lệnh sinh tự động từ danh mục (không sửa tay).
- Lệnh dựng video của OpenCut (`lesson check`, `preview`, `render`, `mix`, `qc`...) cũng vào danh mục: AI làm cả một bài
  chỉ bằng `izumi call`.

## Học từ đâu

| Dự án | Cách làm | Lấy gì cho Izumi |
|---|---|---|
| **Home Assistant** | Hàng nghìn tích hợp chạy trong một lõi. Mỗi tích hợp đăng ký *service* `domain.tên` kèm schema (`async_register(domain, name, handler, schema=...)`), mô tả trong `services.yaml`; service có thể trả dữ liệu (`supports_response`). Giao diện, tự động hóa, API đều chỉ gọi service. | Mẫu cho P4: lệnh `imeji.sfx` có schema + mô tả, trả JSON; GUI không có lối riêng. |
| **ComfyUI** | Mỗi node khai báo đầu vào/ra (`INPUT_TYPES`, `RETURN_TYPES`); `GET /object_info` trả toàn bộ danh mục node, giao diện tự dựng từ đó; custom node thêm vào là hiện ngay. | Danh mục là nguồn duy nhất: `izumi commands` (và `GET /commands`) để AI, MCP, GUI tự đọc. |
| **Ollama** | Một file chạy là CLI, daemon `serve` (một cổng 11434) và *runner*: server tự bật lại chính nó với `runner` cho từng model, cổng ngẫu nhiên chỉ trên localhost; bộ lập lịch nạp/nhả model theo bộ nhớ. | Một exe nhiều vai (P6). Việc nặng (torch, SD) tách tiến trình, hub nạp/nhả theo VRAM, cổng nội bộ không ai phải biết. |
| **Stability Matrix** | App quản lý nhiều WebUI AI: mỗi gói một venv riêng, kèm sẵn `uv`, không cần cài Python/Git hệ thống; kho model dùng chung cho mọi gói. Lỗi đã gặp: venv dùng symlink tuyệt đối nên dời thư mục là hỏng. | P7: kèm `uv`, venv theo nhóm, kho model chung (đã có junction). Venv phải tạo lại được bằng một lệnh, không dời. |
| **LSP / VS Code extension host, MCP stdio** | Tiến trình con nói JSON-RPC qua stdin/stdout, không cổng; tiến trình chính khởi động lười, con chết thì bật lại. | Đã dùng trong `izumi mcp`; dùng tiếp cho worker không cần HTTP. |

Kết luận cho P5: không gộp mọi thứ vào một tiến trình (một lỗi hay một lần tràn VRAM kéo sập cả xưởng; IMEJI v2 cần
môi trường torch riêng). Làm theo Ollama + Home Assistant: **một cửa ra ngoài, tiến trình bên trong tách theo độ nặng**.

## P5. Một cổng, một MCP (vấn đề 3)

- **Cửa ngoài duy nhất 8700** (hub): `/` dashboard, `/commands` danh mục, `/call/<lệnh>` chạy lệnh,
  `/textts/...`, `/imeji/...`, `/imeji-v2/...`, `/jobs/...` chuyển tiếp tới dịch vụ để client cũ vẫn chạy.
- **Bên trong, ba nhóm tiến trình** do hub bật/tắt:
  1. *core* (nhẹ, cùng môi trường): textts, IMEJI v1, lesson_jobs. Mỗi cái vẫn là tiến trình riêng như hiện nay.
  2. *gpu*: IMEJI v2 (torch, SD, audio) trong môi trường riêng; hub bật khi có lệnh cần, nhả khi rảnh (như runner của Ollama).
  3. *tool*: `opencut` (Rust), Remotion, line_cut: chạy theo lệnh rồi thoát.
- Cổng nội bộ do hub chọn ngẫu nhiên, chỉ nghe 127.0.0.1, truyền cho nhau qua biến `*_URL` (đã có từ P2). Người và AI
  không cần biết. Bước sau (không bắt buộc): dịch vụ nào chỉ cần nhận lệnh thì đổi sang stdio như MCP, bỏ hẳn cổng.
- MCP: chỉ một mục `izumi` trong `.mcp.json`, công cụ sinh từ danh mục lệnh.
- Kết quả: máy chỉ thấy cổng 8700 (Izumi) và 10101 (AivisSpeech, app ngoài).

## P6. Một ứng dụng `IzumiStudio.exe` (vấn đề 2)

- Một exe nhiều vai (như Ollama): chạy không tham số thì mở cửa sổ quản lý riêng (dashboard 8700 trong Edge
  WebView2, có sẵn trên Windows 11) và biểu tượng khay; `IzumiStudio.exe <lệnh>` là CLI headless (cùng mã với
  `izumi`); `IzumiStudio.exe serve` là hub không cửa sổ. Đóng cửa sổ không tắt hub (chạy nền ở khay).
- Bỏ `imeji.exe`, `OpenCutLessons.exe`, GUI riêng của textts.
- textts chỉ còn phần headless (lệnh `textts.*` trong danh mục, gọi thẳng AivisSpeech engine 10101). Các màn hình
  cần cho người (ngân hàng giọng, cách đọc, nghe thử bài đã tạo) thành một tab "Giọng đọc" trong dashboard, chỉ gọi lệnh
  `textts.*`; bỏ thư mục `gui/` sau khi tab đủ chức năng.
- Môi trường Python: 2 môi trường do `uv` quản (khóa phiên bản bằng `uv.lock`): *core* (hub, textts, IMEJI v1,
  lesson_jobs) và *gpu* (IMEJI v2, torch). Hai bên đã hợp phiên bản (numpy 1.26–1.x).

## P7. Một bộ cài `IzumiStudio-Setup.exe` (vấn đề 4)

- Bộ cài nhỏ (Inno Setup) chứa code + `uv` + bun + ffmpeg + bản build `opencut` (Rust) sẵn; cài xong chạy
  `izumi setup`: tạo 2 môi trường bằng `uv sync`, `bun install`, tạo junction, kiểm khóa API.
- Model IMEJI (18 GB) không nằm trong bộ cài: `izumi models pull` tải theo danh sách có checksum, tải tiếp được khi đứt;
  hoặc chép từ ổ ngoài (`izumi data seed --from E:\...`, đã có).
- AivisSpeech là app ngoài: bộ cài kiểm và chỉ đường tải.
- **Giọng AivisSpeech mặc định: chỉ 3 model** (chốt ngày 2026-11-25), khớp `apps/opencut/scripts/lesson_voices.json`:

  | Vai | Giọng | Style id | Model (UUID) | Cỡ |
  |---|---|---|---|---|
  | 1 Izumi (giáo viên) | まい | 1431611904 | `e9339137-2ae3-4d41-9394-fb757a7e61e6` | 251 MB |
  | 2 học sinh nam | fumifumi | 606865152 | `71e72188-2726-4739-9aa9-39567396fb2a` | 270 MB |
  | 3 học sinh nữ | 花音 | 1325133120 | `a670e6b8-0852-45b2-8704-1bc9862f2fe6` | 253 MB |

  Tổng khoảng 0,8 GB (máy này đang có 77 model, 18,4 GB). Bộ cài và `izumi setup` chỉ cài 3 model này
  (`izumi voices pull` mặc định), không tải model khác. Danh sách nằm trong một file cấu hình (`voices.default`),
  đổi được. Muốn thêm giọng thì cài tay: `izumi voices pull <uuid>` hoặc cài trong app AivisSpeech như bình thường;
  Izumi không xóa model người dùng đã cài. `izumi doctor` báo nếu thiếu một trong 3 giọng mặc định
  (`lesson_voices.json` trỏ tới giọng không có trên máy).
- `izumi doctor` báo đủ hay thiếu gì sau khi cài.

## Thứ tự và rủi ro

P4 → P5 → P6 → P7. P4 không phá gì (thêm lớp lệnh, API cũ còn chạy). P5 đổi cổng: các client cũ đọc `*_URL` nên
chỉ đổi biến (đã có từ P2). P6, P7 là đóng gói, làm cuối khi lệnh và cổng đã ổn.

## Nguồn

- Home Assistant, đăng ký service: https://developers.home-assistant.io/docs/dev_101_services
- Ollama, server bật runner con: https://jonathanding.github.io/llm-learning/en/articles/ollama-architecture ,
  mã `llm/server.go`: https://cdn.jsdelivr.net/gh/ollama/ollama@0.5.13/llm/server.go
- Stability Matrix: https://github.com/LykosAI/StabilityMatrix , lỗi venv khi dời thư mục:
  https://github.com/LykosAI/StabilityMatrix/issues/1205
- ComfyUI (`/object_info`), LSP/MCP stdio: theo hiểu biết chung, chưa đối chiếu tài liệu trong lần này.
