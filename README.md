# Calendar Callofdragons

Widget lịch sự kiện cho người chơi **Call of Dragons** nhiều server: đếm ngược ngay trên desktop, nhắc trước 5 phút trên PC, Telegram, Discord và xem được trên điện thoại.

`Tauri 2` · `Rust` · `Svelte 5` · `Tailwind CSS 4` · `SQLite` · `Cloudflare Workers + D1`

> Dự án fan-made, không liên kết với nhà phát hành Call of Dragons.

| Widget | Banner nhắc việc |
| --- | --- |
| <img src="docs/img/widget.png" width="300" alt="Widget đếm ngược"> | <img src="docs/img/nhac-viec.png" width="300" alt="Banner nhắc trước 5 phút"> |

![Timeline theo ngày](docs/img/ngay.png)

*Ảnh chụp với dữ liệu mẫu.*

## Chức năng

- **Widget desktop**: đếm ngược sự kiện gần nhất, tick hoàn thành, 3 chế độ lớp, nằm ở khay hệ thống.
- **Lịch**: timeline xương cá theo ngày, bảng tuần theo server, lưới tháng; lọc theo server.
- **Nhiều server**: tạo một sự kiện cho nhiều server cùng lúc, mỗi server một màu.
- **Giờ game**: nhập theo UTC hoặc giờ VN (UTC+7), không phụ thuộc múi giờ máy.
- **Lịch lặp**: hằng ngày, theo thứ, theo chu kỳ.
- **Nhắc trước 5 phút**: toast + chuông + banner trên PC; Telegram và Discord gửi từ cloud kể cả khi tắt máy.
- **Phân quyền**: máy Quản trị sửa lịch; người khác nhận mã Chỉ xem, thu hồi được.
- **Widget điện thoại**: iOS và Android qua app Claude, đọc từ feed chỉ đọc.
- **Nhập từ file JSON**: thả vào thư mục inbox là thêm lịch.
- **Local-first**: mất mạng vẫn dùng được; đồng bộ cloud là tùy chọn.

## Cài nhanh

Yêu cầu: Windows 10/11 64-bit. Repo chưa kèm file cài sẵn, hãy build từ mã nguồn:

```bat
git clone https://github.com/dlpit/calendar-callofdragons.git
cd calendar-callofdragons
SETUP_AND_BUILD.bat
```

File cài nằm ở `target\release\bundle\nsis\`. Chi tiết, gồm cả phần dựng cloud riêng: [Hướng dẫn cài đặt](docs/CAI_DAT.md).

## Tài liệu

| Tài liệu | Nội dung |
| --- | --- |
| [Cài đặt](docs/CAI_DAT.md) | Build, cài app, dựng Worker, Telegram, Discord, widget điện thoại |
| [Sử dụng](docs/SU_DUNG.md) | Thao tác hằng ngày, chia sẻ, nhập lịch, câu hỏi thường gặp |
| [Kỹ thuật](docs/KY_THUAT.md) | Kiến trúc, đồng bộ, bảo mật, dữ liệu, cấu trúc mã |
| [Quá trình phát triển](docs/PHAT_TRIEN.md) | Các phiên bản, quyết định thiết kế, hướng tiếp theo |

## Phát triển

```powershell
npm install
npm run dev          # chỉ giao diện, backend giả lập: http://localhost:1420/main.html
npm run tauri dev    # app đầy đủ

npm run check && npm test
cargo test --workspace
cd cloud && npm install && npm test
```
