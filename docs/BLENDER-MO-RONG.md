# Dự án mở rộng: Blender trong hệ sinh thái Izumi (nghiên cứu 2026-11-26)

> **Trạng thái (2026-11-26):** người dùng chốt làm dự án và tự dựng nhân vật bằng VRoid Studio
> ([VROID-NHAN-VAT.md](VROID-NHAN-VAT.md)). **B0 và B1 xong**: Blender 4.5.17 LTS portable ở `data/tools/blender`,
> VRM Add-on 4.10.5 đã bật; gói `packages/izumi_blender`; dịch vụ `blender` trong hub (`blender.check`,
> `blender.shot`). Shot thử 2.5D: **0,107 giây/khung** (1080p, EEVEE, RX 6600), bài 5 phút ở 24 fps khoảng 13 phút
> render, nhanh hơn nhiều so với ước lượng ở mục 6. Tiếp theo: B2 (`blender_shot` trong vislib) và B3 khi có
> `hana.vrm`.

Mục tiêu người dùng: video **phong cách hoạt hoạ như anime**: có vai, có cảnh, giao tiếp rõ ràng. Blender là một
phần của hệ sinh thái, không thay Remotion. Tài liệu này là nghiên cứu và đề xuất, **chưa cài, chưa viết code**.

## 1. Kết luận

**Khả thi**, với điều kiện Blender chạy như **công cụ dựng cảnh headless** (`blender -b … -P script.py -- …`) được hub
gọi qua danh mục lệnh, không mở cổng, không cần cửa sổ GUI. Remotion vẫn lo chữ, furigana, bảng, phụ đề và ghép cuối;
Blender lo phần "phim": nhân vật, máy quay, ánh sáng, chiều sâu.

Lợi ích lớn nhất: **nhân vật 3D kiểu toon (VRM)** giải được rủi ro lớn nhất của hướng anime là giữ nhân vật giống nhau
qua mọi góc và tư thế, điều mà sinh ảnh SD trên máy làm không ổn định.

## 2. Hiện trạng máy và repo

| Mục | Hiện trạng |
|---|---|
| Blender | Chưa cài. |
| GPU / RAM | AMD Radeon RX 6600 (8 GB), RAM 16 GB. Đủ cho EEVEE 1080p kiểu toon; không chạy song song với SD của IMEJI. |
| Nhép miệng | `apps/intro/src/visemes.ts` đã tính khẩu hình `a/i/u/e/o/n` theo thời điểm mora của AivisSpeech. Khớp 1–1 với blendshape chuẩn VRM `aa/ih/ou/ee/oh` (+ `n` = miệng đóng). Dùng lại được nguyên dữ liệu. |
| Nhân vật | Hana, Fumi: ảnh biểu cảm nguyên khối. Izumi: lớp mắt/mày/miệng + `slots.json`. Chưa có bản 3D. |
| Nền | 134 file `public/scenes/background` (ảnh phẳng). Dùng được làm tấm nền trong Blender (2.5D). |

## 3. Ba hướng dùng Blender (có thể làm tuần tự)

| Hướng | Cách làm | Ưu | Nhược |
|---|---|---|---|
| **A. 2.5D bằng tấm ảnh** | Đặt nền, nhân vật PNG hiện có lên các mặt phẳng ở độ sâu khác nhau; máy quay thật (đẩy, lia, rung nhẹ, xóa phông DOF). | Dùng ngay tài sản hiện có, không cần vẽ thêm. Thay luôn kế hoạch 2.5D gửi trước đó. | Nhân vật vẫn phẳng; không đổi góc nhìn. |
| **B. Nhân vật 3D toon (VRM)** | Dựng Hana/Fumi/Izumi bằng VRoid Studio (miễn phí) → xuất VRM → nhập Blender bằng VRM Add-on; tô toon + viền Line Art; nhép miệng bằng blendshape từ `visemes.ts`; chớp mắt, thư viện tư thế. | Nhất quán mọi góc; cận/trung/toàn cảnh, qua vai đều có; cử chỉ thật. | Phải dựng lại nhân vật một lần (người duyệt thiết kế). Nét 3D toon khác sprite 2D hiện tại: chọn theo loạt video. |
| **C. Grease Pencil (vẽ 2D trong Blender)** | Vẽ khung hình 2D trong không gian 3D. | Đúng chất anime vẽ tay. | Chủ yếu vẽ tay, khó tự động. **Không ưu tiên.** |

