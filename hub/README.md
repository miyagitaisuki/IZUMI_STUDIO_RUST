# 泉 Izumi: hub điều khiển hệ sinh thái OpenCut IMEJI

> **Phiên làm việc (người hoặc AI) đọc file này trước khi bắt đầu.** Sau mỗi thay đổi, ghi vào mục
> [Lịch sử thay đổi](#lịch-sử-thay-đổi).

Izumi là **tháp điều khiển** của xưởng video bài giảng tiếng Nhật OpenCut IMEJI. Tháp điều khiển không lái
máy bay: nó biết từng chiếc đang ở đâu, cho cất cánh theo đúng thứ tự, dùng một tần số radio chung cho mọi
phi công, và không cho chiếc nào hạ cánh khi người chưa cho phép. Izumi cũng vậy:

| Tháp điều khiển | Izumi |
|---|---|
| Biết vị trí từng máy bay | **Sổ đăng ký**: repo nào, chạy lệnh gì, cổng nào, phụ thuộc ai |
| Cho cất cánh theo thứ tự | **`izumi up`**: bật dịch vụ theo thứ tự phụ thuộc, chờ đến khi sẵn sàng |
| Màn hình radar | **Dashboard** `http://127.0.0.1:8700`: trạng thái, việc chờ người, quota, ngân sách |
| Một tần số radio chung | **MCP gateway**: một server MCP cho Claude thay vì 4–5 server riêng |
| Kiểm tra trước chuyến bay | **`izumi doctor`**: python, module, ffmpeg, node, repo, cổng, biến môi trường |
| Hạ cánh cần người cho phép | Không có công cụ đăng video qua MCP; đăng vẫn do người duyệt ở dashboard OpenCut |

Chỉ dùng thư viện chuẩn của Python (>= 3.10): không cần `pip install` gì để chạy.

## Hệ sinh thái

```text
                         ┌──────────────── Izumi (8700) ─────────────────┐
                         │ dashboard · izumi up/down · doctor · MCP gateway│
                         └──┬──────────┬──────────┬──────────┬──────────┬─┘
                            │          │          │          │          │
   AivisSpeech (10101) ◄── textts (8000)   QBank (8765)  imeji (8001)  OpenCut lesson_jobs (8790)
   app desktop             repo textts     repo demix    repo imeji    repo OpenCut ── opencut CLI (Rust)
                                                                                    └─ line_cut (nét vẽ tay)
```

| Dịch vụ | Repo | Cổng | Vai trò | MCP |
|---|---|---|---|---|
| `aivis` | (app AivisSpeech) | 10101 | Engine giọng đọc. Izumi chỉ kiểm tra, không tự bật | |
| `qbank` | demix/qbank | 8765 | Ngân hàng câu hỏi | `qbank__*` (37 công cụ) |
| `textts` | textts | 8000 | Kịch bản → giọng, SRT, timeline | `textts__*` (21) |
| `imeji` | imeji | 8001 | Tài sản hình ảnh: Izumi, cảnh, minh họa, ngân sách | `imeji__*` (11) |
| `lesson_jobs` | OpenCut | 8790 | Hàng đợi dựng video → chờ người duyệt đăng | (qua `opencut__*`) |
| `opencut` | OpenCut | CLI | Render, check, MCP của xưởng video | `opencut__*` |
| `line_cut` | line_cut | CLI | Nét vẽ tay xuất video alpha | |

`lesson_jobs` phụ thuộc `textts`, `qbank`, `imeji`; `textts` phụ thuộc `aivis`. Phụ thuộc là **mềm**:
`lesson_jobs` vẫn bật khi textts lỗi (chỉ cảnh báo), vì hàng đợi vẫn xem/duyệt được, chỉ job mới cần textts.

## Bắt đầu (Windows)

Izumi nằm ở `hub/` của repo gộp **izumi-studio** (từ 2026-11-25; repo `imeji_izumi` cũ đóng băng). Có hai bố cục,
chọn bằng khóa `layout` trong `izumi.json`:

| `layout` | Repo lấy ở đâu | Khi nào dùng |
|---|---|---|
| `auto` (mặc định) | Bố cục gộp nếu thấy `apps/opencut`, `services/imeji`... cạnh `hub/`; nếu không thì như `workspace` | |
| `mono` | `apps/opencut`, `packages/line_cut`, `services/imeji`, `services/textts`; QBank (`demix`) tìm ở thư mục cạnh repo gộp (`D:\AI\qbank`) | Sau cutover |
| `workspace` | Repo riêng lẻ trong `workspace` (`D:\AI\OPENCUT`, `D:\AI\IMEJI`, `D:\AI\ttts\textts`, `D:\AI\LINE_OPEN\line_cut`...) | Trước cutover, chạy dây chuyền thật từ repo cũ: `{"layout": "workspace", "workspace": "D:/AI"}` |

```cmd
cd D:\AI\izumi-studio\hub
izumi.cmd doctor          :: kiểm tra môi trường, mỗi lỗi kèm gợi ý sửa
izumi.cmd config init     :: (tùy chọn) ghi izumi.json với đường dẫn repo tìm được, sửa nếu cần
```

Rồi **bấm đúp `start-izumi.cmd`**: bật mọi dịch vụ và mở dashboard. Hoặc từng lệnh:

```cmd
izumi.cmd up                 :: bật tất cả theo thứ tự phụ thuộc
izumi.cmd up lesson_jobs     :: bật lesson_jobs kèm textts, qbank, imeji
izumi.cmd status             :: ● đang chạy  ○ tắt  ◐ đang khởi động  ◆ công cụ CLI
izumi.cmd logs textts -f     :: xem log (chỉ dịch vụ do izumi bật; tự xoay vòng, mặc định 10 MB × 5 bản)
izumi.cmd restart imeji
izumi.cmd down               :: tắt mọi dịch vụ do izumi bật
izumi.cmd repos [--fetch]    :: git status 5 repo; `repos pull` chỉ fast-forward repo sạch
izumi.cmd capacity           :: sức chứa: dung lượng dữ liệu, ổ đĩa, số job so với ngưỡng nâng cấp
izumi.cmd serve --open       :: dashboard http://127.0.0.1:8700
```

### Dựng máy mới, junction, dữ liệu ngoài git

Gộp từ hub cũ `LINE_OPEN\hub` (`hub.py`, `ecosystem.toml`, `setup.ps1`). Hub cũ thôi dùng; cổng 8700 chỉ còn Izumi.

```cmd
powershell -ExecutionPolicy Bypass -File setup.ps1 [-Tools] [-Deps] [-All]  :: máy mới: winget, clone, thư viện, junction
izumi.cmd setup [--deps] [--all] [--dry-run]   :: clone repo còn thiếu (có url), cài thư viện, tạo junction
izumi.cmd link [--status] [--all] [--dry-run]  :: junction ảnh IMEJI/video → OpenCut apps/intro/public
izumi.cmd data                                 :: dữ liệu ngoài git cần mang khi chuyển máy, kèm dung lượng
izumi.cmd data seed --from D:/AI [--all] [--dry-run]  :: chép dữ liệu từ repo cũ vào repo gộp, không ghi đè
izumi.cmd env [--shell sh|dotenv]              :: biến *_URL dùng chung, dạng PowerShell, sh hoặc .env
izumi.cmd mcp-config [--profile video] [--write [PATH]] [--force]  :: sinh .mcp.json (Claude Code) trỏ vào gateway izumi
izumi.cmd contracts [--quick] [-v]             :: đối chiếu registry với code thật (cổng, health, MCP, biến *_URL)
izumi.cmd lessons [report|archive|restore|relocate] ...  :: vòng đời lessons/ của OpenCut (mặc định chỉ báo cáo)
izumi.cmd data seed --from D:/AI --all --move   :: chuyển hẳn: dời dữ liệu, bản repo cũ thắng, giữ *.izumi-old
```

- **`.mcp.json` từ registry** (`izumi/machine.py` > `project_mcp_json`): một server `izumi` (MCP gateway) thay cho
  từng server qbank/textts/imeji/opencut. `--write` ghi vào gốc repo gộp; file có đường dẫn tuyệt đối theo máy nên nằm
  trong `.gitignore`.
- **Hợp đồng registry ↔ code** (`izumi/contracts.py`): đọc mã nguồn, không chạy dịch vụ.
  - `fail`: registry ghi cổng mặc định, route health, lệnh chạy hay file MCP mà code không có (bằng chứng khai báo
    trong `EVIDENCE`; khi dịch vụ đổi cách khai báo thì sửa mẫu ở đó).
  - `warn`: code đọc biến `*_URL` mà registry không cấp, hoặc ghi cứng `127.0.0.1:<cổng>` thay vì đọc biến (bỏ qua
    dòng chỉ dùng làm giá trị dự phòng `os.environ.get("X_URL", "http://...")` và file test).
  - `doctor` chạy bản nhanh (nhóm `contracts`); `tests/test_contracts.py` có test chạy trên code thật của repo gộp.

- **Junction** (`izumi/machine.py` > `DEFAULT_LINKS`, 16 mục): chỉ tạo mới hoặc gỡ junction trỏ sai. Thư mục thật thì
  báo `real_dir` và không đụng; đích chưa có thì báo chép dữ liệu trước. Đường dẫn khai báo bằng `{repo:<khóa>}`, nên
  cùng một danh sách chạy cho cả hai bố cục.
- **Dữ liệu ngoài git** (`DEFAULT_DATA`): database và ảnh IMEJI, bối cảnh Google Flow, model (tải lại được), QBank,
  bài textts, ngân hàng giọng và AivisSpeech trong `%APPDATA%`, video và OAuth YouTube của OpenCut.
- **Khóa bí mật** (`DEFAULT_SECRETS`): `doctor` chỉ báo `GEMINI_API_KEY` trong `.env` của imeji có hay không.
- `izumi.json` thay được cả danh sách bằng khóa `links`, `data`, `secrets`.
- `doctor` có thêm nhóm `links`, `secrets`, và công cụ `bun` (tìm cả `~/.proto/bin`), `cargo`.

Linux/macOS/WSL: dùng `./izumi.sh` thay cho `izumi.cmd`. Thêm `--json` trước lệnh để lấy JSON
(`izumi.cmd --json status`). Cài thành lệnh `izumi`: `pip install -e .`

## Dashboard

`izumi serve` mở `http://127.0.0.1:8700`:

- **Dây chuyền:** job đang chạy, **việc chờ người** (chờ duyệt đăng, bị cách ly sau QC, lỗi) với nút mở
  dashboard OpenCut, quota YouTube hôm nay, ngân sách sinh ảnh imeji.
  Số liệu dùng chung cho mọi tab và tự giãn thời gian làm mới khi nguồn chậm (xem mục "Chịu tải" dưới).
- **Sức chứa:** dung lượng `lessons/`, `assets/`, cache, `.git` từng repo, ổ đĩa còn trống, số job, so với
  ngưỡng trong [docs/SCALING.md](docs/SCALING.md); vượt ngưỡng thì ghi việc nên làm.
- **Dịch vụ:** chấm trạng thái, độ trễ, pid, phụ thuộc; nút bật, khởi động lại, tắt, xem log.
- **Repo:** nhánh, file đang sửa, ahead/behind, commit cuối.
- **AI agent (MCP):** lệnh khai báo MCP gateway cho từng hồ sơ, và khối JSON cho Claude Desktop.
- **Kiểm tra môi trường:** kết quả `doctor`.

API của dashboard (dùng được từ script): xem docstring đầu [izumi/server.py](izumi/server.py). Có reverse
proxy `/svc/<dịch vụ>/<đường dẫn>` để gọi API của mọi dịch vụ qua một cổng.

## Danh mục lệnh (P4): mọi chức năng là một lệnh

Lệnh được gom tự động từ thứ dịch vụ đã có, không khai báo tay ở hub: textts, IMEJI v1, IMEJI v2 từ OpenAPI của
FastAPI (mỗi endpoint một lệnh), `opencut` từ MCP server Rust của nó và từ file khai báo lệnh dòng lệnh
`apps/opencut/izumi.commands.json` (soạn bài: `lesson_check`, `lesson_preview`, `ptc_lesson`, `audio_mix`, `qc_video`...). Thêm endpoint ở IMEJI là có lệnh mới ở mọi nơi
(CLI, MCP, script OpenCut, bảng lệnh trong skill), không viết client tay.

```powershell
hub\izumi.cmd commands                          # danh sách lệnh theo dịch vụ, trạng thái live/cached
hub\izumi.cmd commands -q sfx                   # tìm
hub\izumi.cmd commands imeji_v2.generate_sfx    # schema đầy đủ
hub\izumi.cmd call imeji_v2.list_audio limit=2 kind=music
hub\izumi.cmd call imeji_v2.generate_sfx --json '{"prompt": "door knock", "wait": true}'
hub\izumi.cmd commands --write-skill            # cập nhật bảng lệnh trong skill soan-bai-video
```

- Tên lệnh `<dịch vụ>.<tên hàm của endpoint>` (bỏ tiền tố `api_`); đặt tên khác bằng
  `openapi_extra={"x-izumi-name": ...}`. **Endpoint mới phải có `summary=`** (mô tả cho AI), `izumi contracts` cảnh báo
  lệnh thiếu mô tả.
- Dịch vụ tắt vẫn liệt kê được lệnh (bản nhớ `.izumi/commands.json`); gọi lệnh thì Izumi bật dịch vụ (kèm phụ thuộc).
- Kết quả là JSON; file nhị phân (ảnh, âm thanh) lưu vào `.izumi/downloads/` và trả đường dẫn.
- Mẫu chặn `*publish*`, `*upload*` áp dụng cho danh mục: đăng video luôn qua người duyệt.
- Script Python (OpenCut): `apps/opencut/scripts/izumi_client.py` (`call`, `env`), nạp hub trong cùng tiến trình.
- HTTP: `GET /api/commands`, `GET /api/commands/<lệnh>`, `POST /api/call/<lệnh>` (body = tham số).
- `izumi contracts` kiểm: lệnh code gọi (`call("x.y")`, bảng `_COMMANDS`) có trong danh mục; lệnh có mô tả; bảng lệnh
  trong SKILL.md khớp danh mục.

## AI agent: một MCP server cho cả hệ sinh thái

```bash
# Claude Code (lệnh chính xác cho máy bạn hiện ở dashboard, mục "AI agent")
claude mcp add izumi -e PYTHONPATH="D:/AI/imeji_izumi" -- python -m izumi mcp
```

Claude Desktop: dán khối JSON ở dashboard vào `claude_desktop_config.json`. Thay vì khai báo textts, imeji,
opencut riêng lẻ, agent thấy một server với:

- **Công cụ của hub:** `izumi_status`, `izumi_overview` (việc chờ người, quota, ngân sách), `izumi_capacity`,
  `izumi_start_service`, `izumi_stop_service`, `izumi_service_logs`, `izumi_doctor`, `izumi_repos`,
  `izumi_commands` (tìm lệnh, xem schema, đọc lại danh mục).
- **Công cụ của từng dịch vụ** sinh từ danh mục lệnh (mục trên), tên `<dịch vụ>__<lệnh>`: `textts__generate_dialogue`,
  `imeji_v2__generate_sfx`, `opencut__submit_lesson_job`... Endpoint mới ở dịch vụ thành công cụ ở lần kết nối sau.
- **Tự bật khi cần:** gọi công cụ lúc dịch vụ đang tắt thì Izumi bật dịch vụ trước rồi mới gọi.
- **Chặn:** công cụ có tên khớp `*publish*`, `*upload*` không hiện ra và không gọi được. Thêm mẫu chặn
  trong `izumi.json` (`mcp.deny`, hoặc theo dịch vụ `services.<tên>.mcp.deny` / `allow`).
- Dịch vụ không đọc được danh mục (tắt và chưa có bản nhớ) thì bị bỏ qua, phần còn lại vẫn dùng được; xem bằng
  `izumi_status`. Dịch vụ chưa có danh mục mà có MCP server riêng thì vẫn được gộp như trước.
- QBank không thuộc Izumi (app độc lập, MCP riêng của nó).

**Hồ sơ (profile):** mỗi loại việc chỉ nạp nhóm công cụ cần, để agent đỡ tốn ngữ cảnh và đỡ chọn nhầm
(`izumi mcp --profile <tên>` hoặc biến `IZUMI_MCP_PROFILE`). Đo ngày 2026-11-25 sau P4 (danh mục lệnh, kèm `opencut`):

| Hồ sơ | Nạp | Công cụ | JSON công cụ (ký tự, kèm schema) |
|---|---|---|---|
| `full` (mặc định) | tất cả | 99 | 83.215 |
| `video` | OpenCut, textts, imeji, imeji v2; bỏ việc quản trị | 74 | 66.468 |
| `voice` | textts | 30 | 30.430 |
| `assets` | imeji, imeji v2 | 48 | 32.439 |
| `ops` | chỉ công cụ của hub | 9 | 2.820 |

Thêm/sửa hồ sơ trong `izumi.json` > `mcp.profiles` (`services`, và `allow` theo dịch vụ). Hồ sơ không mở
được công cụ bị chặn.

## Cấu hình `izumi.json`

Không bắt buộc. Mặc định đã đúng cho hệ sinh thái; file này chỉ ghi phần khác trên máy bạn (đã có trong
`.gitignore`). Mẫu: [izumi.example.json](izumi.example.json). Đặt đường dẫn khác bằng biến `IZUMI_CONFIG`.

| Khóa | Ý nghĩa |
|---|---|
| `layout` | `auto` (mặc định), `mono` hoặc `workspace` (xem "Bắt đầu") |
| `workspace` | Thư mục chứa repo riêng lẻ (mặc định: thư mục cạnh repo gộp; bố cục `workspace`: thư mục cha của hub) |
| `links`, `data`, `secrets` | Thay danh sách junction / dữ liệu ngoài git / khóa bí mật mặc định trong `izumi/machine.py` |
| `python` | Python chung (mặc định: python đang chạy izumi) |
| `repos.<repo>` | Đường dẫn repo (tuyệt đối hoặc tương đối với workspace) |
| `services.<tên>` | Ghi đè từng trường: `port`, `python`, `env`, `command`, `depends_on`, `enabled`, `start_timeout`, `mcp`... Tên mới = dịch vụ mới |
| `hub.host`, `hub.port` | Nơi dashboard nghe (mặc định 127.0.0.1:8700) |
| `mcp.deny` | Mẫu tên công cụ bị chặn (mặc định `*publish*`, `*upload*`) |
| `mcp.profiles.<tên>` | Hồ sơ MCP: `services` (danh sách hoặc `"*"`), `allow` (`{dịch vụ: [mẫu]}`), `description` |
| `logs.max_mb`, `logs.keep` | Xoay vòng log dịch vụ (mặc định 10 MB, giữ 5 bản cũ) |
| `limits.<chỉ số>` | Ngưỡng sức chứa: `jobs_total`, `overview_ms`, `mcp_tools`, `git_mb`, `data_gb`, `disk_free_pct` |
| `services.<tên>.data_dirs` | Thư mục dữ liệu cần theo dõi dung lượng (`{nhãn: đường dẫn}`) |

Python của từng dịch vụ, theo thứ tự ưu tiên: `services.<tên>.python` → venv trong repo (`.venv`, `venv`)
→ `python` chung. Trong `command` và `env` dùng được `{python}`, `{host}`, `{port}`, `{url}`, `{repo}`,
`{hub}`, `{exe}`, `{opencut_bin}`. Mọi tiến trình con nhận sẵn `QBANK_URL`, `TEXTTS_URL`, `IMEJI_URL`,
`LESSON_JOBS_URL`, `AIVIS_URL` theo cổng trong registry.

## Chịu tải

Đo bằng `lesson_jobs` thật với 20.000 job, 3 tab dashboard mở trong 40 giây
([tests/bench/measure_hub_polling.py](tests/bench/measure_hub_polling.py)):

| | Trước giai đoạn 0 | Sau giai đoạn 0 |
|---|---|---|
| Lời gọi của dây chuyền chậm hơn 100 ms | 49% | 1,7% |
| Độ trễ p95 của dây chuyền | 1.305 ms | 2 ms |
| `/api/overview` của hub (trung vị) | 2.343 ms | 1 ms (cache) |

Sau giai đoạn 1 bên OpenCut ([PR #1](https://github.com/miyagitaisuki/Opencut/pull/1), chờ merge), Izumi tự
chuyển sang `GET /jobs/summary`: overview 11 ms, độ trễ lớn nhất của dây chuyền 2,6 ms, 0% lời gọi chậm hơn
100 ms. Khi OpenCut chưa có API này, Izumi vẫn chạy như giai đoạn 0 (còn một nhịp chậm ~1,5 giây mỗi lần cache
làm mới).

## An toàn

- Dashboard chỉ nghe `127.0.0.1`. Nghe ngoài máy bắt buộc đặt `IZUMI_TOKEN` (không có thì từ chối chạy);
  khi có token, mọi API cần `Authorization: Bearer <token>`.
- Chống trang web lạ điều khiển hub: kiểm tra `Host`, yêu cầu khác GET phải có header `X-Izumi: 1`.
- Hub không tự gắn token của lesson_jobs. Đăng video vẫn bấm ở dashboard OpenCut.
- `doctor` chỉ báo biến bí mật có hay không, không in giá trị.
- Izumi không tự cài đặt, không tự cập nhật; `repos pull` chỉ `--ff-only` trên repo sạch.

## Mã nguồn

| File | Việc |
|---|---|
| [izumi/registry.py](izumi/registry.py) | Sổ đăng ký: repo, dịch vụ, phụ thuộc, thứ tự bật, biến môi trường |
| [izumi/health.py](izumi/health.py) | Health check song song |
| [izumi/supervisor.py](izumi/supervisor.py) | Bật/tắt tiến trình, pid file, đọc log |
| [izumi/logpump.py](izumi/logpump.py) | Tiến trình chen giữa dịch vụ và file log, xoay vòng theo dung lượng (an toàn trên Windows) |
| [izumi/pipeline.py](izumi/pipeline.py) | Tổng hợp dây chuyền: job, việc chờ người, quota, ngân sách; cache dùng chung |
| [izumi/capacity.py](izumi/capacity.py) | Sức chứa: dung lượng dữ liệu, ổ đĩa, chỉ số so với ngưỡng |
| [izumi/doctor.py](izumi/doctor.py) | Kiểm tra môi trường |
| [izumi/machine.py](izumi/machine.py) | Junction, dữ liệu ngoài git, khóa bí mật, `izumi setup`, `data seed` (gộp từ hub cũ), `.mcp.json` |
| [izumi/contracts.py](izumi/contracts.py) | Hợp đồng registry ↔ code: cổng, health, lệnh, MCP, biến `*_URL`, địa chỉ ghi cứng |
| [setup.ps1](setup.ps1) | Dựng máy Windows mới |
| [izumi/repos.py](izumi/repos.py) | Git status nhiều repo |
| [izumi/server.py](izumi/server.py), [izumi/dashboard.html](izumi/dashboard.html) | Dashboard, API, reverse proxy |
| [izumi/mcp_gateway.py](izumi/mcp_gateway.py) | MCP gateway |
| [docs/RESEARCH.md](docs/RESEARCH.md) | Học hỏi từ dự án tương tự và lý do thiết kế |
| [docs/SCALING.md](docs/SCALING.md) | Khi việc và dữ liệu phình to: số liệu đo, điểm nghẽn, phương án phát triển bền vững |
| [tests/bench/](tests/bench/) | Script đo tải (bơm job giả, đo dashboard) |

Test: `python -m unittest discover -s tests -t .` (dùng dịch vụ và MCP server giả; số lượng ở mục [Số liệu hiện tại](#số-liệu-hiện-tại)).

## Số liệu hiện tại

Đo ngày 2026-11-28 từ code. Đây là nơi duy nhất ghi số hiện tại; số trong "Lịch sử thay đổi" là số tại thời điểm ghi.

| Số liệu | Giá trị | Cách đo lại |
|---|---|---|
| Test hub | 86 | `python -m unittest discover -s tests -t .` (dòng "Ran N tests") |
| Lệnh CLI của OpenCut | 22 | số phần tử `commands` trong `apps/opencut/izumi.commands.json` |
| Lệnh CLI của izumi_blender | 2 | như trên, `packages/izumi_blender/izumi.commands.json` |
| Công cụ của hub (`izumi_*`) | 9 | `izumi/mcp_gateway.py` |
| MCP `imeji` | 19 | số `@mcp.tool()` trong `services/imeji/imeji/mcp_server.py` |
| MCP `textts` | 6 | độ dài `TOOLS` trong `services/textts/ai_tools/mcp_server.py` |
| MCP `qwen-local` | 4 | `tools/qwen_mcp_server.py` |
| Preset `imeji` v2 | 4 ảnh, 6 âm thanh | `PresetStore(config/presets)` |
| Preset `vislib` | BG 34, ACCENT 34, OVERLAY 19, CAMERA 4, THUMBS 7, MOCKUPS 9, CHARACTER_ART 11 | `apps/opencut/scripts/vislib/presets.py` |

Chưa đo (cần dịch vụ chạy hoặc bản nhớ danh mục): số lệnh gom từ OpenAPI, số công cụ MCP của `opencut` (Rust) và của gateway theo hồ sơ.

## Lộ trình

Đã xong: v0.1 (registry, supervisor, doctor, repos, dashboard, MCP gateway) và v0.2 (giai đoạn 0 của
[docs/SCALING.md](docs/SCALING.md): log xoay vòng, cache dùng chung, sức chứa, hồ sơ MCP).

Khả năng mở rộng khi việc và dữ liệu tăng: xem [docs/SCALING.md](docs/SCALING.md) (đo được dashboard làm
chậm dây chuyền khi lên ~20.000 job; lộ trình 4 giai đoạn theo ngưỡng đo).

Hướng tiếp theo, theo thứ tự đề xuất:

1. **(Đề xuất) Chạy thật một tuần trên máy Windows**, ghi lại chỗ vướng (đường dẫn, venv, cổng, thời gian
   khởi động). Không mở tính năng mới khi chưa có số liệu thật, cùng tinh thần "4 cổng" của OpenCut.
2. **Theo dõi sự kiện (event feed):** dashboard hiện dòng thời gian "job X vào cách ly", "Y chờ duyệt",
   có thể đẩy thông báo Windows hoặc webhook (lesson_jobs đã có `/webhook/test`).
3. **Khởi động cùng Windows:** tạo shortcut/Task Scheduler cho `izumi up` khi đăng nhập.
4. **Công thức dây chuyền (recipe):** `izumi run lesson --chapter 193` gói chuỗi QBank → submit job.
   Chỉ làm nếu agent/người hay lặp lại cùng chuỗi gọi; hiện MCP gateway đã cho agent tự nối được.
5. ~~**Kiểm tra lệch hợp đồng**~~: xong ở P2 (`izumi contracts`).

## Lịch sử thay đổi

Ghi theo ngày, từ mới đến cũ.

### 2026-12-08: `contracts` kiểm lệnh chuyển sang Rust (`6994ac5`)

- Lệnh trong `izumi.commands.json` đi qua `scripts/izumi_bin.py` được so lệnh con và cờ với mã clap của `crates/izumi-cli`.

### 2026-11-27: Aoi không chạy lệnh xóa; `mcp-config` thêm `qwen-local`

- `qwen.py`: chặn lệnh `destructive` hoặc tên có `delete/remove/purge/gc/clear/reset/prune/wipe/drop`; từ chối
  công cụ không nằm trong danh sách đã cấp (kể cả khi tắt quyền ra lệnh). Test: `tests/test_qwen.py`.
- `machine.project_mcp_json`: thêm server `qwen-local` nếu có `tools/qwen_mcp_server.py` (commit `621cb94`).

### 2026-11-25: P4 phần 2, nguồn `cli`; hồ sơ `video` gọn hơn

- `commands.py`: nguồn `cli` (file khai báo cạnh mã dịch vụ: tên, mô tả, schema, argv với `{pos}`, `{opt}`, `{flag}`,
  `{repeat}`); tham số `format: path` đổi sang đường dẫn tuyệt đối theo repo; chạy tiến trình con với biến môi trường
  của Izumi, trả JSON nếu script in JSON. Một dịch vụ có nhiều nguồn (`opencut`: `mcp` + `cli`, 30 lệnh).
- `contracts`: file khai báo CLI khớp script (script có thật, lệnh con và cờ có trong mã, tham số khai báo đều dùng).
- Hồ sơ `video`: `allow` theo dịch vụ, bỏ xóa, đề thi, sinh ảnh Gemini tốn tiền, điều khiển SD (74 công cụ, 66 nghìn
  ký tự JSON; `full` 99 công cụ, 83 nghìn).
- Test: thêm 2 test nguồn `cli` (83 test hub đạt).

### 2026-11-25: P4, danh mục lệnh; QBank ra khỏi Izumi

- `izumi/commands.py`: danh mục lệnh gom tự động từ OpenAPI (textts 21, IMEJI 22, IMEJI v2 14 lệnh) và MCP
  (`opencut`, 12 lệnh); bản nhớ `.izumi/commands.json`; gọi lệnh (tự bật dịch vụ, ánh xạ tham số đường dẫn/query/body,
  lưu file nhị phân); bảng Markdown cho skill.
- CLI `izumi commands`, `izumi call`; HTTP `/api/commands`, `/api/call/<lệnh>`; MCP gateway lấy công cụ dịch vụ từ
  danh mục (78 công cụ), thêm `izumi_commands`. `izumi contracts` kiểm lệnh code gọi, mô tả lệnh, bảng lệnh trong
  SKILL.md.
- QBank thành dịch vụ `external` (app độc lập): bỏ repo `demix`, bỏ khỏi `depends_on` của lesson_jobs, `doctor`,
  `contracts`, danh sách dữ liệu, hồ sơ MCP (`exam` thay bằng `voice`). `izumi.json` máy này: bỏ `qbank`,
  `qbank_dev`, `qbank_prod` (bản cũ: `.izumi/izumi.json.bak-p4`).
- `doctor` báo thiếu DLL FFmpeg cạnh `opencut.exe`; danh sách dữ liệu thêm `.cache/media` (FFmpeg ghim để build Rust,
  bị sót khi chuyển hẳn). Đã build `opencut` trong repo gộp.
- Test: thêm `tests/test_commands.py` (6 test); sửa test theo QBank ngoài. 81 test hub đạt.

### 2026-11-25: chạy chuyển hẳn OpenCut + IMEJI
- `lessons relocate --db`: sửa đường dẫn trong DB SQLite (bảng `jobs` của lesson_jobs), có sao lưu; 1 test.
- `data seed --move`: không đụng file git đang theo dõi ở đích; giữ repo tự khai báo (như `qbank_prod`) khi dựng bố
  cục cũ.
- `contracts`: bằng chứng tìm theo `workdir` (repo + cwd), QBank là `app.py`.
- `izumi.json` trên máy này: `layout: mono`, textts ở `D:/AI/ttts/textts`, QBank bản OneDrive, kho lưu trữ lessons.

### 2026-11-25: P3 phần hub, chuẩn bị chuyển hẳn OpenCut + IMEJI
- Nhóm dịch vụ (`group`): `imeji` và `imeji_v2` bật/tắt/khởi động lại cùng nhau (giữ 2 cổng); `lesson_jobs` phụ thuộc
  thêm `imeji_v2`.
- Biến đường dẫn dùng chung (`DEFAULT_SHARED_ENV`, `izumi.json > shared_env`): `IMEJI_ROOT`, `IMEJI_BASE_DIR`,
  `IMEJI_BG_DIR`, `IMEJI_EXE` (khi có), `TEXTTS_OUTPUT_DIR`; cấp cho mọi dịch vụ con và `izumi env`.
- `izumi/lessons.py`, `izumi lessons`: báo cáo, lưu trữ file trung gian của bài đã xong (mp4 trung gian, thư mục xem
  thử; giữ final, thumbnail, nguồn, giọng) vào kho kèm `archive.json`, khôi phục, `relocate` đường dẫn tuyệt đối trong
  JSON (có sao lưu). Mặc định chỉ báo cáo. Trên `D:\AI\OPENCUT\lessons`: 32 bài, 21,3 GB; với `--days 0` lưu trữ
  được 25 bài, 12,2 GB; mặc định 14 ngày thì chưa bài nào đủ tuổi.
- `data seed --move`; danh sách dữ liệu thêm `.env`, `tools/sd_cpp`, `tools/acestep_cpp` của IMEJI và `lessons`,
  `workspace`, `cache`, `.cache/whisper`, `.cache/style_clones` của OpenCut.
- Test: `tests/test_p3.py` (9), thêm 1 test dời ở `test_machine.py`.

### 2026-11-25: P2, registry là nguồn duy nhất cho MCP và biến môi trường; kiểm lệch hợp đồng
- `izumi mcp-config`: sinh `.mcp.json` dạng Claude Code (một server `izumi`, chọn hồ sơ), ghi vào gốc repo gộp
  (`.gitignore`). `izumi env --shell dotenv`.
- `izumi/contracts.py` + `izumi contracts`; `doctor` thêm nhóm `contracts`. Trên code thật: 15 khớp, 0 lệch, 6 cảnh
  báo địa chỉ ghi cứng (aivis 3 file, qbank 5, textts 3, imeji_v2 2, imeji 1, lesson_jobs 1), để sửa lúc cutover vì
  các thư mục đó còn đồng bộ từ repo cũ.
- `tests/test_contracts.py`: 7 test (khớp, lệch cổng/health, thiếu file MCP, địa chỉ ghi cứng, biến lạ, bản nhanh,
  `.mcp.json`) và 1 test trên code thật.
- Chưa làm: gộp các client PTC thành một. Hiện có 4: `services/imeji/imeji/ptc_client.py` (`ImejiClient`, có fallback DB),
  `services/textts/ai_tools/ptc_client.py` (`TexttsClient`, gọi qua `mcp_server.py`), `apps/opencut/scripts/opencut_ptc.py`
  (module hàm 1500 dòng) và `apps/opencut/scripts/line_cut_ptc.py` (chạy CLI). Cả bốn đã sửa trực tiếp được ở repo gộp;
  để một phiên refactor riêng.

### 2026-11-25: P0 của repo gộp izumi-studio, một hub duy nhất
- Izumi chuyển sang `hub/` của izumi-studio (nhập kèm lịch sử 6 commit). Mang theo thay đổi chưa commit của
  `imeji_izumi`: dịch vụ `imeji_v2` (8002) và `IMEJI_V2_URL` cho MCP của imeji.
- Khóa `layout` (`auto`/`mono`/`workspace`) và repo `studio` cho cả repo gộp. `izumi repos` và sức chứa không còn báo
  thư mục con là "không phải git". Ứng viên thư mục mới: `qbank` (demix), `ttts/textts`, `LINE_OPEN/line_cut`.
- Gộp hub cũ `LINE_OPEN\hub` (không có git, trùng cổng 8700): `izumi/machine.py` với `izumi link`, `izumi data`,
  `izumi data seed`, `izumi setup`, `izumi env`; `setup.ps1`; `doctor` thêm nhóm `links`, `secrets`, công cụ `bun`,
  `cargo`. Danh sách junction thêm 3 mục máy đang dùng mà hub cũ chưa ghi: `illustrations`, `imeji-images`, `imeji-audio`.
- Phát hiện: `scenes` (148 file), `avatars/chibi-dialogue`, `avatars/fumi`, `avatars/hana` vừa được OpenCut commit, vừa
  là junction sang IMEJI trên máy. `izumi link` báo `real_dir` và không đụng. Xử lý ở P3.
- `tests/test_machine.py`: 12 test (tạo junction thật, sửa junction trỏ sai, không đụng thư mục thật, chép không ghi
  đè, không lộ giá trị khóa).

### 2026-11-25: giai đoạn 1 bên OpenCut ([Opencut PR #1](https://github.com/miyagitaisuki/Opencut/pull/1), chờ merge)
- OpenCut `lesson_jobs.py`: đọc không giữ khóa ghi, một truy vấn cho mọi chặng, chỉ mục, `GET /jobs/summary`,
  `GET /jobs?status=&limit=&before=&since=`; dashboard OpenCut đồng bộ dần bằng `?since=`; MCP `list_quarantine`
  gọi `?status=quarantine`. Izumi không phải sửa: tự dùng API tóm tắt khi có.
- Đo ở 20.000 job qua hub Izumi, 3 tab, 40 giây: độ trễ lớn nhất của dây chuyền 1.470 ms → 2,6 ms.
- Số liệu đầy đủ: `docs/SCALING.md` mục 4.

### 2026-11-25: v0.2, giai đoạn 0 của phương án chịu tải
- **Log xoay vòng:** dịch vụ chạy qua `izumi/logpump.py` (cách pm2 làm), nó giữ file log và xoay vòng theo
  dung lượng (`logs.max_mb`, `logs.keep`). Không dùng copytruncate vì hỏng file trên Windows. `izumi logs`
  đọc ngược từ cuối file (200.000 dòng: dưới 0,2 s), đọc sang `.1` khi cần; `logs -f` theo được khi file xoay vòng.
- **Cache dùng chung:** `/api/overview` và `izumi_overview` một lúc chỉ tính một lần cho mọi tab/lời gọi;
  thời gian giữ = max(4 s, 10 × thời gian tính), tối đa 60 s. Dashboard hiện số liệu cũ bao lâu.
- **API tóm tắt:** `pipeline` dùng `GET /jobs/summary` nếu OpenCut có (giai đoạn 1), không có thì lùi về
  `GET /jobs` và 5 phút mới thử lại.
- **Sức chứa:** `izumi/capacity.py`, `izumi capacity`, `/api/capacity`, mục "Sức chứa" trên dashboard,
  nhóm `capacity` trong `doctor`, công cụ `izumi_capacity`. Không đi theo symlink/junction khi quét.
- **Hồ sơ MCP:** `izumi mcp --profile full|video|exam|assets|ops`, chỉ bật MCP server con cần thiết.
- Sửa lỗi: `pipeline` gọi cả dịch vụ đã tắt (`enabled: false`); một dịch vụ thiếu chương trình làm dừng cả
  `izumi up`; dashboard hiện 20 dòng việc chờ người (nay 5 dòng, nút "Xem thêm").
- Đo trước/sau ở mức 20.000 job (mục "Chịu tải"). 44 test.

### 2026-11-25: đo tải và phương án phát triển bền vững (`docs/SCALING.md`)
- Bơm 1.000 / 5.000 / 20.000 job giả vào `lesson_jobs` thật. `GET /jobs` (dashboard poll mỗi 5 giây) tăng
  tuyến tính: 81 ms / 7 MB → 1,7 s / 144 MB. Với 20.000 job và 3 tab mở, lời gọi `GET /jobs/<id>` chậm từ
  0,7 ms lên 2,9 s vì `JobStore` giữ khóa chung khi trả toàn bộ danh sách: dashboard làm chậm dây chuyền.
- Các điểm khác: imeji commit 369 MB ảnh vào git; `lessons/` và cache không có vòng đời; 76 công cụ MCP
  ≈ 51.000 ký tự mô tả mỗi phiên agent; log không xoay vòng.
- Chọn phương án A (tiến hóa từng bước, giữ một máy, thư viện chuẩn) với 4 giai đoạn mở theo ngưỡng đo;
  so sánh với B (Postgres/Redis/MinIO) và C (đám mây).
- Thêm `tests/bench/seed_jobs.py` (có chốt chặn xóa nhầm) và `tests/bench/measure_overview.py`.

### 2026-11-25: Izumi v0.1, hub điều khiển hệ sinh thái OpenCut IMEJI
- Nghiên cứu dự án tương tự (Backstage, Docker Compose, pm2/overmind/honcho, Homepage/Uptime Kuma,
  MetaMCP/Docker MCP Gateway/ContextForge, Stability Matrix/Pinokio, gita/mani), ghi ở `docs/RESEARCH.md`.
- Registry mặc định cho aivis, qbank, textts, imeji, lesson_jobs, opencut, line_cut (đọc từ code của các repo:
  cổng, health route, lệnh chạy, lệnh MCP, `QBANK_NO_BROWSER`, `TEXTTS_NO_AUTOSTART`).
- `izumi up/down/restart/status/logs` với thứ tự phụ thuộc, phụ thuộc mềm, pid file, log, in log khi bật lỗi.
- `izumi doctor`, `izumi repos`, `izumi config init`.
- Dashboard `izumi serve` (8700): dịch vụ, dây chuyền (việc chờ người, quota YouTube, ngân sách imeji),
  repo, MCP, doctor; reverse proxy `/svc/<tên>/`; chống CSRF/DNS rebinding, token khi nghe ngoài máy.
- MCP gateway `izumi mcp`: gộp qbank/textts/imeji/opencut, tiền tố `<dịch vụ>__`, chặn `*publish*`/`*upload*`,
  tự bật dịch vụ khi gọi công cụ, 7 công cụ của hub.
- Đã chạy thử với repo thật: bật QBank, imeji, lesson_jobs qua Izumi; gateway gộp 76 công cụ, gọi
  `qbank__bank_stats` thành công, tự bật lại QBank sau khi tắt. 31 test tự động.
