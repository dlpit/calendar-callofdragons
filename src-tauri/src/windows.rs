use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::time::Duration;

use calendar_core::{Theme, WidgetLayer};
use serde::Serialize;
use tauri::window::Color;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    Window, WindowEvent,
};

use crate::state::AppState;

pub const WIDGET: &str = "widget";
pub const MAIN: &str = "main";

/// Ẩn quá 60 giây thì báo WebView2 hạ mức dùng bộ nhớ.
const TRIM_AFTER: Duration = Duration::from_secs(60);
/// Cửa sổ chính ẩn quá lâu thì hủy hẳn để trả RAM của renderer.
const MAIN_IDLE_DESTROY: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MainShown {
    /// `transform-origin` cho hiệu ứng mở: phía có widget.
    pub origin: &'static str,
    pub intent: Option<String>,
}

/// Trạng thái WebView2 theo vòng đời cửa sổ.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Doze {
    /// Đang hiện: vẽ và chạy bình thường.
    Awake,
    /// Vừa ẩn: báo WebView2 là không hiển thị để Chromium ngừng vẽ, giãn timer, phát `visibilitychange`.
    Hidden,
    /// Ẩn quá 60 giây: thêm `MemoryUsageTargetLevel = Low` để trả bớt cache và bộ nhớ đồ họa.
    Trimmed,
}

/// `window.hide()` của Tauri chỉ ẩn HWND, controller WebView2 vẫn tưởng mình đang hiện
/// (trang vẫn chạy timer, `document.hidden` = false, mức Low gần như không có tác dụng).
/// Nên mọi đường ẩn/hiện cửa sổ đều đi qua hàm này.
#[cfg(windows)]
fn doze(win: &WebviewWindow, to: Doze) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;

    // with_webview chạy closure trên main thread, nơi được phép gọi COM của controller
    let _ = win.with_webview(move |wv| {
        let controller = wv.controller();
        // SAFETY: controller do wry giữ và còn sống suốt closure; chỉ gọi getter/setter COM
        unsafe {
            let _ = controller.SetIsVisible(to == Doze::Awake);
            let Ok(core) = controller.CoreWebView2() else {
                return;
            };
            // ICoreWebView2_19 có từ WebView2 Runtime 1.0.1823; runtime cũ hơn thì bỏ qua
            if let Ok(v19) = core.cast::<ICoreWebView2_19>() {
                let level = match to {
                    Doze::Trimmed => COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
                    _ => COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
                };
                let _ = v19.SetMemoryUsageTargetLevel(level);
            }
        }
    });
}

#[cfg(not(windows))]
fn doze(_win: &WebviewWindow, _to: Doze) {}

/// Ẩn cửa sổ rồi hẹn `TRIM_AFTER` để hạ RAM, nếu trong lúc đó không ai mở lại (gen không đổi).
fn hide_and_trim(app: &AppHandle, win: &WebviewWindow, gen_of: fn(&AppState) -> &AtomicU64) -> u64 {
    let _ = win.hide();
    doze(win, Doze::Hidden);
    let gen = gen_of(&app.state::<AppState>()).fetch_add(1, SeqCst) + 1;
    let (app, label) = (app.clone(), win.label().to_owned());
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(TRIM_AFTER).await;
        if let Some(w) = still_hidden(&app, &label, gen_of, gen) {
            doze(&w, Doze::Trimmed);
        }
    });
    gen
}

/// Cửa sổ còn tồn tại, vẫn ẩn, và chưa bị mở lại kể từ lần ẩn mang số `gen`.
fn still_hidden(
    app: &AppHandle,
    label: &str,
    gen_of: fn(&AppState) -> &AtomicU64,
    gen: u64,
) -> Option<WebviewWindow> {
    let same = gen_of(&app.state::<AppState>()).load(SeqCst) == gen;
    app.get_webview_window(label)
        .filter(|w| same && !w.is_visible().unwrap_or(true))
}