Đề xuất: **A trước** (rẻ, thấy kết quả sớm), **B là đích**, C bỏ qua.

## 4. Cách gắn vào Izumi (theo kiến trúc P4/P5 đã có)

```
storyboard.json (shot: wide | medium | close | over_shoulder | insert)
   → vislib: blender_shot(...)  → build/blender/<shot>.json   (spec cảnh, không viết tay)
   → izumi call blender.render_shot --spec … (hub, CLI manifest, không cổng)
       blender -b templates/<set>.blend -P izumi_blender/render.py -- --spec … --out …
   → PNG RGBA theo khung (hoặc webm alpha)
   → Remotion: lớp video + chữ/furigana/phụ đề/bảng → final.mp4
```

- **Hub**: thêm service `blender` loại công cụ (nhóm `tool` của P5), khai báo `commands.cli` như OpenCut. Lệnh dự kiến:
  `blender.check` (phiên bản, add-on, GPU), `blender.render_shot`, `blender.render_still` (ảnh preview để kiểm bố
  cục), `blender.import_vrm`.
- **Đường dẫn**: Blender **bản portable (zip)** đặt trong thư mục dữ liệu Izumi; `registry.tool_dirs` thêm vào PATH như
  đã làm với bun. `izumi doctor` kiểm có Blender, đúng phiên bản, có add-on VRM.
- **Script trong Blender** (`izumi_blender/`): dùng `bpy` của chính Blender; ngoài Blender giữ quy tắc chỉ thư viện
  chuẩn cho `scripts/`.
- **vislib**: thêm component `blender_shot` + mục `CATALOG.md` trước khi dùng (quy tắc số 5).
- **GPU**: supervisor xếp hàng việc GPU (Blender, SD của IMEJI, AivisSpeech) để không chạy chồng; RX 6600 8 GB không đủ
  cho hai việc nặng cùng lúc.
- **QC**: `render_still` ở khung giữa mỗi shot → `lesson_qc` / DOM audit đo chữ che mặt, vùng trống như hiện nay.

### Blender MCP (ahujasid/blender-mcp)

Chỉ nên là **tùy chọn cho người dùng dựng cảnh bằng tay** (mở Blender GUI, nhờ Claude sắp đặt). Không dùng trong quy
trình tự động: cần GUI mở sẵn, mở thêm một cổng socket, trái mục tiêu "ít cổng, headless".

## 5. Phiên bản và giấy phép

- **Ghim Blender 4.5 LTS** cho tới khi VRM Add-on xác nhận chạy trên 5.x. README của add-on ghi hỗ trợ tới 4.4 và bản
  Extensions từ 4.2+; một đánh giá trên trang Extensions báo chưa chạy với 5.0. Cần thử thật ở bước B0.
- Blender là GPL: gọi như chương trình riêng, phân phối bản gốc không sửa kèm liên kết mã nguồn là được. Nên để
  **thành phần tùy chọn** trong bộ cài P7 (tải khi chọn), vì bản giải nén khoảng 1 GB.
- Nhân vật dựng bằng VRoid là của người dùng. Không dùng VRM của người khác nếu giấy phép không cho dùng thương mại
  trên YouTube.

## 6. Thời gian render (ước lượng, cần đo ở B0)

Anime truyền hình thường cử động "on twos" (12 hình/giây). Render nhân vật 12 fps, máy quay và chữ 30 fps ở Remotion:
bài 5 phút ≈ 3.600 khung nhân vật. Với EEVEE toon 1080p giả định 0,5–1,5 giây/khung trên RX 6600 → khoảng 30–90 phút
mỗi bài. Giảm bằng: nền tĩnh render một lần, chỉ render lớp nhân vật, cache shot không đổi.

## 7. Lộ trình

