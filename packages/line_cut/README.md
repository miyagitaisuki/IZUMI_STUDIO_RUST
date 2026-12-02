# line_cut

> Repo phụ trợ cho [OpenCut IMEJI](https://github.com/miyagitaisuki/OpenCut_IMEJI): tạo nét vẽ tay (chữ Nhật + chữ Việt, font Yomogi) trên video bài giảng.

> **Phiên làm việc (người hoặc AI) đọc file này trước khi bắt đầu.** Quy tắc bắt buộc:
> 1. **Trước khi làm:** ghi việc định làm vào mục [Việc đang làm](#việc-đang-làm) của README này, rồi mới bắt đầu.
> 2. **Sau khi đóng tác vụ:** ghi kết quả vào mục [Lịch sử thay đổi](#lịch-sử-thay-đổi) (ngày, nội dung, PR hoặc commit), xóa mục tương ứng khỏi Việc đang làm.

- **R7 (nối OpenCut), còn lại:** `InkWrite`, `InkMark` (underline, circle, highlight, arrow) và `InkKanji` đã nối và sửa xong lỗi hiển thị cục bộ trong `line_cut` (bug `NaN` từ `opentype.js` `toPathData(2)` và vùng cắt `GrainFilter` `objectBoundingBox`); chờ cập nhật bản mới sang `OpenCut_IMEJI`.

## Chạy thử

```bash
npm install
npm test              # vitest
npm run typecheck     # tsc
npm run demo:layout   # sinh preview/demo-layout.json (bố cục chữ Yomogi)
npm run demo:still    # render frame cuối của cảnh demo ra out/demo.png (cần Chromium)

# CLI (cần Chromium: --chrome PATH hoặc biến môi trường LINE_CUT_CHROME)
npx tsx src/cli.ts check examples/lesson.scene.json
npx tsx src/cli.ts render examples/lesson.scene.json --out out/ --chrome /path/to/chrome
# -> out/lesson.scene.webm (VP9 alpha), .mov (ProRes 4444 alpha), .png (khung cuối)
# -> out/lesson.scene.events.json: mốc thời gian các nét có "sound": true (để OpenCut trộn tiếng viết)
```

Cảnh JSON: `{format: "landscape"|"shorts", fps?, seconds, inks: [...]}`; `inks` theo schema `ink` (write, mark, kanji, draw). Đường dẫn `svg` của `draw` tính tương đối với file cảnh.

## Kế hoạch (Bản chốt, 2026-11-23)

### Phạm vi
- **Làm:**
  - Viết chữ từng nét (`write`).
  - Nét đánh dấu: gạch chân, khoanh, mũi tên, highlight (`mark`).
  - Kanji/kana đúng thứ tự nét (`kanji`).
  - Vẽ dần hình SVG (`draw`).
  - CLI xuất video alpha và ảnh PNG.
- **KHÔNG làm:** GUI/editor, tách đường tâm (centerline), tiếng phấn (SFX).

### Kiến trúc
- Lõi TypeScript gồm các component Remotion: `InkWrite`, `InkMark`, `InkKanji`, `InkDraw`.
- CLI (`src/cli.ts`, chạy bằng tsx) bọc lõi: `line-cut check|render`, xuất `.webm`/`.mov` có kênh alpha, `.png` frame cuối và `.events.json`.
- OpenCut lấy repo này qua git dependency `github:miyagitaisuki/line_cut#<tag>` trong `apps/intro/package.json`.
- Khai báo bằng trường mới `ink` trong mỗi cảnh của `visuals.json`: `{type, text|target|svg|furigana, cue, style, sound}`. `lesson check` (OpenCut) kiểm tra trường này.
- Kỹ thuật nét (lai hai cách):
  - Kanji/kana: dữ liệu KanjiVG (CC BY-SA 3.0) trong `data/kanjivg/`, kèm ghi công.
  - Chữ Việt/Latin: đường viền glyph Yomogi (OFL). Chữ Nhật (kana, kanji): Kaisei Decol (OFL), vì Yomogi và các font tròn đậm đã thử không có đủ tiếng Việt hoặc dễ đọc hơn.
- Đồng bộ: nét bắt đầu và kết thúc theo beats giọng textts.
- Phong cách: rung nhẹ (jitter) và độ dày nét thay đổi; seed cố định để render lặp lại y hệt. Có preset phấn trắng và phấn vàng.

### Ngữ cảnh dùng
- Bảng đen ngữ pháp.
- Khung Visual Novel và bảng kaiwa.
- Shorts 9:16, tránh vùng UI: trên 200 px, dưới 640 px, phải 200 px.
- Thumbnail PNG.

### Trường hợp biên
- KanjiVG không có ký tự: chuyển sang quét mask và in cảnh báo.
- Font Yomogi thiếu glyph: `lesson check` báo lỗi trước khi render.
- Furigana hiện dần (fade) sau khi Kanji viết xong nét cuối.

### Lộ trình
- **P1** (`write` + `mark`, schema `ink`): xong trong repo này. Còn: nối vào OpenCut (R7).
- **P2** (`kanji` đúng thứ tự nét): xong. Dữ liệu KanjiVG: N5, N4, N3, N2 và jōyō 2136 chữ.
- **P3** (`draw` SVG, CLI xuất video alpha và PNG): xong.

### Tiêu chí nghiệm thu
- **R1:** Repo có README (kèm mục Lịch sử thay đổi), LICENSE MIT, và NOTICES ghi công Yomogi (OFL) và KanjiVG (CC BY-SA).
- **R2:** Yomogi có đủ 134 ký tự tiếng Việt có dấu (kiểm bằng test tự động) và đủ kana, Kanji N5–N4.
- **R3:** `InkWrite` viết được chữ Việt có dấu và chữ Nhật; frame cuối khớp ảnh render chữ tĩnh, sai khác dưới ngưỡng. (Đạt, IoU 0.933 ≥ 0.9; kiểm bằng `scripts/verify-r3.ts`, không chạy trong CI.)
- **R4:** `InkMark` có đủ underline, circle, arrow, highlight và bám đúng vị trí `target`.
- **R5:** Cùng seed, hai lần render cho frame giống hệt nhau.
- **R6:** Thời điểm nét lệch không quá 1 frame so với mốc cue trong beats.
- **R7** (chưa xong, ở repo OpenCut_IMEJI):
  - OpenCut cài line_cut qua git tag (chưa có tag `v0.1.0`).
  - Cảnh có `ink` render được trên bảng đen (chưa làm).
  - `lesson check` validate trường `ink` và báo lỗi khi thiếu glyph (đã làm cục bộ, chưa push).
- **R8:** `InkKanji` vẽ đúng thứ tự và số nét theo KanjiVG; ký tự không có dữ liệu thì chuyển sang mask và có cảnh báo.
- **R9:** Furigana hiện dần sau nét cuối của Kanji.
- **R10:** `InkDraw` vẽ dần được path từ file SVG.
- **R11:** `line-cut render` xuất `.webm`/`.mov` có kênh alpha (ffprobe xác nhận) và `.png`.
- **R12:** Bản Shorts 9:16 không đè vào vùng tránh UI.
- **R13:** Có test (vitest) và CI (đạt, workflow `.github/workflows/ci.yml`). Ghi Lịch sử thay đổi vào README của cả hai repo.
- **R14:** Không commit hay push khi người dùng chưa yêu cầu.

## Lịch sử thay đổi

Ghi theo ngày, từ mới đến cũ.

### 2026-11-23: tách entrypoint (`core`, `node`), build `dist/` và PTC wrapper bên OpenCut
- Tách 3 entrypoint trong `package.json`: `.` (`src/index.ts`, browser-safe), `./core` (`src/core.ts`, pure JS không kéo `remotion`), `./node` (`src/node.ts`, Node helpers), chuyển `react`/`react-dom`/`remotion` sang `peerDependencies`, thêm `npm run build` (`esbuild` ra `dist/`) để `node` chạy trực tiếp không cần `tsx`.
- Cập nhật `src/ink/kanji-node.ts` hỗ trợ đường dẫn `data/kanjivg/` khi chạy từ `dist/`.
- Phía `OpenCut_IMEJI` đã nối hoàn chỉnh `apps/intro` và thêm `scripts/line_cut_ptc.py` (PTC wrapper + CLI `env|check|render|attach`).

### 2026-11-23: sửa triệt để lỗi `る` / `べ` mất nét và `GrainFilter` cắt nét mảnh (ccbca5f)
- **Nguyên nhân lỗi `る` trong `食べる`:** `opentype.js@2.0.0` (`Path.prototype.toPathData(2)`) có bug trong `decimalRoundingCache`, biến một số toạ độ như `570` thành `NaN` (`QNaN ...`), khiến trình duyệt dừng parse `<path d="...">` ngay tại điểm đó.
- **Khắc phục:** Tự format `PathCommand[]` sang chuỗi SVG `d` trong `src/ink/font.ts` (`commandsToPathData`), thêm regression test trong `test/font.test.ts`.
- **Khắc phục `GrainFilter`:** Đổi sang `filterUnits="userSpaceOnUse"` phủ toàn khung `(width, height)` trong `src/components/Grain.tsx` và dùng `useId()` cho `filterId` ở `InkMark`, `InkKanji`, `InkDraw`, `InkWrite` để không cắt nét mảnh (`underline`/`arrow` khi dùng `chalk`) và không trùng ID.
- Kiểm tra: `npm run typecheck` sạch, `npm test` 56/56 pass, render Remotion kiểm chứng thực tế `食べる` và `arrow` hiện đầy đủ (chưa commit/push theo R14).

### 2026-11-23: đổi cách vẽ `InkWrite` sang tô dần theo khung ký tự (v0.4.0)
- Cách cũ (viền bằng `stroke-dasharray` + fill) làm ký tự `る` trong `食べる` chỉ hiện một mảnh khi render trong Remotion, dù DOM đúng; đã bỏ.
- Cách mới: mỗi ký tự được lộ từ trái sang phải trong khung của chính nó (`clipPath`), theo thứ tự ký tự. Frame cuối vẫn là ruột chữ đầy đủ.
- Đánh đổi: mất hiệu ứng viết theo từng nét. Chưa kiểm R3 bằng ảnh (`scripts/verify-r3.ts` cần Chromium); 55 test pass, typecheck sạch.
- **Chưa sửa được lỗi る:** render còn lại ảnh y như trước (る chỉ hiện một mảnh ở frame 240 của cảnh mẫu trong OpenCut). Đổi cách vẽ không giải quyết; nguyên nhân còn chưa rõ, nằm ở bước render `InkWrite` trong Remotion.
- Tag `v0.4.0` (commit đổi cách vẽ). OpenCut chuyển sang tag này.

### 2026-11-23: tạo tag `v0.3.0` và nối OpenCut (R7, một phần)
- Tag `v0.3.0` trỏ tới commit `53a920b` (HEAD `main`), đã push lên GitHub. OpenCut_IMEJI `apps/intro` cài line_cut qua `git+ssh` tới tag này và `lesson check` kiểm trường `ink` (chi tiết ở README OpenCut).
- Chưa làm: render cảnh có `ink` trong OpenCut.

### 2026-11-23: R3 — frame cuối InkWrite khớp chữ tĩnh (commit 8d3f9ca, PR #3)
- Kiểm bằng `scripts/verify-r3.ts`: render frame cuối của `examples/r3.scene.json` bằng Remotion; so với chữ tĩnh (SVG `<text>` đặt đúng baseline, cùng font Yomogi và Kaisei Decol) bằng IoU của mặt nạ alpha. Ngưỡng 0.9.
- Lần đầu IoU 0.69: viền nét dày vẽ tràn ra ngoài mép glyph. Sửa: viền mờ dần khi ruột chữ được tô, nên frame cuối chỉ còn ruột chữ. Sau sửa IoU 0.938, đạt.
- Chạy: `PLAYWRIGHT_MODULE=/path/playwright/index.js npx tsx scripts/verify-r3.ts --chrome PATH`. Không chạy trong CI (cần Chromium và Playwright).
- Giới hạn: kiểm bằng dụng cụ `pen`. Dụng cụ `chalk` có hạt nên sẽ lệch khỏi chữ tĩnh (có chủ đích).

### 2026-11-23: đổi font chữ Nhật sang Kaisei Decol (commit 461eda9, PR #3)
- Chữ Nhật (kana, kanji) dùng Kaisei Decol (SIL OFL 1.1) thay Hachi Maru Pop, vì Hachi quá cách điệu. Chữ Việt vẫn dùng Yomogi.
- Cập nhật loader (`font-node.ts`), test (55 pass), script R3 (IoU 0.933 ≥ 0.9), NOTICES, `licenses/OFL-KaiseiDecol.txt`. Gỡ `@fontsource/hachi-maru-pop`.
- Cảnh thử hai dòng đã render lại với font mới.

### 2026-11-23: cờ `sound` và events.json cho OpenCut (commit 461eda9, PR #3)
- Mọi ink có trường `sound` (boolean, mặc định false). line_cut không tạo âm thanh (README: tiếng phấn vẫn thuộc OpenCut).
- `render` luôn ghi `<base>.events.json`: fps, kích thước khung, và danh sách nét có `sound: true` (`index`, `type`, `tool`, `startSec`, `durationSec`).
- Test 55 pass; đã kiểm bằng CLI thật trên `examples/lesson.scene.json`.
- Chưa làm: OpenCut đọc events.json và trộn file âm thanh (cần quyền push/PR ở repo OpenCut).

### 2026-11-23: bộ jōyō 2136 chữ trong data/kanjivg (commit d3ddf20, PR #3)
- Danh sách jōyō lấy từ gói npm `joyo-kanji` (dựa trên x0213): 2136 ký tự, không trùng, đều có file KanjiVG. Đã chép 1431 file mới (tổng 2236 file, 8.9MB).
- `list-joyo.txt` và test kiểm 2136 chữ đều có nét.
- Chưa làm: kiểm danh sách này với danh sách chính thức của Bộ Văn hóa (không có nguồn offline); chưa kiểm furigana/glyph cho toàn bộ bộ.

### 2026-11-23: bổ sung kanji N3 và N2 vào data/kanjivg (commit d3ddf20, PR #3)
- Thêm 150 kanji N3 và 198 kanji N2 từ KanjiVG (tổng 804 file, 3.2MB). Danh sách soạn tay, chưa đối chiếu chính thức; danh sách N2 có thể chứa ký tự ngoài N2.
- `list-n3.txt`, `list-n2.txt` và test kiểm mọi ký tự có nét.

### 2026-11-23: P2 bổ sung kanji N4 (R2, R8) (commit ee163a2, PR #3)
- Chép 315 kanji N4 từ KanjiVG vào `data/kanjivg/` (tổng 452 file, 1.9MB). Danh sách N4 soạn tay, không đối chiếu được danh sách chính thức offline; test kiểm mọi ký tự có nét.
- `data/kanjivg/list-n5.txt`, `list-n4.txt`, `README.md` ghi danh sách và nguồn.
- Test: 48 pass.

### 2026-11-23: P3 `draw`, CLI render, vùng UI Shorts (R10, R11, R12) (commit 41032f9, PR #3)
- `InkDraw` (R10): vẽ dần path của file SVG theo thứ tự; cảnh mẫu `examples/arrow.svg`.
- CLI `line-cut check|render` (`src/cli.ts`, chạy bằng tsx): kiểm tra và render cảnh JSON ra webm (VP9), mov (ProRes 4444) và png, đều có alpha (R11). Đã kiểm bằng ffprobe và ffmpeg: webm có `ALPHA_MODE=1` và decoder libvpx-vp9 thấy ~2 triệu px trong suốt; mov là `yuva444p12le` (Remotion chọn 12 bit, không phải 10 bit yêu cầu); png có alpha. Khung cảnh mẫu 6 giây, mov 180 frame.
- Vùng tránh UI Shorts (R12): trên 200px, dưới 640px, phải 200px; `format: "shorts"` (1080×1920) báo lỗi nếu ink vào vùng này.
- Test 46 pass; typecheck sạch.
- Chưa làm: CI không chạy render (cần Chromium); so khớp pixel R3 chưa làm; CLI chạy bằng tsx, chưa đóng gói bun như kế hoạch.

### 2026-11-23: P2 `kanji` (R8, R9) (commit e24f42e, PR #3)
- `InkKanji`: vẽ nét theo thứ tự `sN` của KanjiVG, mỗi nét một khoảng thời gian (mặc định 0.35 giây/nét). Ký tự không có dữ liệu: dùng mask glyph và ghi cảnh báo.
- Furigana (Kaisei Decol) hiện dần 0.5 giây sau nét cuối.
- Schema `kanji`: đúng một ký tự, `furigana` tùy chọn. Dụng cụ `style.tool` áp dụng cho nét kanji.
- Dữ liệu: 228 file KanjiVG trong `data/kanjivg/` (kanji N5 và kana cơ bản), ghi công CC BY-SA 3.0 ở NOTICES.md.
- Test 37 pass; demo: `out/kanji-f130.png` (nét đang vẽ) và `out/kanji-f269.png` (xong, furigana hiện).
- Chưa làm: dữ liệu KanjiVG cho kanji N4 (R2 yêu cầu N5–N4); R8 mới đạt cho N5 và kana.

### 2026-11-23: CI (R13) (commit e24f42e, PR #3)
- Thêm `.github/workflows/ci.yml`: Node 22, `npm ci`, `npm run typecheck`, `npm test`. Đã chạy đủ các bước đó ở local (typecheck sạch, 28 test pass); chưa chạy được trên GitHub Actions.
- Thêm quy tắc 5 vào CLAUDE.md: sau khi xong việc phải nêu việc còn lại và hướng đề xuất, rồi chờ xác nhận.

### 2026-11-23: thêm dụng cụ vẽ `style.tool` (chalk, marker, pen) (commit cc87b67, PR #3)
- `chalk` (mặc định): nét có hạt phấn (bộ lọc feTurbulence, seed cố định). `marker`: nét dày gấp 2.2 lần, bán trong suốt. `pen`: nét mảnh, rõ.
- Schema kiểm giá trị `tool`; preset dụng cụ ở `src/ink/tools.ts`; test 28 pass; demo cập nhật (phấn/marker/bút bi).
- Remotion không tự chọn dụng cụ; việc chọn do trường `tool` trong `visuals.json` quyết định.

### 2026-11-23: P1 trong repo này (write + mark, schema ink), commit c198e58, PR #3 (đã merge)
- Thêm lõi TypeScript: `src/ink/` (schema `ink` + validate, timing cue→frame, RNG có seed, bố cục chữ Yomogi, hình học nét mark) và component Remotion `InkWrite`, `InkMark`.
- Font Yomogi qua `@fontsource/yomogi` (OFL 1.1); ghi công ở `NOTICES.md`, bản quyền ở `licenses/OFL-Yomogi.txt`. LICENSE MIT.
- Kiểm thử (vitest, 24 test): R2 (đủ 134 ký tự Việt có dấu, kana chuẩn), R5 (seed lặp lại), R6 (lệch ≤ 0.5 frame), R4 (hình học underline/circle/arrow/highlight), schema.
- Render thử bằng Remotion + Chromium có sẵn (`npm run demo:still`): chữ Việt + Nhật viết dần, underline/circle/arrow/highlight bám target. Xem `out/demo.png` (không commit).
- Chưa làm (ngoài phạm vi repo này hoặc để sau): R7 (nối OpenCut, `lesson check`) vì nằm ở repo OpenCut_IMEJI; CLI `line-cut render` và CI thuộc P3; so khớp pixel R3 với ảnh chữ tĩnh chưa làm.
- Đã commit và mở draft PR theo yêu cầu người dùng; chưa merge.

### 2026-11-23: chốt kế hoạch và quy tắc ghi README
- Chốt kế hoạch line_cut qua /plan-care (phạm vi, kiến trúc, lộ trình P1→P3, tiêu chí R1–R14), gộp vào README thay cho `PLAN.md`.
- Thêm quy tắc: ghi vào README trước khi làm và sau khi đóng tác vụ; thêm `CLAUDE.md`. Commit, tạo PR và merge vào `main` theo yêu cầu người dùng.

## Demo nét đơn "Xin chào" (đã merge từ PR #1)

- `scripts/font_strokes.py`: sinh JSON nét từ font nét đơn `fonts/EMSAllure.svg` (chỉ thư viện chuẩn Python).
- `src/StrokeText.tsx`, `src/StrokeDemo.tsx`, `src/Root.tsx`: component và composition demo. Entry studio/render: `src/demo/index.ts`.
- Hạn chế: font EMS chỉ ghép được dấu huyền và sắc. Chữ Việt đầy đủ dùng Yomogi (xem phần trên).
- Giấy phép: `fonts/EMSAllure.svg` là SIL OFL (Sheldon B. Michaels; chuyển SVG bởi Windell H. Oskay).
