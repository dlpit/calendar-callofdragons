# Tài liệu kỹ thuật

## Kiến trúc

```mermaid
flowchart LR
  subgraph PC["Máy Windows (Tauri 2)"]
    UI["Svelte 5: widget + cửa sổ lịch"] <-->|IPC| RS["Rust: scheduler, tray, toast"]
    RS <--> DB[(SQLite)]
    INBOX["Thư mục inbox (JSON)"] --> RS
  end
  RS <-->|push / pull| W["Cloudflare Worker"]
  W <--> D1[(D1)]
  W -->|cron mỗi phút| TG["Telegram"]
  W -->|cron mỗi phút| DC["Discord"]
  W -->|feed chỉ đọc| MW["Widget iOS / Android"]
```

| Lớp | Công nghệ |
| --- | --- |
| Desktop | Tauri 2, Rust, SQLite (WAL) |
| Giao diện | Svelte 5, TypeScript, Tailwind CSS 4, Vite |
| Cloud | Cloudflare Workers, D1, Cron Triggers |
| Test | `cargo test`, Vitest, script Python tích hợp |

## Giờ UTC/VN, nhắc 5 phút, form gọn

- **Giờ:** mọi server chạy giờ **UTC+0** của Call of Dragons; **giờ VN (UTC+7) = giờ UTC + 7 giờ**, cố định, không theo múi giờ của máy. 00:00 UTC = 07:00 giờ VN là ngày mới trong game. Lịch Ngày/Tuần/Tháng chia theo ngày giờ VN; nút "Giờ VN (UTC+7) | Giờ UTC" chỉ đổi nhãn giờ. Lịch lặp theo thứ lưu theo thứ của giờ UTC (form tự đổi khi nhập theo giờ VN, vd 01:00 T5 giờ VN = 18:00 T4 UTC). Tạo server không còn ô độ lệch UTC (cột cũ giữ trong DB, luôn ghi 0).
- **Nhắc trước đúng 5 phút** cho mọi sự kiện, mọi kênh đang bật: toast + chuông + banner trên PC, Telegram, Discord. Sự kiện lưu từ bản cũ với nhiều mốc nhắc (vd 3 giờ, 30 phút) cũng chỉ nhắc 5 phút. Tin nhắn ghi "07:00 30/12 giờ VN · 00:00 UTC".
## Tiết kiệm tài nguyên khi chạy nền

- Ẩn cửa sổ nào thì WebView2 của cửa sổ đó được báo là không hiển thị (`ICoreWebView2Controller.IsVisible = false`): trình duyệt ngừng vẽ, giãn timer, trang nhận `visibilitychange` và dừng đồng hồ đếm giây. `window.hide()` của Tauri chỉ ẩn khung cửa sổ, nên nếu không làm bước này thì trang vẫn chạy như đang hiện.
- Ẩn quá 60 giây: đặt `MemoryUsageTargetLevel = Low` (cần WebView2 Runtime 1.0.1823 trở lên, runtime cũ thì bỏ qua).
- Cửa sổ lịch ẩn quá 10 phút thì hủy hẳn, lần mở sau tạo lại.
- Hiện lại cửa sổ thì trả về mức Normal ngay.
- Scheduler ngủ tới đúng mốc nhắc kế tiếp, tối đa 60 giây mỗi lượt.

## Giờ UTC/VN, nhắc 5 phút, form gọn (0.6.0)

