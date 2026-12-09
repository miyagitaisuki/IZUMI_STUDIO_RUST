# Quy chuẩn soạn & dựng video bài giảng TRY! N2

Tài liệu này bổ sung các quy tắc riêng cho giáo trình **TRY! N2** (khác với Minna no Nihongo N5/N4), áp dụng cho mọi video bài giảng TRY! N2 trên hệ thống OpenCut IMEJI.

## 1. Cấu trúc tổng thể (chấp nhận video dài gấp 2 lần, ~15–20 phút)
1. **Không tách mục "12 từ vựng cơ bản" ở đầu bài** như Minna N5; đi thẳng vào ngữ cảnh bài đọc/hội thoại của từng chương trong TRY! N2.
2. **Tốc độ đọc của cô Izumi:** giữ mặc định **`1.0`** (`--speed 1.0`).
3. **Mỗi mẫu ngữ pháp gồm 3 tình huống (3 đoạn Kaiwa hoặc Phát biểu/Độc thoại) khác nhau:**
   - **Với mẫu ngữ pháp hội thoại (Kaiwa 2 vai Fumi–Hana):** mỗi đoạn dài **5–6 câu**:
     - **2 câu đầu:** Fumi và Hana mở bối cảnh để người nghe hiểu đang nói về chuyện gì.
     - **2 câu giữa:** dùng trực tiếp mẫu ngữ pháp trọng tâm.
     - **1–2 câu cuối:** miêu tả tâm trạng, cảm xúc hoặc phản ứng tự nhiên.
   - **Với mẫu ngữ pháp văn viết / phát biểu trang trọng** (ví dụ `～のみだ`, `～ばこそ`, thông báo, bài phát biểu):
     - Dùng **1 đoạn độc thoại / phát biểu dài 4–5 câu** có chứa mẫu ngữ pháp, sau đó **cô Izumi giải thích cách dùng cụ thể** (sắc thái, văn phong, đối tượng sử dụng).
   - **Lặp lại đủ 3 đoạn (3 tình huống khác nhau)** cho mỗi mẫu ngữ pháp để người học nắm chắc ngữ cảnh dùng thật.
4. **Hội thoại tổng hợp cuối phần ngữ pháp (`dialogue`)** + **Trắc nghiệm chuẩn JLPT N2 (`practice`, 3–4 câu)** + **Góc văn hóa / Phân biệt văn phong N2 & Thử thách giao tiếp** + **Tổng kết**.

## 2. Thẻ từ vựng nổi bật có nền (`danmaku`, hiện 3s rồi ẩn)
- **Vị trí:** đứng cố định ở vùng trống bên dưới `board`, phía bên trái cô Izumi và phía trên hộp thoại VN dưới cùng (`left: 70px`, `top: 540px / 630px`).
- **Nội dung:** từ khó, từ mới hoặc cụm từ hay xuất hiện trong câu thoại/độc thoại — gồm **từ tiếng Nhật có phiên âm ruby `漢字{かんじ}`** + **nghĩa tiếng Việt ngắn gọn**.
- **Hiệu ứng & Thời lượng:** khung chữ có **nền trắng đục rõ nét (`#ffffff`)**, viền màu rõ (`rose`/`sky`), bóng đổ nhẹ; **đứng yên cố định** (không trôi ngang gây mờ chữ), pop nhẹ khi xuất hiện và giữ rõ trong **3 giây** rồi mờ dần ẩn đi.
- **Khai báo trong `visuals.json`:** giữ nguyên trường `danmaku` ngay trên từng phần tử của `lines` trong cảnh `vn`:
  ```json
  "danmaku": [
    { "word": "意気{いき}", "meaning": "khí thế, nhiệt huyết", "lane": 0 }
  ]
  ```

## 3. Sticker Chibi Fumi & Hana (`chibi_dialogue_v1`)
- Thư mục `apps/intro/public/avatars/chibi-dialogue` nối Junction sang `D:\AI\IMEJI\assets\illustrations\chibi_dialogue_v1` gồm 4 biểu cảm tách nền cho `fumi` và `hana`: `neutral_smile`, `happy_cheer`, `surprised`, `thinking`.
- Trong `board.kaiwa`, có thể truyền `"emotion": "happy_cheer"` (mặc định `"neutral_smile"`). Fumi (bên trái) nghiêng `+6deg` sang phải, đối xứng với Hana (bên phải) nghiêng `-6deg` sang trái.

## 4. Thumbnail chính thức loạt TRY! N2 (duyệt 2026-11-29)
- **Nền cố định:** `apps/intro/public/thumbnails/try-n2/bg.webp` (cô Izumi mặc yukata đứng chính giữa lễ hội pháo hoa).
- **Component & tự động hóa:** `TryN2Thumbnail.tsx` (`layout: "try-n2"`), `izumi-pipeline::thumbnail` tự động chọn mẫu này cho mọi bài `try-n2-*` hoặc tiêu đề chứa `TRY! N2`.
- **Bố cục 4 góc (tuyệt đối không để chữ đè cô Izumi ở giữa):**
  - **Trên trái (`seriesLines`):** `["TRY!", "N2"]` — vàng sáng `#ffd600`, viền trắng dày, vệt cọ vàng nền.
  - **Dưới trái (`lessonLines`):** `["第N課", "(X〜Y)"]` — xanh dương `#2076e5`, viền trắng dày + viền ngoài `#0b2250`.
  - **Trên phải (`jpLines`):** Tiêu đề tiếng Nhật 1–2 dòng (mỗi dòng ≤ 6 ký tự, ví dụ `["オオカミと", "生態系(1)"]`) — đỏ hồng `#e63956`, viền trắng dày + viền ngoài `#630c1c`.
  - **Dưới phải (`viLines`):** Tiêu đề tiếng Việt 1–2 dòng (mỗi dòng ≤ 13 ký tự, ví dụ `["Sói xám &", "hệ sinh thái"]`) — tím hồng `#a624a8`, viền trắng dày + viền ngoài `#3d0845`.
- Có thể khai báo chữ tùy chỉnh trong `lessons/<ten>/thumbnail.json` hoặc khối `"thumbnail"` của `storyboard.json` với các khóa `lesson`, `jp`, `vi`.
