# Tách vai director / coder (chuẩn Chặng 8+, thuần Rust)

Mục đích: coder dựng **chỉ từ kịch bản**. Chỗ coder dựng lệch ý tưởng là chỗ kịch bản chưa đủ rõ, và director vá kịch bản chứ không trách coder.

Hai vai có skill riêng ở gốc repo, đọc trước khi làm: `.claude/skills/director/SKILL.md` và `.claude/skills/coder/SKILL.md` (kèm `references/`). File này chỉ giữ ranh giới giữa hai vai và cách gọi coder. Đường mặc định theo `CLAUDE.md` gốc mục 10 là Nagi (Gemini App) trên Drive; bản Local dưới đây dùng khi thầy giao vai cho phiên Claude Code.

| Vai | Được đọc | Không được đọc | Viết ra |
| :--- | :--- | :--- | :--- |
| DIRECTOR | mọi thứ, gồm `docs/KICH-BAN-Y-TUONG-VIDEO.md` (Bible) | — | `project.yaml`, `y-tuong.md`, `storyboard.json`, `<ten>.script.vi.txt`, `blender_shots/*.json`, `doi-chieu.md`, `<ten>.description.txt` |
| CODER | `project.yaml`, `storyboard.json`, `<ten>.script.vi.txt`, `build/filtered_api_docs.md` (nếu có), file của skill `coder` | `y-tuong.md`, `doi-chieu.md`, Bible, mục lịch sử README | `visuals.toml`, `custom_scenes/*.tsx`, `build/cau-hoi-coder.md` |

**Trước khi làm (cả hai vai): đọc toàn bộ `.agent/rules/video-pipeline.md`** (luật các cổng; Claude Code không tự nạp file này). Mọi lệnh chạy từ `apps/opencut` bằng `D:\AI\izumi-studio-rust\target\release\izumi.exe` (gọi tắt `izumi`). Không có lệnh Python trong quy trình này: `make_visuals.py`, `pipeline/status.py`, `1_get_brief.py`, `2_gate_director.py`, `3_gate_coder.py` đã khai tử; gặp trong tài liệu cũ thì bỏ qua.

Xem trạng thái bài: `izumi pipeline build lessons/<ten> --list-steps` (các bước) và `izumi sync verify lessons/<ten>` (hash + nhật ký duyệt trong `handoff.json`). Chỉ làm bước của vai mình.

## Chế độ `director <bài>`

1. Đọc `.claude/skills/director/SKILL.md` và 2 file `references/` của nó.
2. Chưa có `y-tuong.md` thì chép `pipeline/templates/y-tuong.md` vào bài rồi điền: Can-do, câu đinh, cảm xúc, ý đồ từng chặng, phương án đã loại, điều lo editor làm sai. Tra Bible để chọn format theo giáo trình. **Hỏi người dùng duyệt `y-tuong.md` trước khi đi tiếp.**
3. Viết `storyboard.json` và `<ten>.script.vi.txt` theo skill `soan-bai-video` và `.agent/rules/video-pipeline.md`. Quy tắc riêng của tách vai:
   - Kịch bản phải tự đủ: mô tả hình bằng lời cụ thể; không viết "như ý tưởng", "như đã bàn", không nhắc `y-tuong`.
   - Mỗi cảnh có tiêu chí đạt kiểm được (người xem thấy gì, theo thứ tự nào).
   - **Chọn nền, B-roll, pose, nhạc từ danh mục tài sản có thật:** `lessons/<ten>/build/assets.md` nếu có, hoặc `izumi vislib assets`; xem mục "Mới thêm gần đây" trước.
   - **Chọn hiệu ứng cho từng cảnh, không để mặc định:** lập nhịp cảm xúc cả bài (cảnh nào hỏi, vỡ lẽ, cảnh báo lỗi, luyện, ăn mừng) rồi gán `overlay` (16 tên hợp lệ ở `crates/izumi-gate/src/presets.rs`), `accent`, `accent_anchor` theo nhịp đó. Cảnh báo hiệu ứng của gate phải sửa hoặc nêu lý do khi xin duyệt.
   - **Hợp đồng tài sản:** `asset_contract` chỉ là bảng kiểm đếm; `image_prompt`/`image_prompts`/`sfx_prompts` (kèm `scene_id`) đặt trong từng cảnh của `scenes[]` để `izumi pipeline assets2b` đọc.
   - Ghi rõ chỗ coder được tự do và chỗ phải làm đúng.
   - **Đủ dài trước khi xin duyệt** (mục tiêu > 480 s). Số đo Minna 19: 79 dòng nói chỉ ra 340 s cả intro/outro (khi đó khoảng nghỉ giữa câu chỉ 0,4 s). Viết ít nhất 100 dòng nói, gồm một hội thoại tổng hợp 8–10 lượt (`dialogue`) và 4 câu đặt câu nhanh (`drills` quiz, `[pause=5000]`). Không hứa thời lượng khi chưa đo sau TTS.
   - `cue_start`/`cue_end` đếm theo dòng nói bằng công cụ, không đếm tay.
   - Ghi rõ: bảng hiện gì ở câu dẫn mỗi chặng (không để trống); nội dung và độ dài Short; mô tả ảnh cụ thể đến chi tiết đúng văn hóa (bố cục, đồ vật phải có, thứ không được có).
   - **Khi giải thích ngữ pháp:** đóng vai giáo viên ngoại ngữ giàu kinh nghiệm theo đúng 10 nguyên tắc trong `soan-bai-video/SKILL.md` (dẫn từ tình huống giao tiếp thực tế & lý do cần học trước khi đưa công thức, hiểu bản chất trước, so sánh với cấu trúc gần nhất đã biết, dùng câu hỏi tu từ *"Tại sao? / Vậy nếu... thì sao? / Điều gì xảy ra khi..."*, có câu cầu nối trước khái niệm mới, văn phong lớp học trực tiếp và câu tóm tắt chuyển ý sau mỗi ý).
