# DESIGN.md — Design bible video IZUMI project

> **Chốt 2026-11-27:** mật độ hiệu ứng, video tả thực, khung thoại sáng, hoa anh đào, chữ đang đọc, người nghe,
> furigana, dấu công cụ sinh, nhận diện logo, ngôn ngữ chữ trên màn hình.
> **Chốt 2026-12-10 (1A + 2A):** giữ bảng màu xanh–trắng `C`; điểm ngữ pháp (`[[...]]`) chuyển sang xanh (`EC-01`),
> đỏ là mực chấm bài (dấu "Đúng!", khoanh) và lỗi sai.
>
> Cách đọc: dòng **không có nhãn** là điều đang chạy trong code hoặc đã chốt. **[đề xuất]** là ý mới, chưa có hiệu lực.
> Việc còn mở ở mục 6.

## 0. Phạm vi

- Nhận diện **hình và âm** của mọi video bài giảng: cảnh, intro/outro, phụ đề, thumbnail, Short.
- **Không** quy định cách dẫn bài. Mỗi giáo trình có cấu trúc riêng.
- Đây là định hướng, không phải danh sách đóng. Ba tầng:

| Tầng | Mức ràng buộc | Mục |
|---|---|---|
| Cốt lõi | Giữ cố định; đổi phải được người dùng duyệt | 2 |
| Mặc định | Được làm khác nếu bài có lý do, ghi lý do vào `doi-chieu.md` **[đề xuất]** | 3 |
| Mở | Thêm tự do, miễn đạt tiêu chí nhận | 4 |

Nguồn chính xác của con số là code. Danh sách component ở `scripts/vislib/CATALOG.md`; quy cách nội dung ở skill
`soan-bai-video`. File này nói **vì sao** và **giới hạn**, không chép lại danh sách.

## 1. Tinh thần **[đề xuất]**

**Lớp học anime ấm, sáng, sạch. Đọc được trên điện thoại trước, đẹp sau.**

1. **Chữ đang dạy là nhân vật chính.** Nền, hiệu ứng, sticker đều lùi lại phía sau.
2. **Đọc được trên điện thoại.** Chữ to, tương phản rõ, ít chữ mỗi khung.
3. **Một thế giới hình:** minh họa anime, màu pastel, ánh sáng ban ngày, thẻ trắng bo tròn.
4. **Chuyển động có việc để làm:** chỉ vào thứ cần nhìn, phản ứng, hoặc đổi không khí.
5. **Không để khung hình chết:** không đứng yên lâu, không trống nửa màn hình.

## 2. Cốt lõi

### 2.1 Màu

Nguồn: hệ thống thiết kế IMEJI (`tokens.css`), khai trong `C` (`apps/intro/src/lesson/theme.tsx`).

| Hằng số | Token IMEJI | Hex | Dùng cho |
|---|---|---|---|
| `navy` | primary-900 | `#1e3a8a` | Chữ tiêu đề, bảng tên, nền tối |
| `navySoft` | primary-700 | `#1d4ed8` | Chữ đang đọc (karaoke), viền tối |
| `rose` | primary-400 | `#60a5fa` | Vạch tiêu đề, viền nhấn, thanh tiến độ |
| `pink` | primary-200 | `#bfdbfe` | Viền khung, thẻ |
| `pinkSoft` | primary-50 | `#eff6ff` | Nền gradient |
| `sky` | primary-100 | `#dbeafe` | Nền thẻ xanh dương |
| `mint` | success-100 | `#d0fae5` | Nền thẻ xanh lá |
| `sun` | warning-100 | `#fef3c6` | Nền thẻ vàng |
| `ink` | slate-900 | `#0f172a` | Chữ chính |
| `muted` | slate-500 | `#526177` | Chữ phụ |
| `cream` | slate-50 | `#f8fafc` | Nền sáng |

(Tên `rose`, `pink` là tên cũ thời chủ đề sakura; giá trị hiện là xanh.)

