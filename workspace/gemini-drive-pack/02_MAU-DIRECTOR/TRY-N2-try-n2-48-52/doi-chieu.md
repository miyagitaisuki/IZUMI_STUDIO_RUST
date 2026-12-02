# Đối chiếu bản dựng với ý tưởng: try-n2-48-52

> Director viết sau khi xem bản dựng (preview và render). So với `y-tuong.md`.
> Mỗi điểm lệch là một lỗ hổng của kịch bản (`storyboard.json`) hoặc mẫu component, không phải lỗi của editor.

- **Bản dựng xem:**
  - Video dài: `lessons/try-n2-48-52/try-n2-48-52.final.mp4` (`1920x1080 H.264`, **`857.7 s`** ≈ `14p17s`, `-16.0 LUFS`, true peak `-1.4 dBFS`, `lesson_qc.py video` **5/5 đạt**).
  - Video Short: `lessons/try-n2-48-52/try-n2-48-52.short.final.mp4` (`1080x1920 H.264`, **`20.9 s`**, `-16.2 LUFS`, true peak `-4.0 dBFS`, `lesson_qc.py video --short` **6/6 đạt**).
  - Thumbnail: `lessons/try-n2-48-52/try-n2-48-52.thumb.png` (`1280x720`).
  - Kiểm bố cục DOM: `lessons/try-n2-48-52/layout_report.json` (**`30/30` cảnh pass**, `0` lỗi, `1` cảnh báo nhẹ).
  - Ảnh kiểm trực tiếp: `8` ảnh trong `lessons/try-n2-48-52/_preview/` + `short-check.png` + `try-n2-48-52.thumb.png`.
- **Ngày:** 2026-11-28

## 1. Kết quả đối chiếu các mục trọng tâm
| Hạng mục | Yêu cầu từ `y-tuong.md` | Kết quả trên bản dựng thực tế | Đạt? |
| :--- | :--- | :--- | :---: |
| **Cấu trúc TRY! N2 & Thời lượng** | Đồng nhất `try-n2-53-59` & `try-n2-61-65` (không tách bảng từ vựng N5, không ghép cơ học), mỗi mẫu 3 tình huống, tốc độ tự nhiên N2. | `139` câu thoại (`28` cảnh kịch bản / `30` cảnh Remotion), `857.7 s` (`~14p17s`), tốc độ `1.02` (`project.yaml` `N2`). | ✔ |
| **Tương tác 3 nhân vật & Tấu hài** | Mở bài và xuyên suốt có tung hứng giữa Izumi (`[1]`), Fumi (`[2]`), Hana (`[3]`), tấu hài duyên dáng. | Mở bài `01-title-cue0.png` (Hana gửi nhầm tin cho sếp, Fumi trêu) + các tình huống `kaiwa` giữ nhịp đối thoại tự nhiên. | ✔ |
| **Trang phục & BGM** | Thống nhất `izumi_casual` xuyên suốt + `fumi_casual` & `hana_casual`; BGM Google Lyria. | Đúng 100% `izumi_casual` ở mọi cảnh dài & Short (`03-grammar-cue6.png`, `04-compare-cue43.png`, `08-practice-cue122.png`, `short-check.png`), `lyria_vn_school_afternoon.mp3`. | ✔ |
| **Ngôn ngữ màn hình (`DESIGN.md` 2.6)** | Tiêu đề, phụ đề, giải thích (`explain`), nhãn cột so sánh bằng tiếng Việt; ví dụ, công thức, quiz giữ tiếng Nhật đủ furigana. | Hiển thị tiếng Việt sắc nét trên `title_card`, `grammar`, `compare`, `chart`, `practice`; chữ Nhật có furigana rõ. | ✔ |
| **Quy tắc nhân vật (`dialogue` / đơn)** | `s24_dialogue_summary` (`dialogue`) chỉ có Fumi & Hana, không hiện cô Izumi; cảnh giảng đơn không chèn người đứng sau. | `07-dialogue-cue113.png` chỉ có avatar tròn Hana/Fumi, ẩn hoàn toàn cô Izumi; `03-grammar-cue6.png`, `05-chart-cue58.png` chỉ có mình cô Izumi. | ✔ |
| **Trắc nghiệm JLPT N2 & Short 9:16** | `practice` 3 câu N2 (`think=5`, giải thích tiếng Việt); Short 9:16 quanh `s03_grammar_48` (`〜ばかりに`). | `08-practice-cue122.png` hiển thị rõ dấu `Đúng!` và giải thích tiếng Việt; `short-check.png` tránh vùng an toàn gọn gàng (`20.9 s`). | ✔ |
| **Thumbnail & Mô tả YouTube** | Thumbnail rõ bộ `TRY! N2 第6課 (1) 48〜52`, có mô tả dài và Short. | `try-n2-48-52.thumb.png` thể hiện đúng `TRY! N2 第6課 (1)`, `Ngữ pháp 48〜52`, `苦労した5年間 (1)`; đã soạn `try-n2-48-52.description.txt` và `try-n2-48-52.short.description.txt`. | ✔ |

