# Hướng dẫn cho mọi agent (Antigravity, Codex, Claude...)

Mọi agent làm việc trong repo này theo **cùng một bộ luật**, dù chạy bằng công cụ nào. Phần "Quy tắc repo" bên dưới
được sinh từ `CLAUDE.md` (nguồn sự thật); các phần còn lại áp dụng cho mọi agent. Hai bên có mâu thuẫn thì theo
`CLAUDE.md`.

- Repo làm việc là thư mục chứa file này (`IZUMI_STUDIO_RUST`). Các repo cũ (`OPENCUT`, `IMEJI`, `IMEJI_IZUMI`,
  `textts`, `line_cut`) đã đóng băng hoặc chỉ nhập một chiều: xem quy tắc 4 bên dưới, không đọc để lấy quy trình.
- **Việc đầu tiên của mỗi phiên:** đọc `README.md` (mục "Lịch sử thay đổi", "Trạng thái nhập", "Việc tiếp theo").
- Làm việc trong thư mục nào thì đọc `README.md`/`CLAUDE.md`/`AGENTS.md` của thư mục đó.
- **Làm video bài giảng:** chỉ theo `apps/opencut/.agent/rules/video-pipeline.md`.
- **Không tạo pipeline mới khi người dùng chưa cho phép rõ.** Pipeline gồm: quy trình, workflow, skill hay tài liệu các
  bước thứ hai, script/lệnh dựng video mới, hoặc đường render đi vòng qua `izumi pipeline build`. Thiếu bước thì nêu ra và
  xin phép; không tự viết đường khác. Quy trình duy nhất: `apps/opencut/.agent/rules/video-pipeline.md`.

## Quy tắc repo

<!-- BEGIN:CLAUDE-RULES (sinh từ CLAUDE.md bằng .github/scripts/sync_agent_rules.sh, không sửa tay) -->

**Repo này là gì:** `IZUMI_STUDIO_RUST` — lõi điều phối Izumi Studio viết lại bằng Rust (mục tiêu: một file `izumi.exe`, không cần Python runtime cho lõi). Đang chuyển dần từ `IMEJI_STUDIO`; dây chuyền sản xuất video hiện tại vẫn chạy được trong lúc chuyển.

**Ranh giới hiện tại:**
- **Rust (Cargo workspace, `crates/`):** `izumi-cli` (binary `izumi`), `izumi-hub` (:8700, GPU Lease), `izumi-gate` (gate Director & Coder), `izumi-pipeline` (nhạc trưởng build, `ts-rs`), `izumi-db` (SQLite WAL), `izumi-media` (FFmpeg), `izumi-mcp`, `izumi-sync` (Drive). Thêm `apps/izumi-ui` (Tauri v2).
- **Python / JS còn sống, sửa trực tiếp ở đây:** `apps/opencut/` (Remotion, `vislib`/gate legacy, `whisper_sidecar.py`), `packages/izumi_blender/`, `services/imeji/`, `services/textts/` (xem quy tắc 4). Lõi điều phối (`hub/`, `4_build.py`, `opencut_ptc.py`, `2b_gen_assets.py`) đã cắt hẳn sang `izumi.exe`.
- **Lộ trình và trạng thái:** `docs/LO-TRINH-RUST.md` (9 chặng, bảng "Tiến độ"), `README.md` (mục "Việc tiếp theo").