- **Giờ:** mọi server chạy giờ **UTC+0** của Call of Dragons; **giờ VN (UTC+7) = giờ UTC + 7 giờ**, cố định, không theo múi giờ của máy. 00:00 UTC = 07:00 giờ VN là ngày mới trong game. Lịch Ngày/Tuần/Tháng chia theo ngày giờ VN; nút "Giờ VN (UTC+7) | Giờ UTC" chỉ đổi nhãn giờ. Lịch lặp theo thứ lưu theo thứ của giờ UTC (form tự đổi khi nhập theo giờ VN, vd 01:00 T5 giờ VN = 18:00 T4 UTC). Tạo server không còn ô độ lệch UTC (cột cũ giữ trong DB, luôn ghi 0).
- **Nhắc trước đúng 5 phút** cho mọi sự kiện, mọi kênh đang bật: toast + chuông + banner trên PC, Telegram, Discord. Sự kiện lưu từ bản cũ với nhiều mốc nhắc (vd 3 giờ, 30 phút) cũng chỉ nhắc 5 phút. Tin nhắn ghi "07:00 30/12 giờ VN · 00:00 UTC".
- **Giữ như 0.5.0:** ô tick hoàn thành, "Đánh dấu xong" / "Nhắc lại 5 phút" trên banner, bộ đếm `còn X/Y`, tick cục bộ riêng trên máy Chỉ xem, widget và timeline xương cá, thời lượng (`Thời lượng, phút` > 0 thì hiện "Đang diễn ra" trong khoảng đó). Telegram gom các lời nhắc cùng phút vào một tin; Discord mỗi sự kiện một Embed.
- **Form gọn:** tên, server (một hoặc nhiều), nhập theo Giờ UTC hoặc Giờ VN + ngày/giờ/thời lượng + một dòng quy đổi ("18:00 UTC (30/12) = 01:00 giờ VN (31/12)"), lặp lại, mốc lớn, ghi chú ngắn. Không còn bộ chọn mốc nhắc, chuông riêng, cờ Telegram/Discord riêng.
- **Bỏ "Ghi chú nhanh" của server** (cột trái) và tùy chọn kèm ghi chú server khi tạo mã Chỉ xem; ghi chú ngắn chỉ còn gắn với từng sự kiện.
- **Kênh nhắc chỉnh một chỗ:** Cài đặt > Đồng bộ & Phân quyền > Kênh nhắc ngoài: bật/tắt Telegram, Discord (lưu trên cloud, `GET/POST /admin/notify`). Discord không tag role nào. Chưa chỉnh lần nào thì mọi kênh đã kết nối đều bật.

## Đồng bộ nhiều máy + nhắc qua Telegram/Discord

App vẫn local-first: UI, widget, hộp thư đọc/ghi SQLite trên máy, mất mạng vẫn dùng bình thường. Một task nền đẩy thay đổi lên Worker **calendar-callofdragons** (Cloudflare Workers + D1 `moc-sync`, gói miễn phí) 3 giây sau thao tác cuối, và kéo về mỗi 60 giây. Cloud có cron mỗi phút gửi nhắc về Telegram và kênh Discord, kể cả khi tắt PC.

### Phân quyền (0.5.0)

Chỉ máy Quản trị (máy của người quản lịch) được thêm, sửa, xóa, nhập inbox, gửi thử Telegram/Discord và tạo mã chia sẻ. Máy khác dùng **mã Chỉ xem**. Vai trò do cloud quyết định (`GET /auth/whoami`), app nhớ lại để dùng khi mất mạng; cả Worker lẫn Rust đều chặn ghi, giao diện chỉ ẩn nút.

| | Quản trị | Chỉ xem |
| --- | --- | --- |
| Mã | `ADMIN_SECRET` (`cca_…`), chỉ máy này, cất bằng DPAPI ở `%USERPROFILE%\CalendarCallofdragons\.cau-hinh-quan-tri.dpapi` và trong DB | `ccv_…`, Worker chỉ giữ SHA-256 (bảng `viewer_tokens`), chuỗi chia sẻ hiện đúng một lần |
| Đồng bộ | đẩy 3 giây sau thao tác, kéo mỗi 60 giây | chỉ kéo, mỗi 120 giây; mọi lệnh ghi trả 403 |
| Dữ liệu nhận | toàn bộ | server được chia sẻ + sự kiện + ghi chú sự kiện; không có ghi chú server, trạng thái cũ, cờ Telegram/Discord, Role ID |
| Inbox | bật | tắt hẳn ở tầng Rust |
| Nhắc trên PC | toast + chuông trước 5 phút | như Quản trị (chạy trên chính máy đó) |