Màu mang nghĩa (`C.red`, `C.check`, `C.chalk`; xanh logo khai trong `scripts/brand_intro.py`):

| Màu | Hex | Nghĩa, không dùng vào việc khác |
|---|---|---|
| Đỏ | `#dc2626` | Mực đỏ chấm bài kiểu Nhật: dấu "Đúng!", ○, khoanh chữa bài, chỉ dòng đang giảng; lỗi sai, dấu ×. **Không** dùng cho điểm ngữ pháp |
| Xanh lá | nền `mint`, viền success-400; dấu ✓ `#1f8a4c` | Đáp án đúng |
| Bảng đen | `#2b3a33` | Chỉ cho bảng phấn |
| Xanh logo | `#2e92d6` | Chỉ cho logo IZUMI |

Quy tắc:
- Mọi cặp chữ/nền đạt WCAG AA ở khung 1920×1080. Chữ trên nền sáng dùng `navy`, `navySoft` hoặc `ink`, không dùng
  `rose`.
- Màu mới đi qua `C`; không viết hex rải rác trong component. Màu minh họa dùng một chỗ (ruy băng, hình vẽ SVG,
  thumbnail) được để tại chỗ.

**Màu theo ngữ cảnh (`EC-01..EC-08`).** Đã tính lại tỉ lệ tương phản (WCAG 2.1). Màu đều là key của `C`
(`indigoSoft`, `indigoText`, `redSoft`, `redText`, `redBorder`, `checkText`, `sunText`, `sunBorder`, `frostedCream`,
`nightAccent`, `nightWarning`, `chalkHighlight`). Code hiện áp `EC-01` (component `Jp`); các mã còn lại áp khi làm mới
hoặc sửa tới component. Component sẵn có dùng đỏ để chấm, khoanh, chỉ dòng đang giảng thì **giữ nguyên**.

| Mã | Ngữ cảnh | Nền / pill | Chữ / icon | Viền / gạch chân | Tương phản | Ký hiệu CUD |
|---|---|---|---|---|---|---|
| EC-01 | Điểm ngữ pháp chính, `[[...]]` | `navy` đặc (trên nền navy: `sky`) | trắng (trên nền navy: `navy`) | viền `sky` 2 px (trên nền navy: gạch chân `navySoft`) | 10,36:1 (đảo: 8,49:1) | Ô đặc |
| EC-02 | Tách trợ từ, chia thể | `indigoSoft` | `indigoText` | `#c7d2fe` 1 px | 8,88:1 | Khung bo tròn |
| EC-03 | Lỗi sai, cấm dùng | `redSoft` | `redText` | `redBorder` 1,5 px | 5,30:1 | Bắt buộc `×` |
| EC-04 | Ô đáp án đúng | `mint` | `checkText` | success-400 1,5 px | 6,68:1 | Bắt buộc `○` (hoặc `✓`); dấu chấm "Đúng!" vẫn đỏ |
| EC-05 | Bẫy đề JLPT, lưu ý | `sun` | `sunText` | `sunBorder` 1,5 px | 6,36:1 | Bắt buộc `▲` |
| EC-06 | Chữ, furigana đè ảnh hoặc mây sáng | `frostedCream` | `ink` | `pink` 1,5 px | ≥ 14:1 | Thẻ mờ |
| EC-07 | Cảnh tối, hồi tưởng, ban đêm | `ink` | `cream` / `nightAccent` / `nightWarning` | `#1e3a5f` 1 px | 17,06 / 8,33 / 9,41:1 | Hệ xanh đêm |
| EC-08 | Bảng phấn | `chalk` | `cream` / `chalkHighlight` / `nightWarning` | — | 11,43 / 10,28 / 6,30:1 | Ngoại lệ phấn |

