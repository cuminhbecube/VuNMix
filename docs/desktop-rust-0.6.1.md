# VuNMix Desktop 0.6.1 cho Windows x64

Đây là bản cập nhật ứng dụng PC. Thiết bị đang dùng firmware 0.5.3 giữ nguyên cấu hình, 16 giao diện, 16 mặt đồng hồ và dữ liệu hiệu chỉnh cảm ứng. [Tải bộ cài hoặc portable](https://github.com/cuminhbecube/VuNMix/releases/tag/v0.6.1).

## Nâng cấp

1. Hoàn tất mọi thao tác ghi firmware trước khi cài. Sao lưu thư mục `%LOCALAPPDATA%\VuNMix` nếu cần.
2. Từ **Python 0.5.3**, chọn **Check app update** tại khay hệ thống. Đồng ý khi ứng dụng hỏi cài đặt và xác nhận hộp thoại Windows. Bản cũ chạy trình cài đặt trước khi thoát. Trình cài mới chờ ứng dụng thoát trong tối đa 45 giây và từ chối cài khi đang ghi firmware.
3. Từ **Rust 0.6.0**, mở **Updates → Check for updates → Download 0.6.1 → Install and exit**. Khi bản cũ tắt kiểm tra nền, bước kiểm tra bằng tay là cần thiết. Bản cũ mở trình cài đặt có giao diện, chọn khởi chạy ở bước cuối.
4. Khi cài thủ công, chọn **Exit** ở khay hệ thống trước. Nếu dùng portable, giải nén toàn bộ thư mục, giữ `espflash.exe` cạnh `VuNMix.exe`. Mở đúng **VuNMix Desktop (Rust)**. Bộ cài không xóa ứng dụng Python.
5. Xác nhận phiên bản PC 0.6.1, firmware 0.5.3 và cổng ở **Overview**. Bật **Settings → Check for new desktop versions** nếu muốn nhận thông báo. Lưu bằng **Save settings**. Khi có phiên bản mới, người dùng xác nhận tải và cài. Tùy chọn cập nhật firmware độc lập với cập nhật PC.

## Cấu hình và phục hồi

- Để giữ thiết lập của 0.6.0, vị trí cấu hình vẫn là `%LOCALAPPDATA%\VuNMix\rust-preview`. Tệp Rust đã có được ưu tiên. Khi chưa có, lần đầu lấy dữ liệu từ thư mục cha và giữ bản sao `.pre-rust`. Trên lần nhập từ Python, ứng dụng tắt tự ghi firmware. Hồ sơ v1 cần chủ động bật lại chuyển tự động theo ứng dụng và theo chế độ.
- Tệp hỏng được sao lưu trong thư mục `backups`. Khi thấy cảnh báo, chọn **Show backups** để xem bản gốc. Có thể sửa tệp gốc rồi khởi động lại hoặc chọn **Use recovered settings** để chấp nhận giá trị phục hồi. Kiểm tra **Audio** trước khi bật lại tự động hóa.
- **Updates → Backup settings** xuất cấu hình PC đã lưu. **Changelog** mở lịch sử phát hành. **Audio** quản lý ứng dụng yêu thích kể cả khi đã đóng. **Device** hỗ trợ xem lớn, làm mới và gửi lại thiết lập đã lưu.
- Trình ghi kiểm tra đúng thiết bị và ảnh ứng dụng ESP32-S3. Đổi cổng hoặc thay bo trong lúc xác nhận thì chọn lại. Khi cần phục hồi ROM, chỉ dùng bo đã có số sê-ri được ghi nhớ. Không chọn ảnh toàn bộ flash. Các lần ghi có tệp nhật ký riêng trong thư mục log.
- Để quay về Python, thoát Rust rồi mở lại Python. Đặt lại tùy chọn khởi động cùng Windows trong bản muốn dùng. Dữ liệu Rust không tự ghi ngược sang Python.

## Kiểm thử và giới hạn

[Windows Rust CI](https://github.com/cuminhbecube/VuNMix/actions/workflows/desktop-rust.yml) kiểm tra mã Rust, mô phỏng kết nối và OBS, đối chiếu ảnh đồng hồ, khởi động giao diện, nhập dữ liệu, kiểm tra hai bộ lọc phiên bản cũ và thử bộ cài trên máy dùng một lần. Máy CI không thay thế [kiểm thử phần cứng](hardware-qa-matrix.md). Khi báo lỗi, dùng **Settings → Copy diagnostics**, ghi thêm phiên bản Windows, thiết bị âm thanh và bước tái hiện.

Bản phát hành PC cần tag `v0.6.1` trên kênh ổn định, bộ cài `VuNMix-Windows-Setup-0.6.1.exe`, gói ZIP portable và `SHA256SUMS.txt`. Giữ [firmware 0.5.3](https://github.com/cuminhbecube/VuNMix/releases/tag/v0.5.3) tại bản phát hành gốc.
