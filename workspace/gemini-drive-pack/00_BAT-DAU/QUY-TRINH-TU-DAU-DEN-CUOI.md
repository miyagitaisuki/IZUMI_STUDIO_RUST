# Quy trình một bài, từ đầu đến cuối (Nagi (Gemini App) làm tiền render → Izumi render & QC)

**Phân vai:**
- **Nagi (Gemini App)** đảm nhiệm toàn bộ vai **Director** và **Coder**: soạn trọn bộ file tiền render (`project.yaml`, `y-tuong.md`, `storyboard.json`, `<ten>.script.vi.txt`, `visuals.toml`, `custom_scenes/*.tsx`, `doi-chieu.md` / `description.txt`), lưu vào `05_BAI-MOI/<ten>/` và đặt `handoff.json` sang `READY_FOR_GATE`.
- **Izumi (Antigravity, máy Windows)** chỉ làm: kéo bài về → chạy gate, sinh tài sản/TTS, render (`izumi pipeline build`), QC → **upload backup video lên Drive `youtube` (`izumi sync backup apps/opencut/lessons/<ten>`)** → sau khi backup xong mới xác nhận đăng YouTube / Facebook.
- **Thầy** duyệt ý tưởng/kịch bản (nếu muốn) và duyệt đăng video.

Tên bài khớp `lessons/<ten>/`: `try-n2-66-70` · `minna-21` · `biz-mail-ch5-1`.

## Chọn model trên Nagi (Gemini App)
| Việc | Model |
| :-- | :-- |
| `project.yaml`, `y-tuong.md`, sửa lỗi gate nhỏ, `doi-chieu.md`, tiêu đề/mô tả | **Hydrogen** |
| `storyboard.json` + `<ten>.script.vi.txt` (viết mới) | **Carbon** |
| `visuals.toml` + `custom_scenes/*.tsx` (viết mới) | **Neon** |

## Cài đặt một lần
- [ ] Tạo 2 Skill trong Nagi (Gemini App): `director` (từ thư mục `skills/director/`) và `coder` (từ `skills/coder/`), kèm thư mục `references/` của mỗi skill.
- [ ] Gắn Knowledge cho Skill (hoặc đính file vào chat):
  - `director`: `01_QUY-TAC/` + `02_MAU-DIRECTOR/`.
  - `coder`: `01_QUY-TAC/` + `03_MAU-CODER/`. (**Không** cho Coder thấy `y-tuong.md`, `doi-chieu.md`, `_CHI-DIRECTOR/`.)

## Giai đoạn 1 — Nagi (Gemini App) soạn trọn bộ tiền render
1. **Thầy chuẩn bị nguồn:** thả PDF/ảnh giáo trình vào `04_NGUON-GIAO-TRINH/<khoá>/` (hoặc đính thẳng vào chat).
2. **Chat 1 — Director (`director`):**
   - Đính nguồn giáo trình (+ `01_QUY-TAC/assets.md` và bài mẫu cùng khoá nếu Skill chưa gắn sẵn).
   - Bắt đầu với **Hydrogen** (hoặc **Carbon** luôn nếu làm 1 mạch): *"Làm bài `<ten>`, khoá `<Try N2|Thương mại|Minna>`. Viết `project.yaml` và `y-tuong.md` trước để thầy duyệt."* (Hoặc bảo viết luôn `storyboard.json` + `<ten>.script.vi.txt`.)
   - Khi viết `storyboard.json` + `<ten>.script.vi.txt`, chuyển model sang **Carbon**.
   - Lưu `project.yaml`, `y-tuong.md`, `storyboard.json`, `<ten>.script.vi.txt` vào `05_BAI-MOI/<Ten_Sach>/<ten>/` (ví dụ `05_BAI-MOI/TRY-N2/<ten>/`; hỗ trợ cả cấu trúc phẳng `05_BAI-MOI/<ten>/`).
3. **Chat 2 (hội thoại MỚI) — Coder (`coder`, chọn model Neon):**
   - Đính **chỉ 3 file**: `project.yaml`, `storyboard.json`, `<ten>.script.vi.txt` (cùng `CATALOG.md` / `VISUALS-TOML-MAU.md` / mẫu `03_MAU-CODER` nếu Skill chưa gắn).
   - Yêu cầu: *"Viết trọn bộ `visuals.toml` và `custom_scenes/*.tsx` cho bài `<ten>`."*
   - Lưu `visuals.toml` và `custom_scenes/` vào `05_BAI-MOI/<Ten_Sach>/<ten>/`.
4. *(Tuỳ chọn hậu kỳ luôn hoặc làm sau)*: quay lại Chat 1 (Hydrogen) viết `doi-chieu.md` + `<ten>.description.txt` (tiêu đề, mô tả, chia chương, Short).

## Giai đoạn 2 — Izumi kéo về, chạy Gate, Render & Check QC
5. **Khóa trạng thái `handoff.json` trên `05_BAI-MOI/[<Ten_Sach>/]<ten>/handoff.json`:**
   - Nagi (Gemini App) hoàn tất file tiền render → đặt `"status": "READY_FOR_GATE"`, `"local_fix_rounds": 0`.
   - Izumi tải thư mục bài về `apps/opencut/lessons/<ten>/` (`gdrive readonly ls` / `download`), sửa `status` thành `"IN_LOCAL_BUILD"` trong `handoff.json` rồi đẩy lại bằng `gdrive mutate update <fileId> handoff.json`.
6. **Izumi tự chạy trên Windows (tắt `imeji_v2` trước khi render — đã bỏ Aoi/Ollama theo Q5):**
   - Khi cần `assets2b` thì bật `izumi hub up` cùng `imeji_v2`; chạy `izumi gate` / `izumi pipeline assets2b` và `izumi pipeline build` (đã gồm TTS, cảnh, render, mix, QC).
   - Tự sửa tại chỗ (`tsc`, `DomAudit`, đồng âm `kana_cer`) **tối đa 2 vòng** (`local_fix_rounds <= 2`, tự ghi vào `handoff.json`) và **bắt buộc đẩy file đã sửa lên Drive** (`gdrive mutate update <fileId> <file>`) trước khi đổi trạng thái.
   - Quá 2 vòng vẫn fail → tải `loi-gate.md` lên thư mục bài, đặt `"status": "NEEDS_CLOUD_FIX"`. Đạt hết → `izumi sync backup apps/opencut/lessons/<ten>` (cần biến `GDRIVE_ACCESS_TOKEN`) để upload backup lên Drive `youtube`, rồi đặt `"status": "DONE"`.
7. **Izumi báo kết quả QC + link backup Drive** cho thầy duyệt trước khi xác nhận đăng YouTube / Facebook.

## Bảng giao việc nhanh
| Việc | Ai |
| :-- | :-- |
| Đưa giáo trình, duyệt ý tưởng/kịch bản (nếu cần), duyệt đăng | Thầy |
| Ra trọn bộ tiền render (`project.yaml`, `y-tuong`, `storyboard`, `script.vi`, `visuals.toml`, `description`) | Nagi (Gemini App) (Director + Coder) |
| Kéo file về, chạy gate, sinh giọng/ảnh, render, kiểm ảnh & QC | Izumi |