- **Chia sẻ cho người khác:** Cài đặt > Đồng bộ & Phân quyền > Chia sẻ chỉ xem: đặt tên, chọn mọi server hoặc vài server, bấm Tạo mã Chỉ xem rồi Copy chuỗi chia sẻ (Chỉ xem). Danh sách bên dưới có lần dùng cuối và nút Thu hồi (máy kia nhận 401, dừng đồng bộ, khóa ở chế độ xem).
- **Máy mới:** không nạp dữ liệu mẫu, mở ra là màn hình dán chuỗi chia sẻ. Kết nối bằng mã Chỉ xem thì app xóa sạch lịch trên máy rồi kéo bản sạch về. Link nhỏ "Nhập mã Quản trị" dùng ô mật khẩu (không lộ mã khi stream).
- **Thêm máy Quản trị của chính mình:** Cài đặt > Đồng bộ & Phân quyền > Nâng cao: cài thêm máy Quản trị, tick xác nhận rồi mới copy được.
- Mã cũ `SYNC_SECRET` (0.3.0/0.4.0) không còn được Worker nhận.
- Lỡ bấm Ngắt kết nối trên máy Quản trị: chạy lại `cloud\DEPLOY.bat` (giữ nguyên mã Quản trị, giao lại cho app). Lịch trên máy vẫn còn, chỉ bị khóa sửa tới lúc đó.
- **Xung đột:** bản sửa có giờ mới hơn thắng. Xóa ở một máy thì máy kia xóa theo, bản sửa đến sau không làm nó sống lại. Dữ liệu mẫu không bao giờ được đẩy lên cloud.
- **Telegram:** bot của bạn: nhắc trước 5 phút, các lời nhắc cùng phút gom vào một tin.
- **Discord:** webhook tới một kênh Discord của bạn: một Embed mỗi sự kiện (màu server), giờ VN + UTC kèm đếm ngược `<t:…:R>` nên mỗi thành viên thấy đếm ngược theo giờ máy mình; không tag role nào, chặn `@everyone` từ tên sự kiện.
- **Hộp thư:** lịch nhập vào được đẩy lên cloud ngay; `remind_offsets`, `notify_*` trong file bị bỏ qua (luật 5 phút), `duration_min` giữ nguyên, `notes` (ghi chú server) bị bỏ qua và đếm ở `notes_skipped`.

### Triển khai cloud

Trong thư mục `cloud`:

| File | Làm gì |
| --- | --- |
| `DEPLOY.bat` | Đăng nhập Cloudflare (`wrangler login`), tạo hoặc dùng lại D1 `moc-sync`, migrate (có `viewer_tokens`), nạp `ADMIN_SECRET` (sinh mới ở lần đầu, giữ nguyên ở lần chạy lại), deploy, xóa `SYNC_SECRET`, kiểm tra mã cũ bị 401, cất mã Quản trị bằng DPAPI, giao cho app trên máy này, xóa mọi `cau-hinh-dong-bo*.txt` |
| `TELEGRAM.bat` | Đọc Bot Token trong clipboard, lấy Chat ID (gửi /start cho bot nếu được hỏi), nạp secret, đổi tên + ảnh đại diện bot (Bot API `setMyName`, `setMyProfilePhoto`), gửi tin thử |
| `DISCORD.bat` | Đọc Webhook URL trong clipboard, đổi tên + avatar webhook (PATCH bằng token trong URL), nạp secret, gửi Embed thử |
| `TEST.bat` | Kiểm tra phân quyền thật trên cloud: tạo mã "Chia sẻ thử nghiệm" cho một server, thử whoami/pull/403 ở mọi lệnh ghi (kể cả `/admin/notify`), rồi thu hồi và kiểm 401. Kết quả (không chứa mã) trong `test-result.txt` |
| `TEST_NOTIFY.bat` | Gửi thử Telegram + Discord bằng mã Quản trị (nhắc trước 5 phút, giờ VN + UTC) |
| `WIDGET.bat` | Bật feed công khai cho widget điện thoại, mở các server trong `cloud\widget-servers.txt` (lần đầu tự ghi mọi server đang có). Kết quả: `widget-result.txt` |
| `WIDGET_OFF.bat` | Tắt feed widget ngay (widget hiện "Lịch chưa được chia sẻ") |