**Lệnh Rust chuẩn** (chạy từ gốc repo; Windows có thể dùng `tools/review.ps1`):
`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
`RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`, `cargo deny check`. Toolchain ghim ở `rust-toolchain.toml` (1.98.1).

1. **Đọc [README.md](README.md) trước**, cả mục "Lịch sử thay đổi", "Trạng thái nhập" và "Việc tiếp theo".
2. **Sau mỗi thay đổi, ghi vào "Lịch sử thay đổi" trong README.md**: ngày, nội dung, commit (không ghi "Chưa commit": ghi hash sau khi commit). **Mọi PR trước khi push và merge BẮT BUỘC phải cập nhật mục "Lịch sử thay đổi" (kèm hash/tóm tắt) trong `README.md` gốc (và `apps/opencut/README.md` nếu có thay đổi trong OpenCut).** **Đồng bộ lên Google Drive (`IZUMI-STUDIO-GEMINI`):** sau mọi thay đổi liên quan đến rule, preset, mẫu bài hoặc quy trình video (cho Nagi (Gemini App)), chạy `workspace/gemini-drive-pack/build_pack.ps1` rồi `workspace/gemini-drive-pack/upload_pack.ps1 -Update` để đẩy lên Drive ngay.
3. Không commit, push, merge hay publish khi người dùng chưa yêu cầu rõ.
4. **Thư mục còn đồng bộ từ repo cũ: không sửa ở đây** (`packages/line_cut/`). Sửa ở repo cũ
   (`D:\AI\LINE_OPEN\line_cut`) rồi chạy `python tools/import_repos.py`.
   **Đã chuyển hẳn, sửa trực tiếp ở đây:** `hub/` (P0), `apps/opencut/`, `services/imeji/` và `services/textts/`
   (2026-11-25, `docs/archive/CUTOVER-2026-11.md`). Repo cũ `D:\AI\OPENCUT`, `D:\AI\IMEJI`, `D:\AI\IMEJI_IZUMI`, `D:\AI\ttts\textts`
   đã đóng băng: không sửa ở đó.
5. Mỗi thư mục đã nhập vẫn có `README.md`/`CLAUDE.md` riêng: khi làm việc trong thư mục nào thì đọc và
   theo quy tắc của thư mục đó.
6. `hub/` và `tools/` chỉ dùng thư viện chuẩn của Python.
   Luật ai được gọi ai giữa các tầng (`services` không import hub, `apps` không import code dịch vụ, `apps` chỉ gọi hub
   qua `izumi_client.py`) và bảng core/beta/lab/deprecated: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). CI kiểm
   bằng `crates/izumi-gate/tests/repo_arch.rs`.
7. Thư viện JS/TS cài một lần ở gốc repo (`bun install`, bun workspace: `apps/opencut/apps/intro` +
   `packages/line_cut`, một bản `remotion`/`react`). Không chạy `bun install` hay `npm install` trong thư mục con.
8. Chạy dịch vụ qua Izumi (`izumi hub dashboard --up` hoặc `izumi hub start`), để mọi dịch vụ nhận đúng biến `*_URL` và đường dẫn dùng chung.
   Lưu ý vận hành (đã gặp 2026-12-09): `izumi pipeline assets2b` xin GPU lease ở `http://127.0.0.1:8700/gpu/acquire`, route này chỉ có ở `izumi hub up`, **không có ở `izumi hub dashboard`** (trả 404). Khi cần `assets2b`, chạy `izumi hub up` rồi bật `imeji_v2` (:8002) song song. Dịch vụ do `hub start` bật có thể chết khi shell gọi nó kết thúc: giữ bằng tiến trình nền sống suốt phiên. Nếu `izumi` báo `no such column: lesson_code` thì `apps/opencut/workspace/opencut.db` (file git bỏ qua) còn schema `scene_cache` cũ: sao lưu rồi dời đi để `izumi-db` tạo lại.
9. **Danh mục lệnh (P4):** mọi chức năng của dịch vụ là một lệnh qua MCP gateway (`izumi hub mcp`); script OpenCut
   gọi `izumi_client.call("<lệnh>", {...})`, không viết client HTTP mới. Thêm endpoint FastAPI thì ghi `summary=`
   (mô tả cho AI); `izumi hub contracts` phải 0 lệch. QBank là app ngoài, không thuộc Izumi.
10. **Video bài giảng mới: phân vai Nagi (Gemini App) & Izumi:** Nagi (Gemini App) đảm nhiệm vai **Director** và **Coder** trên Drive (`IZUMI-STUDIO-GEMINI`). **Izumi (Antigravity)** chỉ kéo bài về, chạy gate, render, QC (`izumi pipeline build`), **upload backup video lên Drive `youtube` (`izumi sync backup apps/opencut/lessons/<ten>`, cần biến `GDRIVE_ACCESS_TOKEN`)**, rồi mới xác nhận đăng YouTube / Facebook sau khi thầy duyệt. Không viết thẳng `make_visuals.py` từ giáo trình. Chi tiết: `apps/opencut/.agent/rules/video-pipeline.md`.
    **Chạy vai tại máy:** khi thầy giao vai director/coder cho phiên Claude Code, dùng skill Local `.claude/skills/director/` và `.claude/skills/coder/` (SKILL.md + `references/`; chạy thật `izumi gate director`, `izumi pipeline assets2b --dry-run`, 4-Test Gate). Bản Cloud cho Nagi nằm ở `workspace/gemini-drive-pack/00_BAT-DAU/skills/`: sửa một bên thì rà bên kia cho khớp luật. Mọi `image_prompt`/`image_prompts`/`sfx_prompts` đặt trong `scenes[]` kèm `scene_id` (`asset_contract` chỉ là bảng kiểm đếm). `build/.approved_hash` là quyền duyệt của thầy: không tự ghi khi chưa được nói rõ.
