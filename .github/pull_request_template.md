## Tóm tắt thay đổi
- [ ] Mô tả ngắn gọn crate/module đã thêm hoặc sửa.

## Checklist 13 Quy tắc Senior Rust & Quy chuẩn Repo
- [ ] Đã cập nhật mục **Lịch sử thay đổi** trong `README.md` (bắt buộc trước khi push/merge).
- [ ] `cargo fmt --all -- --check` PASS.
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` PASS (0 warnings).
- [ ] `cargo test --workspace` PASS (đủ edge cases: empty, single, large, invalid).
- [ ] Không dùng `unwrap()` / `panic!()` / `todo!()` trong code production (`src/`).
- [ ] Mọi `.clone()` mới đều có `// CLONE_REASON:` và mọi `unsafe` đều có `// SAFETY:`.
- [ ] Nếu sửa struct chia sẻ với Remotion: đã xác minh `ts-rs` export (`izumi pipeline export-ts`).
