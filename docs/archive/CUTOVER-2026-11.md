# Chuyển hẳn OpenCut + IMEJI sang izumi-studio

> **Trạng thái: đã chạy bước 0 đến 6 ngày 2026-11-25** (kết quả ở mục "Đã làm" cuối file). Còn bước 7 (sau một tuần).

Sổ tay từng bước (P3). Sau khi làm xong, dây chuyền hằng ngày chạy từ `D:\AI\izumi-studio`; `D:\AI\OPENCUT` và
`D:\AI\IMEJI` đóng băng. textts, line_cut và QBank chưa chuyển (textts vẫn chạy từ `D:\AI\ttts\textts`).

Mọi lệnh `izumi` chạy trong `D:\AI\izumi-studio\hub` (`izumi.cmd ...`). Lệnh ghi đè hay dời đều có bản `--dry-run`
hoặc mặc định chỉ báo cáo: chạy bản xem trước rồi mới chạy thật.

## 0. Điều kiện trước (đã gặp ngày 2026-11-25)

| Kiểm | Cách kiểm | Ghi chú |
|---|---|---|
| Không còn sửa dở ở repo cũ | `git -C D:\AI\OPENCUT status`, `git -C D:\AI\IMEJI status` | Lúc khảo sát: OPENCUT sửa `scripts/imeji_v2.py`; IMEJI sửa 3 file v2 (`schemas.py`, `audio_dsp.py`, `utils_local.py`). Người đang sửa commit xong trước. |
| `origin/main` của OpenCut đã vào nhánh làm việc | `git -C D:\AI\OPENCUT log --oneline HEAD..origin/main` | Lúc khảo sát còn 2 commit (`696bad9b`, `eab38f50`). |
| Tắt mọi dịch vụ chạy từ repo cũ | `netstat -ano` các cổng 8000, 8001, 8002, 8700, 8765, 8790 | Lúc khảo sát: hub cũ `LINE_OPEN\hub\hub.py serve` (8700), `OPENCUT\OpenCutLessons.exe` (8790), `IMEJI\dist\imeji.exe` (8001), uvicorn IMEJI v2 (8002), textts (8000), QBank (8765). Không có job đang render hay đăng. |
| Không có tác vụ nền trỏ vào repo cũ | Task Scheduler; `scripts/install_background_service.ps1` của OpenCut | Lúc khảo sát: không có. |

## 1. Nhập lần cuối và đóng băng

```powershell
cd D:\AI\izumi-studio
python tools\import_repos.py opencut imeji
```

Rồi trong `tools/import_repos.py` bỏ `opencut`, `imeji` khỏi `REPOS` (ghi commit đóng băng của mỗi repo, như đã làm với
`izumi`), sửa `CLAUDE.md` mục 4: `apps/opencut/` và `services/imeji/` thôi là thư mục đồng bộ.

## 2. Dời dữ liệu lúc chạy (khoảng 40 GB, cùng ổ D: nên gần như tức thì)

```powershell
hub\izumi.cmd data seed --from D:/AI --all --move --dry-run   # xem trước
hub\izumi.cmd data seed --from D:/AI --all --move
```

Gồm: `lessons/` (22 GB), model IMEJI (18 GB), `imeji.db`, `.env`, `tools/sd_cpp`, `tools/acestep_cpp`, ảnh IMEJI,
`workspace/` (DB lesson_jobs), `cache/`, `.cache/{whisper,style_clones,youtube}`, video OpenCut. File khác nhau thì bản ở
repo cũ thắng (đang chạy nên mới hơn); bản ở đích giữ thành `*.izumi-old`. Không dời: `.venv-audio` (venv không dời được,
tạo lại ở bước 4), `dist/` và `OpenCutLessons.exe` (bản build, Izumi chạy bằng Python), `target/` (build Rust).

## 3. Sửa đường dẫn tuyệt đối trong lessons

```powershell
hub\izumi.cmd lessons relocate --old D:\AI\OPENCUT --new D:\AI\izumi-studio\apps\opencut            # xem trước: 68 chỗ, 33 file
hub\izumi.cmd lessons relocate --old D:\AI\OPENCUT --new D:\AI\izumi-studio\apps\opencut --apply    # bản gốc vào lessons\..\.izumi-relocate-backup
```

Code không phải sửa: OpenCut đọc `IMEJI_ROOT`, `IMEJI_BASE_DIR`, `IMEJI_BG_DIR`, `IMEJI_EXE`, `TEXTTS_OUTPUT_DIR` và
`*_URL`; Izumi cấp theo bố cục gộp cho mọi dịch vụ nó bật (`hub\izumi.cmd env` để dùng ngoài Izumi).

## 4. Thư viện và môi trường

```powershell
bun install                                   # gốc repo (P1)
python -m pip install -e services\imeji       # trỏ gói imeji sang repo gộp
cd services\imeji; .\deploy\setup_windows_rx6600.ps1   # tạo lại .venv-audio cho IMEJI v2
```

`hub\izumi.json`: `{"layout": "mono", "repos": {"textts": "D:/AI/ttts/textts"}}` (textts chưa chuyển).
`hub\izumi.cmd mcp-config --write --force` để `.mcp.json` trỏ đúng.

## 5. Bỏ 4 thư mục ảnh trùng trong git của OpenCut

