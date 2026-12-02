# Đề xuất Cải tiến Chức năng: Hệ thống `textts` & Luồng Tạo đề JLPT (`textts ↔ QBank`)

**Mục tiêu:** Giúp người dùng (giảng viên) và AI tạo đề sử dụng **dễ dàng, thuận tiện, đầy đủ hơn**, tối ưu cho **chạy tự động hàng loạt (batch/automation)** và đặt **chất lượng & độ chuẩn JLPT tuyệt đối** làm ưu tiên hàng đầu.

---

## 1. Hiện trạng & Điểm nghẽn thực tế đã khảo sát

Qua rà soát mã nguồn `textts` (`tts.py`, `server.py`, `core/`, `gui/src/`, `ai_tools/mcp_server.py`) và hệ thống tool/skill của `textts` MCP & `qbank` MCP, hệ thống đã có nền tảng rất tốt (AivisSpeech offline, cache theo hash, Whisper QC, `ExamRequest` trên `server.py`, quy trình `dry_run` trên QBank). Tuy nhiên, đang tồn tại **5 điểm nghẽn cốt lõi** ảnh hưởng trực tiếp tới chất lượng và khả năng tự động hóa:

| # | Điểm nghẽn thực tế | Bằng chứng trong hệ thống | Tác động |
| --- | --- | --- | --- |
| 1 | **Lệch cú pháp Furigana/Ruby giữa `textts` và `qbank`** | `textts/core/parser.py` (`RUBY_RE`) nhận `漢字{かな}` hoặc `漢字(かな)`; trong khi `qbank` (`create_question.json`) dùng `{漢字\|かな}`. | Copy kịch bản qua lại dễ làm AivisSpeech đọc cả dấu `\|` hoặc đọc sai Kanji, hỏng hiển thị Ruby. |
| 2 | **Lệch phiên bản tool MCP được khai báo** | `textts/ai_tools/mcp_server.py` có **21 tools** (gồm `textts_create_exam`, `readings`, `outputs`, `voice_note`…), nhưng phiên làm việc hiện tại chỉ mới nạp **11 tools** cơ bản. | AI không gọi được `textts_create_exam` hay `textts_add_reading` trực tiếp dù code đã viết sẵn. |
| 3 | **Thiếu cổng kiểm định chuẩn JLPT tự động (JLPT Quality Gate)** | `core/lint.py` chỉ kiểm tra vai, câu trống, file `sfx` và cảnh báo chung có Kanji chưa chú âm; `core/qc.py` chỉ chấm `similarity >= 0.9`. | Chưa tự động bắt lỗi từ vựng/Kanji vượt cấp (N5/N4), lỗi thuật ngữ ngôn ngữ học (`主語`, `反対語`…), đại từ mơ hồ, hay tự động đề xuất sửa cách đọc sai. |
| 4 | **GUI chưa hỗ trợ làm đề thi nghe JLPT & chưa nối QBank** | `gui/src/App.jsx` mới dừng ở soạn hội thoại đơn lẻ và `batchExport` thư mục `.txt`; chưa có UI cho `/api/v1/exam` hay duyệt câu nghe QBank. | Thầy không thể dựng cấu trúc Mondai, chỉnh `think_ms`, nghe lại câu lỗi QC và đẩy thẳng sang QBank trên giao diện. |
| 5 | **Batch/Automation thiếu báo cáo có cấu trúc & cơ chế khôi phục** | `tts.py` (`run_batch`) chỉ in lỗi ra `stderr` và trả mã `1`; `qbank` chưa có `batch_create_questions` / `batch_attach_audio`. | Khi sinh hàng loạt 20–30 câu/bài nghe mà rớt giữa chừng, không có checkpoint/resume, khó truy vết câu lỗi. |

---

## 2. Đề xuất cải tiến cho Người dùng (Thầy — GUI & CLI)

### 2.1. Trình tạo Đề thi Nghe JLPT trực quan (`Exam Builder` trên GUI)
Hiện `server.py` đã có `POST /api/v1/exam` nhưng GUI chưa có giao diện dùng nó. Cần bổ sung workspace/dialog **Tạo đề nghe JLPT**:
- **Cấu trúc theo Mondai chuẩn JLPT (N5–N1):** Thêm/sắp xếp Mondai 1–4 (hoặc tự đặt), tự động điền lời dẫn mẫu chuẩn JLPT theo từng cấp độ, tiếng chuông đầu/cuối (`bell`), khoảng lặng suy nghĩ (`think_ms`) mặc định theo từng dạng Mondai.
- **Nghe thử từng phần & xuất đồng bộ:** Nghe thử riêng từng câu hoặc riêng đoạn dẫn Mondai; xuất trọn gói MP3 + SRT + `timeline.json` + phiếu đề & đáp án HTML có Furigana.
- **Tích hợp sẵn trong GUI cho người không rành CLI:** Chọn nhiều file/câu và bấm xuất 1 lần thay vì phải gõ lệnh `tts.py`.