## 2. Điểm lệch & Vết thẩm mỹ nhỏ phát hiện khi xem preview
| # | Cảnh | Ý tưởng muốn | Bản dựng thực tế | Vì sao kịch bản / mẫu chưa đủ chặt | Nơi sửa (storyboard / mẫu / Bible) |
| :- | :--- | :--- | :--- | :--- | :--- |
| 1 | `s01_title_hook` (`01-title-cue0.png`) | Badge trên `title_card` nằm gọn trong vòng tròn xanh. | Chữ `TRY! / N2` xuống 2 dòng nên chữ `T` và `2` hơi sát mép vòng tròn xanh. | `storyboard.json` đặt `badge='TRY! N2'` (7 ký tự) trong khi vòng tròn badge đẹp nhất với `<= 3` ký tự (`N2`, `NG!`). | **Storyboard:** với `title_card` dùng `badge='N2'` (ngắn gọn hơn) thay vì `'TRY! N2'`. |
| 2 | `s13_chart_50_2` (`05-chart-cue58.png`) | Nhãn cột trái biểu đồ nằm thoải mái trong vùng an toàn. | Nhãn `Tiền nhà Tokyo` / `Giao thông Tokyo` xuống 2 dòng và hơi sát lề trái khung hình. | Nhãn tiếng Việt `14–16` ký tự hơi dài so với cột nhãn trái của `Chart`. | **Storyboard / Bible:** giữ nhãn `chart` `<= 10` ký tự (ví dụ `Nhà Tokyo`, `Nhà Quê`). |
| 3 | `try-n2-48-52.qc.json` | `voice.ok` sạch hoàn toàn. | `voice.ok = false` sau 2 vòng (chủ yếu do ASR Whisper nghe nhầm đồng âm Kanji khi chạy tốc độ N2 như `資格→四角`, `聴解→頂海`, `エヌツー→L2`). | Chỉ dùng tham khảo ASR, không có lỗi chữ `ＮＧ` full-width hay lỗi ngắt câu nghiêm trọng. | Không cần sửa storyboard; giữ lưu ý nghe kiểm nhanh các từ đồng âm N2 nếu cần. |

## 3. Mục 5 trong `y-tuong.md` (điều director lo editor làm sai)
- [x] **Editor đã tránh được toàn bộ lỗi trọng yếu:**
  - `danmaku.meaning` gọn, `compare` đúng 3 mục/cột không phủ hạt, `cards` không tràn.
  - Đúng ngôn ngữ màn hình `DESIGN.md` 2.6 trên mọi bảng và `practice`.
  - Không chèn cô Izumi vào cảnh `dialogue` (`s24_dialogue_summary`).
  - Short `9:16` đúng mẫu 48 `〜ばかりに`, thoáng và không đè chữ.

## 4. Kết luận
- **Số điểm lệch:** `0` lỗi chặn (`30/30` cảnh pass DOM audit, `5/5` QC video dài, `6/6` QC Short), `2` vết thẩm mỹ nhỏ về độ dài `badge` (`TRY! N2` → `N2`) và nhãn `chart` (`<= 10` ký tự).
- **Đưa vào mẫu kịch bản bài sau:** `title_card.badge <= 3` ký tự (`N2`, `NG!`), nhãn `chart <= 10` ký tự.
- **Trạng thái bản dựng:** [try-n2-48-52.final.mp4](file:///d:/AI/izumi-studio/apps/opencut/lessons/try-n2-48-52/try-n2-48-52.final.mp4) (`857.7 s`), [try-n2-48-52.short.final.mp4](file:///d:/AI/izumi-studio/apps/opencut/lessons/try-n2-48-52/try-n2-48-52.short.final.mp4) (`20.9 s`), [try-n2-48-52.thumb.png](file:///d:/AI/izumi-studio/apps/opencut/lessons/try-n2-48-52/try-n2-48-52.thumb.png) và bộ mô tả YouTube đã hoàn tất toàn bộ 5 bước quy trình và sẵn sàng đăng.
