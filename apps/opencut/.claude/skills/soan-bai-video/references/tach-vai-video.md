# Tách vai director / coder

Mục đích: coder dựng **chỉ từ kịch bản**. Chỗ coder dựng lệch ý tưởng là chỗ kịch bản chưa đủ rõ, và director vá kịch bản chứ không trách coder.

| Vai | Được đọc | Không được đọc | Viết ra |
| :--- | :--- | :--- | :--- |
| DIRECTOR | mọi thứ, gồm `docs/KICH-BAN-Y-TUONG-VIDEO.md` (Bible) | — | `y-tuong.md`, `storyboard.json`, `doi-chieu.md` |
| CODER | `storyboard.json`, `build/filtered_api_docs.md`, file của skill soan-bai-video | `y-tuong.md`, `doi-chieu.md`, Bible | `make_visuals.py`, `build/cau-hoi-coder.md` |

**Trước khi làm (cả hai vai): đọc toàn bộ `.agent/rules/video-pipeline.md`** (luật 3 cổng: brief → gate director →
gate coder → DOM audit; Claude Code không tự nạp file này).

Lệnh trạng thái (chạy trong `apps/opencut`, đầu và cuối mỗi lượt):

```
python pipeline/status.py lessons/<ten>
```

hoặc `hub\izumi.cmd call opencut.lesson_status lesson_dir=lessons/<ten>`. Chỉ làm bước mà status báo là của vai mình.

## Chế độ `director <bài>`

1. Chạy status. Nếu bước hiện tại là của CODER và kịch bản đã được duyệt thì gọi coder (mục "Gọi coder").
2. Chưa có `y-tuong.md` thì chạy `python pipeline/status.py lessons/<ten> --init`, rồi điền theo mẫu: Can-do, câu đinh, cảm xúc, ý đồ từng chặng, phương án đã loại, điều lo editor làm sai. Tra Bible để chọn format theo giáo trình. **Hỏi người dùng duyệt `y-tuong.md` trước khi đi tiếp.**
3. `python pipeline/1_get_brief.py lessons/<ten>`.
4. Viết `storyboard.json` theo skill soan-bai-video và `.agent/rules/video-pipeline.md`. Quy tắc riêng của tách vai:
   - Kịch bản phải tự đủ: mô tả hình bằng lời cụ thể; không viết "như ý tưởng", "như đã bàn", không nhắc `y-tuong`.
   - Mỗi cảnh có tiêu chí đạt kiểm được (người xem thấy gì, theo thứ tự nào).
   - **Chọn nền, B-roll, pose, nhạc từ `build/assets.md`** (tự quét thư mục, brief sinh ra); xem mục "Mới thêm gần đây" trước.
   - **Chọn hiệu ứng cho từng cảnh, không để mặc định:** đọc mục 8 của `build/brief.md` (danh mục `overlay` và `accent` hiện có). Trước khi viết JSON, lập nhịp cảm xúc cả bài (cảnh nào hỏi, vỡ lẽ, cảnh báo lỗi, luyện, ăn mừng) rồi gán `overlay`, `accent`, `accent_anchor` theo nhịp đó. Cảnh báo hiệu ứng của gate phải sửa hoặc nêu lý do khi xin duyệt.
   - Ghi rõ chỗ coder được tự do và chỗ phải làm đúng.
   - **Đủ dài trước khi xin duyệt** (mục tiêu > 480 s). Số đo Minna 19: 79 dòng nói chỉ ra 340 s cả intro/outro
     (khi đó khoảng nghỉ giữa câu chỉ 0,4 s). Viết ít nhất 100 dòng nói, gồm một hội thoại tổng hợp 8–10 lượt
     (`dialogue`) và 4 câu đặt câu nhanh (`drills` quiz, `[pause=5000]`). Không hứa thời lượng khi chưa đo sau TTS.
   - Viết `<ten>.script.vi.txt` cùng storyboard; `cue_start`/`cue_end` đếm theo dòng nói, bằng script sinh,
     không đếm tay.
   - Ghi rõ: bảng hiện gì ở câu dẫn mỗi chặng (không để trống); nội dung và độ dài Short; mô tả ảnh cụ thể
     đến chi tiết đúng văn hóa (bố cục, đồ vật phải có, thứ không được có).
   - **Khi giải thích ngữ pháp:** đóng vai giáo viên ngoại ngữ giàu kinh nghiệm theo đúng 10 nguyên tắc trong `soan-bai-video/SKILL.md` (dẫn từ tình huống giao tiếp thực tế & lý do cần học trước khi đưa công thức, hiểu bản chất trước, so sánh với cấu trúc gần nhất đã biết, dùng câu hỏi tu từ *"Tại sao? / Vậy nếu... thì sao? / Điều gì xảy ra khi..."*, có câu cầu nối trước khái niệm mới, văn phong lớp học trực tiếp và câu tóm tắt chuyển ý sau mỗi ý).
