# izumi_blender

Blender chạy headless cho Izumi (dự án mở rộng, xem `docs/BLENDER-MO-RONG.md`). Không cổng, không cửa sổ: hub gọi
qua danh mục lệnh (`izumi call blender.check`, `izumi call blender.shot`).

- `cli.py`: chỉ thư viện chuẩn Python; tìm Blender, chạy script trong Blender, in `IZUMI_RESULT {json}`.
- `blender/`: script chạy *bên trong* Blender (bpy): `check.py`, `shot.py` (shot 2.5D).
- `izumi.commands.json`: khai báo lệnh cho danh mục Izumi (`izumi contracts` kiểm cờ khớp `cli.py`).
- `examples/b0_office.json`: shot thử B0 (nền văn phòng, Hana nói, Fumi nghe, máy quay đẩy vào, xóa phông).
- `examples/hook_drama.json`: shot Hook/Drama mở đầu dùng preset góc quay (`dutch_tilt`) + `motion_blur`.
- `examples/cafe_props.json`: shot 2.5D kết hợp đồ vật 3D (`props`: `mug`, `book`) + ánh sáng/hạt môi trường (`atmosphere`: `morning` + `sakura`).
- **Presets góc quay (`camera.preset`):** `dolly_in`, `low_angle`, `top_down`, `dutch_tilt`, `whip_pan`, `dolly_zoom` (Hitchcock), kèm `camera.motion_blur` (hoặc shutter `0.1..1.0`).
- **Đồ vật 3D & Môi trường (`props`, `atmosphere`):** hỗ trợ hình khối cơ bản (`mug`, `book`, `clock`, `sign`, `box`), preset `.glb` trong `assets/props/` (`bento`/`bento_box`, `ic_card`, `lantern`/`lantern_chochin`, `ramen`/`ramen_bowl`, `phone`/`smartphone`, `desk`/`study_desk`, `torii`/`torii_mini`), hoặc đường dẫn file `.glb`/`.obj`; preset ánh sáng `morning`, `sunset`, `night`, `warm_studio`, `dramatic`, `cheerful`, `melancholy`, `business`, `winter`; hạt `sakura`, `dust`, `rain`, `snow`, `sparkle`, `confetti`; và phím tắt `atmosphere.mood` (`fresh_morning`, `nostalgic`, `sad_rain`, `winter_calm`, `celebration`, `eureka`, `corporate`, `cyber_night`, `hook_drama`).

## Khung an toàn của nhân vật

- `shot.py` tự thu nhỏ/dời mỗi lớp nhân vật để phần có hình cao tối đa 0,85 khung, đỉnh đầu không quá 0,84 và mép
  cách biên, tính ở cả hai đầu cú máy (`blender/framing.py`). Tắt cho một lớp bằng `"safe_frame": false`.
- Viền tách nền của sprite được co 2 px lúc nạp (`"defringe": 0` để tắt); file sprite gốc không đổi.
- Cạnh `<shot>.mp4` có `<shot>.layout.json` (vùng nhân vật 0..1): Remotion dạt thẻ nội dung sang trái và DOM audit
  báo `OVERLAP_COLLISION` khi chữ đè lên nhân vật.
- Preset trên nền 2D không còn prop 3D (lệch phối cảnh, sáng và không có bóng đổ). Engine `props` vẫn còn cho cảnh
  dựng 3D thật.
- Kiểm toán khung: `python packages/izumi_blender/test_framing.py`.

## Cài (một lần)

Blender 4.5 LTS bản portable (zip, khoảng 380 MB) từ download.blender.org và VRM Add-on (bản Extension) từ
github.com/saturday06/VRM-Addon-for-Blender:

```
python packages/izumi_blender/cli.py install --zip data/tools/downloads/blender-4.5.17-windows-x64.zip --vrm data/tools/downloads/VRM_Addon_for_Blender-Extension-4_10_5.zip
python packages/izumi_blender/cli.py check
```

Blender giải nén vào `data/tools/blender/<phiên bản>/` (ngoài git), có thư mục `portable` để cấu hình và add-on nằm
cạnh exe. Đổi chỗ: đặt `BLENDER_BIN` hoặc `blender_bin` trong `hub/izumi.json`.

## Dựng shot

```
python packages/izumi_blender/cli.py shot --spec packages/izumi_blender/examples/b0_office.json --out data/blender_out/b0.mp4
python packages/izumi_blender/cli.py shot --spec ... --out data/blender_out/b0.png --still 0.9
```

Số đo B0 (RX 6600, EEVEE, 1920×1080): 96 khung trong 10,3 giây, **0,107 giây/khung**.