### 2.2. Bảng Duyệt lỗi Phát âm & Sửa nhanh (`QC Review Panel` trên GUI)
Nâng cấp tính năng `checkPronunciation` (`core/qc.py`) từ một danh sách log thụ động thành **quy trình sửa 1 chạm**:
- Hiển thị song song **Kịch bản gốc** ↔ **Whisper nghe được (`heard`)** ↔ **Điểm khớp (`score`)**, tô đỏ các câu `< 0.9` và bôi đậm âm tiết bị lệch.
- Nút **Nghe riêng câu lỗi** ngay tại dòng đó.
- Nút **Sửa chú âm `漢字{かな}` tại chỗ** hoặc **Lưu vào Từ điển cố định (`readings.yaml` / `aivis_dict.yaml`)** để áp dụng cho mọi bài sau, rồi bấm **Tái tổng hợp đúng câu lỗi** (tận dụng cache theo hash hiện có).

### 2.3. Chuẩn hóa & Chống sai sót ngay khi Soạn thảo (`Live JLPT Linter`)
Mở rộng `core/lint.py` và hiển thị cảnh báo trực tiếp trên `LineTable.jsx` / `Inspector.jsx`:
- **Cảnh báo từ vựng / Kanji vượt cấp độ:** Khi dự án chọn trình độ `N5` hoặc `N4`, tự động đối chiếu với danh sách từ vựng/Kanji chuẩn (hoặc `cumulative_scope` lấy từ QBank) để tô vàng các từ/Kanji vượt cấp.
- **Kiểm tra nhất quán cách đọc:** Cảnh báo nếu cùng một chữ Hán (ví dụ `日本`, `一日`, `何`) xuất hiện 2 lần trong bài nhưng gắn 2 cách đọc khác nhau hoặc một chỗ có `{かな}` một chỗ không.
- **Tự động chuẩn hóa Ruby & Unicode:** Tự động nhận diện và quy đổi qua lại mượt mà giữa `{漢字|かな}` (chuẩn QBank) và `漢字{かな}` (chuẩn `textts`), loại bỏ khoảng trắng thừa, ký tự toàn chiều/nửa chiều (NFKC) gây ngắt giọng sai ở AivisSpeech.

### 2.4. Cầu nối QBank ngay trên GUI (`QBank Bridge`)
- **Duyệt câu nghe trạng thái `nhap`:** Mở danh sách câu nghe từ QBank, nghe thử audio đính kèm, sửa trực tiếp kịch bản/chú âm nếu phát hiện giọng đọc bị ngượng, rồi bấm **Tạo lại audio & Cập nhật lên QBank** (`attach_audio`) chỉ trong một màn hình.

---

## 3. Đề xuất cải tiến cho AI tạo đề (`textts` MCP & `qbank` MCP)

### 3.1. Đồng bộ & Chuẩn hóa Giao thức `textts ↔ qbank`
1. **Thống nhất chuẩn Ruby parser (`textts/core/parser.py` & QBank):**
   - Hỗ trợ nhận diện **cả hai cú pháp** `漢字{かな}` và `{漢字|かな}` ở tầng `parser.py` của `textts`, đồng thời có hàm chuyển đổi chuẩn hóa 2 chiều để AI không bao giờ gặp lỗi đọc ký tự `|` khi lấy kịch bản từ QBank sang `textts` (hoặc ngược lại).
2. **Đồng bộ đủ 21 tools của `textts` MCP (`v2.0.0`):**
   - Đảm bảo cấu hình MCP luôn nạp đủ các tool đã có trong `ai_tools/mcp_server.py` (đặc biệt là `textts_create_exam`, `textts_add_reading`, `textts_list_readings`, `textts_list_outputs`, `textts_get_output`).

