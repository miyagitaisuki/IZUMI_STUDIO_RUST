# Ý tưởng bài: minna-20

> **Chỉ director đọc.** Coder không mở file này (hook chặn khi `IZUMI_ROLE=coder`).
> Viết trước `pipeline/1_get_brief.py`. Định hướng chung theo giáo trình: `docs/KICH-BAN-Y-TUONG-VIDEO.md`.

> **Thầy đã duyệt (2026-11-27):** trang phục `izumi_school`; không thêm `〜なきゃ／〜ちゃう／〜てる`; trắc nghiệm 1 câu tự soạn + 2 câu QBank (tự soạn thay nếu QBank không đạt).

## 1. Mục tiêu
- **Giáo trình / bài:** Minna no Nihongo I, Bài 20 (N5). Mục tiêu thời lượng: 9–12 phút (`> 480 s`, ~125–140 dòng nói).
- **Trang phục đề xuất:** `izumi_school` xuyên suốt (Intro, thân bài, Outro) + `fumi_casual` & `hana_casual` (bài về văn nói thân mật nên chọn bộ đời thường; bài 19 đã dùng `izumi_casual` nên đổi để không lặp).
- **Can-do:** Đổi được câu lịch sự (`です／ます`) sang **thể thường (`普通形`)** cho động từ, tính từ `い`/`な` và danh từ ở cả 4 ô (hiện tại/quá khứ × khẳng định/phủ định); nói chuyện thân mật đúng kiểu người Nhật (bỏ `か` lên giọng, bỏ `だ`, `うん／ううん`, lược trợ từ, `〜けど`, `〜の？`); và **biết chọn đúng lúc dùng thể thường hay thể lịch sự** theo người nghe.
- **Câu đinh:** 「冬休{ふゆやす}み、どうするの？」 *(Nghỉ đông cậu định làm gì?)*
- **Ngữ pháp trọng tâm (4 khối — tự soạn ví dụ, không chép hội thoại sách):**
  1. Thể thường của động từ: ghép lại 4 thể đã học (`辞書形` Bài 18, `ない形` Bài 17, `た形` Bài 19, `なかった` mới) — `行きます → 行く／行かない／行った／行かなかった`.
  2. Thể thường của tính từ `い` / `な` và danh từ: `高い／高くない／高かった／高くなかった`; `暇だ／暇じゃない／暇だった／暇じゃなかった`; `雨だ…` (bẫy: `高いだ ❌`, `いい → よくない／よかった`).
  3. Quy tắc văn nói thân mật: câu hỏi bỏ `か` + lên giọng (`行く？`), danh từ/`な` bỏ `だ` khi hỏi (`暇？` chứ không `暇だ？`), trả lời `うん／ううん`, lược `を／へ／が`, `〜が` → `〜けど`, hỏi lý do/kế hoạch bằng `〜の？`.
  4. Dùng với ai: bạn bè, gia đình, người dưới → thể thường; giáo viên, tiền bối, người lạ, khách → thể lịch sự (so sánh trực tiếp hai câu cùng nghĩa).

## 2. Người xem phải cảm thấy gì
- **Mở bài:** Giật mình đồng cảm khi Hana (`[3]`) vừa nghe Fumi nói chuyện thân mật, liền bắt chước hỏi cô Izumi 「先生{せんせい}、あした暇{ひま}？」 → Fumi (`[2]`) hốt hoảng chặn lại → Hana ngơ ngác "Fumi-senpai nói được, sao em không được?" → cô Izumi (`[1]`) bước vào, cười và gỡ rối.
- **Giữa bài:** Thấy "à, thể thường không phải học mới — chỉ là ghép lại những thể đã biết". Fumi và Hana liên tục sập/nhắc bẫy (`高いだ？`, `暇だ？`, `行くか？` nghe cộc, `ううん` vs `うん`).
- **Kết bài:** Tự tin bật miệng nói chuyện thân mật qua **Hội thoại 3 bước**, rồi hiểu văn hóa **「タメ口{ぐち}でいいよ」** (khi người trên cho phép nói thân mật) — đúng nỗi sợ "nói trống không bị coi là vô lễ" của người Việt.

