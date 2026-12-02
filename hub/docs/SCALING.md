# Izumi khi việc và dữ liệu phình to: đo đạc và phương án phát triển bền vững

Cập nhật: 2026-11-25 (giai đoạn 0 xong; giai đoạn 1 xong code, chờ merge bên OpenCut; xem mục 4). Số liệu đo trên container Linux (Python 3.13) với `lesson_jobs.py` thật của OpenCut,
CSDL được bơm job giả có kích thước giống job thật (kịch bản ~4 KB, 6 chặng).

## 1. Kết luận ngắn

**Bản thân hub trụ được; các điểm nối giữa hub và dữ liệu thì không.** Izumi là tầng điều khiển: nó không
giữ video, ảnh hay câu hỏi, nên số dịch vụ có tăng gấp đôi thì hub vẫn nhẹ. Nhưng có 4 chỗ tăng theo
lượng dữ liệu và sẽ gãy theo thứ tự sau:

| # | Điểm nghẽn | Gãy khi nào (ước tính) | Mức độ |
|---|---|---|---|
| 1 | Dashboard tải **toàn bộ** danh sách job mỗi 5 giây và làm **dây chuyền phải chờ** | ~2.000–5.000 job | Cao: làm chậm cả xưởng video |
| 2 | Dữ liệu nhị phân nằm trong git và đĩa không có vòng đời | imeji `.git` > 1 GB, đĩa render > 200 GB | Cao: khó khôi phục |
| 3 | Dây chuyền chạy **từng job một** trên **một máy** | Khi cần > ~20 video/ngày | Trung bình (đây là trần năng lực, không phải lỗi) |
| 4 | Danh sách công cụ MCP chiếm ngữ cảnh của agent | > ~120 công cụ | Trung bình |
| 5 | Log của dịch vụ không xoay vòng | Vài GB sau vài tháng | Thấp |

Ví như **tháp điều khiển**: tháp vẫn đứng vững khi sân bay đông hơn. Cái gãy là *cách tháp hỏi thông tin*
(gọi đọc lại cả danh sách chuyến bay mỗi 5 giây), *nhà kho hành lý* (không có lịch dọn) và *một đường băng
duy nhất*.

## 2. Số liệu đo

### 2.1 Dashboard đọc toàn bộ job (điểm nghẽn số 1)

Mỗi tab dashboard (của Izumi, và cả `lesson_dashboard.html` của OpenCut, cùng chu kỳ 5 giây) gọi
`GET /jobs`. API này trả **mọi** job kèm kịch bản đầy đủ và đọc chặng của từng job bằng một truy vấn riêng
(N+1 truy vấn), trong khi giữ **khóa chung** `self.lock` của `JobStore`.

| Số job | jobs.db | `GET /jobs` | Dữ liệu mỗi lần poll | `izumi /api/overview` | Lời gọi khác của dây chuyền khi 3 tab đang mở |
|---|---|---|---|---|---|
| 1.000 | 7 MB | 81 ms | 7 MB | 134 ms | không đổi (0,7 ms) |
| 5.000 | 37 MB | 408 ms | 36 MB | 559 ms | |
| 20.000 | 145 MB | 1.692 ms | **144 MB** | 2.315 ms | **0,7 ms → 2.907 ms** |

Hàng cuối là con số đáng lo nhất: với 20.000 job và 3 tab dashboard mở, `GET /jobs/<id>` (lấy một job,
đi qua cùng khóa) chậm từ 0,7 ms lên 2,9 giây, tức khoảng 4.000 lần. Các thao tác ghi trạng thái của chính
dây chuyền cũng xếp hàng sau khóa này. **Dashboard đang làm chậm xưởng video.** Một tab mở cả ngày ở mức
20.000 job kéo khoảng 2,5 TB dữ liệu qua localhost mỗi ngày (144 MB × 17.280 lần poll).

Hình dung: cứ 5 giây lại gọi thủ kho, bắt đọc to cả cuốn sổ 20.000 dòng; trong lúc đọc, không ai được ghi
thêm vào sổ.

**Khi nào chạm mốc:** quota YouTube cho khoảng 6 video/ngày/tài khoản, tức ~2.000 video/năm. Tính cả job
thử (`dry_run`), job retry và Shorts, số job thường gấp 2–3 lần số video, nên **mốc 5.000 job đến trong
khoảng 1–2 năm**, sớm hơn nếu dùng nhiều tài khoản hoặc cắt Shorts tự động (Cổng 4 của OpenCut).

### 2.2 Dữ liệu (điểm nghẽn số 2)