### 3.2. Cổng Kiểm định Chất lượng JLPT tự động (`JLPT Quality Gate`) cho AI
Thay vì để AI tự rà bằng mắt thường, cần nhúng sẵn kiểm tra tự động vào cả `textts_check_script` và `qbank` (`create_question`, `import_questions`, `check_duplicates`):
- **Lọc thuật ngữ cấm & lỗi sư phạm (`pedagogical_lint`):** Tự động chặn/cảnh báo nếu câu hỏi chứa thuật ngữ ngôn ngữ học (`主語`, `目的語`, `修飾語`, `品詞`, `活用形`, `機能語`, `反対語`…), hoặc đại từ mơ hồ thiếu ngữ cảnh (`私`, `彼`, `彼女`, `筆者`) theo đúng quy chuẩn biên soạn JLPT.
- **Kiểm tra độ chuẩn cấp độ (`scope_check`):** Khi AI truyền `chapter_id` hoặc `level` (`N5`/`N4`), đối chiếu ngay `audio_script` / `content` với `cumulative_scope` của chương đó; trả về danh sách cụ thể từ vựng/Kanji ngoài phạm vi để AI thay thế hoặc gắn furigana trước khi ghi.
- **Kiểm tra chất lượng phương án nhiễu (`distractor_check`):** Cảnh báo nếu đáp án đúng dài/ngắn bất thường so với 3 đáp án nhiễu, có phương án lặp ý, hoặc thiếu 1 cụm `___` chuẩn ở dạng `DT`.
- **Hậu kiểm âm thanh bắt buộc cho AI (`auto_qc`):** Thêm tham số `qc=true` trong `textts_create_audio` và `textts_create_exam` để tự động chạy Whisper QC ngay sau khi sinh audio, trả về luôn danh sách các câu có `score < 0.9` kèm gợi ý từ điển `readings` để AI tự sửa và tái tạo trước khi báo cáo thầy.

### 3.3. Khép kín luồng `QBank ↔ textts_create_exam` (Audio Đề thi 1 chạm)
Hiện tại `qbank` xuất `.docx` + file audio rời, hoặc `textts_create_exam` tạo audio đề nghe từ kịch bản thô. Cần bổ sung cầu nối 2 chiều:
- **Từ QBank → `textts_create_exam`:** Thêm chế độ (hoặc tool `export_listening_exam` / tham số trong `export_exam`) lấy trực tiếp các câu nghe đã chọn trong một đề thi QBank (theo từng Mondai), tự động chuyển sang cấu trúc `ExamRequest` của `textts` (giữ nguyên giọng nhân vật cố định, tự chèn số câu `1番, 2番...`, tiếng chuông, khoảng lặng `think_ms`) để xuất **1 file MP3 đề nghe hoàn chỉnh + SRT + Timeline** khớp 100% với đề `.docx` vừa xuất.
- **Kiểm tra `audio_engine="aivis"` mặc định an toàn:** Khóa mặc định hoặc cảnh báo cứng nếu automation truyền `voicevox`/`edge` cho câu hỏi JLPT, đảm bảo tuân thủ quy chuẩn chỉ dùng AivisSpeech.

---

## 4. Kiến trúc Chạy tự động hàng loạt (Batch / Automation): Log, Validate & Khôi phục lỗi

Để đáp ứng bối cảnh **chạy tự động hàng loạt** sinh cả bộ đề / hàng chục bài nghe mà không bị "gãy giữa đường" hay lọt lỗi chất lượng:

### 4.1. Tiền kiểm toàn lô (`Pre-flight Validation`) trước khi gọi Engine
- **Trên `tts.py --batch` & `textts_create_exam`:** Chạy `lint + scope_check + kiểm tra AivisSpeech health + kiểm tra đủ giọng/sfx` cho **toàn bộ lô** trước khi tổng hợp câu đầu tiên. Xuất báo cáo lỗi tiền kiểm rõ tới từng file, từng dòng (`L003`) để AI hoặc thầy sửa một lượt.
- **Trên QBank:** Bổ sung `batch_create_questions(items, dry_run=true)` chạy `check_duplicates` + `pedagogical_lint` + `scope_check` cho cả 20–30 câu cùng lúc trước khi ghi bất kỳ câu nào vào database.

### 4.2. Nhật ký có cấu trúc (`Structured Manifest & Run Log`)
Thay vì chỉ in text ra `stderr`:
- Mỗi lần chạy batch sinh ra 1 file **`batch_manifest.json`** (và bản đọc nhanh `.md`) trong thư mục xuất, ghi rõ cho từng item:
  - `item_id` / `file_name`, `status` (`success` | `failed` | `skipped` | `qc_warning`)
  - `qbank_question_id` (nếu có đồng bộ QBank), `audio_path`, `duration_s`
  - `lint_warnings`, `qc_score_min`, `flagged_lines` (những câu Whisper nghe lệch)
  - `error_stage` (`parse` | `lint` | `tts_synth` | `qc` | `qbank_attach`) và `error_detail`

### 4.3. Cơ chế Khôi phục & Chạy tiếp (`Checkpoint & Resume / Idempotency`)
- **Chế độ `--resume` (CLI) / `resume_job_id` (MCP):** Khi lô 30 bài/câu bị lỗi ở mục thứ 18 (ví dụ AivisSpeech bị treo hoặc mất kết nối), lần chạy tiếp theo đọc `batch_manifest.json`, **tự động bỏ qua** các mục đã `success` (hoặc tái sử dụng cache theo hash), chỉ chạy lại các mục `failed` / `pending`.
- **Tự động khôi phục Engine (`Auto-recover`):** Nếu AivisSpeech API trả lỗi timeout hoặc sập giữa lô, worker tự thử khởi động lại process/chờ health check tối đa N lần (backoff) trước khi đánh dấu mục đó `failed` và đi tiếp mục sau.
- **Khóa chống trùng lặp (`Idempotency Key`):** Khi AI gọi `batch_create_questions` lại sau sự cố mạng, dùng `idempotency_key` (theo mã đề/chương + nội dung hash) để tránh tạo đúp câu hỏi trong QBank.

