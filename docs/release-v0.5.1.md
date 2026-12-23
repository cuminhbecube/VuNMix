## Có gì mới

- Thêm **Focus, Fader, Cassette, Dot Grid, Duo, Scope, Dial và Queue**. Tổng cộng có 16 giao diện điều khiển. Giữ nguyên 8 mã giao diện cũ và 16 mặt đồng hồ.
- Trong **Device → Appearance**, chọn ảnh để xem chi tiết 7 màn hình. Dùng **All** để quay lại và **Follow device** để dùng lựa chọn lưu trên thiết bị. Bấm **Save settings** để xác nhận. Khi thiết bị đang ngủ hoặc hiển thị đồng hồ, giao diện mới chờ đến lúc trở về màn điều khiển.
- Thêm Graphite, Light và High contrast ở **Settings → Desktop colors**. Màu chỉ áp dụng trên Windows.

## Đã sửa

- Kéo thanh âm lượng rồi bấm Mute giữ đúng trạng thái tắt tiếng. Chặn thao tác trên phiên âm thanh trùng định danh. Giới hạn ID giao tiếp để tránh điều khiển nhầm khi có nhiều phiên.
- Lưu giao diện không ghi đè cổng COM đã chọn bằng cổng tự dò. Ngừng đồng bộ giao diện với cổng cũ khi đổi cổng. Nếu ghi cấu hình lỗi, giữ bản nháp để thử lại.
- Xem thử LED dùng chung màu và độ sáng đang chỉnh. Firmware giữ dữ liệu xem thử trong RAM tối đa 10 giây sau lần chỉnh cuối. Bản xem thử không chứa thông số đồng hồ.
- Sửa VU trong App và hai kênh Game trên 7 mẫu ngoài Classic. Mức VU hiển thị độc lập với âm lượng đặt.

## Cập nhật

Cập nhật cả app Windows và firmware lên **v0.5.1** để dùng đủ 16 mẫu. Firmware v0.5.0 vẫn dùng 8 mẫu cũ. Trước khi hạ về v0.5.0, lưu một mẫu ID 0–7 bằng app mới. Cấu trúc SETTINGS 19 byte và giao thức USB P=1 được giữ nguyên.

Chọn Setup để cài Windows hoặc Portable để chạy sau khi giải nén. Tệp firmware BIN dành cho cập nhật ứng dụng trên thiết bị. Gói Firmware Full chứa các phân vùng để nạp đầy đủ. Đối chiếu các tệp đã tải với SHA256SUMS.txt.

Kiểm thử tự động bao gồm Windows, giao thức C++, LVGL, đóng gói và build ESP32-S3. Chưa xác minh trên bo mạch vật lý, màn ST7789 hoặc thiết bị âm thanh thực tế.
