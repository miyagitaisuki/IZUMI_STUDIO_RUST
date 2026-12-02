# Thông báo import bộ sprite Izumi mới vào OpenCut

Bộ sprite mới cho nhân vật **Izumi** (`O01`, chuẩn `1024 × 700` RGBA, nền trong suốt, cắt tại `y = 700`, đầu căn chuẩn theo anchor `7.png`) đã sẵn sàng tại:

- **Thư mục nguồn:** `D:\AI\2dlive\apps\intro\izumi-vn\assets\sprites\`
- **Manifest:** `D:\AI\2dlive\apps\intro\izumi-vn\assets\sprites\manifest.json`

## Danh sách asset mới / đã sửa (tổng 19 sprite)

### 1. Sửa lại (thay thế bản cũ)
- `O01_E09_G01.png` — *thinking* (đã sửa đúng blazer navy + cổ sơ mi trắng, mắt nhìn lên trên)
- `O01_E10_G01.png` — *wink* (đã sửa đúng tỉ lệ & căn giữa khớp bộ)

### 2. Bộ biểu cảm cơ bản (G01 — hands at sides)
- `O01_E01_G01.png` (*neutral*), `O01_E02_G01.png` (*smile ω*), `O01_E03_G01.png` (*happy*), `O01_E04_G01.png` (*angry*), `O01_E05_G01.png` (*sad*), `O01_E06_G01.png` (*shy*), `O01_E07_G01.png` (*surprised*), `O01_E08_G01.png` (*worried*), `O01_E09_G01.png` (*thinking*), `O01_E10_G01.png` (*wink*)

### 3. Bộ cử chỉ tay đa dạng mới (G02–G11 theo `sprite-generation.md`)
- `O01_E04_G02.png` — *angry + arms crossed* (khoanh tay)
- `O01_E03_G03.png` — *happy + wave* (vẫy tay chào)
- `O01_E02_G04.png` — *smile + hug book* (ôm sách đỏ)
- `O01_E02_G06.png` — *smile + point up* (chỉ ngón trỏ lên / lưu ý)
- `O01_E02_G07.png` — *smile + point side* (chỉ tay sang bên / giới thiệu)
- `O01_E03_G08.png` — *happy + thumbs up* (giơ ngón cái)
- `O01_E06_G09.png` — *shy + hand on chest* (tay đặt lên tim)
- `O01_E08_G10.png` — *worried + shrug* (nhún vai mở tay)
- `O01_E03_G11.png` — *happy + clap* (vỗ tay)

## Lệnh import nhanh vào OpenCut (PowerShell)

```powershell
Copy-Item "D:\AI\2dlive\apps\intro\izumi-vn\assets\sprites\*.png" "D:\AI\OPENCUT\apps\intro\izumi-vn\assets\sprites\" -Force
Copy-Item "D:\AI\2dlive\apps\intro\izumi-vn\assets\sprites\manifest.json" "D:\AI\OPENCUT\apps\intro\izumi-vn\assets\sprites\" -Force
Copy-Item "D:\AI\2dlive\apps\intro\izumi-vn\assets\sprites\*.png" "D:\AI\OPENCUT\apps\intro\public\izumi-vn\" -Force
```
