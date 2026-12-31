//! Hộp thư nhập lịch: `%USERPROFILE%\CalendarCallofdragons\inbox\*.json`
//! (định dạng `calendar_import: 1`, xem calendar-core/import.rs).
//!
//! Claude (skill /lich-callofdragons) hoặc người dùng thả file JSON vào đây; app đọc mỗi 3 giây,
//! thêm sự kiện, rồi chuyển file sang `inbox\processed\` kèm `*.result.json` báo cáo kết quả.
//! App cũng ghi `lich-hien-tai.json` (server + sự kiện hiện có) để bên ngoài đọc mà không đụng vào DB.
//! Lần đầu chạy, dữ liệu trong `%USERPROFILE%\Moc` của bản cũ (tên "Mốc") được gộp sang thư mục mới.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;

use calendar_core::import::{self, format_utc, ImportFile, ImportReport};
use calendar_core::{now_ms, Ms, DAY};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::state::AppState;

const POLL: Duration = Duration::from_secs(3);
/// File vừa ghi chưa tới 1 giây thì để lượt sau, tránh đọc file đang chép dở.
const SETTLE: Duration = Duration::from_millis(1000);

const DIR_NAME: &str = "CalendarCallofdragons";
const LEGACY_DIR_NAME: &str = "Moc";

pub fn root_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().home_dir().ok().map(|h| h.join(DIR_NAME))
}

pub fn inbox_dir(app: &AppHandle) -> Option<PathBuf> {
    root_dir(app).map(|r| r.join("inbox"))
}

pub fn spawn(app: AppHandle) {
    let (Some(root), Some(inbox)) = (root_dir(&app), inbox_dir(&app)) else {
        return;
    };
    migrate_legacy_dir(&root);
    let done = inbox.join("processed");
    if let Err(e) = std::fs::create_dir_all(&done) {
        eprintln!("[calendar] không tạo được hộp thư {}: {e}", done.display());
        return;
    }
    let _ = std::fs::create_dir_all(root.join("backup"));
    write_readme(&root);
    tauri::async_runtime::spawn(async move {
        let mut retry_config_at: Ms = 0;
        loop {
            let a = crate::access::current(&app);
            // Cấu hình do script deploy để sẵn (vd sau khi xoay mã Quản trị): đọc ở mọi vai trò, như dán trong Cài đặt
            if now_ms() >= retry_config_at && !pending_configs(&app, &root, &done).await {
                retry_config_at = now_ms() + CONFIG_RETRY;
            }
            // Hộp thư nhập lịch: chỉ máy Quản trị còn hiệu lực; máy Chỉ xem không đọc thư mục inbox
            if crate::access::imports_enabled(a.role, a.revoked) {
                scan(&app, &inbox, &done);
            }
            if app.state::<AppState>().snapshot_dirty.swap(false, SeqCst) {
                if let Err(e) = write_snapshot(&app, &root) {
                    eprintln!("[calendar] không ghi được lich-hien-tai.json: {e}");
                }
            }
            let period = if crate::access::imports_enabled(a.role, a.revoked) {
                POLL
            } else {
                IDLE_POLL
            };
            // Đổi vai trò (vd vừa nhập mã Quản trị) thì dậy ngay
            let state = app.state::<AppState>();
            tokio::select! {
                _ = tokio::time::sleep(period) => {}
                _ = state.access_changed.notified() => {}
            }
        }
    });
}

/// Máy không nhập lịch thì chỉ còn việc xem file cấu hình và ghi lich-hien-tai.json: thưa hơn nhiều.
const IDLE_POLL: Duration = Duration::from_secs(15);
/// Mất mạng lúc nhận file cấu hình: thử lại sau 60 giây, file vẫn để nguyên.
const CONFIG_RETRY: Ms = 60_000;

