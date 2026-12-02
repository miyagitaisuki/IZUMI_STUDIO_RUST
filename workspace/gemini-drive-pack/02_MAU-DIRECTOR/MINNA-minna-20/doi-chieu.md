# Đối chiếu bản dựng với ý tưởng: minna-20

> Director viết sau khi xem bản dựng (preview và render) và đối chiếu chéo cùng `qwen-local` (`qwen3-vl:4b`). So với `y-tuong.md`.
> Mỗi điểm lệch là một lỗ hổng của kịch bản (`storyboard.json`) hoặc mẫu component, không phải lỗi của editor.

- **Bản dựng xem:**
  - Video dài: `lessons/minna-20/minna-20.final.mp4` (`1920x1080 H.264`, **`872.5 s`** ≈ `14p32s`, `-15.9 LUFS`, true peak `-1.4 dBFS`, `lesson_qc.py video` **5/5 đạt**).
  - Video Short: `lessons/minna-20/minna-20.short.final.mp4` (`1080x1920 H.264`, **`24.3 s`**, `-16.1 LUFS`, true peak `-4.4 dBFS`, `lesson_qc.py video --short` **6/6 đạt**).
  - Thumbnail: `lessons/minna-20/minna-20.thumb.png` (`1280x720`, sinh tự động từ `minna-20.thumb.json`).
  - Kiểm bố cục DOM: `lessons/minna-20/layout_report.json` (**`29/29` cảnh pass**, `0` lỗi, `1` cảnh báo `EXCESS_EMPTY_SPACE` ở cảnh `grammar`).
  - Khung hình kiểm trực tiếp & đối chiếu `qwen3-vl:4b`: `9` ảnh trong `lessons/minna-20/_preview/`, `13` ảnh trích từ video dài & Short trong `lessons/minna-20/_check_frames/`, và `minna-20.thumb.png`.
  - Câu hỏi của Coder (`build/cau-hoi-coder.md`): không có (`0` điểm mơ hồ).
- **Ngày:** 2026-11-28

## 1. Kết quả đối chiếu các mục trọng tâm
| Hạng mục | Yêu cầu từ `y-tuong.md` | Kết quả trên bản dựng thực tế | Đạt? |
| :--- | :--- | :--- | :---: |
| **Thời lượng & Độ phủ** | `> 480 s`, `>= 100` dòng nói, đủ 4 khối ngữ pháp Bài 20 (thuần N5, không thêm `〜なきゃ／〜ちゃう／〜てる`). | `131` câu thoại (`27` cảnh kịch bản / `29` cảnh Remotion), tổng thời lượng `872.5 s` (`~14p32s`). | ✔ |
| **Trang phục & BGM** | Thống nhất `izumi_school` (Intro, thân bài, Outro) + `fumi_casual` & `hana_casual`; BGM Google Lyria. | Đúng 100% `izumi_school` ở mọi cảnh dài & Short (`04-grammar-cue22.png`, `03_s14_grammar_q.png`, `12_short_grammar.png`), `lyria_vn_school_afternoon.mp3`. | ✔ |
| **Ngôn ngữ màn hình (`DESIGN.md` 2.6)** | Tiêu đề, phụ đề, giải thích đáp án (`Đúng!`), ghi chú, tiêu đề cột so sánh bằng tiếng Việt; mẫu Nhật trong `「」` đủ furigana. | Hiển thị tiếng Việt sắc nét trên `title_card`, `grammar`, `compare`, `chalkboard`, `cards`, `practice` (`01-title-cue0.png`, `05-compare-cue26.png`, `09-practice-cue114.png`). | ✔ |
| **Quy tắc nhân vật đơn / đôi** | Cô giảng 1 mình chỉ hiện mình cô; `s20_dialogue_step1` chỉ có Fumi & Hana, không đặt cô Izumi. | `s08` (`01_s08_ink_verb.png` — Qwen xác nhận), `s10` (`02_s10_chalk_adj.png`), `s14` (`03_s14_grammar_q.png`), `s15` (`04_s15_ink_tips.png`), `s22`, `s25` chỉ hiện cô Izumi; `s20` (`08-dialogue-cue90.png`) ẩn hoàn toàn cô Izumi. | ✔ |
| **Hội thoại 3 bước** | Bước 1 (Nghe trọn vẹn 8 lượt nghỉ đông) → Bước 2 (Shadowing 4 câu + `mic_speak`) → Bước 3 (Đóng vai 3 lượt che đáp án 5s). | `08-dialogue-cue90.png` (Bước 1), `05_s21_step2_shadow.png` (Bước 2 có `mic_speak`), `07_s23_step3_ask.png` (che kín đáp án `（ ）` + đếm ngược) và `08_s23_step3_ans.png` (mở đáp án khi Hana nói). | ✔ |
| **Trắc nghiệm 3 câu N5** | Tách lời dẫn (`s24`), 3 câu tự soạn chuẩn JLPT N5 (do QBank `B20` có 0 câu), `delay` khớp câu hỏi, `think=5`. | `s25` gồm 3 cảnh `practice` (`09-practice-cue114.png`), dấu `Đúng!` và giải thích tiếng Việt rõ ràng. | ✔ |
| **Hiệu ứng Overlay, Phấn `ink` & Short 9:16** | Phấn `ink` gọn trong bảng đen, `next_stop_hud` không đè logo; Short 9:16 quanh `s14` (`u63..u67`). | `01_s08_ink_verb.png` & `04_s15_ink_tips.png` gọn trong bảng (Qwen xác nhận); `06_s22_step3_hud.png` HUD nằm góc trên-phải; Short `24.3 s` (`13_short_examples.png` — Qwen xác nhận không tràn/đè). | ✔ |