4. Chạy `izumi gate director lessons/<ten> --json --strict` và `izumi pipeline assets2b lessons/<ten> --dry-run` (phải `has_requests=true` khi có ảnh AI/SFX) đến khi sạch.
5. Xin người dùng duyệt kịch bản. **Hash duyệt `build/.approved_hash` là quyền của người dùng**: chỉ ghi sau khi họ nói rõ đã duyệt `storyboard.json`. Duyệt xong thì gọi coder (mục "Gọi coder"). Director không tự viết `visuals.toml`.

## Vai coder (chạy trong subagent `video-coder`)

1. Làm trong `apps/opencut`. Nếu mình không phải subagent `video-coder` (hoặc phiên có `IZUMI_ROLE=coder`) thì dừng: hook chỉ chặn file ý tưởng trong hai trường hợp đó.
2. Đọc `.claude/skills/coder/SKILL.md` và 2 file `references/` của nó. Kiểm đủ bộ 3 đầu vào (`project.yaml`, `storyboard.json`, `<ten>.script.vi.txt`); thiếu thì dừng báo.
3. Không mở, tìm hay đoán nội dung `y-tuong.md`. Nếu hook chặn thì đừng tìm đường vòng.
4. Viết `visuals.toml` (`schema = "izumi.visuals.toml/1"`) và `custom_scenes/*.tsx`, rồi chạy 4-Test Gate thật: `izumi gate director`, `izumi gate coder` (`approve-tsx --yes` chỉ sau khi người dùng duyệt TSX), `bunx tsc --noEmit` trong `apps/intro`, `izumi pipeline build lessons/<ten> --visuals toml --stage preview`. Dựng đủ chỉ khi được giao: `izumi pipeline build lessons/<ten> --visuals toml`.
5. Chỗ kịch bản mơ hồ thì chọn cách đơn giản nhất và ghi vào `build/cau-hoi-coder.md` (cảnh, điều chưa rõ, mình đã chọn gì). Không tự sửa `storyboard.json`; lỗi từ storyboard hay engine thì dừng báo nguyên văn.
6. Báo đường dẫn bản dựng, kết quả thật từng cổng và `cau-hoi-coder.md`, rồi dừng. Bước tiếp theo là director đối chiếu.

## Sau khi dựng: director đối chiếu

Chạy lại chế độ director: chép `pipeline/templates/doi-chieu.md` vào bài, xem bản dựng, đọc `build/cau-hoi-coder.md`, ghi từng điểm lệch so với `y-tuong.md` và nơi cần sửa (storyboard, mẫu, hoặc Bible). Điểm lệch lặp lại thì đề xuất đưa vào Bible.

## Gọi coder

Director dùng công cụ Agent với `subagent_type: "video-coder"` (định nghĩa ở `.claude/agents/video-coder.md` tại gốc repo). **Không dùng `fork`** và không dùng `general-purpose`: fork mang theo ý tưởng, hai loại này không có hook chặn.

- Prompt chỉ gồm đường dẫn bài, phạm vi (tới preview hay render đủ) và yêu cầu báo cáo. Không tóm tắt ý đồ, không giải thích kịch bản: thiếu gì thì sửa `storyboard.json`.
- Mỗi lúc một bài (chung AivisSpeech và GPU).
- **Chỉ một bên giữ vai coder.** Trước khi gọi: không còn subagent coder (kể cả ở phiên phụ "btw"), không còn phiên coder mở tay, `visuals.toml` không vừa bị ghi. Kiểm tiến trình có tên bài trong dòng lệnh; thấy bên khác thì hỏi người dùng, không tự tắt.
- Trạng thái bài báo bước coder xong chỉ vì file qua gate; chưa có nghĩa là đã TTS, preview hay render.
- Coder không `cd` ra khỏi `apps/opencut` (dùng subshell `(cd apps/intro && ...)`): hook trong `apps/opencut/.claude/settings.json` gọi theo đường dẫn tương đối, đổi thư mục là mọi công cụ bị chặn.
- Coder không đọc README, nên director ghi "Lịch sử thay đổi" sau khi coder báo cáo.
- Render đủ qua `izumi pipeline build`, đã gồm intro logo và logo góc. Trước khi render: tắt `llama-server`/Ollama và `imeji_v2` (RAM 16 GB).
- Người dùng mặc định cho phép dùng subagent cho bước này, không cần hỏi lại.

Dự phòng khi không gọi được subagent: phiên riêng trong `apps/opencut`:

```powershell
$env:IZUMI_ROLE='coder'; claude "/coder lessons/<ten>"
```

Trong Command Prompt (cmd) cú pháp khác:

```bat
set "IZUMI_ROLE=coder" && claude "/coder lessons/<ten>"
```
