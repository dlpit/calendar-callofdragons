//! Dữ liệu mẫu cho bản chạy thử: 4 server, lịch lặp hằng ngày/tuần/chu kỳ,
//! cộng vài sự kiện tính theo giờ hiện tại để test ngay widget, "Đang diễn ra" và thông báo.

use crate::model::*;
use crate::{Db, Result};

pub fn seed(db: &mut Db, now: Ms) -> Result<()> {
    let servers = [
        ("S1", "1286 Main", "s1"),
        ("S2", "1530 Farm", "s2"),
        ("S3", "1702 Alt", "s3"),
        ("S4", "2051 Mùa mới", "s4"),
    ];
    let mut ids = Vec::new();
    for (code, name, color) in servers {
        // Server mẫu được giữ lại lúc xóa mẫu (vì có việc của người dùng) thì dùng lại
        let id = match db.find_demo_server(code, name)? {
            Some(id) => id,
            None => {
                db.save_server(
                    ServerInput {
                        id: None,
                        code: code.into(),
                        name: name.into(),
                        color: color.into(),
                        utc_offset_min: 0,
                        ..Default::default()
                    },
                    now,
                )?
                .id
            }
        };
        ids.push(id);
    }
    let [s1, s2, s3, s4] = [ids[0], ids[1], ids[2], ids[3]];

    // Nửa đêm UTC hôm nay; Call of Dragons dùng giờ UTC nên giờ server = giờ UTC
    let d0 = now.div_euclid(DAY) * DAY;
    // Lịch lặp bắt đầu từ 7 ngày trước để xem tuần/tháng có dữ liệu
    let at = |h: i64, m: i64| d0 - 7 * DAY + h * HOUR + m * MINUTE;
    // Làm tròn lên phút kế tiếp cho các mốc demo tương đối
    let soon = |mins: i64| (now.div_euclid(MINUTE) + 1 + mins) * MINUTE;

    let daily = Some(Recurrence::Daily { every: 1 });
    let weekly = |days: &[u8]| {
        Some(Recurrence::Weekly {
            days: days.to_vec(),
        })
    };

    // server, tiêu đề, bắt đầu, thời lượng, lặp, nhắc trước, mốc lớn
    type Row<'a> = (i64, &'a str, Ms, i32, Option<Recurrence>, Vec<i32>, bool);
    #[rustfmt::skip]
    let drafts: Vec<Row> = vec![
        (s1, "Reset ngày", at(0, 0), 0, daily.clone(), vec![0], false),
        (s1, "Rally Behemoth", at(7, 24), 0, daily.clone(), vec![15, 5, 0], false),
        (s1, "Giải đấu liên minh", at(13, 0), 60, weekly(&[6]), vec![30, 5], true),
        (s2, "Nhận quà đăng nhập", at(7, 0), 0, daily.clone(), vec![0], false),
        (s2, "Gia hạn khiên", at(7, 57), 0, Some(Recurrence::Daily { every: 2 }), vec![15, 5], false),
        (s2, "Săn Behemoth cấp 4", at(11, 30), 30, weekly(&[1, 3, 5]), vec![15, 5], false),
        (s2, "Đổi ca farm", at(15, 0), 0, daily.clone(), vec![5], false),
        (s3, "Hỗ trợ xây dựng", at(2, 15), 0, daily.clone(), vec![5], false),
        (s3, "Tiếp viện thành chính", at(1, 30), 0, Some(Recurrence::Interval { every_min: 240 }), vec![5], false),
        (s4, "Reset ngày", at(0, 0), 0, daily.clone(), vec![0], false),
        (s4, "Họp liên minh", at(13, 0), 45, weekly(&[0, 3]), vec![30, 5], false),
        (s4, "Mở rương liên minh", at(9, 15), 0, daily, vec![5], false),
        // Demo tương đối: nhắc sau ~1 phút, một sự kiện đang chạy, một mốc lớn chiều nay
        (s2, "Thử thông báo", soon(5), 0, None, vec![5, 0], false),
        (s3, "Sự kiện Tiền tuyến", soon(-26), 90, None, vec![5], false),
        (s3, "Chiến trường liên minh", soon(120), 60, None, vec![30, 15, 5], true),
    ];

    let drafts: Vec<EventDraft> = drafts
        .into_iter()
        .map(
            |(server_id, title, start_utc, duration_min, recurrence, remind_offsets, is_major)| {
                EventDraft {
                    server_id,
                    title: title.into(),
                    start_utc,
                    duration_min,
                    recurrence,
                    until_utc: None,
                    remind_offsets,
                    sound: true,
                    is_major,
                    notify_telegram: true,
                    notify_discord: None,
                }
            },
        )
        .collect();
    let event_ids = db.create_events(&drafts, now)?;

    // Giả lập đã dùng app một tuần: việc kết thúc quá 1 giờ được tick sẵn,
    // riêng Rally Behemoth hôm nay để trống để thấy trạng thái "Đã lỡ"
    let rally = event_ids[1];
    for o in db.occurrences(now - 7 * DAY, now - HOUR)? {
        let skip = o.end_utc > now - HOUR || (o.event_id == rally && o.at_utc >= now - DAY);
        if !skip {
            db.set_done(o.event_id, o.at_utc, true, now)?;
        }
    }

    db.set_event_note(
        event_ids[1],
        "Mang kỵ binh, tập trung cổng Bắc. Ping nhóm Discord trước 10 phút.",
        now,
    )?;
    // 0.6.0 bỏ ghi chú server: dữ liệu mẫu chỉ còn ghi chú gắn với sự kiện
    db.mark_demo(&ids, &event_ids)
}
