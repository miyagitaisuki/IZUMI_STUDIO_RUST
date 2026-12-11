# Nghiệm thu batch `0d43989` + `0fb639e` — IZUMI_STUDIO_RUST (bản ổ D)

- Phạm vi: `git show 0d43989` (15 files, +277/−55) + `0fb639e` (README 2 dòng). Cây nghiệm thu: HEAD `0fb639e`.
- Phương pháp: /con-do 3 vai (đúng storyboard/khóa — đúng luật TSX/motion — đúng tài sản), đối chiếu mirror repo↔Drive, skill load (frontmatter), kiểm tra liên quan (tsc, YAML parse, PS1 parse, grep rubric).
- Quy tắc: chỉ vá lỗi cục bộ trong batch; ngoài phạm vi thì báo; không commit/push.

## Verdict: PASS (có 1 lưu ý ngoài phạm vi)

Batch đạt để thầy duyệt sau khi đọc 2 lưu ý dưới. Đã vá 1 lỗi trong batch; không còn lỗi tồn trong phạm vi.

## Ma trận kiểm tra

| # | Hạng mục | Cách kiểm | Kết quả |
|---|---|---|---|
| 1 | Vai director — tiêu đề vidIQ thay Option A | diff CLAUDE/AGENTS/gate-rules/soan-bai repo+Drive | PASS — đồng bộ 6 file, cùng ví dụ `Thể て trong 11 phút…`, giữ tên giáo trình, keyword trong 60 ký tự, cắt 100 |
| 2 | Vai director — khung 20s mở đầu + lịch Short-trước-dài | diff video-pipeline.md repo↔Drive, gate-rules Drive | PASS — khớp 100% (`0-3s/3-10s/10-20s`, Short trước 1–2 ngày, giãn cách 1 ngày) |
| 3 | Vai coder — chip nowrap + phụ đề không ngắt `「…」` | diff coder/SKILL.md repo hunk | PASS — đúng 2 dòng chốt 2026-12-11 |
| 4 | Vai coder — VnScene.tsx (sprite `_scaled` + div định vị) | `bunx tsc --noEmit` toàn app intro | PASS (file) — VnScene.tsx **0 lỗi**; project còn 21 lỗi `custom-kit` ở file ngoài batch (xem lưu ý 1) |
| 5 | Tài sản/readings — `readings.yaml` 973 mục không trùng khóa | YAML parse + DupCheck loader đếm lá | PASS — parse OK, **973 mục lá, 0 trùng khóa** (khớp commit message) |
| 6 | Mirror repo↔Drive 6 cặp skill/pipeline | `diff` từng cặp | PASS — nội dung batch khớp; khác biệt còn lại là plane có chủ đích (Local ghi file+chạy `izumi` / Cloud lưu Drive) |
| 7 | `upload_pack.ps1` (FlatFiles/DriveMap, mkdir retry) | PowerShell Parser parse | PASS — `PS1_SYNTAX_OK` (không chạy, chỉ parse) |
| 8 | Skill load (frontmatter `name:`/`description:`) | đọc頭 3 file SKILL đã đổi | PASS — đủ 3/3 |
| 9 | `0fb639e` README 2 dòng | `git show --stat` | PASS — chỉ thêm lịch sử, đúng quy tắc hash |
| 10 | Ngưỡng lặp nền soan-bai repo↔Drive | diff hunk + đối chiếu `rubrics/japanese_lesson_v1.toml` (`max_image_reuse_ratio = 0.35`) | **FAIL → ĐÃ VÁ** (xem dưới) |

## Lỗi đã vá (trong batch, chưa commit)

- **Drive `01_QUY-TAC/soan-bai-video/SKILL.md` ghi sai ngưỡng gate:** "nền nào lặp quá 30% số cảnh sẽ bị gate score chặn". Đối chiếu code: gate chặn khi `reuse > max_image_reuse_ratio = 0.35` (`scorecard.rs:170`, profile `japanese_lesson_v1.toml:16`), chỉ bài `>= 240s`. 30% là **mục tiêu**, 35% mới là **gate**.
- Đã sửa về đúng câu như bản repo: "mục tiêu lặp nền `<= 30%`. Gate chặn khi … vượt `max_image_reuse_ratio = 35%`, chỉ áp với bài `>= 240s`".
- File sửa nằm trong batch (`01_QUY-TAC/soan-bai-video/SKILL.md` thuộc `0d43989`), 1 dòng, không đụng file ngoài batch. Chưa commit/push theo lệnh.

## Lỗi còn tồn / lưu ý (ngoài phạm vi batch — không vá)

1. **tsc project-wide đỏ do `custom-kit` (pre-existing, ngoài batch):** 21 lỗi `TS2307 Cannot find module 'custom-kit'` tại `src/lesson/_custom_scenes/try-n2-{1-8,16-21,22-29,9-15}/*.tsx`; `tsconfig`/package không có mapping `custom-kit`; batch chỉ chạm 1 file tsx duy nhất (VnScene.tsx, 0 lỗi). Commit ghi "tsc sạch" chỉ đúng cho file batch. Đề xuất: thầy quyết định — bổ sung path-alias/pack `custom-kit` hoặc sửa import 21 file — ở batch khác, không nhét vào batch này.
2. **Gate 3 test còn 1 fail `subprocess_timeout_triggers_cleanly`** (từ audit `-b` cùng ngày, `tools.rs:145`): test kỳ vọng timeout nhưng tiến trình con thoát trước. Không thuộc batch này (batch không chạm Rust), ghi để khỏi nhầm là do batch.

## Sẵn sàng duyệt?

- **Sẵn sàng để thầy duyệt nội dung batch.** Sau duyệt, việc còn lại là commit (em chưa commit theo lệnh) — gồm 1 dòng vá Drive ở trên.
- Không có blocker trong phạm vi batch.