**Chống lỗi "nền cam chữ đỏ"** (thân video `japanese_lesson_v1`; miễn trừ thumbnail mục 3.5,
`personal_memory_pet`, `experimental`):
1. Không dùng cam, vàng đậm, hoàng hôn hoặc đỏ làm nền cảnh hay khung bảng lớn.
2. Không đặt chữ đỏ trên nền cam hoặc nền ấm (`#dc2626` trên `#f97316` chỉ 1,72:1).
3. Pill màu nóng (`EC-03`, `EC-05`) chiếm ≤ 10% diện tích vùng an toàn (cả khung 9:16) và luôn kèm ký hiệu
   (`×`, `○`, `▲`).
4. Chữ có furigana đặt lên ảnh hoặc gradient đều đi qua `EC-06`.

### 2.2 Chữ

| Vai trò | Font |
|---|---|
| Phụ đề, nội dung, bảng | **Be Vietnam Pro** (`FONT`), chữ Nhật rơi về Noto Sans CJK JP |
| Tiêu đề cảnh, tiêu đề intro | **Noto Serif JP** (`SERIF`) |
| Chữ phấn viết tay | Yomogi (không có `→`, `①`, katakana nửa độ rộng) |

- Mọi chữ Hán có furigana: `漢字{かんじ}`.
- Tiêu đề cảnh 700/52 px (Short 42 px). Tiêu đề intro 700/150 px.
- Furigana trong khung thoại bằng 0,5 cỡ chữ (`DIALOGUE_RT`); trên bảng 0,42. Từ 0,55 trở lên chữ Nhật bị hở.
- Sàn máy kiểm (DOM audit, mức cảnh báo): 22 px ở 16:9, 20 px ở 9:16. Furigana không được kiểm.
- **[đề xuất]** Chữ người học phải đọc trên bảng ≥ 34 px; 22 px chỉ dành cho nhãn phụ.

### 2.3 Nhân vật

| Vai | Nhân vật | Giọng (AivisSpeech) |
|---|---|---|
| `[1]` | **Izumi**, cô giáo | `1431611904` |
| `[2]` | **Fumi**, tiền bối nam | `606865152` |
| `[3]` | **Hana**, hậu bối | `1325133120` |

- Sprite chibi toàn thân: Izumi `izumi-vn/izumi_<bộ>/`, Fumi và Hana `cast/<tên>/<bộ>/`.
- Một video giữ **một trang phục Izumi** từ intro đến outro; chỉ đổi tư thế và biểu cảm.
- Izumi giảng một mình thì không chèn người đứng sau. Chỉ có người nghe khi thật sự đối thoại: người nói sáng và
  nhún nhẹ, người nghe tối nhẹ (`brightness 0.86`) để vẫn rõ là người.
- Không dùng mascot chibi cũ (`avatars/izumi`, `--mascot`) và không dùng Cubism/Live2D cho bài giảng.
- **[đề xuất]** Không đổi nét vẽ, tỉ lệ đầu/thân, màu tóc, mắt của ba nhân vật. Trang phục mới thì thêm tự do.
- Ảnh minh họa tình huống (IMEJI v2) dùng LoRA nhân vật qua `style_preset`: `char_izumi`, `char_nagi`, `char_hana`
  (Fumi chưa có LoRA). Prompt chỉ tả trang phục, hành động, bối cảnh; danh sách tag: `services/imeji/README.md`.

### 2.4 Nhận diện kênh

- Intro logo **IZUMI project** 6 giây và logo góc trên trái (ô 泉), do `izumi pipeline build` tự gắn.
- Tiêu đề cảnh lùi vào 230 px, chừa góc trên trái cho logo.
- Không dùng logo IMEJI, ảnh nền hay hình minh họa của thương hiệu "IMEJI日本語教室" (`assets/aistudio/*`,
  `assets/fb/hero.jpg`). `brand/marks/` (logo OpenCut) không thuộc nhận diện video bài giảng.

### 2.5 Khung thoại và vùng an toàn

- Một kiểu khung thoại cho cảnh bài giảng, intro và outro: nền trắng, viền xanh nhạt, bảng tên navy; cảnh bài giảng
  thêm thanh tiến độ ở đáy. Phụ đề burn-in (chỉ khi render không có cảnh và karaoke) vẫn khung tối.