- `imeji/assets`: 369 MB, 517 file ảnh **commit thẳng vào git**. `.git` của bản clone *nông* (chỉ 1 commit)
  đã 354 MB. Git giữ **mọi phiên bản** của mọi file nhị phân mãi mãi: sửa một ảnh 5 MB 10 lần là thêm
  50 MB vĩnh viễn, và mỗi máy mới phải tải lại hết. Giống photocopy cả cuốn album mỗi lần sửa một tấm ảnh.
- `OpenCut/lessons/`: video, wav, cảnh render nằm ngoài git (đúng), nhưng **không có chính sách dọn**:
  file trung gian (cảnh lẻ, wav từng câu) vẫn nằm lại sau khi video đã đăng.
- `jobs.db` lưu nguyên văn kịch bản trong mỗi job (~4 KB × số job), không bao giờ lưu trữ bớt.
- Cache của textts và imeji: tăng mãi, không giới hạn dung lượng.

### 2.3 MCP (điểm nghẽn số 4)

76 công cụ, khoảng 51.000 ký tự (cỡ 15–20 nghìn token) mô tả công cụ được nạp vào ngữ cảnh agent **mỗi
phiên**, trước khi agent làm gì. Lên 200 công cụ thì riêng phần này đã khoảng 45 nghìn token, và agent dễ
chọn nhầm công cụ hơn. Giống đọc cả thực đơn 200 món cho khách trước khi gọi món.

### 2.4 Log (điểm nghẽn số 5)

Log 240 MB: `izumi logs` lấy 200 dòng cuối mất 120 ms (đọc cả file). Vẫn ổn, nhưng file tăng mãi trên đĩa.

## 3. Phương án

### Phương án A ⭐ (đề xuất): tiến hóa từng bước, giữ một máy và thư viện chuẩn, sửa đúng chỗ đã đo

Giữ nguyên quy ước dự án (Python chuẩn, SQLite, chạy trên Windows), chỉ đổi đúng các điểm nghẽn, theo
**ngưỡng đo được** chứ không theo cảm giác. Mỗi giai đoạn chỉ mở khi chạm ngưỡng, cùng tinh thần "4 cổng"
của OpenCut.

- **Ưu:** không thêm phần mềm phải vận hành; ít rủi ro; tiền điện và ổ cứng là chi phí duy nhất; một người
  vẫn bảo trì được.
- **Nhược:** trần năng lực là một máy (xem giai đoạn 3 về cách nâng trần).

### Phương án B: chuyển sang bộ công cụ "chuẩn công nghiệp"

PostgreSQL + Redis/Celery (hàng đợi) + MinIO (kho file) + Prometheus/Grafana (giám sát), đóng gói Docker
Compose.

- **Ưu:** chạy nhiều máy ngay từ đầu, công cụ giám sát mạnh, tài liệu nhiều.
- **Nhược:** 5–6 phần mềm phải cài, cập nhật, sao lưu; khó chạy trên Windows cùng AivisSpeech, GPU và
  Chrome; phá quy ước "chỉ thư viện chuẩn"; viết lại `lesson_jobs.py`. Với một người vận hành, phần lớn thời
  gian sẽ dành cho hạ tầng thay vì bài giảng.
- **Khi nào nên chọn:** có nhóm 3+ người, hoặc cần > 50 video/ngày trên nhiều máy.

### Phương án C: dịch vụ đám mây có quản lý

Ví dụ Postgres + Storage có quản lý (Supabase), kho file kiểu S3 (Cloudflare R2, Backblaze B2), máy GPU thuê
theo giờ để render.

- **Ưu:** không lo ổ cứng hay sao lưu; mở rộng theo nhu cầu.
- **Nhược:** phí hằng tháng; phụ thuộc nhà cung cấp; dữ liệu học viên và giọng đọc rời khỏi máy; vẫn phải giữ
  AivisSpeech ở máy local.
- **Khi nào nên chọn:** chỉ cho **phần lưu trữ lạnh** (bản sao lưu video đã đăng), như một bước trong
  phương án A, không phải toàn bộ hệ thống.

## 4. Lộ trình của phương án A

### Giai đoạn 0: vệ sinh (✅ xong 2026-11-25, Izumi v0.2, chỉ trong repo Izumi)

