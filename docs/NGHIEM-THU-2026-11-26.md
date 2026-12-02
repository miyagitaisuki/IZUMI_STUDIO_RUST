# Nghiệm thu: sản xuất video tự động từ đầu đến cuối (2026-11-26)

Bài thử: `biz-mail-ch4-2` (loạt 【ビジネス日本語】, Chương 4 ② mẫu email: liên lạc, cảm ơn, thông báo), nguồn
"Sổ tay tiếng Nhật thương mại" (PDF scan 136 trang, trang 90–92). Mọi bước dựng chạy *headless* qua danh mục lệnh
Izumi (`izumi call ...`), như một AI agent làm; không mở GUI, không đăng.

## Kết luận

**Chưa đạt "tự động hoàn toàn". Đạt mức "AI headless sản xuất được, có người duyệt ở hai cổng".**

Sau khi sửa 2 lỗi hạ tầng trong lúc chạy (venv OpenCut, `bun` không trên PATH), dây chuyền ra được video dài
5:10 và một Short 0:28, cả hai đạt QC kỹ thuật, chỉ bằng lệnh danh mục. Nhưng còn 3 lỗi phải sửa trước khi
để máy tự chạy và đăng (mục "Chặn"), và vài điểm cần người nhìn (mục "Cần người").

## Kết quả từng bước

| # | Bước | Lệnh | Kết quả | Thời gian |
|---|---|---|---|---|
| 0 | Sức khỏe hệ thống | `izumi status/doctor/contracts` | 6 dịch vụ chạy; doctor 0 lỗi; contracts 0 lệch | — |
| 1 | Đọc nguồn | AI đọc ảnh trang PDF | PDF là ảnh scan, `ingest_source.py` không đọc được (không có OCR) | tay (AI) |
| 2 | Kịch bản, storyboard, cảnh | `1_get_brief` → storyboard → `2_gate_director` (PASS) → `make_visuals.py` | 53 câu, 13 cảnh; ví dụ tự soạn (không chép sách) | tay (AI) |
| 3 | Kiểm cảnh | `opencut.lesson_check` | ok, 0 cảnh báo | 1 s |
| 4 | Nhạc nền + SFX | `opencut.gen_assets` (IMEJI v2, local) | BGM 30 s + 1 SFX | 185 s |
| 5 | Giọng đọc | `opencut.ptc_lesson stage=tts` | 53 câu (まい, fumifumi, 花音) | vài phút |
| 6 | Intro/outro | `opencut.intro_speak`, `opencut.intro_render` | 2 video | 13 s + 107 s |
| 7 | Cảnh + QC đọc | `opencut.ptc_lesson stage=scenes` | engine: **53/53 câu đọc đúng furigana**; vislib ok | 358 s |
| 8 | Ảnh preview | `opencut.lesson_preview sample=true` | 5 ảnh, nhìn đạt (không tràn chữ, 2 nhân vật) | 11 s |
| 9 | Kiểm bố cục tự động | `opencut.lesson_check audit=true` | **báo sai** (xem Cần người) | 17 s |
| 10 | Render | `opencut.ptc_lesson stage=render` | 310 s, 1920×1080 | ~15 phút |
| 11 | Mix | `opencut.audio_mix` (BGM IMEJI v2, phấn, SFX) | ok | 28 s |
| 12 | QC video | `opencut.qc_video` | đạt: H.264, −16,0 LUFS, đỉnh −2,7 dBFS | 7 s |
| 13 | Thumbnail | `opencut.ptc_thumbnail` | **không đạt** (xem Chặn) | 6 s |
| 14 | Short | `opencut.lesson_short` + `qc_video short` | đạt: 1080×1920, 27,8 s, −16,1 LUFS | 28 s |
| 15 | Đăng | — | không chạy (cần người duyệt, đúng quy tắc) | — |

Tổng thời gian máy: khoảng 30 phút cho video 5 phút; phần soạn nội dung do AI làm trong phiên.

## Đã sửa trong lúc nghiệm thu