| Bước | Việc | Xong khi |
|---|---|---|
| **B0. Thử nhanh** | Tải Blender 4.5 LTS portable; script headless dựng 1 shot 2.5D từ nền + sprite hiện có; đo giây/khung; thử VRM Add-on trên 4.5. | Có 1 clip 5 giây + số đo thời gian. |
| **B1. Gắn vào hub** | Service `blender`, CLI manifest, `doctor`, `tool_dirs`, test hợp đồng lệnh. | `izumi call blender.render_still` chạy từ OpenCut. |
| **B2. 2.5D theo shot** | `blender_shot` trong vislib; storyboard có `shot`; Remotion ghép lớp. | Một bài thử có cắt cảnh đổi cỡ theo lời thoại. |
| **B3. Nhân vật VRM** | Người dùng duyệt thiết kế 3D của Hana/Fumi/Izumi (VRoid); nhép miệng từ `visemes.ts`, chớp mắt, 6–8 tư thế. | Một cảnh hội thoại 2 nhân vật nhép miệng đúng giọng. |
| **B4. Đạo diễn tự động** | Từ storyboard tự chọn shot (người nói cận, người nghe qua vai, toàn cảnh mở chặng), ký hiệu cảm xúc manga. | Cả bài render không chỉnh tay. |
| **B5. Tùy chọn** | Blender MCP cho chỉnh tay; đưa Blender vào bộ cài P7 dạng thành phần tùy chọn. | — |

## 8. Rủi ro chính

1. VRM Add-on chậm theo phiên bản Blender mới → ghim 4.5 LTS.
2. Thiết kế 3D phải người dùng duyệt; đổi từ sprite 2D sang 3D toon thay đổi nhận diện kênh.
3. Thời gian render và tranh chấp GPU với IMEJI.
4. Tăng dung lượng bộ cài → thành phần tùy chọn.

## 9. Làm nhân vật 3D bớt "nhựa", ra chất anime (nghiên cứu bổ sung)

Ba lỗi người dùng chỉ ra và cách các dự án/công cụ mở xử lý. Nguyên tắc chung (Arc System Works, GDC 2015, Guilty
Gear Xrd): **bỏ mọi thứ khiến model trông 3D**: ánh sáng và bóng do người quyết định, không để máy tính toán thật.

### 9.1. Trông như nhựa

| Nguyên nhân | Cách sửa | Có sẵn ở đâu |
|---|---|---|
| Bóng chuyển màu mượt, có bóng loáng (specular), AO | Bóng 2–3 tông cắt cứng: `Shader to RGB` → `ColorRamp` kiểu Constant trong EEVEE; tắt specular, AO, bloom kiểu thật. | Có sẵn trong Blender. Shader MToon đi kèm VRM Add-on cũng là toon. |
| Bóng loang lổ trên mặt (do pháp tuyến hình học) | (a) Chuyển pháp tuyến mặt từ một khối cầu/elip bằng modifier `Data Transfer`; (b) **bản đồ bóng mặt SDF** (kiểu Genshin): bóng mặt chạy theo hướng đèn trên một texture vẽ sẵn, luôn ra hình đẹp. | (a) có sẵn. (b) RyShade (mã mở, Blender + Unity); shader mặt anime cho Godot (MIT) để tham khảo công thức. |
| Bóng rơi sai chỗ | Bản đồ "ngưỡng bóng" (vertex color hoặc texture) ép bóng nằm đúng chỗ họa sĩ muốn (dưới tóc, cổ, nách áo). | Kỹ thuật của Guilty Gear Xrd; làm được bằng node. |
| Thiếu nét vẽ | Viền ngoài kiểu inverted hull (`Solidify` lật pháp tuyến) + nét trong bằng `Line Art`; nét mảnh dần khi ở xa. | Có sẵn. |
| Tóc như nhựa | Vệt sáng tóc "angel ring" vẽ trên texture thay specular thật. | Texture tự vẽ. |
| Ánh sáng vật lý | Mỗi nhân vật có đèn riêng (Xrd làm vậy), không theo đèn cảnh; nền vẫn dùng ảnh vẽ 2D hiện có. | Thiết lập scene mẫu. |

