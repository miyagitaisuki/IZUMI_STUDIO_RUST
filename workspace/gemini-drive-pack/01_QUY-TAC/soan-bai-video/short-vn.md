# Short dọc có khung Visual Novel (Izumi + hội thoại)

Đã dùng cho `lessons/minna-13/minna-13.short-34.mp4` (50,6 s, 1080×1920). Dùng lại khi làm Short cho bài khác.

## Khi nào dùng

- `opencut_scenes.py short --dry-run` báo không có ứng viên: bài dùng cảnh `vn`, không có cặp `grammar` + `examples`. Khi đó viết file visuals Short bằng tay.
- Short cần có cô Izumi và khung thoại VN, hoặc hội thoại có nền trường học.

## Cấu trúc file visuals Short (`x.short.visuals.json`, local, git-ignored)

- `scenes`: cặp `grammar` (cue mẫu, `parts`, `join`, `result`, `note`) và `examples` (`items` gồm `text`, `translation`, `cue`). Cue `examples` phải là cảnh ngay sau `grammar`.
- `vn`: mảng thẻ VN, mỗi thẻ có:
  - `position`: `"start"` (mở đầu, giây 0) hoặc `"end"` (sau phần ngữ pháp). Không ghi thì mặc định là `"end"`.
  - `cue`, `until_cue`: đoạn cue của project, cũng là đoạn giọng cắt ra.
  - `background` (ví dụ `backgrounds/School/school-yard.webp`, `backgrounds/Beach/<tên_ảnh>.webp`), `sprite` (ví dụ `izumi-vn/izumi_school/O01_E01_G01.png`, `izumi-vn/Izumi_beach/O01_E01_G01.png`).
  - `lines`: mỗi dòng có `cue` (cue của dòng đó trong project), `who` (`いずみ先生{せんせい}`, `ふみ`, `はな`), `text` (có `{furigana}` và `[[ngữ pháp]]`), `vi`.
  - Avatar Fumi/Hana tự gắn theo tên dòng.

## Lệnh

Chạy từ `apps/intro` (cần bun, PATH có `~/.proto/shims`):

```powershell
bun run lesson short <x.short.visuals.json> <x.project.json> --grammar <cue mẫu> -o <x.short-<cue>.mp4>
```

QC từ thư mục repo:

```powershell
python scripts/lesson_qc.py video <x.short-<cue>.mp4> --short
```

Tạo thumbnail dọc 1080×1920 cho Short:

```powershell
# Thumbnail Short được tạo tự động trong bước `izumi pipeline build lessons/<ten>` (hoặc render qua `node apps/intro/scripts/lesson.ts thumbnail`)
```

Xem nhanh các khung hình mẫu trước khi render cả Short:

```powershell
bun run lesson short-preview <x.short.visuals.json> <x.project.json> --grammar <cue mẫu>
```

Props lấy từ `shortProps` (xem `apps/intro/scripts/lesson.ts`).

## Vùng tránh của giao diện Shorts (đo từ ảnh điện thoại, 1080×1920)

Nguồn: `apps/intro/src/lesson/shorts.ts` (hằng `SHORTS`). Mọi chữ, khung và hình phải nằm ngoài các vùng này:

- **Trên:** 200 px (nút quay lại, tìm kiếm, tiêu đề). `coveredTop`.
- **Dưới:** 640 px (tên kênh, tiêu đề, mô tả, thanh chia sẻ, thanh điều hướng). `coveredBottom`.
- **Phải:** 200 px, từ khoảng y 960 đến 1680 (cột nút thích, bình luận, lưu, chia sẻ, phối lại). `coveredRight`.
- Chữ chính nằm trong cột trái, cách lề trái 60 px và cách lề phải `coveredRight`.

Bố cục đã áp dụng:

