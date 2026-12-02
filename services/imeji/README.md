# imeji — Kho Tài Sản Hình Ảnh Dùng Chung

> **"Sinh 1 lần – Dùng mọi nơi – Không lố credit"**

Hệ thống sinh, hậu kỳ, kiểm định chất lượng và phân phối tài sản hình ảnh dùng chung cho **OpenCut**, **Web App**, **Game** và **QBank**.

## Cấu trúc thư mục

```text
imeji/
├── imeji/                  # Lõi Python (generator, postprocess, cache, budget, server, mcp_server)
├── styles/                 # Cấu hình style preset có phiên bản (YAML)
├── assets/                 # Kho ảnh đã chuẩn hóa (commit lên Git)
│   ├── characters/izumi/   # refs/, outfits/, layers/
│   ├── scenes/             # intro/, outro/, background/ (Google Flow)
│   └── illustrations/      # Ảnh minh họa từ vựng, ngữ pháp, bối cảnh N5–N1
├── raw/                    # (.gitignore) Ảnh gốc PSD, sheet chưa cắt, ảnh lỗi (raw/rejected/)
└── tests/                  # Kiểm thử tự động
```

## Kết nối OpenCut (Windows Directory Junction)

```cmd
mklink /J "D:\AI\OPENCUT\apps\intro\public\izumi-vn" "D:\AI\IMEJI\assets\characters\izumi\outfits"
mklink /J "D:\AI\OPENCUT\apps\intro\public\scenes" "D:\AI\IMEJI\assets\scenes"
```

## Lệnh CLI thường dùng

```cmd
imeji serve                          # Chạy Web UI & REST API (port 8001)
imeji collect-batch                  # Thu hoạch & cắt sprite sheet từ Gemini Batch API
imeji import-flow --scan-inbox       # Nhập intro/outro/background từ raw/google_flow/ (0 VNĐ)
imeji compose-izumi --out out.png    # Ghép frame Izumi 1432x2000 từ layers/slots.json
imeji budget --izumi-only            # Dành 100% hạn mức tháng cho Izumi
```

## LoRA nhân vật (IMEJI v2, preset `char_*`)

Ba LoRA train bằng kohya sd-scripts trên base **Illustrious-XL v1.1** (dim 32, alpha 16). Gọi bằng
`style_preset` (`char_izumi`, `char_nagi`, `char_hana`): preset tự thêm trigger word, LoRA 0.85, 28 bước, CFG 6.5,
1024×1024. Prompt của cảnh chỉ ghi trang phục, hành động, bối cảnh.

| Preset | Trigger | Tag trang phục | File trong `models/loras/` | Epoch | Drive (file id) |
|---|---|---|---|---|---|
| `char_izumi` | `izumi_char` | (một bộ: blazer xanh đậm, cà vạt sọc) | `izumi_illustrious_v1-000004.safetensors` | 4 | `1YukFwYDlBWxl2N_wtB62Z3beVnJPT681` |
| `char_nagi` | `nagi_char` | `cardigan_outfit`, `blazer_outfit` | `nagi_illustrious_v1-000004.safetensors` | 4 | `1qPIBxIc81zuNmVm2feiCAGuubJW4P9Mx` |
| `char_hana` | `hana_char` | `uniform_outfit`, `casual_outfit` | `hana_illustrious_v1.safetensors` | 8 (bản cuối) | `1JGI54aA2sx0Oq1ojvpzwY7I0J_cKHKoo` |

Cài trên máy (một lần, không commit file nặng):

1. Tải 3 file trên từ Drive vào `services/imeji/models/loras/`, **giữ nguyên tên file**.
2. Tải base `Illustrious-XL-v1.1.safetensors` (Hugging Face `OnomaAIResearch/Illustrious-XL-v1.1`) vào
   `services/imeji/models/image/` (khóa model `illustrious_xl` trong `config/imeji.yaml`, khoảng 7.6 GB VRAM).
3. Thử: `POST /image/generate` với `{"prompt": "waving, classroom", "style_preset": "char_hana", "seed": 1}`.

Thiếu file LoRA thì IMEJI báo `PROVIDER_NOT_READY` ngay, không vẽ người lạ. Khóa cache gồm **sha256 của file LoRA**:
train lại cùng tên hay đổi epoch thì ảnh được sinh mới, không lấy bản cũ. Thêm nhân vật (Fumi): thêm preset
`char_fumi` cùng mẫu, ghi dòng vào bảng này và test `tests/v2/test_character_loras.py`.
