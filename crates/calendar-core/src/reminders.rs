//! Lịch nhắc trên PC. Từ 0.6.0 mọi sự kiện nhắc đúng một lần, trước 5 phút (khớp cloud/src/schedule.ts),
//! mọi server theo giờ UTC+0; tick xong và "Nhắc lại 5 phút" giữ như cũ.

use std::collections::HashMap;

use serde::Serialize;

use crate::model::{Event, Ms, OccState, LEAD_MIN, MINUTE};
use crate::recurrence::expand;

/// Bỏ lỡ quá khoảng này (máy tắt, sleep) thì không bắn toast dồn nữa.
pub const GRACE: Ms = 2 * MINUTE;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub event_id: i64,
    pub server_id: i64,
    pub title: String,
    pub occ_utc: Ms,
    pub end_utc: Ms,
    pub fire_at: Ms,
    /// Số phút trước giờ; `None` là lần nhắc lại sau khi bấm "Nhắc lại 5 phút".
    pub offset_min: Option<i32>,
    pub sound: bool,
}

/// Ảnh chụp dữ liệu đủ để tính lịch nhắc, không cần giữ khóa DB.
pub struct Plan<'a> {
    pub events: &'a [Event],
    pub states: &'a HashMap<(i64, Ms), OccState>,
}

impl Plan<'_> {
    fn is_closed(&self, event_id: i64, occ: Ms) -> bool {
        self.states
            .get(&(event_id, occ))
            .is_some_and(|s| s.done_at.is_some() || s.skipped)
    }

    /// Mọi lời nhắc có `fire_at` trong (after, until], sắp theo thời gian.
    pub fn between(&self, after: Ms, until: Ms) -> Vec<Reminder> {
        let mut out = Vec::new();
        // Mốc nhắc đã lưu từ bản cũ (vd [180, 30]) được chuẩn hóa: chỉ còn trước 5 phút
        let lead = LEAD_MIN as Ms * MINUTE;
        for ev in self.events {
            // Lần lặp bắt đầu trong (after, until + lead] mới có mốc nhắc rơi vào cửa sổ (giờ UTC+0)
            for occ in expand(ev, 0, after + 1, until + lead + 1) {
                if occ <= after || self.is_closed(ev.id, occ) {
                    continue;
                }
                let fire_at = occ - lead;
                if fire_at > after && fire_at <= until {
                    out.push(Reminder {
                        event_id: ev.id,
                        server_id: ev.server_id,
                        title: ev.title.clone(),
                        occ_utc: occ,
                        end_utc: occ + ev.duration_ms(),
                        fire_at,
                        offset_min: Some(LEAD_MIN),
                        // Chuông riêng từng sự kiện đã bỏ: theo công tắc chung trong Cài đặt
                        sound: true,
                    });
                }
            }
        }

        // Lời nhắc snooze được lưu trong DB nên vẫn còn sau khi khởi động lại
        for (&(event_id, occ), st) in self.states {
            let Some(at) = st.snooze_until else { continue };
            if at <= after || at > until || self.is_closed(event_id, occ) {
                continue;
            }
            if let Some(ev) = self.events.iter().find(|e| e.id == event_id) {
                out.push(Reminder {
                    event_id,
                    server_id: ev.server_id,
                    title: ev.title.clone(),
                    occ_utc: occ,
                    end_utc: occ + ev.duration_ms(),
                    fire_at: at,
                    offset_min: None,
                    sound: true,
                });
            }
        }

        out.sort_by_key(|r| (r.fire_at, r.event_id));
        out
    }

    /// Mốc nhắc gần nhất sau `after`, tìm trong `horizon`.
    pub fn next_after(&self, after: Ms, horizon: Ms) -> Option<Ms> {
        self.between(after, after + horizon)
            .first()
            .map(|r| r.fire_at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Recurrence, DAY, HOUR};

    const D0: Ms = 1_798_588_800_000;

    fn ev(id: i64, start: Ms, offsets: Vec<i32>, rec: Option<Recurrence>) -> Event {
        Event {
            id,
            server_id: 1,
            title: format!("e{id}"),
            start_utc: start,
            duration_min: 0,
            recurrence: rec,
            until_utc: None,
            remind_offsets: offsets,
            notify_telegram: true,
            notify_discord: None,
            sound: true,
            is_major: false,
        }
    }

    #[test]
    fn fires_once_five_minutes_before_whatever_old_offsets_say() {
        // Sự kiện lưu từ trước 0.6.0 với [15, 5, 0] chỉ còn nhắc trước 5 phút
        let events = vec![ev(1, D0 + HOUR, vec![15, 5, 0], None)];
        let states = HashMap::new();
        let plan = Plan {
            events: &events,
            states: &states,
        };
        let got: Vec<_> = plan
            .between(D0, D0 + 2 * HOUR)
            .iter()
            .map(|r| r.offset_min)
            .collect();
        assert_eq!(got, vec![Some(5)]);
        // Cửa sổ mở bên trái: mốc đúng bằng `after` không bắn lại
        assert!(plan.between(D0 + HOUR, D0 + 2 * HOUR).is_empty());
    }

    #[test]
    fn done_occurrence_is_silent_but_next_day_is_not() {
        let events = vec![ev(
            1,
            D0 + HOUR,
            vec![5],
            Some(Recurrence::Daily { every: 1 }),
        )];
        let states = HashMap::from([(
            (1, D0 + HOUR),
            OccState {
                done_at: Some(D0),
                ..Default::default()
            },
        )]);
        let plan = Plan {
            events: &events,
            states: &states,
        };
        let got = plan.between(D0, D0 + 2 * DAY);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].occ_utc, D0 + DAY + HOUR);
    }

    #[test]
    fn snooze_survives_and_fires_once() {
        let events = vec![ev(1, D0 + HOUR, vec![5], None)];
        let snooze = D0 + HOUR + 5 * MINUTE;
        let states = HashMap::from([(
            (1, D0 + HOUR),
            OccState {
                snooze_until: Some(snooze),
                ..Default::default()
            },
        )]);
        let plan = Plan {
            events: &events,
            states: &states,
        };
        let got = plan.between(D0 + HOUR, D0 + 2 * HOUR);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].fire_at, got[0].offset_min), (snooze, None));
        assert_eq!(plan.next_after(D0, DAY), Some(D0 + 55 * MINUTE));
    }
}
