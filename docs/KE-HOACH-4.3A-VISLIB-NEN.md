# Kế hoạch Chặng 4 · 4.3 · Đợt 4.3a: port 6 module nền của `vislib` sang `izumi-vislib`

Trạng thái: **bản đề xuất, chưa viết code, chờ thầy duyệt các điểm D1–D10 ở mục 5.**
Ngày khảo sát: 2026-12-05, trên `main` = `b89dff7` (sau PR #40).

Phạm vi: `apps/opencut/scripts/vislib/{presets,profiles,boards,effects_menu,asset_index,guardrails}.py`
(1 404 dòng) → `crates/izumi-vislib`. Thứ tự trong lộ trình (mục 4.3): `presets`/`profiles` → `guardrails` →
(4.3b) `timelock` → `layout_solver` → `enrichment`.

---

## 1. Khảo sát: hiện trạng thật

### 1.1 Từng module

| Module | Hàm/hằng công khai | Thuần? | Phụ thuộc ngoài | Ai gọi |
|---|---|---|---|---|
| `presets.py` (265) | `BG`, `CAMERA`, `ACCENT`, `OVERLAY` (lớp hằng), `THUMBS`, `MOCKUPS`, `CHARACTER_ART`, `OUTFITS`, `OUTFIT_DEFAULT_BG`, `WHO`, `CAST`, `IZUMI`, `DEFAULT_*_BG`, `SPEAKER_IZUMI`; `bg_for_outfit`, `izumi_prefix`, `resolve_sprite`, `cast` | Không | `OUTFITS` liệt kê `public/izumi-vn/izumi_*` **lúc import**; `resolve_sprite` dò file; env `IZUMI_VISLIB_PUBLIC_DIR` | `make_visuals.py` (4 hàm nằm trong `RECORDED_FUNCS`), builder; `CAST`/`WHO`/`OUTFIT_DEFAULT_BG` bị bài sửa (`global_patch` trong ops) |
| `profiles.py` (172) | `PROFILES`, `LEVEL_PRESETS`, `build_project_profile`, `get_project_lane`, `save/load_project_yaml`, `load_style_recipe` | Một phần | PyYAML (nhập trong hàm), đọc/ghi file | `1_get_brief.py`, `3_gate_coder.py`; `izumi-gate::lane` đã port `get_project_lane` |
| `boards.py` (297) | 13 hàm dựng bảng: `cards`, `doc`, `chalkboard`, `reveal_rows`, `kaiwa`, `drills`, `compare`, `email`, `grammar`, `chart`, `title_card`, `image_scene`, `chalk` | Có | `guardrails.check_ink_text`; `timelock.TimePoint` (trong `_chalk_time_fields`) | `make_visuals.py` (cả 13 nằm trong `RECORDED_FUNCS`) |
| `effects_menu.py` (127) | `OVERLAY_MENU`, `ACCENT_MENU`, `overlay_menu`, `accent_menu`, `scene_overlay_kinds`, `ceiling_warnings`, `effect_warnings` | Có (trừ `ACCENTS`) | `guardrails.ACCENTS` (thư mục Lottie), `OVERLAY_KINDS` | `1_get_brief.py`, `2_gate_director.py` |
| `asset_index.py` (75) | `GROUPS`, `scan_group`, `scan`, `newest`, `markdown` | Không | Quét đĩa, `mtime`, theo symlink | `1_get_brief.py` (`build/assets.md`), `python -m scripts.vislib assets` |
| `guardrails.py` (468) | `TEMPLATES`, `TONES`, `ACCENTS`, `ASPECTS`, `SFX_KINDS`, `OVERLAY_KINDS`, `DEPRECATED_OVERLAY_KINDS`, `VI_*_MAX`; `strip_tags`, `japanese_outside_quotes`, `is_vietnamese`, `explanation_fields`, `word_count`, `check_ink_text`, `check_script_lines`, `validate_visuals` | Không | `ACCENTS` = `os.listdir(lottie)` **lúc import, crash nếu thiếu thư mục**; kiểm file asset; env `IMEJI_BG_DIR`, `IZUMI_VISLIB_SKIP_ASSET_CHECK` | builder (`L.check`/`L.save`), gate Director/Coder, test |

### 1.2 Phụ thuộc chéo cần xử lý trước

- `boards.chalk` → `timelock.TimePoint.to_dict()` (lộ trình xếp `timelock` ở 4.3b). Xem D6.
- `boards.chalk` → `guardrails.check_ink_text`; `effects_menu` → `guardrails.ACCENTS`, `OVERLAY_KINDS`.
  ⇒ thứ tự code thực tế: `py` (ngữ nghĩa Python) → `presets` → `profiles` → `guardrails` → `boards` → `effects_menu` → `asset_index`.
- `izumi-gate` đã có bản port riêng một phần: `jp_text.rs` (`strip_tags`, `outside_quotes`, regex JP/VI),
  `lane.rs` (`get_project_lane` + đọc `project.yaml`), `storyboard.rs` (`DEPRECATED_OVERLAY_KINDS`, nạp `ACCENTS`
  từ Lottie, fail-closed). Lưu ý `jp_text::strip_tags` dùng `trim()` của Rust, khác `str.strip()` của Python ở
  `\x1c`–`\x1f` (xem 4.1). Xem D5.

### 1.3 "Hành vi Python" phải đóng băng (Q9), dễ sai khi port

| # | Hành vi | Ở đâu | Hệ quả Rust |
|---|---|---|---|
| H1 | `isinstance(x, (int, float))` nhận cả `True`/`False` | `validate_visuals` (anchor, chart value, ink x, font_scale, sfx at_s) | `ink.x = true` ⇒ cảnh báo `x=True`; không coi bool là lỗi |
| H2 | `isinstance(cue, int) and not bool`: `1.0` là float ⇒ cue sai | `validate_visuals` | Phải giữ phân biệt Int/Float theo **dạng chữ** của JSON (`1` vs `1.0`) |
| H3 | Truthiness: `if icon`, `if rest and rest[0]`, `title or name`, `style or "default"`, `if stamps` | `boards`, `profiles` | `0`, `0.0`, `""`, `[]`, `{}`, `None`, `False` là "rỗng" |
| H4 | `str(x)` / `{x!r}` của giá trị bất kỳ trong thông điệp | `str(raw.get("title",""))`, `got {t!r}`, `invalid cue {cue!r}`, `x={x}` | Cần `py_str`/`py_repr` (float `1e-05`, `1.0`, `True`, `None`, `['a']`, quote `'`/`"`) |
| H5 | `len()` đếm code point; `str.strip()`/`split()` theo bảng khoảng trắng Python | khắp `guardrails` | `chars().count()`; tự viết `py_strip`/`py_split` (Rust `trim` thiếu `\x1c`–`\x1f`) |
| H6 | `round(x, 3)` làm tròn đúng nửa-về-chẵn trên giá trị nhị phân | `chalk` (`size`) | `py_round` (KHÔNG CHẮC `format!("{:.3}")` của Rust cho kết quả giống hệt mọi ca: kiểm bằng golden corpus) |
| H7 | Thứ tự khóa dict = thứ tự chèn; `d.update(opts)` giữ vị trí khóa cũ | mọi hàm `boards`, `build_project_profile` | `serde_json::Map` của workspace **không** bật `preserve_order` (sắp xếp khóa). Xem D1 |
| H8 | `$tuple` khác list: `_chalk_time_fields` chỉ nhận tuple `(str, số)`; `drills` phân biệt dict/tuple | `boards` | Kiểu đầu vào phải giữ được tuple (khớp mã hoá `$tuple` của `recorder.py`) |
| H9 | Crash Python trên đầu vào lệch: `m.get(...)` khi `m` không phải dict, `dm["meaning"].strip()` khi meaning là số, unpack tuple thiếu phần tử, `set()` trên accent là dict | `validate_visuals`, `effect_warnings`, `boards` | Rust trả `Err` có kiểu, không panic. Xem D2 |
| H10 | `1 == 1.0 == True` trong `set()` và so `a == accents[i-1]` | `effect_warnings` | Cần `py_eq`/`py_hash_key` |
| H11 | Regex lookbehind `(?<!第)(?:(?<![0-9０-９])[48]|[四八])課` | `check_script_lines` | Crate `regex` không có lookbehind ⇒ viết tay bộ quét (không thêm `fancy-regex`) |
| H12 | `compare(..., left_items="abc")` ⇒ `list("abc")` = từng ký tự | `boards.compare` | Giữ đúng (chuỗi ⇒ danh sách ký tự) |
| H13 | `OUTFITS`, `ACCENTS` sắp theo code point; Python `sorted(str)` = Rust `Ord` trên UTF-8 | `presets`, `guardrails` | Không cần xử lý thêm, có test |
| H14 | `scan_group`: chọn đuôi theo thứ hạng trong tuple, cắt nhánh `anime_bg_sd15_v1` **ở mọi tầng** dưới `illustrations`, theo symlink | `asset_index` | `walkdir::follow_links(true)`; vòng symlink: Python lặp vô hạn, Rust báo lỗi (D10) |

---

## 2. Bộ golden vào/ra sinh từ Python (quy tắc 13, có `--check` trong CI)

### 2.1 Nguyên tắc

- Golden **do Python sinh, không sửa tay**. Một công cụ mới `tools/gen_vislib_core_golden.py` (chỉ thư viện chuẩn,
  quy tắc 6), có `--check` (thoát 1 khi lệch, in vị trí lệch đầu tiên như `gen_vislib_ops_golden.py`).
- Đầu vào mã hoá **cùng định dạng với `recorder.py`** (`$tuple`, `$ref` không dùng; thêm `$timepoint` nếu D6
  chọn phương án A): bộ phát lại 4.4 sẽ đưa đúng các giá trị này vào Rust, nên golden 4.3a cũng là kiểm thử
  đơn vị của 4.4.
- File ghi bằng `json.dumps(..., ensure_ascii=False, indent=1)` + LF + xuống dòng cuối; `--check` so **byte** sau
  khi chuẩn hoá CRLF→LF (bài học PR #40: lệch 28/29 op vì CRLF).
- Môi trường chạy cố định, ghi trong đầu file golden: `PYTHONUTF8=1`, `PYTHONHASHSEED=0`,
  `IZUMI_VISLIB_PUBLIC_DIR=tests/golden_lessons/fixtures/vislib_core/_public`, `IZUMI_VISLIB_LOTTIE_DIR=...` (D4),
  `IMEJI_BG_DIR` trỏ thư mục rỗng cố định; ghi `sha256` của 6 file nguồn Python (`source_sha256`) để biết golden
  sinh từ phiên bản nào (Q9: sửa `vislib` ⇒ sinh lại golden trong cùng PR).

### 2.2 Bố cục

```
tests/golden_lessons/fixtures/vislib_core/
  _public/                      # cây asset giả cố định (file rỗng), D4
    izumi-vn/izumi_teacher/O01_{explaining,smile,neutral}.png
    izumi-vn/izumi_school/O01_smile.png          # thiếu pose ⇒ kiểm fallback
    izumi-vn/izumi_custom_x/                      # thư mục outfit mở rộng ⇒ OUTFITS động
    lottie/{check,cross,star,badge_aha}.json
    scenes/background/a.webp
  _assets_tree.json             # cây cho asset_index: [{path, mtime}] (mtime cố định, cách nhau >= 10 s)
  constants.json                # mọi hằng chép tay (drift test)
  presets/cases.json            # đầu vào viết tay
  presets/expected.json         # Python sinh
  profiles/{cases,expected}.json
  boards/{cases,expected}.json
  effects_menu/{cases,expected}.json
  guardrails/{cases,expected}.json
  asset_index/expected.json     # scan(), newest(), markdown() trên cây dựng từ _assets_tree.json
  fuzz/<module>.json            # ca ngẫu nhiên Python sinh bằng random.Random(4303), xem 4.2
```

Một ca: `{"id": "chalk_write_long", "fn": "chalk", "args": [...], "kwargs": {...}, "state": {...}?}`.
Kết quả: `{"id": ..., "ok": <giá trị mã hoá>}` hoặc `{"id": ..., "raises": {"type": "ValueError", "message": "..."}}`.
`state` dùng cho `cast`/`bg_for_outfit` khi bài đã `global_patch` `CAST`/`WHO`/`OUTFIT_DEFAULT_BG`.

### 2.3 Nguồn ca theo module

| Module | Ca viết tay (cases.json) | Ca thu từ dữ liệu thật | Ghi chú |
|---|---|---|---|
| `presets` | mọi `outfit` hợp lệ/sai × `bg_for_outfit`/`izumi_prefix`; `resolve_sprite` (có file, fallback theo `_POSE_FALLBACKS`, pose có đuôi `.webp`, pose lạ, thư mục public không tồn tại); `cast` (4 mặt, thứ tự ưu tiên `えっ…！？` trước `！`, `{tag}` bị bỏ, `who` lạ ⇒ `KeyError`), `CAST` đã patch | mọi op `resolve_sprite`/`cast`/`bg_for_outfit`/`izumi_prefix` trong 17 ca `fixtures/vislib_ops/*/…ops.json` | `OUTFITS` sinh trên `_public` cố định |
| `profiles` | tích Descartes 4 profile × 5 level × {style/outfit/title rỗng hoặc có}; profile/level sai; `get_project_lane` trên dict (`lane` = `"Factory "`, `True`, `None`, số, thiếu) | — | YAML ngoài phạm vi (D3) |
| `boards` | mỗi hàm ≥ 6 ca: rỗng, 1 phần tử, tối đa, tuple thiếu/thừa phần tử, dict thay tuple, giá trị falsy (`0`, `""`), chuỗi thay list (H12), `chalk` với float/`"u04"`/`("u04", 0.2)`/TimePoint, chữ cấm Yomogi ⇒ `ValueError`, chuỗi dài để `round` ra 0.0375-kiểu nửa | mọi op của 13 hàm trong 17 ca ops | so cả **thứ tự khóa** (H7) |
| `effects_menu` | `scene_overlay_kinds` (str, list, dict, None, kind lạ); `ceiling_warnings`/`effect_warnings` với 0, 1, 5, 6, 12 cảnh; accent lặp liền; accent `1`/`True`/`1.0` (H10); accent là dict ⇒ `TypeError` | storyboard của `crates/izumi-gate/tests/parity/*/storyboard.json` (đã có, ~60 ca) | `overlay_menu`/`accent_menu` trên `lottie` cố định |
| `guardrails` | mỗi nhánh `template` × (hợp lệ, thiếu trường, sai kiểu, bool thay số, sát ngưỡng ±1: 14/24/36/38/42/48/82 ký tự); `check_ink_text`; `check_script_lines` (furigana gãy, `4課`/`第4課`/`14課`/`４課`/`八課`); `strip_tags`/`is_vietnamese`/`japanese_outside_quotes`/`word_count` (khoảng trắng Unicode, `\x1c`); `lane="factory"`; `cue_count`; `check_assets` bật/tắt | (a) mọi `expected/*.visuals.json` của 17 ca ops; (b) 6 fixture `fixtures/vislib/*.visuals.json` của 4.1; (c) bản đột biến tự động: với mỗi cảnh thật, xoá/đổi kiểu từng trường một | lỗi/cảnh báo so **chuỗi chính xác và thứ tự** |
| `asset_index` | cây `_assets_tree.json`: trùng tên khác đuôi (webp thắng png), đuôi viết hoa `.PNG`, nhánh `anime_bg_sd15_v1` lồng sâu, thư mục nhóm không tồn tại, tên Unicode | — | Rust test dựng cùng cây trong `tempdir` và đặt `mtime` giống hệt |

### 2.4 Hằng số và drift (quy tắc 13)

`constants.json` do Python xuất: toàn bộ lớp `BG`/`CAMERA`/`ACCENT`/`OVERLAY`, `THUMBS`, `MOCKUPS`, `CHARACTER_ART`,
`_BASE_OUTFITS`, `OUTFIT_DEFAULT_BG`, `_POSE_FALLBACKS`, `WHO`, `CAST`, `DEFAULT_*`, `SPEAKER_IZUMI`, `PROFILES`,
`LEVEL_PRESETS`, `TEMPLATES`, `TONES`, `ASPECTS`, `SFX_KINDS`, `OVERLAY_KINDS`, `DEPRECATED_OVERLAY_KINDS`, `VI_*_MAX`,
`OVERLAY_MENU`, `ACCENT_MENU`, `NO_DESCRIPTION`, `PARTICLE_OVERLAYS`, `TEXT_HEAVY_COMPONENTS`, `GROUPS` (đường dẫn
tương đối), `IMAGES`, `AUDIO`. Test Rust `tests/core_constants.rs` so từng hằng (cả thứ tự). `ACCENTS`/`OUTFITS`
động **không** chép tay: Rust đọc thư mục, test so với golden trên `_public`.

### 2.5 Nối CI

`.github/workflows/python-js.yml`, job `gate-parity-golden`, ngay sau bước golden ops:

```yaml
- name: Golden vislib nền (Chặng 4 · 4.3a) phải khớp vislib Python hiện tại
  env: { PYTHONUTF8: "1", PYTHONHASHSEED: "0" }
  run: python tools/gen_vislib_core_golden.py --check
```

Phía Rust chạy trong `cargo test --workspace` sẵn có (`crates/izumi-vislib/tests/core_*.rs`).

---

## 3. Cấu trúc module Rust (`crates/izumi-vislib/src/`)

```
src/
  lib.rs              # thêm pub mod; tài liệu nêu rõ: `validate` = mức sàn TS, `guardrails` = mức sàn Python
  error.rs            # thêm biến thể (xem 3.3)
  py/                 # ngữ nghĩa Python dùng chung (chỉ đọc, không cấp phát khi trả &str được)
    mod.rs
    value.rs          # PyValue: None|Bool|Int(i64)|Float(f64)|Str|List|Tuple|Dict(PyDict)|TimePoint
    dict.rs           # PyDict: Vec<(String, PyValue)> giữ thứ tự chèn; get/insert/update kiểu Python
    serde.rs          # Deserialize từ JSON (giữ thứ tự, phân biệt 1/1.0, giải `$tuple`); Serialize ra JSON
    text.rs           # py_strip, py_split, py_isspace, py_len, py_lower
    fmt.rs            # py_str, py_repr, py_float_repr, py_round
    cmp.rs            # truthy, py_eq, is_number (bool tính là số), is_int (không tính bool)
  presets.rs          # hằng + PresetsState (CAST/WHO/OUTFIT_DEFAULT_BG có thể patch) + SpriteFs
  profiles.rs         # Profile/LevelPreset/ProjectProfile (struct, Serialize theo thứ tự trường) + project_lane
  guardrails.rs       # ValidateCtx, validate_visuals, check_ink_text, check_script_lines, explanation_fields...
  boards.rs           # 13 hàm dựng bảng, vào/ra là PyValue
  effects_menu.rs     # menu + ceiling_warnings/effect_warnings
  asset_index.rs      # AssetRoots, scan_group, scan, newest, markdown
  timepoint.rs        # chỉ dữ liệu + to_dict (D6); resolver để 4.3b
```

### 3.1 Quyết định thiết kế

1. **Không có trạng thái toàn cục.** Python đọc đĩa lúc import và để bài sửa biến toàn cục; Rust gom vào
   `VislibEnv { public_dir: PathBuf, lottie_dir: PathBuf, imeji_bg_dir: Option<PathBuf>, skip_asset_check: bool }`
   (bin đọc env rồi dựng; lib không gọi `std::env`) và `PresetsState` (bản sao có thể patch của `CAST`, `WHO`,
   `OUTFIT_DEFAULT_BG`, do bộ phát lại 4.4 sở hữu). Hằng bất biến là `const`/`&'static [(&str, &str)]` giữ thứ tự Python.
2. **Đĩa qua trait.** `trait AssetProbe { fn exists(&self, rel: &Path) -> bool; fn list_dir(&self, ..) -> io::Result<..> }`,
   cài thật `FsProbe` và giả `MemProbe` cho test. `ACCENTS`/`OUTFITS` = `fn accents(env) -> Result<Vec<String>, VislibError>`
   (thiếu thư mục Lottie ⇒ `Err`, khớp việc Python crash lúc import, giống `izumi-gate` fail-closed).
3. **`PyValue` thay `serde_json::Value` cho phần port** để giữ H2, H7, H8 mà không bật `preserve_order` toàn workspace (D1).
   Giao diện công khai nhận `&PyValue`/`&str`/`&[PyValue]` (R5), trả giá trị sở hữu mới; không giữ tham chiếu.
4. **Bất đối xứng đi lên.** `guardrails::validate_visuals`: lỗi Python ⊆ lỗi Rust, cùng thông điệp (Python là mức sàn).
   Lỗi Rust thừa chỉ được phép nếu nằm trong `pub const EXTRA_RULES` có test và ghi lý do (4.3a đề xuất rỗng).
   Hàm sinh dữ liệu (`boards`, `presets`, `profiles`, `effects_menu`, `asset_index`): **bằng nhau tuyệt đối**
   (giá trị, thứ tự khóa, thứ tự phần tử). Ca Python `raises` ⇒ Rust bắt buộc `Err` (Rust không được "dễ" hơn Python).
5. **Không `unwrap`/`expect`/`panic!`/chỉ số trực tiếp** trong `src/`: dùng `.get()`, `?`, `checked_*`. Ngoại lệ duy
   nhất: `LazyLock<Regex>` hằng với `expect("regex hằng hợp lệ")` + chú thích (tiền lệ `izumi-gate::jp_text`), có test
   khởi tạo mọi regex. Mỗi `.clone()` có `// CLONE_REASON:` (thường gặp: `drills`/`email`/`chart` sao `dict(it)` đầu
   vào, Python cũng sao). Mọi hàm mới có Ownership Report (R6) trong doc comment.
6. **Không thêm crate** ngoài workspace: `regex`, `walkdir`, `serde`, `serde_json`, `thiserror` đã có; lookbehind viết tay (H11).
   `tempfile` (dev) nếu chưa có thì cần thêm vào `[dev-dependencies]` (R2, kiểm `cargo deny`).

### 3.2 Chữ ký chính (phác thảo, chưa biên dịch)

```rust
// presets.rs
pub fn bg_for_outfit<'a>(st: &'a PresetsState, outfits: &[String], outfit: &str) -> Result<&'a str, VislibError>;
pub fn izumi_prefix(outfits: &[String], outfit: &str) -> Result<String, VislibError>;
pub fn resolve_sprite(env: &VislibEnv, probe: &dyn AssetProbe, outfits: &[String], outfit: &str, pose: &str) -> Result<String, VislibError>;
pub fn cast(st: &PresetsState, who: &str, text: &str) -> Result<String, VislibError>;
// profiles.rs
pub fn build_project_profile(name: &str, opts: &ProfileOpts<'_>) -> Result<ProjectProfile, VislibError>;
pub fn project_lane(profile: Option<&PyValue>) -> Lane;
// guardrails.rs
pub fn validate_visuals(data: &PyValue, ctx: &ValidateCtx<'_>) -> Result<Findings, VislibError>; // Err = Python crash (H9)
pub fn check_ink_text(text: &str) -> Option<String>;
pub fn check_script_lines(lines: &[PyValue]) -> Result<Vec<ScriptIssue>, VislibError>;
// boards.rs
pub fn chalk(items: &[PyValue]) -> Result<PyValue, VislibError>;   // tương tự cho 12 hàm còn lại
// effects_menu.rs
pub fn effect_warnings(scenes: &[PyValue]) -> Result<Vec<String>, VislibError>;
// asset_index.rs
pub fn markdown(roots: &AssetRoots) -> Result<String, VislibError>;
```

### 3.3 `error.rs`

Thêm (thông điệp `Display` = đúng chuỗi Python khi Python cũng in ra người dùng):
`UnknownOutfit { outfit, expected }` ("Unknown outfit 'x'; expected one of ..."), `UnknownProfile`, `UnknownLevel`,
`InkText(String)` (đúng chuỗi `check_ink_text`), `MissingKey { key }` (Python `KeyError`), `PyType { context, py_exc }`
(Python `TypeError`/`AttributeError`/`ValueError` unpack: golden chỉ so `type`), `Unsupported { what }` (D7: số
nguyên vượt i64, NaN/Infinity), `Io`/`Walk` (đã có).

---

## 4. Ca biên và proptest

### 4.1 Test đơn vị bắt buộc (R11)

Mỗi hàm: rỗng, một phần tử, lớn (vd 10 000 cảnh, chuỗi 1 MB), không hợp lệ (sai kiểu từng trường). Ngoài golden,
các ca Rust-only: `py_float_repr` (`1e-05`, `1e+16`, `-0.0`, `0.1+0.2`), `py_repr` chuỗi có `'`, `"`, cả hai, `\n`,
`​` (Cf), `py_strip("\x1c a \x1f")`, JSON `-0`, `1E2`, khóa trùng (Python: giá trị sau, vị trí đầu).

### 4.2 Proptest (bất biến phía Rust; `proptest` đã có ở dev-deps)

| Thuộc tính | Phạm vi |
|---|---|
| Không panic, không tràn ngăn xếp với `PyValue` ngẫu nhiên sâu ≤ 8, chuỗi Unicode bất kỳ | mọi hàm công khai |
| `PyValue` JSON khứ hồi: parse(serialize(v)) == v, giữ thứ tự khóa và Int/Float | `py::serde` |
| `check_ink_text(s).is_none()` ⇔ `s` không chứa ký tự cấm | `guardrails` |
| `chalk`: `0 < size ≤ 0.062`, `y` tăng đúng 0.17 mỗi mục `write`, số mục ra = số mục vào | `boards` |
| `cast` luôn trả một trong 4 mặt; bỏ/ thêm `{...}` không đổi kết quả | `presets` |
| `validate_visuals` tất định; thêm một cảnh hợp lệ không làm mất lỗi cũ | `guardrails` |
| `effect_warnings` ⊇ `ceiling_warnings` | `effects_menu` |
| `scan_group`: không hai mục cùng stem; danh sách đã sắp | `asset_index` |

Đối chiếu ngẫu nhiên với Python **không** chạy trong `cargo test` (CI Rust không có Python): Python sinh
`fuzz/<module>.json` (seed 4303, ~300 ca/module, gồm chuỗi Unicode lạ, số sát ngưỡng, kiểu sai) một lần, commit,
`--check` giữ ổn định; Rust so như golden thường.

### 4.3 Rủi ro đã biết

| # | Rủi ro | Mức | Giảm thiểu |
|---|---|---|---|
| K1 | `py_repr` của chuỗi phụ thuộc `str.isprintable` theo phiên bản Unicode của Python | Thấp | Bảng Cc/Cf/Zl/Zp/Zs cho ký tự đã gán; ký tự chưa gán (Cn) ghi là lệch chấp nhận (D7) |
| K2 | `py_round` lệch Python ở ca nửa | Thấp | Corpus 2 000 số trong golden |
| K3 | `mtime` Rust (`SystemTime`) và Python (`st_mtime` float) lệch bit cuối ⇒ thứ tự `newest` | Thấp | Golden dùng mtime cách nhau ≥ 10 s; chỉ thứ tự ra ngoài, không in giá trị |
| K4 | Phân biệt hoa thường đường dẫn Windows vs Linux trong `resolve_sprite`/`_asset_exists` | Trung bình | Golden sinh trên Linux CI và Windows phải bằng nhau ⇒ tên file fixture toàn chữ thường, không ca hoa-thường |
| K5 | Hai bản port trùng (`izumi-gate::jp_text` và `izumi-vislib::guardrails`) trôi khác nhau | Trung bình | D5 |

---

## 5. Điểm cần thầy quyết định trước khi code

| # | Câu hỏi | Đề xuất |
|---|---|---|
| **D1** | Giữ thứ tự khóa (H7): bật `serde_json/preserve_order` cho cả workspace, hay dùng kiểu riêng `PyValue`/`PyDict` trong `izumi-vislib`? | **`PyValue` riêng.** Bật `preserve_order` đổi thứ tự JSON in ra của `izumi-gate`, `izumi-pipeline`... (feature hợp nhất toàn workspace), có thể làm đỏ golden khác |
| **D2** | Đầu vào làm Python crash (H9): Rust trả `Err` có kiểu và golden chỉ so loại ngoại lệ? | **Có.** Không bao giờ panic; `Err` = "Python cũng không chạy được bài này" |
| **D3** | `save/load_project_yaml`, `load_style_recipe` (PyYAML) có port trong 4.3a? | **Không.** Chỉ port `build_project_profile` và `get_project_lane` trên dict. YAML để `izumi-gate::lane` và Python; `tools/` không được dùng PyYAML (quy tắc 6) nên golden YAML cũng khó |
| **D4** | Thêm env `IZUMI_VISLIB_LOTTIE_DIR` vào `guardrails.py` (chỉ thêm, mặc định không đổi, giống `IZUMI_VISLIB_PUBLIC_DIR` của PR #40) để golden không phụ thuộc thư mục Lottie thật? | **Có.** `guardrails.py` không nằm trong Drive pack (pack chỉ chép `presets.py`, `CATALOG.md`) nên không phải đồng bộ Drive. Nhưng `vislib_sha256` của ops băm mọi `vislib/*.py` ⇒ phải sinh lại golden ops 4.2 trong cùng PR (Q9) |
| **D5** | `izumi-gate` đã có bản port một phần (`jp_text`, `lane`, `ACCENTS`). Gộp ngay hay để sau? | **Để sau.** 4.3a không đụng `izumi-gate`; mở việc tiếp theo: `izumi-gate` dùng `izumi-vislib::guardrails` làm một nguồn (kèm sửa `trim` ≠ `strip`) |
| **D6** | `boards.chalk` cần `TimePoint` (thuộc `timelock`, lộ trình xếp ở 4.3b) | **Port tối thiểu** `TimePoint` (dữ liệu + `to_dict`) trong 4.3a; resolver/`AudioManifest` để 4.3b. Trong ops, `TimePoint` đi dạng `{"$ref": opid}` (đối tượng theo dõi được); golden 4.3a dùng dạng tường minh `{"$timepoint": {...}}`, bộ phát lại 4.4 giải `$ref` ra cùng kiểu |
| **D7** | Ngoài phạm vi, Rust trả `Err` (nghiêm hơn Python): số nguyên vượt i64, `NaN`/`Infinity`, tên file không phải UTF-8; `py_repr` có thể lệch ở ký tự Unicode chưa gán | **Chấp nhận**, liệt kê trong `EXTRA_RULES`/tài liệu |
| **D8** | Cảnh báo (`warnings`) của `validate_visuals`: bằng nhau tuyệt đối hay chỉ ⊆? | **Bằng nhau tuyệt đối** (cảnh báo hiện cho Nagi đọc) |
| **D9** | Chia PR | **Một nhánh `claude/chang4-3a-vislib-nen`, hai PR xếp chồng:** (1) `py` + `presets` + `profiles` + `guardrails` + golden/CI; (2) `boards` + `timepoint` + `effects_menu` + `asset_index` |
| **D10** | Vòng symlink trong cây asset: Python `os.walk(followlinks=True)` lặp mãi, Rust `walkdir` báo lỗi | **Rust báo lỗi** (`VislibError::Walk`), ghi vào D7 |

Chưa đụng: `L.check`/`L.save` (builder), CLI `izumi vislib ...` cho các module này (đề xuất thêm ở 4.4 khi có bộ phát lại).

---

## 6. Các bước sau khi thầy duyệt

1. Nhánh `claude/chang4-3a-vislib-nen` từ `main`. Nếu D4 = có: thêm env vào `guardrails.py` + test Python + sinh lại golden ops 4.2.
2. `tools/gen_vislib_core_golden.py` + `fixtures/vislib_core/` (cases viết tay, `_public`, `_assets_tree.json`) → sinh golden;
   thêm bước CI `--check`. Commit riêng trước khi có Rust (golden đi trước code, quy tắc 13).
3. `py/` + test đơn vị + proptest; `tests/core_constants.rs` (drift).
4. `presets` → `profiles` → `guardrails` (PR 1); `timepoint` → `boards` → `effects_menu` → `asset_index` (PR 2).
5. Mỗi PR: `tools/review.ps1` (fmt, clippy `-D warnings`, test, doc, `cargo deny`, `check_rust_guardrails.ps1`),
   `python tools/gen_vislib_core_golden.py --check`, `ruff check .`, `python tools/test_architecture.py`;
   cập nhật README "Lịch sử thay đổi" (kèm hash), bảng "Tiến độ" `docs/LO-TRINH-RUST.md`, báo cáo theo mục 6.

**Tiêu chí xong 4.3a:** 100% ca golden (viết tay + thu từ 17 ca ops + fuzz) khớp; `--check` xanh trên CI Linux và
Windows; không `unwrap`/`panic` trong `src/`; drift test hằng số xanh.
