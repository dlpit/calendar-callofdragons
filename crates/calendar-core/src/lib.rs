//! Calendar Callofdragons core: mọi thứ không cần cửa sổ. Tauri app chỉ là lớp vỏ gọi vào đây.

pub mod db;
pub mod import;
pub mod model;
pub mod recurrence;
pub mod reminders;
pub mod seed;
pub mod sync;

pub use db::{Db, DemoCleared};
pub use model::*;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("SQLite: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Giờ hệ thống dạng Unix ms. Gom về một chỗ để test dễ thay thế.
pub fn now_ms() -> Ms {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as Ms)
        .unwrap_or(0)
}