/// Nhận file cấu hình đồng bộ (chứa mã, nằm ngoài inbox). Trả về false nếu mất mạng và cần thử lại sau.
async fn pending_configs(app: &AppHandle, root: &Path, done: &Path) -> bool {
    for name in PENDING_CONFIGS {
        let path = root.join(name);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let report = match crate::sync::connect_checked(app, &text).await {
            Ok(st) => {
                serde_json::json!({ "ok": true, "kind": "config", "url": st.url, "role": st.role })
            }
            Err(crate::sync::ConnectError::Retry(_)) => return false,
            Err(crate::sync::ConnectError::Fail(e)) => {
                serde_json::json!({ "ok": false, "kind": "config", "errors": [e] })
            }
        };
        // File có mã: xóa ngay, kết quả (không có mã) cất vào processed\
        let _ = std::fs::remove_file(&path);
        let stamp = format_utc(now_ms()).replace([':', '-'], "");
        let _ = std::fs::write(
            done.join(format!("{stamp}-sync-config.result.json")),
            report.to_string(),
        );
        let _ = app.emit("sync-status", crate::sync::status(app));
    }
    true
}

/// cloud\DEPLOY.bat để cấu hình đồng bộ ở đây (ngoài inbox, chứa secret). Tên cũ thời "Mốc" vẫn đọc,
/// và đọc trước, để nếu có cả hai thì cấu hình mới (Worker mới) thắng.
const PENDING_CONFIGS: [&str; 2] = ["moc-cloud-config.pending.json", "cloud-config.pending.json"];
/// Không chép từ thư mục cũ: app tự ghi lại (README cũ còn tên "Mốc"), hoặc là cấu hình đồng bộ cũ
/// đã dùng rồi và có thể trỏ về Worker cũ.
const SKIP_LEGACY: [&str; 3] = [
    "README.txt",
    "lich-hien-tai.json",
    "moc-cloud-config.pending.json",
];
/// Đánh dấu đã chép xong từ thư mục cũ, để không chép lại mỗi lần mở app.
const MIGRATED_MARK: &str = ".da-chuyen-tu-Moc.txt";

/// Gộp thư mục dữ liệu ngoài của bản cũ (`%USERPROFILE%\Moc`) vào chỗ mới, một lần. Chỉ chép file chỗ
/// mới chưa có (script deploy có thể đã ghi `cau-hinh-dong-bo.txt` mới trước khi app chạy), thư mục cũ
/// giữ nguyên. Mỗi file chép ra tên tạm rồi mới đổi tên: lỡ tắt giữa chừng thì lần sau chép tiếp.
fn migrate_legacy_dir(root: &Path) {
    let Some(legacy) = root
        .parent()
        .map(|h| h.join(LEGACY_DIR_NAME))
        .filter(|p| p.is_dir())
    else {
        return;
    };
    let mark = root.join(MIGRATED_MARK);
    if mark.exists() {
        return;
    }
    match merge_tree(&legacy, root, true) {
        Ok(()) => {
            let note = format!(
                "\u{feff}Đã chép dữ liệu từ {} lúc {} (UTC).\r\n",
                legacy.display(),
                format_utc(now_ms())
            );
            let _ = std::fs::write(&mark, note);
            eprintln!(
                "[calendar] đã chép {} sang {}",
                legacy.display(),
                root.display()
            );
        }
        Err(e) => eprintln!("[calendar] không chép được {}: {e}", legacy.display()),
    }
}

fn merge_tree(from: &Path, to: &Path, top: bool) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if top && SKIP_LEGACY.iter().any(|s| name == *s) {
            continue;
        }
        let dst = to.join(&name);
        // Bỏ qua symlink: chỉ chép dữ liệu thật của app
        let kind = entry.file_type()?;
        if kind.is_dir() {
            merge_tree(&entry.path(), &dst, false)?;
        } else if kind.is_file() && !dst.exists() {
            let mut tmp = dst.clone().into_os_string();
            tmp.push(".copying");
            std::fs::copy(entry.path(), &tmp)?;
            std::fs::rename(&tmp, &dst)?;
        }
    }
    Ok(())
}

fn scan(app: &AppHandle, inbox: &Path, done: &Path) {
    let Ok(entries) = std::fs::read_dir(inbox) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("json"))
        })
        .filter(|p| {
            // Bỏ qua file còn đang được ghi
            std::fs::metadata(p)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age >= SETTLE)
        })
        .collect();
    files.sort();
    for path in files {
        process(app, &path, done);
    }
}