---

## 5. Xếp hạng Ưu tiên & Lộ trình Triển khai

Xếp hạng theo tiêu chí: **Chất lượng & Độ chuẩn JLPT tuyệt đối là ưu tiên số 1**, sau đó đến độ ổn định khi chạy batch và sự tiện lợi trên GUI.

| Mức ưu tiên | Hạng mục cải tiến | Đối tượng hưởng lợi | Tác động tới Chất lượng & Chuẩn JLPT |
| --- | --- | --- | --- |
| **P0 — Bắt buộc làm ngay** | **1. Thống nhất cú pháp Ruby (`漢字{かな}` ↔ `{漢字\|かな}`)** giữa `textts` và `qbank` | Người dùng & AI | Ngăn chặn triệt để lỗi đọc sai Kanji / đọc lọt ký tự `\|` khi liên thông hai hệ thống. |
| **P0 — Bắt buộc làm ngay** | **2. Cổng kiểm định JLPT (`JLPT Quality Gate`):** kiểm tra từ/Kanji vượt cấp (`cumulative_scope`), cấm thuật ngữ ngôn ngữ học, kiểm tra nhất quán cách đọc | Người dùng & AI | Đảm bảo đầu ra chuẩn cấp độ N5/N4, loại bỏ lỗi sư phạm ngay trước khi sinh audio hoặc lưu QBank. |
| **P0 — Bắt buộc làm ngay** | **3. Hậu kiểm Whisper `auto_qc` tích hợp sẵn** vào MCP (`textts_create_audio` / `textts_create_exam`) & `--batch` | AI & Người dùng | Tự động phát hiện câu đọc sai/nuốt chữ hàng loạt thay vì để lọt vào đề thi thật. |
| **P1 — Ưu tiên cao** | **4. Đồng bộ đủ 21 tools `textts` MCP (`v2.0.0`)** + khóa mặc định `audio_engine="aivis"` | AI tạo đề | Mở khóa `textts_create_exam`, `textts_add_reading`, quản lý `outputs` ngay trong luồng MCP. |
| **P1 — Ưu tiên cao** | **5. Batch Manifest (`batch_manifest.json`) + `--resume` + Pre-flight Validation** cho `tts.py` và `batch_create_questions` cho QBank | AI (Automation) & Người dùng | Chạy lô 20–50 câu/bài an toàn tuyệt đối, không trùng dữ liệu, lỗi ở đâu khôi phục đúng ở đó. |
| **P2 — Trung bình** | **6. `QC Review Panel` trên GUI** (nghe câu đỏ, sửa chú âm / lưu `readings.yaml` 1 chạm, tái tổng hợp) | Người dùng (Thầy) | Rút ngắn 80% thời gian thầy kiểm tra và sửa lỗi phát âm thủ công. |
| **P2 — Trung bình** | **7. `Exam Builder` trên GUI** (giao diện trực quan cho `/api/v1/exam`) | Người dùng (Thầy) | Giúp thầy tự dựng đề nghe Mondai hoàn chỉnh trên GUI mà không cần viết JSON/CLI. |
| **P3 — Mở rộng** | **8. Cầu nối `QBank ↔ textts_create_exam` & `QBank Bridge` trên GUI** | Người dùng & AI | Liên thông khép kín 1 chạm từ ngân hàng câu hỏi QBank ra file MP3 đề thi nghe JLPT hoàn chỉnh. |

---

### Đề xuất lộ trình 3 chặng
- **Chặng 1 (Gia cố Chất lượng & Đồng bộ — P0 + P1.4):** Sửa `parser.py` nhận cả 2 chuẩn Ruby; đồng bộ đủ 21 tools `textts` MCP; xây dựng `JLPT Quality Gate` (`pedagogical_lint` + `scope_check` + `auto_qc`).
- **Chặng 2 (Tự động hóa Hàng loạt An toàn — P1.5):** Hoàn thiện `batch_manifest.json`, `--resume`, Pre-flight check trên `textts` và `batch_create_questions` / `idempotency_key` trên `qbank`.
- **Chặng 3 (Nâng cấp Trải nghiệm Thầy trên GUI — P2 + P3):** Thêm `QC Review Panel`, `Exam Builder` và cầu nối `QBank ↔ textts_create_exam`.
