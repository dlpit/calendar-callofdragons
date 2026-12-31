# Quá trình phát triển

Dự án bắt đầu từ nhu cầu của một người chơi nhiều server Call of Dragons: mốc sự kiện rải rác, giờ game là UTC, rất dễ lỡ.

## Các phiên bản

| Bản | Ngày | Nội dung |
| --- | --- | --- |
| Thiết kế | 30/12/2026 | Design system, mockup Widget / xương cá / Tuần / Tháng, spec và data model |
| 0.1.0 – 0.2.0 (tên "Mốc") | 30/12/2026 | Lõi Rust (model, lịch lặp, DB, nhắc việc), app Tauri (tray, toast, chuông), giao diện Svelte, giảm bộ nhớ khi ẩn, bộ cài NSIS |
| 0.3.0 | 30/12/2026 | Đồng bộ qua Cloudflare Worker + D1, nhắc 24/7 qua Telegram và Discord |
| 0.4.0 | 30/12/2026 | Đổi tên thành Calendar Callofdragons, tự chuyển dữ liệu từ bản cũ |
| 0.5.0 | 31/12/2026 | Phân quyền Quản trị / Chỉ xem, mã chia sẻ thu hồi được, giới hạn tần suất |
| 0.6.0 | 31/12/2026 | Giờ cố định UTC + VN, nhắc trước đúng 5 phút, form gọn, bật/tắt kênh nhắc một chỗ |
| Widget điện thoại | 31/12/2026 | Feed công khai chỉ đọc, widget iOS và Android |

## Quyết định đáng chú ý

- **Local-first.** UI đọc ghi SQLite; cloud chỉ để đồng bộ và nhắc, mất mạng không chặn việc gì.
- **Một luật nhắc.** Bỏ các mốc nhắc tùy chỉnh, mọi sự kiện nhắc trước 5 phút. Ít cấu hình, ít sai.
- **Không theo múi giờ máy.** Giờ game là UTC, giờ VN = UTC + 7.
- **Chặn ghi ở hai tầng.** Worker và Rust cùng chặn máy Chỉ xem, giao diện chỉ ẩn nút.
- **Feed widget tách riêng.** Widget không được giữ mã nên dùng feed chỉ đọc, mặc định tắt.
- **Thử rồi bỏ.** Tính năng gom nhóm / sự kiện trực tiếp trong 0.6.0 được làm thử rồi gỡ để giữ giao diện gọn.

## Kiểm thử

- `cargo test --workspace`, `cargo clippy`: lịch lặp, nhắc việc, DB, đồng bộ, phân quyền, chuyển dữ liệu.
- `npm run check`, `npm test`: svelte-check, bố cục timeline, giờ UTC/VN, trạng thái việc.
- `cloud/`: Vitest và script Python chạy tích hợp trên Worker local (đồng bộ, xung đột, 401/403, cron, chống gửi trùng).

## Hướng tiếp theo

- Ký số hoặc đưa lên Microsoft Store để Windows không chặn file cài.
- Ghim widget thật vào desktop.
- Trang web xem lịch cho người không cài app.
