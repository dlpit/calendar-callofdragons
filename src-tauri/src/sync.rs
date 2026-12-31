//! Đồng bộ nền với cloud (Cloudflare Worker `calendar-callofdragons` + D1).
//!
//! Local-first: UI luôn đọc/ghi SQLite trên máy, việc này chỉ chạy nền.
//! - Quản trị: có thao tác sửa/tick/nhập inbox → chờ 3 giây (gom nhiều thao tác) rồi đẩy delta + kéo về;
//!   không có gì → mỗi 60 giây kéo một lần.
//! - Chỉ xem: không bao giờ đẩy, chỉ kéo mỗi 120 giây; không có timer nào khác.
//! - Chưa kết nối hoặc mã bị thu hồi (401): ngủ hẳn tới khi người dùng nhập mã mới.
//! - Mất mạng: thay đổi nằm lại với cờ dirty, lần sau có mạng tự đẩy.

use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;

use calendar_core::sync::Changes;
use calendar_core::{now_ms, Ms};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::access::{self, Access, Role, SwitchPlan};
use crate::state::AppState;

const KV_URL: &str = "sync.url";
const KV_SECRET: &str = "sync.secret";
const DEBOUNCE: Duration = Duration::from_secs(3);
const PULL_EVERY: Duration = Duration::from_secs(60);
const VIEWER_PULL_EVERY: Duration = Duration::from_secs(120);
/// Khớp MAX_PUSH_ROWS của Worker (D1 gói Free giới hạn số câu lệnh mỗi request).
const BATCH: usize = 40;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub configured: bool,
    pub url: Option<String>,
    pub running: bool,
    pub last_ok_at: Option<Ms>,
    pub last_error: Option<String>,
    pub pending: usize,
    pub role: Role,
    pub revoked: bool,
    pub label: Option<String>,
    /// Số server mã Chỉ xem được xem; None = mọi server.
    pub allowed_servers: Option<usize>,
}