11. **Không tạo pipeline mới khi người dùng chưa cho phép rõ.** Pipeline gồm: quy trình, workflow, skill hay tài liệu các bước thứ hai, script/lệnh dựng video mới, hoặc đường render đi vòng qua `izumi pipeline build`. Thiếu bước thì nêu ra và xin phép; không tự viết đường khác. Quy trình duy nhất: `apps/opencut/.agent/rules/video-pipeline.md`.
12. **Quản lý VRAM & 16GB RAM (không dùng Aoi / Ollama):** Dự án đã bỏ trợ lý cục bộ Aoi / Ollama (`Q5`). Trước khi chạy `izumi pipeline build` hoặc Blender, luôn ưu tiên CLI (`agy`) và tắt `imeji_v2` để nhường trọn VRAM + 16GB RAM cho render. Không chạy model local song song với render.
13. **Port hoặc đồng bộ luật giữa Python và Rust (gate Director và tương tự):**
    * Viết ca parity trước (`crates/izumi-gate/tests/parity/<ca>/storyboard.json`), sinh lại golden bằng `python tools/gen_gate_parity_golden.py`, rồi mới viết code Rust. Golden do gate Python sinh, không tự tay sửa.
    * Không nới test cho khớp code. Đổi kỳ vọng của test phải có đối chiếu với Python và ghi lý do trong PR.
    * Hàm chọn bộ luật (vd `looks_like_storyboard`) không được rơi về đường lỏng hơn khi thư mục có thêm file khác (vd `director_plan.*`): vi phạm của các bộ luật được cộng lại.
    * Hằng số chép tay từ Python phải có test drift so với `crates/izumi-gate/tests/parity/python_constants.json`.
    * CI chạy `python tools/gen_gate_parity_golden.py --check` và đỏ nếu golden đã commit lệch gate Python.
    * **Schema chung:** `schemas/storyboard.schema.json` được xuất từ Pydantic bằng `python tools/gen_storyboard_schema.py` (không sửa tay; CI chạy `--check`). Đổi mô hình `Storyboard`/`StoryboardScene` thì sinh lại schema. Test `crates/izumi-gate/tests/schema_bridge.rs` buộc Rust không bao giờ lỏng hơn schema (thêm trường mới thì gõ kiểu cho nó trong `SceneSpec`/`StoryboardFile`, đừng nhét vào `extra`). Schema chỉ diễn đạt cấu trúc; luật liên trường vẫn do gate và parity giữ.
14. **Mọi agent theo cùng một bộ luật (Claude, Antigravity, Codex...):** `AGENTS.md` (Antigravity/Codex tự đọc) chứa phần "Quy tắc repo" được **sinh từ file này**, kèm quy tắc Rust R1–R13 và quy trình làm việc chuẩn. Sửa `CLAUDE.md` xong phải chạy `bash .github/scripts/sync_agent_rules.sh` rồi commit cả `AGENTS.md`; CI chạy `--check` và đỏ nếu lệch. Luật mới áp dụng cho mọi agent thì ghi vào `CLAUDE.md` (nếu là quy tắc repo) hoặc phần Rust/quy trình của `AGENTS.md`, không chỉ nói miệng trong một cuộc trò chuyện.
15. **Báo cáo khi xong việc (mọi AI: Claude Code, Izumi/Antigravity, Nagi, Codex...).** Khi xong một việc, một PR hoặc
    hết phiên, báo cáo cho thầy theo mẫu ở `docs/LO-TRINH-RUST.md` mục 6: chặng/mục, đã xong, kiểm chứng (lệnh và kết
    quả thật), chưa xong/lệch, **bước tiếp theo** (1–3 việc cụ thể, đánh dấu ⚠️ việc cần thầy duyệt). Cập nhật bảng
    "Tiến độ" (mục 7) của file đó trong cùng PR. Lộ trình chuyển sang Rust: `docs/LO-TRINH-RUST.md`.
16. **Viết, sửa hoặc review mã Rust: luôn dùng skill `rust-skills`** (Claude Code: gọi skill trước lần sửa/review
    `.rs` hoặc `Cargo.toml` đầu tiên của việc). Agent không có skill này theo quy tắc Rust R1–R13 trong `AGENTS.md`.
    Repo này là dự án Rust: quy tắc áp dụng cho mọi crate trong `crates/` và `apps/izumi-ui`.
