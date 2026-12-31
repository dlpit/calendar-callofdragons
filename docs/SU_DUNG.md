# Hướng dẫn sử dụng

## Lần mở đầu

Máy mới hiện màn hình **Kết nối lịch**:

- Được người khác chia sẻ: dán **chuỗi chia sẻ Chỉ xem** rồi bấm Kết nối.
- Tự quản lịch không cần cloud: bấm **Nhập mã Quản trị** chỉ khi bạn đã dựng cloud riêng (xem [Cài đặt](CAI_DAT.md)).

![Màn hình kết nối](img/ket-noi.png)

## Thao tác chính

| Ở đâu | Làm gì |
| --- | --- |
| Icon khay hệ thống | Bấm trái: bật/tắt widget. Bấm phải: mở lịch, chọn lớp widget, tạm tắt nhắc 1 giờ, khởi động cùng Windows, thoát |
| Widget | Kéo thanh trên cùng để di chuyển; nút mở rộng mở cửa sổ lịch |
| Cửa sổ lịch | Nút đóng chỉ ẩn xuống khay |
| Cột trái | Bấm server để lọc; số bên phải là việc hôm nay |
| Thêm sự kiện | Chọn một hay nhiều server, nhập giờ UTC hoặc giờ VN, đặt lặp và đánh dấu mốc lớn |
| Ô tick | Đánh dấu xong. Máy Chỉ xem tick riêng trên máy mình |

## Ba kiểu xem

**Ngày**: timeline xương cá.

![Ngày](img/ngay.png)

**Tuần**: mỗi server một hàng.

![Tuần](img/tuan.png)

**Tháng**

![Tháng](img/thang.png)

## Nhắc việc

Mọi sự kiện được nhắc **trước đúng 5 phút**: toast Windows, chuông và banner trên widget (**Đánh dấu xong** hoặc **Nhắc lại 5 phút**). Telegram và Discord gửi từ cloud nên vẫn đến khi tắt PC.

Đang chơi game mà không thấy toast: Settings → System → Notifications, đưa Calendar Callofdragons vào danh sách ưu tiên. Chuông của app vẫn kêu.

## Chia sẻ cho người khác

1. **Cài đặt → Đồng bộ & Phân quyền → Chia sẻ chỉ xem**.
2. Đặt tên, chọn mọi server hoặc vài server, bấm **Tạo mã Chỉ xem**.
3. **Copy chuỗi chia sẻ (Chỉ xem)** (chỉ hiện một lần) và nhắn riêng cho người nhận.
4. Muốn cắt quyền: bấm **Thu hồi** ở danh sách bên dưới.

Không gửi mã Quản trị cho người khác. Khi kết nối bằng mã Chỉ xem, lịch đang có trên máy đó bị xóa và thay bằng lịch được chia sẻ.

## Nhập lịch từ file

Chỉ máy Quản trị. Thả file `.json` vào `%USERPROFILE%\CalendarCallofdragons\inbox`:

```json
{
  "calendar_import": 1,
  "items": [
    {
      "server": { "code": "991", "name": "991" },
      "title": "Hạn báo danh",
      "start": "2027-01-02T00:00:00Z",
      "is_major": true,
      "note": "Ghi chú ngắn"
    }
  ]
}
```

- `start` bắt buộc có múi giờ (`Z` hoặc `+07:00`).
- `recurrence` tùy chọn: `{"kind":"daily","every":1}`, `{"kind":"weekly","days":[1,3,5]}` (0 = Chủ Nhật), `{"kind":"interval","everyMin":240}`.
- Trùng server, tên và giờ bắt đầu thì bỏ qua. File xử lý xong chuyển sang `inbox\processed\` kèm báo cáo.

## Câu hỏi thường gặp

| Câu hỏi | Trả lời |
| --- | --- |
| Đóng cửa sổ rồi mất đâu? | App nằm ở khay hệ thống; mở lại từ Start Menu cũng được |
| Mất mạng có dùng được không? | Có, lịch nằm trên máy. Telegram/Discord do cloud gửi |
| Máy Chỉ xem sao không sửa được? | Đúng thiết kế, chỉ Quản trị sửa lịch |
| Báo mã bị thu hồi? | Xin chuỗi chia sẻ mới rồi dán lại |
| Gỡ app? | Settings → Apps → Calendar Callofdragons → Uninstall |
| Dữ liệu nằm đâu? | `%APPDATA%\vn.mzi.calendar-callofdragons\` |