/// Kết quả lần đồng bộ gần nhất, giữ trong bộ nhớ (không cần ghi DB).
#[derive(Default)]
pub struct SyncRuntime {
    pub last_ok_at: Option<Ms>,
    pub last_error: Option<String>,
    pub running: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SyncConfig {
    pub url: String,
    pub secret: String,
}

/// Chuỗi kết nối: chuỗi chia sẻ Chỉ xem (role "viewer") hoặc cấu hình Quản trị (role "admin").
/// `role` chỉ để người dùng nhìn biết; vai trò thật luôn hỏi lại cloud.
#[derive(Serialize, Deserialize)]
pub struct ConfigFile {
    /// Chuỗi xuất từ bản "Mốc" cũ dùng khóa `moc_config`.
    #[serde(alias = "moc_config")]
    pub calendar_config: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    pub sync: SyncConfig,
}

#[derive(Deserialize)]
struct PullResponse {
    rev: i64,
    #[serde(default)]
    more: bool,
    #[serde(default)]
    role: Option<String>,
    #[serde(flatten)]
    changes: Changes,
}

#[derive(Deserialize)]
struct WhoAmI {
    role: String,
    #[serde(default)]
    label: Option<String>,
    #[serde(default, rename = "allowedServerIds")]
    allowed: Option<Vec<String>>,
}

/// Lỗi gọi cloud, phân biệt 401/403 để đổi trạng thái phân quyền.
#[derive(Debug)]
enum CloudError {
    Unauthorized,
    Forbidden,
    Other(String),
}

impl CloudError {
    fn message(&self, role: Role) -> String {
        match self {
            CloudError::Unauthorized => access::check_write(role, true)
                .err()
                .unwrap_or_else(|| "Mã không còn hiệu lực".into()),
            CloudError::Forbidden => "Cloud từ chối: mã này chỉ có quyền xem".into(),
            CloudError::Other(m) => m.clone(),
        }
    }
}

pub fn load_config(app: &AppHandle) -> Option<SyncConfig> {
    let db = app.state::<AppState>();
    let db = db.db();
    let url = db.kv_get(KV_URL).ok().flatten()?;
    let secret = db.kv_get(KV_SECRET).ok().flatten()?;
    Some(SyncConfig { url, secret }).filter(|c| !c.url.is_empty())
}

/// Đọc chuỗi `{"calendar_config":1,"role":…,"sync":{"url","secret"}}` (bản cũ: `moc_config`) hoặc hai dòng "url" + "mã".
pub fn parse_config(text: &str) -> Result<SyncConfig, String> {
    let text = text.trim().trim_start_matches('\u{feff}');
    let cfg = match serde_json::from_str::<ConfigFile>(text) {
        Ok(f) => f.sync,
        Err(_) => {
            let mut parts = text.split_whitespace().filter(|p| !p.is_empty());
            let (Some(url), Some(secret)) = (parts.next(), parts.next()) else {
                return Err("Dán nguyên chuỗi chia sẻ (bắt đầu bằng {\"calendar_config\"…)".into());
            };
            SyncConfig {
                url: url.to_owned(),
                secret: secret.to_owned(),
            }
        }
    };
    let url = cfg.url.trim().trim_end_matches('/').to_owned();
    let local = url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost");
    if !(url.starts_with("https://") || local) {
        return Err("URL Worker phải bắt đầu bằng https://".into());
    }
    let secret = cfg.secret.trim().to_owned();
    if secret.len() < 32 || secret.chars().any(char::is_whitespace) {
        return Err("Mã trong chuỗi không hợp lệ (cần ít nhất 32 ký tự)".into());
    }
    Ok(SyncConfig { url, secret })
}

fn store_config(app: &AppHandle, cfg: Option<&SyncConfig>) -> calendar_core::Result<()> {
    let state = app.state::<AppState>();
    let db = state.db();
    db.kv_set(KV_URL, cfg.map_or("", |c| c.url.as_str()))?;
    db.kv_set(KV_SECRET, cfg.map_or("", |c| c.secret.as_str()))?;
    Ok(())
}

/// Ngắt kết nối: quên mã, máy về trạng thái chưa kết nối.
/// - Quản trị: lịch giữ nguyên trên máy (vẫn xem được, không sửa được tới khi nhập lại mã).
/// - Chỉ xem: lịch là bản sao của người khác, xóa luôn (để sau này nhập mã Quản trị không đẩy nhầm bản sao lên).
pub fn disconnect(app: &AppHandle) -> calendar_core::Result<()> {
    let state = app.state::<AppState>();
    let was_viewer = state.access.get().role == Role::Viewer;
    store_config(app, None)?;
    if was_viewer {
        state.db().wipe_calendar()?;
        state.wake.notify_one();
        let _ = app.emit("data-changed", "all");
    }
    access::set(app, Access::default())
}

pub fn status(app: &AppHandle) -> SyncStatus {
    let state = app.state::<AppState>();
    let cfg = load_config(app);
    let pending = state.db().pending_count().unwrap_or(0);
    let a = state.access.get();
    let rt = state.sync.lock().unwrap_or_else(|e| e.into_inner());
    SyncStatus {
        configured: cfg.is_some(),
        url: cfg.map(|c| c.url),
        running: rt.running,
        last_ok_at: rt.last_ok_at,
        last_error: rt.last_error.clone(),
        pending: if a.role == Role::Admin { pending } else { 0 },
        role: a.role,
        revoked: a.revoked,
        label: a.label,
        allowed_servers: a.allowed_server_ids.map(|v| v.len()),
    }
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("CalendarCallofdragons/", env!("CARGO_PKG_VERSION")))
        .build()
        .unwrap_or_default()
}

pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let http = client();
        // Khởi động: hỏi lại cloud vai trò thật của mã đang lưu, rồi đồng bộ một lượt
        refresh_role(&app, &http).await;
        let _ = run_once(&app, &http).await;
        loop {
            let state = app.state::<AppState>();
            let a = state.access.get();
            let configured = load_config(&app).is_some();
            match (configured && !a.revoked, a.role) {
                // Không có gì để đồng bộ: ngủ tới khi vai trò đổi, không giữ timer nào
                (false, _) | (true, Role::Unconfigured) => {
                    state.access_changed.notified().await;
                }
                (true, Role::Viewer) => {
                    tokio::select! {
                        _ = tokio::time::sleep(VIEWER_PULL_EVERY) => {}
                        _ = state.access_changed.notified() => {}
                    }
                }
                (true, Role::Admin) => {
                    tokio::select! {
                        _ = state.sync_kick.notified() => {
                            // Gom các thao tác liên tiếp: đợi tới khi yên 3 giây
                            loop {
                                tokio::select! {
                                    _ = tokio::time::sleep(DEBOUNCE) => break,
                                    _ = state.sync_kick.notified() => continue,
                                }
                            }
                        }
                        _ = tokio::time::sleep(PULL_EVERY) => {}
                        _ = state.access_changed.notified() => {}
                    }
                }
            }
            let _ = run_once(&app, &http).await;
        }
    });
}

/// Đánh thức vòng đồng bộ (có debounce). Gọi sau mọi thao tác ghi; máy Chỉ xem bỏ qua.
pub fn kick(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.access.get().role == Role::Admin {
        state.sync_kick.notify_one();
    }
}

fn describe(e: &reqwest::Error) -> CloudError {
    CloudError::Other(if e.is_connect() || e.is_timeout() {
        "Không kết nối được cloud (mất mạng?), sẽ tự thử lại".into()
    } else {
        format!("Lỗi mạng: {e}")
    })
}

async fn check(res: reqwest::Response) -> Result<reqwest::Response, CloudError> {
    match res.status().as_u16() {
        200..=299 => Ok(res),
        401 => Err(CloudError::Unauthorized),
        403 => Err(CloudError::Forbidden),
        code => Err(CloudError::Other(format!(
            "Cloud trả về {code}: {}",
            res.text().await.unwrap_or_default()
        ))),
    }
}

async fn whoami(http: &reqwest::Client, cfg: &SyncConfig) -> Result<Option<WhoAmI>, CloudError> {
    let res = http
        .get(format!("{}/auth/whoami", cfg.url))
        .header("authorization", format!("Bearer {}", cfg.secret))
        .send()
        .await
        .map_err(|e| describe(&e))?;
    // Worker cũ (trước 0.5.0) chưa có endpoint này: giữ vai trò đang lưu
    if res.status().as_u16() == 404 {
        return Ok(None);
    }
    let body: WhoAmI = check(res)
        .await?
        .json()
        .await
        .map_err(|e| CloudError::Other(format!("Cloud trả dữ liệu lạ: {e}")))?;
    Ok(Some(body))
}

fn access_from(w: &WhoAmI) -> Access {
    match w.role.as_str() {
        "admin" => Access {
            role: Role::Admin,
            ..Default::default()
        },
        _ => Access {
            role: Role::Viewer,
            revoked: false,
            label: w.label.clone(),
            allowed_server_ids: w.allowed.clone(),
        },
    }
}

/// Mã đang lưu bị cloud từ chối (401): dừng đồng bộ, khóa sửa, báo cho người dùng.
fn mark_revoked(app: &AppHandle) {
    let mut a = access::current(app);
    if !a.revoked {
        a.revoked = true;
        let _ = access::set(app, a);
    }
}

/// Hỏi lại cloud vai trò của mã đang lưu (lúc khởi động). Mất mạng thì giữ vai trò đã nhớ.
async fn refresh_role(app: &AppHandle, http: &reqwest::Client) {
    let Some(cfg) = load_config(app) else {
        return;
    };
    match whoami(http, &cfg).await {
        Ok(Some(w)) => {
            let next = access_from(&w);
            let cur = access::current(app);
            if next.role != cur.role {
                // Cloud nói khác vai trò đang nhớ (vd cấu hình 0.4.0 thực ra là mã Chỉ xem): áp như kết nối mới
                let _ = apply_switch(app, &cfg, &cur, next).await;
            } else if next != cur {
                let _ = access::set(app, next);
            }
        }
        Ok(None) => {}
        Err(CloudError::Unauthorized) => mark_revoked(app),
        Err(_) => {}
    }
}