**Engine:** Blender gốc chưa có bộ node NPR chính thức. Có ba lựa chọn:
- **Goo Engine**: bản Blender sửa lại cho anime, giấy phép GPL. Tự build thì miễn phí, bản build sẵn phải đăng ký Patreon.
- **NPR prototype 4.4**: Blender Foundation làm cùng DillonGoo, bản thử nghiệm.
- **Bộ node NPR cho EEVEE**: bài báo 80.lv nói dự kiến có ở Blender 5.3, chưa có thông báo chính thức.

**Đề xuất:** dùng Blender 4.5 LTS gốc, kết hợp `Shader to RGB`, MToon và SDF mặt. Không dùng bản Blender sửa lại, vì nó trái với mục tiêu một bộ cài và có thể làm hỏng VRM Add-on. Theo dõi bản 5.3.

### 9.2. Cử động mượt kiểu 60 fps, không có cảm giác vẽ tay

- **Nhân vật cử động "on twos" hoặc "on threes"** (12 hoặc 8 hình/giây). Dùng modifier F-Curve `Stepped Interpolation` có sẵn, hoặc render lớp nhân vật ở 12 fps. **Máy quay vẫn lia mượt**, đúng cách anime trượt khung trên hình giữ nguyên. Video xuất 24 fps, chuẩn anime, thay cho 30 hay 60 fps.
- **Hoạt hoạ theo tư thế chính:**
  - giữ tư thế (hold), ít hình trung gian;
  - chuyển động dồn nhanh vào tư thế cuối;
  - thêm xương phụ để co giãn và biến dạng kiểu 2D (Xrd dùng 400–600 xương cho mỗi nhân vật).
- **Nhép miệng kiểu anime chỉ dùng 3 khẩu hình** (đóng, hé, mở), đổi khoảng 8–12 lần mỗi giây. Có thể rút gọn `visemes.ts` (a/i/u/e/o/n) về 3 mức khi render anime; nhép miệng đúng từng nguyên âm lại dễ trông như 3D. Chớp mắt dài 3 hình.

### 9.3. Đổ bóng nhìn là biết giả

- Bóng là **hình khối do người vẽ**: dùng SDF mặt và bản đồ ngưỡng bóng ở mục 9.1. Tắt bóng mềm (bán kính đèn = 0).
- Bóng nhân vật đổ lên nền thì tắt, hoặc thay bằng một mảng bóng đơn giản dưới chân.
- Màu bóng ngả tím hoặc xanh theo bảng màu cảnh, không dùng xám.
- Mỗi cỡ cảnh có preset đèn riêng; cận mặt dùng SDF đã chỉnh. Phần này tự động hóa được theo trường `shot` của storyboard.

## 10. Chi phí có model 3D cho 3 nhân vật (Hana, Fumi, Izumi)

Model 3D nhân vật được **dựng (modeling + rigging)**, không "train". Phần train chỉ áp dụng cho LoRA để giữ nhân vật 2D đồng nhất (dòng F trong bảng).