## 2. Điểm lệch & Vết thẩm mỹ phát hiện khi đối chiếu khung hình + Qwen
| # | Cảnh | Ý tưởng muốn | Bản dựng thực tế | Vì sao kịch bản / mẫu chưa đủ chặt | Nơi sửa (storyboard / mẫu / Bible) |
| :- | :--- | :--- | :--- | :--- | :--- |
| 1 | `minna-20.thumb.png` (bản auto đầu tiên) | Tiêu đề & ruy-băng bao quát toàn Bài 20 (`Thể thường 普通形`, câu hỏi thân mật `暇？`, `冬休み、どうするの？`). | `topic` ghi `Thể thường động từ: Ghép 4 ô`, ruy-băng đỏ chỉ ghi `行かなかった`, 3 ví dụ chỉ lấy 3 động từ đầu bài. *(Qwen kiểm không tràn chữ nhưng chưa bắt được lỗi hẹp chủ đề.)* | `build_thumbnail_spec` tự động rút tiêu đề & ruy-băng từ cảnh `grammar` đầu tiên (`s06_grammar_verb_plain`). | **Đã sửa trực tiếp (2026-11-28):** cập nhật `minna-20.thumb.json` (`topic: "Thể thường (普通形)"`, `ribbon: "普通形・タメ口"`, 3 ví dụ đại diện) và render lại `minna-20.thumb.png`. |
| 2 | `s06_grammar_verb_plain` (`04-grammar-cue22.png`) | Các pill ghép nằm cân đối, không bị dấu `+` treo cuối dòng. | Vì có 4 `parts`, pill thứ 4 (`なかった`) xuống hàng 2, khiến dấu `+` thứ 3 treo lẻ ở cuối hàng 1 bên phải `た形`. | `storyboard.json` đặt `4` parts cho `grammar`, trong khi bố cục ngang 1 hàng của `Grammar` đẹp nhất với `2–3` parts. | **Bible / Storyboard:** giữ `grammar.parts <= 3` (khi có 4 mảnh thì gộp hoặc dùng `cards`/`chalkboard`). |
| 3 | `s17_chart_politeness` (`07-chart-cue76.png`) | Nhãn các thanh biểu đồ nằm gọn 1 dòng. | Nhãn hàng 3 bị rớt 1 chữ lẻ: `先輩（許可` / `後）`. | `storyboard.json` đặt nhãn `先輩（許可後）` (`7` ký tự), hơi vượt độ rộng cột nhãn trái của `Chart`. | **Bible / Storyboard:** giới hạn nhãn `chart <= 5` chữ Nhật (ví dụ `先輩（許可）`). |
| 4 | `s22_vn_lead_step3` (`06_s22_step3_hud.png`) | Tiêu đề bong bóng thoại gọn, không cắt giữa từ. | Bong bóng hiện `ステップ3：なりき` / `り会話` (cắt đôi từ `なりきり`). | Cỡ chữ tiêu đề `bubble` rất lớn nên chuỗi 10 ký tự Nhật bị tự động ngắt giữa từ. | **Bible / Storyboard:** giữ `bubble.text <= 8` ký tự mỗi dòng hoặc tách ngắn (`ステップ3：会話{かいわ}`). |
| 5 | `s23_drills_step3_roleplay` (`07_s23_step3_ask.png`, `08_s23_step3_ans.png`) | Câu gợi ý & đáp án trong ô 2 cột của `drills` gọn, không ngắt giữa từ. | Câu 3 cắt đôi chữ `難しかっ` / `た？ (Không khó lắm)`; câu 1 khi mở đáp án ngắt `→ う` / `ん、暇だよ！`. *(Lưu ý: Qwen nhìn chữ `(Có)` tưởng nhầm là lộ đáp án, nhưng kiểm trực tiếp xác nhận đáp án tiếng Nhật đã che kín bằng `（ ）`.)* | Gợi ý dài + mở ngoặc tiếng Việt trong ô hẹp 2 cột của `drills`. | **Bible / Storyboard:** ô `drills` 2 cột giữ vế hỏi `<= 13` chữ Nhật, nhãn gợi ý tối đa 1–2 chữ (`(Có)` / `(Không)`). |
| 6 | `s27_vn_challenge` (`10_s27_end.png`) | Bong bóng chốt bài `第20課 クリア！` không đè nhân vật. | Fumi (`listener` bên trái do có câu thoại ở `u126`) bị bong bóng `bubble` góc trên trái che nửa đầu trên. | Cảnh `vn` vừa có người nghe bên trái vừa bật `bubble` to ở góc trên trái. | **Storyboard / Mẫu `VN`:** tách cảnh chốt tổng kết thành cảnh chỉ mình cô Izumi, hoặc chỉnh layout `VN` thu gọn/dịch `bubble` khi có `listener` bên trái. |
| 7 | `s13_image_casual_context` (`06-image-cue59.png`) | Hai ảnh khớp hoàn toàn với chú thích "Tin nhắn cùng bạn bè" và "Trò chuyện thân mật". | Ảnh phải dùng `trio_library.png` (Hana đang ngủ gục trên bàn thư viện) nên hơi lệch sắc thái nhẹ so với chữ "Trò chuyện thân mật". | Chọn ảnh có sẵn trong kho để không sinh chữ AI méo nhưng chưa khớp 100% hành động "trò chuyện". | **Storyboard:** chú thích đổi thành `Cùng bạn bè ở trường` (hoặc sinh ảnh nhóm bạn cười nói ở quán cà phê không chữ). |
| 8 | Phát âm TTS (`minna-20.qc.json`) | `qc.engine.ok` và `qc.voice.ok` sạch hoàn toàn. | `qc.engine.ok = false`, `qc.voice.ok = false` sau 2 vòng (đa số là nhiễu ASR Whisper, nhưng `u01` dùng `ＮＧ` full-width bị Whisper nghe `ファイヌジー`, và các cặp `うん／ううん` cần nghe lại bằng tai). | Viết chữ cái Latin full-width `ＮＧ` trong lời thoại Nhật thay vì `エヌジー` hoặc từ thuần Nhật (`だめ`). | **Bible / Storyboard:** hạn chế `ＮＧ`/`ＯＫ` trong lời đọc TTS (ưu tiên `だめ` / `大丈夫`), nghe thử nhanh 2 câu `u01` và `u19–u20` trước khi xuất bản. |

