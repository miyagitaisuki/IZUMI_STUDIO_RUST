# Watcher: tiến trình imeji_v2 ẩn (run_imeji_v2.ps1)

- Mục đích: báo thầy khi tiến trình PowerShell ẩn chạy
  `services/imeji/deploy/run_imeji_v2.ps1` sống lại (nó chiếm GPU/VRAM và
  pipeline render yêu cầu tắt trước khi render).
- Cơ chế: cron `monitor` chạy `scripts/watch_imeji.py` mỗi 30 phút.
  Script chỉ in một dòng định mệnh (`imeji:present` / `imeji:absent`),
  không timestamp để monitor so sánh được.
- Chỉ nhắn thầy khi chuyển `absent` → `present`. Mọi trường hợp khác im lặng.
- Không tự tắt tiến trình (quy tắc repo: không tắt tiến trình của thầy).
- Lần cuối đổi trạng thái: 2026-12-11 18:54 +07 — chuyển `absent` → `present` (tiến trình ẩn sống lại, đã nhắn thầy theo quy tắc).
