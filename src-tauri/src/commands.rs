//! Lệnh gọi từ frontend. Mọi lệnh ghi đều phát `data-changed` và đánh thức scheduler.

use calendar_core::{
    now_ms, DemoCleared, Event, EventDraft, Ms, Occurrence, Server, ServerInput, Settings, MINUTE,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;

use crate::state::AppState;
use crate::{sound, tray, windows};

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn changed(app: &AppHandle, scope: &str) {
    let _ = app.emit("data-changed", scope);
    let state = app.state::<AppState>();
    state.wake.notify_one();
    state
        .snapshot_dirty
        .store(true, std::sync::atomic::Ordering::SeqCst);
    crate::sync::kick(app);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    servers: Vec<Server>,
    settings: Settings,
    autostart: bool,
}

#[tauri::command]
pub fn bootstrap(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Bootstrap> {
    let db = state.db();
    Ok(Bootstrap {
        servers: db.list_servers().map_err(err)?,
        settings: db.load_settings().map_err(err)?,
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
    })
}

// ---------- Server ----------

#[tauri::command]
pub fn list_servers(state: State<'_, AppState>) -> CmdResult<Vec<Server>> {
    state.db().list_servers().map_err(err)
}

#[tauri::command]
pub fn save_server(
    app: AppHandle,
    state: State<'_, AppState>,
    input: ServerInput,
) -> CmdResult<Server> {
    crate::access::require_admin(&app)?;
    let s = state.db().save_server(input, now_ms()).map_err(err)?;
    changed(&app, "servers");
    Ok(s)
}

#[tauri::command]
pub fn delete_server(app: AppHandle, state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    crate::access::require_admin(&app)?;
    state.db().delete_server(id).map_err(err)?;
    clear_widget_filter(&app, &state, |f| f == id)?;
    changed(&app, "servers");
    Ok(())
}

/// Widget đang lọc theo server vừa bị xóa thì quay về "Tất cả", nếu không widget sẽ trống trơn.
fn clear_widget_filter(
    app: &AppHandle,
    state: &AppState,
    gone: impl Fn(i64) -> bool,
) -> CmdResult<()> {
    let saved = {
        let db = state.db();
        let mut s = db.load_settings().map_err(err)?;
        if !s.widget_filter.is_some_and(gone) {
            return Ok(());
        }
        s.widget_filter = None;
        db.save_settings(s).map_err(err)?
    };
    let _ = app.emit("settings-changed", &saved);
    Ok(())
}

// ---------- Sự kiện ----------

#[tauri::command]
pub fn list_occurrences(
    state: State<'_, AppState>,
    from: Ms,
    to: Ms,
) -> CmdResult<Vec<Occurrence>> {
    state.db().occurrences(from, to).map_err(err)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventDetail {
    event: Event,
    note: Option<String>,
}

#[tauri::command]
pub fn get_event(state: State<'_, AppState>, id: i64) -> CmdResult<EventDetail> {
    let db = state.db();
    let event = db.get_event(id).map_err(err)?;
    let note = db.event_notes().map_err(err)?.remove(&id);
    Ok(EventDetail { event, note })
}

/// Một draft cho mỗi server được chọn; ghi trong cùng transaction.
#[tauri::command]
pub fn create_events(
    app: AppHandle,
    state: State<'_, AppState>,
    drafts: Vec<EventDraft>,
) -> CmdResult<Vec<i64>> {
    crate::access::require_admin(&app)?;
    let ids = state.db().create_events(&drafts, now_ms()).map_err(err)?;
    changed(&app, "events");
    Ok(ids)
}

#[tauri::command]
pub fn update_event(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    draft: EventDraft,
) -> CmdResult<()> {
    crate::access::require_admin(&app)?;
    state.db().update_event(id, &draft, now_ms()).map_err(err)?;
    changed(&app, "events");
    Ok(())
}

#[tauri::command]
pub fn delete_event(app: AppHandle, state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    crate::access::require_admin(&app)?;
    state.db().delete_event(id).map_err(err)?;
    changed(&app, "events");
    Ok(())
}

#[tauri::command]
pub fn set_done(
    app: AppHandle,
    state: State<'_, AppState>,
    event_id: i64,
    occ_utc: Ms,
    done: bool,
) -> CmdResult<()> {
    state
        .db()
        .set_done(event_id, occ_utc, done, now_ms())
        .map_err(err)?;
    changed(&app, "states");
    Ok(())
}

/// "Nhắc lại sau N phút": lưu vào DB nên vẫn còn hiệu lực nếu app khởi động lại.
#[tauri::command]
pub fn snooze(
    app: AppHandle,
    state: State<'_, AppState>,
    event_id: i64,
    occ_utc: Ms,
    minutes: i64,
) -> CmdResult<Ms> {
    let until = now_ms() + minutes.clamp(1, 24 * 60) * MINUTE;
    state
        .db()
        .set_snooze(event_id, occ_utc, Some(until))
        .map_err(err)?;
    changed(&app, "states");
    Ok(until)
}

#[tauri::command]
pub fn set_event_note(
    app: AppHandle,
    state: State<'_, AppState>,
    event_id: i64,
    body: String,
) -> CmdResult<()> {
    crate::access::require_admin(&app)?;
    state
        .db()
        .set_event_note(event_id, &body, now_ms())
        .map_err(err)?;
    changed(&app, "notes");
    Ok(())
}

// ---------- Cài đặt ----------

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> CmdResult<Settings> {
    let (prev, saved) = {
        let db = state.db();
        let prev = db.load_settings().map_err(err)?;
        (prev, db.save_settings(settings).map_err(err)?)
    };
    // Đang tạm nổi vì có banner nhắc thì để restore_widget_layer áp lớp mới sau
    if prev.widget_layer != saved.widget_layer
        && !state
            .widget_raised
            .load(std::sync::atomic::Ordering::SeqCst)
    {
        windows::apply_layer(&app, saved.widget_layer);
    }
    tray::sync(&app, &saved);
    let _ = app.emit("settings-changed", &saved);
    state.wake.notify_one();
    Ok(saved)
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, state: State<'_, AppState>, enabled: bool) -> CmdResult<bool> {
    let al = app.autolaunch();
    if enabled { al.enable() } else { al.disable() }.map_err(err)?;
    let settings = state.db().load_settings().map_err(err)?;
    tray::sync(&app, &settings);
    al.is_enabled().map_err(err)
}

#[tauri::command]
pub fn test_sound(volume: f32) {
    sound::play_chime(volume);
}

#[tauri::command]
pub fn reset_demo(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    crate::access::require_admin(&app)?;
    state.db().reset_demo(now_ms()).map_err(err)?;
    let alive: Vec<i64> = state
        .db()
        .list_servers()
        .map_err(err)?
        .iter()
        .map(|s| s.id)
        .collect();
    clear_widget_filter(&app, &state, |f| !alive.contains(&f))?;
    changed(&app, "all");
    Ok(())
}

/// "Xóa toàn bộ dữ liệu mẫu": bỏ mọi server/sự kiện/ghi chú mẫu, giữ dữ liệu người dùng tự thêm hoặc đã sửa.
/// Lần mở sau không tự nạp lại mẫu.
#[tauri::command]
pub fn clear_demo_data(app: AppHandle, state: State<'_, AppState>) -> CmdResult<DemoCleared> {
    crate::access::require_admin(&app)?;
    let report = state.db().clear_demo().map_err(err)?;
    let alive: Vec<i64> = state
        .db()
        .list_servers()
        .map_err(err)?
        .iter()
        .map(|s| s.id)
        .collect();
    clear_widget_filter(&app, &state, |f| !alive.contains(&f))?;
    changed(&app, "all");
    Ok(report)
}

// ---------- Cửa sổ ----------

/// Không dùng command đồng bộ ở đây: tạo cửa sổ WebView2 trên main thread sẽ deadlock trên Windows.
#[tauri::command]
pub fn open_main(app: AppHandle, intent: Option<String>) {
    windows::open_main_detached(&app, intent);
}

/// Đường dẫn hộp thư nhập lịch, để hiện trong Cài đặt.
#[tauri::command]
pub fn inbox_dir(app: AppHandle) -> Option<String> {
    crate::inbox::inbox_dir(&app).map(|p| p.display().to_string())
}

/// Mở hộp thư nhập lịch trong trình quản lý file.
#[tauri::command]
pub fn open_inbox(app: AppHandle) -> CmdResult<()> {
    crate::access::require_admin(&app)?;
    let dir = crate::inbox::inbox_dir(&app).ok_or("Không tìm thấy thư mục người dùng")?;
    std::fs::create_dir_all(&dir).map_err(err)?;
    #[cfg(windows)]
    let opener = "explorer";
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let opener = "xdg-open";
    std::process::Command::new(opener)
        .arg(&dir)
        .spawn()
        .map_err(err)?;
    Ok(())
}

// ---------- Đồng bộ cloud ----------

#[tauri::command]
pub fn sync_status(app: AppHandle) -> crate::sync::SyncStatus {
    crate::sync::status(&app)
}

/// Nhận chuỗi chia sẻ Chỉ xem hoặc cấu hình Quản trị: cloud quyết định vai trò, rồi đồng bộ ngay.
#[tauri::command]
pub async fn sync_connect(app: AppHandle, text: String) -> CmdResult<crate::sync::SyncStatus> {
    crate::sync::connect(&app, &text).await
}

#[tauri::command]
pub fn sync_disconnect(app: AppHandle) -> CmdResult<crate::sync::SyncStatus> {
    crate::sync::disconnect(&app).map_err(err)?;
    Ok(crate::sync::status(&app))
}

#[tauri::command]
pub async fn sync_now(app: AppHandle) -> CmdResult<crate::sync::SyncStatus> {
    crate::sync::sync_now(&app).await
}

/// Cấu hình Quản trị đầy đủ (có mã Quản trị): chỉ máy Quản trị, chỉ khi người dùng xác nhận trong mục Nâng cao.
#[tauri::command]
pub fn sync_export_admin(app: AppHandle) -> CmdResult<String> {
    crate::sync::export_admin(&app)
}

#[tauri::command]
pub async fn sync_test(app: AppHandle, channel: String) -> CmdResult<()> {
    crate::access::require_admin(&app)?;
    if channel != "telegram" && channel != "discord" {
        return Err("Kênh không hợp lệ".into());
    }
    crate::sync::send_test(&app, &channel).await
}

// ---------- Chia sẻ Chỉ xem (chỉ Quản trị) ----------

/// `server_ids` = None: xem mọi server. Mã chỉ kèm ghi chú gắn với sự kiện (0.6.0 bỏ ghi chú server).
#[tauri::command]
pub async fn share_create(
    app: AppHandle,
    label: String,
    server_ids: Option<Vec<i64>>,
) -> CmdResult<crate::sync::ShareCreated> {
    crate::access::require_admin(&app)?;
    crate::sync::share_create(&app, label, server_ids).await
}

// ---------- Kênh nhắc ngoài (cloud, chỉ Quản trị) ----------

#[tauri::command]
pub async fn notify_get(app: AppHandle) -> CmdResult<crate::sync::NotifyConfig> {
    crate::access::require_admin(&app)?;
    crate::sync::notify_get(&app).await
}

#[tauri::command]
pub async fn notify_set(
    app: AppHandle,
    patch: crate::sync::NotifyPatch,
) -> CmdResult<crate::sync::NotifyConfig> {
    crate::access::require_admin(&app)?;
    crate::sync::notify_set(&app, patch).await
}

#[tauri::command]
pub async fn share_list(app: AppHandle) -> CmdResult<Vec<crate::sync::ShareInfo>> {
    crate::access::require_admin(&app)?;
    crate::sync::share_list(&app).await
}

#[tauri::command]
pub async fn share_revoke(app: AppHandle, id: String) -> CmdResult<()> {
    crate::access::require_admin(&app)?;
    crate::sync::share_revoke(&app, id).await
}

/// Widget đã vẽ xong và khớp chiều cao.
#[tauri::command]
pub fn widget_ready(app: AppHandle) {
    windows::widget_ready(&app);
}

#[tauri::command]
pub fn hide_main(app: AppHandle) {
    windows::hide_main(&app);
}

/// Cửa sổ chính mới tạo gọi lệnh này khi tải xong để biết cần mở form nào.
#[tauri::command]
pub fn take_main_intent(state: State<'_, AppState>) -> Option<String> {
    state
        .intent
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
}

/// Widget gọi khi không còn banner nhắc nào: trả về lớp đã chọn.
#[tauri::command]
pub fn banners_cleared(app: AppHandle) {
    windows::restore_widget_layer(&app);
}