/// Một vòng: Quản trị đẩy hết thay đổi theo lô rồi kéo về; Chỉ xem chỉ kéo. Trả về số dòng đổi trên máy này.
pub async fn run_once(app: &AppHandle, http: &reqwest::Client) -> Result<usize, String> {
    let Some(cfg) = load_config(app) else {
        return Ok(0);
    };
    let state = app.state::<AppState>();
    let a = state.access.get();
    if a.revoked || a.role == Role::Unconfigured {
        return Ok(0);
    }
    // Một vòng tại một thời điểm (nút "Đồng bộ ngay" và vòng nền không chạy chồng)
    let _guard = state.sync_lock.lock().await;
    set_running(app, true);

    let result: Result<usize, CloudError> = async {
        let auth = format!("Bearer {}", cfg.secret);
        // Máy Chỉ xem không bao giờ gọi /sync/push
        if a.role == Role::Admin {
            // Không giữ khóa DB qua await: lấy dữ liệu trong một khối ngắn rồi nhả
            for _ in 0..200 {
                let batch = state
                    .db()
                    .pending_changes(BATCH)
                    .map_err(|e| CloudError::Other(e.to_string()))?;
                if batch.is_empty() {
                    break;
                }
                let res = http
                    .post(format!("{}/sync/push", cfg.url))
                    .header("authorization", &auth)
                    .json(&batch)
                    .send()
                    .await
                    .map_err(|e| describe(&e))?;
                check(res).await?;
                state
                    .db()
                    .mark_pushed(&batch)
                    .map_err(|e| CloudError::Other(e.to_string()))?;
            }
        }

        let mut changed = 0;
        for _ in 0..200 {
            let since = state
                .db()
                .sync_cursor()
                .map_err(|e| CloudError::Other(e.to_string()))?;
            let res = http
                .get(format!("{}/sync/pull?since={since}", cfg.url))
                .header("authorization", &auth)
                .send()
                .await
                .map_err(|e| describe(&e))?;
            let body: PullResponse = check(res)
                .await?
                .json()
                .await
                .map_err(|e| CloudError::Other(format!("Dữ liệu từ cloud lỗi: {e}")))?;
            // Cloud cho biết mã này thật ra là Chỉ xem: không áp dữ liệu Quản trị, để vòng sau chuyển vai trò
            if a.role == Role::Admin && body.role.as_deref() == Some("viewer") {
                return Err(CloudError::Forbidden);
            }
            {
                let mut db = state.db();
                let applied = db
                    .apply_remote(&body.changes, now_ms())
                    .map_err(|e| CloudError::Other(e.to_string()))?;
                db.set_sync_cursor(body.rev)
                    .map_err(|e| CloudError::Other(e.to_string()))?;
                changed += applied.changed;
            }
            if !body.more {
                break;
            }
        }
        Ok(changed)
    }
    .await;

    let message = result.as_ref().err().map(|e| e.message(a.role));
    {
        let mut rt = state.sync.lock().unwrap_or_else(|e| e.into_inner());
        rt.running = false;
        // lich-hien-tai.json ghi trạng thái đồng bộ: chỉ ghi lại khi lần đầu thành công hoặc lỗi đổi, không mỗi vòng
        if rt.last_ok_at.is_none() || rt.last_error != message {
            state.snapshot_dirty.store(true, SeqCst);
        }
        match &message {
            None => {
                rt.last_ok_at = Some(now_ms());
                rt.last_error = None;
            }
            Some(m) => rt.last_error = Some(m.clone()),
        }
    }
    match &result {
        Err(CloudError::Unauthorized) => mark_revoked(app),
        // 403 khi tưởng mình là Quản trị: hỏi lại cloud (thả khóa đồng bộ trước)
        Err(CloudError::Forbidden) => {
            drop(_guard);
            refresh_role(app, http).await;
        }
        Ok(n) if *n > 0 => {
            // Dữ liệu từ máy khác: vẽ lại mọi cửa sổ, tính lại lịch nhắc, cập nhật lich-hien-tai.json
            state.wake.notify_one();
            state.snapshot_dirty.store(true, SeqCst);
            let _ = app.emit("data-changed", "all");
        }
        _ => {}
    }
    let _ = app.emit("sync-status", status(app));
    result.map_err(|_| message.unwrap_or_default())
}

fn set_running(app: &AppHandle, on: bool) {
    app.state::<AppState>()
        .sync
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .running = on;
    let _ = app.emit("sync-status", status(app));
}

