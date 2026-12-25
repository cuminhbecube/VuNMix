# VuNMix Desktop 0.6.2 cho Windows x64

Bản 0.6.2 cập nhật ứng dụng PC. Firmware tương thích vẫn là [0.5.3](https://github.com/cuminhbecube/VuNMix/releases/tag/v0.5.3). Bo đang chạy 0.5.3 giữ nguyên cấu hình cảm ứng, 16 mặt đồng hồ và 16 mẫu hiển thị.

## Nâng cấp

- Python 0.5.3 dùng mục **Check app update** trong khay hệ thống. Chấp nhận thông báo của ứng dụng và Windows khi cài.
- Rust 0.6.0 và 0.6.1 dùng **Updates → Check for updates → Download 0.6.2 → Install and exit**. Hoàn tất các bước trong bộ cài.
- Ứng dụng có thể tự kiểm tra nếu đã bật tính năng này. Với Rust, chọn **Settings → Check for new desktop versions → Save settings**. Kiểm tra nền và cập nhật firmware là hai tùy chọn riêng.
- Nếu cập nhật thủ công, thoát VuNMix từ khay hệ thống và dùng [bộ cài](https://github.com/cuminhbecube/VuNMix/releases/download/v0.6.2/VuNMix-Windows-Setup-0.6.2.exe). Nếu muốn tiếp tục chạy dạng portable, giải nén trọn [tệp ZIP](https://github.com/cuminhbecube/VuNMix/releases/download/v0.6.2/VuNMix-Windows-Portable-0.6.2.zip) vào thư mục riêng. Trình cập nhật tích hợp sẽ dùng bản cài đặt.
- Có thể đối chiếu mã SHA-256 với [SHA256SUMS.txt](https://github.com/cuminhbecube/VuNMix/releases/download/v0.6.2/SHA256SUMS.txt). Chờ thiết bị hoàn tất nếu đang nạp firmware.

## Dùng giao diện mới

- **Overview** hiển thị trạng thái USB, firmware, cấu hình âm thanh và đồng hồ. Điều chỉnh nhanh loa, mic hoặc ứng dụng và điều khiển phát nhạc ngay trên trang này.
- **Audio** chia thành **Mixer**, **Profiles** và **Media & OBS**. Dùng **Mixer** để chọn nguồn, thiết bị mặc định, Game Mixer hoặc ứng dụng yêu thích.
- **Clock** và **Device** có hai trang mẫu. Chọn **Preview** để xem từng chế độ màn hình thiết bị. Dùng **Save settings** để lưu thay đổi.
- **Settings** có ba bảng màu, cổng COM, khởi động cùng Windows và chẩn đoán. Khi cửa sổ hẹp, thanh bên tự thu gọn thành biểu tượng.

Cấu hình Rust vẫn nằm trong `%LOCALAPPDATA%\VuNMix\rust-preview`. Lần đầu chuyển từ Python, ứng dụng nhập cấu hình vào thư mục này và giữ các tệp cũ. Nếu từng dùng bản Rust, kiểm tra lại các lựa chọn đã lưu trong bản Rust.

## Phạm vi kiểm thử

Quy trình Windows kiểm tra mã Rust, nhập cấu hình, gói portable, cài đặt, nâng cấp và gỡ ứng dụng. Bộ kiểm tra giao diện dùng dữ liệu mẫu cho USB, âm thanh và OBS trên máy Windows của GitHub. Việc xác nhận bằng bo và thiết bị âm thanh vật lý cần thực hiện riêng.
