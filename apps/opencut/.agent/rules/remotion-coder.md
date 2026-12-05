---
description: Luật repo cho vai Coder khi viết cảnh Remotion (custom_scenes, make_visuals). Ghi đè các hướng dẫn render/studio của skill Remotion. Áp dụng cùng video-pipeline.md.
---

# Remotion cho vai Coder

Áp dụng khi viết `lessons/<ten>/custom_scenes/<Component>.tsx` (lane `creative`) hoặc khi cần đọc API Remotion để hiểu `scripts/vislib/` và `apps/intro/src/lesson/`. Quy trình gốc vẫn là `video-pipeline.md`. Director không cần đọc file này.

## Đọc gì

Skill Remotion nằm trong `.claude/skills/` (bản upstream 4.0.548, đồng bộ từ `remotion-dev/remotion/packages/skills`). Bắt đầu từ `.claude/skills/remotion-markup/SKILL.md`, rồi mở đúng file theo nhu cầu:

- Thời gian và chuyển cảnh: `timing.md`, `timing-props.md`, `sequencing.md`, `transitions.md`, `multi-scene-video.md`
- Cấu trúc và tham số: `compositions.md`, `parameters.md`, `calculate-metadata.md`
- Chữ và ảnh: `text-highlights.md`, `measuring-text.md`, `measuring-dom-nodes.md`, `images.md`
- Hiệu ứng và âm thanh: `effects.md`, `lottie.md`, `audio.md`, `sfx.md`

Không đọc các skill `remotion-render`, `remotion-studio`, `remotion-create`, `remotion-saas`, `remotion-upgrade`, `remotion-license`, `remotion-docs`, `remotion-captions`, `remotion-multimedia`. Render, preview và dựng project do `pipeline/4_build.py` đảm nhiệm. Caption và âm thanh đã có `L.audio.word` và `Captions.tsx`.

## Luật repo ghi đè skill

1. **Không render, bundle hay mở Studio bằng lệnh của Remotion** (`npx remotion render`, `remotion bundle`, `remotion studio`). Preview và render chỉ qua `python pipeline/4_build.py lessons/<ten> --stage preview` và `python pipeline/4_build.py lessons/<ten>`.
2. **Không cài thư viện trong thư mục con.** Thư viện cài một lần ở gốc repo (`CLAUDE.md` mục 7). Phiên bản Remotion đang ghim trong `apps/opencut/package.json` và `apps/opencut/apps/intro/package.json`.
3. **Không dùng mã màu cứng.** Lấy màu từ `DESIGN.md` và `custom-kit.ts`.
4. **Không đặt giây hay frame cứng.** Mốc thời gian lấy từ cue, `anchor`, `cue_start`, `L.audio.span` hoặc `L.audio.word`.
5. **Không viết `.visuals.json` bằng tay.**
6. **Không đọc** `y-tuong.md`, `doi-chieu.md`, `docs/KICH-BAN-Y-TUONG-VIDEO.md` và mục lịch sử README, như quy định hiện có của vai Coder.
7. **Chỗ không chắc:** ghi vào `build/cau-hoi-coder.md`, không tự đoán.
8. **Thành phần mới** phải đủ "Định nghĩa xong" trong `video-pipeline.md`: đấu vào lesson, có trong `scripts/vislib/CATALOG.md`, và `python scripts/test_assets.py` đạt. Thử nghiệm làm trong `workspace/style_clones/`.