| Cách | Chi phí cho 3 nhân vật | Chất lượng cho anime | Ghi chú |
|---|---|---|---|
| **A. Tự làm bằng VRoid Studio** | 0 đồng, khoảng 1–3 ngày công mỗi nhân vật | Khá. Khuôn mặt mang nét VRoid; có sẵn blendshape miệng và chớp mắt | Hợp nhất để làm B0 và thử phong cách. |
| **B. Đặt làm VRoid/VRM (Etsy, Booth)** | Khoảng 30–220 USD mỗi nhân vật, tức **90–660 USD** | Khá đến tốt; dựng trên nền VRoid | Kiểm tra giấy phép dùng thương mại và số biểu cảm có trong giá. |
| **C. Đặt model gốc (coconala, Lancers)** | 25.000 yên (kiểu chibi) đến 130.000–250.000 yên mỗi nhân vật, tức **khoảng 75.000–750.000 yên**. Tham chiếu chung: 5–100 man yên mỗi nhân vật | Tốt nhất: topology và rig làm riêng | Yêu cầu: VRM, blendshape `aa/ih/ou/ee/oh`, chớp mắt, bộ biểu cảm, thêm xương để biến dạng, file `.blend` gốc, quyền dùng thương mại. |
| **D. AI biến ảnh thành 3D (Meshy, Tripo)** | Gói khoảng 20 USD/tháng; 15–25 credit mỗi model | **Không đạt cho nhân vật chính**: lưới thô, mặt không rig được để nhép miệng, phải dựng lại topology và tự rig | Dùng cho đạo cụ. Bản miễn phí của Tripo cấm dùng thương mại; Meshy miễn phí theo CC BY. |
| **E. Mã mở chạy trên máy (Hunyuan3D 2.1, TRELLIS)** | 0 đồng | Như dòng D | RX 6600 8 GB (AMD): chỉ có bản fork ROCm không chính thức; bước tạo texture cần khoảng 16 GB trở lên, nên **không chạy được trên máy này**. Thuê GPU RTX 4090 khoảng 0,34–0,74 USD/giờ. |
| **F. Train LoRA 2D (bổ sung, không phải 3D)** | Thuê RTX 4090 vài giờ, ước dưới 5 USD mỗi nhân vật (chưa đo) | Giúp sprite và tư thế 2D đồng nhất | Kết hợp được: lấy ảnh render từ Blender làm khung dáng cho SD. |

**Đề xuất:**
1. Dùng cách A: tự dựng Hana bằng VRoid để chạy B0 và đánh giá phong cách (0 đồng).
2. Nếu chốt hướng 3D, đặt cách C cho bản cuối của cả 3 nhân vật. Mức tầm trung thực tế khoảng 30–75 man yên cho cả 3; cách B là phương án tiết kiệm.
3. Các mức giá trên lấy từ giá đăng bán và trang so sánh, chưa phải báo giá. Cần xin báo giá kèm danh sách yêu cầu ở cách C.

## Nguồn

- Blender manual 5.0, Command Line Arguments: https://docs.blender.org/manual/it/5.0/advanced/command_line/arguments.html
- VRM Add-on for Blender (Extensions): https://extensions.blender.org/add-ons/vrm/
- Blender MCP: https://github.com/ahujasid/blender-mcp
- Guilty Gear Xrd, GDC 2015: https://gdcvault.com/play/1022031/GuiltyGearXrd-s-Art-Style-The ; Game Watch:
  https://game.watch.impress.co.jp/docs/news/20150307_691725.html ; Famitsu: https://www.famitsu.com/news/201503/08073525.html
- Blender NPR prototype (CGChannel): https://www.cgchannel.com/2024/12/check-out-blenders-experimental-non-photorealistic-rendering-build/
- NPR nodes dự kiến 5.3 (80.lv): https://80.lv/articles/fully-customizable-reactive-cel-shading-in-blender ; NPR design:
  https://projects.blender.org/blender/blender/issues/120403
- Goo Engine (CGChannel): https://www.cgchannel.com/2023/07/check-out-goo-engine-blender-for-anime
- RyShade: https://github.com/LoganFairbairn/RyShade ; Godot anime face shader: https://godotshaders.com/shader/anime-style-face-shader/
- Giá đặt VRoid (Etsy): https://www.etsy.com/market/vroid_model_commission
- coconala: https://coconala.com/services/4273613 ; Lancers: https://www.lancers.jp/menu/detail/1309709 ; CrowdWorks:
  https://crowdworks.jp/times/know-how/12620/
- Meshy/Tripo: https://www.3daistudio.com/3d-generator-ai-comparison-alternatives-guide/ai-3d-generator-pricing-compared ;
  https://affmaven.com/tripo-pricing/
- Hunyuan3D 2.1 AMD: https://raw.githubusercontent.com/VladimirTalyzin/hunyuan3d-2.1-mac-rocm/main/README.md ;
  https://docs.clore.ai/guides/3d-generation/hunyuan3d
- RunPod RTX 4090: https://computeprices.com/providers/runpod/gpus/rtx4090
