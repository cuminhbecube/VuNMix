# VuNMix Desktop 0.6.0 cho Windows x64

Ứng dụng Rust dùng giao thức v1 của firmware 0.5.3. Thiết bị đang ở 0.5.3 có thể kết nối trực tiếp. Không cần nạp lại firmware hoặc hiệu chỉnh lại màn hình để chuyển ứng dụng PC.

## Cài và dùng thử

1. Thoát VuNMix đang chạy bằng **Exit** ở khay hệ thống. Chỉ đóng cửa sổ vẫn giữ tiến trình chạy nền.
2. Trong [Windows Rust](https://github.com/cuminhbecube/VuNMix/actions/workflows/desktop-rust.yml), mở lần chạy thành công tương ứng với commit cần thử và tải artifact `VuNMix-Windows-0.6.0`. Nên so SHA-256 với `SHA256SUMS.txt` trước khi mở.
3. Chạy bộ cài riêng cho tài khoản Windows hoặc giải nén toàn bộ gói Portable. Giữ `espflash.exe` cạnh `VuNMix.exe` nếu cần cập nhật thiết bị.
4. Mở **Overview** để xem trạng thái. Nếu có nhiều bo, chọn cổng ở **Settings**, bấm **Save settings**. Bản Rust đọc danh tính USB và phải nhận được thông báo firmware đúng giao thức mới đồng bộ.
5. **Audio** hiển thị loa, microphone, ứng dụng và hai nguồn Game/Voice. Thanh âm lượng tác động ngay. Chỉ nút **Set default** hoặc thao tác xác nhận trên thiết bị mới đổi mặc định. Để chọn cặp A/B, dùng chế độ Game trên bo.
6. **Clock** có 16 mặt đồng hồ. **Device** có 16 giao diện với 7 màn xem trước mỗi mẫu. Dùng **Follow device** để tôn trọng lựa chọn trên bo. Bảng màu PC ở **Settings** độc lập với giao diện bo.
7. Để hiệu chỉnh cảm ứng, giữ M ba giây ở màn điều khiển, thả và chạm năm điểm. Firmware lưu dữ liệu trên bo. App PC không ghi hai khóa hiệu chỉnh.

## Chuyển dữ liệu

- Thư mục mới là `%LOCALAPPDATA%\VuNMix\rust-preview`. Bản đầu tiên đọc `config.json`, `profiles.json` và `audio_automation.json` ở thư mục cha khi chưa có bản riêng. Nếu thiếu cấu hình PC, ứng dụng còn kiểm tra cạnh tệp chạy. Tệp nguồn vẫn giữ nguyên và có bản sao đuôi `.pre-rust`. Lần nhập đầu tắt tự khởi động và hai tùy chọn tự cập nhật của bản Rust. Có thể bật lại từng mục trong **Settings**.
- Chọn **Capture mix** để tạo hồ sơ. Dùng **Edit profiles** và **Edit rules** để mở tệp quy tắc. Lưu xong bấm **Reload from disk**. Việc tự đổi hồ sơ theo ngữ cảnh và theo chế độ là hai tùy chọn độc lập.
- OBS dùng WebSocket v5 cùng nhóm biến môi trường `VUNMIX_OBS_HOST`, `VUNMIX_OBS_PORT`, `VUNMIX_OBS_PASSWORD`, `VUNMIX_OBS_MIC_INPUT`, `VUNMIX_OBS_DESKTOP_INPUT`. Chỉ dùng OBS trên máy cục bộ hoặc mạng tin cậy.
- **Copy diagnostics** sao chép tình trạng hiện tại. **Open log folder** mở thư mục chứa `vunmix.log`. Khi báo lỗi, ghi thêm bản Windows, cổng, phiên bản trên bo, chế độ hiển thị và cách lặp lại.
- Để quay lại, thoát bản Rust rồi mở app Python 0.5.3. Nếu đã đổi tùy chọn chạy cùng Windows, kiểm tra lại tùy chọn này trong bản muốn giữ. Dữ liệu mới không tự ghi ngược sang cấu hình cũ.

## Kiểm thử trước khi chuyển kênh ổn định

| Phần | Bằng chứng tự động | Phần cần thiết bị thật |
|---|---|---|
| USB và mixer | Dữ liệu chuẩn từ Python, tách gói, sai CRC, ID cũ, A/B độc lập, kết nối mô phỏng | H01–H05, USB thực, Bluetooth, đổi cổng, ngủ/thức và điều khiển nguồn âm thanh |
| Giao diện | So 16 mặt × 4 thời điểm, kiểm tra 112 cảnh và chụp cửa sổ Windows | H06, H10, H12–H18, thao tác thực tế và DPI trên Windows 10/11 |
| Cập nhật | Kiểm SHA-256, đọc cấu trúc ảnh 0.5.3 và từ chối tệp lỗi | H07, H08, H11 trên bo dự phòng, gồm phục hồi ROM |
| Độ bền | Kiểm tra khởi động và tắt app | H09, đo CPU, RAM, luồng và handle sau 24–72 giờ |

Bản 0.6.0 dùng bộ cài và thư mục riêng để thử nghiệm. Tệp Windows được tạo bằng quy trình CI riêng. Giữ kênh cập nhật ổn định 0.5.3 trong khi chờ [nghiệm thu trên phần cứng](hardware-qa-matrix.md).

## Đo hiệu năng trên cùng máy Windows

Chỉ mở một phiên bản tại mỗi lần đo. Dùng cùng cổng USB, bo 0.5.3, đầu ra âm thanh, ứng dụng đang phát và chế độ nguồn. Đặt cửa sổ vào trạng thái cần đo rồi chạy từ PowerShell trong thư mục `desktop-rs`.

```powershell
.\measure.ps1 -Minutes 10 -IntervalSeconds 5 -Output rust-tray.csv
.\measure.ps1 -Minutes 1440 -IntervalSeconds 60 -Output rust-24h.csv
```

Lặp lại bài 10 phút khi thu khay, mở mixer và mở Game A/B. Đổi tên tệp theo phiên bản và trạng thái thử. Với bài H09, đo đủ 24–72 giờ (1.440–4.320 phút), đối chiếu RAM riêng, RSS, CPU, handle và số luồng. Công cụ chỉ đọc số liệu tiến trình và ghi CSV. Đo riêng 10 lần mở app và độ trễ hai chiều trên bo thật. Thời gian chạy kiểm thử trên máy ảo CI không đại diện cho thời gian mở ứng dụng trên máy người dùng.

Áp dụng H01–H18 với cặp PC 0.6.0 và bo 0.5.3. H11 dành cho quy trình nạp toàn bộ trên bo trắng bằng công cụ sản xuất. Bộ cập nhật trong app chỉ ghi phân vùng ứng dụng.