| Việc | Cách làm | Kết quả đo |
|---|---|---|
| Không để nhiều tab cùng poll | `SharedCache` (`izumi/pipeline.py`): một lúc chỉ tính một lần cho mọi tab và lời gọi MCP; thời gian giữ = max(4 s, 10 × thời gian tính), tối đa 60 s | 20.000 job, 3 tab: lời gọi dây chuyền chậm hơn 100 ms từ 49% còn 1,7%; p95 từ 1.305 ms còn 2 ms |
| Xoay vòng log | `izumi/logpump.py` chen giữa dịch vụ và file log, tự đóng/đổi tên/mở lại (không dùng copytruncate vì hỏng file trên Windows) | Log tối đa `max_mb × (keep + 1)` mỗi dịch vụ (mặc định 60 MB) |
| `tail` đọc từ cuối file | `seek` từ cuối, đọc ngược từng khối 64 KB; đọc sang `.1` khi file vừa xoay vòng | 200.000 dòng: dưới 0,2 s, không phụ thuộc kích thước |
| Theo dõi dung lượng | `izumi/capacity.py`: `izumi capacity`, mục "Sức chứa" trên dashboard, nhóm `capacity` của `doctor`, công cụ `izumi_capacity`; ngưỡng ở mục 5 | Thấy trước khi chạm ngưỡng, kèm việc nên làm |
| Hồ sơ công cụ MCP | `izumi mcp --profile full\|video\|exam\|assets\|ops` chỉ bật MCP server con cần | Ước tính ban đầu 50–70% là quá lạc quan. Đo thật: `video` −37%, `exam` −14%, `assets` −82%, `ops` −96% ký tự mô tả công cụ |
| Sẵn sàng cho giai đoạn 1 | Izumi gọi `GET /jobs/summary` trước; OpenCut chưa có (404) thì lùi về `GET /jobs` và 5 phút mới thử lại | Khi OpenCut thêm API này, Izumi tự dùng, không phải sửa gì |

**Còn lại sau giai đoạn 0:** mỗi lần cache làm mới (ở mức 20.000 job: khoảng 17 giây một lần), hub vẫn tải cả
danh sách và dây chuyền chậm một nhịp ~1,5 giây (độ trễ lớn nhất đo được 1.470 ms). Dashboard gốc của OpenCut
(`lesson_dashboard.html`) vẫn tự poll `GET /jobs` mỗi 5 giây, ngoài tầm của Izumi. Cả hai chỉ hết khi làm
giai đoạn 1.

### Giai đoạn 1: API theo lượng (✅ code xong 2026-11-25, chờ merge: [Opencut PR #1](https://github.com/miyagitaisuki/Opencut/pull/1))

Việc này nằm trong `scripts/lesson_jobs.py` của OpenCut; xếp vào **Cổng 3 (tinh chỉnh theo log)**.

Kết quả đo ở 20.000 job:

| | Sau giai đoạn 0 | Sau giai đoạn 1 |
|---|---|---|
| Izumi lấy số liệu job | `GET /jobs` 1,5 s, 144 MB | `GET /jobs/summary` 19 ms, 0,07 MB (Izumi tự chuyển, không sửa code) |
| Dashboard OpenCut poll mỗi 5 giây | `GET /jobs` 144 MB | `?since=` ~1 ms, 3 KB |
| `GET /jobs/<id>` khi 3 client tải cả danh sách liên tục | 2.907 ms | 5,7 ms (đọc không còn giữ khóa ghi) |
| Qua hub Izumi, 3 tab, 40 giây: độ trễ lớn nhất / lời gọi > 100 ms | 1.470 ms / 1,7% | 2,6 ms / 0% |

Thêm trong lúc làm: truy vấn `?since=` lúc đầu mất 33 ms vì SQLite chọn chỉ mục `created` (quét cả bảng); sắp
xếp theo `updated` khi có `since` đưa về ~1 ms. Bộ lập lịch quota trước đây tải mọi job mỗi 60 giây, nay chỉ đọc
job `waiting_quota`. MCP `list_quarantine` của CLI Rust gọi `?status=quarantine`.

Còn lại cho sau: dashboard OpenCut vẫn vẽ cả 20.000 dòng vào bảng (lần đầu 1,7 s); khi danh sách lớn hơn nữa
nên vẽ theo trang hoặc chỉ vẽ phần đang nhìn thấy (virtual list).

Thiết kế ban đầu:

1. **`GET /jobs/summary`**: `SELECT status, COUNT(*) ... GROUP BY status` cộng danh sách việc chờ người
   (`status IN ('awaiting_approval','quarantine','failed')`, có `LIMIT`). Dashboard chỉ cần vậy.
   Hình dung: bảng tổng hợp treo ở cửa kho, không cần đọc lại cả sổ.
