# Video quảng bá và kỷ niệm

Đường dựng riêng cho video **giới thiệu, quảng bá, kỷ niệm** (người dùng cho phép lưu thành pipeline ngày 2026-11-27).
**Không dùng cho bài giảng**: bài giảng vẫn theo `.agent/rules/video-pipeline.md` và `pipeline/4_build.py`.
Mẫu đầu tiên: [`trailer-kenh/`](trailer-kenh/).

## Phong cách

Opening visual novel: cận mặt rõ rồi lùi ra toàn cảnh; hạt vàng và bokeh hòa vào nền, chừa vùng mặt; tên chữ lớn đè
lên hình; ánh sáng loé; chớp trắng kèm tiếng vút khi đổi cảnh. Chữ trên màn hình tiếng Việt, tên và lời thoại tiếng
Nhật (`DESIGN.md` 2.6). Video đăng trang kênh phải hiểu được khi tắt tiếng.

## Các mốc (dừng chờ người dùng duyệt ở mỗi mốc)

| Mốc | Việc | Lệnh |
|---|---|---|
| 1 | `brief.md`: người xem, mục tiêu, độ dài, danh sách cảnh | |
| 2 | `video.json`, ảnh tĩnh từng cảnh | `python promo/build.py <tên> --stage stills` |
| 3 | Nháp 960×540 có giọng và nhạc | `python promo/build.py <tên> --stage draft` |
| 4 | Bản 1920×1080, kiểm QC; người dùng tự đăng | `python promo/build.py <tên> --stage final` |

Lệnh chạy trong `apps/opencut`. Giọng cần textts và AivisSpeech (`hub\izumi.cmd up`). `build.py` gọi giọng qua
`textts.assemble`, trộn nhạc bằng `scripts/lesson_audio.py mix`, kiểm bằng `scripts/lesson_qc.py video`, làm mờ dần
nhạc 2 giây cuối. `stills/` và `out/` không vào git.

## Làm video mới

1. Tạo `promo/<tên>/brief.md` và `promo/<tên>/video.json` (chép `trailer-kenh/video.json`).
2. Ảnh nhỏ hơn khoảng 3000 px mà cần cận cảnh thì phóng trước:
   `python promo/upscale.py <ảnh...> --out apps/intro/public/illustrations/<bộ>/trailer`
3. Soi ảnh trước khi dùng: chữ lạc đề, dấu công cụ sinh. Sửa trên bản sao.
4. Chạy lần lượt các mốc.

## `video.json`

```jsonc
{
  "art": "illustrations/character_art/trailer",      // thư mục ảnh, dưới apps/intro/public
  "music": { "file": "assets/audio/bgm/lyria_....mp3", "db": -7 },   // kho Google Lyria
  "transition_sfx": "whoosh",                         // "" để tắt
  "people": { "izumi": { "kanji": "泉{いずみ}", "romaji": "IZUMI", "role": "Cô giáo", "accent": "#f472b6", "voice": "1431611904" } },
  "shots": [ ... ]                                    // theo thứ tự; tổng `seconds` là độ dài video
}
```

**Cảnh `art`** (tranh toàn khung):

| Trường | Ý nghĩa |
|---|---|
| `id`, `seconds`, `file` | tên cảnh, độ dài, ảnh trong `art` |
| `camera` | mốc `{t, x, y, s, cut}`: giây, điểm nhìn (0..1), độ phóng; `cut: true` là nhảy thẳng. Mốc đầu `t: 0` |
| `face` | vị trí mặt `[x, y]` để hạt sáng chừa ra; nhiều mặt: `[[giây, x, y], ...]` |
| `leak`, `cuts`, `seed` | độ mạnh ánh sáng loé 3 giây đầu; giây có chớp trong cảnh; hạt giống của hạt sáng |
| `text` | `kind`: `title-bottom` {title, sub} · `title-top` {title, channel} · `name` {who, corner, more} · `trait` {who, corner, big, small}; đều có `at` (giây) |
| `chibi` | thẻ nhân vật chibi của bài giảng: {at, caption, sprites} |
| `endScreen` | ảnh tĩnh vẽ thêm ô thẻ kết thúc YouTube để duyệt (không có trong video) |
| `review` | các giây lấy ảnh tĩnh |

**Cảnh `quote`** (một nhân vật nói một câu): `who`, `back` (tranh làm nền mờ), `cutout` (ảnh tách nền), `jp` (có
furigana), `vi`, `voiceAt` (giây bắt đầu đọc, mặc định 1.5). Giọng lấy từ `people[who].voice`; câu dài hơn cảnh thì
`build.py` báo lỗi.

## Lưu ý

- Chuẩn nhận diện (màu, font, nhân vật, mùa) theo `DESIGN.md`.
- Mọi điều quảng cáo phải đang có thật trên kênh.
- Cần thêm kiểu cảnh hay kiểu chữ thì sửa `_kit/`, rồi chạy `python -m unittest discover -s promo -p "test_*.py"`.
