use calendar_core::{now_ms, Settings, WidgetLayer, HOUR};
use std::sync::atomic::Ordering::SeqCst;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

use tauri::image::Image;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::state::{AppState, TrayItems};
use crate::windows;

const LAYERS: [(&str, &str, WidgetLayer); 3] = [
    ("layer:normal", "Bình thường", WidgetLayer::Normal),
    ("layer:top", "Luôn ở trên", WidgetLayer::Top),
    (
        "layer:bottom",
        "Luôn ở dưới (ghim desktop)",
        WidgetLayer::Bottom,
    ),
];

const TRAY_ID: &str = "calendar";
// Nhúng sẵn pixel lúc biên dịch: không phải đọc file hay giải mã PNG khi chạy
const ICON: Image<'static> = tauri::include_image!("./icons/tray.png");
const ICON_MUTED: Image<'static> = tauri::include_image!("./icons/tray-muted.png");

fn is_muted(settings: &Settings) -> bool {
    settings.mute_until.is_some_and(|m| m > now_ms())
}

/// Đổi icon + tooltip khi trạng thái tạm tắt nhắc đổi. Scheduler gọi mỗi lượt nên chỉ chạm tray khi thật sự đổi.
pub fn show_mute(app: &AppHandle, muted: bool) {
    let state = app.state::<AppState>();
    if state.tray_muted.swap(muted, SeqCst) == muted {
        return;
    }
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_icon(Some(if muted { ICON_MUTED } else { ICON }));
        let _ = tray.set_tooltip(Some(if muted {
            "Calendar Callofdragons (đang tạm tắt nhắc)"
        } else {
            "Calendar Callofdragons"
        }));
    }
    let items = state.tray.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(items) = items.as_ref() {
        let _ = items.mute.set_checked(muted);
    }
}

pub fn build(app: &AppHandle, settings: &Settings) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Mở Calendar Callofdragons", true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", "Hiện / ẩn widget", true, None::<&str>)?;
    let layers = LAYERS.map(|(id, label, layer)| {
        CheckMenuItem::with_id(
            app,
            id,
            label,
            true,
            settings.widget_layer == layer,
            None::<&str>,
        )
    });
    let [l0, l1, l2] = layers;
    let layers = [l0?, l1?, l2?];
    let layer_menu = Submenu::with_items(
        app,
        "Lớp widget",
        true,
        &[&layers[0], &layers[1], &layers[2]],
    )?;
    let muted = is_muted(settings);
    let mute =
        CheckMenuItem::with_id(app, "mute", "Tạm tắt nhắc 1 giờ", true, muted, None::<&str>)?;
    let autostart_on = app.autolaunch().is_enabled().unwrap_or(false);
    let autostart = CheckMenuItem::with_id(
        app,
        "autostart",
        "Khởi động cùng Windows",
        true,
        autostart_on,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(
        app,
        "quit",
        "Thoát Calendar Callofdragons",
        true,
        None::<&str>,
    )?;

    let menu = Menu::with_items(
        app,
        &[
            &open,
            &toggle,
            &PredefinedMenuItem::separator(app)?,
            &layer_menu,
            &mute,
            &autostart,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(ICON)
        .tooltip("Calendar Callofdragons")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| on_menu(app, ev.id().as_ref()))
        .on_tray_icon_event(|tray, ev| {
            // Bấm trái: bật tắt widget; bấm phải: menu
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                windows::toggle_widget(tray.app_handle());
            }
        })
        .build(app)?;

    *app.state::<AppState>()
        .tray
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(TrayItems {
        layers,
        mute,
        autostart,
    });
    show_mute(app, muted);
    Ok(())
}

/// Đồng bộ dấu tick trong menu khi cài đặt đổi từ cửa sổ khác.
pub fn sync(app: &AppHandle, settings: &Settings) {
    let state = app.state::<AppState>();
    let guard = state.tray.lock().unwrap_or_else(|e| e.into_inner());
    let Some(items) = guard.as_ref() else { return };
    for (item, (_, _, layer)) in items.layers.iter().zip(LAYERS) {
        let _ = item.set_checked(settings.widget_layer == layer);
    }
    let _ = items
        .autostart
        .set_checked(app.autolaunch().is_enabled().unwrap_or(false));
    drop(guard);
    show_mute(app, is_muted(settings));
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        // Handler menu chạy trên main thread: tạo cửa sổ ở đây sẽ deadlock WebView2, nên tách luồng
        "open" => windows::open_main_detached(app, None),
        "toggle" => windows::toggle_widget(app),
        "quit" => app.exit(0),
        "autostart" => {
            let al = app.autolaunch();
            let _ = if al.is_enabled().unwrap_or(false) {
                al.disable()
            } else {
                al.enable()
            };
            refresh(app, |_| {});
        }
        "mute" => refresh(app, |s| {
            s.mute_until = if is_muted(s) {
                None
            } else {
                Some(now_ms() + HOUR)
            };
        }),
        layer_id => {
            if let Some((_, _, layer)) = LAYERS.iter().find(|(id, _, _)| *id == layer_id) {
                let layer = *layer;
                refresh(app, |s| s.widget_layer = layer);
                // Đang tạm nổi vì có banner thì giữ nguyên, restore_widget_layer sẽ áp lớp mới sau
                if !app.state::<AppState>().widget_raised.load(SeqCst) {
                    windows::apply_layer(app, layer);
                }
            }
        }
    }
}

/// Sửa cài đặt, lưu, rồi báo cho mọi cửa sổ và scheduler.
fn refresh(app: &AppHandle, edit: impl FnOnce(&mut Settings)) {
    let state = app.state::<AppState>();
    let saved = {
        let db = state.db();
        let mut s = db.load_settings().unwrap_or_default();
        edit(&mut s);
        db.save_settings(s)
    };
    if let Ok(s) = saved {
        sync(app, &s);
        let _ = app.emit("settings-changed", &s);
        state.wake.notify_one();
    }
}