/// Gọi `/test/telegram` hoặc `/test/discord` của Worker (chỉ Quản trị).
pub async fn send_test(app: &AppHandle, channel: &str) -> Result<(), String> {
    access::require_admin(app)?;
    let cfg = load_config(app).ok_or("Chưa kết nối cloud")?;
    #[derive(Deserialize)]
    struct Reply {
        ok: bool,
        #[serde(default)]
        error: Option<String>,
    }
    let res = client()
        .post(format!("{}/test/{channel}", cfg.url))
        .header("authorization", format!("Bearer {}", cfg.secret))
        .send()
        .await
        .map_err(|e| describe(&e).message(Role::Admin))?;
    let reply: Reply = check(res)
        .await
        .map_err(|e| e.message(Role::Admin))?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    if reply.ok {
        Ok(())
    } else {
        Err(reply
            .error
            .unwrap_or_else(|| "Telegram/Discord từ chối tin nhắn".into()))
    }
}

/// Đổi dữ liệu trên máy theo vai trò mới (xem `access::plan_switch`) rồi lưu vai trò.
async fn apply_switch(
    app: &AppHandle,
    cfg: &SyncConfig,
    cur: &Access,
    next: Access,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let old_url = {
        let db = state.db();
        db.kv_get(KV_URL).ok().flatten().filter(|u| !u.is_empty())
    };
    let pending = state.db().pending_count().unwrap_or(0);
    let cur_role = if cur.revoked && cur.role == Role::Admin {
        // Mã Quản trị cũ đã bị xoay: dữ liệu trên máy vẫn là của Quản trị
        Role::Admin
    } else {
        cur.role
    };
    let plan = access::plan_switch(cur_role, old_url.as_deref(), next.role, &cfg.url, pending)?;
    // Không đồng bộ chồng trong lúc đổi dữ liệu
    let _guard = state.sync_lock.lock().await;
    {
        let mut db = state.db();
        match plan {
            SwitchPlan::Keep => {}
            SwitchPlan::ResetPush => {
                db.clear_demo().map_err(|e| e.to_string())?;
                db.reset_sync().map_err(|e| e.to_string())?;
            }
            SwitchPlan::WipePull => db.wipe_calendar().map_err(|e| e.to_string())?,
        }
    }
    store_config(app, Some(cfg)).map_err(|e| e.to_string())?;
    access::set(app, next).map_err(|e| e.to_string())?;
    if plan != SwitchPlan::Keep {
        state.wake.notify_one();
        state.snapshot_dirty.store(true, SeqCst);
        let _ = app.emit("data-changed", "all");
    }
    Ok(())
}

/// Lỗi khi kết nối: `Retry` = mất mạng, thử lại sau được; `Fail` = chuỗi/mã sai.
pub enum ConnectError {
    Retry(String),
    Fail(String),
}

/// Nhập chuỗi chia sẻ Chỉ xem hoặc cấu hình Quản trị: hỏi cloud vai trò thật, đổi dữ liệu cho khớp, kéo về.
pub async fn connect_checked(app: &AppHandle, text: &str) -> Result<SyncStatus, ConnectError> {
    let cfg = parse_config(text).map_err(ConnectError::Fail)?;
    let http = client();
    let who = match whoami(&http, &cfg).await {
        Ok(Some(w)) => w,
        Ok(None) => {
            return Err(ConnectError::Fail(
                "Worker chưa lên bản 0.5.0 (thiếu /auth/whoami)".into(),
            ))
        }
        Err(CloudError::Unauthorized) => {
            return Err(ConnectError::Fail(
                "Mã trong chuỗi sai hoặc đã bị thu hồi".into(),
            ))
        }
        Err(e) => return Err(ConnectError::Retry(e.message(Role::Unconfigured))),
    };
    let cur = access::current(app);
    apply_switch(app, &cfg, &cur, access_from(&who))
        .await
        .map_err(ConnectError::Fail)?;
    // Đã lưu mã; kéo về lỗi (mất mạng giữa chừng) thì vòng nền tự thử lại
    let _ = run_once(app, &http).await;
    Ok(status(app))
}