pub fn apply_layer(app: &AppHandle, layer: WidgetLayer) {
    let Some(w) = app.get_webview_window(WIDGET) else {
        return;
    };
    // Tắt cả hai trước, vì bật cờ này không tự tắt cờ kia trên mọi nền tảng
    let _ = w.set_always_on_top(false);
    let _ = w.set_always_on_bottom(false);
    let _ = match layer {
        WidgetLayer::Top => w.set_always_on_top(true),
        WidgetLayer::Bottom => w.set_always_on_bottom(true),
        WidgetLayer::Normal => Ok(()),
    };
}

pub fn show_widget(app: &AppHandle) {
    let Some(w) = app.get_webview_window(WIDGET) else {
        return;
    };
    // Hủy hẹn giờ hạ RAM của lần ẩn trước
    app.state::<AppState>().widget_gen.fetch_add(1, SeqCst);
    doze(&w, Doze::Awake);
    let _ = w.unminimize();
    let _ = w.show();
}

pub fn hide_widget(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(WIDGET) {
        hide_and_trim(app, &w, |s| &s.widget_gen);
    }
}

pub fn toggle_widget(app: &AppHandle) {
    let Some(w) = app.get_webview_window(WIDGET) else {
        return;
    };
    if w.is_visible().unwrap_or(false) {
        hide_widget(app);
    } else {
        show_widget(app);
        let _ = w.set_focus();
    }
}

/// Đưa widget lên trên cùng khi có lời nhắc, kể cả đang ở chế độ ghim dưới desktop.
pub fn raise_widget(app: &AppHandle) {
    show_widget(app);
    let Some(w) = app.get_webview_window(WIDGET) else {
        return;
    };
    app.state::<AppState>().widget_raised.store(true, SeqCst);
    let _ = w.set_always_on_bottom(false);
    let _ = w.set_always_on_top(true);
}

/// Gọi khi người dùng xử lý xong mọi banner nhắc: trả widget về lớp đã chọn.
pub fn restore_widget_layer(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.widget_raised.swap(false, SeqCst) {
        let layer = state
            .db()
            .load_settings()
            .map(|s| s.widget_layer)
            .unwrap_or_default();
        apply_layer(app, layer);
    }
}

/// Màu nền của WebView trước khi trang vẽ xong: tránh chớp trắng khi mở cửa sổ chính.
fn ground_color(theme: Theme) -> Color {
    match theme {
        Theme::Dark => Color(19, 27, 44, 255),
        Theme::Light => Color(244, 246, 249, 255),
    }
}

/// Tạo cửa sổ WebView2 ngay trong command đồng bộ hay handler sự kiện (menu khay, single-instance,
/// toast) sẽ deadlock trên Windows (xem "Known issues" của `WebviewWindowBuilder::build`).
/// Nên mọi nơi mở cửa sổ chính đều đẩy việc sang luồng async.
pub fn open_main_detached(app: &AppHandle, intent: Option<String>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Lần thử lại phòng khi cửa sổ cũ vừa bị hủy giữa lúc lấy ra và show()
        if let Err(e) = open_main(&app, intent.clone()).or_else(|_| open_main(&app, intent)) {
            eprintln!("[calendar] không mở được cửa sổ chính: {e}");
            // Ít nhất vẫn còn widget để dùng
            show_widget(&app);
        }
    });
}

/// Widget báo đã vẽ xong khung đầu và đã khớp chiều cao: lúc này mới hiện để không chớp khung rỗng.
pub fn widget_ready(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.widget_booted.swap(true, SeqCst) {
        return;
    }
    // Khởi động kèm cửa sổ chính thì widget đợi tới lúc cửa sổ chính thu lại
    // (hide_main sẽ hiện widget; nếu mở cửa sổ chính lỗi thì open_main_detached tự hiện widget)
    if !state.boot_with_main.load(SeqCst) {
        show_widget(app);
    }
}