`apps/opencut/apps/intro/public/{scenes, avatars/chibi-dialogue, avatars/fumi, avatars/hana}`: 174 file giống từng byte
với `services/imeji/assets/...` (đã kiểm). `git rm -r` 4 thư mục, thêm chúng vào `.gitignore` (mục junction), rồi
`hub\izumi.cmd link` tạo junction thay thế.

## 6. Kiểm

```powershell
hub\izumi.cmd doctor         # 0 lỗi
hub\izumi.cmd contracts      # 0 lệch
hub\izumi.cmd up             # textts, imeji + imeji_v2 (một nhóm), qbank, lesson_jobs
```

Chạy thử một bài từ đầu đến cuối (`lesson check`, `lesson preview`, render Short), so với bản đã render từ OPENCUT cũ.
Dashboard: `http://127.0.0.1:8700` (Izumi; hub cũ `LINE_OPEN\hub` thôi dùng).

## 7. Sau một tuần chạy ổn

- Đổi tên `D:\AI\OPENCUT` → `D:\AI\_frozen\OPENCUT`, `D:\AI\IMEJI` → `D:\AI\_frozen\IMEJI` (chưa xóa).
- Archive repo `Opencut`, `imeji`, `imeji_izumi` trên GitHub (người dùng tự làm).
- Gộp các `ptc_client` (phiên refactor riêng). Việc dọn địa chỉ/đường dẫn ghi cứng đã làm 2026-11-28 (xem README gốc).
- Dọn `lessons/`: `hub\izumi.cmd lessons report`, rồi `lessons archive --to <ổ khác> --apply` (khoảng 12 GB file trung
  gian; khôi phục bằng `lessons restore <bài> --to <kho> --apply`).

## Quay lui

Trước bước 7, repo cũ còn nguyên code. Dữ liệu đã dời thì dời ngược bằng tay (cùng ổ, đổi tên thư mục); JSON trong
lessons lấy lại từ `.izumi-relocate-backup`.

## Đã làm (2026-11-25)

| Bước | Kết quả |
|---|---|
| 0 | Commit phần đang dở: IMEJI `eb8eb2f` (3 file v2), OPENCUT `32aa81ff` (`imeji_v2.py`). Merge `origin/main` (#2) vào `feat/architecture-audit`: `f52981b1` (xung đột `test_lesson_jobs.py`, `README.md`: giữ cả hai phía; 61/61 test). Không có job đang chạy (16 xong, 5 lỗi, 29 chờ quota). Tắt hub cũ (8700) và `OpenCutLessons.exe` (8790); textts, IMEJI, IMEJI v2 đã tắt sẵn; QBank (bản OneDrive) và AivisSpeech để chạy. |
| 1 | Nhập lần cuối; cây `apps/opencut` khớp OPENCUT `f52981b1` trừ dòng `line_cut: workspace:*`; `services/imeji` khớp IMEJI `eb8eb2f` trừ ảnh đã lọc. Bỏ `opencut`, `imeji` khỏi `import_repos.py`. |
| 2 | `data seed --all --move`: dời models (18 GB), lessons (22 GB), `.env`, `tools/sd_cpp`, `tools/acestep_cpp`, `workspace/` (DB lesson_jobs), `cache/`, `.cache/whisper`, `.cache/style_clones`, 127 file ảnh/âm thanh v2 mới; 3 file `metadata/` (DB, log của v2) lấy bản repo cũ, bản trước giữ `.izumi-old`. Bỏ qua file git đang theo dõi. 10 phút 40 giây. |
| 3 | `lessons relocate --db`: 241 chỗ (68 trong 34 file JSON, 173 trong bảng `jobs`); còn lại 0; `integrity_check` ok. Bản gốc ở `apps/opencut/.izumi-relocate-backup`. |
| 4 | `.venv-audio` dời nguyên sang `services/imeji` (chạy được, torch 2.4.1). Không chạy `pip install -e` (Izumi chạy imeji theo thư mục làm việc). `hub/izumi.json`: `layout: mono`, textts trỏ `D:/AI/ttts/textts`, QBank bản OneDrive như Izumi cũ, kho lưu trữ lessons `D:/AI/_archive/lessons`. `apps/opencut/.mcp.json` trỏ `services/imeji`. |
| 5 | `git rm` 4 thư mục trùng (174 file); `.gitignore`; `izumi link` tạo 4 junction thay thế. |
| 6 | `izumi up`: aivis, qbank (đang chạy), textts, imeji, imeji_v2, lesson_jobs đều xanh. `GET /jobs/summary`: 50 job như trước, spec trỏ `D:\AI\izumi-studio`. `doctor`: 0 lỗi; `contracts`: 15 khớp, 0 lệch. `lesson check` + `lesson preview` bài `biz-letter-ch1-bai2` từ repo gộp: 13/13 ảnh giống từng byte với app OPENCUT cũ. |

**textts (2026-11-25, sau đó):** repo cũ đóng băng ở `c456fe6`; dời `.venv`, `cache/` sang `services/textts/`;
`izumi.json` thôi trỏ `D:/AI/ttts/textts`; health ok. Bước 7 thêm: đổi tên `D:\AI\ttts\textts` vào `_frozen`,
archive repo GitHub textts.

Còn lại ở `D:\AI\OPENCUT` và `D:\AI\IMEJI`: code (đóng băng), `node_modules`, `target/`, `dist/`, `OpenCutLessons.exe`, và các
file giống hệt đã có ở repo gộp (không xóa). Đổi tên thư mục và archive GitHub ở bước 7.