## 3. Ý đồ từng chặng
> Hiệu ứng dùng được là `overlay` và `accent` (danh mục ở mục 8 của `build/brief.md`; sẽ đối chiếu lại sau bước 1).

| Chặng | Ý đồ (vì sao có chặng này) | Hình ảnh / ẩn dụ / hiệu ứng (`overlay` / `accent` nếu dùng) |
| :--- | :--- | :--- |
| **0. Hook & Mở bài rắc rối 3 vai (`s01`–`s02`)** | Intro: 「『先生、あした暇？』この一言{ひとこと}、どこが危{あぶ}ない？」. Mở bài: Fumi nói với bạn qua điện thoại bằng thể thường → Hana bắt chước hỏi cô → Fumi chặn → cô Izumi gỡ: "Câu này không sai ngữ pháp, nhưng sai **người nghe**", nêu mục tiêu Bài 20. | Intro: hook `video/hooks/16x9/*` cảnh trường/đường phố.<br>• `s01` (`title_card`): badge NG!, `impact_flash`, `badge_sweat`.<br>• `s02` (`kaiwa`): `BG.CLASS`, `speedlines` lúc Fumi chặn, `badge_aha` khi cô vào. |
| **1. Lý do cần học & Từ vựng (`s03`–`s05`)** | • `s03` (`vn`): Vì sao cần thể thường? Anime, phim, bạn Nhật nhắn LINE đều dùng thể này — không biết thì nghe không hiểu, nói thì xa cách như "đọc văn bản". Giữ `bubble` chốt.<br>• `s04` (`cards`): 6 từ (`要{い}ります`, `調{しら}べます`, `修理{しゅうり}します`, `僕{ぼく}`, `君{きみ}`, `言葉{ことば}`).<br>• `s05` (`vn` + `danmaku`): `うん／ううん`, `物価{ぶっか}`, `着物{きもの}`, `どっち`, `みんなで`, `〜けど`; Hana nhầm `うん` ↔ `ううん` bị Fumi trêu. | • `s03`: `BG.CLASS`, `washi_paper`, `badge_question`.<br>• `s04`: `BG.PARK`, `cards` + `progress_pill` + `sfx:pop`.<br>• `s05`: `BG.CAFE_BG`, `danmaku` 3s góc phải trên, `badge_exclaim`. |
| **2. Ngữ pháp 1 — Thể thường động từ (`s06`–`s09`)** | Câu hỏi tu từ: "Thể thường có phải học bảng chia mới không?" → Không! Cô xếp 4 mảnh ghép đã học (Bài 17, 18, 19) thành bảng 2×2, chỉ thêm `なかった` (từ `ない` → `なかった`, giống tính từ `い`). Hana bẫy `行かないかった`. | • `s06` (`grammar`): 4 ô `ます形 → 普通形`, `god_ray` lúc chốt, `badge_sparkle`.<br>• `s07` (`compare`): `行きます／行きません／行きました／行きませんでした` ↔ thể thường (≤ 3 mục/cột → tách 2 cột hiện tại/quá khứ).<br>• `s08` (`vn` + `ink`): phấn `1. 飲む：飲まない`, `2. 飲んだ：飲まなかった`, `3. ある：ない` (bẫy `あらない`).<br>• `s09` (`drills` `attach`): 4 câu đổi sang thể thường, `[pause=3000]`, `star`. |
| **3. Ngữ pháp 2 — Tính từ & danh từ (`s10`–`s12`)** | Cầu nối: "Động từ xong rồi, vậy `高いです` thì sao?" → bản chất: `です` chỉ là lớp "áo lịch sự"; cởi ra thì tính từ `い` đứng một mình, còn `な`/danh từ cần `だ` thay chỗ. So sánh Bài 8 & Bài 12 (quá khứ tính từ). Fumi bắt lỗi `高いだ`. | • `s10` (`chalkboard`): 3 hàng `い / な / N` × 4 cột, highlight xanh `[[だ]]`, `dust_particles`.<br>• `s11` (`compare`): `高いだ ❌` vs `高い ⭕`; `暇 ❌` vs `暇だ ⭕` (câu trần thuật), `white_flash`, `badge_sweat`.<br>• `s12` (`drills` `attach`): `いい → よくない／よかった`, `きれい`, `雨`, `元気`, `swap_arrows`. |
| **4. Ngữ pháp 3 — Quy tắc văn nói thân mật (`s13`–`s15`)** | Hana hỏi: "Vậy `暇だ？` là đúng chứ ạ?" → cô: trong câu hỏi thân mật người Nhật **bỏ `だ`** và **bỏ `か`**, chỉ lên giọng. Giải thích từ chuỗi suy nghĩ: thân rồi thì nói gọn, nhẹ. Thêm `うん／ううん`, lược trợ từ, `けど`, `〜の？`. | • `s13` (`image_scene` hoặc `vn`): màn hình tin nhắn LINE giả (ảnh sinh `imeji-images/minna20_line_chat.png`), `camera_viewfinder`.<br>• `s14` (`grammar`): pill `暇ですか → 暇？`, `行きますか → 行く？`, `audio_wave` minh họa lên giọng ↗, `badge_aha`.<br>• `s15` (`vn` + `ink`): phấn `コーヒー（を）飲む？`, `うん、飲む。`, `ううん、飲まない。`. |
| **5. Ngữ pháp 4 — Dùng với ai & Đặt câu nhanh (`s16`–`s18`)** | "Biết nói rồi, nhưng nói với ai?" → quay lại câu hook của Hana: cùng một câu, đổi người nghe là đổi thể. Sơ đồ vòng tròn thân–sơ. Rồi 4 câu đặt câu nhanh: cho câu lịch sự → đổi thể thường trong 5s. | • `s16` (`compare`): `友達{ともだち}・家族{かぞく}` → thể thường vs `先生・先輩{せんぱい}・初対面` → `です／ます`, `magical_transition`.<br>• `s17` (`chart` hoặc `cards`): ví dụ `先生、あした暇ですか` ⭕ / `ハナ、あした暇？` ⭕, `badge_heart`.<br>• `s18` (`drills` `quiz`): 4 câu 5s, `timer_ring` ở câu đầu. |
| **6. Hội thoại 3 bước (`s19`–`s23`)** | Tự soạn: Fumi (tiền bối) hỏi kế hoạch nghỉ đông bằng thể thường; Hana trả lời lịch sự → Fumi nói 「タメ口でいいよ」 → Hana chuyển sang thể thường (muốn đi Hokkaido ngắm tuyết nhưng tiền vé đắt `けど`…) → hai người rủ đi cùng `みんなで`.<br>• **Bước 1 (`s19`–`s20`):** 8 lượt Fumi & Hana.<br>• **Bước 2 (`s21`):** Shadowing 4 câu đinh, `[pause=3000]`.<br>• **Bước 3 (`s22`–`s23`):** Fumi hỏi 3 lượt → `[pause=5000]` + gợi ý → Hana chốt mẫu. | • `s19` (`vn`): `BG.CAFE`, `line_badge`.<br>• `s20` (`dialogue`): `BG.SNOWY` hoặc `BG.CAFE_BG`, avatar tròn, 2 câu/trang, `bokeh_warm`.<br>• `s21` (`drills` `attach`): `mic_speak`.<br>• `s22` (`vn`): `next_stop_hud`.<br>• `s23` (`drills` `quiz`): đáp án chỉ hiện sau `[pause=5000]`, `badge_sparkle`. |
| **7. Trắc nghiệm, Văn hóa & Tổng kết (`s24`–`s27`)** | • `s24` (`vn`): dẫn vào test.<br>• `s25` (`practice`): 3 câu N5 — 1 tự soạn (chọn câu hỏi thân mật đúng `暇？`) + 2 câu QBank Bài 20 (sẽ tra & kiểm định ở bước 2; nếu QBank không có câu đạt thì tự soạn).<br>• `s26` (`cards`): Văn hóa **タメ口** — người dưới không tự ý dùng; chờ người trên nói 「タメ口でいいよ」; nhật ký/báo chí cũng dùng thể thường.<br>• `s27` (`vn`): 2 thử thách mở (`[pause=6000]`) + chốt câu đinh + Outro. | • `s24`: `BG.SEMINAR`, `white_flash`.<br>• `s25`: đếm `5s`, `delay` khớp lời đọc, `check` + `sfx:ting`.<br>• `s26`: `BG.SHRINE` / `BG.LOUNGE`, `luminous_ribbon`.<br>• `s27`: `BG.LOUNGE`, `confetti_burst`. |