1. **Thiếu môi trường Python của OpenCut sau khi chuyển hẳn** (`.venv` 3.12 có `faster-whisper`, `fugashi` vẫn
   nằm ở `D:\AI\OPENCUT`): stage `scenes` dừng ở bước lấy mốc từng từ. Tạo lại bằng `uv sync --python 3.12
   --extra nlp` trong `apps/opencut`; `izumi setup --deps` giờ chạy lệnh này; `doctor` kiểm `faster_whisper`,
   `fugashi` trong python của lesson_jobs.
2. **`bun` không trên PATH** (cài ở `~/.proto/bin`): `intro_speak`/`intro_render` qua danh mục sẽ lỗi. Registry
   thêm thư mục công cụ (`tool_dirs`, mặc định `~/.proto/bin`) vào PATH của mọi tiến trình Izumi bật.

## Chặn (phải sửa trước khi để máy tự đăng)

> **Cập nhật cùng ngày (sau nghiệm thu):** đã sửa cả 3 mục. (1) Thumbnail nhận ra loạt ビジネス日本語 (nhãn
> "第4章 ②", tên loạt, chủ đề xuống dòng, ví dụ từ thẻ まとめ); đã làm lại 30 thumbnail của các job loạt biz chưa
> đăng (bản cũ giữ `.izumi-old`). (2) Tiêu đề job `biz-mail-ch4-1` và dòng đầu mô tả đổi thành
> 「【ビジネス日本語】第4章 ① ビジネスメールの基本の書式」 (lesson_jobs: `POST /jobs/<id>/schedule` nhận `title`);
> **nhưng kiểm lại thấy video này chép nguyên email mẫu của sách (trang 82: yamamoto-s@aaaa.co.jp, 東海電気
> 小泉陽子, 販促イベント第2回, kikaku.lzh), trái quy tắc bản quyền: cần làm lại nội dung trước khi đăng.**
> Người dùng quyết định (2026-11-26): giữ nguyên email mẫu và lịch đăng 2026-12-17; mô tả không ghi "ví dụ do kênh tự soạn".
> (3) Cổng đăng `lesson_qc.py report` thật sự luôn FAILED với bài VN (không chỉ Whisper): Whisper nghi ngờ một câu mà
> engine đọc đúng giờ là cảnh báo; kiểm điểm ảnh tối bỏ qua ảnh cảnh `vn` (nền ảnh) và ô đếm góc trên của quiz.
> Bài thử giờ `PASSED` không cần `qc_override`. Thêm: venv OpenCut dùng `--extra all` (cổng QC cần Pillow),
> `tzdata` cho lesson_jobs trên Windows.

1. **Thumbnail sai loạt bài.** `opencut_ptc.py thumbnail` viết cho Minna no Nihongo: ghi "BÀI 4 / Minna no
   Nihongo" (đoán số bài từ "第4章"), tiêu đề đè lên chữ trên bảng. Thumbnail đã có của `biz-letter-ch3-bai5`
   (đang chờ đăng) cũng sai y như vậy. Cần mẫu thumbnail riêng cho loạt ビジネス日本語 (theo `project.yaml`
   `profile: business_email`).
2. **Tiêu đề job `biz-mail-ch4-1` dùng tên sách** 「【Sổ tay tiếng Nhật thương mại】…」, trái quy tắc bản quyền
   (tiêu đề phải bắt đầu bằng 【ビジネス日本語】). Job đang `waiting_quota`, lịch đăng 2026-12-17. Bài này cũng
   không có `make_visuals.py` (trái quy tắc 5 của OpenCut). Chưa sửa: cần người dùng đồng ý đổi job.
3. **Cổng QC giọng bằng Whisper luôn báo `ok: false`** (13 câu "nghi ngờ" là Whisper nghe nhầm: アテナ cho 宛名,
   恋愛 cho ご依頼), trong khi kiểm bằng engine đạt 53/53. Máy tự chạy sẽ hiểu là lỗi (các job cũ phải
   `qc_override` bằng tay). Cần lấy kết quả engine làm cổng chính, Whisper chỉ là cảnh báo.

