# Hướng dẫn cài đặt

## 1. Build và cài app (Windows)

1. Cài [Git](https://git-scm.com/download/win) và [Node.js](https://nodejs.org) 20.19 trở lên.
2. Clone repo:
   ```bat
   git clone https://github.com/dlpit/calendar-callofdragons.git
   cd calendar-callofdragons
   ```
3. Nhấp đúp `SETUP_AND_BUILD.bat`. Script tự cài phần còn thiếu (Rust, Visual Studio Build Tools, Windows SDK), chạy test rồi build. Lần đầu mất khoảng 5 đến 15 phút.
4. Chạy file `target\release\bundle\nsis\Calendar Callofdragons_0.6.0_x64-setup.exe`. Cài cho user hiện tại, không cần quyền admin.

Đã có sẵn công cụ thì dùng `BUILD_WINDOWS.bat` (chỉ kiểm tra, không tự cài).

### Windows chặn file cài

File cài **chưa ký số**, nên gặp một trong hai hộp:

| Hộp cảnh báo | Cách xử lý |
| --- | --- |
| SmartScreen: "Windows protected your PC" | **More info** → **Run anyway** |
| "Smart App Control blocked an app" | Không có nút bỏ qua và không đặt ngoại lệ cho riêng một app. Muốn dùng phải tắt ở **Windows Security → App & browser control → Smart App Control settings**, và để tắt trong lúc còn dùng app |

Tắt Smart App Control là bỏ một lớp bảo vệ cho **mọi app** trên máy, chỉ làm khi bạn tin nguồn file. Nếu Windows báo muốn bật lại phải cài lại máy, hãy chạy Windows Update trước.

### Đổi icon

```bat
BUILD_WINDOWS.bat pick-icon          :: chọn ảnh rồi build
BUILD_WINDOWS.bat "C:\anh\icon.png"  :: dùng thẳng một ảnh
BUILD_WINDOWS.bat reset-icon         :: về icon mặc định
```

## 2. Dựng cloud riêng (tùy chọn)

Chỉ cần khi muốn đồng bộ nhiều máy, nhắc qua Telegram/Discord hoặc dùng widget điện thoại. Cần tài khoản Cloudflare (gói miễn phí).

1. Vào thư mục `cloud`, chạy `npm install`.
2. Chạy `DEPLOY.bat`: đăng nhập Cloudflare, tạo D1 và điền `database_id` vào `wrangler.toml`, nạp mã Quản trị, deploy, rồi giao cấu hình cho app trên máy này.
3. **Telegram:** tạo bot với [@BotFather](https://t.me/BotFather), copy token, chạy `TELEGRAM.bat`, gửi `/start` cho bot. Script lấy chat riêng của bạn. Muốn gửi vào channel public: thêm bot làm admin rồi chạy
   ```bat
   npx.cmd wrangler secret put TELEGRAM_CHAT_ID
   ```
   và nhập `@ten_channel`.
4. **Discord:** tạo Webhook trong cài đặt kênh, copy URL, chạy `DISCORD.bat`.
5. **Kiểm tra:** `TEST.bat` (phân quyền), `TEST_NOTIFY.bat` (gửi thử).

Token và webhook chỉ được đọc từ clipboard và nạp vào Cloudflare Secrets. **Không ghi chúng vào file trong repo.**

## 3. Widget điện thoại (tùy chọn)

Cần gói Claude có widget (hiện là Pro, Max, Ultra), app Claude mới nhất, iOS 26.4+ hoặc Android 12+.

1. Trên máy Quản trị chạy `cloud\WIDGET.bat` để bật feed. Danh sách server hiện ra nằm ở `cloud\widget-servers.txt`; tắt bằng `WIDGET_OFF.bat`.
2. Widget không chia sẻ được giữa các tài khoản, mỗi người tự nhờ Claude làm một cái. Gửi đoạn này (đổi URL Worker và mã server):
   ```text
   Làm cho tôi widget Home Screen "Lịch Kingdom" xem sự kiện Call of Dragons sắp tới.
   Nguồn dữ liệu (JSON công khai, không cần key):
   https://<worker-cua-ban>.workers.dev/widget/upcoming?s=<MA_SERVER>
   Hiện tên sự kiện, server, giờ VN, giờ UTC và đếm ngược. Sự kiện major đánh dấu sao.
   Làm mới mỗi 15 phút.
   ```

Mã mẫu của hai widget nằm trong `widget-ios/` và `widget-android/`; thay `calendar-callofdragons.example.workers.dev` bằng URL của bạn.

Ai biết URL feed đều đọc được lịch của các server đã mở.
