use std::time::Duration;

use calendar_core::reminders::{Plan, GRACE};
use calendar_core::{now_ms, Ms, DAY};
use tauri::{AppHandle, Manager};

use crate::notify;
use crate::state::AppState;

const KV_LAST_CHECK: &str = "scheduler.last_check";
/// Ngủ tối đa 60 giây rồi so lại giờ hệ thống: xử lý được sleep/hibernate và đổi giờ máy
/// mà chỉ tốn 1 lần thức mỗi phút.
const MAX_SLEEP_MS: Ms = 60_000;

pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            let wait = match tick(&app, now_ms()) {
                Ok(ms) => ms,
                Err(e) => {
                    eprintln!("[scheduler] {e}");
                    MAX_SLEEP_MS
                }
            };
            let state = app.state::<AppState>();
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(wait as u64)) => {}
                _ = state.wake.notified() => {}
            }
        }
    });
}

/// Bắn các lời nhắc tới hạn và trả về số ms nên ngủ tới lần kiểm tra sau.
fn tick(app: &AppHandle, now: Ms) -> calendar_core::Result<Ms> {
    let state = app.state::<AppState>();
    // Giữ khóa DB ngắn nhất có thể: chỉ đọc/ghi rồi nhả trước khi gọi UI
    let (due, next, servers, notes, settings) = {
        let db = state.db();
        let last: Ms = db
            .kv_get(KV_LAST_CHECK)?
            .and_then(|s| s.parse().ok())
            .unwrap_or(now);
        // Máy tắt hay sleep lâu thì không bắn dồn: chỉ nhìn lại tối đa GRACE
        let after = last.clamp(now - GRACE, now);

        let events = db.list_events()?;
        let states = db.states()?;
        // 0.6.0: mọi server giờ UTC+0, mọi sự kiện nhắc trước 5 phút (Plan tự chuẩn hóa)
        let plan = Plan {
            events: &events,
            states: &states,
        };
        let due = plan.between(after, now);
        let next = plan.next_after(now, 2 * DAY);

        db.kv_set(KV_LAST_CHECK, &now.to_string())?;
        // Snooze đã bắn thì xóa để không treo trong DB
        for r in due.iter().filter(|r| r.offset_min.is_none()) {
            db.set_snooze(r.event_id, r.occ_utc, None)?;
        }
        (
            due,
            next,
            db.list_servers()?,
            db.event_notes()?,
            db.load_settings()?,
        )
    };

    let muted = settings.mute_until.is_some_and(|m| m > now);
    // Hết giờ tạm tắt thì icon khay tự trở lại màu thường
    crate::tray::show_mute(app, muted);
    if !muted {
        let mut chime = false;
        for r in &due {
            let server = servers.iter().find(|s| s.id == r.server_id);
            let note = notes.get(&r.event_id).map(String::as_str);
            chime |= notify::remind(app, r, server, note, &settings);
        }
        if chime {
            crate::sound::play_chime(settings.sound_volume);
        }
    }

    Ok(next.map_or(MAX_SLEEP_MS, |t| (t - now).clamp(200, MAX_SLEEP_MS)))
}