fn process(app: &AppHandle, path: &Path, done: &Path) {
    // Chuỗi cấu hình/chia sẻ thả nhầm vào inbox (có mã): không nhập, không cất vào processed\, xóa luôn.
    // Kết nối phải qua Cài đặt hoặc file cloud-config.pending.json ở thư mục cha.
    if let Ok(text) = std::fs::read_to_string(path) {
        if text.contains("\"calendar_config\"") || text.contains("\"moc_config\"") {
            let _ = std::fs::remove_file(path);
            let stamp = format_utc(now_ms()).replace([':', '-'], "");
            let report = serde_json::json!({ "ok": false, "kind": "config",
                "errors": ["Chuỗi kết nối không nhập qua inbox: dán vào Cài đặt > Đồng bộ & Phân quyền"] });
            let _ = std::fs::write(
                done.join(format!("{stamp}-sync-config.result.json")),
                report.to_string(),
            );
            return;
        }
    }
    let report = match read(path) {
        Ok(file) => {
            let state = app.state::<AppState>();
            let result = import::apply(&mut state.db(), &file, now_ms());
            result.unwrap_or_else(|e| failed(e.to_string()))
        }
        Err(e) => failed(e),
    };

    let stamp = format_utc(now_ms()).replace([':', '-'], "");
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = path
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let result_path = done.join(format!("{stamp}-{stem}.result.json"));
    if let Ok(json) = serde_json::to_string_pretty(&report) {
        let _ = std::fs::write(&result_path, json);
    }
    // Không chuyển được (bị khóa) thì xóa, để không nhập lại mãi; báo cáo vẫn nằm trong processed\
    if std::fs::rename(path, done.join(format!("{stamp}-{name}"))).is_err() {
        let _ = std::fs::remove_file(path);
    }

    let added = report.created.len() + report.notes_created;
    if added > 0 {
        let state = app.state::<AppState>();
        state.snapshot_dirty.store(true, SeqCst);
        state.wake.notify_one();
        let _ = app.emit("data-changed", "all");
        // Lịch mới nhập đẩy lên cloud ngay để máy khác và Telegram/Discord có luôn
        crate::sync::kick(app);
    }
    notify(app, &report);
}

fn read(path: &Path) -> Result<ImportFile, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("không đọc được file: {e}"))?;
    // Notepad hay lưu kèm BOM UTF-8
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("JSON sai: {e}"))
}

fn failed(msg: String) -> ImportReport {
    ImportReport {
        ok: false,
        errors: vec![msg],
        ..Default::default()
    }
}

fn notify(app: &AppHandle, r: &ImportReport) {
    let n = r.created.len();
    let title = match (n, r.errors.len()) {
        (0, 0) => return,
        (0, _) => "Calendar Callofdragons: chưa nhập được lịch".to_owned(),
        (n, _) => format!("Calendar Callofdragons đã thêm {n} mốc vào lịch"),
    };
    let mut body: Vec<String> = r.created.iter().take(3).map(|l| l.title.clone()).collect();
    if n > 3 {
        body.push(format!("và {} mốc khác", n - 3));
    }
    if !r.errors.is_empty() {
        body.push(format!("{} mục lỗi, xem inbox\\processed", r.errors.len()));
    }
    let _ = app
        .notification()
        .builder()
        .title(&title)
        .body(body.join("\n"))
        .show();
}

#[derive(Serialize)]
struct Snapshot {
    generated_at: String,
    app: &'static str,
    /// "admin" | "viewer" | "unconfigured": skill /lich-callofdragons chỉ nhập lịch khi là "admin".
    role: crate::access::Role,
    revoked: bool,
    /// Luật lịch 0.6.0 cho bên ngoài (skill): giờ UTC+0, giờ VN = UTC+7, nhắc trước 5 phút trên mọi kênh.
    rules: &'static str,
    /// Lần đồng bộ thành công gần nhất tính tới lúc ghi file (UTC) + lỗi nếu có: script cài đặt kiểm tra từ ngoài app.
    sync_ok_at: Option<String>,
    sync_error: Option<String>,
    inbox: String,
    /// Đếm toàn bộ (chưa lọc như `events`): để script cài đặt đối chiếu dữ liệu sau khi chuyển bản.
    totals: Totals,
    servers: Vec<SnapServer>,
    events: Vec<SnapEvent>,
}