Lỗi gặp khi chạy được ghi ở dòng đầu `deploy-status.txt`, chi tiết trong `*-log.txt`. Nếu bấm Start với bot muộn, chạy lại `TELEGRAM.bat` là đủ: script chờ 30 phút, token chờ được giữ tạm bằng DPAPI (chỉ user Windows của bạn mở được) và bị xóa ngay khi lấy được Chat ID.

Token, webhook và mã chỉ nằm trong Cloudflare Secrets, DB trên máy và file DPAPI, không có trong mã nguồn, bản cài hay log. Worker so mã bằng `crypto.subtle.timingSafeEqual` (trên SHA-256), không bao giờ trả mã thật trong GET; sai mã quá 20 lần/phút từ một IP thì 429, mỗi mã Chỉ xem tối đa 30 lần gọi/phút, body tối đa 512 KB.

Hai Worker chạy song song trong lúc chuyển (cùng D1) không bắn trùng: mỗi lời nhắc được "giữ chỗ" trong bảng `sent_notifications` dùng chung trước khi gửi.

Test Worker: `npm test` (lịch lặp, định dạng tin, mã) và `test/run-local.sh` + `python3 test/integration.py http://127.0.0.1:8787 <admin> /tmp/mock.jsonl` (đồng bộ, xung đột, xóa, cron, chống bắn trùng, lọc Discord) + `python3 test/auth_integration.py http://127.0.0.1:8787 <admin> <sync_cũ>` (ma trận 401/403, lọc pull Chỉ xem, thu hồi).

## Widget điện thoại (iOS + Android, qua app Claude)

- Widget trong app Claude không được mang token, nên dùng feed **công khai, chỉ đọc** `GET /widget/upcoming` (không nhận `Authorization`, bỏ qua token). Mặc định **tắt**; `WIDGET.bat` bật và chọn server, `WIDGET_OFF.bat` tắt. Tắt vẫn trả 200 (`enabled: false`), vì iPhone từ chối cài widget nếu nhận 4xx.
- Feed chỉ có: mã/tên/màu server, tên sự kiện, giờ bắt đầu/kết thúc, mốc lớn, nhãn `vn` ("02:26 31/12") và `utc` ("19:26"). Không ghi chú (trừ khi bật `widget.notes`, đang tắt), không trạng thái tick, không mã nào. Ai có URL đều đọc được các server đã mở.
- 48 giờ tới, tối đa 40 mốc, lặp lịch tính sẵn trên Worker (cùng `expand()` với cron). `?s=VIE` lọc một server (trim + viết hoa trước khi làm khóa cache; mã chưa mở hay lạ trả rỗng). Cache 60 giây ở edge, mỗi IP tối đa 60 lần/phút.
- Quản trị: `GET/POST /admin/widget` (`{enabled, notes, servers: "all" | ["VIE 991", …]}`); máy Chỉ xem bị 403.

## Nhập lịch từ Claude (hộp thư)