5. `python pipeline/2_gate_director.py lessons/<ten>/storyboard.json` đến khi exit 0.
6. Xin người dùng duyệt kịch bản. Duyệt xong thì gọi coder (mục "Gọi coder"). Không tự viết `make_visuals.py`.

## Vai coder (chạy trong subagent `video-coder`)

1. Làm trong `apps/opencut`. Nếu mình không phải subagent `video-coder` (hoặc phiên có `IZUMI_ROLE=coder`) thì
   dừng: hook chỉ chặn file ý tưởng trong hai trường hợp đó.
2. Chạy status. Nếu bước hiện tại không phải `make_visuals` thì dừng và báo đang chờ ai.
3. Chỉ đọc `storyboard.json` và `build/filtered_api_docs.md`, cộng phần dựng của skill soan-bai-video. Không mở, tìm hay đoán nội dung `y-tuong.md`. Nếu hook chặn thì đừng tìm đường vòng.
4. Viết `make_visuals.py`, qua `python pipeline/3_gate_coder.py lessons/<ten>/make_visuals.py`, rồi dựng bằng `python pipeline/4_build.py lessons/<ten>` (`--stage preview` khi chỉ được giao tới preview).
5. Chỗ kịch bản mơ hồ thì chọn cách đơn giản nhất và ghi vào `build/cau-hoi-coder.md` (cảnh, điều chưa rõ, mình đã chọn gì).
6. Chạy status, báo đường dẫn bản dựng và `cau-hoi-coder.md`, rồi dừng. Bước tiếp theo là director đối chiếu.

## Sau khi dựng: director đối chiếu

Chạy lại chế độ director: chép `pipeline/templates/doi-chieu.md` vào bài, xem bản dựng, đọc `build/cau-hoi-coder.md`, ghi từng điểm lệch so với `y-tuong.md` và nơi cần sửa (storyboard, mẫu, hoặc Bible). Điểm lệch lặp lại thì đề xuất đưa vào Bible.

## Gọi coder

Director dùng công cụ Agent với `subagent_type: "video-coder"` (định nghĩa ở `.claude/agents/video-coder.md`
tại gốc repo). **Không dùng `fork`** và không dùng `general-purpose`: fork mang theo ý tưởng, hai loại này
không có hook chặn.

- Prompt chỉ gồm đường dẫn bài, phạm vi (tới preview hay render đủ) và yêu cầu báo cáo. Không tóm tắt ý đồ,
  không giải thích kịch bản: thiếu gì thì sửa `storyboard.json`.
- Mỗi lúc một bài (chung AivisSpeech, GPU và `scripts/vislib/`).
- **Chỉ một bên giữ vai coder.** Trước khi gọi: không còn subagent coder (kể cả ở phiên phụ "btw"), không còn
  phiên coder mở tay, `make_visuals.py` không vừa bị ghi. Kiểm tiến trình có `minna-<N>` trong dòng lệnh; thấy
  bên khác thì hỏi người dùng, không tự tắt.
- `status.py` báo `make_visuals` xong chỉ vì file qua AST; chưa có nghĩa là đã TTS, preview hay render.
- Coder không `cd` ra khỏi `apps/opencut` (dùng subshell `(cd apps/intro && ...)`): hook trong
  `apps/opencut/.claude/settings.json` gọi theo đường dẫn tương đối, đổi thư mục là mọi công cụ bị chặn.
- Coder không đọc README, nên director ghi "Lịch sử thay đổi" sau khi coder báo cáo.
- Render đủ qua `pipeline/4_build.py`, đã gồm intro logo và logo góc.
- Người dùng mặc định cho phép dùng subagent cho bước này, không cần hỏi lại.

Dự phòng khi không gọi được subagent: phiên riêng trong `apps/opencut`:

```powershell
$env:IZUMI_ROLE='coder'; claude "/soan-bai-video coder lessons/<ten>"
```

Trong Command Prompt (cmd) cú pháp khác:

```bat
set "IZUMI_ROLE=coder" && claude "/soan-bai-video coder lessons/<ten>"
```
