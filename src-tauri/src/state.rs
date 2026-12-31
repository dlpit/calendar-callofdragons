use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Mutex, MutexGuard};

use calendar_core::Db;
use tauri::menu::CheckMenuItem;
use tauri::Wry;
use tokio::sync::Notify;

/// Lệnh mở cửa sổ chính kèm ý định, vd mở thẳng form tạo sự kiện.
#[derive(Default)]
pub struct MainIntent(pub Mutex<Option<String>>);

pub struct TrayItems {
    pub layers: [CheckMenuItem<Wry>; 3],
    pub mute: CheckMenuItem<Wry>,
    pub autostart: CheckMenuItem<Wry>,
}

pub struct AppState {
    db: Mutex<Db>,
    /// Đánh thức scheduler khi dữ liệu đổi để tính lại mốc nhắc.
    pub wake: Notify,
    /// Widget đang được tạm đưa lên trên vì có lời nhắc chưa xử lý.
    pub widget_raised: AtomicBool,
    /// Tăng mỗi lần mở/ẩn cửa sổ chính; hẹn giờ hạ RAM/hủy cửa sổ chỉ chạy nếu số này không đổi.
    pub main_gen: AtomicU64,
    /// Như `main_gen` nhưng cho widget (ẩn từ khay hệ thống).
    pub widget_gen: AtomicU64,
    pub intent: MainIntent,
    pub tray: Mutex<Option<TrayItems>>,
    /// Widget đã vẽ xong khung đầu tiên (lệnh `widget_ready`).
    pub widget_booted: AtomicBool,
    /// Lúc khởi động có mở cửa sổ chính: widget chờ tới khi cửa sổ chính thu lại mới hiện.
    pub boot_with_main: AtomicBool,
    /// Icon khay đang ở dạng "tạm tắt nhắc".
    pub tray_muted: AtomicBool,
    /// Dữ liệu đổi từ lần ghi `lich-hien-tai.json` trước (xem inbox.rs).
    pub snapshot_dirty: AtomicBool,
    /// Đánh thức vòng đồng bộ cloud (có debounce 3 giây).
    pub sync_kick: Notify,
    /// Chỉ một vòng đồng bộ chạy tại một thời điểm.
    pub sync_lock: tokio::sync::Mutex<()>,
    pub sync: Mutex<crate::sync::SyncRuntime>,
    /// Vai trò của máy (Quản trị / Chỉ xem / chưa kết nối), xem access.rs.
    pub access: crate::access::AccessCell,
    /// Vai trò vừa đổi: vòng đồng bộ và hộp thư đang ngủ thì dậy xem lại.
    pub access_changed: Notify,
}

impl AppState {
    pub fn new(mut db: Db) -> Self {
        let access = crate::access::load(&db);
        db.set_local_states(access.role != crate::access::Role::Admin);
        Self {
            db: Mutex::new(db),
            wake: Notify::new(),
            widget_raised: AtomicBool::new(false),
            main_gen: AtomicU64::new(0),
            widget_gen: AtomicU64::new(0),
            intent: MainIntent::default(),
            tray: Mutex::new(None),
            widget_booted: AtomicBool::new(false),
            boot_with_main: AtomicBool::new(false),
            tray_muted: AtomicBool::new(false),
            snapshot_dirty: AtomicBool::new(true),
            sync_kick: Notify::new(),
            sync_lock: tokio::sync::Mutex::new(()),
            sync: Mutex::new(Default::default()),
            access: crate::access::AccessCell::new(access),
            access_changed: Notify::new(),
        }
    }

    /// Mutex bị poison chỉ khi một lệnh panic giữa chừng; dữ liệu SQLite vẫn nhất quán nhờ transaction.
    pub fn db(&self) -> MutexGuard<'_, Db> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }
}
