# OpenCut IMEJI

> A headless video factory for Japanese lesson videos.

[![License: MIT](https://img.shields.io/badge/license-MIT-green?style=flat)](LICENSE)

> **Phiên làm việc (người hoặc AI) đọc file này trước khi bắt đầu.** Sau mỗi thay đổi, ghi vào mục [Lịch sử thay đổi](#lịch-sử-thay-đổi) bên dưới.

## Scope

OpenCut IMEJI builds lesson videos from scripts and QBank questions, without a
window: textts voice, scenes, mascot, music, QC and a gated YouTube upload.
There is no GUI and no editor. The CLI (`opencut`) and the MCP server are the
interfaces.

The active Rust migration roadmap is in [docs/LO-TRINH-RUST.md](../../docs/LO-TRINH-RUST.md) (archived OpenCut roadmap: [docs/archive/OPENCUT-ROADMAP.md](../../docs/archive/OPENCUT-ROADMAP.md)). The current state and
the operating notes are in [lessons/HANDOFF_OpenCut_IMEJI.md](lessons/HANDOFF_OpenCut_IMEJI.md)
(local, git-ignored).

## Development

Install [proto](https://moonrepo.dev/proto) if you haven't already:

**Linux, macOS, WSL:**

```sh
bash <(curl -fsSL https://moonrepo.dev/install/proto.sh)
```

**Windows (PowerShell):**

```powershell
irm https://moonrepo.dev/install/proto.ps1 | iex
```

If shims fail to run, allow local scripts for your user:

```powershell
Set-ExecutionPolicy -Scope CurrentUser RemoteSigned
```

From the repo root:

```sh
proto use                  # installs the tools pinned in .prototools
moon run cli:mcp           # MCP server for AI agents, see apps/cli/README.md
```

The Rust crates decode with the pinned FFmpeg in `crates/media`; their tasks run `moon run media:setup` first, which downloads it (or builds it from source) into `.cache/media/`.


## Lịch sử thay đổi

Ghi theo ngày, từ mới đến cũ. Số trong ngoặc là PR hoặc commit. Nguồn đầy đủ: `git log origin/main`.

### 2026-12-11: Chốt skill director/coder và bộ luật video (`422bb55`)

Skill director/coder tách theo `.claude/skills/` (gộp luật 10/12 của Nagi); cập nhật `.agent/rules`, skill `soan-bai-video` và mẫu trong gói Drive.

### 2026-12-11: Sửa CI job OpenCut Rust (`7ba2ad0`)

`sprite_prescale.rs`: bỏ hai `unwrap()` bị `-D clippy::unwrap_used` chặn.

### 2026-12-11: Sửa gate doc (`189cfff`)

`sprite_prescale.rs`: bọc `[0,255]` trong backtick để `cargo doc -D warnings` không coi là link. `CLAUDE.md` trỏ sang guard mới `crates/izumi-gate/tests/repo_arch.rs`.

### 2026-12-10: Nội dung không đè lên nhân vật trong shot Blender (`3689195`)

- Nền `blender-shots/*.mp4` ở 16:9: `SceneFrame` và `CustomSceneShell` thu nội dung về mép phải tối đa 1060 px.
- DOM audit đọc `<shot>.layout.json` cạnh video (shot cũ chưa có file thì lấy nửa phải mặc định) và báo `OVERLAP_COLLISION` khi chữ hay bảng đè lên nhân vật.

### 2026-12-10: Bảng tiêu đề không che nhân vật (`e00527f`)

- Khi nền cảnh tiêu đề là video, bảng dạt trái, rộng tối đa 1040 px, tiêu đề xuống tối đa 2 dòng. DOM audit không thấy nhân vật nằm trong video nên vẫn phải xem ảnh preview.

### 2026-12-10: Lưới 2×2 cho trắc nghiệm và `REMOTION_BROWSER` (`33d521e`)

- Cảnh practice có 4 đáp án xếp lưới 2×2; đồng hồ đếm ngược luôn giữ chỗ.
- `REMOTION_BROWSER` được chuẩn hoá; Edge/Chrome đầy đủ chạy với `chromeMode = chrome-for-testing` (ghi đè bằng `REMOTION_CHROME_MODE`).

### 2026-12-10: Sửa lỗi từ nghiệm thu #2 (`try-n2-9-15`) (`122c3b8`)

- `custom_scene` nhận `hide_sprite`; cảnh custom có `transparentBg` và nền là video không còn bị phủ tối 54% đè lên nhân vật.
- `openById` mở sẵn một trình duyệt cho `selectComposition` (trước đó treo ở bước "setting up the headless browser").
- Bản Short truyền `sprite` của từng câu thoại, hết cảnh nhân vật này nói bằng hình nhân vật kia.

### 2026-12-10: Highlight ngữ pháp nổi hơn, gọn prompt ảnh (`20b94f0`)

- `[[...]]`: ô navy đặc chữ trắng, viền sky; trên bong bóng navy (`onDark`) đảo thành ô sky. Ô sky cũ chìm trên thẻ nền sky.
- Preset ảnh chỉ còn `orange background, warm amber wash`; bỏ `no sunset`, `no orange` khỏi đuôi prompt chính.
- Skill soạn bài và `scripts/vislib/CATALOG.md` ghi "highlight xanh".

### 2026-12-10: Highlight ngữ pháp chuyển sang xanh (chốt 1A + 2A) (`6e0ce35`)

- `[[...]]` dùng `EC-01` (`navy` trên `sky`, gạch chân `navySoft`); đỏ giữ làm mực chấm bài (dấu "Đúng!", khoanh) và lỗi sai, không đổi component sẵn có. Cụm có furigana vẽ bằng `inline-block` để ô xanh bao luôn furigana, đọc được cả trên bong bóng nền navy.
- Thêm màu `EC-02..EC-08` vào `C`; cập nhật `DESIGN.md` mục 2.1, 3.3, 3.6. Test: `src/lesson/highlight.test.tsx`.
- Preset ảnh bài giảng của IMEJI v2 thêm negative prompt chống nền cam, hoàng hôn.

### 2026-12-10: Bản Short không đứng hình (`2eedec2`)

- Thẻ ví dụ chỉ hiện hai thẻ gần nhất; bản dịch hiện sau câu tiếng Nhật 2 giây (`src/lesson/short-cards.ts`). Bài `try-n2-1-8` thêm ví dụ cho câu 9–11.

### 2026-12-10: Sửa đọc số hai lần và nhãn cấp độ (`0c89810`, `2eedec2`)

- Sửa giọng đọc số hai lần (`3問{さんもん}` từng đọc "san san-mon"): textts bỏ chữ số (và 第) khi furigana đã đọc cả số, giữ số khi chỉ chú âm hậu tố (`1番{ばん}`). Nhãn bản Short lấy `level` trong `project.yaml` thay vì luôn N5. Lưu ý: cache bước `tts` của pipeline không đổi theo code textts, bài cũ phải xóa audio để đọc lại.

### 2026-12-10: Sửa đường dẫn tiếng của bản Short (`2eedec2`)

- Sửa bản Short không ghép được tiếng: đường dẫn mp3 trong `project.json` nay tính từ thư mục chứa file đó, không phải thư mục đang chạy.

### 2026-12-10: Sửa lộ đáp án trắc nghiệm (`cb991c9`)

- Sửa lộ đáp án trắc nghiệm: đồng hồ lấy mốc **bắt đầu** cue đáp án làm lúc đọc xong câu hỏi, nên đếm ngược chạy trong lúc giọng đã đọc đáp án. Nay `planScenes` ghi thêm `beatEnds`, đếm từ lúc cue câu hỏi kết thúc; tiếng "ting" cùng mốc (bỏ `at_s` đoán sẵn của cue `at_reveal` ở cảnh trắc nghiệm); ảnh preview câu hỏi theo mốc mới. Bản Short cũng đếm ngược sau khi đọc xong câu hỏi.

### 2026-12-10: Tăng tốc render và preview (`dd6f56d`)

- Tăng tốc build: `lesson.ts` render bằng `h264_nvenc` khi mã hoá thử được (lỗi thì x264), `--stage preview` render nền bài giảng 1280x720 (để lại `<tên>.visuals.preview`, bản cuối từ chối nền này), nối/gắn logo (`izumi-media::brand`) dùng NVENC, Whisper tự chạy `cuda/float16` khi venv có DLL NVIDIA (đặt `OPENCUT_WHISPER_DEVICE` để ép), tiến độ theo cảnh ở `_logs/render_progress.log` và log `[time]` từng bước. Timeout mặc định của bước `scenes` là 7200 giây.

### 2026-12-08: Script phụ gọi binary `izumi` (`6994ac5`)

- `audio_mix`, `qc_video`, `gen_assets`, `character_pv`, `promo/build`, `lesson_jobs` gọi `izumi` qua `scripts/izumi_bin.py` (cần `cargo build --release -p izumi-cli`). `gen_assets` bỏ tham số `engine`. `4_build.py` chưa đổi; `qc engine/report` vẫn là Python.

### 2026-12-08: Brand tĩnh vào git, media chạy bằng Rust (`3b65324`)

- `assets/brand/` không còn bị ignore. `izumi pipeline build` chạy brand, mix và QC video bằng `izumi-media`; `4_build.py` vẫn dùng script Python.

### 2026-12-08: Thêm `lesson.ts audit-preview` (`3c7bd2a`)

- Chạy DOM audit rồi preview trên cùng một Chromium; `-o` là thư mục preview, `--out` là `layout_report.json`. Giữ nguyên `check --audit-mode` và `preview`.
- Kiểm chứng: chạy thật trên `try-n2-1-8`, 24 khung trong 83 s.

### 2026-12-08: Intro/outro không còn giật vòng lặp 4 s (`dfe11b6`)

- `apps/intro/src/Intro.tsx`: bỏ `<Loop>` 4 s; video nền phát `playbackRate={0.5}` kèm phóng nhẹ 4%. Clip 5 s phủ được cảnh dài tối đa khoảng 10 s, dài hơn thì giữ khung cuối.
- Kiểm chứng: `bun test` 84 pass, 1 fail (`pv.test.ts` thiếu file trong `public`, lỗi có sẵn khi không có thay đổi này); preview `try-n2-1-8` chạy xong.

### 2026-12-08: Bỏ `--scene-cache` ở bước `render` (`4_build.py`) để không xung đột `--karaoke` (nhánh `fix/pipeline-render-no-scene-cache-with-karaoke`, `934739b`)

- `pipeline/4_build.py`: bỏ `--scene-cache` ở bước `render` (giữ `--karaoke` đồng bộ với `izumi-pipeline::plan.rs`).
- Kiểm chứng: `python -m ruff check apps/opencut/pipeline/4_build.py`, chạy thật `--stage all` trên `try-n2-1-8` (`qc_video`: `-16.0 LUFS`, `-2.2 dBFS`, `0` khung đen; `short_qc`: `-15.7 LUFS`, `-4.0 dBFS`, `56.3 s`).

### 2026-12-07: Đồng bộ `rubyAlign: "center"`, `DIALOGUE_RT = 0.42` và nhãn JLPT `1..4` (nhánh `fix/remotion-ruby-align-center`, `95f4135`)

- `apps/intro/src/lesson/theme.tsx`: thêm `style={{ rubyAlign: "center" }}` vào `<ruby>` (`renderRuby`) và giảm `DIALOGUE_RT` từ `0.5` → `0.42`.
- `apps/intro/src/lesson/custom-kit.ts`: thêm `style: { rubyAlign: "center" }` vào `RubyText`.
- `apps/intro/src/lesson/scenes/BasicScenes.tsx`: đổi `LETTERS` từ `["A","B","C","D"]` sang `["1","2","3","4"]` kèm guard `LETTERS[i] ?? String(i + 1)`.
- Kiểm chứng: `bun test` (76/77 pass, 1 lỗi PV asset có sẵn), `dom audit` `try-n2-1-8` (20/20 PASS), `izumi.exe gate score try-n2-1-8` (**82/100 PASS**).

### 2026-12-07: Sửa tương phản tiêu đề `Heading`, ngắt dòng tiếng Nhật, giãn `VnAvatar` và Việt hóa `progress_pill` (nhánh `fix/remotion-heading-contrast-jp-wrap`, `8e0d5c5`, `0a77aa9`)

- `apps/intro/src/lesson/theme.tsx`: bọc `Heading` trong frosted pill trắng mờ (`rgba(255,255,255,0.92)`) kèm trừ đúng chrome vào `withinWidth`/`headingH` của `SceneFrame`; thêm `lineBreak: "strict"` và guard chống rớt kana đơn độc cuối dòng trong `Jp`.
- `apps/intro/src/lesson/scenes/BasicScenes.tsx`: dùng `fitText` căn giữa cho `Practice` `scene.question` thay `textWrap: "balance"`.
- `apps/intro/src/lesson/scenes/VnScene.tsx`: thêm `wideBoard` cho `VnAvatar` (`right: 280, scale(0.68)` trên board hẹp, `right: 170` trên `CardsBoard`/`DocumentBoard`).
- `apps/intro/src/lesson/scenes.tsx`: đổi nhãn `${overlay.total} items` → `${overlay.total} mục`.
- Kiểm chứng: `bun test` (76/77 pass, 1 lỗi PV asset có sẵn), `dom audit` `try-n2-1-8` (20/20 PASS, 0 lỗi).

### 2026-12-05: Luật Remotion cho Coder và đồng bộ skill Remotion 4.0.548 (`remotion-coder.md`)
### 2026-12-06: Quy tắc 5 cho phép `visuals.toml` (PR 4.6 draft, nhánh `claude/chang4-4-6-pr1`)

`.visuals.json` sinh từ `make_visuals.py` hoặc `visuals.toml` (không cả hai). `izumi build` dựng TOML qua bước native `vislib_toml`; log tại `<bai>/_logs/vislib_toml.log`. Chi tiết: `CLAUDE.md` mục 5.


Thêm `.agent/rules/remotion-coder.md` (luật ghi đè render/studio của skill Remotion cho vai Coder), trỏ tới từ mục Coder của `video-pipeline.md`. Đồng bộ `.claude/skills/remotion-*` lên upstream 4.0.548 (thêm `remotion-best-practices`, `remotion-elements`; bỏ bản lồng `remotion-markup/remotion-maps`). `build_pack.ps1` chép `remotion-coder.md` vào `01_QUY-TAC`. Hash: `a4e4a0c`.

### 2026-12-05: `scripts/vislib/guardrails.py` đọc thư mục Lottie qua `IZUMI_VISLIB_LOTTIE_DIR` (Chặng 4 · 4.3a PR 1)

Chỉ thêm biến môi trường để golden cố định danh sách accent; mặc định không đổi. Xem `scripts/vislib/CATALOG.md` không cần sửa.

### 2026-12-05: `scripts/vislib/recorder.py` ghi `visuals.ops.json` khi bật `IZUMI_RECORD_OPS` (Chặng 4 · 4.2, `fd62881`)

Tắt mặc định, đường chạy cũ không đổi. Bộ ghi bọc các hàm và phương thức `vislib`, ghi các thay đổi dict toàn cục; kiểm bằng golden 6 ca và khảo sát 38 thư mục kho bài cũ. Chi tiết: `scripts/vislib/CATALOG.md` mục 5.

### 2026-12-05: `scripts/vislib_golden.ts` sinh golden cho `izumi-vislib` từ `validate.ts` (Chặng 4 · 4.1, chưa commit)

- `apps/opencut/apps/intro/scripts/vislib_golden.ts`: chạy `validate.ts` trên 6 fixture trong `tests/golden_lessons/fixtures/vislib/`, ghi `validate.golden.json`. `--check` để CI so khớp (đã thêm vào `python-js.yml`).
- Không sửa `validate.ts`; luật Rust chỉ được báo lỗi là tập con của golden.

### 2026-12-05: `opencut_ptc.py lesson --engine {python,rust}`: bước tts qua `izumi pipeline tts` (Chặng 3 · 3.2, PR #37, squash `526b310`)

* Cờ mới `--engine`, mặc định `python` (không đổi hành vi). `rust` gọi `izumi pipeline tts` (binary đặt qua `IZUMI_RUST_BIN`, mặc định `izumi`) cho mỗi lần `textts_dialogue`. Vòng QC nghe lại vẫn chạy ở Python.
* Cache khóa nội dung trong `scene_cache` (`tts:<sha256>`): cùng kịch bản, giọng và từ điển cách đọc thì không gọi textts lại.
* `scripts/tts_cache_key.py` (mới, stdlib) là đặc tả khóa; golden `tools/gen_tts_key_golden.py --check` chạy trong CI. Test: `scripts/test_tts_engine.py`.

### 2026-12-05: `4_build.py` có cờ `--engine {python,rust}`; khóa shot Blender v2 băm nội dung (PR #35, squash `9350e46`)

* `_shot_key` v2 băm nội dung tài sản thay vì `mtime`; `touch` không còn làm dựng lại shot. Thứ tự file theo chuỗi POSIX để khớp Rust. Tham số `root` (mặc định gốc repo) để golden dùng fixture.
* `--engine {python,rust}`, mặc định `python` (không đổi hành vi). `rust` gọi `izumi pipeline blender-shots` (binary đặt qua `IZUMI_RUST_BIN`, mặc định `izumi`) trước khi Python xin lease, rồi bỏ qua các bước shot đã làm.
* Golden: `tools/gen_blender_key_golden.py --check` chạy trong CI (job `gate-parity-golden`).

### 2026-12-05: `2b_gen_assets.py` có cờ `--engine {python,rust}` (PR #33, hash ghi khi commit)

Thêm cờ `--engine`; mặc định `python`, không đổi hành vi. `--engine rust` gọi `izumi pipeline assets2b` (binary đặt qua `IZUMI_RUST_BIN`, mặc định `izumi`), cùng đầu ra `build/imeji_assets.json` và mục docs. Lệnh catalog `gen_assets` có tham số `engine`. Golden đối chứng: `crates/izumi-pipeline/tests/parity_2b/`, sinh bởi `tools/gen_2b_parity_golden.py`.

### 2026-12-02: `2_gate_director.py` thêm `role`/`source` và cảnh báo cấu trúc bài (commit `58a43e85`)

- Cảnh báo (chưa chặn) khi thiếu quiz, thiếu CTA, hook ước > 15 s, cảnh kiến thức thiếu `source`; `source` sai định dạng thì FAIL. Brief luật 9. Test: `scripts/test_gate2_structure.py`. Chi tiết ở README gốc.

### 2026-12-02: `video-pipeline.md` thêm nhật ký duyệt (`drive_handoff.py approve` / `log`) (commit `0ecd9a7c`)

- Mỗi lần đổi trạng thái `handoff.json` tự ghi `history`; lượt duyệt của thầy ghi bằng `drive_handoff.py approve <bai> --step ...`. Chi tiết ở README gốc.

### 2026-12-02: `lesson_qc.py video` kiểm khung đen và ghi `<video>.qc-video.json` (commit `a28d80d8`)

- Khung đen ≥ 0.5 s giữa video là FAIL (fade 1 s đầu/cuối được bỏ qua). Mọi số đo (LUFS, true peak, thời lượng, các đoạn đen) và pass/fail ghi ra JSON cạnh video. Test: `scripts/test_lesson_qc_video.py`.

### 2026-12-02: brief và `DESIGN.md` hướng dẫn dùng LoRA nhân vật qua `style_preset` `char_*` (commit `a2cda1e0`)

- `pipeline/1_get_brief.py` mục 10 và `DESIGN.md` mục 2.3: ảnh minh họa tình huống dùng `char_izumi`, `char_nagi`, `char_hana` (Fumi chưa có LoRA), prompt chỉ tả trang phục/hành động/bối cảnh. Chi tiết ở README gốc.

### 2026-12-02: hardening `pipeline/4_build.py` (GPU lease, `--from-step`, Aoi `num_ctx`) và đồng bộ `video-pipeline.md` (commit `fd89e7bf`)

- `pipeline/4_build.py`: xử lý `409` GPU bận, `try/finally` nhả GPU lease khi lỗi, `--from-step` luôn qua `gate coder`, báo rõ `HTTP 401`, fallback `num_ctx` Aoi về `4096`. Cập nhật `.agent/rules/video-pipeline.md` (đã đồng bộ Drive pack) và thêm `scripts/test_4_build_hardening.py` (8 test) vào CI. Chi tiết ở README gốc.

### 2026-12-02: luật `scripts/` không import thư viện ngoài ở đầu file, có CI kiểm (commit `59951e63`)

- `CLAUDE.md` điều 4 sửa thành: lõi `scripts/` chạy bằng thư viện chuẩn, thư viện nặng import trong hàm và khai báo trong extras. CI kiểm bằng `tools/test_architecture.py` (xem `docs/ARCHITECTURE.md` ở gốc repo). `scripts/brand_intro.py`: `PIL` chuyển vào trong hàm. Chi tiết ở README gốc.

### 2026-12-02: sửa `StripedIrisWipe` và đồng bộ gói Drive Pha 5C

- `apps/intro/src/styles/genshin_citlali/effects.tsx`: `StripedIrisWipe` bỏ `clipPath` sau khi mở xong (`radiusPct >= 119.5`), đồng nhất với `EyeBlinkReveal`. Đồng bộ `presets.py` & `CATALOG.md` vào `workspace/gemini-drive-pack/01_QUY-TAC/`. Chi tiết ở README gốc.

### 2026-12-02: Pha 5C — đấu nối 4 style overlays vào `SceneView`, `vislib` và `CATALOG.md` (commit `5e8d1af`, PR #25)

- Áp dụng `phase5c-styles-wiring.patch`: đấu nối 4 hiệu ứng style vào `apps/intro/src/lesson/{scenes.tsx,types.ts,validate.ts}`, `apps/intro/src/styles/{chua-dung.json,genshin_vodyanitsa/effects.tsx}` và `scripts/vislib/{CATALOG.md,effects_menu.py,guardrails.py,presets.py}`. Kiểm `test_assets.py` 5/5 OK. Chi tiết ở README gốc.

### 2026-12-02: textts trong `opencut_ptc.py`, `lesson_qc.py`, `pron_review.py` gọi qua `izumi_client` (commit `f1ce6dbf`)

- `scripts/izumi_client.py`: `call_or()` gọi qua danh mục, dự phòng HTTP thẳng tới `TEXTTS_URL` khi không có hub, danh mục chưa có lệnh, hoặc đặt `IZUMI_CLIENT=off` (unit test cô lập, script chạy lẻ). Lỗi khi lệnh đã chạy thì không gọi lại. Test `scripts/test_izumi_client.py`. Chi tiết ở README gốc.

### 2026-12-02: `scripts/_lesson_jobs/` bỏ `_mod()`, import thẳng giữa các module (commit `34369230`)

- 315 chỗ `_mod().<tên>` → import trực tiếp; thêm `_lesson_jobs/paths.py` (đường dẫn dùng chung, vá bằng `paths.LESSONS`...) và `_lesson_jobs/errors.py` (`JobError`). Test vá đúng nơi tra tên thay cho facade `lesson_jobs.*`. Chi tiết ở README gốc.

### 2026-12-02: thêm `numpy` vào extra `pipeline` (và `all`) của `apps/opencut/pyproject.toml` (commit `656224e0`)

- `numpy>=1.26.0` dùng bởi `lesson_qc.py` (độ tương phản WCAG), `style_miner.py`, `ingest_source.py`; trước đây không có trong extra nào nên máy mới phải cài tay. `uv.lock` cập nhật (`uv lock`).

### 2026-12-02: sửa 8 bộ test còn lại, giữ ghi công Lyria trong `CREDITS.md`, registry custom scene cho máy mới (commit `25674e29`)

- `scripts/lesson_audio.py`: `make()` không còn xóa mục Lyria trong `assets/audio/CREDITS.md`. `apps/intro/scripts/bundle.ts`: tự tạo `_custom_registry.generated.ts` rỗng khi chưa có. Test `test_phase4`, `test_vislib`, `test_vislib_v2_short` cập nhật; CI chạy đủ 23 bộ test `scripts/` (job `opencut-media`). Chi tiết ở README gốc.

### 2026-12-02: sửa 9 test hỏng và đưa thêm 11 bộ test `scripts/` vào CI (commit `16cfa192`)

- `test_lesson_jobs.py`: giả lập `_brand_intro`; mock `_run_with_timeout` thay cho `subprocess.run` (đổi từ Pha 4B). `test_publish_slots.py`: `scan_assets` quét cây thư mục tạm thay cho asset thật. Code chạy thật không đổi. Chi tiết ở README gốc.

### 2026-12-02: sửa đăng Facebook — MIME phụ đề SRT và tên mất sau khi tách `lesson_jobs` (commit `918826b6`)

- `scripts/publish_facebook.py`: phụ đề SRT gửi dạng `application/octet-stream` (Graph API trả 400 với `application/x-subrip`); có test.
- `scripts/_lesson_jobs/{runner,http_api}.py`: 14 tên mất import sau đợt tách monolith gây `NameError` (ví dụ duyệt đăng Facebook) → gọi qua `_mod().<tên>`. Chi tiết ở README gốc.

### 2026-11-28: bỏ đường dẫn `D:\AI\IMEJI` và địa chỉ cổng ghi cứng trong script (commit `182ddbf`)

- `scripts/imeji_v2.py`, `scripts/opencut_ptc.py`, `scripts/vislib/guardrails.py`: fallback tính tương đối tới `services/imeji` của repo gộp (biến `IMEJI_ROOT`/`IMEJI_EXE`/`IMEJI_BG_DIR` vẫn thắng). `apps/intro/scripts/speak.ts` đọc `AIVIS_URL`. `scripts/lesson_dashboard.html`: placeholder đường dẫn không còn trỏ `D:\AI\OPENCUT`. Chi tiết và kết quả kiểm chứng ở README gốc.

### 2026-11-27: đường dựng video quảng bá và kỷ niệm (`promo/`), trailer giới thiệu kênh (PR #1)
- Người dùng cho phép lưu `promo/` thành đường dựng riêng (`promo/README.md`, `build.py`, `_kit/`, `upscale.py`); bài giảng vẫn chỉ theo `.agent/rules/video-pipeline.md`. Chi tiết ở `README.md` gốc.

### 2026-11-27: chữ giải thích trên màn hình bằng tiếng Việt
- Quy tắc mới (`DESIGN.md` 2.6), cổng director và guardrail cảnh báo, giới hạn độ dài cho tiếng Việt, nhãn viết cứng đổi sang tiếng Việt. Chi tiết ở `README.md` gốc.

### 2026-11-27: gỡ loop `lofi_desk_night` hỏng, đổi chữ xanh nhạt sang xanh đậm
- Bỏ `BG.DESK_NIGHT` và hai file loop (chuyển vào `data/backup/lofi-hong-2026-11-27/`); chữ cái đáp án, dấu ghép ngữ pháp và chữ trong Short dùng `navySoft`. Chi tiết ở `README.md` gốc.

### 2026-11-27: sửa code và asset theo `DESIGN.md`
- Intro/outro khung sáng và outro anime mới; chữ đang đọc, furigana, người nghe dễ đọc hơn; gate director cảnh báo trần hiệu ứng; bỏ dấu công cụ sinh trong kho asset và hoa anh đào trên mẫu thumbnail Minna. Chi tiết ở `README.md` gốc.

### 2026-11-27: design bible video (`DESIGN.md`)
- `DESIGN.md` viết lại theo 3 tầng (cốt lõi / mặc định / mở); chốt mật độ hiệu ứng, video tả thực, khung thoại sáng, hoa anh đào theo mùa. Code chưa theo (mục 6.1), còn 6 điểm chờ quyết (mục 6.2).
- `.agent/rules/video-pipeline.md`: trỏ tới `DESIGN.md`. Chưa đổi code.

### 2026-11-27: `hide_sprite` và 5 video overlay ánh sáng
- Tùy chọn ẩn sprite cho cảnh toàn khung; overlay `bokeh_sakura`, `bokeh_cool`, `sunbeam_diagonal`, `light_leak_warm`, `sparkle_dust` và B-roll `matsuri_sunset`. Chi tiết ở `README.md` gốc.

### 2026-11-27: đưa 4 mục rút kinh nghiệm từ đối chiếu `minna-19` vào pipeline sản xuất
- `apps/intro/src/lesson/{types.ts,scenes.tsx}` & `scripts/vislib/builder.py`: `L.conv(...)` tự gắn `lineSprites` và `BoardStage` tự đổi sprite theo người nói khi Fumi/Hana có thoại trong cảnh bảng; thêm `fitText` + `textWrap: "balance"` cho `Title.subtitle` và `Grammar.result.label`.
- `scripts/opencut_ptc.py`: `build_thumbnail_spec` ưu tiên highlight sau `→`, tự ghép `〜<tên>形` từ tiêu đề bảng khi highlight chỉ có 1 kana, và giữ `word → tail` cho `drills` chia từ ngắn.
- Cập nhật quy chuẩn độ dài `title_card.subtitle` (`<= 20` chữ) và `grammar.result.label` (`<= 14` chữ) trong `pipeline/{1_get_brief.py,2_gate_director.py}` và `scripts/vislib/CATALOG.md`.

### 2026-11-27: soạn mới, dựng hoàn chỉnh và đối chiếu `minna-19` (`795.6 s`, phân vai 3 người + hội thoại 3 bước + QBank + 2 ảnh thật)
- `lessons/minna-19/`: hoàn tất trọn quy trình 5 bước tách vai Director / Coder (`y-tuong.md` → `build/brief.md` → `storyboard.json` 27 cảnh / 123 câu thoại → `make_visuals.py` → `4_build.py` → `doi-chieu.md`), tích hợp 2 ảnh `imeji-images/{minna19_sumo.webp,minna19_fujisan.webp}` và 2 câu QBank (`8602`, `8594`).
- Kết quả: `minna-19.final.mp4` (`1920x1080`, `795.6 s`, `-16.0 LUFS`, QC `5/5` đạt), `minna-19.short.final.mp4` (`1080x1920`, `23.6 s`, `-16.1 LUFS`, QC `6/6` đạt), `minna-19.thumb.png` (cập nhật ruy-băng `〜た形` + 3 mẫu câu), `layout_report.json` (`29/29` pass, `0` lỗi).

### 2026-11-27: đưa 2 hiệu ứng `next_stop_hud` và `line_badge` vào pipeline (từ `subway_map_3d`)
- `apps/intro/src/styles/subway_map_3d/effects.tsx`: trích xuất `NextStopHudOverlay` (hộp HUD terminal gõ chữ `next: ...`) và `LineBadgeOverlay` (huy hiệu tròn nảy spring kèm sóng ping); đấu nối vào `apps/intro/src/lesson/scenes.tsx` (`SceneOverlay`), `types.ts`, `validate.ts`, `scripts/vislib/` (`guardrails.py`, `presets.py`, `effects_menu.py`, `CATALOG.md`).
- Xoá toàn bộ bản nháp và cache không dùng tới trong `workspace/style_clones/subway_map_3d/` và `.cache/style_clones/subway_map_3d/`. Kiểm tra: `python scripts/test_assets.py` và `bunx tsc --noEmit` đạt.

### 2026-11-26: cập nhật nguyên tắc sư phạm giảng ngữ pháp cho skill tạo video
- `.claude/skills/soan-bai-video/SKILL.md`, `references/maguro-framework.md`, `.claude/skills/tach-vai-video/SKILL.md`, `.agent/rules/video-pipeline.md`, `pipeline/1_get_brief.py`: bổ sung vai **giáo viên ngoại ngữ giàu kinh nghiệm** và 10 nguyên tắc giải thích ngữ pháp (tình huống thực tế & bản chất trước công thức, lý do cần điểm ngữ pháp, câu cầu nối, chuỗi suy nghĩ tự nhiên, câu hỏi tu từ, so sánh cấu trúc đã biết, văn phong lớp học trực tiếp, câu tóm tắt chuyển ý); tích hợp lại khung 9 bước `maguro-framework.md` theo luồng Tình huống & Bản chất → Công thức và gắn checklist sư phạm vào `build/brief.md`. Chưa commit.

### 2026-11-26: nâng chất lượng hình, kiểm bố cục DOM và hoàn thiện danh mục lệnh
- `apps/intro/src/lesson/scenes.tsx`, `theme.tsx`, `Lesson.tsx`, `Captions.tsx`, `Short.tsx`:
  - Cảnh bảng 16:9 (`email`, `compare`, `practice`, `grammar`, `title`, `image`, `examples`, `chart`, `dialogue`) có nền + 2 nhân vật bên phải (`BoardStage`: người nói sáng nhún nhẹ, người nghe `brightness(0.68) saturate(0.75)` không xuyên thấu nền); bảng mở rộng `SAFE = 1320×740`; bỏ `CameraDrift`.
  - `EmailWindow`/`Email`: chữ thân `34–42 px`, tô sáng dòng đang giảng theo `atLine`/`focus`; `LayoutSolver` tự tách email `> 5` dòng thân thành 2 cảnh trên cả 16:9 và 9:16.
  - `Captions.tsx`: dùng chung hộp thoại sáng (`vn-dialogue-box`) cho mọi cảnh (16:9 và 9:16), tách biệt khỏi vùng bảng.
  - `Short.tsx` & `vislib/builder.py`: hạ khung chữ/bảng xuống (`bottom: 260..360`), tăng cỡ chữ để lấp vùng trống dưới; `short()` báo lỗi nếu `start[1] >= grammar["cue"]`.
- `apps/intro/src/lesson/dom-audit-core.ts`, `DomAudit.tsx`, `scripts/dom-audit.ts`, `scripts/lesson_qc.py`:
  - Thêm số đo `min_font_size_px` (`FONT_TOO_SMALL`), `subtitle_overlaps_board`, `text_covers_face`, `empty_space_ratio` (`EXCESS_EMPTY_SPACE`), và nhận diện ảnh chụp có nhân vật `_is_photo_still`.
- `izumi.commands.json` & `scripts/opencut_ptc.py`:
  - Thêm `get_brief`, `gate_director`, `gate_coder` vào danh mục lệnh Izumi (21 lệnh CLI, `izumi contracts` 0 lệch).
  - Sửa bước kiểm `line_cut` trong `stage_scenes` (gom `ink` thành cảnh `line_cut`); hỗ trợ `# Chặng N:` và giữ `outro` trong `markers.json`.
- Bài `biz-mail-ch4-2`: sinh ảnh minh họa SD local qua `opencut.gen_assets`, thêm `image_scene`, `title_card`, B-roll chuyển cảnh, 9 chương YouTube; `lesson_check audit=true` đạt 19/19 cảnh (0 lỗi, 0 cảnh báo).

### 2026-11-26: mẫu thumbnail loạt ビジネス日本語
- `BusinessThumbnail.tsx` (`layout: "business"` trong `Thumbnail`/`ShortThumbnail`): nền `public/thumbnails/biz/ch<N>.webp`,
  tiêu đề Nhật trái, tiêu đề Việt in hoa phải, viền tím; Short: nền mờ + ảnh 16:9 giữa. Chữ: `lessons/<bài>/thumbnail.json`.

### 2026-11-26: thumbnail loạt ビジネス日本語, cổng QC đăng, đổi tiêu đề job
- `opencut_ptc.build_thumbnail_spec`: bài 【ビジネス日本語】/`biz-*` có nhãn chương "第4章 ②", tên loạt ビジネス日本語,
  ví dụ từ thẻ まとめ (trước đây ghi "BÀI n / Minna no Nihongo"); `Thumbnail.tsx` cho chủ đề và ví dụ xuống dòng.
- `lesson_qc.py report`: câu Whisper nghi ngờ mà engine đọc đúng thành cảnh báo (`warnings`); kiểm điểm ảnh tối bỏ
  qua ảnh cảnh `vn` và ô đếm góc trên của quiz (`LAYOUT_CHROME`). Bài VN không còn luôn FAILED.
- `lesson_jobs.py`: `POST /jobs/<id>/schedule` nhận `title` (đổi tiêu đề job và YouTube trước khi đăng); bỏ trống
  `publish_at` thì giữ lịch.
- `pyproject.toml`: `tzdata` trong extra `nlp`/`all`. Test: 169 đạt.

### 2026-11-25: lệnh dòng lệnh vào danh mục Izumi
- Thêm `izumi.commands.json`: 18 lệnh của quy trình soạn bài (`lesson.ts check/preview/short-preview/build/short/
  ink-events/prompt`, `speak.ts`, `render.ts`, `opencut_ptc.py lesson/thumbnail/check`, `lesson_audio.py mix`,
  `lesson_qc.py video/engine/report`, `pipeline/2b_gen_assets.py`, `scripts.vislib check`). AI gọi bằng
  `izumi call opencut.<lệnh>` hoặc MCP `opencut__<lệnh>`, không cần `cd`. Đổi cờ ở script thì sửa file này
  (`izumi contracts` báo lệch).
- Skill `soan-bai-video`: bảng lệnh cập nhật; 3 đường dẫn `D:\AI\IMEJI` đổi sang `services/imeji` của repo gộp.

### 2026-11-25: gọi dịch vụ qua danh mục lệnh Izumi (P4 của izumi-studio)
- Thêm `scripts/izumi_client.py`: `call("imeji_v2.generate_sfx", {...})` chạy một lệnh trong danh mục Izumi (nạp
  thẳng hub trong cùng tiến trình, không cần hub đang chạy; dịch vụ tắt thì Izumi tự bật). `env("IMEJI_ROOT")` lấy
  đường dẫn theo bố cục máy. Tên lệnh: `hub\izumi.cmd commands`.
- `scripts/imeji_v2.py` gọi IMEJI v2 qua danh mục (bỏ tự bật bằng VBS/PS1 khi có Izumi); `IMEJI_ROOT` mặc định theo
  registry (trước đó trỏ `D:\AI\IMEJI` cũ khi chạy ngoài Izumi). Không có hub thì vẫn gọi HTTP thẳng như cũ.
- Sửa 2 chỗ còn trỏ bố cục cũ: `line_cut_ptc.py` tìm `packages/line_cut` của repo gộp; `lesson_jobs.scan_assets`
  tìm ảnh nền ở `IMEJI_BG_DIR` rồi `services/imeji` của repo gộp. 168/168 test `scripts/`.
- Skill `soan-bai-video`: thêm bảng lệnh sinh tự động (`izumi commands --write-skill`, khối `izumi:commands`).

### 2026-11-25: merge `origin/main` (#2) vào `feat/architecture-audit`; chuyển sang repo gộp izumi-studio
- Xung đột `scripts/test_lesson_jobs.py`: giữ cả `PartialUploadTests` (nhánh) và `AssetDocsSync` (#2). 61/61 test của
  `test_lesson_jobs` đạt.
- Repo này đóng băng sau commit merge: code và dữ liệu chuyển sang `D:\AI\izumi-studio\apps\opencut`
  (GitHub `miyagitaisuki/IMEJI_STUDIO`). Xem `CUTOVER.md` ở đó.

### 2026-11-25: chặn đăng video không qua người duyệt và chống upload trùng (audit P0-1, P1-1) (cf3d7577)
- `scripts/lesson_jobs.py`: `POST /jobs/upload-single` và `POST /jobs/import-local` mặc định tạo bản nháp riêng tư chờ người duyệt (`as_draft=True`, `privacy="private"`); `import-local` mặc định không bỏ QC (`skip_qc=False`). Auto-Watch chỉ tạo job `awaiting_approval`, không tự đăng (vẫn ghi `qc_override`, việc người bấm duyệt là cổng).
- `scripts/lesson_jobs.py` `_publish`: khi video đã lên YouTube (`Uploaded:`) nhưng bước sau lỗi (phụ đề, thumbnail, playlist), lưu URL vào `outputs.youtube` và lý do vào `outputs.youtube_incomplete`; retry không upload lại, quota không hoàn.
- `scripts/lesson_dashboard.html`: nút "Đăng video lẻ" gửi `as_draft: false`, "Nạp video cục bộ" gửi `privacy: "public"`, để thao tác của người dùng giữ hành vi cũ.
- `scripts/test_lesson_jobs.py`: thêm test mặc định an toàn, Auto-Watch chờ duyệt, upload một phần không upload lại, bị từ chối trước upload thì hoàn quota. `python -m unittest discover -s scripts`: 160/160 OK (Python 3.15 hệ thống).

### 2026-11-25: `GET /assets` chỉ đọc, đồng bộ SKILL.md thành thao tác có chủ đích (#2)
- Lỗi: dashboard gọi `GET /assets` ngay khi mở, và route này gọi `scan_assets(sync_md=True)`, ghi đè block `ASSET_THEMES` trong `.claude/skills/soan-bai-video/SKILL.md` (file trong git). Trên máy hoặc bản clone không có thư mục asset (Junction sang IMEJI), danh sách thật bị thay bằng "(chưa có thư mục con)".
- `scripts/lesson_jobs.py`: `GET /assets` không còn ghi file; `scan_assets()` mặc định `sync_md=False`. Đồng bộ SKILL.md chỉ qua `POST /assets/sync-docs` (cần Bearer token như mọi POST khi có `LESSON_JOBS_TOKEN`) hoặc lệnh `python scripts/lesson_jobs.py sync-asset-docs`. `_sync_asset_docs()` trả về `{path, updated, warnings}` và **giữ nguyên block** nếu không thấy thư mục con của `izumi-vn/` hoặc `backgrounds/`, kèm cảnh báo.
- `scripts/lesson_dashboard.html`: thêm nút "Cập nhật SKILL.md" (có hỏi xác nhận) cạnh "Quét lại Asset" trong hộp kế hoạch tuần; "Quét lại Asset" vẫn chỉ đọc.
- `scripts/test_lesson_jobs.py`: lớp `AssetDocsSync` (8 test): `GET /assets` không đổi SKILL.md thật của checkout lẫn bản giả, không ghi đè khi thiếu asset, `POST /assets/sync-docs` cập nhật đúng block và cần token, lệnh `sync-asset-docs`.
- `.claude/skills/soan-bai-video/SKILL.md`: dòng mô tả block `ASSET_THEMES` ghi cách cập nhật mới (nút Dashboard, `POST /assets/sync-docs`, `sync-asset-docs`) thay cho "tự đồng bộ từ `GET /assets`".

### 2026-11-25: merge `origin/main` (PR #1, `lesson_jobs` đọc không khóa) vào `feat/architecture-audit`
- `Store.__init__`: giữ DB hợp nhất `opencut.db` và `busy_timeout`/`foreign_keys` của nhánh; thêm `SCHEMA` của PR #1 (idempotent, tạo chỉ mục cho `list`/`summary`); kết nối chỉ đọc trỏ vào `self.db_path` thay vì `jobs.db` cũ.
- Vòng `_scheduler`: giữ `tick_scheduler()` của nhánh (đã gồm đánh thức `waiting_quota`, Auto-Watch).
- `lesson_dashboard.html`: giữ thanh chọn hàng loạt của nhánh và `loadJobs(force, full)` đồng bộ dần của PR #1; chữ ký render gồm `jobsVersion` và `qChecked`.
- `test_lesson_jobs.py`: giữ cả `AutomationUpgradeTests` và `JobListAndSummary`.

### 2026-11-25: Chương 3 (① 依頼状 → ⑤ 請求状・督促状) — đã render video dài + Short, chờ duyệt trước khi đăng
- `lessons/biz-letter-ch3-bai2..5/`: kịch bản 74 câu mỗi bài, cùng khung 14 cảnh với bài 1 (詫び状; 通知・案内状; 回答の文書; 請求状・督促状), ví dụ và tên công ty tự soạn; `storyboard.json` qua `2_gate_director.py`, `make_visuals.py` qua `3_gate_coder.py`, `lesson.ts check` 0 cảnh báo; mô tả video dài và Short có dòng "Tham khảo".
- Render cả 5 bài: `<name>.final.mp4` (482–511 s, khoảng −16 LUFS), `<name>.short.final.mp4`, ảnh thumbnail. Engine QC (đọc đúng furigana): bài 1 và 4: 73/74 (dòng có 〇: báo nhầm, đọc đúng); bài 2, 3, 5: 74/74.
- Script chạy lô: `lessons/_ch3_prep.sh` (intro/outro, TTS, scenes, engine QC), `lessons/_ch3_render.sh` (gọi `_final.sh`), `lessons/_ch3_shorts.sh` (chỉ render lại Short).
- `scripts/lesson_qc.py`: worker faster-whisper chạy với `PYTHONIOENCODING=utf-8`/`PYTHONUTF8=1` (trước đây stdout cp1252 trên Windows làm hỏng bước scenes với JSON tiếng Nhật).
- `scripts/vislib/builder.py` `short()`: báo lỗi ngay khi câu ví dụ đầu tiên đứng trước cue ngữ pháp (`lesson.ts short` cần cảnh grammar trước examples; Short bài 3–5 hỏng lần đầu vì lỗi này, đã sửa cue và `lessons/_shorts.json`).

### 2026-11-25: soạn bài `biz-letter-ch3-bai1` (第3章 ① 依頼状) — chờ duyệt trước khi lồng tiếng
- `lessons/biz-letter-ch3-bai1/`: kịch bản 74 câu (`script.vi.txt`, ví dụ tự soạn: みどり精機→北斗オフィス xin báo giá; ひかりフーズ→まるいちストア nhờ tổ chức buổi dùng thử), `storyboard.json` (14 cảnh, qua `2_gate_director.py`), `make_visuals.py` (qua `3_gate_coder.py`) sinh `visuals.json`, `short.visuals.json`, `intro.json`, `outro.json`; mô tả video dài và Short. Kiểm: `vislib check` 0 cảnh báo, `lesson.ts check` ok (0 warnings). Chưa TTS, chưa render.
- Commit kiến trúc trên nhánh `feat/architecture-audit`: `15135a61` (audit fixes), `7aa04566` (skill `1-clone-all`); `.gitignore` thêm `.venv/`, `cache/`, `workspace/opencut.db*`.

### 2026-11-25: kế hoạch video phần còn lại của "Sổ tay tiếng Nhật thương mại"
- `lessons/PLAN_so-tay-con-lai.md`: đối chiếu bản PDF đầy đủ với các bài đã làm (Ch.1, Ch.2, Ch.4-①); lên kế hoạch 10 video dài + Shorts cho Ch.3 ①–⑤, Ch.4-② 文例 (3 video), phụ lục 送付状・FAX・縦書き礼状 (2 video); ghi các component cần thêm vào `scripts/vislib/` (văn bản dọc, phiếu FAX) và các điểm cần sửa ở `biz-mail-ch4-1`. Chưa commit.

### 2026-11-25: tích hợp Agent Skill `1-clone-all` (reverse-engineer style video YouTube → OpenCut)
- `.agents/skills/1-clone-all/` (`SKILL.md`, `scripts/fetch_and_extract.py`, `references/blueprint_schema.json`) và bản global `~/.gemini/config/skills/1-clone-all/`: thêm skill phân tích video YouTube (`yt-dlp`, `ffprobe`, `ffmpeg` scene detection + contact sheet 12 fps) và xuất kết quả trực tiếp vào cấu trúc OpenCut (`workspace/style_clones/<style_id>/`, `style_recipes/<style_id>.yaml`, `apps/intro/src/styles/<style_id>/`, `scripts/cloned_styles/`).
- **Clone style `atri_pv` (từ `KoCfaCxDTp0`, 96s, 23.976 fps):** xuất `workspace/style_clones/atri_pv/{blueprint.json,analysis.md}`, `style_recipes/atri_pv.yaml`, Remotion templates `apps/intro/src/styles/atri_pv/{style.ts,transitions.tsx,effects.tsx,scenes.tsx,index.ts}`, và Python/FFmpeg stdlib `scripts/cloned_styles/{atri_pv_ffmpeg.py,atri_pv_props.py}`.

### 2026-11-25: tái cấu trúc theo kết quả Audit kiến trúc (QC Kana `faster-whisper`, Unified SQLite `opencut.db`, Atomic/LRU Cache, `uv` `pyproject.toml`, Schema Contract)
- **QC phát âm tầng Kana (`R1`):** `scripts/lesson_qc.py` nâng cấp `pron_data` bắt buộc dùng `faster-whisper` (`int8` cho CPU/Windows) + chuẩn hóa chuỗi Katakana qua `SudachiPy`/`fugashi` để chấm CER (`kana_cer`, ngưỡng `0.25`, homograph `0.10`), hỗ trợ `--transcribe`/`--cer-threshold`/`--model`; `apps/cli/src/env.rs` tự dò `.venv` và báo lỗi bắt buộc nếu thiếu `faster-whisper`.
- **Atomic write & LRU Cache (`R2`):** `scripts/scene_cache.py` mở rộng ghi nguyên tử (`.tmp` → `os.replace`) cho `concat_scene_clips` và `mux_continuous_audio`, thêm `cleanup_orphan_temps()`, tự động `prune_lru(max_bytes=...)` sau `put()`, và `record_render_metrics()` ghi `duration_ms`/`cache_hit_rate` vào `job_steps`.
- **Đóng băng luồng cũ & Schema Contract (`R4`, `R5`):** `scripts/opencut_scenes.py` phát `DeprecationWarning` cho luồng sinh `SceneSpec` cũ (giữ hoạt động các helper `list_video_assets`/`pick_video_asset`); thêm test kiểm khớp schema `scripts/vislib/` ↔ `apps/intro/src/lesson/types.ts` (đồng bộ field `board.mode` trên `VnScene.board`).
- **Chuẩn hóa Python `uv` (`R6`):** thêm `pyproject.toml` (`dependencies = []` giữ lõi `scripts/` thuần stdlib, tách optional groups `nlp`, `pipeline`, `media-gen`, `all`) và `scripts/python_env.py` ưu tiên `OPENCUT_NLP_PYTHON` → `OPENCUT_TAGGER_PYTHON` → `.venv` → `sys.executable` (nối vào `homograph_suggest.py`, `lesson_qc.py`, `apps/cli/src/env.rs`).
- **Hợp nhất SQLite (`R7`):** thêm `scripts/migrations/001_init.sql` và `scripts/opencut_db.py` gộp `jobs.db`, `factory_state.sqlite`, `weekly_plans.json` vào `workspace/opencut.db` (WAL + `busy_timeout=5000`), kèm tự động backup `.bak` & migrate idempotent không xóa file gốc; nối vào `scripts/lesson_jobs.py` và `scripts/factory_state.py`.
- **Kiểm thử (`R8`):** bổ sung `scripts/test_audit_fixes.py`; kiểm tra `D:\AI\LINE_OPEN\line_cut` đã có tag local `v0.4.1` sẵn sàng để người dùng tự push.

### 2026-11-25: `lesson_jobs` chịu được hàng chục nghìn job (đọc không khóa, `GET /jobs/summary`, đồng bộ dần trên dashboard)
- Vấn đề (đo với 20.000 job giả, kịch bản ~4 KB): `GET /jobs` trả mọi job đầy đủ (1,5 s, 144 MB) và đọc chặng bằng một truy vấn mỗi job trong lúc giữ khóa chung của `Store`. Khi 3 tab dashboard poll mỗi 5 giây, lời gọi khác của dây chuyền (`GET /jobs/<id>`, các lần `save`) phải chờ: 0,7 ms thành 2,9 s. Bộ lập lịch quota cũng tải mọi job mỗi 60 giây chỉ để tìm `waiting_quota`.
- `scripts/lesson_jobs.py`, `Store`: các lần đọc mở kết nối SQLite chỉ đọc riêng và **không giữ khóa** (WAL cho đọc song song với ghi; ghi vẫn qua `self.db` dưới khóa); chặng của mọi job đọc bằng một truy vấn thay vì N+1; thêm chỉ mục `jobs(status, updated)`, `jobs(created)`, `jobs(updated)`; thêm `Store.list()` (lọc trạng thái, `limit`, phân trang `before`, `since`, bản rút gọn bỏ `spec.script`/`spec.visuals`) và `Store.summary()`. Bộ lập lịch quota dùng `list(["waiting_quota"])`.
- API mới: `GET /jobs/summary` (đếm theo trạng thái, job chờ người, job mới cập nhật; chi phí không tăng theo số job) và `GET /jobs?status=&limit=&before=&since=&lite=0`. `GET /jobs` không tham số giữ nguyên như cũ.
- `scripts/lesson_dashboard.html`: tải bản rút gọn một lần, mỗi 5 giây chỉ hỏi `?since=` rồi gộp; đồng bộ lại toàn bộ mỗi 60 giây và sau khi xóa; bỏ `JSON.stringify` toàn danh sách mỗi lần poll.
- `apps/cli/src/mcp.rs`: `list_quarantine` gọi `GET /jobs?status=quarantine` thay vì tải mọi job (vẫn lọc lại, nên chạy được với server cũ).
- Đo lại với 20.000 job: `/jobs/summary` 19 ms, 0,07 MB; poll `?since=` khi không có gì đổi ~1 ms, 3 KB (dashboard trước đây tải 144 MB mỗi 5 giây); `GET /jobs/<id>` khi 3 luồng tải `/jobs` đầy đủ liên tục: 5,7 ms (trước: 2.907 ms); qua hub Izumi, 3 tab trong 40 giây: độ trễ lớn nhất 2,6 ms, 0% lời gọi chậm hơn 100 ms (trước: 49%).
- `scripts/test_lesson_jobs.py`: 7 test mới (đọc không chờ khóa ghi, `all()` khớp `get()`, lọc/phân trang/`since`/rút gọn, `summary`, chỉ mục, tham số truy vấn, route HTTP). 42 test đạt.
- Ghi chú: các test `test_line_cut_ptc`, `test_phase2a/2b`, `test_publish_slots` (`test_scan_assets_lists_subfolders`), `test_vislib`, `test_vislib_v2_short` đã lỗi sẵn trên `main` (thiếu asset, `pymupdf`), không do thay đổi này.

### 2026-11-24: chuẩn hóa "Nhà kho tổng" thư viện hình ảnh `scripts/vislib/` (stdlib Python) + siết quy trình bắt buộc
- `scripts/vislib/` (`__init__.py`, `presets.py`, `boards.py`, `builder.py`, `guardrails.py`, `__main__.py`, `CATALOG.md`): chuẩn hóa toàn bộ helper dựng cảnh (`cards`, `doc`, `chalkboard`, `kaiwa`, `drills`, `compare`, `email`, `grammar`, `chart`, `title_card`, `image_scene`, `chalk`, `short`), hỗ trợ đa trang phục `OUTFITS` + `resolve_sprite` fallback + `OUTFIT_DEFAULT_BG`/`bg_for_outfit` + `L.intro()`/`L.outro()`, Content Guardrail phía Python (`validate_visuals`, `check_ink_text`, `check_script_lines`), và CLI `python -m scripts.vislib init|check`.
- `lessons/_vislib.py`: giữ vai trò compatibility shim trỏ sang `scripts.vislib` cho các bài `biz-letter-*` cũ.
- `scripts/opencut_ptc.py`: thêm `check_vislib_submission` (kiểm tra nộp `make_visuals.py` import `scripts.vislib`, kiểm tra freshness so với `.visuals.json`) và cờ `--strict-vislib`.
- `CLAUDE.md`, `.claude/skills/soan-bai-video/SKILL.md`, `ap-dung-skill-video/SKILL.md`: bắt buộc mọi video mới đi qua `scripts/vislib/`, khi thiếu mẫu mới phải bổ sung vào `scripts/vislib/` + `CATALOG.md` trước khi nộp `make_visuals.py`.
- `scripts/test_vislib.py`: unit test kiểm tra toàn bộ builders, `OUTFITS`, `intro`/`outro`, Python Guardrails, CLI `init`/`check`, và `check_vislib_submission`.

### 2026-11-24: hoàn thiện và render trọn gói video Trailer giới thiệu 3 nhân vật kiểu Intro Visual Novel (`channel-intro-vn`, song ngữ JP–VI & JP–EN)
- `apps/intro/src/pv/{types.ts,CharacterPV.tsx,CharacterPVThumb.tsx,pv.test.ts}`, `apps/intro/src/Root.tsx`, `apps/intro/scripts/character-pv.ts`: thêm composition `CharacterPV` (1920×1080) và `CharacterPVThumb` (1280×720) phong cách Opening Visual Novel + Character PV (3 bóng đen mở màn, silhouette reveal, dải màu chéo, thẻ Profile động 5 mục, đổi biểu cảm theo thoại, triple split-screen và cảnh hội ngộ quán cafe + nút Subscribe động), hỗ trợ `locale: "vi" | "en"`.
- `scripts/character_pv.py` (chỉ dùng stdlib Python): tự động ánh xạ asset trong `apps/intro/public/`, xuất `channel-intro-vn.pv.{vi,en}.json` & `thumb.{vi,en}.json`, render batch + trộn nhạc `lyria_upbeat_school_lively.mp3` + SFX (`whoosh`, `chime`, `pop`, `click`, `ting`) chuẩn `-16 LUFS`, `TP < -1.0 dBFS`.
- `D:\AI\IMEJI`: nhập `0 VNĐ` bộ `fumi_casual` (4 biểu cảm `1432×2000`), `hana_casual` (4 biểu cảm `1432×2000`) và `cafe_reunion_trio_cg.{png,webp}` (`1920×1080`) từ Nano Banana (`imeji.db` `delta = 0 VNĐ`), nối Junction sang OpenCut; lưu prompt & script import tại `raw/google_flow/PROMPTS_CHANNEL_INTRO_VN.md` và `raw/nano_banana_0vnd/import_channel_intro_assets.py`.
- `lessons/channel-intro-vn/` (local, git-ignored): kịch bản 5 hồi 14 câu (`channel-intro-vn.script.{vi,en}.txt`), lồng tiếng AivisSpeech (`88,12 s`, `engine_qc` `14/14`), xuất hoàn chỉnh `final.vi.mp4` & `final.en.mp4` (`1920×1080 H.264, 88,1 s, -16,3 LUFS, peak -2,2 dBFS`, `lesson_qc.py video` `5/5 ok`), `thumb.{vi,en}.png` (`1280×720`), `.{vi,en}.srt`, `description.{vi,en}.txt`.
- Kiểm: `bunx tsc --noEmit` sạch; `bun test src/pv/pv.test.ts src/lesson` 35/35 pass; `lesson_qc.py video` đạt `5/5 ok` cho cả `final.vi.mp4` và `final.en.mp4`.

### 2026-11-24: nâng chất lượng hình ảnh (văn bản giấy, nhân vật đôi, quiz, kiểm bố cục), Fumi nam, viết lại ví dụ theo bản quyền, dựng lại 8 bài + Short (#51)
- `apps/intro/src/lesson/scenes.tsx`, `types.ts`:
  - `board.document` (`DocumentBoard`): tờ văn bản A4 có ô đóng dấu/ô quyết định, các dòng có `id`; `marks` làm phần đang giảng tô vàng + số ①② + chú thích bên phải, phần cũ nhạt dần; tự thu nhỏ khi nhiều dòng; ô dấu tự giãn theo chữ.
  - Cảnh `vn` không có bảng: hiện người nghe (mờ, lật, bên trái); sprite không phân lớp nhún khi nói; thẻ `danmaku` dời chỗ khi có thẻ/văn bản/người nghe.
  - Thẻ `cards` tự co chữ cho vừa một dòng (`fitSize`); `Compare` chữ to hơn; `Practice` câu hỏi/đáp án to, đồng hồ đếm 170 px, dấu 「正解！」 kèm giải thích.
- `apps/intro/src/lesson/theme.tsx`: `SAFE.height` 460 → 600 (cảnh so sánh/quiz dùng thêm chiều cao); `scripts/lesson_qc.py` `--safe` mặc định đổi theo (`90,36,1830,680`).
- `apps/intro/src/lesson/validate.ts` (+2 test): `lesson check` báo thẻ > 6, thẻ quá dài, bảng thẻ tràn xuống hộp thoại, `atLine` sai, văn bản giấy tràn/dòng dài/`marks` trỏ sai id, cột so sánh > 3 mục.
- SFX: `scripts/lesson_audio.py` thêm `ting.wav` (CC0, tự tạo) và loại sự kiện `ting`; `apps/intro/scripts/lesson.ts` ghi `ting` khi quiz hiện đáp án và `pop` khi mỗi thẻ/đánh dấu văn bản xuất hiện.
- `lessons/` (local): `_vislib.py` (thư viện dùng chung cho `make_visuals.py`: `Lesson`, `cards`, `doc`, `chalk`, `short`, nền `BG.*`), `_final.sh` (một bài trọn gói: tts → intro → scenes → render → mix ink/sfx → QC → thumbnail → Short → QC → thumbnail Short), `_relines.py`, `_fumi_male.py`, `_shorts.py`.
- Nội dung: Fumi là tiền bối nam (lời thoại Bài 1–4 bỏ 「〜わ」「〜のよ」); intro 8 bài mở bằng hook (một lỗi sai + câu hỏi); mỗi bài thêm 1 cảnh phấn `ink`, thẻ từ vựng, nền xoay vòng (sảnh, phòng họp, bàn làm việc, hội thảo, lounge, B-roll ga tàu); Bài 2, 4, 6, 7, 8 dùng tờ văn bản giấy.
- Bản quyền: viết lại mọi ví dụ lấy từ sách ở Bài 5–8 (tờ trình máy chiếu và tham quan nhà máy Nagoya, báo cáo công tác Sendai và hội thảo 「伝わるプレゼン」, biên bản họp kế hoạch và họp làm catalogue, luyện tập máy nước uống/nghe điện thoại/tiệc cuối năm); tiêu đề YouTube đổi sang 【ビジネス日本語】; mô tả thêm dòng "Tham khảo" (tác giả, sách, người dịch, NXB).
- Thumbnail (`<ten>.thumb.json`, series 「ビジネス日本語」) và Short dọc cho mỗi bài (`<ten>.short.visuals.json`, `--badge BIZ`), mô tả `.short.description.txt`.
- Skill `soan-bai-video` thêm mục 7 (chuẩn hình ảnh) và mục 8 (bản quyền).
- Kiểm: `bun test src/lesson` 31/31; `python -m unittest scripts/test_lesson_tools.py scripts/test_lesson_jobs.py` 36/36; `lesson check` 8 bài không lỗi.
- Kết quả (`final.mp4` 1920×1080 QC 5/5 / `short.final.mp4` 1080×1920 QC 6/6, khoảng −16 LUFS): Bài 1 585,0 s / 45,1 s; Bài 2 556,9 / 28,7; Bài 3 490,9 / 27,0; Bài 4 619,2 / 46,6; Bài 5 474,7 / 34,3; Bài 6 402,5 / 25,7; Bài 7 388,5 / 35,8; Bài 8 409,6 / 35,8. Có thumbnail cho cả bài dài và Short.
- Cách đọc: thêm `貴行=きこう` vào textts; Bài 5 viết 「みょうにち」 bằng kana (engine đọc 明日 thành あした dù có furigana). `lesson_qc.py engine`: các dòng còn báo là chữ Hán không furigana đọc đúng. Nền thẻ ngữ pháp của Short phải là ảnh, không phải video.

### 2026-11-24: mô tả YouTube Bài 1–4 và kịch bản Bài 5–8 sổ tay thương mại (#51)
- `lessons/biz-letter-ch1*/…description.txt` (local, git-ignored): mô tả 4 bài theo template chuẩn (`Cách học hiệu quả`, `Những việc không nên làm`, `Giấy phép và ghi công`; BGM Lyria của dự án).
- Kịch bản mới, soạn từ sách (bản scan, đọc ảnh trang 29–49), 9 chặng, furigana + dịch Việt, quiz 3 câu:
  - `lessons/biz-letter-ch1-bai5/`: Chương 1 §5 敬語 (改まった言い方, 自称と他称, お/ご, お〜になる/お〜いたします, 敬語動詞, "ai là người làm"), 87 câu.
  - `lessons/biz-letter-ch2-bai1/`: Chương 2 §1 稟議書 (ví dụ mua màn hình LCD, thị sát tổng đài, 4 điểm soạn, luyện tập mua văn phòng phẩm online), 71 câu.
  - `lessons/biz-letter-ch2-bai2/`: Chương 2 §2 報告書 (báo cáo công tác Fukuoka, báo cáo hội thảo, 所感, にて, luyện viết cảm tưởng), 69 câu.
  - `lessons/biz-letter-ch2-bai3/`: Chương 2 §3 議事録 (họp kinh doanh định kỳ, họp làm tờ rơi, 決定事項, luyện tóm tắt từ hội thoại), 69 câu.
- Fumi trong các kịch bản mới nói giọng trung tính (không dùng 「〜わ」「〜のよ」), Hana gọi "anh Fumi" theo bộ ảnh nam mới; Bài 1–4 vẫn giữ giọng cũ.
- Chưa làm: `visuals.json`, intro/outro, lồng tiếng, render.

### 2026-11-24: revamp khung liệt kê và dựng hoàn chỉnh Chương 1 sổ tay thương mại Bài 1–4 (#51)
- `apps/intro/src/lesson/scenes.tsx`, `types.ts`: thêm `board.style: "cards"` (`CardsBoard`): thẻ to (JP 46–54 px, VI 34–36 px), số thứ tự trong vòng tròn, 4 tông luân phiên xanh/hồng/mint/vàng (hồng thật, vì `TONES.pink` là xanh thương hiệu), `icon` emoji theo nhóm, `atLine` để thẻ hiện lần lượt và sáng lên theo câu đang đọc; khung rộng 1310 px, tối đa 6 dòng. `Compare`: mục bắt đầu bằng ✅/❌/⭕ dùng dấu đó thay chấm tròn, chữ 42 px.
- `apps/intro/src/lesson/theme.tsx`: dấu câu đóng (`。、！？」…`) dính vào ruby đứng trước, hết `。` mồ côi đầu dòng.
- `apps/intro/scripts/speak.ts`: sửa regex furigana cho intro/outro (bản trước thay cả đoạn chữ phía trước bằng cách đọc, intro Bài 1 chỉ còn 2,7 s); giờ chỉ thay chữ Hán + `{kana}`.
- Nhân vật: `apps/intro/public/cast/{fumi,hana}` → Junction tới `D:\AI\IMEJI\assets\characters\{fumi,hana}\outfits` (bộ `fumi_office`, `hana_office` toàn thân 1432×2000 như Izumi, 4 biểu cảm `O01_{neutral,happy,surprised,thinking}`); thêm vào `.gitignore`. `make_visuals.py` các bài chọn biểu cảm theo câu thoại.
- textts: thêm cách đọc `○月○日=まるがつまるにち`, `5W2H=ごだぶりゅーにえいち`, `緘=かん`.
- `lessons/` (local, git-ignored): `split_long.py` tách câu dài (JP > 48 / VI > 82) thành 2 cue; Bài 1–2 đổi sang `cards` (Bài 2 chia bảng 10 mục thành 5+5); soạn mới `make_visuals.py`, `visuals.json`, `intro/outro.json` cho Bài 3 (13 cảnh) và Bài 4 (17 cảnh); sửa vài câu dịch/tiếng Nhật (khoảng cách 様 2–3 cm, 弊社 dùng cho công ty mình, ngoặc kép bị tách).
- Kết quả `final.mp4` có intro/outro (1920×1080 H.264, QC video 5/5 cả 4 bài): Bài 1 583,4 s −16,3 LUFS; Bài 2 554,9 s −16,2 LUFS; Bài 3 489,0 s −16,1 LUFS; Bài 4 618,2 s −16,0 LUFS. Intro/outro dựng lại cả 4 bài (`*.intro.mp4`, `*.outro.mp4`).
- Kiểm: `bun test src/lesson` 29/29; `lesson check` Bài 1 0 cảnh báo, Bài 2 2 cảnh báo độ dài; `lesson_qc.py engine` Bài 3 95/97, Bài 4 107/108 (các dòng còn lại là chữ Hán không có furigana, đọc đúng).
- Lưu ý vận hành: `--intro/--outro` phải truyền ở cả `--stage scenes` (intro/outro được ghép vào project ở bước này), không chỉ ở bước render. `lesson.ts preview/render` phải chạy bằng `node` (dưới Bun, `selectComposition` treo "setting up the headless browser"); `scripts/render.ts` (intro/outro) chạy bằng `bun`.
- Chưa làm: thumbnail, description; chưa upload.

### 2026-11-24: dựng Chương 1 sổ tay thương mại Bài 1–2 (#51)
- `apps/intro/scripts/speak.ts`: chỉ gửi cách đọc furigana cho textts (hết lỗi đọc lặp kanji + ruby trong intro/outro).
- `lessons/biz-letter-ch1/`: `make_visuals.py` (cảnh theo cue cũ, ánh xạ sau khi tách câu dài), `visuals.json` (19 cảnh), `intro/outro.json`. Đã tách 25 câu tiếng Việt dài, rút gọn 8 câu; furigana đã bổ sung đủ. Bài 1 đã render một lần nhưng ánh xạ cảnh bị lệch, cần dựng lại.
- `lessons/biz-letter-ch1-bai2/`: kịch bản 88 câu → 106 cue sau tách, `make_visuals.py`, `visuals.json` (12 cảnh), `intro/outro.json`, `final.mp4` 532 s (QC video đạt). Cần dựng lại sau khi revamp.
- Đã tắt zoom/vòng tròn ở bảng và email. Kế hoạch revamp bố cục liệt kê và các lỗi còn lại: `lessons/REVAMP-chuong1-bo-cuc.md` (chờ người dùng xác nhận 5 quyết định).
- Kiểm: `lesson check` đạt (Bài 1: 0 cảnh báo; Bài 2: chỉ cảnh báo độ dài câu). Voice QC Whisper chưa đạt (17 câu nghi đọc sai), đã bỏ qua theo lựa chọn người dùng.

### 2026-11-24: soạn kịch bản Bài 2–4 Chương 1 sổ tay thương mại (chưa render, chờ render tuần tự)
- `lessons/biz-letter-ch1-bai2/`: Bài 2 "基本書式" (mẫu nội bộ/đối ngoại,頭語・時候・安否・感謝・末文・結語, 御中/様/貴社), 89 câu, 10 khoảng lặng, quiz 3 câu, ước lượng ~10 phút.
- `lessons/biz-letter-ch1-bai3/`: Bài 3 "封筒の書き方" (phong bì Nhật, Âu, bưu thiếp, 3 lỗi hay gặp, chấm 5 mục kiểm tra phong bì, công ty 御中 và cá nhân 様), 88 câu, 11 khoảng lặng, quiz 3 câu, ước lượng ~10 phút.
- `lessons/biz-letter-ch1-bai4/`: Bài 4 "ビジネス文書作成時の注意点" (簡潔, 正確/5W2H, tránh cách nói mơ hồ, kính ngữ cơ bản, sửa văn bản mẫu, luyện đúng/sai, viết một thông báo nội bộ), 88 câu, 14 khoảng lặng, quiz 3 câu, ước lượng ~10 phút.
- Cả hai đều có furigana và dịch Việt. Ước lượng chưa đo.

### 2026-11-24: soạn kịch bản video Chương 1 sổ tay thương mại (`biz-letter-ch1`, chưa render)
- `lessons/biz-letter-ch1/biz-letter-ch1.script.vi.txt`: Bài 1 (mục 1 "ビジネス文書とは") bản mở rộng 8 chặng, 82 câu thoại, có furigana, dịch Việt, 12 khoảng lặng, mini-game đoán nội bộ/đối ngoại, ví dụ email Hana trước/sau, 3 lỗi hay gặp và quiz 5 câu. Ước lượng ~9–10 phút (chưa đo). Nhân vật: Izumi, Fumi, Hana.
- Bản ngắn đã duyệt (52 câu): `biz-letter-ch1.script.bai1-ngan.vi.txt`. Bản đầy đủ Chương 1 (10 chặng, ~18 phút): `biz-letter-ch1.script.full.vi.txt`.
- Chưa làm: `visuals.json`, lồng tiếng textts, render. Chờ người dùng duyệt kịch bản.

### 2026-11-23: thêm giao diện `EmailScene` (`template: "email"` & `board.email`), tích hợp bộ ảnh nền `Office` mới, sửa lỗi tràn bảng / đè chữ Intro-Outro / hội thoại nhỏ, đồng bộ skill và render hoàn chỉnh video `biz-mail-ch4-1`
- `apps/intro/src/Intro.tsx`: đẩy khối tiêu đề lên `top: 64..76`, mở rộng `width: 960`, thêm `whiteSpace: "nowrap"` cho badge `subtitle` và `textWrap: "balance"` cho `title`/`Caption`, đặt `Caption` ở `bottom: 42` để tách biệt hoàn toàn với tiêu đề và nút Outro, không còn bị đè chữ hay rớt 1 chữ lẻ (`章`, `式`).
- `apps/intro/src/lesson/scenes.tsx`: giảm `Dialogue` `pageSize` từ `5` xuống `2` câu/trang kèm tăng cỡ chữ lên `48px` và avatar `108px` để hội thoại 2 người to rõ; tự động dạt thẻ từ vựng `danmaku` sang góc phải trên (`left: 1130, top: 56`) khi cảnh `vn` có bảng cao (`kaiwa`/`drills`/`email`/`rows`) để không đè lên bảng; thêm `textWrap: "balance"` và co cỡ chữ linh hoạt (`48px`/`43px`/`40px`) cho câu tiếng Việt ở hộp thoại VN để không rớt 1 từ lẻ xuống dòng.
- `apps/intro/src/lesson/types.ts`, `scenes.tsx`, `validate.ts`, `validate.test.ts`: thêm `EmailWindow`, `EmailScene` (`template: "email"`) và `board.email` / `board.rows` trong `VnScene`.
- `scripts/opencut_ptc.py`, `.claude/skills/soan-bai-video/SKILL.md`, `.claude/skills/ap-dung-skill-video/SKILL.md`: cập nhật `ensure_hook_and_broll()` chỉ đọc JSON khi `intro_path.suffix == ".json"`; đồng bộ quy tắc tọa độ `ink` không tràn bảng đen (`x: 0.09..0.24`, `size: 0.036..0.046`, text `<= 24` ký tự), phân trang `dialogue` 2 câu/trang, neo `danmaku` góc phải trên và giao diện `EmailScene` vào 2 skill dựng video.
- `lessons/biz-mail-ch4-1/`: căn chỉnh tọa độ & cỡ chữ `ink` (`line_cut`) nằm gọn 100% trong lòng bảng đen `#2b3a33`; tích hợp bộ 14 ảnh nền `Office` mới (`scenes/background/*office*.webp`), tổng hợp voice AivisSpeech (`engine_qc` 108/108 pass), render `biz-mail-ch4-1.intro.mp4`, `biz-mail-ch4-1.outro.mp4`, `biz-mail-ch4-1.thumb.png`, `biz-mail-ch4-1.description.txt` và trộn BGM + `--ink-events` (`chalk.wav`) + `--sfx-events` (`whoosh.wav`, `pop.wav`) ra `biz-mail-ch4-1.final.mp4` (`1920x1080 H.264, 786.1 s ~ 13m06s, -16.3 LUFS, peak -2.4 dBFS`, 5/5 video QC pass).
- Kiểm: `python -m unittest scripts/test_lesson_tools.py scripts/test_lesson_jobs.py` 36/36 pass; `bun test src/lesson` 29/29 pass; `bun scripts/lesson.ts check` đạt `ok (0 warnings)`; `python scripts/lesson_qc.py video lessons/biz-mail-ch4-1/biz-mail-ch4-1.final.mp4` đạt 5/5 `ok`.

### 2026-11-23: nâng cấp nhịp dựng chuyên nghiệp (Ease-Out transitions, Virtual Camera, Content Guardrail, Keyframe SFX & Hook preset)
- `apps/intro/src/lesson/theme.tsx`, `Lesson.tsx`, `Short.tsx`: thêm `EASE_OUT` (`cubic-bezier(0.16, 1, 0.3, 1)`) và `CameraDrift` (zoom/pan nhẹ cho cảnh tĩnh và nền Shorts), đổi chuyển cảnh `Lesson.tsx` từ `linearTiming` sang `springTiming` đầm tay hơn.
- `apps/intro/src/lesson/validate.ts`: bổ sung Content Guardrail cảnh báo khi `grammar.parts`, `compare.items`, `examples.items` hoặc `danmaku.meaning` quá dài.
- `scripts/lesson_audio.py`, `apps/intro/scripts/lesson.ts`, `scripts/lesson_jobs.py`: sinh thêm SFX `pop.wav` & `click.wav` (CC0), xuất `<name>.sfx-events.json` (`whoosh` chuyển cảnh, `pop` theo `accent`), và tự động trộn qua `--sfx-events` trong `lesson_audio.py mix`.
- `.claude/skills/soan-bai-video/SKILL.md`: bổ sung mục 6 hướng dẫn Hook 0–6s, nhịp visual 2–3.5s và nhắc khai thác `video/hooks/`, `video/broll/`, `line_cut`.
- `scripts/opencut_ptc.py`, `.claude/skills/ap-dung-skill-video/SKILL.md`: thêm `ensure_hook_and_broll()` tự điền `video_bg` (`hooks`) khi `.intro.json` trống và B-roll (`broll`) cho tối đa 2 cảnh `vn` trong `visuals.json`; tạo skill `ap-dung-skill-video` để gọi nhanh quy trình dựng video mới.
- Kiểm: `bun test src/lesson` 29/29 pass; `python -m unittest scripts/test_lesson_tools.py scripts/test_lesson_jobs.py` 36/36 pass; `python -m py_compile scripts/opencut_ptc.py` sạch; `python scripts/lesson_audio.py make` tạo đủ `pop.wav`, `click.wav`.

### 2026-11-23: giới hạn `maxHeight: 680` cho sprite VN trong `Short.tsx`
- `apps/intro/src/lesson/Short.tsx`: đổi `width: 900` sang `width: "auto", maxWidth: 900, maxHeight: 680` cho sprite cô Izumi ở cảnh `vn` để các bộ sprite dáng cao (`1432×2000`, như `izumi_teacher`, `izumi_casual`) không bị cắt đầu khi dựng Shorts 9:16.
- Kiểm: `bun test src/lesson/shorts.test.ts` 4/4 pass.

### 2026-11-23: hoàn thiện nối `--ink-events`, ẩn `scene.board` khi `vn` có `ink`, và thêm 2 preset
- `apps/intro/scripts/lesson.ts` & `scripts/lesson_jobs.py`: tự xuất `<name>.ink-events.json` sau `render`/`short` khi có `ink` bật `"sound": true`, và `lesson_jobs.py` tự truyền `--ink-events` vào `lesson_audio.py mix`.
- `apps/intro/src/lesson/Lesson.tsx` & `scenes.tsx`: truyền `hideBoard={hasInk}` vào `SceneView` để tự ẩn `scene.board` khi cảnh `vn` dùng `InkBlackboard`, tránh đè chữ.
- `.claude/skills/soan-bai-video/SKILL.md`: bổ sung preset **So sánh A vs B (TRY! N2)** và **Kanji lớn + nghĩa Việt (Minna N5)**.

### 2026-11-23: đổi thẻ từ vựng `danmaku` sang khung chữ nền trắng cố định hiện 3s
- `apps/intro/src/lesson/scenes.tsx`: thay hiệu ứng trôi ngang (gây mờ chữ) bằng khung chữ nền trắng đục `#ffffff` đứng cố định tại `left: 70, top: 540 + lane * 90`, pop nhẹ khi hiện và giữ rõ trong `3s` rồi ẩn đi.
- `.claude/skills/soan-bai-video/references/try-n2.md`: cập nhật quy chuẩn thẻ từ vựng cố định 3s thay cho danmaku trôi ngang.

### 2026-11-23: sửa lỗi hiển thị `る`/`arrow` (line_cut v0.4.1), khung bảng đen riêng cho Lesson & Shorts, và preset `soan-bai-video`
- `apps/intro/package.json` + junction `node_modules/line_cut`: nâng lên `line_cut` `v0.4.1` (từ `D:\AI\LINE_OPEN\line_cut`, sửa bug NaN của `opentype.js` và `GrainFilter` `userSpaceOnUse`); cập nhật import sang `line_cut`, `line_cut/core`, `line_cut/node` trong `Lesson.tsx`, `types.ts`, `validate.ts`, `scripts/lesson.ts`. (Lưu ý: tag `v0.4.1` ở `line_cut` chưa push lên GitHub, nên `node_modules/line_cut` đang nối local qua junction).
- `apps/intro/src/lesson/InkBlackboard.tsx`, `Lesson.tsx`, `Short.tsx`, `shorts.ts`, `scripts/lesson.ts`: tách `InkBlackboard` vẽ khung bảng đen `#2b3a33` viền gỗ riêng (16:9 tại `70,56,1120×680` để giữ nền và cô Izumi; 9:16 trong vùng an toàn `SHORT_BOARD_RECT` tránh trên 200 px, dưới 640 px, phải 200 px), ẩn thẻ HTML nền khi cảnh non-VN dùng `ink`.
- `.claude/skills/soan-bai-video/SKILL.md`: thêm mục hướng dẫn dùng `ink` kèm bảng preset tọa độ chuẩn (`0..1`), ví dụ mẫu cho Lesson 16:9 & Shorts 9:16, và hướng dẫn trộn tiếng phấn (`"sound": true` + `--ink-events`).
- `assets/audio/sfx/chalk.wav` & `scripts/lesson_audio.py`: tải và chuẩn hóa tiếng phấn viết bảng CC0 (`File:Chalkboard-writing.ogg`, Wikimedia Commons), thêm lệnh `ink-events` trong `apps/intro/scripts/lesson.ts` và cờ `--ink-events` trong `lesson_audio.py mix` để tự trộn tiếng phấn theo từng nét.
- Kiểm: `bun test` 38/38 pass; `bun scripts/lesson.ts check` sạch; đã render still kiểm chứng cả Lesson 16:9 và Short 9:16 (đủ `る`, `underline`, `circle`, `arrow`, `highlight`) và kiểm chứng trộn `chalk.wav` qua `lesson_audio.py mix --ink-events`.

### 2026-11-23: nối `line_cut` vào `apps/intro` và thêm `scripts/line_cut_ptc.py`
- Kết nối `line_cut` (đã sửa lỗi `NaN` của `opentype.js` và `GrainFilter`) vào `apps/intro`: mở rộng `Timing.ink` (`types.ts`), kiểm tra trong `validate.ts` & `lesson.ts check` (kèm kiểm glyph), chuẩn bị Node trong `buildProps` và render `InkOverlay` (`InkWrite`, `InkMark`, `InkKanji`, `InkDraw`) trong `scenes.tsx` / `Lesson.tsx`, cập nhật `prompt.ts` và `scripts/scene_spec.schema.json`.
- Thêm Python PTC wrapper [scripts/line_cut_ptc.py](scripts/line_cut_ptc.py) (chỉ dùng stdlib) và [scripts/test_line_cut_ptc.py](scripts/test_line_cut_ptc.py): cung cấp `LineCutClient` (`check`, `render`, `render_overlay`, `attach_inks_to_visuals`), builders (`write_ink`, `mark_ink`, `kanji_ink`, `draw_ink`, `build_scene`), `load_sound_events`/`shift_sound_events`, `probe_alpha` và CLI (`env|check|render|attach`).
- Kiểm tra: `tsc --noEmit` (trong `apps/intro`) sạch; `pytest` `test_line_cut_ptc.py` (4/4 pass) & `test_scene_spec.py` (6/6 pass); `lesson.ts preview` render thành công cảnh `grammar` và `vn` bảng đen có `食べる`, `arrow`, `食`.

### 2026-11-23: nối `InkKanji` và kiểm `underline`/`highlight` (R7)
- `scripts/lesson.ts`: `kanji` được `prepareKanji` (KanjiVG, Node) và đưa vào `segment.kanjis`; `Lesson.tsx` vẽ `InkKanji` trên bảng đen, có furigana.
- Kiểm still frame 240 (cảnh mẫu gồm underline, highlight, kanji 食 có furigana た): underline và highlight đủ nét; 食 đủ nét theo KanjiVG; た hiện đủ. Tsc sạch.
- Còn lại: lỗi る và mũi tên `arrow` chỉ hiện một phần (chưa sửa).

### 2026-11-23: nối `InkMark` vào cảnh Lesson (R7, một phần)
- `scripts/lesson.ts`: `mark` của mỗi cảnh đưa vào `segment.marks`; `src/lesson/Lesson.tsx` vẽ `InkMark` trên bảng đen (cảnh có `mark` cũng có bảng đen).
- Kiểm: `tsc --noEmit` sạch; still frame 240 của cảnh mẫu có `circle` và `arrow`: vòng tròn đầy đủ, đúng vị trí; mũi tên chỉ hiện một phần, cùng triệu chứng với ký tự る (nét vẽ bằng dash). Chưa sửa.
- Chưa kiểm trong OpenCut: `underline` và `highlight`.

### 2026-11-23: render `InkWrite` trong cảnh Lesson (R7, một phần)
- `scripts/lesson.ts` `buildProps`: với mỗi cảnh có `ink` kiểu `write`, tính layout glyph (Yomogi/Kaisei Decol) bằng Node và đưa vào props (`segment.inks`), vì nạp font cần `fs`.
- `src/lesson/Lesson.tsx`: trong Sequence của cảnh, vẽ `InkWrite` (thời điểm `cue` tính từ đầu cảnh). Cảnh có ink được phủ một bảng đen `#2b3a33` (phấn trắng không đọc được trên nền pastel của Lesson). Đây là quyết định thiết kế cần xác nhận.
- Kiểm: `tsc --noEmit` sạch; `bun test` 37 test pass; ảnh still ở frame 150 và 240 của cảnh mẫu `食べる` + `Xin chào` cho ra chữ đúng vị trí, có hạt phấn.
- **Lỗi chưa sửa:** trong `食べる`, ký tự `る` chỉ hiện một mảnh nhỏ ở frame 48 đến 240. Đã kiểm: glyph `る` vẽ đủ khi đứng riêng và khi tô (fill) thường; DOM của `InkWrite` ở frame 240 đúng (fill-opacity 1, dashoffset 0). Lỗi tái hiện trong Edge với đúng markup đó, và không hết khi bỏ từng thuộc tính (`pathLength`, dasharray, transform, stroke-width, linecap, opacity). Nguyên nhân nằm ở cách vẽ nét bằng dash + fill của line_cut, không phải Remotion.
- Thêm `overrides` (remotion 4.0.540, react 19.2.0) trong `apps/intro/package.json` để `line_cut` không kéo bản Remotion/React riêng. Không sửa được lỗi, nhưng nên giữ để tránh hai bản React trong một bundle.
- Chuyển `line_cut` sang tag `v0.4.0` (commit `7a4ff73`): `InkWrite` tô dần theo khung ký tự (clipPath) thay cho viền dash. Lỗi る vẫn còn trong render, nên đổi cách vẽ chưa giải quyết được vấn đề.
- Chưa làm: `InkMark` và `InkKanji` chưa nối; `preview` của lesson.ts không có tham số frame.

### 2026-11-23: nối line_cut (R7, một phần): dependency, trường `ink` trong `lesson check`
- `apps/intro/package.json`: thêm `line_cut` trỏ tới `git+ssh://git@github.com/miyagitaisuki/line_cut.git#v0.3.0` (tag `v0.3.0` của line_cut, commit `53a920b`). Dùng `git+ssh` vì bun không xác thực được tarball của repo private qua `github:`; máy khác cần SSH key có quyền repo.
- `bun.lock` cập nhật: `bun install` cài được (35 package).
- `apps/intro/src/lesson/validate.ts`: trường `ink` của mỗi cảnh (một object hoặc danh sách) được kiểm bằng `validateInk` của line_cut; thiếu glyph trong Yomogi/Kaisei Decol được báo lỗi.
- Kiểm: `src/lesson/validate.ink.test.ts` (4 test, toàn bộ `bun test src/lesson` 28 pass); `bun scripts/lesson.ts check` với ink hợp lệ → OK; ink sai toạ độ → lỗi `ink.x`; ký tự `𠮷` → lỗi thiếu glyph Yomogi.
- Chưa làm: render cảnh có `ink` trên bảng đen (Scene chưa vẽ `InkWrite`/`InkMark`); `scripts/lesson.ts` chạy bằng `node` không import được TS trong `node_modules` nên lệnh `check` cần `bun` (script `lesson` trong package.json vẫn là `node`).

### 2026-11-23: nối bộ chibi hội thoại Fumi & Hana từ IMEJI sang OpenCut
- `apps/intro/public/avatars/fumi` → Junction tới `D:\AI\IMEJI\assets\characters\fumi\chibi`
- `apps/intro/public/avatars/hana` → Junction tới `D:\AI\IMEJI\assets\characters\hana\chibi`
- **Cách dùng cho các phiên sau:**
  - Mỗi thư mục chứa `avatar.json` (`1024×1024` RGBA tách nền) và 4 pose: `neutral_smile.png`, `thinking.png`, `surprised.png`, `happy_cheer.png`.
  - Có thể dùng trực tiếp với `PoseAvatar` / `--mascot public/avatars/fumi` (hoặc `hana`) hoặc `staticFile("avatars/fumi/<pose>.png")` trong Remotion (`apps/intro/src/lesson/`).
  - Bộ avatar tròn cũ tại `apps/intro/public/avatars/chars/{fumi,hana}.png` vẫn được giữ nguyên để tương thích ngược với `scenes.tsx` và `Short.tsx`.
  - Khi cần sinh thêm pose mới, sinh qua **IMEJI** với preset `chibi_dialogue_v1` (bucket `izumi`), chép PNG vào `D:\AI\IMEJI\assets\characters\{fumi,hana}\chibi\` và cập nhật `avatar.json` — OpenCut sẽ tự nhận qua Junction.

### 2026-11-23: nâng cấp chuẩn TRY! N2 (Kaiwa 5–6 câu, Độc thoại 4–5 câu, Danmaku 3s, chibi Fumi/Hana đối xứng)
- `apps/intro/src/lesson/types.ts`, `validate.ts`, `scenes.tsx`:
  - Tạo Junction `apps/intro/public/avatars/chibi-dialogue` → `D:\AI\IMEJI\assets\illustrations\chibi_dialogue_v1` (4 biểu cảm tách nền cho Fumi và Hana); chỉnh `SpeakerAvatar` chế độ `sticker` nghiêng đối xứng (Fumi `+6deg` sang phải, Hana `-6deg` sang trái).
  - Thêm cửa sổ trượt 2 dòng cho `board.kaiwa` khi hội thoại/độc thoại dài 4–6 câu và thẻ từ vựng `danmaku` kiểu Niconico (ruby + nghĩa Việt, 3s) ở vùng trống dưới `board`.
- `.claude/skills/soan-bai-video/SKILL.md` & `references/try-n2.md`: lưu quy chuẩn soạn video TRY! N2 (3 tình huống/mẫu, tốc độ `1.0`, Danmaku 3s, chibi đối xứng).
- `lessons/try-n2-53-59/` (local, git-ignored): viết lại kịch bản 183 cues / 37 cảnh (`183/183` khớp furigana `qc.engine.ok`) và render hoàn chỉnh `try-n2-53-59.final.mp4` (1920×1080 H.264, 866,6 s, -16,1 LUFS, peak -2,6 dBFS, QC 5/5 ok). Chưa commit.

### 2026-11-23: nâng cấp workflow OpenCut + IMEJI (5-layer lip-sync, video Intro/Outro/B-roll, ducking mượt, tốc độ 1.0)
- `apps/intro/src/IzumiLayered.tsx`, `Intro.tsx`, `lesson/scenes.tsx`, `types.ts`, `scripts/lesson.ts`:
  - Tạo Junction `apps/intro/public/izumi-layers` → `D:\AI\IMEJI\assets\characters\izumi\layers` và `apps/intro/public/video` → `assets/video`.
  - Xây dựng `IzumiLayered` ghép 5-layer rig theo `slots.json` (`body`, `eyes` tự chớp mắt theo `blink_rule`, `eyebrows`, `mouth` nhép miệng theo `visemes` từ `AivisSpeech` và mora tiếng Nhật).
  - Hỗ trợ `video_bg` (`scenes/intro/*.mp4`, `scenes/outro/*.mp4`) trong `Intro.tsx` và B-roll `.mp4` (`video/broll/16x9/*.mp4`) trong `scenes.tsx`.
- `scripts/lesson_audio.py`, `scripts/opencut_ptc.py`, `.claude/skills/soan-bai-video/SKILL.md`:
  - Chỉnh mượt ducking mặc định (`music_db=-7.0`, `ratio=3.5`, `threshold=0.025`, `attack=120`, `release=1400`) để hết giật âm lượng.
  - Đặt tốc độ đọc mặc định `--speed 1.0` kèm khoảng nghỉ giữa các câu (`same_speaker_gap_ms: 1300`, `turn_gap_ms: 1800`), giữa các slide/chương (`[pause=4000..5000]`), và nhịp khai triển (`từ gốc → chờ 3s → câu hoàn chỉnh → chờ 2s`) trong `opencut_ptc.py` và `SKILL.md`.
- `lessons/minna-18/` (local, git-ignored): thống nhất 1 outfit `izumi-vn/izumi_casual/` (12 pose/biểu cảm), dùng ảnh tĩnh quán cà phê cho Mở bài/Hội thoại/Tổng kết, giữ video nền Intro/Outro, tốc độ `1.0`, khoảng nghỉ gấp đôi & khai triển 3s/2s (119 cues, `119/119` `qc.engine.ok`), mix BGM mượt; render lại `minna-18.final.mp4` (1920×1080 H.264, 605,7 s, -16,1 LUFS, peak -2,7 dBFS, QC 5/5 ok). Chưa commit.

### 2026-11-23: dựng hoàn chỉnh bài giảng Minna 18 trên asset mới & sửa lỗi Junction Remotion
- `apps/intro/scripts/bundle.ts`, `lesson.ts`, `render.ts`: thêm `bundleApp()` tạo `public/` bằng directory junction khi bundle Remotion trên Windows, tránh lỗi `EPERM` symlink với thư mục Junction (`izumi-vn/`, `scenes/`).
- `lessons/minna-18/` (local, git-ignored): soạn kịch bản `minna-18.script.vi.txt` (107 cues, 107/107 dòng khớp furigana `qc.engine.ok`), `minna-18.visuals.json` (dùng sprite `izumi-vn/izumi_casual/` & bối cảnh `scenes/background/`), `minna-18.intro.json`, `minna-18.outro.json`, `minna-18.description.txt`, `minna-18.thumb.png`, và render hoàn chỉnh `minna-18.final.mp4` (1920×1080 H.264, 552,6 s, -16,3 LUFS, peak -2,5 dBFS, mix BGM Lyria `--mood long`). Chưa commit.

### 2026-11-23: bộ sinh kho B-roll/Hook (Omni Flash) và kho BGM sạch bản quyền (Lyria 3.5)
- `tools/media_gen/catalog.json`, `tools/media_gen/gen_bgm.py`, `tools/media_gen/gen_broll.py`, `tools/media_gen/_common.py`:
  - Thêm bộ sinh tự động 6 track BGM theo mood bài học (`lyria-3.5` cho bài Long, `lyria-3-clip-preview` cho Shorts, không lời) vào `assets/audio/bgm/` và cập nhật `assets/audio/CREDITS.md`.
  - Thêm bộ sinh tự động Hook (4s) & B-roll (6s) qua Gemini Omni 1.2 Flash (`16:9` & `9:16`, tự động strip audio bằng `ffmpeg`) vào `assets/video/{hooks,broll}/{16x9,9x16}/` kèm `assets/video/CREDITS.md`.
  - Tách vào `tools/media_gen/` để giữ `scripts/` chỉ dùng thư viện chuẩn Python; tự động nạp `GEMINI_API_KEY` từ `.env` hoặc `../IMEJI/.env`.
- Dọn BGM cũ (`春日狂想-洛克王國BGM-SnapYT.App.mp3`) và nối kho mới vào pipeline:
  - `scripts/lesson_audio.py`: ưu tiên `lyria_*.mp3`, hỗ trợ `--mood` (`long`/`shorts`/tên mood) và xoay vòng ổn định theo tên video.
  - `scripts/lesson_jobs.py`: tự truyền `--mood shorts|long` khi `mix` không chỉ định `--bgm`; mở rộng `scan_assets()` liệt kê thêm `hooks`, `broll`, `bgm_lyria` và fallback đọc bối cảnh từ `../IMEJI/raw/google_flow/background`.
  - `scripts/opencut_scenes.py`: thêm `list_video_assets()` và `pick_video_asset()` cho `assets/video/{hooks,broll}/`.
  - Chuyển toàn bộ bối cảnh `apps/intro/public/backgrounds/` sang quản lý tập trung tại `D:\AI\IMEJI\raw\google_flow\background` (gỡ khỏi git OpenCut, giữ Junction + `.gitignore`).

### 2026-11-22: điều phối kế hoạch tuần (3-5-7 / 2-4-6), phân loại thư mục asset & nâng cấp Dashboard
- `scripts/youtube_quota.py` & `scripts/lesson_jobs.py`:
  - Thêm `next_schedule_slot` và preset `long` (Thứ 3-5-7) / `shorts` (Thứ 2-4-6 khung `8, 12, 16, 20, 23`) vào `choose_publish_at`.
  - Thêm `POST /weekly-plan` (chống tạo trùng tên, lưu lịch sử vào `lessons/_jobs/weekly_plans.json`, hỗ trợ `start_date`/`publish_date`), `GET /weekly-plans`, `POST /jobs/<id>/start`, `POST /jobs/publish-ready` (duyệt hàng loạt và tự rải upload theo quota).
  - Nối `--short` cho `opencut_ptc.py` & `lesson_qc.py video` khi `format == "shorts"` (bỏ thumbnail 16:9), thêm `GET /quota`, `GET/POST /config` (`resolve_youtube_client`), `GET /jobs/<id>/video` (stream MP4 hỗ trợ `Range`), và `GET /assets` (`scan_assets` tự quét thư mục con `izumi-vn/` & `backgrounds/` và đồng bộ block `ASSET_THEMES` trong `.claude/skills/soan-bai-video/SKILL.md`).
  - Cho phép `cancel()` hủy `planned` và `delete()` xóa cả `planned`/`done`/`failed`/`cancelled`.
- `scripts/lesson_dashboard.html`:
  - Thêm form **Kế hoạch Chủ nhật** (chọn tuần đã lưu, ngày Thứ 2 đầu tuần, ngày đăng từng bài, dropdown bộ Izumi & nền tự quét từ `/assets`, tự lưu nháp `localStorage`, khóa nút chống bấm đúp).
  - Thêm nút **Duyệt & Hẹn giờ bài đạt QC**, badge Quota YouTube trên header, cấu hình `OAuth`, khung xem trước `<video controls>`, nút xóa nhanh `×` trên từng dòng, và chống giật cuộn / giảm polling dư thừa.
- Phân loại thư mục asset theo chủ đề trong `apps/intro/public/izumi-vn/` (`Izumi_beach`, `Tradition`, `izumi_school`) và `apps/intro/public/backgrounds/` (`Beach`, `Hotel`, `School`, `Train`); cập nhật đường dẫn mặc định trong `apps/intro/scripts/lesson.ts`, `speak.ts`, `.claude/skills/soan-bai-video/SKILL.md` và `references/short-vn.md`.
- `scripts/test_publish_slots.py`: bổ sung unit tests cho lịch `3-5-7` / `2-4-6`, `submit_weekly_plan`, chống trùng tên, xóa `planned`, và `scan_assets` (**46/46 tests PASS**).

### 2026-11-22: cấu hình `vcs.defaultBranch: main` cho `moon ci`
- `.moon/workspace.yml`: thêm `vcs.manager: 'git'` và `vcs.defaultBranch: 'main'` để `moon ci` không tìm nhầm nhánh `master` khi chạy CI trên `main`.

### 2026-11-22: áp dụng 4 cải tiến phần mềm & workflow sau Minna 14
- `apps/intro/src/lesson/validate.ts` & `scenes.tsx`: cảnh báo sớm khi câu thoại VN dài (`text > 48` hoặc `vi > 82` ký tự) và tự co nhẹ cỡ chữ (`50→42px` tiếng Việt, `36→32px` tiếng Nhật) để khung chat không che cô Izumi.
- `scripts/opencut_ptc.py`: thêm `~/.proto/bin` và `~/.proto/shims` vào `tool_env()`, kiểm tra sẵn `/api/v1/health` của `textts` trước khi tổng hợp giọng, và retry tối đa 2 lần khi `check-audio` gặp lỗi race condition cache `.part.wav` (`WinError 2`).
- `.claude/skills/soan-bai-video/SKILL.md`: chuẩn hóa quy trình 2 bước (`--stage tts` + `--stage scenes` để chốt `qc.engine.ok` trước khi `--render`), kèm bước soạn `<ten>.description.txt` (không tạo thumbnail). Chưa commit.

### 2026-11-22: soạn description và tải lên YouTube video Minna 14 (unlisted)
- Thêm `lessons/minna-14/minna-14.description.txt` (local, git-ignored): lời chào cô Izumi, tóm tắt nội dung Bài 14 (3 nhóm động từ & Thể て, `〜てください`, `〜ています`, `〜ましょうか`), cách học, mục "Những việc không nên làm", và giấy phép (Sunflower CC BY 3.0, hiệu ứng CC0, mã MIT).
- Tải lên YouTube (`https://youtu.be/qNQJTe9-78c`, chế độ `unlisted`) kèm phụ đề `minna-14.vtt`, tự ghép 11 mốc chương từ `minna-14.markers.json` và thêm vào playlist `Minna no Nihongo N5`. Chưa commit.

### 2026-11-22: dựng video bài giảng Minna 14 (649,5 s / ~10 phút 49 giây)
- `lessons/minna-14/`: soạn `minna-14.script.vi.txt` (118 dòng thoại), `minna-14.visuals.json` (29 cảnh Visual Novel), `minna-14.intro.json`, `minna-14.outro.json` theo chuẩn bài 13 và tính cách hài hước của cô Izumi. Đã tách các câu thoại dài thành câu ngắn để khung chat VN gọn 1–2 dòng, không che nhân vật.
- Render hoàn chỉnh `minna-14.final.mp4` (1920×1080 H.264, 649,5 s, -16,5 LUFS, peak -1,7 dBFS), QC `117/118` dòng khớp furigana (còn dòng 36 engine đọc `て形` thành `てかたち`). Chưa commit.

### 2026-11-22: Short Minna 13 thêm hội thoại Fumi–Hana trong khung Visual Novel (56,4 s)
- `apps/intro/src/lesson/Short.tsx`: prop `vn` (thẻ Visual Novel dọc: nền trường học, sprite cô Izumi, hộp thoại dưới có avatar Fumi/Hana). Sửa lỗi hộp thoại không hiện: wrapper `Pop` có transform nên làm khối chứa tuyệt đối, phải lấp đầy khung.
- `apps/intro/scripts/lesson.ts`: `shortProps` cắt nhiều đoạn giọng (grammar + từng cảnh `vn`) rồi ghép bằng `concat`, thay vì một đoạn liền.
- `lessons/minna-13/minna-13.short.visuals.json`: thêm `vn` gồm cue 72 (cô Izumi dẫn) và cue 80–82 (はな/ふみ). Render `minna-13.short-34.mp4` (56,4 s), QC `--short` đạt 6/6. Chỉnh sau phản hồi: cô Izumi đặt nguyên thân phía trên hộp thoại (sprite rộng 1050 px, đáy nằm dưới hộp), hộp thoại ở đáy. Chỉnh tiếp: thẻ mở đầu (cue 34–36, cô Izumi) chạy từ giây 0; phần ngữ pháp bắt đầu từ cue 37; nền trường học không còn lớp Backdrop trắng phủ lên. Hạ khung thoại và cô Izumi sát mép dưới (khung `bottom: 120`, sprite `bottom: 396`), bỏ vùng an toàn dưới 330 px cho thẻ VN. Render `minna-13.short-34.mp4` (50,6 s), QC đạt 6/6. Đã commit `23a09fd3` (hướng dẫn `short-vn.md`).
- Thêm nhạc nền Sunflower cho Short: `minna-13.short-34.bgm.mp4` (`lesson_audio.py mix --bgm "Sakura Girl - Sunflower.mp3" --music-db -3 --duck-threshold 0.025`). Ducking đo được 20,1 dB. QC đạt 6/6 (-15,7 LUFS). Thêm tham số `--duck-ratio` và `--duck-threshold` vào `lesson_audio.py` và `measure_ducking.py`; mặc định giữ nguyên (ratio 18, threshold 0.014). Chưa commit. Chưa đăng: `publish_youtube.py` từ chối vì QC báo FAILED (17 mục HEARD_MISMATCH/PRON_MISMATCH của Whisper trên toàn bài; báo cáo `minna-13.short.qc-report.json`). Hai mục nằm trong đoạn Short: cue_034 và cue_081. Kiểm tra bằng `lesson_qc.py engine`: 101/102 dòng đọc đúng furigana; cue 34 và 81 đều đúng (dòng 55 chỉ lệch ký hiệu `＋` đọc thành プラス). Người dùng duyệt vượt cổng: thêm `--qc-override "lý do"` vào `publish_youtube.py` (ghi lý do vào `~/.opencut/qc_overrides.jsonl`). Đã đăng Short unlisted: https://youtu.be/2oW6VmAZfqk. Chưa commit thay đổi `publish_youtube.py`.
- Short mẫu 1 (`〜が欲しい`, 40,6 s) và mẫu 3 (`〜へ〜に行きます`, 39,5 s): ducking 20,2 dB và 20,0 dB. Danh sách 101/102 dòng engine xác nhận: `lessons/minna-13/minna-13.engine-verified.json` (dòng 55 không dùng). Vượt cổng QC theo duyệt của người dùng. Đặt lịch riêng tư: mẫu 1 đăng 16:00 UTC+7, mẫu 3 đăng 20:00 UTC+7 cùng ngày 2026-11-22. Video: https://youtu.be/YE7PeZrSlJM và https://youtu.be/W3v5x20Kxd8. Ghi 3200 đơn vị vào sổ hạn mức (còn 5200). Chưa commit.
- Phần ngữ pháp Short: nền là ảnh trường học (trường `background` của cảnh `grammar`) và các khung dùng kính lỏng (`GLASS` trong `Short.tsx`). Chỉnh theo phản hồi: kính đơn giản, nền trắng 10%, blur 16 px, viền mỏng. Sau đó đổi thành một lớp trắng 80% và blur 40 px phủ toàn khung hình, rồi chỉnh còn trắng 60% và blur 30 px, các khung chỉ còn viền và bóng. Đường dẫn ảnh đã chuyển sang `backgrounds/School/` và `izumi-vn/izumi_school/` theo cách bạn tổ chức lại thư mục `public/`. Chốt phương án này: lớp trắng 60%, blur 30 px, phủ toàn khung. Định dạng bắt buộc cho mọi Short ghi trong `short-vn.md`. Việc reorg `public/` (xóa ảnh cũ, thêm thư mục mới) chưa do lần này commit. Render lại ba Short (có nhạc Sunflower, QC đạt 6/6). Chưa commit.
- Đồng bộ với tổ chức asset mới (`izumi-vn/<bộ>/`, `backgrounds/<chủ đề>/`): các file visuals Short đã trỏ về `School/` và `izumi_school/`, đã kiểm tra render. Cập nhật `apps/intro/izumi-vn/script-prompt.md` sang đường dẫn `izumi_school/`. Chưa cập nhật các file `visuals.json` và `intro/outro.json` của bài dài (local, đường dẫn cũ) và `apps/intro/scenes/*.json` (đã commit). Chưa commit.
- Vùng tránh Shorts đo lại từ ảnh điện thoại: trên 200 px, dưới 640 px, phải 200 px (`shorts.ts`). Đặt lại khung thoại VN và sprite Izumi, cột ngữ pháp, footer; hướng dẫn trong `short-vn.md`. Render lại ba Short (`minna-13.short-34.bgm.mp4`, `…mau1.bgm.mp4`, `…mau3.bgm.mp4`), QC đạt 6/6. Video đã đăng vẫn là bản cũ; đăng bản mới cần duyệt. Chưa commit.
- Short mẫu 2 (`〜たい`, https://youtu.be/2oW6VmAZfqk) đã đổi từ unlisted sang riêng tư, hẹn đăng 08:00 UTC+7 ngày 2026-11-23 (`videos.update`, 50 đơn vị, còn 5150).

### 2026-11-22: tạo Short Minna 13 (Mẫu 2 `たいです`, 39,3 s, 1080×1920)
- `lessons/minna-13/minna-13.short.visuals.json` (local, git-ignored): cảnh ngữ pháp cue 34 + khai triển 4 động từ (cue 41–44). Tự chọn `short` không ra được ứng viên nào vì bài dùng cảnh `vn`, nên viết tay.
- `apps/intro/scripts/lesson.ts`: sửa lỗi ghép giọng cho Short. `project.audio` có intro/outro trước giọng chính, nên bản cũ lấy nhầm `minna-13.intro.mp4` và ffmpeg báo lỗi. Nay chọn clip dài nhất làm giọng.
- Render `lessons/minna-13/minna-13.short-34.mp4` (39,3 s, -15,5 LUFS, peak -1,2 dBFS), QC `--short` đạt 6/6. Chưa đăng, chưa commit.

### 2026-11-22: soạn description video Minna 13 (giới thiệu, việc không nên làm, giấy phép)
- Thêm `lessons/minna-13/minna-13.description.txt` (local, git-ignored): lời chào cô Izumi, giới thiệu dự án, cách học, mục "việc không nên làm", và giấy phép (nhạc Sunflower CC BY 3.0, hiệu ứng CC0, mã MIT). Không có dòng mốc thời gian: `publish_youtube.py --markers` tự ghép danh sách chương từ `minna-13.markers.json`. Chưa đăng. Chưa commit.

### 2026-11-22: gỡ bỏ asset và code cũ của Live2D (Cubism 3/4) và VRM 3D
- Xóa `Live2dAvatar.tsx`, `VrmAvatar.tsx`, `fetch-live2d-sample.ts`, `fetch-vrm-sample.ts`, `public/avatars/live2d-hiyori`, `public/avatars/vrm-sample`, `public/lib/live2dcubismcore.min.js`, và các scene mẫu `n4-teshimau-live2d.*`, `n4-teshimau-vrm.*`; gỡ nhánh `live2d`/`vrm` khỏi `Intro.tsx` và `types.ts`. Chưa commit.

### 2026-11-22: lưu chuẩn soạn bài Visual Novel & khung 9 bước マグロヘッド vào skill `soan-bai-video`
- Thêm `.claude/skills/soan-bai-video/references/maguro-framework.md` (khung 9 bước và kỹ thuật lời nói phong cách マグロヘッド).
- Cập nhật `.claude/skills/soan-bai-video/SKILL.md` với toàn bộ quy chuẩn đúc kết từ Minna 13 (Visual Novel Izumi, bỏ chibi cũ & Cubism, khung chat VN tiếng Việt trên/to/căn giữa, tên Izumi căn phải, `board.drills`, Kaiwa + bình luận dí dỏm, Góc văn hóa & Thử thách giao tiếp > 8 phút, không nhắc QBank ở outro, không lặp `ですです`, ducking ~22 dB, build release + `concurrency`). Chưa commit.

### 2026-11-22: thêm Góc văn hóa & Thử thách giao tiếp cuối bài (529,4 s / ~8 phút 49 giây)
- `lessons/minna-13/`: bổ sung phần Góc văn hóa (*Warikan* `別々にお願いします` và cách mời lịch sự `いかがですか`) cùng 2 câu hỏi giao tiếp mở có đồng hồ chờ 6s + bình luận dí dỏm của cô Izumi; sửa đường dẫn ảnh nền sang `classroom-window.jpg` và render hoàn chỉnh `minna-13.final.mp4` (1920×1080 H.264, 529,4 s, -16,8 LUFS, peak -2,1 dBFS). Chưa commit.

### 2026-11-22: sửa font bảng đen, căn giữa hộp thoại VN, tên cô Izumi căn phải, thêm khai triển & luyện đặt câu 5s
- `apps/intro/src/lesson/scenes.tsx`, `types.ts`:
  - Đổi font bảng đen sang `FONT` (`Be Vietnam Pro` + `Noto Sans CJK JP`) để hết lỗi dấu tiếng Việt.
  - Khung chat VN dưới: **căn giữa**, phóng to chữ (`50px` tiếng Việt, `36px` tiếng Nhật màu `#1e293b`), và đẩy bảng tên `いずみ先生` sang **căn phải** (`right: 36`) ngay dưới avatar cô.
  - Thêm `board.drills` (`mode: "attach"` gắn đuôi ngữ pháp động theo lời cô nói và `mode: "quiz"` đếm ngược 5s rồi bật đáp án).
- `lessons/minna-13/`: mở rộng `minna-13.script.vi.txt` & `minna-13.visuals.json` (92 cue) với phần khai triển từ + luyện đặt câu 5s + bình luận dí dỏm cho cả 3 mẫu ngữ pháp, thêm sticker `star`, và render hoàn chỉnh `minna-13.final.mp4` (1920×1080 H.264, 434,1 s, -16,8 LUFS). Chưa commit.

### 2026-11-22: tinh gọn kịch bản, bỏ QBank/analogy và căn phải chữ to hơn ở hộp thoại VN dưới
- `apps/intro/src/Intro.tsx`, `scripts/lesson_jobs.py`, `lessons/minna-13/minna-13.outro.json`: bỏ nhắc `QBank` ở phần Outro.
- `apps/intro/src/lesson/scenes.tsx`: phóng to chữ trong hộp thoại VN dưới (`48px` tiếng Việt ở trên, `34px` tiếng Nhật ở dưới) và căn phải (`textAlign: "right"`); các khung còn lại vẫn căn trái.
- `lessons/minna-13/`: bỏ 2 câu chào lặp ở đầu thân bài (vì Intro đã chào), bỏ analogy để giải thích trực diện ngắn gọn, và render mới `minna-13.final.mp4` (1920×1080 H.264, 314,2 s, -16,6 LUFS). Chưa commit.

### 2026-11-22: đồng bộ `beats` cho VN, bảng đen viết phấn, nền trường học, avatar Fumi/Hana và minh họa analogy
- `apps/intro/src/lesson/scenes.tsx`, `types.ts`, `validate.ts`:
  - `Vn` dùng `beats` thật thay cho chia đều thời gian, thêm thanh tiến trình đọc, crossfade mượt khi đổi sprite Izumi, đẩy Izumi sang phải (`right: -10`) và đặt bong bóng từ mới sang trái trên (kèm QC độ dài trong `validate.ts`).
  - Khung chat VN dưới cùng đảo thứ tự: tiếng Việt to ở trên, tiếng Nhật nhỏ hơn ở dưới (các khung trên/Dialogue/Practice vẫn ưu tiên tiếng Nhật).
  - Bảng giảng ngữ pháp hỗ trợ viết phấn chữ viết tay trực tiếp lên bảng đen (`backgrounds/chalkboard.webp`) + hình minh họa vector `AnalogyArt` (`basket`, `switch`, `bus`).
  - Cắt avatar tròn `fumi.png` và `hana.png` vào `apps/intro/public/avatars/chars/` và gắn vào `Dialogue` + `board.kaiwa`.
- `lessons/minna-13/`: sửa lỗi lặp `ですです`, gắn 9 ảnh nền trường học (`apps/intro/public/backgrounds/`) + các sprite mới trong `public/izumi-vn/`, và render hoàn chỉnh `minna-13.final.mp4` (1920×1080 H.264, 331,5 s, -16,7 LUFS). Chưa commit.

### 2026-11-22: chuyển bài giảng sang layout Visual Novel, highlight đỏ ngữ pháp, Kaiwa có phân tích và chỉnh ducking ~22 dB
- `apps/intro/src/lesson/theme.tsx`: `Jp` hỗ trợ `[[...]]` để highlight đỏ (`#dc2626`) các điểm ngữ pháp.
- `apps/intro/src/lesson/scenes.tsx`, `types.ts`, `practice.ts`: nâng cấp `Vn` thành layout Visual Novel toàn màn hình (Izumi VN đứng trên/sau mép hộp thoại dưới, hỗ trợ bong bóng thoại manga cho từ mới `bubble` và bảng `board` công thức/Kaiwa/analogy); `Dialogue` tự phân trang 5 dòng/trang để không mất câu thoại phía sau; `Practice` hỗ trợ `delay` để chờ đọc xong câu hỏi mới đếm ngược 5s.
- `scripts/lesson_audio.py`: chỉnh `music_db=-3.0` và `sidechaincompress` (`threshold=0.014:ratio=18`) để ducking đạt ~22,6 dB khi có giọng nói.
- `lessons/minna-13/`: bỏ mascot chibi cũ, viết lại `minna-13.script.vi.txt` & `minna-13.visuals.json` (từ mới bong bóng manga, Kaiwa 2 vai có ngữ cảnh + cô Izumi phân tích từng mẫu) và render mới `minna-13.final.mp4` (1920×1080 H.264, 330,2 s, -16,7 LUFS). Chưa commit.

### 2026-11-21: nâng cấp `Intro.tsx` theo IMEJI + Izumi VN và nối `intro`/`outro` vào `lesson_jobs.py`
- `apps/intro/src/Intro.tsx`, `types.ts`, `scripts/speak.ts`: dùng bảng màu `C` và font `SERIF`/`FONT` từ `lesson/theme.tsx`, tự co cỡ chữ `title`, tách bố cục `outro` (thẻ nhắc QBank), hỗ trợ sprite Visual Novel `izumi-vn/` (`scene.sprite` / `avatar: "izumi-vn"`), thêm fade-in/fade-out nối mượt với thân bài.
- `apps/intro/src/lesson/scenes.tsx`, `Lesson.tsx`, `scripts/lesson.ts`: đổi nền cảnh `Vn` sang `C.pinkSoft`/`C.sky` (bỏ màu sakura `#fff7fb`), thêm chuyển động `spring` cho hộp thoại và thẻ lựa chọn, ẩn `Captions` karaoke trong đoạn `vn` để tránh đè hộp thoại, sửa 5 lỗi thu hẹp kiểu `PracticeScene` và sửa đường dẫn `clip.path` tương đối trong `words()` của `lesson.ts`.
- `scripts/lesson_jobs.py`: nhận `intro` và `outro` (`"auto"`, object ghi đè, hoặc đường dẫn file) trong spec job; tự sinh và cache `<name>.intro.mp4` / `<name>.outro.mp4` với giọng Izumi (`1431611904`) + sprite `izumi-vn/`, rồi truyền `--intro`/`--outro` sang `opencut_ptc.py`.
- `lessons/minna-13/`: nâng cấp `minna-13.script.vi.txt` (đổi tên thành Izumi, thêm analogy cho 3 mẫu ngữ pháp), viết `minna-13.intro.json`, `minna-13.outro.json`, `minna-13.visuals.json` và render hoàn chỉnh `minna-13.final.mp4` (1920x1080 H.264, 330.4 s, -16.7 LUFS). Chưa commit.

### 2026-11-21: thêm concurrency cho Remotion và build release `opencut-cli`
- Đặt mặc định `concurrency` theo số luồng CPU (`Math.min(6, Math.max(2, Math.floor(cpus().length * 0.4)))`, có thể ghi đè qua `REMOTION_CONCURRENCY`) trong `apps/intro/scripts/lesson.ts` và `apps/intro/scripts/render.ts`. Chưa commit.
- Build bản release `target/release/opencut.exe`.

### 2026-11-21: dừng và dọn bản dựng Minna 13 (dở dang)
- Đã dừng mọi tiến trình `opencut` và `opencut_ptc.py` đang chạy.
- Xóa bản render lỗi `lessons/minna-13/minna-13.mp4` và `minna-13.final.mp4` (nền đen, không có cảnh). Xóa thư mục mascot tạm `apps/intro/public/avatars/izumi-vn` và bản xem trước `apps/intro/out/minna-13.vn-preview`.
- Giữ kịch bản `minna-13.script.vi.txt` (đã sửa số và `＋`), file visuals VN, nhạc Sunflower và các file log. Chưa commit.
- Bài Minna 13 chưa có video hoàn chỉnh. Việc dựng lại cần chọn mascot và visuals.

### 2026-11-21: dựng Minna 13 (bản nháp, chưa duyệt)
- Thêm `lessons/minna-13/minna-13.script.vi.txt` (có bản dịch). Sửa số và `＋` trong kịch bản thành chữ. Từ điển textts thêm 今日, 勉強, 場所, 目的. Dựng bằng `target/release/opencut.exe`; DLL thiếu là `openh264-2.6.0-win64.dll`, đã chép vào `target/release` và `target/debug`.
- Engine QC đạt 83/83. Video QC đạt (1920x1080, H.264, -16,4 LUFS, đỉnh -2,7 dBFS). Mix nhạc Sunflower: `minna-13.final.mp4`, 300,7 s.
- Pron QC (Whisper base) báo nhiều dòng lệch, ví dụ dòng 20, 46, 52, 72, 75, 78, 79. Whisper base hay nghe nhầm (xem G4), chưa xử lý. Chưa commit.

### 2026-11-21: thêm nhạc nền CC BY 3.0 (Sakura Girl)
- Thêm `Sunflower` và `Teddy Bear` (Sakura Girl, CC BY 3.0) vào `assets/audio/bgm/`; ghi công trong `CREDITS.md`. `lesson_audio.py` chọn file mp3 đầu tiên theo thứ tự tên, nên `Sunflower` sẽ được dùng mặc định. Chưa commit.

### 2026-11-21: thử cảnh visual novel cho Minna 13
- Thêm `lessons/minna-13/minna-13.vn.visuals.json` (19 cảnh `vn`, cue 0–72, phần còn lại là cảnh từ khóa mặc định). Đã kiểm `lesson.ts check` và xuất ảnh xem trước. Chưa render video. Chưa commit.
- Cài phụ thuộc `apps/intro` bằng `bun install` (đã thêm `~/.proto/shims` vào PATH).

### 2026-11-21: merge PR #36 (admin), tag v1.0-rc1, xóa bản final Minna 5 cũ
- PR #36 (dashboard hàng đợi dùng bàn phím) squash-merge bằng quyền admin (`0f1b88ca`). Tag `v1.0-rc1` trên `origin/main` đã push. PR #42 (Izumi) đã merge trước đó (`77302da5`).
- Xóa `lessons/minna-05/minna-05.final.mp4` (bản cũ, H.264 Constrained Baseline); bản trong `v2/`, `v3/` còn nguyên.

### 2026-11-21: visual novel Izumi, giao diện IMEJI, dashboard, hoàn tất bước 4–9 của ROADMAP
- Visual novel prototype và giọng Izumi cho vai giáo viên (#40); sprite biểu cảm E01–E10, cử chỉ G02–G11, trang phục O02–O03, bộ chibi 36 tư thế, ảnh sprite gốc (#37, #38).
- Giao diện IMEJI cho video: bảng màu và font; bỏ chủ đề sakura (`f014d8e2`, `44737e65`).
- Dashboard quản lý hàng đợi; đổi tên mascot thành Izumi (#34).
- Hoàn quota khi upload bị từ chối trước khi bắt đầu; hẹn giờ theo slot mỗi ngày (`POST /jobs/<id>/publish` nhận `slot`); cảnh báo kiểm tra kênh khi server dừng giữa lúc upload (#41).
- Test cho quy tắc và luồng duyệt homograph; ROADMAP bước 4: giữ Whisper cho timing từ, textts chỉ có mốc theo câu (#41).

### 2026-11-20: hạ tầng và pipeline bài giảng
- Headless: bỏ GUI, web và API; giữ `apps/api` làm stub (`d21989db`, `41d7ae7f`). Pin FFmpeg build 5 có `h264_mf` (`f2cd3679`, `d356565b`).
- Job server và phase-gate: token cho server, `opencut env` kiểm tra môi trường (#33).
- Homograph: fugashi làm bộ đọc thứ hai, gợi ý để người duyệt, đo ducking (#30, #32).
- Shorts safe zone; benchmark encoder (#28). Thumbnail nối vào job (#26).
- Pronunciation review trên dashboard (#31); launcher một file (#29); dashboard hàng đợi kiểu QBank (#27).
- Job store theo stage, cache theo hash, quota YouTube (#24); cache từng câu cho bước nghe lại (#25).
- Publish gate, circuit breaker, Shorts dọc với practice (#20, #22). Claude viết cảnh, SceneSpec và kiểm tra schema (#14, #26).
- CLI `render-batch` và tool MCP `render_batch` (#21); tool MCP cho job lesson.
- Lesson từ script: skill soạn bài, nhạc nền, QC, thumbnail, Shorts (#18); practice scene (#17); QC retry và Docker image (#19).
- Tooling: skill Remotion cho agent (#23).

### 2026-09-24 đến 2026-11-20: nền tảng
- Pipeline video bài giảng ban đầu: lõi FFmpeg, `project.json`, CLI và MCP, intro (`457db448`). Build FFmpeg với OpenH264, pin SHA256 binary Cisco (#3, #5).
- Script đăng YouTube: unlisted, chương, phụ đề, playlist (#2).
- PTC: QBank → textts → OpenCut; thêm phụ đề tiếng Việt, giữ marker với `--intro` (#6, #7).
- Intro và cảnh: avatar sakura, VRM và Live2D, mascot chibi với cảm xúc (#4, #9); cảnh lesson theo cue phụ đề (#10); chuyển cảnh và phụ đề từng từ bằng Whisper (#11); sticker Lottie (#12); cảnh ảnh (#13).
- Sửa cảnh từ khóa không cắt câu (#16); `publish_youtube` không che module `http` (#15).

## License

[MIT](LICENSE)