fn open_main(app: &AppHandle, intent: Option<String>) -> tauri::Result<()> {
    let state = app.state::<AppState>();
    // Hủy hẹn giờ hạ RAM/hủy cửa sổ đang chờ (nếu có)
    state.main_gen.fetch_add(1, SeqCst);

    let win = match app.get_webview_window(MAIN) {
        Some(w) => {
            doze(&w, Doze::Awake);
            w
        }
        None => {
            // Cửa sổ mới tự đọc intent khi tải xong, vì event phát lúc này có thể đến trước khi trang nghe
            *state.intent.0.lock().unwrap_or_else(|e| e.into_inner()) = intent.clone();
            let theme = state
                .db()
                .load_settings()
                .map(|s| s.theme)
                .unwrap_or_default();
            WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App("main.html".into()))
                .title("Calendar Callofdragons")
                .inner_size(1200.0, 800.0)
                .min_inner_size(960.0, 640.0)
                .decorations(false)
                .shadow(true)
                .visible(false)
                .background_color(ground_color(theme))
                .build()?
        }
    };

    let origin = place_near_widget(app, &win);
    win.show()?;
    win.unminimize()?;
    win.set_focus()?;
    // Widget nhường chỗ cho cửa sổ chính; script vẫn chạy để nhận lời nhắc và bật banner
    if let Some(w) = app.get_webview_window(WIDGET) {
        hide_and_trim(app, &w, |s| &s.widget_gen);
    }
    win.emit("main-shown", MainShown { origin, intent })?;
    Ok(())
}

/// Ẩn cửa sổ chính, hiện lại widget; ẩn 60 giây thì hạ RAM, 10 phút thì hủy hẳn cửa sổ.
pub fn hide_main(app: &AppHandle) {
    show_widget(app);
    let Some(w) = app.get_webview_window(MAIN) else {
        return;
    };
    let gen = hide_and_trim(app, &w, |s| &s.main_gen);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(MAIN_IDLE_DESTROY).await;
        // Kiểm tra và hủy trên main thread: open_main cũng đi qua main thread khi show(),
        // nên hai việc không chen ngang nhau (tránh hủy đúng lúc vừa mở lại)
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(w) = still_hidden(&handle, MAIN, |s| &s.main_gen, gen) {
                let _ = w.destroy();
            }
        });
    });
}

/// Neo cửa sổ chính vào góc trên của widget, kẹp trong vùng làm việc của màn hình.
/// Trả về `transform-origin` cho hiệu ứng mở.
fn place_near_widget(app: &AppHandle, main: &WebviewWindow) -> &'static str {
    let Some(widget) = app.get_webview_window(WIDGET) else {
        return "center";
    };
    let (Ok(wp), Ok(ws), Ok(Some(mon)), Ok(ms)) = (
        widget.outer_position(),
        widget.outer_size(),
        widget.current_monitor(),
        main.outer_size(),
    ) else {
        let _ = main.center();
        return "center";
    };
    let area = mon.work_area();
    let (ax, ay) = (area.position.x, area.position.y);
    let (aw, ah) = (area.size.width as i32, area.size.height as i32);
    let (mw, mh) = (ms.width as i32, ms.height as i32);

    let on_right = wp.x + ws.width as i32 / 2 > ax + aw / 2;
    let x = if on_right {
        wp.x + ws.width as i32 - mw
    } else {
        wp.x
    };
    let x = x.clamp(ax, (ax + aw - mw).max(ax));
    let y = wp.y.clamp(ay, (ay + ah - mh).max(ay));
    let _ = main.set_position(PhysicalPosition::new(x, y));
    if on_right {
        "top right"
    } else {
        "top left"
    }
}

/// Nút đóng của hệ điều hành chỉ ẩn cửa sổ; thoát hẳn từ menu khay hệ thống.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        match window.label() {
            MAIN => hide_main(window.app_handle()),
            _ => hide_widget(window.app_handle()),
        }
    }
}
