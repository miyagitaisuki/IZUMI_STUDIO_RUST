# Hướng dẫn cho phiên làm việc trong repo này

1. **Đọc [README.md](README.md) trước**, cả mục "Lịch sử thay đổi". Đọc [docs/RESEARCH.md](docs/RESEARCH.md) nếu
   định đổi kiến trúc (vì sao Izumi được thiết kế như vậy).
2. **Sau mỗi thay đổi, ghi vào "Lịch sử thay đổi" trong README.md**: ngày, nội dung, PR hoặc commit. Không ghi "Chưa commit" (dễ lỗi thời): ghi hash sau khi commit. Số liệu hiện tại chỉ cập nhật ở mục "Số liệu hiện tại" của README này.
3. Không commit, push, merge hay publish khi người dùng chưa yêu cầu rõ.
4. **Chỉ dùng thư viện chuẩn của Python** (>= 3.10) trong `izumi/` và `tests/`. Không thêm dependency.
5. **Hub không chứa logic nghiệp vụ.** Dựng video, tạo giọng, sinh ảnh nằm trong repo của từng dịch vụ.
   Izumi chỉ: biết dịch vụ ở đâu, bật/tắt, gom số liệu, chuyển lời gọi.
6. **Không thêm đường nào cho agent tự đăng video.** Giữ mẫu chặn `*publish*`, `*upload*` của MCP gateway;
   hub không tự gắn token của lesson_jobs.
7. Khi một repo trong hệ sinh thái đổi cổng, lệnh chạy, health route hay cách chạy MCP server, sửa
   `DEFAULT_SERVICES` trong `izumi/registry.py` và chạy test.
8. Test: `python -m unittest discover -s tests -t .` (dùng dịch vụ giả, không cần repo thật).