- Khung thoại VN: `left 60`, `right coveredRight`, `bottom coveredBottom + 20` (660 px).
- Sprite Izumi: `left 90`, `width 900` (sprite gốc 1024×700), `bottom coveredBottom + 296` (936 px). Đáy sprite nằm dưới mép trên khung thoại, nên thân Izumi không bị cắt và không đè cột nút.
- Cột ngữ pháp và luyện tập: `top contentTop` (230 px), `right coveredRight`.
- Footer: `footerBottom` 660 px.
- Nền thẻ VN: không vẽ `Backdrop` (lớp trắng mờ), chỉ dùng ảnh nền.
- Phần ngữ pháp: nền là ảnh theo chủ đề (mặc định `backgrounds/School/classroom-window.jpg`), đặt bằng trường `background` của cảnh `grammar` trong file visuals. Khung ngữ pháp (tiêu đề, mẫu, ghi chú, ví dụ) nằm trên một lớp phủ trắng 60% và blur 30 px phủ toàn khung hình (`Short.tsx`). Các khung chỉ có viền mỏng và bóng nhẹ (`GLASS`).
- Kiểm tra sau khi sửa: `bun test src/lesson/shorts.test.ts`, rồi xem khung hình ở 3 s và 30 s.

## Định dạng bắt buộc cho mọi Short (chốt ngày 2026-11-22)

1. **Mở đầu bằng thẻ VN** (`position: "start"`): cô Izumi ở dưới, khung thoại VN ở đáy, từ giây 0. Không mở bằng ngữ pháp.
2. **Phần ngữ pháp:** ảnh nền theo cảnh (`background` của cảnh `grammar`), phủ lớp trắng 60% và blur 30 px toàn khung hình. Chữ đặt trong các khung viền mỏng.
3. **Thẻ kết** (`position: "end"`, nếu có): hội thoại Fumi–Hana, cùng bố cục VN.
4. **Vùng tránh:** mọi chữ và hình ngoài vùng `SHORTS` (trên 200, dưới 640, phải 200 px).
5. **Nhạc:** BGM chính thức Google Lyria (`--mood shorts`, `--music-db -3 --duck-threshold 0.025`, ducking khoảng 20 dB).
6. **Thời lượng:** dưới 60 s. Kiểm tra bằng `lesson_qc.py video --short`.
7. **Asset:** dùng đường dẫn trong `backgrounds/School/` hoặc `backgrounds/Beach/`, sprite trong `izumi-vn/izumi_school/` hoặc `izumi-vn/Izumi_beach/`.
8. **Đăng:** chỉ sau khi người dùng duyệt; mặc định riêng tư và hẹn giờ, không công khai ngay.

## Lỗi đã gặp, tránh lại

- `tone` chỉ nhận `pink | navy | mint | sun | sky`. Giá trị khác làm render lỗi `reading 'bg'`.
- `Pop` có `transform`, nên khối con `position: absolute` bị neo theo `Pop`. Hộp thoại biến mất. Khi đặt trong `Pop`, truyền `style={{position:"absolute", left:0, right:0, top:0, bottom:0}}`.
- `project.audio` có intro/outro trước giọng chính. Lấy clip dài nhất làm giọng (đã sửa trong `lesson.ts`).
- Các đoạn giọng không được lặp cue. Thẻ mở đầu chiếm cue 34–36, ngữ pháp bắt đầu từ cue 37 (`from` = cue sau thẻ mở đầu). Thời gian các item ngữ pháp đã cộng thêm `grammarOffset`.
- Video phải dưới 60 s. Bản này 50,6 s. Mở đầu VN + ngữ pháp + thẻ kết cộng lại có thể vượt nếu thêm cue.

## Việc chưa làm

- `opencut_scenes.py short` chưa biết thẻ `vn`. Muốn tự động hoá, cần thêm logic chọn thẻ mở đầu và thẻ kết.
- Chưa đăng lên YouTube. Đăng chỉ khi người duyệt đồng ý (xem `CLAUDE.md`).