- **Tiếng Việt to ở trên** (48 px, co 43/40), **tiếng Nhật nhỏ ở dưới** (38/34 px), căn giữa; intro/outro hẹp hơn
  nên 40/36 px. Bảng tên Izumi bên phải, vai khác bên trái.
- Giới hạn: `vi` ≤ 82 ký tự, `text` ≤ 48 ký tự.
- 16:9: nội dung nằm trong `SAFE` (trái 60, trên 36, 1320×740); khung thoại ở đáy, nhân vật bên phải.
- Short 1080×1920: chữ phải đọc tránh 200 px trên, 640 px dưới, 200 px bên phải (`shorts.ts`).
- Bảng không đè khung thoại, chữ không che mặt nhân vật (DOM audit báo lỗi).

### 2.6 Ngôn ngữ chữ trên màn hình

Lời đọc bằng tiếng Nhật; khung thoại có tiếng Việt ở trên. Chữ trên bảng chia như sau:

| Tiếng Việt (giải thích) | Giữ tiếng Nhật (nội dung học) |
|---|---|
| Tiêu đề cảnh, intro/outro; giải thích đáp án; ghi chú; nhãn; chú thích văn bản; tiêu đề cột; mục so sánh mang tính giải thích; nghĩa từ vựng; nhãn giao diện ("Đúng!", "Luyện tập") | Câu ví dụ; mẫu câu; câu hỏi và lựa chọn quiz; email và văn bản mẫu; hội thoại; từ vựng; bảng tên nhân vật |

- Thuật ngữ hay mẫu câu Nhật nằm trong chữ tiếng Việt đặt trong 「」.
- Cổng director (với `text_lines`) và vislib/`validate.ts` (với ô giải thích) cảnh báo, không chặn. Mục so sánh và nhãn
  biểu đồ không kiểm vì có thể là nội dung tiếng Nhật.
- Giới hạn cho tiếng Việt: tiêu đề 42 ký tự, mục so sánh 48, chú thích văn bản 28.
- Tiêu đề cảnh và tiêu đề cột tự co chữ để nằm một dòng; xuống hai dòng thì bảng đè khung thoại.
- Áp dụng cho bài mới; bài cũ giữ nguyên.

## 3. Mặc định

### 3.1 Nền

- Tranh nền anime tĩnh (`scenes/background/*.webp`), chọn theo trang phục (`bg_for_outfit`) và ngữ cảnh.
- Cảnh có bảng phủ lớp trắng 36% để chữ nổi.
- Xoay vòng nền trong bài. Mở bài dùng nền tĩnh.
- Video tả thực (hook, B-roll) chỉ dùng cho **hook intro và chuyển ý ngắn**. Cảnh dạy và outro giữ thế giới anime.
- Outro mặc định là tranh nền anime zoom chậm (`DEFAULT_OUTRO_BG`).
- **[đề xuất]** Tiêu đề cảnh nằm trên một nền trắng riêng (pill), vì chữ navy đặt thẳng lên nền nhiều chi tiết khó đọc.

### 3.2 Bảng và thẻ

- Thẻ trắng bo tròn, viền xanh nhạt, bóng `SHADOW`.
- Liệt kê: thẻ to, ≤ 6 thẻ mỗi khung, sáng lần lượt theo câu đọc.
- So sánh ≤ 3 mục mỗi cột. Văn bản mẫu vẽ như tờ giấy hoặc cửa sổ email, tô sáng dòng đang giảng.
- Quiz chữ to, đồng hồ lớn, dấu "Đúng!".
- Không để bảng đứng yên lâu: chen bảng phấn `ink`, thẻ từ `danmaku`, zoom dòng đang giảng.

### 3.3 Chuyển động

