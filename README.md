# VuNMix

VuNMix là bộ điều khiển âm lượng PC dùng ESP32-S3, màn hình màu ST7789, bàn phím ma trận 2x3 và cảm ứng CST816S. Thiết bị giao tiếp với ứng dụng VuNMix Desktop trên Windows qua USB-CDC để điều khiển âm lượng đầu ra, đầu vào, từng ứng dụng và chế độ trộn Game/Voice.

Dự án lấy cảm hứng từ ý tưởng MaxMix, nhưng firmware ESP32-S3, giao thức truyền, giao diện LVGL và ứng dụng desktop Python đã được viết lại để phù hợp với phần cứng VuNMix.

## VuNMix Desktop 0.6.2 · Windows x64

**[Bộ cài Windows](https://github.com/cuminhbecube/VuNMix/releases/download/v0.6.2/VuNMix-Windows-Setup-0.6.2.exe)** · [Portable](https://github.com/cuminhbecube/VuNMix/releases/download/v0.6.2/VuNMix-Windows-Portable-0.6.2.zip) · [SHA-256](https://github.com/cuminhbecube/VuNMix/releases/download/v0.6.2/SHA256SUMS.txt) · [Hướng dẫn chuyển bản](docs/desktop-rust-0.6.2.md)

Trang tổng quan mới cho phép chỉnh loa, mic, âm lượng ứng dụng và điều khiển phát nhạc. Mục **Audio** tách riêng **Mixer**, **Profiles** và **Media & OBS**.

Ứng dụng PC ổn định dùng [Rust](desktop-rs) và [firmware 0.5.3](https://github.com/cuminhbecube/VuNMix/releases/tag/v0.5.3). Giữ nguyên 16 mặt đồng hồ, 16 giao diện và hiệu chỉnh cảm ứng trên bo.

- **Python 0.5.3** mở menu ở khay hệ thống, chọn **Check app update** rồi xác nhận cài đặt.
- **Rust 0.6.0 và 0.6.1** mở **Updates → Check for updates → Download 0.6.2 → Install and exit**. Bản thử nghiệm 0.6.0 có thể đã tắt kiểm tra nền khi nhập cấu hình.
- **Rust 0.6.2** duy trì lựa chọn kiểm tra cập nhật PC của người dùng. Có thể bật trong **Settings → Check for new desktop versions → Save settings**. Nếu cài thủ công, thoát bản cũ bằng **Exit** trước khi chạy bộ cài.

## Tính năng chính

- Điều khiển âm lượng Windows trực tiếp từ thiết bị phần cứng.
- 5 chế độ hiển thị: Output, Input, Application, Game Mixer và Device Health.
- Chọn nhanh thiết bị đầu ra hoặc đầu vào mặc định của Windows.
- Điều chỉnh âm lượng từng ứng dụng đang phát âm thanh.
- Chế độ Game Mixer có 2 kênh A/B để cân bằng Game và Voice chat.
- VU Meter thời gian thực cho Output, Input, Application và Game Mixer.
- VU Meter Input dùng capture stream riêng nên vẫn đo được mức microphone thực tế.
- Device Health / Debug screen hiển thị kết nối, RAM, serial, lỗi CRC/protocol và trạng thái touch.
- Cảm ứng CST816S theo vị trí trên cả 16 giao diện. [Hiệu chỉnh ngay trên máy từ v0.5.3](docs/release-v0.5.3.md).
- Tên thiết bị Input/Output dài tự chạy chữ khi đang ở màn hình thiết bị mặc định.
- Chọn 16 giao diện LVGL 320 × 240 trong Device → Appearance của app PC.
- Giữ nguyên 16 mặt clock gốc, độc lập với lựa chọn giao diện thiết bị.
- LED NeoPixel hiển thị trạng thái, hiệu ứng standby và sleep mode.
- Ứng dụng desktop có system tray, settings popup, auto reconnect và firmware updater.
- Có thể cập nhật firmware `.bin` từ app desktop mà không cần mở PlatformIO.

## Kiến trúc tổng quan

```text
Windows Audio APIs
        ^
        |
VuNMix Desktop App (Rust, Python legacy)
        ^
        | USB-CDC framed protocol + CRC
        v
ESP32-S3 Firmware
        |
        +-- ST7789 TFT / LVGL UI
        +-- CST816S touch
        +-- Matrix keypad
        +-- NeoPixel LEDs
```

### Firmware ESP32-S3

Firmware nằm trong thư mục `src/` và được build bằng PlatformIO.

- `main.cpp`: vòng lặp chính, xử lý mode, input, sleep, cập nhật display và LED.
- `Communications.cpp`: giao thức USB-CDC, frame, CRC, queue gửi lệnh.
- `Display.cpp`: chọn giao diện từ trạng thái thiết bị; giữ luồng clock độc lập.
- `src/ui/`: màn hình Classic/clock gốc và bộ vẽ bảy giao diện mới.
- `Input.cpp`: bàn phím ma trận và cảm ứng CST816S.
- `Config.h`: phiên bản firmware, chân GPIO, thông số phần cứng.
- `Enums.h`, `Structs.h`: command, mode và cấu trúc dữ liệu chia sẻ với desktop.

### VuNMix Desktop

Ứng dụng desktop nằm trong thư mục `desktop/`.

- `vunmix.py`: entry point.
- `app_controller.py`: điều phối serial, audio service, meter, reconnect và firmware update.
- `audio_service.py`: lấy danh sách output/input/app session, đổi default device, chỉnh volume.
- `audio_capture.py`: đo peak microphone bằng `sounddevice`.
- `serial_service.py`: đọc/ghi USB serial.
- `protocol.py`: frame protocol, struct pack/unpack tương ứng firmware.
- `gui.py`: giao diện settings và firmware update.
- `firmware_updater.py`: kiểm tra và nạp firmware ESP32-S3 application image.

## VuNMix Windows Control Center

Ứng dụng Windows có sáu khu vực cấu hình: **Overview**, **Audio**, **Clock**,
**Device**, **Updates** và **Settings**. Mở từ biểu tượng VuNMix ở system tray.

- Giao diện dùng các lớp xám tối theo phong cách Windows, chữ Segoe UI,
  sidebar có thể thu gọn và màu nhấn xanh nhạt cho thao tác chính.
- Logo cá nhân từ `desktop/assets/logo.png` được dùng đồng bộ ở tiêu đề,
  cửa sổ, system tray, biểu tượng ứng dụng và bộ cài Windows; giữ màu gốc.
- Overview hiển thị tình trạng kết nối, firmware, RAM app, mixer và hình
  xem trước của đúng kiểu Clock đang chọn.
- Audio điều chỉnh Output, Input, Applications và Game Mixer bằng slider,
  nút Mute/Unmute và Set default. Các thao tác audio chạy qua worker riêng.
- Clock có đủ 16 kiểu với hình xem trước theo bố cục firmware 320 × 240,
  dùng bitmap chữ DSEG/Montserrat thực tế. Ảnh được giữ tỉ lệ 4:3; gallery
  phân trang, có viền đánh dấu lựa chọn và preview chạy theo giờ PC.
  Cần firmware >= v0.4.21 cho các kiểu số 8–15.
- Device → Appearance có 16 giao diện, gồm 8 mẫu mới Focus, Fader, Cassette,
  Dot Grid, Duo, Scope, Dial và Queue. Bấm chọn để xem trước 7 màn hình,
  rồi **Save settings** để lưu và gửi xuống thiết bị. Trạng thái phân biệt
  đã lưu trên PC, đã xác nhận trên thiết bị và đang chờ kết nối.
- Khi đang hiện clock hoặc ngủ, thiết bị lưu lựa chọn giao diện mới và dùng
  khi trở về màn điều khiển; toàn bộ hình vẽ, chữ, màu và hành vi clock giữ nguyên.
  Dùng v0.5.1 trở lên cho đủ 16 mẫu và v0.5.2 để chạm theo vị trí. Firmware v0.5.0
  hỗ trợ 8 mẫu đầu. Chọn **Follow device** nếu muốn giữ mẫu trên thiết bị.
- Settings → Desktop colors có Graphite, Light và High contrast. Đổi bảng màu
  trên Windows độc lập với giao diện và đồng hồ trên thiết bị.
- Updates hiển thị phiên bản tương thích và giữ các thao tác tải/cập nhật
  Desktop hoặc firmware với cơ chế kiểm SHA-256.
- Nút **Save settings** luôn ở chân cửa sổ. Sau khi lưu, cửa sổ vẫn mở và
  hiển thị trạng thái lưu; thay đổi chưa lưu được đánh dấu rõ.
- Các trang chính không phụ thuộc vào thanh cuộn. Kích thước và thumbnail
  có xét tỉ lệ hiển thị của Windows.

Chi tiết: [Stability & Control Center](docs/stability-control-center.md).

Chi tiết giao diện thiết bị: [Device themes v0.5.1](docs/device-themes.md).
Các bài thử cần board thật: [Hardware QA Matrix](docs/hardware-qa-matrix.md).
Các bản sửa USB, cập nhật, cảm ứng và audio automation:
[Ghi chú v0.4.32](docs/release-v0.4.32.md).
Giao diện Windows dark và Clock preview:
[Ghi chú v0.4.33](docs/release-v0.4.33.md).
Logo cá nhân trong ứng dụng và bộ cài:
[Ghi chú v0.4.34](docs/release-v0.4.34.md).

## Chế độ sử dụng

### 1. Output

Dùng để quản lý thiết bị phát âm thanh như loa, tai nghe, HDMI audio hoặc USB DAC.

- Ở màn hình chọn, bạn có thể chuyển qua lại giữa các output device.
- Khi chọn một thiết bị không phải default, thao tác vào edit sẽ gửi yêu cầu đặt thiết bị đó làm default của Windows.
- Khi đang edit, tăng/giảm sẽ thay đổi âm lượng output hiện tại.
- VU Meter hiển thị mức âm thanh đang phát trên output được chọn.

### 2. Input

Dùng để quản lý microphone hoặc thiết bị thu âm.

- Hiển thị danh sách input device Windows nhận được.
- Có thể chọn microphone làm default input.
- Khi edit, tăng/giảm sẽ chỉnh mức volume/gain của microphone.
- VU Meter Input lấy peak PCM thực tế từ microphone, không phụ thuộc việc có app ghi âm đang mở hay không.

### 3. Application

Dùng để chỉnh âm lượng từng ứng dụng.

- Chỉ các ứng dụng có audio session đang hoạt động mới xuất hiện.
- Có thể chỉnh riêng Chrome, Spotify, game, Discord, Zalo... mà không đổi master volume.
- Nếu ứng dụng chưa phát âm thanh, Windows có thể chưa tạo session nên app chưa hiện trong danh sách.
- Có thể chọn App Favorites trong VuNMix Desktop Settings. Các app favorite sẽ được ưu tiên hiện trước trong Application/Game mode.
- Desktop gửi icon 16x16 của app xuống thiết bị; nếu không trích xuất được icon thật, app sẽ dùng icon fallback theo chữ cái/màu riêng để vẫn dễ nhận diện.

### 4. Game Mixer

Dùng để cân bằng hai nguồn âm thanh, ví dụ Game và Discord.

- Kênh A thường dùng cho game.
- Kênh B thường dùng cho voice chat.
- Thiết bị hiển thị 2 thanh volume và 2 meter độc lập.
- Có thể chọn kênh A/B rồi chỉnh âm lượng từng bên.

## Điều khiển bằng phím

Thiết bị dùng keypad 2 hàng x 3 cột. Mapping mặc định:

| Phím | Ký tự nội bộ | Chức năng |
| :--- | :---: | :--- |
| Mute | `P` | Mute/unmute kênh hoặc thiết bị hiện tại |
| Navigate/Edit | `M` | Nhấn và nhả để chuyển chọn/chỉnh. Giữ 3 giây để hiệu chỉnh cảm ứng. |
| Next Mode | `N` | Chuyển vòng Output -> Input -> Application -> Game |
| Vol - | `-` | Edit: giảm volume; Navigate: chọn mục trước |
| Vol + | `+` | Edit: tăng volume; Navigate: chọn mục sau |
| Play/Pause | khoảng trắng | Dự phòng cho điều khiển media |

Khi giữ `Vol -` hoặc `Vol +`, firmware tạo bước lặp liên tục để cuộn hoặc chỉnh âm lượng nhanh hơn.

## Điều khiển cảm ứng CST816S

Từ firmware **v0.5.2**, chạm trực tiếp vào phần tử muốn điều khiển. Nhấc tay để xác nhận nút. Thanh âm lượng cập nhật trong khi kéo.

| Vị trí chạm | Thao tác |
| --- | --- |
| Thẻ Output, Input, Apps, Mix, PC | Chuyển chế độ. Trên Paper dùng menu ba gạch bên trái, Blocks ở góc phải, mẫu 08–15 ở góc trái phía trên. |
| Thanh âm lượng, fader hoặc vòng chia độ | Chạm một điểm hoặc kéo đến mức 0–100%. Mức lưu thay đổi cả khi đang tắt tiếng. |
| Số âm lượng hoặc MUTE thay cho số | Bật hoặc tắt tiếng của nguồn đó. Thanh VU và đồ thị tín hiệu chỉ dùng để quan sát. |
| Tên thiết bị, ứng dụng hoặc kênh Game/Voice | Mở danh sách nguồn. Trong Game Mixer, A và B có vùng chỉnh riêng. |
| Dòng trên và dưới của danh sách, hoặc mũi tên trên Classic | Duyệt trước và sau. Trên Queue có thể duyệt ngay trong màn chỉnh âm lượng. |
| Dòng đang chọn hoặc tên ở giữa trên Classic | Xác nhận nguồn. Việc xác nhận ở Output và Input đặt thiết bị mặc định của Windows. |
| Đồng hồ hoặc màn hình ngủ do không hoạt động | Chạm lần đầu để đánh thức, nhấc tay rồi chạm lần nữa để điều khiển. Khi PC ngủ, chờ PC hoạt động trở lại. |

Cảm ứng và phím vật lý hoạt động song song. Vuốt tự do không còn tăng giảm âm lượng hay chuyển nguồn. Thao tác bắt đầu ở vùng trống không kích hoạt nút khi ngón tay đi qua.

### Hiệu chỉnh cảm ứng từ v0.5.3

**Giữ phím M ở giữa hàng trên trong 3 giây rồi thả.** Cách này hoạt động ngay cả khi tọa độ bị đảo hoặc chạm không đúng nút. Nếu máy đang ngủ, đánh thức trước. Khi app Windows chưa kết nối, cũng có thể chạm vào màn hình chờ rồi chọn **Calibrate** trong INPUT TEST.

| Mở từ INPUT TEST | Đo bốn góc | Kiểm tra ở tâm |
| --- | --- | --- |
| ![Nút Calibrate](docs/touch/key-test.png) | ![Chạm dấu cộng](docs/touch/cal-first.png) | ![Điểm kiểm tra thứ năm](docs/touch/cal-center.png) |

1. Dùng một ngón chạm đúng tâm dấu cộng màu cam. Giữ yên đến khi chuyển sang xanh rồi nhấc tay. Làm lần lượt ở góc trên trái, trên phải, dưới phải, dưới trái và tâm.
2. Di ngón trên lưới **Check touch position**. Nếu chấm xanh đi theo tay thì chạm **Save** hoặc nhấn **M**. Chờ **Calibration saved**. Nếu còn lệch, chọn **Retry** hoặc nhấn **−** để đo lại.
3. Bấm **N** để thoát mà không ghi, hoặc chọn **Cancel** trên màn kiểm tra. Máy tự thoát sau 90 giây không thao tác. Thông báo **Check failed** yêu cầu đo lại, **Save failed** cho biết chưa xác nhận được việc ghi bộ nhớ.

| Kiểm tra trước khi lưu | Đã lưu | Khôi phục mặc định |
| --- | --- | --- |
| ![Kiểm tra vị trí](docs/touch/cal-review.png) | ![Thông báo đã lưu](docs/touch/cal-saved.png) | ![Xác nhận đặt lại](docs/touch/cal-reset.png) |

Để **khôi phục mặc định**, giữ **M** 3 giây để vào hiệu chỉnh, thả phím, nhấn **P** rồi nhấn **M** để xác nhận. Bấm **N** để hủy. Chỉ cấu hình cảm ứng được đặt lại.

Kết quả áp dụng ngay cho cả 16 mẫu và INPUT TEST. Máy tự nạp khi khởi động từ hai bản ghi luân phiên `touch_cal0` và `touch_cal1` trong NVS `vunmix`. Nếu bản mới lỗi, máy dùng bản hợp lệ gần nhất. Không có bản hợp lệ thì dùng chiều xoay mặc định. Xóa NVS hoặc xóa toàn bộ flash sẽ mất cấu hình.

### Test phím và cảm ứng khi chưa kết nối PC

Khi thiết bị đang ở màn hình chờ kết nối PC, có thể test trực tiếp phần cứng mà không cần mở VuNMix Desktop:

- Nhấn bất kỳ phím vật lý nào để vào màn `INPUT TEST`.
- Hoặc chạm vào màn hình. Một chấm xanh và tọa độ X, Y cho biết vị trí ngón tay trên màn hình 320 × 240. Thử bốn góc và tâm để kiểm tra chiều trục.
- 6 ô `P`, `M`, `N`, `-`, `SPC`, `+` sẽ sáng khi phím tương ứng được nhấn.
- Dòng `TOUCH READY`/`TOUCH NOT FOUND` cho biết firmware có nhận được CST816S qua I2C hay không.
- Dòng `LAST: ...` chỉ hiển thị dữ liệu chẩn đoán cảm biến như `TAP`, `DOUBLE TAP`, `LONG PRESS`, `SWIPE LEFT/RIGHT/UP/DOWN`.
- Dòng raw `RAW/F/X/Y/INT` dùng để debug sâu hơn: raw gesture, số ngón, tọa độ và trạng thái chân INT. Firmware vẫn poll touch định kỳ nên vẫn test được cả khi chân INT không hoạt động đúng.

## VU Meter

VuNMix Desktop đọc peak audio khoảng 15 lần/giây và gửi về firmware bằng command `METER_LEVEL`.

- Output: đọc peak từ endpoint render của Windows.
- Input: mở capture stream nhẹ bằng `sounddevice` để lấy peak microphone thật.
- Application: đọc peak từ audio session của ứng dụng.
- Game: gửi 2 giá trị meter cho kênh A và B.

Meter chỉ dùng để hiển thị. Nó không thay đổi volume đã đặt.

## Marquee tên dài

Ở màn hình chỉnh của Input/Output, nếu mục đang chọn là thiết bị default và tên quá dài, label sẽ tự chạy chữ để đọc được đầy đủ tên thiết bị. Chức năng này không áp dụng cho màn hình chọn nhanh hoặc danh sách app để tránh gây rối khi chuyển mục liên tục.

## Sleep, clock standby và LED

VuNMix có cơ chế tiết kiệm điện và hiệu ứng chờ:

- Tự tắt backlight TFT sau thời gian không thao tác.
- NeoPixel chuyển sang hiệu ứng standby khi màn hình ngủ.
- Có nhiều hiệu ứng LED chờ, chọn trong VuNMix Desktop Settings.
- Có thể bật/tắt Auto Sleep.
- Có thể cấu hình Clock Standby để hiển thị đồng hồ khi không có hoạt động âm thanh trong một khoảng thời gian.
- Clock Standby có **16 kiểu đồng hồ** (Neon Digital, Minimal, Flip Cards, Analog, Orbit, Binary, Terminal, Retro LCD, Nixie, Word Clock, Pixel Art, Dot Matrix, ClockClock, Barcode, Polygon, Math Clock). Xem [danh sách và hướng dẫn tương thích](docs/standby-clock-styles.md).
- Khi PC sleep, desktop app gửi lệnh để thiết bị chuyển trạng thái nghỉ; khi PC resume, app đẩy lại state để đồng bộ.

## Phần cứng yêu cầu

- ESP32-S3 DevKitC-1 N16R8 hoặc board ESP32-S3 tương đương có native USB.
- Màn hình ST7789 TFT 2.4 inch, 320x240, SPI.
- IC cảm ứng CST816S, giao tiếp I2C.
- Bàn phím ma trận 2x3.
- NeoPixel/WS2812 RGB LED, cấu hình hiện tại dùng 10 LED.
- Cáp USB data tốt, cắm vào cổng native USB của ESP32-S3.

## Pinout

### ST7789 TFT

| TFT | ESP32-S3 | Ghi chú |
| :--- | :---: | :--- |
| MOSI/SDA | GPIO 17 | SPI MOSI |
| SCK/SCL | GPIO 16 | SPI clock |
| DC/RS | GPIO 15 | Data/command |
| RST/RES | GPIO 18 | Reset display |
| CS | GND | Luôn chọn màn hình |
| BLK | GPIO 8 | Điều khiển backlight |

### CST816S Touch

| Touch | ESP32-S3 | Ghi chú |
| :--- | :---: | :--- |
| SDA | GPIO 5 | I2C data |
| SCL | GPIO 4 | I2C clock |
| INT | GPIO 6 | Interrupt |
| RST | GPIO 7 | Reset touch |

### Keypad 2x3

| Keypad | ESP32-S3 |
| :--- | :---: |
| Row 0 | GPIO 38 |
| Row 1 | GPIO 41 |
| Col 0 | GPIO 42 |
| Col 1 | GPIO 40 |
| Col 2 | GPIO 39 |

### NeoPixel và nút boot

| Thành phần | ESP32-S3 | Ghi chú |
| :--- | :---: | :--- |
| NeoPixel data | GPIO 45 | `PIXELS_COUNT = 10` |
| BOOT | GPIO 9 | Nút boot trên board |

## Build firmware bằng PlatformIO

### Yêu cầu

- Visual Studio Code.
- Extension PlatformIO IDE.
- Board ESP32-S3 đúng với cấu hình `esp32-s3-devkitc1-n16r8`.

### Build

Mở thư mục project trong VS Code và chạy PlatformIO Build, hoặc dùng terminal:

```powershell
C:\Users\adimi\.platformio\penv\Scripts\pio.exe run
```

### Upload firmware

Cắm ESP32-S3 vào cổng native USB và chạy:

```powershell
C:\Users\adimi\.platformio\penv\Scripts\pio.exe run --target upload --upload-port COM3
```

Thay `COM3` bằng cổng thực tế của thiết bị.

### File firmware sau khi build

Firmware application image nằm tại:

```text
.pio/build/esp32-s3-devkitc1-n16r8/firmware.bin
```

File này có thể được chọn trong VuNMix Desktop để cập nhật firmware.

## Chạy VuNMix Desktop từ source

Với Rust, xem [desktop-rs/README.md](desktop-rs/README.md). Hướng dẫn Python dưới đây dành cho bản cũ 0.5.3.

### Chạy Python 0.5.3

Yêu cầu Windows và Python 3.11 hoặc 3.12.

```powershell
cd desktop
python -m pip install -r requirements.txt
python vunmix.py
```

Sau khi chạy, app nằm ở system tray. Settings và log runtime được lưu ở:

```text
%LOCALAPPDATA%\VuNMix
```

Log thường dùng để kiểm tra lỗi:

```text
%LOCALAPPDATA%\VuNMix\vunmix.log
```

## Build bản desktop Python 0.5.3

Từ thư mục `desktop/`, có thể build bằng PyInstaller:

```powershell
cd desktop
python -m pip install -r requirements.txt
python -m PyInstaller --clean --noconfirm VuNMix.spec --distpath dist_release --workpath build_release
```

File chạy sau build:

```text
desktop/dist_release/VuNMix/VuNMix.exe
```

Script Inno Setup nằm ở:

```text
desktop/VuNMix_Installer.iss
```

## Cập nhật firmware từ Desktop App

1. Chạy `VuNMix.exe` hoặc `python vunmix.py`.
2. Đảm bảo thiết bị đang connected.
3. Mở Settings từ system tray.
4. Ở mục Device Firmware, chọn `Update .bin`.
5. Chọn file `.pio/build/esp32-s3-devkitc1-n16r8/firmware.bin`.
6. Chờ quá trình ghi hoàn tất và thiết bị tự reconnect.

Updater chỉ ghi application partition ở địa chỉ `0x10000`. Bootloader, partition table, NVS và OTA slot còn lại được giữ nguyên. Không rút cáp trong lúc cập nhật.

## Giao thức USB-CDC

Firmware và desktop dùng frame nhị phân có marker và CRC để tránh lỗi do byte rác khi boot hoặc mất đồng bộ serial.

Các nhóm dữ liệu chính:

- `TEST`: handshake và đọc version firmware.
- `SETTINGS`: cấu hình sleep, LED, clock standby và clock style với payload `DeviceSettings` 19 byte. Ba bit thấp của clock ID nằm trong byte 4 (chia sẻ với LED mode), bit thứ tư nằm ở byte 3 bit 1; firmware >= v0.4.21 mới hỗ trợ kiểu 8–15.
- `SESSION_INFO`: mode hiện tại, index đang chọn, số lượng session.
- `CURRENT_SESSION`, `ALTERNATE_SESSION`, `PREVIOUS_SESSION`, `NEXT_SESSION`: thông tin các mục quanh vị trí hiện tại.
- `VOLUME_*_CHANGE`: thay đổi volume/mute/default.
- `MODE_STATES`: trạng thái Navigate/Edit của từng mode.
- `TIME_SYNC`: đồng bộ giờ cho clock standby.
- `METER_LEVEL`: VU meter hiện tại.
- `APP_ICON_META`, `APP_ICON_CHUNK`: đẩy icon app 16x16 RGB565 lên thiết bị.
- `SLEEP`: PC sleep hoặc app yêu cầu thiết bị nghỉ.

Desktop và firmware phải giữ `Enums.h`, `Structs.h` và `desktop/protocol.py` đồng bộ. Khi thêm command hoặc đổi struct, cần cập nhật cả hai phía và test protocol. `MODE_STATES` hiện có 6 byte vì có thêm `MODE_HEALTH`.

## Device Health / Debug screen

Firmware có thêm mode `HEALTH` để xem nhanh tình trạng thiết bị ngay trên màn hình. Từ các mode chính, nhấn giữ encoder hoặc long-press cảm ứng để chuyển qua các mode cho tới icon bánh răng.

Màn hình Health hiển thị:

- `CONN`: trạng thái PC/serial và thời gian từ frame gần nhất.
- `UPTIME`: thời gian firmware đã chạy.
- `HEAP` / `ALLOC`: RAM trống, RAM thấp nhất và block cấp phát lớn nhất.
- `SERIAL`: số frame RX/TX.
- `ERR`: số lỗi CRC/protocol và command gần nhất.
- `STATE`: mode/index và số Output/Input/App session.
- `TOUCH`: trạng thái CST816S và số sample touch đã đọc.

Trong Health mode, xoay encoder hoặc swipe không thay đổi session/volume. Nhấn giữ để chuyển sang mode tiếp theo.

## Cấu hình người dùng

Desktop lưu cấu hình tại `%LOCALAPPDATA%\VuNMix`, không ghi trực tiếp vào thư mục cài đặt. Điều này giúp bản cài trong `Program Files` vẫn chạy bình thường mà không cần quyền administrator.

Các thiết lập chính:

- COM port hoặc auto detect.
- App Favorites.
- Sleep timeout (minutes in the desktop UI; stored/transmitted as seconds for compatibility).
- Auto Sleep.
- Standby LED effect.
- Clock Standby minutes.
- Clock Style: Neon Digital / Minimal / Flip Cards / Analog.
- Update interval.

## Kiểm thử

Chạy unit test desktop:

```powershell
python -m unittest discover -s desktop/tests -v
```

Các nhóm test hiện có:

- Protocol frame, CRC, parser và struct pack/unpack.
- Serial service.
- App controller selection/default logic.
- Audio service helper.
- Firmware updater validation.

## Xử lý lỗi thường gặp

### App báo connected nhưng thiết bị vẫn waiting

- Kiểm tra đã cắm đúng cổng native USB của ESP32-S3 chưa.
- Đóng app rồi mở lại để serial reconnect.
- Kiểm tra log tại `%LOCALAPPDATA%\VuNMix\vunmix.log`.
- Nếu vừa flash firmware, chờ ESP32-S3 reset xong rồi reconnect.
- Đảm bảo desktop và firmware dùng cùng protocol version/struct.

### Tất cả giá trị volume hoặc meter đều là 0

- Kiểm tra thiết bị audio Windows có đang phát/thu thật không.
- Với Input, chọn đúng microphone trong Windows và cấp quyền microphone cho desktop nếu Windows yêu cầu.
- Một số app chỉ xuất hiện khi đang phát âm thanh.
- Thử đổi sang Output/Input default rồi quay lại.
- Kiểm tra `sounddevice` đã cài đúng nếu chạy từ source.

### Không chọn được đầu ra hoặc đầu vào âm thanh

- Ở Output/Input, chuyển tới thiết bị cần chọn rồi vào Edit. Firmware sẽ đánh dấu thiết bị đó là default và desktop sẽ gọi Windows API để đổi default device.
- Nếu Windows chặn đổi default, thử chạy app lại hoặc kiểm tra quyền hệ thống/audio driver.
- Nếu có nhiều thiết bị trùng tên, xem log để biết endpoint nào đang được chọn.

### Input VU Meter không nhảy

- Kiểm tra microphone có tín hiệu thật không.
- Kiểm tra Windows Privacy > Microphone.
- Thử chọn đúng input device trong VuNMix.
- Nếu dùng USB mic, thử rút cắm lại để PortAudio/WASAPI cập nhật danh sách.

### Cảm ứng bị lệch hoặc ngược hướng

Cập nhật firmware lên v0.5.3 hoặc mới hơn, giữ phím **M** trong 3 giây và làm theo phần hiệu chỉnh ở trên. Sau khi lưu, thử tắt nguồn và mở lại. Trong INPUT TEST, góc trên trái gần (0, 0), góc dưới phải gần (319, 239). Nếu máy báo TOUCH NOT FOUND, kiểm tra nguồn và đường I2C của CST816S.

### Upload firmware không thấy cổng COM

- Dùng cáp USB data, không dùng cáp chỉ sạc.
- Giữ BOOT rồi nhấn RESET nếu board không tự vào bootloader.
- Kiểm tra Device Manager của Windows.
- Dùng `--upload-port COMx` đúng cổng.

### Desktop release thiếu thư viện audio

Nếu build lại app, đảm bảo đã cài dependency trong `requirements.txt`, đặc biệt:

- `pycaw`
- `comtypes`
- `sounddevice`
- `pyserial`
- `esptool`

## Cấu trúc thư mục

```text
VuNMix/
├─ src/                     Firmware ESP32-S3
├─ include/                 Header bổ sung nếu có
├─ lib/                     Thư viện local nếu có
├─ data/                    Asset nhúng vào firmware
├─ desktop/                 Ứng dụng Windows Python
│  ├─ assets/               Icon và tài nguyên desktop
│  ├─ tests/                Unit tests
│  ├─ VuNMix.spec           PyInstaller spec
│  └─ VuNMix_Installer.iss  Inno Setup script
├─ boards/                  Board definition nếu cần
├─ hardware.md              Ghi chú phần cứng
├─ platformio.ini           Cấu hình PlatformIO
└─ README.md
```

## Ghi chú phát triển

- Khi đổi protocol, luôn sửa cả firmware và desktop.
- Kiểm tra đủ **16 clock**, mọi mode audio và tính năng của release trước bằng `python scripts/verify_feature_contracts.py` trước khi phát hành.
- Không phát hành từ mã nguồn không chứa phiên bản release mới nhất; không ghi đè tag hoặc artifact đã công bố.
- Các bài kiểm thử cần ESP32-S3 thật được ghi rõ trong [ma trận QA phần cứng](docs/hardware-qa-matrix.md).
- Khi thêm struct mới, kiểm tra size và thứ tự field ở cả C++ và Python.
- Không gửi meter quá nhanh; hiện desktop gửi khoảng 15Hz để UI mượt mà nhưng không nghẽn USB.
- Các lệnh từ firmware được rate-limit để tránh spam serial khi giữ phím.
- Nên test build firmware, unit test desktop và chạy app thật trước khi đóng gói release.

## English short summary

VuNMix is an ESP32-S3 based PC volume controller with an ST7789 display, CST816S touch input, matrix keypad, NeoPixel LEDs and a Python Windows companion app. It controls Windows output devices, input devices, per-application volume and a dual-channel Game/Voice mixer over a CRC-protected USB-CDC protocol. The project includes live VU meters, position-based touch controls, sleep/standby effects, desktop settings and firmware update support.

## Credits

- Firmware, hardware integration, LVGL UI and desktop app: VuNL.
- Inspired by the original MaxMix concept by t3knomanzer.