pub async fn connect(app: &AppHandle, text: &str) -> Result<SyncStatus, String> {
    connect_checked(app, text).await.map_err(|e| match e {
        ConnectError::Retry(m) | ConnectError::Fail(m) => m,
    })
}

pub async fn sync_now(app: &AppHandle) -> Result<SyncStatus, String> {
    run_once(app, &client()).await?;
    Ok(status(app))
}

/// Cấu hình Quản trị đầy đủ (có mã Quản trị): chỉ trả khi máy là Quản trị và người dùng đã xác nhận.
pub fn export_admin(app: &AppHandle) -> Result<String, String> {
    access::require_admin(app)?;
    let cfg = load_config(app).ok_or("Chưa kết nối cloud")?;
    serde_json::to_string(&ConfigFile {
        calendar_config: 1,
        role: Some("admin".into()),
        sync: cfg,
    })
    .map_err(|e| e.to_string())
}

// ---------- Chia sẻ Chỉ xem (chỉ Quản trị) ----------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareInfo {
    pub id: String,
    pub label: String,
    /// Mã server (vd "VIE 991") được xem; None = mọi server.
    pub servers: Option<Vec<String>>,
    pub created_at: Ms,
    pub last_seen_at: Option<Ms>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareCreated {
    pub info: ShareInfo,
    /// Chuỗi chia sẻ Chỉ xem (role "viewer"): chỉ hiện một lần, không lưu trên máy.
    pub share: String,
}

#[derive(Deserialize)]
struct TokenRow {
    id: String,
    label: String,
    allowed_server_ids: Option<Vec<String>>,
    created_at: Ms,
    last_seen_at: Option<Ms>,
    #[serde(default)]
    token: Option<String>,
}

fn admin_cfg(app: &AppHandle) -> Result<SyncConfig, String> {
    access::require_admin(app)?;
    load_config(app).ok_or_else(|| "Chưa kết nối cloud".into())
}

fn to_info(app: &AppHandle, r: TokenRow) -> ShareInfo {
    let names = app
        .state::<AppState>()
        .db()
        .server_labels_by_uuid()
        .unwrap_or_default();
    ShareInfo {
        servers: r.allowed_server_ids.map(|ids| {
            ids.iter()
                .map(|u| {
                    names
                        .get(u)
                        .cloned()
                        .unwrap_or_else(|| "server đã xóa".into())
                })
                .collect()
        }),
        id: r.id,
        label: r.label,
        created_at: r.created_at,
        last_seen_at: r.last_seen_at,
    }
}

async fn admin_call<T: serde::de::DeserializeOwned>(
    req: reqwest::RequestBuilder,
    cfg: &SyncConfig,
) -> Result<T, String> {
    let res = req
        .header("authorization", format!("Bearer {}", cfg.secret))
        .send()
        .await
        .map_err(|e| describe(&e).message(Role::Admin))?;
    let status = res.status().as_u16();
    if status == 400 || status == 404 {
        #[derive(Deserialize)]
        struct E {
            error: String,
        }
        let e: E = res.json().await.map_err(|e| e.to_string())?;
        return Err(e.error);
    }
    check(res)
        .await
        .map_err(|e| e.message(Role::Admin))?
        .json()
        .await
        .map_err(|e| e.to_string())
}

pub async fn share_create(
    app: &AppHandle,
    label: String,
    server_ids: Option<Vec<i64>>,
) -> Result<ShareCreated, String> {
    let cfg = admin_cfg(app)?;
    let http = client();
    // Server vừa thêm phải lên cloud trước thì mới chia sẻ được
    run_once(app, &http).await?;
    let allowed = match server_ids {
        None => None,
        Some(ids) if ids.is_empty() => return Err("Chọn ít nhất một server".into()),
        Some(ids) => Some(
            app.state::<AppState>()
                .db()
                .server_uuids(&ids)
                .map_err(|e| e.to_string())?,
        ),
    };
    let body = serde_json::json!({
        "label": label.trim(),
        "allowed_server_ids": allowed,
    });
    let row: TokenRow = admin_call(
        http.post(format!("{}/admin/viewer-tokens", cfg.url))
            .json(&body),
        &cfg,
    )
    .await?;
    let token = row.token.clone().ok_or("Cloud không trả mã")?;
    let share = serde_json::to_string(&ConfigFile {
        calendar_config: 1,
        role: Some("viewer".into()),
        sync: SyncConfig {
            url: cfg.url.clone(),
            secret: token,
        },
    })
    .map_err(|e| e.to_string())?;
    Ok(ShareCreated {
        info: to_info(app, row),
        share,
    })
}