- Vào cảnh và hiện mục bằng spring (`useReveal`, `Pop`), các mục cách nhau 0,45 giây.
- Chuyển cảnh: slide, fade, wipe luân phiên, 0,5 giây.
- Máy quay chỉ zoom nhẹ (≤ 1,06). Cảnh có bảng không dùng `CameraDrift` (làm tràn khung).
- Overlay và sticker chọn theo ý nghĩa trong `scripts/vislib/effects_menu.py`; sticker chỉ vị trí phải trúng đích.
- Mật độ tối thiểu: ≥ 50% cảnh có sticker và ≥ 50% cảnh có overlay (không tính `progress_pill`); gate director cảnh
  báo khi thiếu.
- Trần: mỗi cảnh ≤ 1 overlay (không tính `progress_pill`) và ≤ 1 sticker.
- Cảnh email, tài liệu, so sánh, quiz (`email`, `doc`, `compare`, `practice`, `drills`) không phủ hạt toàn khung
  (`dust_particles`).
- **Không dùng hiệu ứng blend video/ảnh ánh sáng (bokeh, light leak, sunbeam, sparkle_dust)** trong video (đã gỡ khỏi hệ thống overlay).
- **Ô sọc kẻ vở (`grid_notebook`)** chỉ dùng trong slide giới thiệu ngữ pháp (`grammar`, bảng phấn giới thiệu mẫu), không dùng ngẫu nhiên trong các cảnh ví dụ (`kaiwa`, `dialogue`).
- **Highlight ngữ pháp (`[[...]]`)** bắt buộc dùng `EC-01` (ô `navy` đặc, chữ trắng; trên bong bóng navy đảo thành ô `sky`) khi mẫu ngữ
  pháp đang dạy xuất hiện trong `kaiwa`, `dialogue` và bảng cấu trúc. Điểm ngữ pháp không dùng đỏ: đỏ là mực chấm
  bài và lỗi sai (mục 2.1).
- **Tiêu đề hiển thị cho khán giả** không chứa ghi chú hậu trường/kịch bản (ví dụ: không ghi `"3 nhân vật"`, `"2 nhân vật"`).
- Gate director cảnh báo (không chặn) khi vượt trần overlay hoặc phủ hạt sai chỗ.

### 3.4 Âm thanh

- Nhạc nền: kho **Google Lyria** (`assets/audio/bgm/lyria_*.mp3`). Không dùng AI local tạo BGM.
- SFX: kho CC0 của dự án hoặc IMEJI v2.
- Trộn: tổng -16 LUFS, nhạc -7 dB (so với mức chuẩn -30 LUFS), ducking tỉ lệ 3,5.
- Giọng Izumi tốc độ 1.0.
- **[đề xuất]** Mỗi tiếng một nghĩa: `ting` = đúng, `pop` = thẻ hoặc đánh dấu hiện ra, `whoosh` = chuyển phần,
  tiếng phấn = viết bảng.

### 3.5 Thumbnail và Short

- Ba mẫu đang dùng:
  - **Minna** (bảng đen, ruy băng đỏ, chữ vàng/xanh/cam).
  - **【ビジネス日本語】** (nền theo chương, tiếng Nhật cột trái, tiếng Việt cột phải, chữ trắng viền tím `#2a0e5c`).
  - **TRY! N2** (duyệt 2026-11-29, `TryN2Thumbnail.tsx`): nền lễ hội pháo hoa với cô Izumi mặc yukata ở chính giữa (`apps/intro/public/thumbnails/try-n2/bg.webp`), 4 khối chữ ở 4 góc (chừa hoàn toàn nhân vật ở giữa): trên trái `TRY! / N2` (vàng `#ffd600` + vệt cọ vàng + viền trắng), dưới trái `第N課 / (X〜Y)` (xanh dương `#2076e5` + viền trắng + viền ngoài `#0b2250`), trên phải tiêu đề tiếng Nhật 1–2 dòng (đỏ hồng `#e63956` + viền trắng + viền ngoài `#630c1c`), dưới phải tiêu đề tiếng Việt 1–2 dòng (tím hồng `#a624a8` + viền trắng + viền ngoài `#3d0845`).
