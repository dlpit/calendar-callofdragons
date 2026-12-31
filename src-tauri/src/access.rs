//! Phân quyền trên máy (0.5.0). Vai trò do cloud quyết định (`GET /auth/whoami`), app chỉ ghi nhớ kết quả
//! để dùng khi mất mạng; mọi lệnh ghi đi qua `require_admin` ở tầng Rust, giao diện chỉ ẩn nút cho gọn.
//!
//! - Quản trị: thêm/sửa/xóa, nhập inbox, gửi thử Telegram/Discord, tạo/thu hồi mã Chỉ xem, đẩy lên cloud.
//! - Chỉ xem: chỉ kéo về (mỗi 120 giây), tick + nhắc lại lưu cục bộ, toast + chuông (trước 5 phút) vẫn chạy, inbox tắt hẳn.
//! - Chưa kết nối / mã bị thu hồi: khóa ghi, không đồng bộ.

use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Mutex, MutexGuard};

use calendar_core::Db;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::state::AppState;

const KV_ROLE: &str = "sync.role";
const KV_LABEL: &str = "sync.label";
const KV_ALLOWED: &str = "sync.allowed";
const KV_REVOKED: &str = "sync.revoked";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    #[default]
    Unconfigured,
    Admin,
    Viewer,
}

impl Role {
    fn as_str(self) -> &'static str {
        match self {
            Role::Unconfigured => "unconfigured",
            Role::Admin => "admin",
            Role::Viewer => "viewer",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Access {
    pub role: Role,
    /// Cloud trả 401 với mã đang lưu (bị thu hồi, hoặc mã Quản trị đã được xoay).
    pub revoked: bool,
    /// Tên mã Chỉ xem (vd "Anh em RFF").
    pub label: Option<String>,
    /// uuid server mã Chỉ xem được xem; None = mọi server.
    pub allowed_server_ids: Option<Vec<String>>,
}

#[derive(Default)]
pub struct AccessCell(Mutex<Access>);

impl AccessCell {
    pub fn new(a: Access) -> Self {
        Self(Mutex::new(a))
    }

    pub fn get(&self) -> Access {
        self.lock().clone()
    }

    fn lock(&self) -> MutexGuard<'_, Access> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Đọc vai trò đã lưu. Máy đã cấu hình cloud từ bản 0.4.0 (chưa có vai trò) coi là Quản trị tạm thời;
/// lần whoami đầu tiên sẽ xác nhận hoặc đánh dấu bị thu hồi.
pub fn load(db: &Db) -> Access {
    let configured = db
        .kv_get("sync.url")
        .ok()
        .flatten()
        .is_some_and(|u| !u.is_empty());
    if !configured {
        return Access::default();
    }
    let role = match db.kv_get(KV_ROLE).ok().flatten().as_deref() {
        Some("viewer") => Role::Viewer,
        _ => Role::Admin,
    };
    Access {
        role,
        revoked: db.kv_get(KV_REVOKED).ok().flatten().as_deref() == Some("1"),
        label: db.kv_get(KV_LABEL).ok().flatten().filter(|s| !s.is_empty()),
        allowed_server_ids: db
            .kv_get(KV_ALLOWED)
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok()),
    }
}

/// Ghi vai trò mới vào DB + bộ nhớ, bật/tắt chế độ tick cục bộ, đánh thức các vòng nền đang chờ.
pub fn set(app: &AppHandle, a: Access) -> calendar_core::Result<()> {
    let state = app.state::<AppState>();
    {
        let mut db = state.db();
        db.kv_set(KV_ROLE, a.role.as_str())?;
        db.kv_set(KV_REVOKED, if a.revoked { "1" } else { "0" })?;
        db.kv_set(KV_LABEL, a.label.as_deref().unwrap_or(""))?;
        let allowed = a
            .allowed_server_ids
            .as_ref()
            .and_then(|v| serde_json::to_string(v).ok())
            .unwrap_or_default();
        db.kv_set(KV_ALLOWED, &allowed)?;
        db.set_local_states(a.role != Role::Admin);
    }
    let changed = {
        let mut cur = state.access.lock();
        let changed = *cur != a;
        *cur = a;
        changed
    };
    if changed {
        state.access_changed.notify_waiters();
        state.snapshot_dirty.store(true, SeqCst);
    }
    Ok(())
}

pub fn current(app: &AppHandle) -> Access {
    app.state::<AppState>().access.get()
}

/// Thông báo khi lệnh ghi bị chặn (trả về giao diện).
pub fn check_write(role: Role, revoked: bool) -> Result<(), String> {
    match (role, revoked) {
        (Role::Admin, false) => Ok(()),
        (Role::Admin, true) => Err(
            "Mã Quản trị trên máy này không còn đúng (đã xoay mã?). Vào Cài đặt > Đồng bộ & Phân quyền để nhập mã mới."
                .into(),
        ),
        (Role::Viewer, false) => {
            Err("Máy này ở chế độ Chỉ xem: không thêm, sửa hay xóa được lịch.".into())
        }
        (Role::Viewer, true) => {
            Err("Mã chia sẻ đã bị thu hồi. Nhập chuỗi chia sẻ mới trong Cài đặt.".into())
        }
        (Role::Unconfigured, _) => Err(
            "Chưa kết nối: nhập chuỗi chia sẻ (hoặc mã Quản trị) trong Cài đặt > Đồng bộ & Phân quyền."
                .into(),
        ),
    }
}

/// Chặn ở tầng Rust: gọi đầu mọi lệnh ghi.
pub fn require_admin(app: &AppHandle) -> Result<(), String> {
    let a = current(app);
    check_write(a.role, a.revoked)
}

/// Hộp thư nhập lịch chỉ chạy trên máy Quản trị còn hiệu lực.
pub fn imports_enabled(role: Role, revoked: bool) -> bool {
    role == Role::Admin && !revoked
}

/// Làm gì với dữ liệu trên máy khi kết nối bằng một mã mới.
#[derive(Debug, PartialEq, Eq)]
pub enum SwitchPlan {
    /// Cùng cloud, cùng vai trò Quản trị (vd sau khi xoay mã): giữ nguyên, kể cả thay đổi chưa đẩy.
    Keep,
    /// Quản trị sang cloud khác, hoặc máy chưa kết nối lên Quản trị: bỏ dữ liệu mẫu, đẩy lại toàn bộ.
    ResetPush,
    /// Sang Chỉ xem, hoặc từ Chỉ xem lên Quản trị: xóa sạch lịch trên máy rồi kéo bản sạch từ cloud.
    WipePull,
}

pub fn plan_switch(
    old: Role,
    old_url: Option<&str>,
    new: Role,
    new_url: &str,
    pending: usize,
) -> Result<SwitchPlan, String> {
    match (old, new) {
        (_, Role::Unconfigured) => Ok(SwitchPlan::Keep),
        // Lịch tự nhập trên máy (Quản trị, hoặc Quản trị đã ngắt kết nối) chưa lên cloud: không xóa mất
        (Role::Admin | Role::Unconfigured, Role::Viewer) if pending > 0 => Err(format!(
            "Máy này còn {pending} thay đổi chưa đẩy lên cloud. Kết nối lại bằng mã Quản trị và đồng bộ trước khi chuyển sang Chỉ xem."
        )),
        (_, Role::Viewer) | (Role::Viewer, Role::Admin) => Ok(SwitchPlan::WipePull),
        (Role::Admin, Role::Admin) if old_url == Some(new_url) => Ok(SwitchPlan::Keep),
        (Role::Admin | Role::Unconfigured, Role::Admin) => Ok(SwitchPlan::ResetPush),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_live_admin_can_write() {
        assert!(check_write(Role::Admin, false).is_ok());
        for (role, revoked) in [
            (Role::Admin, true),
            (Role::Viewer, false),
            (Role::Viewer, true),
            (Role::Unconfigured, false),
        ] {
            assert!(check_write(role, revoked).is_err(), "{role:?} {revoked}");
        }
    }

    #[test]
    fn inbox_only_for_live_admin() {
        assert!(imports_enabled(Role::Admin, false));
        assert!(!imports_enabled(Role::Admin, true));
        assert!(!imports_enabled(Role::Viewer, false));
        assert!(!imports_enabled(Role::Unconfigured, false));
    }

    #[test]
    fn switching_roles_never_loses_unpushed_admin_work() {
        let u = "https://calendar-callofdragons.example.workers.dev";
        // Xoay mã Quản trị trên cùng máy: giữ nguyên mọi thứ
        assert_eq!(
            plan_switch(Role::Admin, Some(u), Role::Admin, u, 3),
            Ok(SwitchPlan::Keep)
        );
        // Admin còn thay đổi chưa đẩy thì không cho sang Chỉ xem
        assert!(plan_switch(Role::Admin, Some(u), Role::Viewer, u, 1).is_err());
        assert_eq!(
            plan_switch(Role::Admin, Some(u), Role::Viewer, u, 0),
            Ok(SwitchPlan::WipePull)
        );
        // Máy mới
        assert_eq!(
            plan_switch(Role::Unconfigured, None, Role::Viewer, u, 0),
            Ok(SwitchPlan::WipePull)
        );
        assert_eq!(
            plan_switch(Role::Unconfigured, None, Role::Admin, u, 0),
            Ok(SwitchPlan::ResetPush)
        );
        // Chỉ xem lên Quản trị: bỏ bản sao (kể cả tick cục bộ) để không đẩy nó lên cloud
        assert_eq!(
            plan_switch(Role::Viewer, Some(u), Role::Admin, u, 0),
            Ok(SwitchPlan::WipePull)
        );
        assert_eq!(
            plan_switch(
                Role::Admin,
                Some("https://khac.workers.dev"),
                Role::Admin,
                u,
                0
            ),
            Ok(SwitchPlan::ResetPush)
        );
    }

    #[test]
    fn disconnected_admin_with_unpushed_work_cannot_become_viewer() {
        let url = "https://x.workers.dev";
        assert!(plan_switch(Role::Unconfigured, None, Role::Viewer, url, 3).is_err());
        // Máy mới tinh (không dữ liệu mẫu tính vào pending): vào thẳng Chỉ xem
        assert_eq!(
            plan_switch(Role::Unconfigured, None, Role::Viewer, url, 0),
            Ok(SwitchPlan::WipePull)
        );
    }

    #[test]
    fn legacy_config_without_role_is_provisional_admin() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(load(&db).role, Role::Unconfigured);
        db.kv_set("sync.url", "https://x.workers.dev").unwrap();
        db.kv_set("sync.secret", &"a".repeat(40)).unwrap();
        let a = load(&db);
        assert_eq!((a.role, a.revoked), (Role::Admin, false));
        db.kv_set(KV_ROLE, "viewer").unwrap();
        db.kv_set(KV_REVOKED, "1").unwrap();
        db.kv_set(KV_ALLOWED, r#"["u1"]"#).unwrap();
        let a = load(&db);
        assert_eq!(a.role, Role::Viewer);
        assert!(a.revoked);
        assert_eq!(a.allowed_server_ids, Some(vec!["u1".to_owned()]));
    }
}