pub async fn share_list(app: &AppHandle) -> Result<Vec<ShareInfo>, String> {
    let cfg = admin_cfg(app)?;
    #[derive(Deserialize)]
    struct List {
        tokens: Vec<TokenRow>,
    }
    let list: List = admin_call(
        client().get(format!("{}/admin/viewer-tokens", cfg.url)),
        &cfg,
    )
    .await?;
    Ok(list.tokens.into_iter().map(|r| to_info(app, r)).collect())
}

// ---------- Kênh nhắc ngoài (một chỗ cho mọi sự kiện) ----------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    /// Cloud đã nạp token/webhook của kênh này.
    pub connected: bool,
    /// Quản trị bật kênh trong Cài đặt.
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NotifyConfig {
    pub telegram: Channel,
    pub discord: Channel,
}

/// Chỉ gửi trường muốn đổi. `discord_role_id` = Some("") để xóa role.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotifyPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telegram: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discord: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discord_role_id: Option<String>,
}

pub async fn notify_get(app: &AppHandle) -> Result<NotifyConfig, String> {
    let cfg = admin_cfg(app)?;
    admin_call(client().get(format!("{}/admin/notify", cfg.url)), &cfg).await
}

pub async fn notify_set(app: &AppHandle, patch: NotifyPatch) -> Result<NotifyConfig, String> {
    let cfg = admin_cfg(app)?;
    if let Some(r) = patch.discord_role_id.as_deref() {
        let r = r.trim();
        if !r.is_empty() && (!(5..=25).contains(&r.len()) || !r.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(
                "Role ID là dãy số (chuột phải vào role > Copy Role ID), để trống nếu không tag ai"
                    .into(),
            );
        }
    }
    admin_call(
        client()
            .post(format!("{}/admin/notify", cfg.url))
            .json(&patch),
        &cfg,
    )
    .await
}

pub async fn share_revoke(app: &AppHandle, id: String) -> Result<(), String> {
    let cfg = admin_cfg(app)?;
    if !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err("Mã không hợp lệ".into());
    }
    let _: serde_json::Value = admin_call(
        client().post(format!("{}/admin/viewer-tokens/{id}/revoke", cfg.url)),
        &cfg,
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-xyz";

    #[test]
    fn parses_exported_json_and_two_line_form() {
        let json = format!(
            r#"{{"calendar_config":1,"sync":{{"url":"https://calendar-callofdragons.example.workers.dev/","secret":"{SECRET}"}}}}"#
        );
        let a = parse_config(&json).unwrap();
        assert_eq!(a.url, "https://calendar-callofdragons.example.workers.dev");
        let b = parse_config(&format!(
            "https://calendar-callofdragons.example.workers.dev\n{SECRET}\n"
        ))
        .unwrap();
        assert_eq!(a, b);
        // Chuỗi copy từ bản "Mốc" cũ vẫn dán được
        let legacy = format!(
            r#"{{"moc_config":1,"sync":{{"url":"https://calendar-callofdragons.example.workers.dev","secret":"{SECRET}"}}}}"#
        );
        assert_eq!(parse_config(&legacy).unwrap(), a);
        // Chuỗi chia sẻ Chỉ xem có thêm role
        let viewer = format!(
            r#"{{"calendar_config":1,"role":"viewer","sync":{{"url":"https://calendar-callofdragons.example.workers.dev","secret":"{SECRET}"}}}}"#
        );
        assert_eq!(parse_config(&viewer).unwrap(), a);
        assert!(
            parse_config(&format!("http://evil.example {SECRET}")).is_err(),
            "không chấp nhận http ngoài máy"
        );
        assert!(parse_config("https://x.workers.dev ngắn").is_err());
    }
}