2. **Phân trang + "có gì mới"**: `GET /jobs?status=&limit=50&before=<created>` và `?since=<updated>` chỉ trả
   job thay đổi từ lần trước. Không trả `spec.script` trong danh sách (chỉ trả khi xem một job).
3. **Chỉ mục**: `CREATE INDEX jobs_status_updated ON jobs(status, updated)`; đọc chặng bằng một truy vấn
   `JOIN` thay vì N+1.
4. **Đọc không giữ khóa ghi**: các GET dùng kết nối SQLite chỉ đọc riêng. SQLite ở chế độ WAL cho phép
   đọc song song với ghi, nên dashboard không chặn dây chuyền nữa.
5. Izumi đã dùng API mới nếu có, tự lùi về `GET /jobs` cũ nếu OpenCut chưa cập nhật (tương thích hai chiều).
6. Sửa luôn `lesson_dashboard.html` của OpenCut dùng `summary` + phân trang thay cho poll `GET /jobs`.

Hợp đồng `GET /jobs/summary` mà Izumi đang đọc (`izumi/pipeline.py`, `_from_summary`):

```json
{
  "total": 20000,
  "counts": {"done": 18000, "awaiting_approval": 600, "quarantine": 500, "failed": 580, "running": 1},
  "attention": [{"id": "…", "status": "quarantine", "spec": {"name": "bai-123", "title": "…"}, "error": "…", "updated": 1764000000.0}],
  "recent":    [{"id": "…", "status": "running",    "spec": {"name": "bai-124"}, "updated": 1764000300.0}]
}
```

`counts` đếm bằng `GROUP BY status`; `attention` là job `awaiting_approval`, `quarantine`, `failed` mới nhất trước
(tối đa 20); `recent` là vài job mới cập nhật. Mỗi job trong danh sách có thể ghi `name`/`title` ở cấp ngoài thay
cho `spec`, và **không** kèm `spec.script`.

Kỳ vọng: overview < 50 ms và không phụ thuộc số job; dây chuyền không bị dashboard làm chậm.

### Giai đoạn 2: vòng đời dữ liệu (khi `.git` của imeji > 1 GB hoặc `lessons/` > 200 GB)

1. **Kho theo nội dung (content-addressed storage)**: mỗi file lưu một lần dưới tên là mã băm SHA-256 của
   nó (`store/ab/cd/abcd….png`); file trùng nội dung chỉ lưu một bản. Git chỉ giữ **danh mục** (manifest JSON:
   tên, kích thước, mã băm). Cùng ý tưởng với Git LFS và DVC, nhưng viết bằng thư viện chuẩn, không cần
   máy chủ LFS. Giống nhà kho có mã vạch: hàng trùng mã thì không nhập lại, sổ sách chỉ ghi mã.
   - imeji: chuyển `assets/` sang kho này; kho đặt ở `D:\AI\_store` và đồng bộ sang ổ khác hoặc R2/B2
     (phương án C chỉ cho phần lạnh).
   - Thao tác này đổi lịch sử git của imeji: làm có kế hoạch, sau khi sao lưu, và người dùng xác nhận.
2. **Chính sách giữ lại theo tầng nóng/ấm/lạnh**, `izumi gc` chạy định kỳ, luôn có `--dry-run` liệt kê trước:

   | Tầng | Thời điểm | Giữ | Xóa |
   |---|---|---|---|
   | Nóng | Job đang chạy, chờ duyệt, cách ly | Mọi thứ | Không |
   | Ấm | Đã đăng < 30 ngày | `final.mp4`, `project.json`, thumbnail, QC report | Cảnh lẻ, wav từng câu, bản render trung gian |
   | Lạnh | Đã đăng > 30 ngày | `project.json` + mã băm đầu vào (dựng lại được nhờ cache theo hash), `final.mp4` chuyển sang kho lạnh | Bản `final.mp4` trên ổ chính |

   Vì OpenCut băm đầu vào từng chặng, một bài đã xóa file trung gian vẫn **dựng lại được y hệt** từ
   `project.json`. Đó là lý do xóa an toàn.
3. **Lưu trữ job cũ**: job đã xong > 90 ngày chuyển từ `jobs.db` sang `jobs-archive-<năm>.db` (vẫn tra cứu
   được), giữ `jobs.db` nhỏ.
4. **Giới hạn cache** textts, imeji theo dung lượng (xóa ít dùng nhất, LRU).

### Giai đoạn 3: nhiều máy dựng video (khi thời gian chờ trong hàng > 24 giờ hoặc cần > ~20 video/ngày)

