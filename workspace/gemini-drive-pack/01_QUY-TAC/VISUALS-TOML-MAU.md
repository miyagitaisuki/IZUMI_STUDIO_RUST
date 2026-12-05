# Mẫu `visuals.toml` (dữ liệu thuần, Chặng 4 · 4.5)

Dùng để viết tay `visuals.json` thay cho `make_visuals.py`. Dịch bằng `izumi-vislib::visuals_toml`; mẫu đầy đủ là
`tests/golden_lessons/fixtures/visuals_toml/biz-mail-ch4-2/visuals.toml`.

## Quy tắc

- Dòng đầu bắt buộc: `schema = "izumi.visuals.toml/1"`. Tùy chọn: `outfit = "izumi_teacher"`.
- Mỗi cảnh là một `[[scene]]` với `call = "vn" | "dialogue" | "practice" | "conv" | "custom_scene"`.
- Số cue viết thẳng: `cue = 0`, `until = 2`. Khoá bảng số (`danmaku`, `bubbles`) viết trong dấu nháy: `"2" = [...]`.
- Nền: tên trong bảng `BG` (ví dụ `"CLASS"`, `"OFFICE"`) hoặc đường dẫn có `/`.
- Bảng dựng sẵn (cards, email, compare, title_card...) viết bằng `{ fn = "<tên>", args = [...], kwargs = {...} }`,
  gắn vào `board`, `ink` hoặc `data` (của `conv`).
- Bộ (tuple) của Python: mảng toàn giá trị đơn nằm **trong** một mảng (ví dụ mục của `items`, `body`) tự thành bộ.
  Khi cần bộ đứng riêng, viết `{ tuple = [...] }`.
- TOML không có `null`: dùng chuỗi rỗng `""` cho icon (boards bỏ icon khi rỗng).
- `[intro]`, `[outro]` (ghi file riêng), `[short]`, `[save]` (`check`, `strict`) là các bảng đơn.

## Ví dụ ngắn

```toml
schema = "izumi.visuals.toml/1"
outfit = "izumi_teacher"

[[scene]]
call = "vn"
cue = 0
until = 2
bg = "OFFICE"
sprite = "explaining.png"
danmaku = { "1" = ["寒{さむ}い", "lạnh"] }

[[scene]]
call = "vn"
cue = 3
until = 5
bg = "CLASS"
board = { fn = "cards", args = ["今日の言葉", [["寒{さむ}い", "lạnh", "🥶", 3], ["食{た}べる", "ăn", "", 4]]] }

[[scene]]
call = "practice"
cue = 0
until = 1
question = "「寒い」は？"
options = ["lạnh", "nóng"]
answer = 0
explain = "Đúng."

[save]
check = true
```

## Kiểm trước khi giao

1. `cargo test -p izumi-vislib --test visuals_toml_golden` (dịch và so byte với `expected/`).
2. Gate: `izumi_vislib::visuals_toml::check` (cùng luật `validate_visuals` của gate Coder).

## Dựng bài

- `izumi build lessons/<ten>` dựng từ `visuals.toml` qua bước `vislib_toml` (không cần `make_visuals.py`).
- Bài có cả `visuals.toml` và `make_visuals.py` thì dừng báo lỗi; chọn bằng `--visuals toml` hoặc `--visuals make`.
- Log: `lessons/<ten>/_logs/vislib_toml.log` (JSON lines, dòng cuối là tóm tắt). Lỗi gate ghi kèm chỉ số cảnh và nhãn (`id` hoặc `template`).