Chỉ máy Quản trị: app đọc thư mục `%USERPROFILE%\CalendarCallofdragons\inbox` mỗi 3 giây (máy Chỉ xem không đọc thư mục này; `lich-hien-tai.json` có trường `role`). Thả vào đó một file `.json` theo định dạng dưới đây, app tự thêm sự kiện, hiện toast "Calendar Callofdragons đã thêm N mốc", rồi chuyển file sang `inbox\processed\` kèm báo cáo `*.result.json` (đã thêm, bỏ qua vì trùng, lỗi). Skill `/lich-callofdragons` của Claude dùng đúng cơ chế này. Cài đặt > Nhập lịch từ Claude > Mở thư mục.

```json
{
  "calendar_import": 1,
  "source": "claude:/lich-callofdragons",
  "items": [
    {
      "server": { "code": "991", "name": "991" },
      "title": "Hạn báo danh Trận Chiến Pren Hynafol",
      "start": "2027-01-02T00:00:00Z",
      "is_major": true,
      "note": "Ghi chú ngắn hiện ở panel chi tiết"
    }
  ]
}
```

- `start` / `until`: ISO 8601 bắt buộc có múi giờ (`Z` hoặc `+07:00`).
- `recurrence` (tùy chọn): `{"kind":"daily","every":1}`, `{"kind":"weekly","days":[1,3,5]}` (0 = Chủ Nhật), `{"kind":"interval","everyMin":240}`.
- Server tìm theo mã, rồi theo tên, rồi theo số có trong tên; không có thì tạo mới với màu chưa dùng.
- Nhập lại cùng file không tạo trùng: cùng server + cùng tên + cùng giờ bắt đầu thì bỏ qua.
- File soạn cho bản cũ (`"moc_import": 1`) vẫn nhập được.
- `%USERPROFILE%\CalendarCallofdragons\lich-hien-tai.json`: server và sự kiện đang có (kèm `totals` đếm toàn bộ, `role`, `rules`, `sync_ok_at`), app tự cập nhật, để bên ngoài đọc mà không đụng vào DB.

## Thông báo trên Windows

- Toast chỉ hiện đúng tên **Calendar Callofdragons** và icon của app ở **bản đã cài**: bộ cài tạo shortcut Start Menu mang AppUserModelID `vn.mzi.calendar-callofdragons`. Chạy thẳng `target\release\calendar-callofdragons.exe` hay `npm run tauri dev` thì Windows hiện toast dưới tên PowerShell.
- Toast chỉ để báo, không gắn nút. Plugin `tauri-plugin-notification` 2.8 ghi rõ: trên Windows chỉ báo được cú click khi toast còn trên màn hình, không báo khi toast đã vào Action Center. Lúc chơi game, Windows còn có thể tự bật Không làm phiền và chặn banner toast.
- Vì vậy mỗi lần nhắc cũng mở một banner trong widget (nút "Đánh dấu xong" và "Nhắc lại 5 phút") và tạm đưa widget lên trên cùng tới khi xử lý xong.
- Chuông do app tự phát (chỉnh âm lượng trong Cài đặt), nên vẫn kêu khi toast bị chặn. Muốn toast vẫn hiện lúc chơi game: Settings > System > Notifications, thêm Calendar Callofdragons vào danh sách ưu tiên.

## Dữ liệu

- File: `%APPDATA%\vn.mzi.calendar-callofdragons\calendar-callofdragons.db` (SQLite, WAL). File hỏng thì app tự cất sang `calendar-callofdragons.db.broken-<thời gian>` và tạo file mới, không thoát im lặng.
- **Chuyển từ Mốc (≤ 0.3.0):** lần đầu chạy, chưa có DB mới mà còn `%APPDATA%\vn.mzi.moc\moc.db` thì app chép sang bằng `VACUUM INTO` (đọc cả phần trong `-wal`, giữ nguyên sự kiện, ghi chú, cấu hình đồng bộ; file cũ không bị sửa). Thư mục `%USERPROFILE%\Moc` được gộp sang `%USERPROFILE%\CalendarCallofdragons` một lần (đánh dấu bằng `.da-chuyen-tu-Moc.txt`). Bộ cài chuyển luôn mục "khởi động cùng Windows" sang tên mới.
- Từ 0.5.0, máy mới không tự nạp dữ liệu mẫu: màn hình đầu là ô dán chuỗi chia sẻ. Máy Quản trị vẫn nạp được mẫu ở Cài đặt > Dữ liệu.
- 0.6.0 không còn ghi chú server: ghi chú cũ có `server_id` vẫn giữ nguyên trong DB và trên cloud, app không đọc tới, nên lên/xuống bản không mất dữ liệu. Cột `utc_offset_min`, `remind_offsets`, cờ Telegram/Discord cũ cũng giữ nguyên, chỉ không dùng nữa.
- **Cài đặt > Dữ liệu > Xóa toàn bộ dữ liệu mẫu**: xóa server, sự kiện và ghi chú mẫu. Những gì bạn tự thêm hoặc đã sửa (kể cả server mẫu đã đổi tên) được giữ lại. Từ đó app không tự nạp mẫu nữa.
- **Nạp lại dữ liệu mẫu**: bỏ bộ mẫu cũ, nạp bộ mới theo giờ hiện tại, không đụng tới dữ liệu của bạn.

## Thao tác chính

| Ở đâu | Làm gì |
| --- | --- |
| Icon khay hệ thống | Bấm trái: bật/tắt widget. Bấm phải: mở lịch, chọn lớp widget, tạm tắt nhắc 1 giờ (icon chuyển xám), khởi động cùng Windows, thoát |
| Widget | Kéo thanh trên cùng để di chuyển. Nút mở rộng mở cửa sổ chính |
| Mở app lần nữa (Start Menu, shortcut) | Mở cửa sổ lịch ở bản đang chạy, không chạy bản thứ hai |
| Cửa sổ chính | Nút thu gọn trả về widget; nút đóng chỉ ẩn xuống khay |
| Cột trái | Bấm server để lọc; số bên phải là số sự kiện hôm nay |
| Thêm sự kiện | Chọn nhiều server để tạo cùng lúc; nhập theo Giờ UTC hoặc Giờ VN (UTC+7), một dòng quy đổi đủ giờ lẫn ngày |

Lớp widget "Luôn ở dưới" giữ widget dưới mọi cửa sổ, nhưng Win+D (Show desktop) vẫn ẩn nó. Ghim thật vào desktop kiểu Rainmeter để dành cho bản sau.

## Phát triển

```powershell
npm install
npm run tauri dev        # chạy app với hot reload
npm run dev              # chỉ giao diện, chạy trong trình duyệt với backend giả lập
```

Giao diện trên trình duyệt (không cần Rust, `src/lib/mock.ts` thay cho backend):

- Cửa sổ chính: http://localhost:1420/main.html
- Widget: http://localhost:1420/widget.html, thêm `?banner` để xem banner nhắc việc, `?empty` để xem lúc chưa có server

Kiểm tra:

```powershell
cargo test --workspace                          # lặp lịch, nhắc 5 phút, tick/nhắc lại, DB, đồng bộ, phân quyền, chuyển DB cũ
cargo clippy --workspace --all-targets          # không cảnh báo
npm test                                        # bố cục xương cá, giờ UTC/VN, trạng thái việc, bộ đếm còn X/Y
npm run check                                   # svelte-check, không lỗi, không cảnh báo
```

## Cấu trúc

```text
BUILD_WINDOWS.bat     Tạo bản cài NSIS
MEASURE_RAM_CPU.bat   Đo RAM/CPU bản đang chạy
crates/calendar-core/ Logic thuần, không phụ thuộc Tauri: model, lặp lịch, nhắc việc, SQLite, dữ liệu mẫu
src-tauri/src/
  main.rs             Plugin, setup, mở DB, đăng ký lệnh
  commands.rs         Lệnh IPC cho frontend
  scheduler.rs        Vòng lặp nhắc việc: ngủ tới mốc kế tiếp, tối đa 60 giây
  notify.rs           Toast + chuông + banner trong widget
  windows.rs          Widget/cửa sổ chính, 3 chế độ lớp, hạ bộ nhớ WebView2 khi ẩn
  tray.rs, sound.rs, state.rs
src-tauri/icons/      Icon app (sinh bằng `tauri icon`) + tray.png, tray-muted.png
src/
  widget/             Widget thu gọn + mini-banner
  app/                Cửa sổ chính: sidebar, toolbar, Ngày/Tuần/Tháng, panel chi tiết, form
  lib/                api, đồng hồ dùng chung, bố cục xương cá, token, component
scripts/
  build-windows.ps1   Phần việc của BUILD_WINDOWS.bat
  use-icon.ps1        Thay icon từ ảnh bất kỳ
  measure.ps1         Phần việc của MEASURE_RAM_CPU.bat
  make_assets.py      Sinh tiếng chuông và icon mặc định
```