Hiện `lesson_jobs` dựng **từng bài một trên một máy**. Đây là trần năng lực, hub không phá được trần này
một mình. Cách nâng trần mà vẫn giữ phương án A:

1. **Tách "người phát phiếu" và "đầu bếp"**: `lesson_jobs` giữ hàng đợi (người phát phiếu); máy worker
   (đầu bếp) **tự đến lấy việc** qua HTTP: `POST /jobs/lease` nhận một job kèm thời hạn thuê (lease) 10 phút,
   gửi nhịp tim để gia hạn. Worker chết thì hết hạn thuê và job tự quay lại hàng đợi. Không cần Redis hay
   Celery: SQLite ở máy trung tâm vẫn đủ cho vài worker, vì chỉ có một chỗ ghi.
2. **Chia theo loại việc**: chặng `tts` cần AivisSpeech (máy có engine), `render` cần CPU/GPU, `qc` cần
   Whisper. Worker khai báo khả năng (`capabilities: ["render", "gpu"]`), chỉ nhận chặng hợp.
3. **Izumi thành bảng điều khiển nhiều máy**: registry thêm khái niệm `node` (máy), mỗi node chạy
   `izumi agent` nhỏ báo trạng thái và nhận lệnh bật/tắt; dashboard hiện từng máy, job đang chạy ở đâu.
4. File giữa các máy đi qua kho theo nội dung ở giai đoạn 2 (máy nào thiếu thì lấy theo mã băm).
5. **Chỉ khi > 5 worker** hoặc cần nhiều chỗ ghi đồng thời mới chuyển CSDL hàng đợi sang PostgreSQL
   (bước đầu tiên của phương án B, làm từng phần).

### Giai đoạn 4: đo để biết điểm nghẽn tiếp theo (chạy song song mọi giai đoạn)

- Bảng sự kiện `.izumi/events.db` (SQLite): mỗi chặng của mỗi job ghi thời gian bắt đầu/kết thúc, máy chạy,
  có trúng cache không. Dashboard vẽ: thời gian trung bình mỗi chặng, hàng chờ theo ngày, tỷ lệ cache.
- Nhờ đó biết chính xác chặng nào chậm (TTS? render? QC?) trước khi đầu tư thêm máy. **Không tối ưu chỗ
  chưa đo.**

## 5. Bảng ngưỡng: khi nào sang giai đoạn tiếp theo

| Chỉ số (dashboard sẽ hiện) | Ngưỡng | Việc cần làm |
|---|---|---|
| Số job trong `jobs.db` | > 2.000 | Giai đoạn 1 |
| `izumi /api/overview` | > 300 ms | Giai đoạn 1 |
| Số công cụ MCP | > 120 | Dùng hồ sơ MCP hợp việc (đã có từ giai đoạn 0) |
| `.git` của imeji | > 1 GB | Giai đoạn 2: kho theo nội dung |
| `lessons/` hoặc ổ đĩa còn trống | > 200 GB hoặc < 15% | Giai đoạn 2: `izumi gc` |
| Thời gian một job chờ trong hàng | > 24 giờ | Giai đoạn 3: thêm worker |
| Số worker | > 5 | Chuyển hàng đợi sang PostgreSQL |

## 6. Điều không đổi dù quy mô lớn đến đâu

1. **Người vẫn là cổng cuối**: thêm máy, thêm agent cũng không có đường tự đăng video.
2. **Hub không chứa logic nghiệp vụ**: dựng video, giọng, ảnh vẫn nằm trong repo từng dịch vụ.
3. **Dựng lại được từ đầu vào**: nhờ băm đầu vào từng chặng, xóa file trung gian luôn an toàn; đây là nền móng
   để dọn dữ liệu mà không sợ mất.
4. **Đo trước, sửa sau**: mỗi giai đoạn mở theo bảng ngưỡng ở mục 5.

## 7. Cách tái hiện số liệu

Chỉ chạy trên **bản sao** của OpenCut: `seed_jobs.py` xóa mọi job có sẵn trong CSDL.

```bash
izumi down lesson_jobs --only
python tests/bench/seed_jobs.py <bản sao OpenCut>/lessons/_jobs/jobs.db 20000
izumi up lesson_jobs --no-deps
python tests/bench/measure_overview.py --tabs 3          # đo thẳng lesson_jobs
izumi serve &                                             # rồi đo qua hub, giống dashboard thật
python tests/bench/measure_hub_polling.py --tabs 3 --seconds 40
```

Chạy lại sau khi làm giai đoạn 1 để so trước và sau.
