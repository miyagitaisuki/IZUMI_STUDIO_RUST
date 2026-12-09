# Cài Izumi Studio & OpenCut trên Windows 11

Tóm tắt từ lần cài thật trên Windows 11. Chạy lệnh trong PowerShell, trừ chỗ ghi "bash".

## 1. Công cụ cần cài

| Công cụ | Cách cài | Ghi chú |
| --- | --- | --- |
| Visual Studio 2022 Build Tools | Chọn "Desktop development with C++" | Trình biên dịch cho Rust |
| LLVM | `winget install LLVM.LLVM` | `ffmpeg-sys-next` cần `libclang` |
| Rust `1.98.1` | `rustup-init.exe` (tự nhận `rust-toolchain.toml`) | Đừng cài Rust bằng `proto` (bị lỗi) |
| proto | <https://moonrepo.dev/proto> | Cài `moon` và `Bun`: chạy `proto install` ở gốc repo |
| Python 3.12+ & `uv` | `winget install astral-sh.uv` | Dùng cho dịch vụ HTTP (`services/textts`, `services/imeji`), `whisper_sidecar.py` và script phụ |
| AivisSpeech | <https://aivis-project.com> | Giọng đọc tiếng Nhật, cổng `10101` |

Biến môi trường (đặt một lần):

```powershell
setx LIBCLANG_PATH "C:\Program Files\LLVM\bin"
```

`PATH` cần có `%USERPROFILE%\.proto\shims` và `%USERPROFILE%\.cargo\bin`.

## 2. FFmpeg (có H.264) & Dependencies workspace

Chạy từ gốc repo:

```powershell
bun install --frozen-lockfile
moon run media:setup
```

`moon run media:setup` tải FFmpeg dựng sẵn và nhị phân OpenH264 của Cisco vào `apps/opencut/.cache/media/`.

## 3. Dựng binary Rust (`izumi.exe` & `opencut.exe`)

Chạy từ gốc repo:

```powershell
# Binary chính cho toàn bộ dây chuyền (bắt buộc --features native-render để ghép MP4 trong tiến trình)
cargo build --release -p izumi-cli --features native-render

# Binary opencut (import-textts / mascot / render)
cargo build --release -p opencut-cli
```

`cargo test` không dựng lại `target\release\izumi.exe`; sau khi sửa mã Rust cần `cargo build --release` lại. Kiểm tra nhanh môi trường bằng `.\target\release\izumi.exe doctor`.

## 4. Intro / Outro (Remotion)

```powershell
cd apps\opencut\apps\intro
bun run speak scenes\n4-teshimau.json
bun run render scenes\n4-teshimau.props.json
```

Sửa `avatar.json` thì phải chạy lại `speak` trước `render`. Khi sửa file JSON trong PowerShell, không dùng `Set-Content -Encoding utf8` (thêm BOM làm lỗi đọc file).

## 5. Dựng bài giảng & QBank thuần Rust

Đảm bảo `AivisSpeech` (`:10101`) và `textts` (`:8000`) đang chạy (hoặc bật qua `.\start-izumi.cmd` / `izumi hub start`):

```powershell
# Bài giảng tiêu chuẩn (preview -> chấm điểm Critic -> full render)
izumi pipeline build apps\opencut\lessons\<ten> --stage preview
izumi gate score apps\opencut\lessons\<ten>
izumi pipeline build apps\opencut\lessons\<ten> --stage all

# Bài QBank (theo mã câu hỏi hoặc chương)
izumi pipeline qbank --out apps\opencut\lessons\qbank-<id> --question <id>
```

Hoặc thao tác cấp thấp với `opencut`:

```powershell
opencut import-textts bai.mp3 --script bai.txt -o bai.project.json
opencut mascot bai.project.json --avatar apps\opencut\apps\intro\public\avatars\chibi
opencut render bai.project.json --burn-subtitles
```
