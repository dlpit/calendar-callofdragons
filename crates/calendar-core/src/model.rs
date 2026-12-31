use serde::{Deserialize, Serialize};

/// Unix epoch milliseconds, luôn là UTC. Từ 0.6.0 mọi server chạy giờ UTC+0 (giờ của Call of Dragons).
pub type Ms = i64;
pub const MINUTE: Ms = 60_000;
pub const HOUR: Ms = 60 * MINUTE;
pub const DAY: Ms = 24 * HOUR;
/// Giờ VN = giờ UTC + 7 (Việt Nam không có giờ mùa hè). 00:00 UTC = 07:00 giờ VN là ngày mới trong game.
pub const VN_OFFSET: Ms = 7 * HOUR;
/// Mọi sự kiện nhắc đúng một lần, trước chừng này phút, trên mọi kênh (PC, Telegram, Discord).
pub const LEAD_MIN: i32 = 5;

/// 8 token màu tuyến; DB lưu token chứ không lưu hex để đổi theme khỏi migrate.
pub const SERVER_COLORS: [&str; 8] = ["s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub color: String,
    pub utc_offset_min: i32,
    pub sort_order: i32,
    /// Sự kiện của server này mặc định gửi vào kênh Discord (từng sự kiện có thể ghi đè).
    pub notify_discord: bool,
    /// Role được tag khi gửi Discord, vd "123456789012345678".
    pub discord_role_id: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInput {
    pub id: Option<i64>,
    pub code: String,
    pub name: String,
    pub color: String,
    /// Bỏ qua từ 0.6.0: luôn lưu 0 (UTC+0). Giữ field để bản cũ gửi lên vẫn đọc được.
    #[serde(default)]
    pub utc_offset_min: i32,
    #[serde(default)]
    pub notify_discord: bool,
    #[serde(default)]
    pub discord_role_id: Option<String>,
}

/// Quy tắc lặp, luôn tính theo giờ UTC của game (mọi server UTC+0).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Recurrence {
    /// Mỗi `every` ngày.
    Daily { every: u32 },
    /// Các thứ trong tuần, 0 = Chủ Nhật … 6 = Thứ Bảy.
    Weekly { days: Vec<u8> },
    /// Chu kỳ cố định tính bằng phút (tối thiểu 15).
    #[serde(rename_all = "camelCase")]
    Interval { every_min: u32 },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: i64,
    pub server_id: i64,
    pub title: String,
    /// Lần xảy ra đầu tiên.
    pub start_utc: Ms,
    pub duration_min: i32,
    pub recurrence: Option<Recurrence>,
    /// Ngừng lặp sau mốc này (so với giờ bắt đầu của từng lần).
    pub until_utc: Option<Ms>,
    /// Phút nhắc trước giờ, vd [30, 15, 5, 0].
    pub remind_offsets: Vec<i32>,
    pub sound: bool,
    pub is_major: bool,
    /// Gửi nhắc về Telegram (qua cloud).
    pub notify_telegram: bool,
    /// Gửi vào kênh Discord: `None` = theo cờ của server.
    pub notify_discord: Option<bool>,
}

impl Event {
    pub fn duration_ms(&self) -> Ms {
        self.duration_min.max(0) as Ms * MINUTE
    }
}

/// Dữ liệu từ form. Tạo nhiều server cùng lúc = gửi nhiều draft trong một lệnh.
/// Form 0.6.0 gửi tên, server, giờ, thời lượng, lặp lại, mốc lớn; mốc nhắc, chuông và cờ Telegram/Discord
/// có mặc định và bị chuẩn hóa khi lưu.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventDraft {
    pub server_id: i64,
    pub title: String,
    pub start_utc: Ms,
    #[serde(default)]
    pub duration_min: i32,
    pub recurrence: Option<Recurrence>,
    pub until_utc: Option<Ms>,
    #[serde(default = "lead")]
    pub remind_offsets: Vec<i32>,
    #[serde(default = "yes")]
    pub sound: bool,
    pub is_major: bool,
    #[serde(default = "yes")]
    pub notify_telegram: bool,
    #[serde(default)]
    pub notify_discord: Option<bool>,
}

impl EventDraft {
    /// Luật 0.6.0: nhắc trước 5 phút, chuông + kênh ngoài theo Cài đặt chung (thời lượng giữ nguyên).
    pub fn normalized(&self) -> Self {
        Self {
            remind_offsets: lead(),
            sound: true,
            notify_telegram: true,
            notify_discord: None,
            ..self.clone()
        }
    }
}

fn yes() -> bool {
    true
}

/// Mốc nhắc duy nhất của mọi sự kiện: `[5]`.
pub fn lead() -> Vec<i32> {
    vec![LEAD_MIN]
}

/// Trạng thái riêng của một lần lặp: tick hôm nay không đánh dấu luôn ngày mai.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OccState {
    pub done_at: Option<Ms>,
    pub skipped: bool,
    pub snooze_until: Option<Ms>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Occurrence {
    pub event_id: i64,
    pub server_id: i64,
    pub title: String,
    pub at_utc: Ms,
    /// Bằng `at_utc` nếu sự kiện không có thời lượng.
    pub end_utc: Ms,
    pub is_major: bool,
    pub recurring: bool,
    /// Luôn `[5]` từ 0.6.0 (nhắc trước 5 phút cố định).
    pub remind_offsets: Vec<i32>,
    pub done: bool,
    pub snooze_until: Option<Ms>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: i64,
    pub server_id: Option<i64>,
    pub event_id: Option<i64>,
    pub body: String,
    pub updated_at: Ms,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteInput {
    pub id: Option<i64>,
    pub server_id: Option<i64>,
    pub body: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum WidgetLayer {
    #[default]
    Normal,
    Top,
    Bottom,
}

/// Toàn bộ cài đặt lưu thành một JSON; field mới tự lấy default khi đọc bản cũ.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: Theme,
    pub widget_layer: WidgetLayer,
    /// Alpha của nền widget, 0.6–1.0. Chữ không bị mờ theo.
    pub widget_opacity: f32,
    pub widget_filter: Option<i64>,
    pub sound_enabled: bool,
    /// 0.0–1.0
    pub sound_volume: f32,
    pub default_reminders: Vec<i32>,
    /// Tạm tắt nhắc tới mốc này.
    pub mute_until: Option<Ms>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            widget_layer: WidgetLayer::Normal,
            widget_opacity: 0.94,
            widget_filter: None,
            sound_enabled: true,
            sound_volume: 0.7,
            default_reminders: vec![LEAD_MIN],
            mute_until: None,
        }
    }
}

impl Settings {
    /// Kẹp giá trị về khoảng hợp lệ trước khi lưu.
    pub fn normalized(mut self) -> Self {
        self.widget_opacity = self.widget_opacity.clamp(0.6, 1.0);
        self.sound_volume = self.sound_volume.clamp(0.0, 1.0);
        // 0.6.0: không còn chọn mốc nhắc
        self.default_reminders = vec![LEAD_MIN];
        self
    }
}

/// Bỏ trùng, kẹp 0..=1440 phút, sắp từ xa tới gần.
pub fn normalize_offsets(offsets: &[i32]) -> Vec<i32> {
    let mut v: Vec<i32> = offsets.iter().map(|o| (*o).clamp(0, 1440)).collect();
    v.sort_unstable_by(|a, b| b.cmp(a));
    v.dedup();
    v
}
