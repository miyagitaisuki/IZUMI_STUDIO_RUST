# Rào Chắn TSX, Ranh Giới Remotion & 5 Luật Motion Định Lượng (`coder`)

## 1. Ranh Giới Dùng Remotion (`remotion-best-practices`)
- Khi viết `custom_scenes/*.tsx`, chỉ áp dụng các quy tắc **markup, timing, sequencing, layout, typography, images, effects** của Remotion.
- **CẤM TUYỆT ĐỐI** sinh lệnh hoặc hướng dẫn chạy `npx remotion render`, `remotion bundle`, `remotion studio`, hay cài thêm package trong thư mục con — toàn bộ preview và render đi duy nhất qua `izumi pipeline build`.

## 2. Rào Chắn Kỹ Thuật & An Toàn AST (`izumi gate coder`)
- **Whitelist import:** Chỉ import từ `react`, `remotion`, `@remotion/*`, `custom-kit` (và `./sketch-kit` nếu repo bật). **0 unused import (`TS6133`)**.
- **Furigana bắt buộc:** Mọi chuỗi tiếng Nhật có `{furigana}` phải render qua `<RubyText />` từ `custom-kit`.
- **Blacklist tuyệt đối:** Cấm `fs`, `node:*`, `path`, `child_process`, `os`, `http`, `https`, `net`, `fetch(`, `eval(`, `new Function`, `require(`, `dangerouslySetInnerHTML`, `Math.random(`, `setTimeout(`, `setInterval(`, `requestAnimationFrame(`.
- **Responsive 16:9 & 9:16:** Bắt buộc dùng `useVideoConfig()`, thêm `minWidth: 0, overflowWrap: "break-word"` cho mọi cột flex-row, chừa vùng an toàn phụ đề (`caption_safe = true`) và UI Shorts 9:16 (15% đáy, 12% đỉnh, 15% mép phải).
- **Audit & tương phản:** Gắn `data-audit-role="primary-text"` / `"character"`, tương phản WCAG `>= 4.5:1` (chữ lớn `>= 3:1`), cỡ chữ `>= 28px` (1080p), lấy màu từ `DESIGN.md` / `custom-kit` (không hardcode màu lệch nhận diện kênh).

## 3. 5 Luật Motion Định Lượng (Chống "AI Slop")
1. **Cấm `linear` interpolation trần cho UI/card:** Dùng `spring()` hoặc easing mượt (`Easing.out(Easing.exp)` / cubic-bezier có độ giảm tốc tự nhiên), luôn khóa `extrapolateLeft: "clamp", extrapolateRight: "clamp"`.
2. **Vào cảnh 3 thuộc tính (`fade + rise + scale`):** Tránh fade-in `opacity` đơn độc — kết hợp dịch chuyển nhẹ (`translateY` 12–24px) và scale nhẹ (`0.96 -> 1`) để có chiều sâu.
3. **Lệch nhịp có chủ đích (Staggered Choreography):** Các thẻ/dòng/mục liên tiếp phải vào lệch nhau **3–6 frame** thay vì bật lên cùng một frame.
4. **Không dán ảnh tĩnh phẳng:** Ảnh AI hoặc nền tĩnh trong `custom_scene` áp dụng Ken Burns nhẹ (zoom/pan tinh tế ~3–6% theo thời lượng cảnh) kèm lớp nền/vignette đồng bộ tông màu `DESIGN.md` (trừ cảnh shadowing gắn `allow_static = true`).
5. **Nhịp neo theo `useCurrentFrame()` + `fps`:** Mọi mốc chuyển động phải tính từ `frame` và `fps` (từ `useVideoConfig()`), không đặt số frame cứng bỏ qua `fps` và không dùng timer trình duyệt.

## 4. 4-Test Gate Thuần Rust (chạy thật tại máy, từ `apps/opencut`)
1. `izumi gate director <lesson_dir>`
2. `izumi gate coder <lesson_dir>` (`izumi gate approve-tsx <lesson_dir> --yes` chỉ sau khi thầy đã duyệt TSX)
3. `bunx tsc --noEmit` trong `apps/intro` trên toàn bộ `custom_scenes/*.tsx`
4. `izumi pipeline build <lesson_dir> --visuals toml --stage preview` (bước `vislib_toml` chạy `izumi-vislib::visuals_toml`, kèm DOM audit)

Thứ tự chạy thực tế: 1 → 2 → 3 → 4 (test 4 chỉ chạy khi 1–3 xanh). Trước test 4 tắt `llama-server`/Ollama và `imeji_v2` (16 GB RAM).
