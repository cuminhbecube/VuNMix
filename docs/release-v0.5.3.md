## Hiệu chỉnh trực tiếp trên thiết bị

Firmware v0.5.3 tự nhận chiều trục, đảo trục, độ lệch, tỉ lệ và độ nghiêng nhỏ của tấm cảm ứng CST816S. Không cần sửa mã nguồn hoặc build lại khi đổi hướng cảm biến.

1. **Giữ phím M trong 3 giây** rồi thả. Đây là phím Navigate/Edit ở giữa hàng trên. Khi chưa kết nối app PC, có thể chạm màn hình chờ để mở **INPUT TEST**, sau đó chạm **Calibrate**.
2. Chạm lần lượt các dấu cộng ở bốn góc, sau đó ở tâm. Giữ yên một ngón đến khi dấu cộng chuyển sang xanh rồi nhấc tay. Nếu kiểm tra không đạt, máy yêu cầu đo lại.
3. Trên màn hình **Check touch position**, di ngón tay trên lưới để kiểm tra dấu chấm. Chọn **Save** hoặc bấm **M**. Chờ dòng **Calibration saved** trước khi tắt nguồn.

Có thể dùng **Retry** hoặc phím **−** để đo lại. Bấm **N** để hủy. Sau 90 giây không thao tác, máy thoát mà không lưu. Để trở về cách ánh xạ mặc định, vào hiệu chỉnh rồi bấm **P** và xác nhận bằng **M**.

Máy lưu kết quả trong bộ nhớ NVS riêng trên ESP32-S3 và tự nạp khi khởi động. Cấu hình cũ được giữ dự phòng. Phím M khi nhấn ngắn thực hiện chức năng cũ lúc nhả phím, tránh chọn nhầm nguồn khi đang giữ để hiệu chỉnh.

## Cập nhật

Dùng bản Windows Setup hoặc Portable và tệp Firmware BIN để cập nhật máy đang sử dụng. Firmware Full dành cho nạp đầy đủ. Xóa toàn bộ flash hoặc phân vùng NVS sẽ xóa dữ liệu hiệu chỉnh. Các tệp đi kèm có mã kiểm tra trong SHA256SUMS.txt.

Bản này giữ nguyên giao thức USB P=1, cấu hình SETTINGS 19 byte, 16 giao diện và 16 mặt đồng hồ. Bộ kiểm thử dùng cảm biến và bộ nhớ mô phỏng, cùng bộ dựng hình LVGL thật. Chưa xác minh thao tác ngón tay và chu kỳ tắt nguồn trên bo vật lý.
