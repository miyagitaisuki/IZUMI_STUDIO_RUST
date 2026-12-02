# Dựng Hana, Fumi, Izumi bằng VRoid Studio (người dùng tự làm, 2026-11-26)

Quyết định: tự dựng model 3D cả 3 nhân vật bằng **VRoid Studio** (miễn phí, pixiv). VRoid Studio chỉ có giao diện,
không có API hay dòng lệnh, nên bước dựng là việc của người. Từ file `.vrm` trở đi Izumi tự động hết (Blender
headless, xem [BLENDER-MO-RONG.md](BLENDER-MO-RONG.md)).

Nguồn tham khảo: skill "vroid" (MonumentalSystems/Atlas-Agent-Teams, MIT) chỉ là dàn ý kiến thức (các tab của VRoid
Studio, định dạng VRM, phần mềm VTuber), không có công cụ hay quy trình tự động. **Không cần cài**; phần dùng được đã
đưa vào tài liệu này.

## 1. Chung cho cả 3

| Mục | Yêu cầu | Vì sao |
|---|---|---|
| Tỉ lệ | Đầu to, thân ngắn, gần với sprite chibi hiện có (tab Body: tăng Head size, giảm Height, chân ngắn). | Giữ nhận diện kênh. |
| Đường viền | Bật Outline (tab Look/Material), độ dày vừa; màu nâu đậm, không đen thuần. | Nét vẽ tay, bớt "nhựa". |
| Bóng | Shade màu ngả tím hoặc hồng (không xám), ranh giới bóng cứng (Shade toony cao). | Bóng kiểu anime, xem mục 9 của BLENDER-MO-RONG. |
| Độ bóng | Tắt hoặc giảm Highlight, Rim light thấp. | Tránh trông như nhựa. |
| Biểu cảm | Giữ nguyên bộ biểu cảm mặc định của VRoid (A, I, U, E, O, Blink, Joy, Angry, Sorrow, Fun, Surprised). Không xóa khi xuất. | Nhép miệng từ `visemes.ts` (a/i/u/e/o) và chớp mắt dùng đúng các biểu cảm này. |
| Xuất | Export → VRM 1.0 (hoặc 0.x đều được). Texture atlas 2048; giảm đa giác ở mức vừa; không gộp biểu cảm. | VRM Add-on 4.10.5 trên Blender 4.5 đã cài và kiểm chạy. |
| Thông tin VRM | Author = tác giả dự án; Commercial use = Allow; Redistribution = Disallow. | Video YouTube có kiếm tiền; không cho người khác tải model. |
| Nơi lưu | `services/imeji/assets/characters/<hana|fumi|izumi>/3d/<ten>.vrm` và file dự án `<ten>.vroid` cạnh đó. | Cùng chỗ với sprite; `.vrm`/`.vroid` không vào git (như ảnh). |

## 2. Từng nhân vật (theo sprite hiện có)

| Nhân vật | Tóc | Mắt, mặt | Trang phục văn phòng (bản đầu tiên) | Chi tiết riêng |
|---|---|---|---|---|
| **Hana** | Dài quá ngực, nâu đen, mái thưa, hơi gợn ở đuôi | Nâu, to, má hồng; hiền | Vest xanh navy, áo sơ mi trắng, váy navy | Kẹp hoa anh đào hồng bên phải; thẻ nhân viên đeo cổ |
| **Fumi** | Đen, ngắn, rối nhẹ, mái lệch | Nâu, mắt tròn hơi buồn ngủ | Vest đen, gile xám, sơ mi trắng, cà vạt sọc xanh | Nam; vai rộng hơn Hana một chút |
| **Izumi** | Nâu sáng, ngang vai, gợn sóng, rẽ ngôi lệch | Nâu, má hồng | Gile navy, sơ mi trắng tay bồng, nơ xanh, váy navy, giày lười nâu | Cô giáo; bản đầu dùng trang phục `izumi_teacher` |

Ảnh tham chiếu đặt cạnh khi dựng:
- Hana: `apps/opencut/apps/intro/public/hana-vn/hana_office/O01_neutral.png`
- Fumi: `apps/opencut/apps/intro/public/fumi-vn/fumi_office/O01_neutral.png`
- Izumi: `services/imeji/assets/characters/izumi/outfits/izumi_teacher/`

## 3. Thứ tự làm và kiểm

1. Dựng Hana trước (đã có cảnh thử B0 với sprite Hana để so).
2. Xuất `hana.vrm` vào chỗ lưu ở trên, báo Claude.
3. Claude chạy B3 thử: nhập VRM vào Blender headless, tô toon/viền, nhép miệng theo giọng một câu thoại, render một
   shot cận và một shot trung, gửi ảnh để duyệt.
4. Duyệt xong mới dựng Fumi và Izumi theo cùng thông số.
