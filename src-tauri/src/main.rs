// Bản release không bật cửa sổ console trên Windows
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod access;
mod commands;
mod inbox;
mod notify;
mod scheduler;
mod sound;
mod state;
mod sync;
mod tray;
mod windows;

use std::path::Path;
use std::sync::atomic::Ordering::SeqCst;

use calendar_core::{now_ms, Db, DAY};
use tauri::{Manager, RunEvent};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_window_state::StateFlags;

use crate::state::AppState;

const DB_FILE: &str = "calendar-callofdragons.db";
/// Mục trong `HKCU\...\Run`; hooks.nsh xóa đúng tên này khi gỡ cài đặt.
pub const AUTOSTART_NAME: &str = "Calendar Callofdragons";
/// Bản ≤ 0.3.0 (tên "Mốc") lưu DB ở `%APPDATA%\vn.mzi.moc\moc.db`.
const LEGACY_DATA_DIR: &str = "vn.mzi.moc";
const LEGACY_DB_FILE: &str = "moc.db";

fn main() {
    tauri::Builder::default()
        // Phải đăng ký đầu tiên. Mở app lần hai (Start menu, shortcut) thì mở lịch ở bản đang chạy;
        // lần chạy do Windows tự khởi động (--minimized) thì chỉ đưa widget lên
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if argv.iter().any(|a| a == "--minimized") {
                windows::show_widget(app);
            } else {
                windows::open_main_detached(app, None);
            }
        }))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::POSITION | StateFlags::SIZE | StateFlags::MAXIMIZED)
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        // Tên mục trong registry Run để ASCII: bộ gỡ cài đặt (src-tauri/windows/hooks.nsh) xóa đúng tên này
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .app_name(AUTOSTART_NAME)
                .arg("--minimized")
                .build(),
        )
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db_path = dir.join(DB_FILE);
            migrate_legacy_db(&dir, &db_path);
            let db = open_db(&db_path)?;
            let now = now_ms();
            // 0.5.0: máy mới không tự nạp dữ liệu mẫu (dễ nhầm là lịch thật); màn hình đầu là ô nhập chuỗi chia sẻ.
            // Trạng thái tick quá một năm không còn view nào hiện tới: dọn để scheduler đọc nhẹ
            db.prune_states(now - 400 * DAY)?;
            let settings = db.load_settings()?;
            app.manage(AppState::new(db));

            let handle = app.handle().clone();
            // Bấm vào toast (khi nó còn trên màn hình) thì đưa widget lên
            app.notification().on_action(move |p| {
                if p.action_id() == "tap" {
                    windows::show_widget(&handle);
                }
            })?;

            windows::apply_layer(app.handle(), settings.widget_layer);
            tray::build(app.handle(), &settings)?;
            // Widget tự hiện khi frontend gọi `widget_ready`. Khởi động cùng Windows thì chỉ có widget
            if !std::env::args().any(|a| a == "--minimized") {
                app.state::<AppState>().boot_with_main.store(true, SeqCst);
                windows::open_main_detached(app.handle(), None);
            }
            scheduler::spawn(app.handle().clone());
            inbox::spawn(app.handle().clone());
            sync::spawn(app.handle().clone());
            // Có thay đổi chưa đẩy từ lần chạy trước thì đồng bộ ngay khi mở app
            sync::kick(app.handle());
            Ok(())
        })
        .on_window_event(windows::on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::list_servers,
            commands::save_server,
            commands::delete_server,
            commands::list_occurrences,
            commands::get_event,
            commands::create_events,
            commands::update_event,
            commands::delete_event,
            commands::set_done,
            commands::snooze,
            commands::set_event_note,
            commands::save_settings,
            commands::set_autostart,
            commands::test_sound,
            commands::reset_demo,
            commands::clear_demo_data,
            commands::widget_ready,
            commands::inbox_dir,
            commands::open_inbox,
            commands::sync_status,
            commands::sync_connect,
            commands::sync_disconnect,
            commands::sync_now,
            commands::sync_export_admin,
            commands::sync_test,
            commands::share_create,
            commands::share_list,
            commands::share_revoke,
            commands::notify_get,
            commands::notify_set,
            commands::open_main,
            commands::hide_main,
            commands::take_main_intent,
            commands::banners_cleared,
        ])
        .build(tauri::generate_context!())
        .expect("không khởi động được Calendar Callofdragons")
        .run(|_app, event| {
            // Cửa sổ chính bị hủy sau 10 phút ẩn; nếu lúc đó widget cũng không còn thì Tauri coi là
            // "đóng cửa sổ cuối" và thoát. App sống ở khay nên chỉ thoát khi gọi app.exit() (có code)
            if let RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}

/// Lần đầu chạy sau khi đổi tên: chưa có DB mới mà còn DB của bản "Mốc" thì chép sang (file cũ giữ nguyên).
/// Lỗi chép thì ghi log rồi chạy với DB trống, không chặn app mở.
fn migrate_legacy_db(dir: &Path, db_path: &Path) {
    if db_path.exists() {
        return;
    }
    let Some(legacy) = dir
        .parent()
        .map(|p| p.join(LEGACY_DATA_DIR).join(LEGACY_DB_FILE))
        .filter(|p| p.is_file())
    else {
        return;
    };
    match Db::copy_legacy(&legacy, db_path) {
        Ok(()) => eprintln!("[calendar] đã chép dữ liệu cũ từ {}", legacy.display()),
        Err(e) => eprintln!("[calendar] không chép được DB cũ {}: {e}", legacy.display()),
    }
}

/// Mở DB; file hỏng (mất điện giữa lúc ghi, ổ đầy...) thì cất sang bên cạnh rồi tạo file mới,
/// thay vì để app thoát im lặng (bản release không có console, panic = abort).
fn open_db(path: &Path) -> calendar_core::Result<Db> {
    match Db::open(path) {
        Ok(db) => Ok(db),
        Err(e) => {
            let backup = path.with_extension(format!("db.broken-{}", now_ms()));
            eprintln!("[calendar] DB lỗi ({e}), chuyển sang {}", backup.display());
            for ext in ["", "-wal", "-shm"] {
                let from = std::path::PathBuf::from(format!("{}{ext}", path.display()));
                let to = std::path::PathBuf::from(format!("{}{ext}", backup.display()));
                let _ = std::fs::rename(from, to);
            }
            Db::open(path)
        }
    }
}