## Cần người (không chặn, nhưng chưa tự động được)

> **Cập nhật cùng ngày (sau khi sửa theo góp ý hình ảnh):** đã giải quyết các mục 4, 6, 7, 8, 9 bên dưới:
> - (4) `lesson.ts check --audit` không còn báo sai `SAFE_ZONE_VIOLATION` (bỏ `CameraDrift` làm lệch 32.3 px, mở rộng `SAFE` lên `1320×740`, thêm phép đo `min_font_size_px`, `subtitle_overlaps_board`, `text_covers_face`, `empty_space_ratio`; `lesson_qc.py` tự nhận diện ảnh chụp có nhân vật `_is_photo_still`). Bài `biz-mail-ch4-2` đạt `19/19 scenes passed, 0 errors, 0 warnings`.
> - (6) Bước `line_cut` trong `opencut_ptc.py` tự gom các mục `ink` thành cảnh `line_cut` hợp lệ trước khi gọi `line_cut_ptc.check` (không còn đưa nguyên `visuals.json`).
> - (7) `opencut_ptc.py parse_lesson_script` nhận cả `##` và `# Chặng N:`, `apply_chapters` giữ cả mốc `outro`, xuất đủ 9 chương YouTube vào `biz-mail-ch4-2.markers.json`.
> - (8) Đã thêm `opencut.get_brief`, `opencut.gate_director`, `opencut.gate_coder` vào `apps/opencut/izumi.commands.json` (`izumi contracts`: 27 khớp, 0 lệch) và đồng bộ bảng lệnh vào `.claude/skills/soan-bai-video/SKILL.md`.
> - (9) `lesson_jobs` đã chạy trên `.venv` mới.

4. **Kiểm bố cục tự động báo sai:** mọi cảnh email, so sánh, quiz bị `SAFE_ZONE_VIOLATION` cùng một độ lệch, trong
   khi ảnh preview không tràn; chạy trên bài ch4-1 thì công cụ crash (Node). Hiện phải xem ảnh preview bằng mắt.
5. **PDF scan không có lớp chữ:** `ingest_source.py` không có OCR. AI đọc ảnh trang được, nhưng dây chuyền chưa
   tự lấy nội dung sách.
6. **Bước `line_cut` luôn bị bỏ qua:** `opencut_ptc.py` đưa nguyên `visuals.json` cho `line_cut check` (cần cảnh
   line_cut riêng). Nét phấn vẫn do Remotion vẽ, tiếng phấn vẫn có (`ink-events.json`), nên không ảnh hưởng hình.
7. **Không có mốc chương YouTube:** `markers.json` chỉ có intro/outro; tiêu đề chặng `#` trong kịch bản chưa thành
   chương (bài ch3-bai5 cũng vậy).
8. **Bước 1–2 của dây chuyền (`1_get_brief`, `2_gate_director`) chưa có trong danh mục lệnh** (hook bắt buộc chạy,
   nhưng phải gọi script trực tiếp).
9. **`lesson_jobs` đang chạy bằng Python cũ** (bật trước khi có `.venv`): cần `izumi restart lesson_jobs` để job
   tự động dùng venv mới.
10. Quy trình có chủ đích dừng chờ người: skill `soan-bai-video` dừng trước lồng tiếng để duyệt kịch bản; đăng chỉ
    qua người duyệt. Lần nghiệm thu này chạy thẳng theo yêu cầu, không đăng.

## Sản phẩm (không theo dõi bằng git: `apps/opencut/lessons/` bị `.gitignore`)

`apps/opencut/lessons/biz-mail-ch4-2/`: `biz-mail-ch4-2.final.mp4` (5:10), `biz-mail-ch4-2.short.mp4` (0:28),
`.thumb.png` (không đạt), `.description.txt` (đủ mục bắt buộc, có dòng tham khảo), `_preview/`, `storyboard.json`,
`make_visuals.py`, `project.yaml`. Chưa tạo job đăng.
