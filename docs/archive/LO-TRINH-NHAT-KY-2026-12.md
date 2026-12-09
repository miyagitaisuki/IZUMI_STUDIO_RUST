# Nhật ký báo cáo tiến độ Lộ trình Rust (2026-12-05 → 2026-12-08)

Tách từ [docs/LO-TRINH-RUST.md](../LO-TRINH-RUST.md) để giữ file lộ trình chính gọn nhẹ.

## Báo cáo tiến độ — 2026-12-05 — Claude Code
**Chặng / mục:** Chặng 4 · 4.2
**Đã xong:** bộ ghi ops (`apps/opencut/scripts/vislib/recorder.py`, bật bằng `IZUMI_RECORD_OPS`, strict bằng `IZUMI_RECORD_OPS_STRICT=1`); lõi kiểm ba bước (`tools/vislib_ops.py`); golden 6 ca `tests/golden_lessons/fixtures/vislib_ops/` (`tools/gen_vislib_ops_golden.py`); driver khảo sát kho bài (`tools/record_vislib_ops.py`); crate `izumi-vislib::ops` (`src/ops.rs`, `tests/ops_fixtures.rs`).
**Kiểm chứng:** `python -m unittest discover -s tools/tests -p "test_vislib_ops.py"` 8/8 (sau đó 10 test tổng); `gen_vislib_ops_golden.py --check` OK; `cargo fmt --check`, `clippy -D warnings`, `cargo test --workspace`, `cargo doc -D warnings`, `cargo deny check` đều pass; test `#[ignore]` trên kết quả khảo sát pass. Khảo sát 38 thư mục: 13 OK, 10 script lỗi (đã ghi và phát lại đúng), 15 không có `make_visuals.py`, 0 lệch byte.
**Chưa xong / lệch:** (1) Đầu ra hiện có trong kho bài cũ không khớp byte với bản dựng lại bằng vislib hiện tại (ví dụ `biz-letter-ch1`: schema_version, layout, lineSprites khác), nên không dùng được làm "đáp án" cho 4.4; cần dựng lại bằng vislib hiện tại. (2) 10 bài lỗi do preset đã cấm (`BOKEH_WARM`, `SUNBEAM_DIAGONAL`), `short()` đặt span sai, và ảnh thiếu (`imeji-images/...`). Chưa sửa bài theo đúng quyết định Q2/Q9. (3) Thông báo lỗi khi phát lại ops bị sửa là `KeyError`, không phải "kết quả khác bản ghi"; việc phát hiện vẫn đúng nhưng cần làm rõ trong `recorder.py`. (4) Chưa nối CI.
**Bước tiếp theo:** (1) Nối `gen_vislib_ops_golden.py --check` và unittest `test_vislib_ops.py` vào CI (`.github/workflows/`). (2) ⚠️ Cần thầy duyệt: 10 bài lỗi preset/short()/ảnh xử lý thế nào (sửa bài, hay chấp nhận ghi lỗi làm golden). (3) Làm rõ thông báo lỗi khi phát lại mismatch trong `recorder.py`, rồi commit nhánh `claude/chang4-2-vislib-ops` (không gồm `lease_guard.rs`, `runner.rs`).