#[derive(Serialize)]
struct Totals {
    servers: usize,
    events: usize,
    notes: usize,
}

#[derive(Serialize)]
struct SnapServer {
    code: String,
    name: String,
}

#[derive(Serialize)]
struct SnapEvent {
    server: String,
    title: String,
    start_utc: String,
    duration_min: i32,
    recurrence: Option<calendar_core::Recurrence>,
    until_utc: Option<String>,
    is_major: bool,
}

/// Ảnh chụp lịch hiện tại cho bên ngoài đọc (Claude dùng để khớp tên server và tránh thêm trùng).
fn write_snapshot(app: &AppHandle, root: &Path) -> calendar_core::Result<()> {
    let now = now_ms();
    let state = app.state::<AppState>();
    let (servers, events, notes) = {
        let db = state.db();
        (
            db.list_servers()?,
            db.list_events()?,
            db.list_notes()?.len(),
        )
    };
    let code_of = |id: i64| {
        servers
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.code.clone())
            .unwrap_or_default()
    };
    let sync = crate::sync::status(app);
    let snap = Snapshot {
        generated_at: format_utc(now),
        app: concat!("Calendar Callofdragons ", env!("CARGO_PKG_VERSION")),
        role: crate::access::current(app).role,
        revoked: crate::access::current(app).revoked,
        rules: "UTC+0; giờ VN = UTC+7; nhắc trước 5 phút; không ghi chú server",
        sync_ok_at: sync.last_ok_at.map(format_utc),
        sync_error: sync.last_error,
        inbox: root.join("inbox").display().to_string(),
        totals: Totals {
            servers: servers.len(),
            events: events.len(),
            notes,
        },
        events: events
            .iter()
            // Bỏ việc một lần đã qua hơn 1 ngày và lịch lặp đã hết hạn: file gọn, chỉ còn cái đáng so
            .filter(|e| match (&e.recurrence, e.until_utc) {
                (None, _) => e.start_utc + e.duration_ms() >= now - DAY,
                (Some(_), Some(until)) => until >= now - DAY,
                (Some(_), None) => true,
            })
            .map(|e| SnapEvent {
                server: code_of(e.server_id),
                title: e.title.clone(),
                start_utc: format_utc(e.start_utc),
                duration_min: e.duration_min,
                recurrence: e.recurrence.clone(),
                until_utc: e.until_utc.map(format_utc),
                is_major: e.is_major,
            })
            .collect(),
        servers: servers
            .into_iter()
            .map(|s| SnapServer {
                code: s.code,
                name: s.name,
            })
            .collect(),
    };
    let tmp = root.join("lich-hien-tai.json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&snap)?)
        .map_err(|e| calendar_core::Error::Invalid(e.to_string()))?;
    std::fs::rename(&tmp, root.join("lich-hien-tai.json"))
        .map_err(|e| calendar_core::Error::Invalid(e.to_string()))
}

fn write_readme(root: &Path) {
    let path = root.join("README.txt");
    if path.exists() {
        return;
    }
    let text = "\u{feff}Thư mục dữ liệu ngoài của Calendar Callofdragons\r\n\r\n\
        inbox\\            Thả file .json (calendar_import: 1) vào đây, app tự thêm sự kiện trong vài giây.\r\n\
        inbox\\processed\\  File đã nhập + *.result.json (đã thêm, bỏ qua vì trùng, lỗi).\r\n\
        backup\\           Bản sao lưu DB do các script cài đặt tạo ra.\r\n\
        lich-hien-tai.json Danh sách server và sự kiện hiện có, app tự cập nhật.\r\n";
    let _ = std::fs::write(path, text);
}
