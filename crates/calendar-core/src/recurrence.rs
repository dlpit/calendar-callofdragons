use crate::model::{Event, Ms, Recurrence, DAY, MINUTE};

/// Chặn trường hợp lặp dày bất thường làm phình kết quả.
const MAX_PER_EVENT: usize = 5_000;
pub const MIN_INTERVAL_MIN: u32 = 15;

/// 0 = Chủ Nhật … 6 = Thứ Bảy, tính theo giờ treo tường của server.
pub fn weekday(at: Ms, offset_min: i32) -> u8 {
    let local = at + offset_min as Ms * MINUTE;
    // 1970-01-01 là thứ Năm (4)
    ((local.div_euclid(DAY) + 4).rem_euclid(7)) as u8
}

/// Giờ bắt đầu của mọi lần lặp có khoảng [at, at + duration) chạm vào [from, to).
/// Sự kiện đang diễn ra (bắt đầu trước `from`, chưa kết thúc) vẫn được trả về.
pub fn expand(ev: &Event, offset_min: i32, from: Ms, to: Ms) -> Vec<Ms> {
    let dur = ev.duration_ms();
    let touches = |at: Ms| at < to && (at >= from || at + dur > from);
    let after_until = |at: Ms| ev.until_utc.is_some_and(|u| at > u);
    // Lần sớm nhất còn có thể chạm `from`
    let lo = from - dur;
    let mut out = Vec::new();

    let mut walk = |period: Ms, keep: &dyn Fn(Ms) -> bool| {
        let mut k = if lo > ev.start_utc {
            (lo - ev.start_utc) / period
        } else {
            0
        };
        loop {
            let at = ev.start_utc + k * period;
            if at >= to || after_until(at) || out.len() >= MAX_PER_EVENT {
                break;
            }
            if keep(at) && touches(at) {
                out.push(at);
            }
            k += 1;
        }
    };

    match &ev.recurrence {
        None => {
            if touches(ev.start_utc) && !after_until(ev.start_utc) {
                out.push(ev.start_utc);
            }
        }
        Some(Recurrence::Daily { every }) => walk((*every).max(1) as Ms * DAY, &|_| true),
        Some(Recurrence::Interval { every_min }) => {
            walk((*every_min).max(MIN_INTERVAL_MIN) as Ms * MINUTE, &|_| true)
        }
        Some(Recurrence::Weekly { days }) if !days.is_empty() => {
            // Đi từng ngày, giữ giờ trong ngày của lần đầu, lọc theo thứ (giờ server)
            walk(DAY, &|at| days.contains(&weekday(at, offset_min)))
        }
        Some(Recurrence::Weekly { .. }) => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::HOUR;

    fn ev(start: Ms, dur_min: i32, rec: Option<Recurrence>) -> Event {
        Event {
            id: 1,
            server_id: 1,
            title: "t".into(),
            start_utc: start,
            duration_min: dur_min,
            recurrence: rec,
            until_utc: None,
            remind_offsets: vec![5],
            sound: true,
            is_major: false,
            notify_telegram: true,
            notify_discord: None,
        }
    }

    // 2026-12-30 00:00 UTC, một thứ Tư
    const D0: Ms = 1_798_588_800_000;

    #[test]
    fn weekday_respects_server_offset() {
        assert_eq!(weekday(D0, 0), 3);
        // 23:00 UTC thứ Tư = 06:00 thứ Năm ở UTC+7
        assert_eq!(weekday(D0 + 23 * HOUR, 7 * 60), 4);
        assert_eq!(weekday(D0, -60), 2);
    }

    #[test]
    fn single_event_inside_and_outside_range() {
        let e = ev(D0 + 10 * HOUR, 0, None);
        assert_eq!(expand(&e, 0, D0, D0 + DAY), vec![D0 + 10 * HOUR]);
        assert!(expand(&e, 0, D0 + 11 * HOUR, D0 + DAY).is_empty());
    }

    #[test]
    fn ongoing_occurrence_is_included() {
        // 09:00 kéo dài 120 phút, truy vấn từ 10:00 vẫn thấy
        let e = ev(D0 + 9 * HOUR, 120, None);
        assert_eq!(
            expand(&e, 0, D0 + 10 * HOUR, D0 + 12 * HOUR),
            vec![D0 + 9 * HOUR]
        );
        assert!(expand(&e, 0, D0 + 11 * HOUR, D0 + 12 * HOUR).is_empty());
    }

    #[test]
    fn daily_every_two_days() {
        let e = ev(D0 + HOUR, 0, Some(Recurrence::Daily { every: 2 }));
        let got = expand(&e, 0, D0 + 3 * DAY, D0 + 7 * DAY);
        assert_eq!(got, vec![D0 + 4 * DAY + HOUR, D0 + 6 * DAY + HOUR]);
    }

    #[test]
    fn weekly_uses_server_weekday() {
        // Thứ Hai và thứ Sáu lúc 12:00 UTC
        let e = ev(
            D0 + 12 * HOUR,
            0,
            Some(Recurrence::Weekly { days: vec![1, 5] }),
        );
        let got = expand(&e, 0, D0, D0 + 7 * DAY);
        // thứ Sáu 01/01 và thứ Hai 04/01
        assert_eq!(
            got,
            vec![D0 + 2 * DAY + 12 * HOUR, D0 + 5 * DAY + 12 * HOUR]
        );
    }

    #[test]
    fn interval_clamped_and_until_honoured() {
        let mut e = ev(D0, 0, Some(Recurrence::Interval { every_min: 5 }));
        e.until_utc = Some(D0 + HOUR);
        // 5 phút bị kẹp lên 15 phút: 00:00, 00:15, 00:30, 00:45, 01:00
        assert_eq!(expand(&e, 0, D0, D0 + DAY).len(), 5);
    }

    #[test]
    fn range_far_after_start_jumps_directly() {
        let e = ev(D0 - 400 * DAY, 0, Some(Recurrence::Daily { every: 1 }));
        assert_eq!(expand(&e, 0, D0, D0 + DAY), vec![D0]);
    }
}
