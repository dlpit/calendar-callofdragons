use calendar_core::reminders::Reminder;
use calendar_core::{Ms, Server, Settings, DAY, MINUTE, VN_OFFSET};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

use crate::windows;

/// Dữ liệu cho mini-banner trong widget, nơi có 2 nút "Đánh dấu xong" và "Nhắc lại 5 phút".
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderPayload {
    #[serde(flatten)]
    pub reminder: Reminder,
    pub headline: String,
}

/// "HH:MM" ở múi lệch `offset` so với UTC.
fn hm(ms: Ms, offset: Ms) -> String {
    let m = (ms + offset).rem_euclid(DAY) / MINUTE;
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// "07:00 giờ VN (00:00 UTC)": giờ VN = giờ UTC + 7, cố định, không theo múi giờ của máy.
pub fn vn_utc(ms: Ms) -> String {
    format!("{} giờ VN ({} UTC)", hm(ms, VN_OFFSET), hm(ms, 0))
}

pub fn headline(r: &Reminder) -> String {
    match r.offset_min {
        Some(0) => format!("{} bắt đầu", r.title),
        Some(m) => format!("{} sau {m} phút", r.title),
        None => format!("Nhắc lại: {}", r.title),
    }
}

/// Bắn một lời nhắc ra toast của Windows và banner trong widget.
/// Trả về `true` nếu lời nhắc này cần chuông; scheduler gom lại và chỉ phát một lần mỗi lượt,
/// để 4 server cùng "Reset ngày" lúc 00:00 không thành 4 tiếng chuông chồng nhau.
///
/// Toast không gắn nút bấm: trên Windows plugin chỉ báo được cú click khi toast còn trên màn hình,
/// mất tác dụng khi toast đã vào Action Center hoặc bị Không làm phiền chặn. Hai nút nằm ở banner.
pub fn remind(
    app: &AppHandle,
    r: &Reminder,
    server: Option<&Server>,
    note: Option<&str>,
    settings: &Settings,
) -> bool {
    let headline = headline(r);
    let mut body = match server {
        Some(s) => format!("{} {}, {}", s.code, s.name, vn_utc(r.occ_utc)),
        None => vn_utc(r.occ_utc),
    };
    if let Some(note) = note.filter(|n| !n.is_empty()) {
        let excerpt: String = note.chars().take(90).collect();
        body.push_str(&format!("\n{excerpt}"));
    }

    // Không đặt `sound`: toast im lặng, tiếng duy nhất là chuông của app (có chỉnh âm lượng
    // và vẫn kêu khi Windows tự bật Không làm phiền lúc chơi game)
    let _ = app
        .notification()
        .builder()
        .title(&headline)
        .body(&body)
        .show();
    // Hiện widget (và đánh thức WebView2) trước khi phát sự kiện banner
    windows::raise_widget(app);
    let _ = app.emit_to(
        windows::WIDGET,
        "reminder",
        ReminderPayload {
            reminder: r.clone(),
            headline,
        },
    );
    // Chuông theo một công tắc chung trong Cài đặt (0.6.0 bỏ chuông riêng từng sự kiện)
    settings.sound_enabled
}

#[cfg(test)]
mod tests {
    use super::*;
    use calendar_core::HOUR;

    const D0: Ms = 1_798_588_800_000; // 2026-12-30 00:00 UTC

    #[test]
    fn vn_time_is_utc_plus_seven() {
        assert_eq!(vn_utc(D0), "07:00 giờ VN (00:00 UTC)");
        // 18:00 UTC ngày 30/12 = 01:00 giờ VN ngày 31/12
        assert_eq!(vn_utc(D0 + 18 * HOUR), "01:00 giờ VN (18:00 UTC)");
    }
}