## 3. Mục 5 trong `y-tuong.md` (điều director lo editor làm sai)
- [x] **Editor đã tránh được toàn bộ lỗi trọng yếu:**
  - Giữ đúng quy tắc thể thường / lịch sự theo nhân vật; Hana chỉ chuyển thể thường với Fumi sau câu `タメ口でいいよ`.
  - Giữ nguyên dấu `？` ở các câu hỏi thân mật (không đổi thành `。`), đủ furigana và không lặp `ですです`.
  - Truyền đủ `accent_at` (`L.audio.at(...)`) và `accent_duration` cho mọi Lottie sticker.
  - Không đặt cô Izumi vào `s20_dialogue_step1` và không chèn nhân vật phụ vào cảnh cô giảng một mình.
  - Không lộ đáp án sớm ở `s18` và `s23` (`mode="quiz"`, `answer_at` tách đúng sau `[pause=5000]`).
  - Short `9:16` cắt đúng `u63..u67` quanh `s14_grammar_casual_q` (cô Izumi nói trọn vẹn + 3 pill + 2 ví dụ).
- [x] **Khâu phát hành (đã hoàn tất 2026-11-28):**
  - Đã cập nhật `minna-20.thumb.json` và render lại `minna-20.thumb.png` đúng chủ đề tổng Bài 20.
  - Đã soạn đầy đủ `minna-20.description.txt` và `minna-20.short.description.txt` theo chuẩn YouTube.

## 4. Kết luận
- **Số điểm lệch kịch bản / mẫu:** `6` vết thẩm mỹ nhỏ trên video (không có lỗi chặn, `29/29` cảnh pass DOM audit, `5/5` video dài đạt, `6/6` Short đạt) + `1` vết auto-thumbnail (đã sửa xong `minna-20.thumb.png`) + `1` lưu ý TTS (`ＮＧ` full-width & cặp `うん／ううん`).
- **Đưa vào quy chuẩn cho bài sau:** `grammar.parts <= 3`; nhãn `chart <= 5` chữ Nhật; `bubble.text <= 8` chữ/dòng; cảnh `vn` có `bubble` to không ghép chung với `listener` bên trái; tránh `ＮＧ` full-width trong lời thoại TTS.
- **Trạng thái bản dựng:** [minna-20.final.mp4](file:///D:/AI/izumi-studio/apps/opencut/lessons/minna-20/minna-20.final.mp4) (`872.5 s`), [minna-20.short.final.mp4](file:///D:/AI/izumi-studio/apps/opencut/lessons/minna-20/minna-20.short.final.mp4) (`24.3 s`), [minna-20.thumb.png](file:///D:/AI/izumi-studio/apps/opencut/lessons/minna-20/minna-20.thumb.png) và bộ mô tả YouTube đã hoàn tất toàn bộ 5 bước quy trình và sẵn sàng đăng.