## Báo cáo tiến độ — 2026-12-05 — Claude Code (4.3a PR 1)
**Chặng / mục:** Chặng 4 · 4.3a, PR 1 (PR #42, draft).
**Đã xong:** `izumi-vislib::{py, presets, profiles, guardrails}`, `assets_fs`; golden `tests/golden_lessons/fixtures/vislib_core/` sinh bởi `tools/gen_vislib_core_golden.py` (py 2289 ca, presets 253, profiles 45, guardrails 2292 gồm 19 ca Python crash); `tests/core_golden.rs` (mọi ca khớp tuyệt đối, kể cả thứ tự cảnh báo), `tests/core_constants.rs` (drift hằng), `tests/core_props.rs` (proptest); bước CI `gen_vislib_core_golden.py --check`; `IZUMI_VISLIB_LOTTIE_DIR` trong `guardrails.py`, golden ops 4.2 sinh lại (chỉ đổi `vislib_sha256`).
**Kiểm chứng:** `tools/review.ps1 -StrictUnwrap` pass (fmt, clippy `-D warnings`, test + doctest workspace, doc `-D warnings`, `cargo audit` chỉ cảnh báo `chrono` có sẵn, machete sạch); clippy nghiêm `unwrap_used/panic/todo/unimplemented` pass; `check_rust_guardrails.ps1` 0 lỗi (5 cảnh báo CLONE_REASON ở crate khác, có sẵn); `check_rust_arch.py` pass; `cargo deny check` pass; `ruff check .` pass; `python tools/test_architecture.py` 10/10; `gen_vislib_core_golden.py --check` và `gen_vislib_ops_golden.py --check` OK, kể cả khi giả lập FS phân biệt hoa/thường như Linux CI.
**Chưa xong / lệch:** `boards`, `timepoint`, `effects_menu`, `asset_index` (PR 2). Golden lộ một lệch thật đã sửa: `repr(float)` khi giá trị nằm đúng giữa hai dãy ngắn nhất (Rust làm tròn lên, Python nửa-chẵn). CI của PR #42 chưa xem kết quả.
**Bước tiếp theo:** (1) ⚠️ Thầy xem, chuyển PR #42 khỏi draft và merge. (2) Sau merge, mở PR 2 từ `main` (`timepoint` → `boards` → `effects_menu` → `asset_index`). (3) Nếu CI của PR #42 đỏ thì sửa trên cùng nhánh trước khi merge.

## Báo cáo tiến độ — 2026-12-05 — Claude Code (4.3a PR 2)
**Chặng / mục:** Chặng 4 · 4.3a, PR 2 (draft, nhánh `chang4-3a-pr2`).
**Đã xong:** `izumi-vislib::{timepoint, boards, effects_menu, asset_index}` và `py::seq`; golden `vislib_core/{timepoint,boards,effects_menu,asset_index}` sinh bởi `tools/gen_vislib_core_golden.py` (`3f9c49b`: 14 + 1183 + 488 + 15 ca, gồm fuzz đối số sai cho `boards` và cảnh từ storyboard parity cho `effects_menu`); code `af6d038`; `tests/core_golden.rs` (mọi ca khớp tuyệt đối, có test buộc golden `boards` phủ đủ 13 hàm và mọi loại ngoại lệ), `tests/core_constants.rs` (drift hằng `effects_menu`, `asset_index`), `tests/core_props.rs` (không panic với đối số bất kỳ, bất biến `chalk`, cảnh báo trần đứng đầu, `TimePoint` đi-về JSON, `scan_group` tên gốc duy nhất và đã sắp).
**Kiểm chứng:** `tools/review.ps1 -StrictUnwrap` pass (fmt, clippy `-D warnings`, test workspace, doc `-D warnings`, `cargo audit` chỉ cảnh báo có sẵn, `unwrap()` = 0); clippy nghiêm `unwrap_used/panic/todo/unimplemented` trên `izumi-vislib` pass; `cargo test -p izumi-vislib` (55 unit, 6 constants, 10 golden, 11 props); `cargo deny check` pass; `ruff check .` pass; `python tools/test_architecture.py` 11/11; `gen_vislib_core_golden.py --check` và `gen_vislib_ops_golden.py --check` OK trên Python 3.10 và 3.15.
**Chưa xong / lệch:** (1) API `boards` là một cửa `call(name, args, kwargs)` cộng `chalk` công khai, không phải 13 hàm có kiểu riêng: giữ đúng binder và loại lỗi của Python. (2) Rust chặt hơn Python (D7, `VislibError::Unsupported`): `TimePoint` sai kiểu trường, `float()` trên chữ số ngoài ASCII, `dict.update` với khóa không phải chuỗi; golden fuzz không sinh các ca này. (3) Vòng lặp symlink trong `asset_index` báo lỗi `Walk` (D10). (4) Golden `asset_index.scan_group` gọi với `folder` là chuỗi nên Python không cắt nhánh `prune` (`str == Path` là False); harness Rust truyền `prune` rỗng để mô phỏng đúng, còn `scan()` vẫn cắt. (5) `guardrails.rs` còn `py_iter` riêng trùng `py::seq::py_iter`. (6) CI của PR chưa xem kết quả.
**Bước tiếp theo:** (1) ⚠️ Thầy xem PR 2, chuyển khỏi draft và merge. (2) Gộp `py_iter` của `guardrails.rs` vào `py::seq` (PR nhỏ sau). (3) ⚠️ Thầy duyệt có giữ các ca `Unsupported` (D7) chặt hơn Python không, rồi mở 4.3b.

## Báo cáo tiến độ — 2026-12-05 — Claude Code (4.3b PR 1)
**Chặng / mục:** Chặng 4 · 4.3b, PR 1 (nhánh `chang4-3b`, commit `e617e9c`).
**Đã xong:** `izumi-vislib::timelock`: `text.rs` (clean_text_for_tts, ruby, bookmark, katakana), `interp.rs` (TimeInterpolator), `audio_query.rs` (audio_query_duration, mora_timings, moras_from_audio_query), `mod.rs` (WordTiming, Utterance, TimeAnchor, attach_words, interpolate_words), `tracker.rs` (VoiceoverTracker), `manifest.rs` (AudioManifest trong bộ nhớ: resolve, span, at, track, word, to_dict; normalize_utterance_index). `guardrails.rs` dùng `py::seq::py_iter` (`c837b1a`). Golden: harness ép float `start_s`/`end_s`/`xs`/`ys`, sinh lại `expected.json` (1745 ca); `tests/timelock_golden.rs`.
**Kiểm chứng:** `cargo test --workspace` pass (gồm `timelock_golden`: 1655 ca PR 1 khớp Python, 90 ca PR 2 bỏ qua; 16 unit test timelock); `cargo fmt --check` OK; `cargo clippy --workspace --all-targets -D warnings` OK; `RUSTDOCFLAGS="-D warnings" cargo doc` OK; `cargo deny check` OK; `tools/review.ps1 -StrictUnwrap` (unwrap = 0); `python -m ruff check .` OK; `tools/test_architecture.py` 11/11; `tools/sync_agent_rules.py --check` OK; `gen_vislib_core_golden.py --check` OK.
**Chưa xong / lệch:** (1) Chưa port `from_audio_queries` và `from_script_fallback` (trong bộ nhớ, không đọc file); chúng nằm ngoài golden Rust hiện tại, nên chưa được kiểm. (2) Các loader đọc file, `save`, `parse_script_lines_for_manifest` thuộc PR 2 như kế hoạch. (3) Harness coi `start_s`/`end_s` là float, Rust nhận f64; lệch kiểu int/float của Python không được mô phỏng (đã nêu trong tài liệu module). (4) `normalize_utterance_index` với đầu vào số nguyên là đồng nhất, test runner xử lý trực tiếp vì API Rust chỉ nhận chuỗi. (5) Chưa chạy trên CI.
**Bước tiếp theo:** (1) Thầy duyệt chuyển `from_audio_queries` và `from_script_fallback` sang PR 2 (nhóm khởi tạo và loader của `AudioManifest`). (2) Viết PR 2: `from_audio_queries`, `from_script_fallback`, `from_audio_manifest`, `from_timeline`, `from_project`, `from_lesson_dir`, `save`, `parse_script_lines_for_manifest`, kèm golden các ca tương ứng. (3) ⚠️ Khi CI PR 1 (#44) xanh toàn bộ, thầy duyệt merge.

## Báo cáo tiến độ — 2026-12-05 — Claude Code (4.3c PR 1)
**Chặng / mục:** Chặng 4 · 4.3c, PR 1 (nhánh `claude/chang4-3c-pr1`; commit golden `ef31e4e`).
**Đã xong:** `izumi-vislib::layout_solver` (16:9 và 9:16: compare, grammar, email, vn, generic; đo chữ; `allocate_cue_slices`; `slice_anchor`); golden `vislib_layout` do `tools/gen_vislib_layout_golden.py` sinh (1424 ca, `--check` trong CI trên 3.10/3.12/3.15); `tests/layout_golden.rs` (khớp tuyệt đối, kiểm drift hằng và regex); `tests/layout_props.rs` (proptest: không panic, `font_scale` thuộc `FONT_SCALE_STEPS`, cắt cue liền nhau không chồng lấn).
**Kiểm chứng:** `cargo fmt --all -- --check` OK; `cargo clippy --workspace --all-targets -- -D warnings` OK; `cargo test --workspace` OK; `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` OK; `cargo deny check` OK. Python 3.10 và 3.15 chạy được cục bộ, 3.12 chưa chạy được cục bộ (CI sẽ kiểm).
**Chưa xong / lệch:**
(1) ✅ Đã duyệt và làm: `answer` int của cảnh `practice` không thuộc D-A; `custom_props` của cảnh `custom_scene` không bị quét D-A (dữ liệu tự do của component, layout chỉ pass-through). Không còn ca D-A thật trong kho bài; 3 ca D-A còn lại là ca viết tay cố ý.
(2) 11/16 ca ops 4.2 chưa chạy lại được cục bộ (thiếu `yaml`, thiếu `BOKEH_WARM`/`SUNBEAM_DIAGONAL`).
(3) Trường email 16:9 có override `atLine` chạm D-B ở mức cấp phát.
(4) Rust chặt hơn Python ở các trường số không thuộc NUM (`x`, `y`, `size`, `atLine`) khi nhận chuỗi → `Unsupported` (D7).
(5) `TypeError`/`AttributeError` chỉ so loại ngoại lệ, không so thông điệp.
(6) `solve_scenes` chỉ nhận list/tuple.
(7) `.github/workflows/python-js.yml` chưa được kiểm YAML cục bộ.
**Bước tiếp theo:** (1) ⚠️ Thầy quyết D-A của `practice` ở mục (1) trên; nếu nới, đổi bộ sinh golden và `layout_solver` rồi sinh lại `expected.json`. (2) ⚠️ Thầy quyết định có chấp nhận các mục (4)–(6) như khác biệt có chủ đích không. (3) Sau khi thầy duyệt, mở draft PR và chạy CI; PR 2 (`enrichment.py`) làm sau khi PR 1 merge.

## Báo cáo tiến độ — 2026-12-05 — Claude Code (4.3b PR 2)
**Chặng / mục:** Chặng 4 · 4.3b, PR 2 (nhánh `chang4-3b-pr2`, commit `4df80fa`, từ `origin/main` `0b9c7b1`).
**Đã xong:** `timelock/load.rs`: `from_audio_queries`, `from_script_fallback`, `from_audio_manifest`, `from_timeline`, `from_project`, `from_lesson_dir`, `build_audio_manifest_from_timeline`. `timelock/save.rs`: `dumps_indent2` và `AudioManifest::save`. `timelock/script.rs`: `parse_script_lines_for_manifest`. Golden: `tests/timelock_golden.rs` chạy đủ 1745 ca, không còn bỏ qua ca nào.
**Kiểm chứng:** `cargo test --workspace` (55 suite, 0 lỗi); `timelock_golden` 1745/1745 khớp Python; `cargo fmt --check`, `clippy --workspace --all-targets -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc`, `cargo deny check` đều pass; `tools/review.ps1 -StrictUnwrap` exit 0 (unwrap = 0); `python -m ruff check .` pass; `tools/test_architecture.py` OK; `tools/gen_vislib_core_golden.py --check` OK.
**Chưa xong / lệch (thầy đã duyệt):** (1) JSON hỏng và byte UTF-8 hỏng trả `ValueError` (Python: `JSONDecodeError`/`UnicodeDecodeError`, đều là `ValueError`); đọc file dùng UTF-8 nghiêm, không còn `from_utf8_lossy` (`decode_utf8_sig`, có unit test). (2) `save` từ chối NaN/Infinity (D7), Python ghi `NaN`. (3) Chưa chạy CI trên PR.
**Bước tiếp theo:** (1) Khi CI PR #45 xanh toàn bộ, báo thầy duyệt Ready + merge. (2) Sau merge: chuyển sang 4.3c (`layout_solver` + enrichment) theo lộ trình.

## Báo cáo tiến độ — 2026-12-05 — Claude Code (4.3c PR 2)
**Chặng / mục:** Chặng 4 · 4.3c, PR 2 (nhánh `claude/chang4-3c-pr2`; commit golden `cf0bf5d`).
**Đã xong:** golden `vislib_enrichment` (`tools/gen_vislib_enrichment_golden.py`, 1289 ca) và port `izumi-vislib::enrichment` (`enrich_scene`, `enrich_scenes`, `_append_sfx`, `_line_offset_s`, `_utterance_for_line`, `SFX_KINDS`); `tests/enrichment_golden.rs` (khớp tuyệt đối, kiểm `SFX_KINDS`); `tests/enrichment_props.rs` (proptest: không panic, dedupe 0.25 giây, sắp không giảm).
**Kiểm chứng:** `cargo fmt --all -- --check` OK; `cargo clippy --workspace --all-targets -- -D warnings` OK; `cargo test --workspace` OK; `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` OK; `cargo deny check` OK; `tools/gen_vislib_enrichment_golden.py --check` OK trên Python 3.10 và 3.15 (3.12 chờ CI); `tools/test_architecture.py` 11/11 OK; guardrail CLONE_REASON không còn cảnh báo ở `enrichment.rs`.
**Chưa xong / lệch:**
(1) D-A là ngoại lệ dynamic: `float()` chỉ bị từ chối khi đường chạy Python thật sự gọi nó trên bool/chuỗi; `utterance_id` không phải chuỗi bị từ chối cả đầu vào (quét tĩnh, đúng golden). Vì vậy một số đầu vào Python chạy được vẫn bị Rust từ chối.
(2) `max(0.0, x)` với chuỗi/`None`/list ném `TypeError` (không phải D-A), theo Python; `max(0.0, False)` trả `0.0`, `max(0.0, True)` là D-A.
(3) Golden 5.1 MB (bài thật được chạy hai lần: có và không audio). Có thể rút gọn nếu thầy thấy nặng.
(4) `utterance_id` có chữ `0`/`false` cũng bị coi là D-A (quét đầu vào trước, không phân biệt giá trị sai).
**Bước tiếp theo:** (1) ⚠️ Thầy duyệt golden 5.1 MB hoặc yêu cầu rút gọn. (2) ⚠️ Thầy duyệt Ready + merge PR 2 khi CI xanh toàn bộ (3.10/3.12/3.15). (3) Sau merge PR 2 đóng 4.3c; chuyển sang 4.3d theo lộ trình.

## Báo cáo tiến độ — 2026-12-05 — Claude Code (4.4 PR 2)
**Chặng / mục:** Chặng 4 · 4.4, PR 2 (Draft PR #51, commit `3438cc1`, nhánh `claude/chang4-4-4-pr2-1edfdd`, base `main`; PR #49 đã merge nên không dùng nhánh `claude/chang4-4-4-pr1` làm base).
**Đã xong:** `izumi-vislib::builder`: `custom_scene`, `check`, `save`, `short` (`intro`/`outro` nhận thêm `video_bg`; `custom_scene` kiểm thư mục bài bằng đĩa thật, như `os.listdir`). `izumi-vislib::replay` phát lại `izumi.vislib.ops/1` (port `recorder.py`: replay, `_replay_op`, `_apply`, `_Codec`). Lệnh `izumi vislib replay <visuals.ops.json> <thư mục làm việc>`. Tài nguyên giả `tests/golden_lessons/fixtures/vislib_ops/assets.json` (159 tệp, `gen_assets.py` quét golden `expected/` và `*.visuals.ops.json`). Repo không có `AssetProbe`; test dùng `FakeAssets` (hermetic). Golden `vislib_ops` do Python sinh từ trước, không sửa tay.
**Kiểm chứng:** `cargo fmt --all -- --check` OK; `cargo clippy --workspace --all-targets -- -D warnings` OK; `cargo test --workspace` OK; `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` OK; `cargo deny check` OK; `vislib_ops_replay`: 3/3 (16 ca khớp byte sha256 và `expected/` sau CRLF→LF; `synth-05-raises` phát lại đúng kiểu lỗi; sha256 bị sửa làm báo cáo không ok); `tools/gen_gate_parity_golden.py --check` OK; `tools/sync_agent_rules.py --check` OK.
**Chưa xong / lệch:** (1) `tools/test_architecture.py` đỏ: `tools/gen_vislib_builder_golden.py:42` có `import scripts` (từ `a395b7c`, PR 1; PR này không sửa `tools/`). (2) `tools/gen_storyboard_schema.py --check` đỏ: script trỏ `pipeline/2_gate_director.py` ở gốc repo, file nay ở `apps/opencut/pipeline/` (từ `e649948`). (3) Replay chưa hỗ trợ: `TimePoint` làm `span` của `custom_scene` (trả `Unsupported`), `Lesson.compile`/`cast`/`bg_for_outfit` chưa có trong dispatch, lane luôn `creative`, so kết quả theo giá trị chứ không theo định danh đối tượng. (4) Chưa chạy `izumi vislib replay` trên bài thật (kho bài không nằm trong worktree); không ghi `visuals.json` vào kho bài.
**Bước tiếp theo:** (1) ⚠️ Thầy duyệt sửa hai script tools đỏ ở trên (PR riêng hoặc gộp vào PR này). (2) Chạy `izumi vislib replay` trên một bài thật và so với `visuals.json` đã có, chỉ đọc. (3) ⚠️ Thầy duyệt Draft PR; chưa merge.
## Báo cáo tiến độ — 2026-12-05 — Claude Code (Remotion cho Coder)
**Chặng / mục:** Ngoài lộ trình Rust · skill Remotion cho vai Coder (theo quyết định của thầy: Coder, có, có, nhánh riêng + Draft PR)
**Đã xong:** đồng bộ `apps/opencut/.claude/skills/remotion-*` lên upstream 4.0.548; thêm `apps/opencut/.agent/rules/remotion-coder.md`; thêm con trỏ vào mục Coder của `video-pipeline.md`; `build_pack.ps1` chép `remotion-coder.md`; `SKILL-CODER.md` trỏ tới file này; gói Drive đã làm mới. Commit: `a4e4a0c` (và `1cc49c2` ghi hash). PR: xem Draft PR.
**Kiểm chứng:** `python -m unittest tools/test_architecture.py` 11/11 OK (chạy trước và sau khi sửa). `python -m unittest discover -p "test_*.py"` trong `workspace/gemini-drive-pack` 9/9 OK. `python -m unittest scripts/test_assets.py` (trong `apps/opencut`) 5/5 OK. `build_pack.ps1` chạy bằng PowerShell 7.4.6 trên Linux qua bản sao tạm (chỉ đổi đường dẫn Windows sang Linux): thoát 0, 65 file. Bản sao trong gói khớp nguồn (`cmp`).
**Chưa xong / lệch:** (1) `01_QUY-TAC/assets.md` không sinh lại được trên Linux (nó quét kho media của máy Windows); đã khôi phục từ git, cần chạy `build_pack.ps1` trên máy Windows để sinh lại nếu muốn. (2) `apps/opencut/skills-lock.json` vẫn ghi commit `6f55706` và mã băm cũ, vì đồng bộ làm thủ công và chưa xác minh được công thức băm; cần `npx skills` hoặc quyết định riêng. (3) Chưa upload gói Drive (chờ merge theo yêu cầu của thầy).
**Bước tiếp theo:** 1. ⚠️ Thầy duyệt Draft PR và xem CI. 2. ⚠️ Sau khi merge vào `main`: chạy `upload_pack.ps1 -Update` để đẩy gói Drive. 3. ⚠️ Quyết định về `skills-lock.json` và `assets.md` (chạy trên máy Windows).

## Báo cáo tiến độ — 2026-12-05 — Claude Code (4.5 PR 1)
**Chặng / mục:** Chặng 4 · 4.5, PR 1 (Draft PR, nhánh `claude/chang4-4-5-pr1`, base `main`).
**Đã xong:** `izumi-vislib::visuals_toml` (đọc TOML, dịch sang ops 4.4, phát lại qua `replay::compile_ops`); `izumi-vislib::visuals_toml::check`; hai bản `visuals.toml` viết tay cho `synth-03` và `synth-04`; `toml_edit` vào `izumi-vislib`.
**Kiểm chứng (lệnh thật):** `cargo fmt --all -- --check` xanh; `cargo clippy --workspace --all-targets -- -D warnings` xanh; `cargo test --workspace` xanh (63 suite `ok`); `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` xanh; `cargo deny check` xanh; `python tools/test_architecture.py` OK (11 test); `gen_vislib_builder_golden.py --check`, `gen_vislib_ops_golden.py --check`, `sync_agent_rules.py --check` OK.
**Chưa xong / lệch:** (1) `synth-01-basic` không chuyển được trong PR 1 vì dùng bảng `cards` (D2 để sang PR 2); `try-n2-48-52` không đưa vào (đang RAISED, D6). (2) Chưa có boards, chưa so với bài thật `expected/` của 4.2, chưa cập nhật `03_MAU-CODER`, chưa chạy `upload_pack.ps1` (theo D4). (3) `short()` nằm ngoài danh sách D2 nhưng cần cho `synth-04`; đã đưa vào PR 1 và nêu ở đây để thầy xem. (4) Gate chưa nối vào `3_gate_coder.py` hay `izumi gate`; hiện là hàm thư viện có test.
**Bước tiếp theo:** 1. ⚠️ Thầy duyệt phạm vi `short()` trong PR 1 (hoặc tách sang PR riêng). 2. PR 2: thêm boards (`cards` và các bảng khác), chuyển `synth-01` và bài thật, đối chiếu `expected/` của 4.2. 3. ⚠️ Thầy duyệt trước khi cập nhật `03_MAU-CODER` và chạy `upload_pack.ps1 -Update`.

## Báo cáo tiến độ — 2026-12-06 — Claude Code (4.5 PR 2)
**Chặng / mục:** Chặng 4 · 4.5, PR 2 (Draft PR, nhánh `claude/chang4-4-5-pr2`, base `main`).
**Đã xong:** đường chung cho mọi hàm `boards` (`board`, `ink`, `conv.data`); `save.strict`; golden `synth-01-basic` và `biz-mail-ch4-2` khớp byte `expected/`; mẫu `docs/VISUALS-TOML-MAU.md`.
**Kiểm chứng:** `cargo fmt --check`, `cargo clippy --workspace -D warnings`, `cargo test --workspace`, `RUSTDOCFLAGS=-D warnings cargo doc`, `cargo deny check`, `check_rust_arch.py` đều xanh; `tools/test_architecture.py` OK.
**Chưa xong / lệch:** (1) 8 hàm boards (`doc`, `kaiwa`, `chalkboard`, `reveal_rows`, `chart`, `grammar`, `title_card`, `image_scene`) chỉ kiểm được tên, chưa có ca Python riêng; ngoài `biz-mail-ch4-2` dùng `title_card`/`image_scene`, còn lại chưa có golden. (2) Chưa chuyển bài thật thứ hai; `try-n2-48-52` vẫn ngoài phạm vi (RAISED). (3) `03_MAU-CODER` và `upload_pack.ps1` chưa chạm (theo yêu cầu).
**Bước tiếp theo:** 1. ⚠️ Thầy duyệt phạm vi kiểm 8 boards còn lại (thêm ca Python hay chấp nhận kiểm tên). 2. Sau khi PR xanh và merge: ⚠️ thầy duyệt cập nhật `03_MAU-CODER` từ `docs/VISUALS-TOML-MAU.md`, rồi chạy `build_pack.ps1` và `upload_pack.ps1 -Update`.

## Báo cáo tiến độ — 2026-12-06 — Claude Code (4.6 PR 1)
**Chặng / mục:** Chặng 4 · 4.6, PR 1 (Draft PR, nhánh `claude/chang4-4-6-pr1`, base `main` 5c3c0a2; làm trong worktree sạch `izumi-wt-4-6`, WIP cũ của `runner.rs`/`lease_guard.rs` không bị đụng).
**Đã xong:** bước native `vislib_toml` trong `BuildPlan` (`NativeStep::VislibToml`, `runner.rs`, `izumi-pipeline::vislib_toml`); chọn nguồn `VisualsSource` (`auto`/`make`/`toml`, cờ `izumi build --visuals`); cả hai file là lỗi khi `auto`; `scene_labels` cho log (chỉ số cảnh + nhãn, không dùng số dòng TOML); log `_logs/vislib_toml.log` JSON lines + một dòng tóm tắt; quy tắc 5 `CLAUDE.md` và dòng trỏ trong `AGENTS.md` của OpenCut; `izumi-pipeline → izumi-vislib` trong `check_rust_arch.py` (đã duyệt).
**Kiểm chứng (lệnh thật):** `cargo fmt --all -- --check` xanh; `cargo clippy --workspace --all-targets -- -D warnings` xanh; `cargo test --workspace` xanh (không FAILED); `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` xanh; `cargo deny check` xanh; `check_rust_arch.py` PASSED; `tools/test_architecture.py` 11 test OK; `gen_vislib_builder_golden.py --check` và `gen_vislib_ops_golden.py --check` khớp; `sync_agent_rules.py --check` khớp. Smoke `izumi build`: bài có cả hai file → lỗi exit 2; bài chỉ `visuals.toml` → `vislib_toml` đứng đầu; `--visuals make` → `gate coder` + `make_visuals`.
**Chưa xong / lệch:** (1) Ca fixture `synth-01-basic` qua bước native bị chặn đúng bởi gate asset (fixture public không có file cast/nền thật): test khẳng định chặn và không ghi file; byte khớp vẫn do `visuals_toml_golden` (FakeAssets) khoá. Nghiệm thu thật cần chạy trên kho asset đầy đủ. (2) Chưa có số dòng TOML trong log (chỉ chỉ số cảnh + nhãn), vì chưa kiểm span của `toml_edit`. (3) `--verbose` chưa làm (theo kế hoạch, log bật mặc định).
**Bước tiếp theo:** 1. ⚠️ Thầy duyệt PR 4.6 và merge. 2. ⚠️ Nagi soạn 5 bài thật bằng `visuals.toml`, rồi `izumi build` nghiệm thu trên kho asset đầy đủ. 3. Sau nghiệm thu: Chặng 4 DONE, chuyển log sang `--verbose`; `03_MAU-CODER` và `upload_pack.ps1` chỉ sau khi PR xanh và merge.


## Báo cáo tiến độ — 2026-12-06 — Claude Code (4.6 PR 2)
**Chặng / mục:** Chặng 4 · 4.6, PR 2 (Draft PR, nhánh `claude/chang4-4-6-docs-pack`, base `origin/main` 0021aca; làm trong worktree `izumi-wt-46-docs`, không đụng thay đổi dở của `runner.rs`, `lease_guard.rs`, `.gitignore`, `assets.md` trong checkout chính).
**Đã xong:** `video-pipeline.md` có mục «Nguồn dựng cảnh» (bài mới `visuals.toml`, bài cũ `make_visuals.py`, log `_logs/vislib_toml.log`); `SKILL-CODER.md` có luật riêng cho `visuals.toml`; `build_pack.ps1` chép `VISUALS-TOML-MAU.md` và mẫu `biz-mail-ch4-2/visuals.toml`; gói Drive trong worktree đã đồng bộ hai file quy tắc và hai file mới.
**Kiểm chứng (lệnh thật):** `python -m unittest discover -p "test_*.py"` trong `workspace/gemini-drive-pack`: 11 test OK; `python -m unittest tools/test_architecture.py`: OK; `python tools/sync_agent_rules.py --check`: khớp. Không chạy lại `build_pack.ps1` trong worktree vì nó sinh lại `assets.md` từ kho media trên máy; các file được chép thủ công theo đúng dòng `CopyTo`.
**Chưa xong / lệch:** (1) `upload_pack.ps1 -Update` chưa chạy (chờ PR xanh và merge). (2) `izumi build` vẫn chạy song song; lối vào chính thức là `4_build.py` tới khi thầy duyệt Q4 (ghi trong `video-pipeline.md`).
**Bước tiếp theo:** 1. ⚠️ Thầy duyệt PR 4.6 PR 2 và merge. 2. Sau merge: chạy `build_pack.ps1` trên máy để sinh lại `assets.md`, rồi `upload_pack.ps1 -Update`. 3. ⚠️ Nagi soạn 5 bài thật bằng `visuals.toml`.

## Báo cáo tiến độ — 2026-12-06 — Claude Code (5.4 benchmark wall time)
**Chặng / mục:** Chặng 5 · 5.4 (đã merge PR #61 `4c04f56`), đo trên `main` `49b8943`; bài `biz-mail-ch4-2` (19 cảnh, 8695 frame).
**Đã xong:** 3 lượt đo, bảng dưới lấy từ `summary.json` của từng lượt.

| Lượt | Cấu hình | Wall time | Cache hit/miss | Peak RAM đang dùng | `--verify` |
|---|---|---|---|---|---|
| 1. Cold, tuần tự | xóa cache, `--scene-concurrency 1` | 280,1 s | 0 / 19 | 10,76 GB | pass |
| 2. Cold, pool mặc định | xóa cache, không cờ | 216,6 s | 0 / 19 | 11,37 GB | pass |
| 3. Warm | giữ cache Lượt 2, không sửa file | 1,7 s | 19 / 0 | 8,69 GB | pass |

- Speedup Lượt 2 so với Lượt 1: **1,29×** (nhanh hơn 22,7%).
- Lượt 2 log `song song 2 cảnh (default)` cho cả 19 cảnh; **0 lần backpressure** (peak 11,37 GB, chưa đạt ngưỡng 12 GB).
- Lượt 3: 19/19 cache hit, 0 cảnh render lại.

**Ghi chú minh bạch:**
1. **Ảnh thay thế:** `imeji-images/img_1a215882833ce46594d.png` không có trên đĩa (thiếu trong nguồn). Bản thử nghiệm dùng ảnh `img_1a2127fb834523e0a7a.png` thay vào. Cảnh đó không đúng nội dung bài gốc; ba lượt dùng cùng ảnh nên so sánh nội bộ hợp lệ, nhưng số tuyệt đối không phải bản production.
2. **Cách đo RAM:** lấy mẫu mỗi giây `Win32_OperatingSystem` (tổng − `FreePhysicalMemory`), lấy đỉnh. Đây là RAM hệ thống đang dùng, không phải riêng tiến trình; Windows không tính bộ nhớ đệm standby, nên số có thể cao hơn thực tế một chút.
3. **Khoảng đo wall time:** từ lúc gọi `izumi scene-plan` đến khi `--verify` xong (gồm plan + render + verify). Máy đo: Windows 11, 16 GB RAM, đã tắt llama-server/Ollama và imeji_v2; `izumi` build release từ `49b8943`.

**Chưa xong / lệch:** (1) Backpressure chỉ được kiểm bằng unit test, chưa có lần nào kích hoạt khi render thật. (2) Chưa đo thử trường hợp RAM đạt 12 GB để xem hành vi hạ về 1 khi render thật.
**Bước tiếp theo:** 1. ⚠️ Thầy duyệt phương án 5.5 (dưới). 2. ⚠️ Thầy quyết định có cần ép thử backpressure (ví dụ chạy thêm app ngốn RAM) để kiểm chứng nhánh hạ về 1 cảnh.

## Đề xuất 5.5 — Bộ mã hoá (chờ thầy duyệt, chưa code)
- **Tiền đề:** `tools/bench_encoders.py` không có trong repo (đã kiểm tra). Phải tạo hoặc xác nhận nguồn số đo trước khi chọn bộ mã hoá.
- **Phạm vi đề xuất:** đo NVENC, x264, OpenH264 trên bài `biz-mail-ch4-2`: thời gian, kích thước, PSNR/VMAF so với bản x264.
- **Mặc định đề xuất:** preview/bản nháp dùng NVENC nếu máy có GPU NVIDIA và chất lượng đạt; bản cuối dùng x264.
- **Ràng buộc:** NVENC xin lease GPU của hub như các bước GPU khác (1 holder), không chạy song song với Blender/imeji; không thêm pipeline mới (quy tắc 11), chỉ đổi lựa chọn encoder trong `izumi-media`.
- **Câu hỏi thầy:** (a) máy có GPU NVIDIA để đo NVENC không; (b) ngưỡng chất lượng bản cuối (PSNR/VMAF tối thiểu) để chọn encoder.

## Báo cáo tiến độ — 2026-12-06 — Claude Code (5.5 PR 1)

- **Chặng/mục:** 5.5 Bộ mã hoá, PR 1 (benchmark + module chọn encoder + docs). Nối vào `opencut-media` là PR 2.
- **Đã xong:** mở rộng `apps/opencut/scripts/bench_encoders.py` (xoá bản tạo trùng `tools/bench_encoders.py`); thêm `izumi-media::video_encoder` và `izumi-pipeline::video_encode`, có test không cần GPU.
- **Kiểm chứng:**
  - Benchmark toàn clip biz-mail-ch4-2 (290 s), RTX 5060 Ti 16 GB, ffmpeg Gyan 9.0.2 (có libx264, h264_nvenc, libvmaf).
  - `cargo test -p izumi-media -p izumi-pipeline video_encod`: 5 + 4 test pass.
  - `cargo clippy --workspace --all-targets -- -D warnings`: sạch.
  - `cargo test --workspace --no-fail-fast`: 73 suite pass; 3 suite `izumi-gate` (`approve_tsx`, `parity_full`, `parity_tsc`) lỗi vì worktree thiếu `node_modules` (`bun install` chưa chạy). Trên main `49b8943` (có `node_modules`) cùng crate pass toàn bộ. Không liên quan đến thay đổi.
- **Bảng đo** (VMAF/PSNR so với x264 crf18 medium; ngưỡng bản cuối VMAF ≥ 93, PSNR ≥ 40):

| Ứng viên | Mã hoá (s) | MB | kbps | VMAF | PSNR (dB) | Đạt |
|---|---|---|---|---|---|---|
| x264 crf18 medium (tham chiếu) | 58.05 | 102.13 | 2819 | — | — | — |
| NVENC HQ p6 cq19 + cuda decode | 27.65 | 198.63 | 5483 | 97.62 | 48.93 | có |
| NVENC HQ p6 cq23 + cuda decode | 27.76 | 126.93 | 3503 | 97.35 | 47.72 | có |
| NVENC HQ p6 cq25 + cuda decode | 27.71 | 96.49 | 2663 | 97.11 | 46.77 | có |
| libopenh264 4M | — | — | — | — | — | bỏ qua: build Gyan không có encoder |

  - Cuda decode nhanh hơn không cuda khoảng 3% với đầu ra y hệt (cq19: 27.65 s so với 28.44 s).
  - Cq25 (96,5 MB) gần dung lượng x264 (102 MB) và vẫn đạt ngưỡng; cq19 đạt chất lượng cao nhất nhưng gấp đôi dung lượng. Khác biệt bitrate làm so sánh chất lượng ở cùng dung lượng thiên về NVENC cq25.
  - libopenh264 chưa đo: build LGPL 8.1.3 (`OPENCUT_FFMPEG` cũ) có libopenh264 nhưng không có libx264, nên không thể so với tham chiếu x264 trong cùng lần chạy.
  - Môi trường: `OPENCUT_FFMPEG` trên máy trỏ tới build LGPL 8.1.3 không có libx264. Benchmark dùng Gyan 9.0.2. `media:setup` không tải được (404 từ release repo cá nhân); build FFmpeg 8.1.3 cục bộ được dùng qua `FFMPEG_DIR` chỉ cho lệnh cargo.
- **Chưa xong / lệch:** nối NVENC vào `opencut-media` (PR 2); libopenh264 chưa đo; `bun install` để chạy `izumi-gate` trong worktree.
- **Quyết định đã chốt (thầy duyệt, 2026-12-06):** bản cuối mặc định NVENC HQ p6 cq25 + cuda decode; preview NVENC HQ cq19 + cuda decode. Không có NVIDIA GPU, ffmpeg thiếu `h264_nvenc`, hoặc không lấy được GPU lease: rơi về x264 crf18 medium. `FinalPolicy::X264` ép x264.
- **Bước tiếp theo:**
  1. Thầy duyệt merge PR #64 sau khi CI xanh (head SHA báo trong PR).
  2. Mở PR 2: `VideoCodec::NvencHq` trong `opencut-media` (native-render), gọi từ `izumi-pipeline` sau khi có lease.
  3. Chạy `bun install` ở gốc repo để test `izumi-gate` đầy đủ trong worktree.

## Báo cáo tiến độ — 2026-12-06 — Claude Code (5.5 PR 2)

- **Chặng/mục:** 5.5 Bộ mã hoá, PR 2 (nối NVENC vào `opencut-media` và `izumi-pipeline`).
- **Đã xong:**
  - `apps/opencut/crates/media`: `VideoCodec::NvencHq { cq }`, `VideoCodec::X264`, `nvenc_options(cq)`, chuỗi candidate có fallback, `has_encoder`, `Error::MissingStream`.
  - `apps/opencut/crates/render`: cảnh báo khi yêu cầu NVENC nhưng chạy bằng encoder khác.
  - `crates/izumi-media`: `nvidia_gpu_present`.
  - `crates/izumi-pipeline`: `video_encode.rs` (`decide` thuần, `pick_preview_encoder`, `pick_final_encoder`, `FinalPolicy`, 7 test); `runner.rs` giữ lease qua `spawn_blocking` (feature `native-render`).
  - Test không cần GPU: `apps/opencut/crates/media/tests/encoder_choice.rs` (3 test: NVENC cq19, NVENC cq25, x264).
- **Kiểm chứng** (lệnh thật):
  - `cargo fmt --all -- --check`: sạch.
  - `cargo clippy --workspace --all-targets -- -D warnings`: sạch, sau khi sửa 2 lỗi (`needless_borrows` trong test, `collapsible_if` trong render).
  - `cargo test -p izumi-pipeline --lib video_encode`: 7/7; có `--features native-render`: 7/7; `native-render --lib`: 53/53.
  - `cargo test --workspace --no-fail-fast`: mọi suite pass trừ 3 suite `izumi-gate` (`approve_tsx`, `parity_full`, `parity_tsc`) khi target nằm ngoài worktree (tsc không thấy `node_modules`). Sau `bun install` ở gốc worktree (393 package), `cargo test -p izumi-gate` với target trong worktree pass toàn bộ.
  - `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`: sạch.
  - `cargo deny check`: advisories, bans, licenses, sources đều ok.
  - `.github/scripts/check_rust_arch.py`: PASSED, 13 crate. (`tools/check_rust_arch.py` không tồn tại trong repo.)
  - `python -m unittest tools/test_architecture.py`: 11/11 OK.
- **Chưa xong / lệch:**
  - Nghiệm thu native-render trên bài thật (RTX 5060 Ti, `biz-mail-ch4-2`: project.json/sidecar, ±1 khung, thời gian): chưa chạy.
  - `expect`/`unwrap` có sẵn trong code production, không thuộc PR này, chưa sửa: `apps/opencut/crates/render/src/lib.rs` (dòng 209, 481, 502, 529, 767), `apps/opencut/crates/media/src/audio.rs:83`, `apps/opencut/crates/media/src/decode.rs:232`.
  - `label.clone()` trong `crates/izumi-pipeline/src/runner.rs` là code cũ được fmt di chuyển, chưa có `// CLONE_REASON:`.
  - libopenh264 chưa đo (từ PR 1).
- **Bước tiếp theo:**
  1. ⚠️ Thầy duyệt bài và cho chạy nghiệm thu native-render trên RTX 5060 Ti (tắt llama-server/Ollama trước khi render).
  2. Dọn 5 `expect`/`unwrap` production trong `render/src/lib.rs`, 2 chỗ trong `media` và thêm `CLONE_REASON` cho `runner.rs`.
  3. Mở Draft PR từ `claude/chang5-5-pr2` và báo head SHA.

## Báo cáo tiến độ — 2026-12-06 — Claude Code (5.5 PR 2, gọn)

- **Chặng/mục:** 5.5 Bộ mã hoá, PR 2. Lần này chỉ đối chiếu và hoàn thiện phần còn thiếu trên `claude/chang5-5-pr2` (PR #65), không tạo nhánh mới.
- **Đã xong:** tách ánh xạ `VideoEncoder` → `VideoCodec` thành hàm `codec_for` (feature `native-render`) có 2 unit test: NVENC giữ cq 19/25, x264 chỉ khi có `libx264` và H.264, ngược lại `Auto`. `render_before_step` dùng hàm này; lease vẫn giữ tới khi render xong.
- **Kiểm chứng:**
  - `cargo fmt --all -- --check`: sạch.
  - `cargo clippy --workspace --all-targets -- -D warnings` và `cargo clippy -p izumi-pipeline --features native-render --all-targets -- -D warnings`: sạch.
  - `cargo test -p izumi-pipeline --features native-render --lib`: 55/55 (gồm 2 test mới).
  - `cargo test -p izumi-pipeline`: pass.
  - `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`: sạch.
  - `cargo deny check`: ok.
  - `.github/scripts/check_rust_arch.py`: PASSED (13 crate).
- **Chưa xong / lệch:**
  - Không dùng `pick_*_probed`: `render_before_step` dò NVENC trong tiến trình bằng `has_encoder` và `nvidia_gpu_present`, cùng kết quả mà không cần đường dẫn ffmpeg riêng. Các hàm `_probed` vẫn còn trong `video_encode.rs`, chưa được gọi.
  - Chưa có test khẳng định lease không bị drop sớm: cần hub giả, chưa làm.
  - Các `expect`/`unwrap` production có sẵn và `label.clone()` chưa có `CLONE_REASON` vẫn còn (báo cáo PR 2 trước).
  - Không chạy nghiệm thu native-render trên bài thật (theo phạm vi).
- **Bước tiếp theo:**
  1. Thầy duyệt PR #65.
  2. Dọn các `expect`/`unwrap` production và thêm `CLONE_REASON`.
  3. ⚠️ Quyết định: giữ dò trong tiến trình hay chuyển sang `pick_*_probed`.

## Báo cáo tiến độ — 2026-12-08 — Claude Code (Chặng 8, bước 1/4: vá cổng)

- **Chặng/mục:** Chặng 8, bước 1 trong kế hoạch 4 bước đã chốt.
- **Đã xong:** `verify_preview_gate` fail-closed (`layout_report.json`, `_preview/manifest.json`, `_preview/inputs.sha256.json`); điểm chất lượng gắn `inputs_hash`; đường `scene_bundle.json` qua cùng hai cổng; `is_micro_lesson` theo `project.yaml`; `lesson.ts audit-preview`; intro/outro bỏ vòng lặp 4 s.
- **Kiểm chứng:**
  - `cargo test` các crate `izumi-*`: 625 pass, 0 fail.
  - `cargo clippy -D warnings` và `cargo doc -D warnings` các crate `izumi-*`: sạch; guardrails 0 lỗi, 36 cảnh báo.
  - `audit-preview` chạy thật trên `try-n2-1-8`: 24 khung, 83 s (hai bước cũ khoảng 102 s).
  - `bun test`: 84 pass, 1 fail có sẵn (`pv.test.ts` thiếu file trong `public`).
- **Chưa xong / lệch:**
  - Không chạy được lệnh `--workspace` trên máy này (`opencut-media` thiếu header FFmpeg); feature `native-render` chưa kiểm.
  - `audit-preview` chưa nối `plan.rs`.
  - Golden Canary `try-n2-1-8` (kỳ vọng 85, chạy lại 80) đang FAIL, đóng băng lại ở Bước 4.
- **Bước tiếp theo:**
  1. ⚠️ Thầy duyệt PR bước 1.
  2. Bước 2: runner media/assets native và brand tĩnh.
  3. Bước 3: cắt `opencut_ptc.py` và `4_build.py`, nối `audit-preview`.

## Báo cáo tiến độ — 2026-12-08 — Claude Code (Chặng 8, bước 2/4: media)

- **Chặng/mục:** Chặng 8, bước 2, phần media.
- **Đã xong:** brand, mix, sinh âm thanh, QC video chạy trong Rust; nối vào `plan.rs`/`runner.rs`; 5 lệnh `izumi media`; 3 file brand tĩnh.
- **Kiểm chứng:**
  - `cargo clippy -D warnings`, `cargo test` cho `izumi-media`, `izumi-pipeline`, `izumi-cli`: xanh.
  - Golden `mix_args.json` (9 ca, sinh từ `lesson_audio.py`) khớp.
  - Trên bài thật: `mix`, `brand-apply --short`, `brand-concat` ra file trùng md5 với Python; báo cáo QC trùng nội dung.
- **Chưa xong / lệch:**
  - Chưa chạy `brand-apply` bản dài và `izumi pipeline build --stage all` trọn bài.
  - `assets2b` (tự bật IMEJI, `resolve_visuals_assets`) và script phụ chưa chuyển.
  - Không xóa được `lesson_qc.py` ở bước 2: `opencut_ptc.py` còn import phần đọc/phát âm. `brand_intro.py`, `lesson_audio.py`, `2b_gen_assets.py` còn được `4_build.py` gọi.
- **Bước tiếp theo:**
  1. `assets2b`: tự bật IMEJI và `resolve_visuals_assets`.
  2. Chuyển script phụ sang `izumi media`.
  3. Bước 3: xóa 4 script Python cùng lúc cắt `4_build.py` (thầy đã duyệt 2026-12-08).

## Báo cáo tiến độ — 2026-12-08 — Claude Code (Chặng 8 · bước 2 phần 2)

- **Chặng/mục:** Chặng 8, bước 2: assets2b và script phụ.
- **Đã xong:** tự bật IMEJI; `resolve_visuals`; bước `imeji assets` native (không xin GPU lease kép); script phụ và catalog gọi `izumi`.
- **Kiểm chứng:** `cargo fmt/clippy/test/doc` cho mọi crate `izumi-*` đạt; guardrails 0 lỗi, 36 cảnh báo; `check_rust_arch.py` đạt; test hub 107 ca đạt; `izumi contracts` 0 lệch; `izumi_bin.py media mix` + `qc-video` trên clip thử PASSED.
- **Chưa xong/lệch:** chưa chạy với IMEJI thật; `test_post_rejected_without_token_over_http` chập chờn (WinError 10053); `lesson_qc.py` còn các lệnh `pron/engine/layout/report` chưa port (`opencut_ptc.py`, `mcp.rs`, `publish_*` còn dùng) nên bước 3 chưa xóa được file này.
- **Bước tiếp theo:** ⚠️ quyết định port `lesson_qc report/engine/pron/layout` trong bước 3 hay giữ Python; sau đó cắt `opencut_ptc.py`/`4_build.py`.