## 4. Phương án đã cân nhắc và loại
- **Loại chép hội thoại 「夏休みはどうするの？」 (Kobayashi – Thawaphon) của sách:** tự soạn tình huống nghỉ đông Fumi – Hana (đúng thời điểm đăng cuối tháng 11).
- **Loại dạy `〜なきゃ`, `〜ちゃう`, `〜てる`:** vượt phạm vi N5 Bài 20, dễ quá tải; chỉ dạy đúng các quy tắc văn nói trong sách.
- **Loại để cô Izumi nói thể thường với học viên trong cả bài:** cô giảng bằng thể lịch sự; thể thường chỉ xuất hiện trong ví dụ và hội thoại Fumi – Hana, tránh người học bắt chước nói trống không với giáo viên.
- **Loại Lottie trỏ bảng (`arrow_*`, `underline_*`, `circle_*`) nếu không có `accent_pos` chính xác.**

## 5. Điều director lo editor sẽ làm sai
- **Lẫn thể trong cùng một nhân vật:** Hana phải dùng `です／ます` với cô Izumi suốt bài; chỉ chuyển thể thường với Fumi sau câu 「タメ口でいいよ」. Bảng/dialogue phải hiện đúng câu như kịch bản, không "sửa" cho lịch sự.
- **Dấu lên giọng:** câu hỏi thân mật kết thúc bằng `？` (không `か`); TTS cần dấu `？` để lên giọng — không được đổi thành `。`.
- **Furigana & đọc sai:** `普通形{ふつうけい}`, `丁寧形{ていねいけい}`, `辞書形{じしょけい}`, `ない形{けい}`, `た形{けい}`, `第{だい}20課{か}`, `要{い}る`, `物価{ぶっか}`, `言葉{ことば}`, `修理{しゅうり}`, `僕{ぼく}`, `君{きみ}`, `先輩{せんぱい}`, `タメ口{ぐち}`; tránh `ですです` (viết `「暇だ」という形です`).
- **`うん` vs `ううん`:** dễ bị gõ nhầm hoặc TTS đọc giống nhau — phải kiểm `qc.voice` ở 2 câu này.
- **Tràn chữ / rớt chữ lẻ:** bảng 4 ô thể thường giữ mỗi ô ≤ 10–11 chữ, `compare` ≤ 3 mục/cột, `title_card` ≤ 10 chữ khi có badge, VN `text ≤ 48`, `vi ≤ 82`.
- **Lộ đáp án sớm ở `s18`/`s23`:** đáp án chỉ hiện ở cue sau `[pause=5000]`.
- **Short 9:16:** quanh khối "bỏ `か` + bỏ `だ`" (`s14`): `暇ですか？ → 暇？`, có 2 ví dụ và câu hỏi tương tác cuối Short.