- **[đề xuất]** Mỗi loạt một mẫu cố định; loạt mới được có mẫu và bảng màu riêng, nhưng luôn có Izumi cùng nét vẽ.
- Short dùng cùng nhân vật, nền, font, màu; chữ to hơn và nằm trong vùng an toàn.

### 3.6 Ảnh sinh

- **[đề xuất]** Đuôi prompt chung cho `image_prompt`:
  `clean flat anime illustration, pastel colors, crisp bright daylight, cool cerulean blue and clean white palette,
  airy anime background, no text, no logo, no watermark`.
  Không viết `no sunset`, `no orange` vào prompt chính: model SD không hiểu phủ định và có thể kéo ra đúng màu đó.
- Preset ảnh bài giảng của IMEJI v2 (`ui_flat`, `concept_mini`, `char_*`) tự thêm negative prompt
  `orange background, warm amber wash`.

### 3.7 Theo mùa

- Hoa anh đào (`bokeh_sakura`, cánh hoa rơi, hoa vẽ trang trí) **không phải nhận diện kênh**; chỉ dùng theo mùa hoặc
  đúng ngữ cảnh.

## 4. Mở: thư viện asset

Thêm bao nhiêu cũng được:

| Loại | Chỗ để |
|---|---|
| Trang phục, tư thế | `apps/intro/public/izumi-vn/`, `cast/` |
| Nền | `apps/intro/public/scenes/background/`, `backgrounds/` |
| Sticker Lottie | `apps/intro/public/lottie/` |
| Minh họa, mockup, ảnh sinh | `public/illustrations/`, `public/imeji-images/` |
| Hook, B-roll, loop | `assets/video/{hooks,broll,loops}/` |
| Overlay, chuyển cảnh, component | `apps/intro/src/lesson/` + `scripts/vislib/` |

**Tiêu chí nhận [đề xuất]**:
1. Cùng thế giới hình anime. Video tả thực chỉ nhận làm hook hoặc chuyển ý ngắn.
2. Không có chữ, logo hay dấu của công cụ sinh ảnh/video trong khung.
3. Đặt chữ và nhân vật lên vẫn đọc được.
4. Đủ phân giải khung đích (1920×1080; bản 9:16 nếu dùng cho Short).
5. Ghi nguồn và giấy phép (`CREDITS.md`).

**Điều kiện "xong"** (đã chốt trong `video-pipeline.md`): lesson gọi được, có trong `CATALOG.md`,
`python scripts/test_assets.py` đạt.

Phong cách clone (`style_recipes/`, `src/styles/atri_pv`, `genshin_*`, `subway_map_3d`) là thử nghiệm, **không** thuộc
nhận diện cho tới khi được đưa vào bài giảng theo điều kiện trên **[đề xuất]**.

## 5. Kiểm tra

1. `bun run test` trong `apps/intro` khi sửa code hình.
2. `izumi pipeline build <bài> --stage preview`: DOM audit 0 lỗi, rồi xem ảnh.
3. **[đề xuất]** Xem ảnh ở cỡ điện thoại: đọc được chữ nhỏ nhất không, mắt nhìn đúng chỗ không, có dấu lạ ở góc
   nền không.

## 6. Việc còn mở

| Việc | Ghi chú |
|---|---|
| Chữ sáng trên nền sáng còn ở huy hiệu trình độ của Short (chữ trắng) và phụ đề mẫu thumbnail chung (`rose`) | Đổi khi sửa tới |
| Người nghe vẫn đứng sau người nói khi có bảng | Tách thêm thì che chữ trên bảng; muốn tách phải thu hẹp bảng |
| Video `scenes/intro/`, `scenes/outro/` đều tả thực, phần lớn có hoa anh đào | Chỉ dùng cho hook hoặc theo mùa; chưa có video outro anime |
| Bài đã soạn trước 2026-11-27 giữ `outro.json` cũ | Chạy lại `make_visuals.py` để nhận outro mới |
