# Kế hoạch Chặng 4 · 4.2: ghi "công thức" `visuals.ops.json`

Trạng thái: **bản đề xuất, chưa viết code, chờ thầy duyệt các điểm Q1–Q9 ở mục 6.**
Ngày khảo sát: 2026-12-05, trên `main` = `4876bfa` (sau PR #39).

---

## 1. Khảo sát: hiện trạng thật

### 1.1 `vislib` (Python, `apps/opencut/scripts/vislib/`)

- API công khai mà `make_visuals.py` dùng đi qua `from scripts.vislib import *` (hoặc shim `lessons/_vislib.py`,
  8 bài cũ). `__init__.py` re-export: `Lesson`, `short`, 13 hàm bảng (`cards`, `doc`, `chalkboard`, `reveal_rows`,
  `kaiwa`, `drills`, `compare`, `email`, `grammar`, `chart`, `title_card`, `image_scene`, `chalk`), preset
  (`BG`, `CAMERA`, `ACCENT`, `OVERLAY`, `CAST`, `WHO`...), `resolve_sprite`, `cast`, `AudioManifest`, `TimePoint`...
- `L.save(scenes)` = `check` (guardrails, chỉ in/raise) → `compile` = `enrich_scenes` → bỏ `anchor_ref` của `ink` →
  `LayoutSolver.solve_scenes` → `json.dump(payload, ensure_ascii=False, indent=2)` (không xuống dòng cuối).
  `OPENCUT_SHORT=1` hoặc `emit_short=True` ghi thêm `visuals_9x16.json`.
- `enrichment.py`, `layout_solver.py` thuần (không đọc file, không ngẫu nhiên). Phụ thuộc môi trường nằm ở:
  - `presets.resolve_sprite` và `OUTFITS`: dò file trong `apps/intro/public/izumi-vn/<outfit>/` (fallback pose).
  - `guardrails`: `ACCENTS` liệt kê thư mục Lottie, kiểm file asset tồn tại (chỉ ảnh hưởng `strict` raise, không đổi output).
  - `AudioManifest.from_lesson_dir`: đọc `audio_manifest.json` / `timeline.json` / `project.json` / `words.json` /
    `audio_queries.json` / `script.vi.txt` + `splits.json` của bài.
- Builder **tự sửa đầu vào**: `L.conv(d, ...)` gán thẳng vào `d` rồi trả lại chính `d`.

### 1.2 Kho bài thật `D:\AI\izumi-studio\apps\opencut\lessons` (44 thư mục)

| Nhóm | Số | Ghi chú |
|---|---|---|
| Có `make_visuals.py` | **23** | biz-letter ×15, biz-mail-ch4-2, minna-12/19/20, try-n2 ×4 |
| Có `visuals.json` nhưng **không có** `make_visuals.py` | ~12 | minna-13…18, try-n2-53-59, try-n2-61-65, biz-mail-ch4-1, ptc-vi... (dựng tay hoặc từ công cụ cũ) |
| Không phải bài | ~9 | `_archive`, `_check`, `_jobs`, `backup`, `__pycache__`, `minna-test` (rỗng), `demo-visuals`, `channel-intro-vn`, `Minna-15-short-1` |

Thống kê AST trên 23 file (7.863 dòng): `L.vn` 206 + `vn` 69, `L.audio.at` 147, `L.conv` 74 + `conv` 12, `cards` 71,
`_scene` 46 (hàm tự viết), `kaiwa` 40, `L.practice`/`practice` 65, `L.custom_scene` 32, `L.audio.span` 30, `drills` 26,
`compare` 24, `doc` 22, `chalk` 21, `chalkboard` 21, `_rel_at` 16, `_with_poses` 15, `L.audio.utterance` 15,
`L.intro`/`L.outro` 13, `short` 13, `grammar` 13, `title_card` 11, `resolve_sprite` 8, `L.dialogue` 6, `chart` 5,
`email` 3, `image_scene` 3, `TimePoint.relative_to` 1.

**"Hàm động" trong bài (điểm khó của 4.2):**

| Mẫu | Bài | Hệ quả cho việc ghi |
|---|---|---|
| Hàm tự viết sửa dict sau khi builder trả về: `_scene(spec, bg, sprite, badge)`, `_prep(...)` | minna-12/19/20, try-n2 ×4 | Ghi lời gọi API **không đủ**: phải ghi cả phần sửa (patch) |
| Gán thẳng: `s01["badge"] = "NG!"` | minna-12 | như trên |
| Vòng lặp sửa từng dòng: `_with_poses` (đổi `lines[i].sprite`), `_highlight_dialogue` (thay chuỗi `text` → `[[...]]`) | minna-12, try-n2-1-8/43-47/48-52 | như trên; vòng lặp được "trải phẳng" tự nhiên khi ghi |
| **Sửa biến toàn cục của thư viện**: `CAST["ふみ"] = "cast/fumi/fumi_casual/O01_"` | minna-19/20, try-n2 ×4 (6 bài) | Đổi kết quả của `cast()` bên trong `L.vn`/`L.conv`: phải ghi thành op ngữ cảnh |
| Số giây tính từ audio rồi viết thành số: `_rel_at` → `L.audio.at(c).relative_to(anchor.start_s)`; đọc thuộc tính `anchor.start_s`, `u.cue` | minna-12/19/20, try-n2 | Phương thức ghi được; **đọc thuộc tính thì không**: giá trị bị "nướng" thành hằng số |
| Dict thô không qua builder: `conv({"template": "compare", ...}, 7, 11)` | biz-letter ×8 | Ghi theo giá trị (literal) |
| Tuple vs list, khoá dict là `int` (`danmaku={2: (...)}`), int vs float | hầu hết | Builder phân nhánh theo `isinstance(..., tuple/list/float)`: mã hoá JSON phải giữ được |

### 1.3 Đường cơ sở: chạy lại 23 `make_visuals.py` với `vislib` hiện tại

Chạy trên **bản sao** (scratchpad, không đụng kho thật), so byte với file đang có:

| Kết quả | Bài |
|---|---|
| Chạy được, `visuals.json` **khớp byte** | try-n2-1-8, try-n2-43-47, try-n2-96-99 (**3/23**) |
| Chạy được nhưng **lệch** file đang có (file cũ sinh trước khi có enrichment/layout: thiếu `layout`, `sfx`, `overlay`, `schema_version`...; hoặc `layout.safe_height_px` 600→740) | biz-letter-ch1, -ch1-bai2…5, -ch2-bai1…5 (**10**) |
| `L.save` chạy (lệch) nhưng `short()` **lỗi** (luật `short()` đã siết: "opening VN span must end before grammar cue") | biz-letter-ch3-bai1…5 (**5**) |
| **Lỗi trước khi lưu**: `OVERLAY.BOKEH_WARM` / `SUNBEAM_DIAGONAL` đã bị gỡ khỏi preset | minna-12, minna-19, minna-20, try-n2-48-52 (**4**) |
| **Lỗi guardrail `strict`**: ảnh `imeji-images/img_1a2158...png` không có trên máy | biz-mail-ch4-2 (**1**) |

Kết luận quan trọng: **`visuals.json` đang nằm trong kho không phải là golden dùng được**. Golden của 4.2 phải là
"output của `vislib` hiện tại tại thời điểm ghi", và chỉ phủ được những bài còn chạy được.

---

## 2. Thiết kế `visuals.ops.json` (schema `izumi.vislib.ops/1`)

### 2.1 Nguyên tắc

1. **Ghi theo thời điểm chạy, không phân tích mã.** Vòng lặp, `if`, hàm tự viết đều tự "trải phẳng" thành chuỗi op.
2. **Chỉ ghi lời gọi ở tầng ngoài cùng** (bộ đếm độ sâu): `L.vn` gọi `resolve_sprite`/`cast` bên trong thì không ghi.
3. **Mọi thứ người dùng sửa ngoài API thành op `patch`** (diff JSON giữa ảnh chụp lần cuối và trạng thái lúc đối
   tượng được dùng lại). Phần builder tự sửa (vd `L.conv` sửa `d`) **không** thành patch vì phát lại sẽ tự tái tạo.
4. **Mỗi op lưu cả `result`** (giá trị trả về đã mã hoá): phát lại so từng op, tìm ngay op lệch đầu tiên; đồng thời
   cho 4.3 bộ golden vào/ra theo từng hàm miễn phí.
5. **File tự kiểm**: ghi `sha256` của mọi file đầu vào đã đọc và mọi file đầu ra đã ghi.

### 2.2 Khung file

```json
{
  "schema": "izumi.vislib.ops/1",
  "recorder": {"vislib_sha256": "<băm toàn bộ scripts/vislib/*.py>", "python": "3.x.y"},
  "lesson": {"name": "minna-12", "script": "make_visuals.py"},
  "env": {
    "OPENCUT_SHORT": null,
    "outfits": ["izumi_apron", "..."],
    "sprite_index": {"izumi_travel": ["O01_happy.png", "O01_smile.png", "..."]}
  },
  "inputs": [
    {"path": "minna-12.script.vi.txt", "sha256": "..."},
    {"path": "minna-12.audio_manifest.json", "sha256": "..."}
  ],
  "ops": [ ... ],
  "outputs": [
    {"path": "minna-12.intro.json", "sha256": "...", "op": 1},
    {"path": "minna-12.visuals.json", "sha256": "...", "op": 412},
    {"path": "minna-12.short.visuals.json", "sha256": "...", "op": 413}
  ],
  "complete": true,
  "issues": []
}
```

`sprite_index` chỉ chứa các outfit thực sự dùng, để Rust phát lại `resolve_sprite` (fallback pose) mà không cần
cây `public/`. `inputs` dùng ở 4.4: Rust đọc lại đúng các file đó (port `AudioManifest` ở 4.3) và báo lệch băm.

### 2.3 Op

```json
{"id": 7, "op": "title_card", "args": ["第{だい}12課{か} ..."], "kwargs": {"subtitle": "...", "tone": "pink"},
 "result": {"template": "title", "title": "...", "subtitle": "...", "tone": "pink"}}
{"id": 8, "op": "patch", "target": {"$ref": 7},
 "patch": [{"op": "add", "path": "/badge", "value": "NG!"}]}
{"id": 9, "op": "L.conv", "self": {"$ref": 0}, "args": [{"$ref": 7}, 0, 1],
 "kwargs": {"accent_at": {"$ref": 6}, "sfx": [{"kind": "impact_flash_hit", "at_s": 0.0}]}, "result": {"$same": 7, "value": {...}}}
{"id": 12, "op": "set_global", "name": "CAST", "key": "ふみ", "value": "cast/fumi/fumi_casual/O01_"}
```

Danh sách `op` (đủ cho 23 bài, khép kín theo `__all__`):

| Nhóm | Op |
|---|---|
| Bài | `Lesson` (outfit, warn_script, audio_manifest), `L.vn`, `L.practice`, `L.dialogue`, `L.conv`, `L.custom_scene`, `L.intro`, `L.outro`, `L.check`, `L.compile`, `L.save`, `short`, `L.N`, `L.E` |
| Thời gian | `L.audio.at`, `.span`, `.utterance`, `.word`, `.track`, `VoiceoverTracker.point_at_text/point_at_bookmark/time_of_bookmark/...`, `TimePoint.relative_to`, `TimeAnchor.with_trigger` |
| Bảng | 13 hàm của `boards.py` |
| Preset | `resolve_sprite`, `cast`, `bg_for_outfit`, `izumi_prefix` (khi người dùng gọi trực tiếp) |
| Ngữ cảnh | `set_global` (CAST, và bất kỳ dict/class preset nào bị sửa), `patch` |

### 2.4 Mã hoá giá trị (JSON có thẻ `$`)

| Python | JSON | Lý do |
|---|---|---|
| `tuple` | `{"$tuple": [...]}` | builder phân biệt `(cue, until)` với list, `danmaku` list vs tuple |
| dict có khoá không phải `str` | `{"$dict": [[2, v], ...]}` | `danmaku={2: ...}`, `bubbles` (giữ thứ tự chèn và kiểu khoá) |
| `int` / `float` | giữ nguyên `1` / `1.0` | `custom_scene` cấm float; output in `2` khác `2.0` |
| Đối tượng đã ghi (dict/list do op trước trả về, cùng `id()`) | `{"$ref": <op id>}` | giữ đúng aliasing; patch nhắm vào đúng đối tượng |
| `TimePoint` / `TimeAnchor` / `Utterance` / `VoiceoverTracker` | `{"$ref": <op id>}`; nếu người dùng tự dựng: `{"$obj": "TimePoint", "fields": {...}}` | phát lại tính lại từ audio, không chép số |
| dict thật có đúng một khoá bắt đầu `$` | `{"$lit": {...}}` | chống nhầm thẻ |
| `NaN`/`inf`, hàm, lớp lạ | ghi vào `issues`, `complete: false` | không bao giờ làm hỏng lần chạy thật |

Recorder giữ tham chiếu mạnh tới mọi đối tượng đã ghi để `id()` không bị tái dùng sau GC.

### 2.5 Phát hiện patch

- Mỗi đối tượng được theo dõi (kết quả op) có "ảnh chụp" JSON.
- **Trước** mỗi op: duyệt đối số (kể cả lồng nhau, vd danh sách `scenes` của `L.save`), với mỗi đối tượng được theo
  dõi so trạng thái hiện tại với ảnh chụp → phát op `patch` (RFC 6902 thu gọn: `add`/`replace`/`remove`, đường dẫn
  JSON Pointer) rồi cập nhật ảnh chụp.
- **Sau** mỗi op: chụp lại đối số và kết quả (phần builder tự sửa không thành patch).
- Thay đổi toàn cục (`CAST`, `WHO`, thuộc tính lớp `BG`/`OVERLAY`...): so trước mỗi op với ảnh chụp lần trước →
  `set_global`.

### 2.6 Giới hạn đã biết (ghi rõ, không che)

- **Đọc thuộc tính** (`anchor.start_s`, `u.cue`) không ghi được mà không bọc proxy (rủi ro đổi hành vi). Giá trị rơi
  vào op sau như hằng số. Phát lại byte vẫn khớp, nhưng nếu audio đổi thì số đó không tự cập nhật. Recorder đếm
  `baked_literals` (heuristic: float/int trùng thời điểm hoặc cue của audio) để 4.5 biết bài nào phụ thuộc kiểu này.
- `patch` giữ trung thực nhưng không mang ngữ nghĩa ("đổi pose dòng 3"). 4.5 quyết định có cho Nagi viết patch hay
  phải nâng thành API thật (vd `poses=[...]` trong `L.vn`).

---

## 3. Bật ghi mà không đổi 1 byte đầu ra

- Biến môi trường: `IZUMI_RECORD_OPS=1` (ghi `<ten>.visuals.ops.json` cạnh `visuals.json`) hoặc
  `IZUMI_RECORD_OPS=<thư mục>` (ghi ra nơi khác, dùng cho chạy hàng loạt).
- Module mới `scripts/vislib/recorder.py`, **chỉ được import khi biến bật** (trong `__init__.py`:
  `if os.environ.get("IZUMI_RECORD_OPS"): from . import recorder; recorder.install(globals())`). Khi tắt: không
  import, không bọc, đường chạy giống hệt hôm nay.
- `install()` bọc tại chỗ: hàm export của package (để lời gọi trong nội bộ `vislib` đi bằng tham chiếu module riêng,
  tự nhiên không bị ghi), phương thức lớp `Lesson`, `AudioManifest`, `TimePoint`, `TimeAnchor`, `VoiceoverTracker`.
  Mỗi wrapper: mã hoá đối số **trước** khi gọi (vì `L.conv` sửa đầu vào) → gọi hàm gốc với **đúng** đối số →
  trả lại **đúng** đối tượng → mã hoá kết quả. Mọi lỗi của recorder bị nuốt và ghi vào `issues`; lỗi của hàm gốc
  được ghi rồi ném lại y nguyên (bài lỗi vẫn lỗi như cũ).
- Ghi file ops: sau mỗi op có đầu ra (`L.save`, `L.intro/outro(save=True)`, `short`) và lúc thoát (`atexit`), ghi
  đè nguyên tử (file tạm + `os.replace`).
- `stdout`/`stderr` không đổi (recorder không in gì trừ khi `IZUMI_RECORD_OPS_DEBUG=1`).
- **Kiểm chứng "0 byte"** (bắt buộc trong PR): với mỗi fixture và mỗi bài chạy được, chạy 2 lần (tắt/bật ghi) trên 2
  bản sao, `cmp` mọi file đầu ra; thêm test `pytest`/`unittest` trong `apps/opencut/tests/`.
- Gate Coder Rust (`CODER_VISLIB_IMPORT`...) không bị ảnh hưởng vì `make_visuals.py` không đổi.

---

## 4. Kho golden

### 4.1 Trong repo (CI)

`tests/golden_lessons/fixtures/vislib_ops/<ca>/`:

```
make_visuals.py          (nguồn, chỉ để đọc)
inputs/                  (script.vi.txt, splits.json, audio manifest/timeline/words, project.yaml, custom_scenes/*.tsx)
visuals.ops.json         (đầu vào của 4.4)
expected/<ten>.visuals.json, .short.visuals.json, .intro.json, .outro.json, (.visuals_9x16.json)
```

- **Ca tổng hợp** (`synthetic/NN_*`, mỗi ca vài chục dòng): một ca cho mỗi op và mỗi mẫu khó ở bảng 1.2 (tuple/int
  key, `$ref` + `patch`, `set_global CAST`, `L.conv` sửa đầu vào, `custom_scene`, `chalk` với `TimePoint`, `short`,
  `OPENCUT_SHORT=1`, `splits.json`, bài không có audio → fallback script, bài lỗi giữa chừng).
- **Ca thật thu gọn** (đề xuất 3 bài): biz-letter-ch1 (shim `_vislib`, dict thô, `splits.json`, 169 KB đầu vào),
  try-n2-43-47 (`_scene` + `_highlight_dialogue` + `CAST`), try-n2-96-99 (`custom_scene`). Đầu vào audio 1–2,5 MB
  mỗi bài: xem Q4.
- Sinh bằng `python tools/gen_vislib_ops_golden.py` (chạy `make_visuals.py` trong thư mục tạm qua subprocess,
  thư viện chuẩn), có `--check` cho CI như `gen_gate_parity_golden.py`. Golden do Python sinh, không sửa tay.
- Test Rust 4.2 chỉ parse được `visuals.ops.json` (struct serde `OpsFile`, ts-rs nếu cần) + test drift giữa danh sách
  op Rust và `recorder.py`. Phát lại thật là việc của 4.4.

### 4.2 Chạy hàng loạt trên kho thật (ngoài repo)

`python tools/record_vislib_ops.py --lessons D:\AI\izumi-studio\apps\opencut\lessons --out <thư mục> [--only ...]`:

1. Với mỗi thư mục: phân loại `NOT_LESSON` / `NO_MAKE_VISUALS` / có `make_visuals.py`.
2. Sao đầu vào sang thư mục tạm (**không bao giờ ghi vào kho thật**), chạy 2 lần (tắt/bật ghi), timeout 120 s.
3. Kiểm: (a) hai lần chạy khớp byte, (b) bộ phát lại Python (Q6) tái tạo khớp byte từ ops, (c) so với file đang có
   trong kho (chỉ để báo cáo, `STALE` không phải lỗi).
4. Ghi `<out>/<ten>/{visuals.ops.json, inputs/, expected/}` + `<out>/report.json` + `report.md`: trạng thái, số op,
   số patch, số `set_global`, số `baked_literals`, op lệch đầu tiên nếu có.
5. Test Rust `#[ignore]` đọc `IZUMI_OPS_GOLDEN_DIR` (giống `IZUMI_LESSONS_DIR` ở 4.1) để 4.4 chạy tay trên kho.

Kỳ vọng theo đường cơ sở hôm nay: 13 bài ghi trọn (3 khớp file đang có + 10 lệch-vì-cũ), 5 bài ghi được
`visuals.json` nhưng `short()` lỗi, 5 bài lỗi trước khi lưu, ~12 bài không có `make_visuals.py`.

---

## 5. Rủi ro

| # | Rủi ro | Mức | Giảm thiểu |
|---|---|---|---|
| R1 | Recorder làm đổi output (sửa đối số khi mã hoá, ép kiểu, thứ tự dict) | Cao | Mã hoá chỉ đọc; trả đúng đối tượng; kiểm tắt/bật khớp byte trên toàn kho là điều kiện merge |
| R2 | Ops thiếu thông tin (patch sót, alias sót, thuộc tính nướng) → 4.4 không thể khớp | Cao | Mỗi op lưu `result`; bộ phát lại Python chứng minh ops đủ ngay ở 4.2, trước khi viết Rust |
| R3 | Kho bài không tái tạo được với `vislib` hiện tại (20/23 lệch hoặc lỗi) | Cao | Golden = output hiện tại; tiêu chí "100% kho" của 4.4 định nghĩa lại (Q1, Q2) |
| R4 | Phụ thuộc môi trường: fallback sprite theo file có trên máy, kiểm asset `strict`, `OPENCUT_SHORT` | Trung bình | Chụp `sprite_index` + `env` vào ops; chạy hàng loạt trên máy có cây asset đầy đủ |
| R5 | `vislib` tiếp tục đổi trong lúc làm Chặng 4 → golden trôi | Trung bình | `vislib_sha256` trong ops; CI `--check`; ⚠️ đề xuất đóng băng hành vi `vislib` (chỉ thêm) tới hết 4.4 |
| R6 | Định dạng số của `json.dump` (float `1e-05`, `600` vs `600.0`, `ensure_ascii=False`) khó khớp ở Rust | Trung bình (rơi vào 4.4) | Ghi sẵn vài ca số "khó" vào ca tổng hợp; ghi rõ "khớp byte" không chuẩn hoá ngoài việc so `sha256` |
| R7 | Kích thước: `result` từng op + đầu vào audio 1–2,5 MB/bài | Thấp | Q4, Q5 |
| R8 | `id()` tái dùng, đối tượng chia sẻ giữa 2 cảnh | Thấp | Giữ tham chiếu mạnh; `$ref` theo danh tính |
| R9 | Biến toàn cục bị sửa ở nơi recorder không quét (module khác, thuộc tính lớp lạ) | Thấp | Quét toàn bộ tên export của package trước mỗi op; ca tổng hợp riêng |

---

## 6. Điểm cần thầy quyết định trước khi code

| # | Câu hỏi | Đề xuất |
|---|---|---|
| **Q1** | Golden "visuals ra" lấy từ đâu: output của `vislib` hiện tại lúc ghi, hay `visuals.json` đang có trong kho (chỉ 3/23 khớp)? | **Output hiện tại.** File cũ chỉ dùng để báo cáo `STALE` |
| **Q2** | 10 bài lỗi với `vislib` hiện tại (4 thiếu preset `BOKEH_WARM`/`SUNBEAM_DIAGONAL`, 5 `short()` siết luật, 1 thiếu ảnh) xử lý thế nào? | (a) Ghi phần chạy được, đánh dấu `complete: false`, **không** đưa vào tiêu chí 4.4; (b) riêng 4 bài preset: thầy chọn thêm lại preset vào `vislib` (liên quan quyết định overlay chờ duyệt ở 4.1) hay sửa bài ở repo bài. Không tự sửa bài |
| **Q3** | ~12 bài không có `make_visuals.py` (minna-13…18, try-n2-53-59, 61-65...) | Ngoài phạm vi 4.2/4.4 (đã được 4.1 kiểm parse). Tiêu chí 4.4 đổi thành "100% bài ghi trọn" |
| **Q4** | Đưa bài thật vào repo (3 bài, ~5 MB đầu vào audio) hay chỉ ca tổng hợp + kho ngoài? | 1 bài thật nhỏ (biz-letter-ch1) + ca tổng hợp trong repo; bài lớn để ở kho ngoài (`IZUMI_OPS_GOLDEN_DIR`) |
| **Q5** | Mỗi op lưu `result` đầy đủ hay chỉ băm? | **Đầy đủ** (dò lệch và làm golden cho 4.3); nếu file quá 5× `visuals.json` thì chuyển sang băm cho `L.save`/`L.compile` |
| **Q6** | Viết **bộ phát lại Python** (`recorder.replay`) ngay ở 4.2 để chứng minh ops đủ? Đây là công cụ kiểm, không phải đường dựng mới (luật 11), nhưng xin phép rõ | **Có.** Không nối vào `4_build.py` |
| **Q7** | File ops ghi ở đâu khi bật: cạnh `visuals.json` trong bài hay chỉ thư mục chỉ định? Có cho `4_build.py` bật mặc định không? | Cả hai cách qua giá trị biến; **không** bật mặc định trong `4_build.py` ở 4.2 |
| **Q8** | Chấp nhận op `patch` và `set_global` trong schema v1? | **Có** (bắt buộc để trung thực: 7/23 bài có hàm tự viết sửa dict, 6/23 bài sửa `CAST`). 4.5 quyết định Nagi có được viết chúng không |
| **Q9** | Đóng băng hành vi `vislib` (chỉ thêm, không đổi output) tới hết 4.4? | **Có**, mọi thay đổi `vislib` phải sinh lại golden trong cùng PR |

---

## 7. Thứ tự làm sau khi duyệt (dự kiến 1 PR, ~4–5 ngày)

1. `recorder.py`: mã hoá giá trị + bọc + patch/global + ghi file; móc vào `__init__.py` sau cờ.
2. Ca tổng hợp + test Python "tắt/bật khớp byte" + bộ phát lại Python (nếu Q6 duyệt).
3. `tools/gen_vislib_ops_golden.py` (`--check`) + fixture trong repo; CI chạy `--check`.
4. Crate `izumi-vislib`: struct `OpsFile` parse toàn bộ fixture + test drift danh sách op.
5. `tools/record_vislib_ops.py` chạy trên 44 thư mục thật → `report.md`; dán số liệu vào PR.
6. README "Lịch sử thay đổi", `docs/LO-TRINH-RUST.md` (bảng Tiến độ, tiêu chí 4.4 theo Q1–Q3), `apps/opencut/README.md`
   (vì sửa `scripts/vislib`), `CATALOG.md` mục "ghi ops".