17. **Màu đồ hoạ video (SSOT, chốt 1A + 2A):** nguồn duy nhất là object `C` trong
    `apps/opencut/apps/intro/src/lesson/theme.tsx` và `apps/opencut/DESIGN.md` (mục 2.1, 3.3, 3.6); không tạo bảng
    token HEX thứ hai.
    * Không viết hex ngoài bảng và không dùng nền cam, ấm toàn khung (gây lỗi "nền cam chữ đỏ").
    * Điểm ngữ pháp (`[[...]]`, `EC-01`) dùng xanh: ô `navy` đặc chữ trắng (trên nền navy đảo thành ô `sky`). Điểm ngữ pháp không dùng đỏ.
    * Đỏ là mực chấm bài kiểu Nhật (dấu "Đúng!", ○, khoanh, chỉ dòng đang giảng) và lỗi sai (`×`): không đổi
      các dấu đỏ sẵn có sang xanh.
    * Pill màu nóng (`EC-03`, `EC-05`) chiếm ≤ 10% vùng an toàn, luôn kèm ký hiệu (`×`, `○`/`✓`, `▲`).

18. **Upload YouTube: dùng lệnh API v3 (resumable), không đăng qua trình duyệt** (từ bài #2). Repo chưa có lệnh `izumi`
    để đăng (`crates/izumi-sync/src/publish.rs` mới là thư viện). Tạm dùng script cũ ở bản clone
    `C:\Users\miyag\IZUMI_STUDIO_RUST` (đã gỡ khỏi repo này ở Chặng 8; không chép lại vào repo). Chạy trong thư mục bài:
    ```powershell
    python C:\Users\miyag\IZUMI_STUDIO_RUST\apps\opencut\scripts\publish_youtube.py <ten>.final.mp4 --client $HOME\.opencut\client_secret.json --title "<tiêu đề>" --description-file <ten>.description.txt --captions <ten>.srt --thumbnail <ten>.thumb.png --tags "日本語,JLPT" --qc-report <ten>.final.qc-video.json --privacy public
    ```
    Short: dùng `<ten>.short.final.mp4`, `<ten>.short.description.txt` và báo cáo QC của Short, thêm `--short`; hẹn giờ bằng `--publish-at <ISO 8601 có múi giờ>`.
    **Short không đặt thumbnail riêng** (không truyền `--thumbnail`).
    Thêm `--dry-run` để xem metadata trước. Cần OAuth client "Desktop app" (YouTube Data API v3) ở
    `C:\Users\miyag\.opencut\client_secret.json` (không commit, không chép nội dung vào repo hay chat);
    token ở `~/.opencut/youtube_token.json` (đổi sang OAuth client khác mà bị báo lỗi làm mới token thì đổi tên file token rồi chạy lại: trình duyệt mở một lần để cấp quyền).
    * **Tiêu đề (chuẩn vidIQ, chốt 2026-12-11, thay Option A cũ):** đưa điều người xem học được lên đầu bằng tiếng Việt, sau đó mới tên giáo trình + số bài (ví dụ `Thể て trong 11 phút: 〜てください・〜ています | Minna no Nihongo Bài 14`); series `【TRY! N2】`, `【Minna no Nihongo】`,
      `【Tiếng Nhật thương mại】` (loạt thương mại dùng `Chương <N> ①` thay `Bài X`). Từ khóa tiếng Việt nằm trong ~60 ký
      tự đầu (ưu tiên từ khóa có lượt tìm: `Minna no Nihongo`, `học tiếng Nhật`, `JLPT N2`), không gắn đuôi `| Tiếng Nhật cho người Việt`; script cắt tiêu đề ở 100 ký tự.
    * **Mô tả:** video dài phải có "Cách học hiệu quả:", "Những việc không nên làm", "Giấy phép và ghi công" (thiếu thì
      script chặn). Short phải có giới thiệu mẫu câu và ví dụ, dòng
      `Dự án: dạy tiếng Nhật bằng tiếng Nhật cho người Việt (OpenCut IMEJI).` và "Giấy phép và ghi công".
    * **Phụ đề:** `<ten>.srt` do `izumi pipeline build` sinh (mỗi mục một dòng Nhật, một dòng Việt), đăng với
      `--caption-lang ja` (mặc định).
    Vẫn theo mục 3 và 10: thầy duyệt, sao lưu Drive trước, rồi mới đăng.

<!-- END:CLAUDE-RULES -->

## Quy tắc viết Rust R1–R13 (áp dụng cho mọi mã Rust mới và mọi câu trả lời về Rust)

R1. **Không bịa API.** Không chắc một hàm, kiểu hay thuộc tính có tồn tại thì viết đúng câu `KHÔNG CHẮC API NÀY TỒN TẠI`
   và kiểm bằng cách biên dịch hoặc đọc tài liệu, không đoán.
R2. **Luôn đưa đủ `Cargo.toml`** (mục dependencies cần thiết, kèm feature) khi thêm hoặc đổi thư viện.
R3. **Không `unwrap()`, `expect()`, `panic!`, `todo!`, `unimplemented!` trong code production** (`src/` của lib/bin).
   Ngoại lệ phải có lý do ghi bên cạnh (vd regex hằng đã biết hợp lệ). Test thì được dùng. CI chạy clippy
   `-D clippy::unwrap_used -D clippy::panic -D clippy::todo -D clippy::unimplemented` trên lib/bin.
R4. **Mỗi `.clone()` trong `src/` phải có `// CLONE_REASON: <vì sao không mượn được>`.** CI (`check_rust_guardrails.ps1`)
   đỏ nếu thiếu.
R5. Ưu tiên `&str`, `&[T]` thay cho `String`, `Vec<T>` khi chỉ đọc; soát lại các chỗ cấp phát.
R6. **Báo cáo sở hữu cho từng hàm mới:** Ownership / Borrowing / Allocation / Clone / Độ phức tạp.
R7. Lỗi dùng `Result` với `thiserror` (thư viện) hoặc `anyhow` (bin); không dùng `String` làm kiểu lỗi.
R8. **Không `std::thread::sleep` hay I/O chặn trong async.** Việc chặn chạy qua `tokio::task::spawn_blocking` và nói rõ
   vì sao. CI chặn `thread::sleep` trong `src/`.
R9. **Chỉ dùng `Arc<Mutex<_>>` khi giải thích được:** vì sao cần trạng thái chia sẻ, vì sao không dùng channel, rủi ro
   deadlock và cách tránh.
R10. **Mỗi `unsafe` phải có `// SAFETY:`** nêu điều kiện đảm bảo an toàn (CI kiểm).
R11. **Test đơn vị kèm ca biên:** rỗng, một phần tử, lớn, không hợp lệ. Sửa lỗi thì thêm test tái hiện lỗi trước.
R12. **Tự soát 3 vòng trước khi giao,** rồi sửa: (1) logic, (2) ownership/borrow, (3) hiệu năng/cấp phát/clone.
R13. **Định dạng câu trả lời khi viết mã:** Thiết kế / Cargo.toml / Code / Tests / Ownership Report / Self Review /
    Phiên bản cuối.

## Quy trình làm việc chuẩn (mọi agent làm giống nhau)

- **Đừng tự commit, push, merge hay publish.** Chỉ làm khi người dùng yêu cầu rõ (quy tắc repo 3). Một lần cho phép push
  không có nghĩa là được merge.
- **Trước khi báo xong,** chạy đủ và báo trung thực kết quả (đỏ thì nói đỏ, bước nào bỏ qua thì nói bỏ qua):
  `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
  `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`; Python: `ruff check .`; luật tầng repo: `cargo test -p izumi-gate --test repo_arch`.
  Trên Windows có thể chạy gọn bằng `tools/review.ps1`.
- **Sau khi commit,** ghi hash vào "Lịch sử thay đổi" của `README.md` (quy tắc repo 2); không ghi "Chưa commit".
- **PR:** mở bản nháp (draft), điền mẫu `.github/pull_request_template.md`, merge bằng merge commit (không squash) để hash
  trong README còn đúng. PR xếp chồng thì ghi rõ thứ tự merge.
- **Không nới test cho khớp code.** Đổi kỳ vọng của test phải đối chiếu với nguồn (vd gate Python) và ghi lý do trong PR
  (quy tắc repo 13: parity Rust ↔ Python).
- **Đổi mô hình `Storyboard` bên Python thì sinh lại schema** (`python tools/gen_storyboard_schema.py`) và golden
  (`python tools/gen_gate_parity_golden.py`); CI kiểm `--check`.
- **Sửa `CLAUDE.md` thì chạy `bash .github/scripts/sync_agent_rules.sh`** để cập nhật phần "Quy tắc repo" ở trên.
- Cần thứ chỉ máy người dùng có (GPU, AivisSpeech, ComfyUI, Drive) thì nói rõ cần gì, đừng giả lập kết quả.
