# Đề xuất nâng chất lượng hình (sau nghiệm thu 2026-11-26)

Dựa trên ảnh preview và khung hình video thật của bài thử `biz-mail-ch4-2` (xem
[NGHIEM-THU-2026-11-26.md](NGHIEM-THU-2026-11-26.md)), đối chiếu với chuẩn hình người dùng đã đặt (memory
`video-quality-standards`: thẻ to, cảnh văn bản có đánh dấu, hai nhân vật, không để trống nửa màn hình, hook, kiểm bố
cục trước khi render, Short cho mỗi bài). **Đã thực hiện hết 8 mục (2026-11-26).**

Cảnh nhân vật (nền văn phòng, hai nhân vật, khung chat hai ngôn ngữ, furigana) đã đạt. Chỗ yếu nhất là các cảnh có
bảng (email, so sánh, quiz), chiếm khoảng 40% thời lượng bài thử.

## Ưu tiên cao: cảnh có bảng

| # | Vấn đề thấy được | Đề xuất | Trạng thái |
|---|---|---|---|
| 1 | Email hiện nguyên 6 dòng cùng lúc; chữ thân email cao khoảng 20 px trên khung 1080p, xem trên điện thoại không đọc được. | Phóng to dòng đang giảng (camera zoom vào dòng theo `atLine`), chữ tối thiểu khoảng 34 px; vislib đã có `focus` nhưng chỉ dùng cho Short 9:16, bật cho 16:9. Email dài tách 2 cảnh. | **Đã sửa:** `EmailWindow`/`Email` tô sáng dòng đang giảng theo `atLine` (38–42 px, dòng khác 34 px); `LayoutSolver._solve_email` tự tách email dài (`> 5` dòng thân) thành 2 cảnh kèm `focus` cho cả 16:9 và 9:16. |
| 2 | Cảnh email và so sánh chỉ chiếm khoảng 60% phía trên; bên phải và phía dưới trống; không có nhân vật. Trái chuẩn "hai nhân vật" và "không trống nửa màn hình". | Nhân vật đứng cạnh bảng như cảnh VN (người nói sáng, người nghe mờ); bảng giãn lấp phần còn lại. | **Đã sửa:** `BoardStage` dựng nền + 2 nhân vật đứng bên phải bảng cho mọi cảnh bảng 16:9 (`email`, `compare`, `practice`, `grammar`, `title`, `image`, `examples`, `chart`, `dialogue`); bảng giãn kín `SAFE = { left: 60, top: 36, width: 1320, height: 740 }`; `enrichment.py` tự điền `background`/`sprite` nếu thiếu. |
| 3 | Khung phụ đề của cảnh bảng màu tối, to, chạm mép dưới cửa sổ email; khác kiểu khung sáng của cảnh VN. | Một kiểu khung phụ đề chung; bộ xếp bố cục chừa chỗ cho khung, không đè bảng. | **Đã sửa:** `Captions.tsx` dùng chung kiểu hộp thoại sáng (`vn-dialogue-box`) ở đáy khung (16:9: `bottom: 28`, cao ~175 px; 9:16: `bottom: SHORTS.coveredBottom + 10`), chừa `y >= 805` tách khỏi đáy bảng `y = 776`. |

## Kiểm tra tự động

| # | Vấn đề | Đề xuất | Trạng thái |
|---|---|---|---|
| 4 | `lesson.ts check --audit` báo `SAFE_ZONE_VIOLATION` sai ở mọi cảnh bảng (và crash trên bài ch4-1); kiểm điểm ảnh tối của `lesson_qc` chỉ dùng được cho bảng nền sáng. Hiện phải xem ảnh preview bằng mắt. | Thay bằng phép kiểm đo đúng điều người xem thấy: cỡ chữ nhỏ nhất (px), phụ đề có đè bảng không, tỉ lệ vùng trống, chữ có che mặt nhân vật không. Có số đo thì AI tự sửa và chạy lại, không cần người xem từng ảnh. | **Đã sửa:** bỏ `CameraDrift` làm tràn khung 32.3 px trên cảnh bảng; `DomAudit.tsx` + `dom-audit-core.ts` đo `min_font_size_px` (`FONT_TOO_SMALL`), `subtitle_overlaps_board` (`OVERLAP_COLLISION`), `text_covers_face` (`OVERLAP_COLLISION`), `empty_space_ratio` (`EXCESS_EMPTY_SPACE`). Bài `biz-mail-ch4-2` đạt `19/19 scenes passed, 0 errors, 0 warnings`. |

## Nhân vật, nhịp, đa dạng

| # | Vấn đề | Đề xuất | Trạng thái |
|---|---|---|---|
| 5 | Cảnh mở đầu: hai nhân vật sáng như nhau, khó thấy ai đang nói (chưa kiểm trong code). | Kiểm và bật làm mờ người nghe, nhún nhẹ người nói (chuẩn số 4). | **Đã sửa:** `Vn` và `VnAvatar` luôn hiện cả người nói (sáng, nhún nhẹ) và người nghe (`brightness(0.68) saturate(0.75)`, `opacity: 1` không xuyên thấu nền) ở cả cảnh có bảng và không bảng. |
| 6 | Không có ảnh minh họa nào được sinh (`build/imeji_assets.json` > `images` rỗng); không thấy B-roll chuyển cảnh. | Storyboard đặt `image_prompt` cho cảnh ví dụ (IMEJI v2 sinh ảnh SD trên máy, 0 đồng); dùng `image_scene`; B-roll giữa các chặng. | **Đã sửa:** `storyboard.json` của `biz-mail-ch4-2` thêm `image_prompt` → `opencut.gen_assets` sinh ảnh SD local 0 đồng (`img_1a215882833ce46594d.png`); `make_visuals.py` dùng `image_scene` và đổi nền B-roll (`BG.CAFE`, `BG.STATION`) giữa các chặng. |
| 7 | 9 chặng nhưng không có thẻ tiêu đề chặng (`title_card` gần như chưa dùng); `markers.json` chỉ có intro/outro nên YouTube không có chương. | Thẻ tiêu đề ngắn đầu mỗi chặng; tiêu đề chặng trong kịch bản dùng `##` để thành mốc chương. | **Đã sửa:** thêm `title_card` cho từng trường hợp email; kịch bản dùng `## Chặng 1..9`; `opencut_ptc.py parse_lesson_script` nhận cả `##` và `# Chặng N:`, `apply_chapters` giữ cả mốc `outro`, xuất đủ 9 chương YouTube trong `markers.json`. |
| 8 | Short: khoảng 40% phía dưới chỉ là nền sàn. | Hạ khung chữ xuống thấp hơn hoặc phóng to chữ cho Short. | **Đã sửa:** hạ `VnCard` (`bottom: 260`, chữ 42 px) và cột bảng ngữ pháp/ví dụ (`bottom: 360`, thẻ cao hơn, chữ 32–48 px) trong `Short.tsx`; `vislib.builder.short()` chặn lỗi `start=(a, b)` đè lên `grammar["cue"]`. |

## Đã làm cùng ngày (liên quan hình)

- Thumbnail loạt ビジネス日本語 theo mẫu người dùng (nền minh họa theo chương, tiêu đề Nhật trái, Việt phải; Short
  nền mờ + ảnh 16:9 giữa). Chương 1–3 cần ảnh nền riêng (`apps/opencut/apps/intro/public/thumbnails/biz/ch<N>.webp`).
