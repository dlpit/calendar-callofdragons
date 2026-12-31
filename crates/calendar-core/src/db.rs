use std::collections::HashMap;
use std::path::Path;

use rusqlite::{params, types::Type, Connection, OptionalExtension, Row};

use crate::model::*;
use crate::recurrence::{expand, MIN_INTERVAL_MIN};
use crate::{Error, Result};

/// Mỗi phần tử là một bước migrate; `PRAGMA user_version` = số bước đã chạy.
const MIGRATIONS: &[&str] = &[
    r#"
CREATE TABLE servers (
  id             INTEGER PRIMARY KEY,
  code           TEXT    NOT NULL,
  name           TEXT    NOT NULL,
  color          TEXT    NOT NULL,
  utc_offset_min INTEGER NOT NULL DEFAULT 0,
  sort_order     INTEGER NOT NULL DEFAULT 0,
  created_at     INTEGER NOT NULL
);
CREATE TABLE events (
  id             INTEGER PRIMARY KEY,
  server_id      INTEGER NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
  title          TEXT    NOT NULL,
  start_utc      INTEGER NOT NULL,
  duration_min   INTEGER NOT NULL DEFAULT 0,
  recurrence     TEXT,
  until_utc      INTEGER,
  remind_offsets TEXT    NOT NULL DEFAULT '[5]',
  sound          INTEGER NOT NULL DEFAULT 1,
  is_major       INTEGER NOT NULL DEFAULT 0,
  created_at     INTEGER NOT NULL,
  updated_at     INTEGER NOT NULL
);
CREATE INDEX idx_events_server ON events(server_id);
CREATE TABLE occurrence_state (
  event_id     INTEGER NOT NULL REFERENCES events(id) ON DELETE CASCADE,
  occ_utc      INTEGER NOT NULL,
  done_at      INTEGER,
  skipped      INTEGER NOT NULL DEFAULT 0,
  snooze_until INTEGER,
  PRIMARY KEY (event_id, occ_utc)
) WITHOUT ROWID;
CREATE TABLE notes (
  id         INTEGER PRIMARY KEY,
  server_id  INTEGER REFERENCES servers(id) ON DELETE CASCADE,
  event_id   INTEGER REFERENCES events(id)  ON DELETE CASCADE,
  body       TEXT    NOT NULL,
  updated_at INTEGER NOT NULL,
  CHECK (server_id IS NOT NULL OR event_id IS NOT NULL)
);
CREATE INDEX idx_notes_server ON notes(server_id);
CREATE UNIQUE INDEX idx_notes_event ON notes(event_id) WHERE event_id IS NOT NULL;
CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
"#,
    r#"
-- Giai đoạn 3: đánh dấu dòng thuộc dữ liệu mẫu để xóa riêng, không đụng dữ liệu người dùng.
-- Sửa một dòng mẫu thì nó thành của người dùng (demo = 0).
ALTER TABLE servers ADD COLUMN demo INTEGER NOT NULL DEFAULT 0;
ALTER TABLE events  ADD COLUMN demo INTEGER NOT NULL DEFAULT 0;
ALTER TABLE notes   ADD COLUMN demo INTEGER NOT NULL DEFAULT 0;
-- legacy-demo: DB từ Giai đoạn 2 chưa có cờ, nhận diện dữ liệu mẫu theo đúng nội dung đã nạp
UPDATE servers SET demo = 1 WHERE (code, name) IN
  (VALUES ('S1', '1286 Main'), ('S2', '1530 Farm'), ('S3', '1702 Alt'), ('S4', '2051 Mùa mới'));
UPDATE events SET demo = 1 WHERE server_id IN (SELECT id FROM servers WHERE demo = 1) AND title IN (
  'Reset ngày', 'Rally Behemoth', 'Giải đấu liên minh', 'Nhận quà đăng nhập', 'Gia hạn khiên',
  'Săn Behemoth cấp 4', 'Đổi ca farm', 'Hỗ trợ xây dựng', 'Tiếp viện thành chính', 'Họp liên minh',
  'Mở rương liên minh', 'Thử thông báo', 'Sự kiện Tiền tuyến', 'Chiến trường liên minh');
UPDATE notes SET demo = 1 WHERE body IN (
  'Mang kỵ binh, tập trung cổng Bắc. Ping nhóm Discord trước 10 phút.',
  'Hang Behemoth gần nhất: X 512, Y 803',
  'Farm gỗ ô 4, đổi ca lúc 22:00 giờ máy',
  'Mùa mới: giữ khiên tới khi lên thành 20');
"#,
    MIGRATION_SYNC,
];

/// UUID v4 sinh ngay trong SQLite, mỗi dòng một giá trị.
macro_rules! uuid_sql {
    () => {
        "(lower(hex(randomblob(4))) || '-' || lower(hex(randomblob(2))) || '-4' || substr(lower(hex(randomblob(2))), 2) || '-' || substr('89ab', 1 + (abs(random()) % 4), 1) || substr(lower(hex(randomblob(2))), 2) || '-' || lower(hex(randomblob(6))))"
    };
}
/// Giờ hiện tại dạng Unix ms, tính trong SQLite.
macro_rules! now_sql {
    () => {
        "CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)"
    };
}

/// Bản 0.3.0: đồng bộ nhiều máy qua Cloudflare Worker.
/// - `uuid` định danh dòng giữa các máy (id số vẫn là khóa nội bộ của từng máy).
/// - `dirty` = có thay đổi chưa đẩy lên cloud. Dòng mới mặc định dirty, nên dữ liệu cũ được đẩy hết ở lần đầu.
/// - Xóa trên máy này ghi `tombstones` (trigger chạy cả với xóa dây chuyền), để máy kia xóa theo và không hồi sinh.
/// - Dữ liệu mẫu (`demo = 1`) không bao giờ rời máy.
const MIGRATION_SYNC: &str = concat!(
    "ALTER TABLE servers ADD COLUMN uuid TEXT;
ALTER TABLE servers ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0;
ALTER TABLE servers ADD COLUMN notify_discord INTEGER NOT NULL DEFAULT 0;
ALTER TABLE servers ADD COLUMN discord_role_id TEXT;
ALTER TABLE servers ADD COLUMN dirty INTEGER NOT NULL DEFAULT 1;
ALTER TABLE events ADD COLUMN uuid TEXT;
ALTER TABLE events ADD COLUMN notify_telegram INTEGER NOT NULL DEFAULT 1;
ALTER TABLE events ADD COLUMN notify_discord INTEGER;
ALTER TABLE events ADD COLUMN dirty INTEGER NOT NULL DEFAULT 1;
ALTER TABLE notes ADD COLUMN uuid TEXT;
ALTER TABLE notes ADD COLUMN dirty INTEGER NOT NULL DEFAULT 1;
ALTER TABLE occurrence_state ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0;
ALTER TABLE occurrence_state ADD COLUMN dirty INTEGER NOT NULL DEFAULT 1;
UPDATE servers SET uuid = ", uuid_sql!(), ", updated_at = created_at;
UPDATE events SET uuid = ", uuid_sql!(), ";
UPDATE notes SET uuid = ", uuid_sql!(), ";
UPDATE occurrence_state SET updated_at = COALESCE(done_at, ", now_sql!(), ");
CREATE UNIQUE INDEX idx_servers_uuid ON servers (uuid);
CREATE UNIQUE INDEX idx_events_uuid ON events (uuid);
CREATE UNIQUE INDEX idx_notes_uuid ON notes (uuid);
CREATE TABLE tombstones (
  uuid       TEXT PRIMARY KEY,
  kind       TEXT    NOT NULL,
  deleted_at INTEGER NOT NULL,
  dirty      INTEGER NOT NULL DEFAULT 1
) WITHOUT ROWID;
CREATE TRIGGER servers_uuid AFTER INSERT ON servers WHEN NEW.uuid IS NULL
BEGIN UPDATE servers SET uuid = ", uuid_sql!(), " WHERE id = NEW.id; END;
CREATE TRIGGER events_uuid AFTER INSERT ON events WHEN NEW.uuid IS NULL
BEGIN UPDATE events SET uuid = ", uuid_sql!(), " WHERE id = NEW.id; END;
CREATE TRIGGER notes_uuid AFTER INSERT ON notes WHEN NEW.uuid IS NULL
BEGIN UPDATE notes SET uuid = ", uuid_sql!(), " WHERE id = NEW.id; END;
CREATE TRIGGER servers_tomb AFTER DELETE ON servers WHEN OLD.demo = 0
BEGIN INSERT OR REPLACE INTO tombstones (uuid, kind, deleted_at, dirty) VALUES (OLD.uuid, 'server', ", now_sql!(), ", 1); END;
CREATE TRIGGER events_tomb AFTER DELETE ON events WHEN OLD.demo = 0
BEGIN INSERT OR REPLACE INTO tombstones (uuid, kind, deleted_at, dirty) VALUES (OLD.uuid, 'event', ", now_sql!(), ", 1); END;
CREATE TRIGGER notes_tomb AFTER DELETE ON notes WHEN OLD.demo = 0
BEGIN INSERT OR REPLACE INTO tombstones (uuid, kind, deleted_at, dirty) VALUES (OLD.uuid, 'note', ", now_sql!(), ", 1); END;
"
);

/// Kết quả "Xóa toàn bộ dữ liệu mẫu".
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemoCleared {
    pub servers: usize,
    pub events: usize,
    /// Server mẫu được giữ lại vì đã có sự kiện hoặc ghi chú của người dùng.
    pub kept_servers: usize,
}

const EVENT_COLS: &str = "id, server_id, title, start_utc, duration_min, recurrence, until_utc, remind_offsets, sound, is_major,
     notify_telegram, notify_discord";
const KV_SETTINGS: &str = "settings";
/// Đánh dấu đã qua lần chạy đầu: xóa sạch dữ liệu thì lần mở sau không tự nạp lại mẫu.
const KV_SEEDED: &str = "seeded";

pub struct Db {
    pub(crate) conn: Connection,
    /// Máy Chỉ xem (0.5.0): tick xong / nhắc lại chỉ lưu trên máy này (dirty = 0), không bao giờ đẩy lên cloud.
    pub(crate) local_states: bool,
}

/// Lỗi parse JSON trong cột → lỗi rusqlite để dùng được trong `query_map`.
fn json_col<T: serde::de::DeserializeOwned>(r: &Row, idx: usize) -> rusqlite::Result<T> {
    let raw: String = r.get(idx)?;
    serde_json::from_str(&raw)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(idx, Type::Text, Box::new(e)))
}

fn row_to_event(r: &Row) -> rusqlite::Result<Event> {
    let recurrence: Option<String> = r.get(5)?;
    let recurrence = recurrence
        .map(|s| serde_json::from_str(&s))
        .transpose()
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(5, Type::Text, Box::new(e)))?;
    Ok(Event {
        id: r.get(0)?,
        server_id: r.get(1)?,
        title: r.get(2)?,
        start_utc: r.get(3)?,
        duration_min: r.get(4)?,
        recurrence,
        until_utc: r.get(6)?,
        remind_offsets: json_col(r, 7)?,
        sound: r.get(8)?,
        is_major: r.get(9)?,
        notify_telegram: r.get(10)?,
        notify_discord: r.get(11)?,
    })
}

fn invalid(msg: &str) -> Error {
    Error::Invalid(msg.to_owned())
}

/// Kiểm tra draft trước khi ghi; dùng chung cho tạo mới và sửa.
fn validate_draft(conn: &Connection, d: &EventDraft) -> Result<()> {
    let title = d.title.trim();
    if title.is_empty() || title.chars().count() > 120 {
        return Err(invalid("Tên sự kiện cần từ 1 đến 120 ký tự"));
    }
    if !(0..=7 * 24 * 60).contains(&d.duration_min) {
        return Err(invalid("Thời lượng tối đa 7 ngày"));
    }
    match &d.recurrence {
        Some(Recurrence::Daily { every }) if *every == 0 => {
            return Err(invalid("Chu kỳ ngày phải lớn hơn 0"))
        }
        Some(Recurrence::Weekly { days }) if days.is_empty() || days.iter().any(|d| *d > 6) => {
            return Err(invalid("Chọn ít nhất một thứ trong tuần"))
        }
        Some(Recurrence::Interval { every_min }) if *every_min < MIN_INTERVAL_MIN => {
            return Err(invalid("Chu kỳ tối thiểu 15 phút"))
        }
        _ => {}
    }
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM servers WHERE id = ?1)",
        [d.server_id],
        |r| r.get(0),
    )?;
    if !exists {
        return Err(invalid("Server không tồn tại"));
    }
    Ok(())
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    /// Chép DB của bản cũ (app tên "Mốc", ≤ 0.3.0) sang `dst` bằng `VACUUM INTO`: đọc cả phần còn nằm
    /// trong `-wal`, ra một file gọn, giữ nguyên `user_version` và mọi bảng (sự kiện, ghi chú, cấu hình
    /// đồng bộ). Ghi ra file tạm rồi mới đổi tên, nên lỡ tắt máy giữa chừng cũng không để lại DB dở.
    pub fn copy_legacy(src: &Path, dst: &Path) -> Result<()> {
        let tmp = dst.with_extension("db.migrating");
        let _ = std::fs::remove_file(&tmp);
        {
            let conn =
                Connection::open_with_flags(src, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?;
            conn.execute("VACUUM INTO ?1", [tmp.to_string_lossy()])?;
        }
        std::fs::rename(&tmp, dst)
            .map_err(|e| Error::Invalid(format!("không đổi tên được {}: {e}", tmp.display())))
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        // WAL: ghi nhanh, đọc không chặn ghi; NORMAL đủ an toàn cho dữ liệu cá nhân
        conn.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;",
        )?;
        let mut db = Self {
            conn,
            local_states: false,
        };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&mut self) -> Result<()> {
        let current: usize =
            self.conn
                .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self
            .conn
            .query_row("SELECT NOT EXISTS(SELECT 1 FROM servers)", [], |r| r.get(0))?)
    }

    // ---------- Server ----------

    pub fn list_servers(&self) -> Result<Vec<Server>> {
        let mut st = self.conn.prepare(
            "SELECT id, code, name, color, utc_offset_min, sort_order, notify_discord, discord_role_id
             FROM servers ORDER BY sort_order, id",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Server {
                id: r.get(0)?,
                code: r.get(1)?,
                name: r.get(2)?,
                color: r.get(3)?,
                utc_offset_min: r.get(4)?,
                sort_order: r.get(5)?,
                notify_discord: r.get(6)?,
                discord_role_id: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn server_offsets(&self) -> Result<HashMap<i64, i32>> {
        Ok(self
            .list_servers()?
            .into_iter()
            .map(|s| (s.id, s.utc_offset_min))
            .collect())
    }

    pub fn save_server(&self, input: ServerInput, now: Ms) -> Result<Server> {
        let code = input.code.trim().to_uppercase();
        let name = input.name.trim();
        if code.is_empty() || code.chars().count() > 4 {
            return Err(invalid("Mã server cần 1 đến 4 ký tự"));
        }
        if name.is_empty() || name.chars().count() > 40 {
            return Err(invalid("Tên server cần 1 đến 40 ký tự"));
        }
        if !SERVER_COLORS.contains(&input.color.as_str()) {
            return Err(invalid("Màu server không hợp lệ"));
        }
        // 0.6.0: mọi server giờ UTC+0 của game, cột cũ giữ lại cho tương thích nhưng luôn ghi 0
        let offset = 0;
        // Chỉ giữ role id dạng số (snowflake của Discord), bỏ trống thì không tag
        let role = input
            .discord_role_id
            .as_deref()
            .map(|r| {
                r.trim()
                    .trim_start_matches("<@&")
                    .trim_end_matches('>')
                    .to_owned()
            })
            .filter(|r| !r.is_empty());
        if role
            .as_deref()
            .is_some_and(|r| !(5..=25).contains(&r.len()) || !r.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(invalid(
                "Role Discord phải là dãy số (chuột phải vào role > Copy Role ID)",
            ));
        }
        let id = match input.id {
            Some(id) => {
                let n = self.conn.execute(
                    "UPDATE servers SET code = ?1, name = ?2, color = ?3, utc_offset_min = ?4, notify_discord = ?5,
                                        discord_role_id = ?6, updated_at = ?7, dirty = 1, demo = 0
                     WHERE id = ?8",
                    params![code, name, input.color, offset, input.notify_discord, role, now, id],
                )?;
                if n == 0 {
                    return Err(invalid("Server không tồn tại"));
                }
                id
            }
            None => {
                self.conn.execute(
                    "INSERT INTO servers (code, name, color, utc_offset_min, notify_discord, discord_role_id, sort_order,
                                          created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, (SELECT COALESCE(MAX(sort_order), 0) + 1 FROM servers), ?7, ?7)",
                    params![code, name, input.color, offset, input.notify_discord, role, now],
                )?;
                self.conn.last_insert_rowid()
            }
        };
        self.list_servers()?
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| invalid("Server không tồn tại"))
    }

    /// Xóa server kéo theo sự kiện, trạng thái và ghi chú của nó (ON DELETE CASCADE).
    pub fn delete_server(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM servers WHERE id = ?1", [id])?;
        Ok(())
    }

    // ---------- Sự kiện ----------

    pub fn list_events(&self) -> Result<Vec<Event>> {
        let mut st = self
            .conn
            .prepare(&format!("SELECT {EVENT_COLS} FROM events ORDER BY id"))?;
        let rows = st.query_map([], row_to_event)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_event(&self, id: i64) -> Result<Event> {
        self.conn
            .query_row(
                &format!("SELECT {EVENT_COLS} FROM events WHERE id = ?1"),
                [id],
                row_to_event,
            )
            .optional()?
            .ok_or_else(|| invalid("Sự kiện không tồn tại"))
    }

    /// Tạo cùng lúc cho nhiều server trong một transaction: lỗi một cái thì không cái nào được ghi.
    pub fn create_events(&mut self, drafts: &[EventDraft], now: Ms) -> Result<Vec<i64>> {
        if drafts.is_empty() {
            return Err(invalid("Chọn ít nhất một server"));
        }
        let tx = self.conn.transaction()?;
        let mut ids = Vec::with_capacity(drafts.len());
        for d in drafts {
            // Luật 0.6.0: nhắc trước 5 phút, chuông và kênh ngoài theo Cài đặt chung
            let d = &d.normalized();
            validate_draft(&tx, d)?;
            tx.execute(
                "INSERT INTO events (server_id, title, start_utc, duration_min, recurrence, until_utc,
                                     remind_offsets, sound, is_major, notify_telegram, notify_discord, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?11, ?12, ?10, ?10)",
                params![
                    d.server_id,
                    d.title.trim(),
                    d.start_utc,
                    d.duration_min,
                    d.recurrence.as_ref().map(serde_json::to_string).transpose()?,
                    d.until_utc,
                    serde_json::to_string(&normalize_offsets(&d.remind_offsets))?,
                    d.sound,
                    d.is_major,
                    now,
                    d.notify_telegram,
                    d.notify_discord
                ],
            )?;
            ids.push(tx.last_insert_rowid());
        }
        tx.commit()?;
        Ok(ids)
    }

    pub fn update_event(&self, id: i64, d: &EventDraft, now: Ms) -> Result<()> {
        let d = &d.normalized();
        validate_draft(&self.conn, d)?;
        let n = self.conn.execute(
            "UPDATE events SET server_id = ?1, title = ?2, start_utc = ?3, duration_min = ?4, recurrence = ?5,
                               until_utc = ?6, remind_offsets = ?7, sound = ?8, is_major = ?9, updated_at = ?10,
                               notify_telegram = ?12, notify_discord = ?13, dirty = 1, demo = 0
             WHERE id = ?11",
            params![
                d.server_id,
                d.title.trim(),
                d.start_utc,
                d.duration_min,
                d.recurrence.as_ref().map(serde_json::to_string).transpose()?,
                d.until_utc,
                serde_json::to_string(&normalize_offsets(&d.remind_offsets))?,
                d.sound,
                d.is_major,
                now,
                id,
                d.notify_telegram,
                d.notify_discord
            ],
        )?;
        if n == 0 {
            return Err(invalid("Sự kiện không tồn tại"));
        }
        Ok(())
    }

    pub fn delete_event(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM events WHERE id = ?1", [id])?;
        Ok(())
    }

    // ---------- Trạng thái từng lần lặp ----------

    pub fn states(&self) -> Result<HashMap<(i64, Ms), OccState>> {
        let mut st = self.conn.prepare(
            "SELECT event_id, occ_utc, done_at, skipped, snooze_until FROM occurrence_state",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                (r.get(0)?, r.get(1)?),
                OccState {
                    done_at: r.get(2)?,
                    skipped: r.get(3)?,
                    snooze_until: r.get(4)?,
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Tick/hoãn trên máy Chỉ xem chỉ lưu cục bộ (xem `local_states`).
    pub fn set_local_states(&mut self, on: bool) {
        self.local_states = on;
    }

    fn state_dirty(&self) -> i64 {
        i64::from(!self.local_states)
    }

    /// Tick hoàn thành cũng hủy snooze đang chờ của lần đó.
    pub fn set_done(&self, event_id: i64, occ_utc: Ms, done: bool, now: Ms) -> Result<()> {
        self.conn.execute(
            "INSERT INTO occurrence_state (event_id, occ_utc, done_at, updated_at, dirty) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (event_id, occ_utc) DO UPDATE SET
               done_at = excluded.done_at,
               snooze_until = CASE WHEN excluded.done_at IS NULL THEN snooze_until ELSE NULL END,
               updated_at = excluded.updated_at, dirty = excluded.dirty",
            params![event_id, occ_utc, done.then_some(now), now, self.state_dirty()],
        )?;
        Ok(())
    }

    pub fn set_snooze(&self, event_id: i64, occ_utc: Ms, until: Option<Ms>) -> Result<()> {
        self.conn.execute(
            concat!(
                "INSERT INTO occurrence_state (event_id, occ_utc, snooze_until, updated_at, dirty) VALUES (?1, ?2, ?3, ",
                now_sql!(),
                ", ?4) ON CONFLICT (event_id, occ_utc) DO UPDATE SET snooze_until = excluded.snooze_until,
                 updated_at = excluded.updated_at, dirty = excluded.dirty"
            ),
            params![event_id, occ_utc, until, self.state_dirty()],
        )?;
        Ok(())
    }

    /// Xóa toàn bộ lịch trên máy (server, sự kiện, ghi chú, trạng thái, dấu xóa, con trỏ đồng bộ) để kéo
    /// lại bản sạch từ cloud khi đổi vai trò. Cài đặt cục bộ (âm thanh, giao diện, widget) giữ nguyên.
    pub fn wipe_calendar(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        for sql in [
            "DELETE FROM occurrence_state",
            "DELETE FROM notes",
            "DELETE FROM events",
            "DELETE FROM servers",
            // Trigger vừa ghi dấu xóa cho mọi dòng trên: bỏ hết, đây không phải lệnh xóa để gửi lên cloud
            "DELETE FROM tombstones",
            "DELETE FROM kv WHERE key = 'sync.cursor'",
        ] {
            tx.execute(sql, [])?;
        }
        tx.commit()?;
        Ok(())
    }

    // ---------- Ghi chú ----------

    /// Ghi chú nhanh theo server (không gắn sự kiện).
    pub fn list_notes(&self) -> Result<Vec<Note>> {
        let mut st = self.conn.prepare(
            "SELECT id, server_id, event_id, body, updated_at FROM notes WHERE event_id IS NULL ORDER BY server_id, id",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Note {
                id: r.get(0)?,
                server_id: r.get(1)?,
                event_id: r.get(2)?,
                body: r.get(3)?,
                updated_at: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Nội dung rỗng = xóa ghi chú. Trả về `None` khi đã xóa.
    pub fn save_note(&self, input: NoteInput, now: Ms) -> Result<Option<Note>> {
        let body = input.body.trim();
        match (input.id, body.is_empty()) {
            (Some(id), true) => {
                self.delete_note(id)?;
                return Ok(None);
            }
            (None, true) => return Ok(None),
            (Some(id), false) => {
                self.conn.execute(
                    "UPDATE notes SET body = ?1, updated_at = ?2, dirty = 1, demo = 0 WHERE id = ?3 AND event_id IS NULL",
                    params![body, now, id],
                )?;
            }
            (None, false) => {
                let server_id = input
                    .server_id
                    .ok_or_else(|| invalid("Ghi chú cần gắn với một server"))?;
                self.conn.execute(
                    "INSERT INTO notes (server_id, body, updated_at) VALUES (?1, ?2, ?3)",
                    params![server_id, body, now],
                )?;
            }
        }
        let id = input.id.unwrap_or_else(|| self.conn.last_insert_rowid());
        Ok(self.list_notes()?.into_iter().find(|n| n.id == id))
    }

    pub fn delete_note(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM notes WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn event_notes(&self) -> Result<HashMap<i64, String>> {
        let mut st = self
            .conn
            .prepare("SELECT event_id, body FROM notes WHERE event_id IS NOT NULL")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Một ghi chú cho mỗi sự kiện, dùng chung cho mọi lần lặp.
    pub fn set_event_note(&self, event_id: i64, body: &str, now: Ms) -> Result<()> {
        let body = body.trim();
        if body.is_empty() {
            self.conn
                .execute("DELETE FROM notes WHERE event_id = ?1", [event_id])?;
            return Ok(());
        }
        let n = self.conn.execute(
            "UPDATE notes SET body = ?1, updated_at = ?2, dirty = 1, demo = 0 WHERE event_id = ?3",
            params![body, now, event_id],
        )?;
        if n == 0 {
            self.conn.execute(
                "INSERT INTO notes (event_id, body, updated_at) VALUES (?1, ?2, ?3)",
                params![event_id, body, now],
            )?;
        }
        Ok(())
    }

    // ---------- Cài đặt ----------

    pub fn kv_get(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn kv_set(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO kv (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// JSON hỏng hoặc thiếu field đều rơi về default thay vì làm app không mở được.
    pub fn load_settings(&self) -> Result<Settings> {
        Ok(self
            .kv_get(KV_SETTINGS)?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default())
    }

    pub fn save_settings(&self, s: Settings) -> Result<Settings> {
        let s = s.normalized();
        self.kv_set(KV_SETTINGS, &serde_json::to_string(&s)?)?;
        Ok(s)
    }

    // ---------- Truy vấn lịch ----------

    /// Mọi lần lặp chạm vào [from, to) của mọi server, kèm trạng thái tick và ghi chú.
    pub fn occurrences(&self, from: Ms, to: Ms) -> Result<Vec<Occurrence>> {
        if to <= from || to - from > 62 * DAY {
            return Err(invalid("Khoảng thời gian không hợp lệ"));
        }
        let states = self.states()?;
        let notes = self.event_notes()?;
        let mut out = Vec::new();
        for ev in self.list_events()? {
            // 0.6.0: mọi server giờ UTC+0 (thứ trong tuần theo giờ UTC)
            for at in expand(&ev, 0, from, to) {
                let st = states.get(&(ev.id, at));
                out.push(Occurrence {
                    event_id: ev.id,
                    server_id: ev.server_id,
                    title: ev.title.clone(),
                    at_utc: at,
                    end_utc: at + ev.duration_ms(),
                    is_major: ev.is_major,
                    recurring: ev.recurrence.is_some(),
                    remind_offsets: crate::model::lead(),
                    done: st.is_some_and(|s| s.done_at.is_some()),
                    snooze_until: st.and_then(|s| s.snooze_until),
                    note: notes.get(&ev.id).cloned(),
                });
            }
        }
        out.sort_by_key(|o| (o.at_utc, o.server_id, o.event_id));
        Ok(out)
    }

    /// Nạp dữ liệu mẫu đúng một lần trong đời của file DB. Trả về `true` nếu vừa nạp.
    pub fn seed_on_first_run(&mut self, now: Ms) -> Result<bool> {
        if self.kv_get(KV_SEEDED)?.is_some() {
            return Ok(false);
        }
        // DB cũ từ trước khi có cờ này mà đã có dữ liệu thì không đụng vào
        let fresh = self.is_empty()?;
        if fresh {
            crate::seed::seed(self, now)?;
        }
        self.kv_set(KV_SEEDED, "1")?;
        Ok(fresh)
    }

    /// Bỏ trạng thái tick/snooze của các lần lặp trước `before`; trả về số dòng đã xóa.
    pub fn prune_states(&self, before: Ms) -> Result<usize> {
        Ok(self
            .conn
            .execute("DELETE FROM occurrence_state WHERE occ_utc < ?1", [before])?)
    }

    /// Đánh dấu các dòng vừa nạp từ `seed` là dữ liệu mẫu.
    pub(crate) fn mark_demo(&self, server_ids: &[i64], event_ids: &[i64]) -> Result<()> {
        let list = |ids: &[i64]| ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let (s, e) = (list(server_ids), list(event_ids));
        self.conn.execute_batch(&format!(
            "UPDATE servers SET demo = 1 WHERE id IN ({s});
             UPDATE events  SET demo = 1 WHERE id IN ({e});
             UPDATE notes   SET demo = 1 WHERE server_id IN ({s}) OR event_id IN ({e});"
        ))?;
        Ok(())
    }

    /// Server mẫu chưa bị xóa, tìm theo mã + tên: nạp lại mẫu thì dùng lại thay vì tạo bản trùng.
    pub(crate) fn find_demo_server(&self, code: &str, name: &str) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM servers WHERE demo = 1 AND code = ?1 AND name = ?2",
                [code, name],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Xóa mọi dòng thuộc dữ liệu mẫu. Server mẫu đã có sự kiện/ghi chú của người dùng thì giữ lại.
    /// Từ đó về sau app không tự nạp mẫu nữa.
    pub fn clear_demo(&mut self) -> Result<DemoCleared> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM notes WHERE demo = 1", [])?;
        let events = tx.execute("DELETE FROM events WHERE demo = 1", [])?;
        let servers = tx.execute(
            "DELETE FROM servers WHERE demo = 1
               AND NOT EXISTS (SELECT 1 FROM events e WHERE e.server_id = servers.id)
               AND NOT EXISTS (SELECT 1 FROM notes n WHERE n.server_id = servers.id)",
            [],
        )?;
        let kept_servers = tx.query_row("SELECT COUNT(*) FROM servers WHERE demo = 1", [], |r| {
            r.get::<_, i64>(0)
        })? as usize;
        tx.execute(
            "INSERT INTO kv (key, value) VALUES (?1, '1') ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [KV_SEEDED],
        )?;
        tx.commit()?;
        Ok(DemoCleared {
            servers,
            events,
            kept_servers,
        })
    }

    /// Bỏ dữ liệu mẫu cũ rồi nạp bản mới (theo giờ hiện tại). Dữ liệu của người dùng giữ nguyên.
    pub fn reset_demo(&mut self, now: Ms) -> Result<()> {
        self.clear_demo()?;
        crate::seed::seed(self, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const D0: Ms = 1_798_588_800_000;

    fn db_with_server() -> (Db, i64) {
        let db = Db::open_in_memory().unwrap();
        let s = db
            .save_server(
                ServerInput {
                    id: None,
                    code: "s1".into(),
                    name: "1286 Main".into(),
                    color: "s1".into(),
                    utc_offset_min: 0,
                    ..Default::default()
                },
                D0,
            )
            .unwrap();
        (db, s.id)
    }

    fn draft(server_id: i64, title: &str) -> EventDraft {
        EventDraft {
            server_id,
            title: title.into(),
            start_utc: D0 + HOUR,
            duration_min: 30,
            recurrence: Some(Recurrence::Daily { every: 1 }),
            until_utc: None,
            remind_offsets: vec![5, 15, 5],
            sound: true,
            is_major: false,
            notify_telegram: true,
            notify_discord: None,
        }
    }

    #[test]
    fn server_code_is_uppercased_and_validated() {
        let (db, id) = db_with_server();
        assert_eq!(db.list_servers().unwrap()[0].code, "S1");
        let bad = ServerInput {
            id: Some(id),
            code: "TOOLONG".into(),
            name: "x".into(),
            color: "s1".into(),
            utc_offset_min: 0,
            ..Default::default()
        };
        assert!(db.save_server(bad, D0).is_err());
    }

    #[test]
    fn multi_server_create_is_atomic() {
        let (mut db, id) = db_with_server();
        // Server thứ hai không tồn tại: cả lô bị hủy
        assert!(db
            .create_events(&[draft(id, "A"), draft(999, "B")], D0)
            .is_err());
        assert!(db.list_events().unwrap().is_empty());
        let ids = db
            .create_events(&[draft(id, "A"), draft(id, "B")], D0)
            .unwrap();
        assert_eq!(ids.len(), 2);
        // Luật 0.6.0: mọi sự kiện lưu thành nhắc trước 5 phút, thời lượng giữ nguyên
        let e = db.get_event(ids[0]).unwrap();
        assert_eq!((e.remind_offsets, e.duration_min), (vec![5], 30));
    }

    #[test]
    fn done_is_per_occurrence_and_clears_snooze() {
        let (mut db, id) = db_with_server();
        let eid = db.create_events(&[draft(id, "A")], D0).unwrap()[0];
        db.set_snooze(eid, D0 + HOUR, Some(D0 + HOUR + 5 * MINUTE))
            .unwrap();
        db.set_done(eid, D0 + HOUR, true, D0).unwrap();
        let occ = db.occurrences(D0, D0 + 2 * DAY).unwrap();
        assert_eq!(
            occ.iter().map(|o| o.done).collect::<Vec<_>>(),
            vec![true, false]
        );
        assert_eq!(occ[0].snooze_until, None);
        assert_eq!(occ[0].end_utc - occ[0].at_utc, 30 * MINUTE);
    }

    #[test]
    fn notes_roundtrip_and_empty_deletes() {
        let (mut db, id) = db_with_server();
        let n = db
            .save_note(
                NoteInput {
                    id: None,
                    server_id: Some(id),
                    body: " Tọa độ X 512 ".into(),
                },
                D0,
            )
            .unwrap()
            .unwrap();
        assert_eq!(n.body, "Tọa độ X 512");
        assert!(db
            .save_note(
                NoteInput {
                    id: Some(n.id),
                    server_id: None,
                    body: "  ".into()
                },
                D0
            )
            .unwrap()
            .is_none());
        assert!(db.list_notes().unwrap().is_empty());

        let eid = db.create_events(&[draft(id, "A")], D0).unwrap()[0];
        db.set_event_note(eid, "Mang kỵ binh", D0).unwrap();
        db.set_event_note(eid, "Mang bộ binh", D0).unwrap();
        assert_eq!(
            db.event_notes().unwrap().get(&eid).map(String::as_str),
            Some("Mang bộ binh")
        );
        // Ghi chú sự kiện không lẫn vào danh sách ghi chú server
        assert!(db.list_notes().unwrap().is_empty());
    }

    #[test]
    fn settings_default_and_clamp() {
        let (db, _) = db_with_server();
        assert_eq!(db.load_settings().unwrap(), Settings::default());
        let s = db
            .save_settings(Settings {
                sound_volume: 3.0,
                widget_opacity: 0.1,
                ..Default::default()
            })
            .unwrap();
        assert_eq!((s.sound_volume, s.widget_opacity), (1.0, 0.6));
    }

    #[test]
    fn deleting_server_cascades() {
        let (mut db, id) = db_with_server();
        db.create_events(&[draft(id, "A")], D0).unwrap();
        db.delete_server(id).unwrap();
        assert!(db.list_events().unwrap().is_empty());
    }

    #[test]
    fn copy_legacy_keeps_wal_data_and_version() {
        let dir = std::env::temp_dir().join(format!("cc-legacy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = dir.join("moc.db");
        let new = dir.join("calendar-callofdragons.db");
        // Giữ kết nối mở để dữ liệu còn nằm trong -wal, như lúc bản cũ vừa bị tắt ngang
        let db = Db::open(&old).unwrap();
        db.conn
            .execute_batch("PRAGMA wal_autocheckpoint = 0;")
            .unwrap();
        let id = db
            .save_server(
                ServerInput {
                    code: "VIE".into(),
                    name: "991".into(),
                    color: "s2".into(),
                    ..Default::default()
                },
                0,
            )
            .unwrap()
            .id;
        db.kv_set("sync.url", "https://moc-cloud.example.workers.dev")
            .unwrap();
        assert!(dir.join("moc.db-wal").exists());

        Db::copy_legacy(&old, &new).unwrap();
        drop(db);
        let copied = Db::open(&new).unwrap();
        let servers = copied.list_servers().unwrap();
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].id, id);
        assert_eq!(
            copied.kv_get("sync.url").unwrap().as_deref(),
            Some("https://moc-cloud.example.workers.dev")
        );
        let version: i64 = copied
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version as usize, MIGRATIONS.len());
        assert!(!dir.join("calendar-callofdragons.db.migrating").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upgrade_from_v2_keeps_data_and_prepares_sync() {
        // DB của bản 0.2.0: dừng ở user_version 2, có dữ liệu người dùng
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        for (i, sql) in MIGRATIONS.iter().take(2).enumerate() {
            conn.execute_batch(sql).unwrap();
            conn.execute_batch(&format!("PRAGMA user_version = {}", i + 1))
                .unwrap();
        }
        conn.execute_batch(
            "INSERT INTO servers (code, name, color, utc_offset_min, sort_order, created_at) VALUES ('VIE', '991', 's2', 0, 1, 111);
             INSERT INTO events (server_id, title, start_utc, duration_min, remind_offsets, sound, is_major, created_at, updated_at)
               VALUES (1, 'Hạn báo danh Pren', 1798675200000, 0, '[1440,60]', 1, 1, 222, 333);
             INSERT INTO notes (event_id, body, updated_at) VALUES (1, 'Báo danh sớm', 444);
             INSERT INTO occurrence_state (event_id, occ_utc, done_at) VALUES (1, 1798675200000, 555);",
        )
        .unwrap();
        let db = Db::init(conn).unwrap();
        let ev = db.list_events().unwrap();
        assert_eq!(ev[0].title, "Hạn báo danh Pren");
        assert!(
            ev[0].notify_telegram && ev[0].notify_discord.is_none(),
            "Telegram bật, Discord theo server"
        );
        let s = &db.list_servers().unwrap()[0];
        assert!(!s.notify_discord && s.discord_role_id.is_none());
        let (uuid, updated): (String, i64) = db
            .conn
            .query_row("SELECT uuid, updated_at FROM servers", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(uuid.len(), 36);
        assert_eq!(&uuid[14..15], "4", "UUID v4");
        assert_eq!(updated, 111);
        let distinct: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(DISTINCT uuid) FROM (SELECT uuid FROM servers UNION ALL SELECT uuid FROM events UNION ALL SELECT uuid FROM notes)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(distinct, 3);
        assert_eq!(
            db.pending_count().unwrap(),
            4,
            "toàn bộ dữ liệu cũ chờ đẩy lên cloud lần đầu"
        );
    }

    #[test]
    fn clear_demo_keeps_user_data_and_never_reseeds() {
        let mut db = Db::open_in_memory().unwrap();
        assert!(db.seed_on_first_run(D0).unwrap());
        let servers = db.list_servers().unwrap();
        // Người dùng thêm server riêng, thêm việc vào một server mẫu, và sửa tên một server mẫu khác
        let mine = db
            .save_server(
                ServerInput {
                    id: None,
                    code: "K9".into(),
                    name: "Của tôi".into(),
                    color: "s5".into(),
                    utc_offset_min: 0,
                    ..Default::default()
                },
                D0,
            )
            .unwrap();
        db.create_events(
            &[
                draft(mine.id, "Việc riêng"),
                draft(servers[0].id, "Việc của tôi"),
            ],
            D0,
        )
        .unwrap();
        let s2 = &servers[1];
        db.save_server(
            ServerInput {
                id: Some(s2.id),
                code: s2.code.clone(),
                name: "Farm thật".into(),
                color: s2.color.clone(),
                utc_offset_min: 0,
                ..Default::default()
            },
            D0,
        )
        .unwrap();

        let r = db.clear_demo().unwrap();
        assert_eq!(
            r,
            DemoCleared {
                servers: 2,
                events: 15,
                kept_servers: 1
            }
        );
        let left: Vec<_> = db
            .list_servers()
            .unwrap()
            .into_iter()
            .map(|s| s.name)
            .collect();
        assert_eq!(left, ["1286 Main", "Farm thật", "Của tôi"]);
        assert_eq!(db.list_events().unwrap().len(), 2);
        assert!(db.list_notes().unwrap().is_empty());

        // Mở lại app: không tự nạp mẫu
        assert!(!db.seed_on_first_run(D0).unwrap());
        // Nạp lại mẫu: dùng lại server mẫu còn giữ, không tạo bản trùng, việc của người dùng còn nguyên
        db.reset_demo(D0).unwrap();
        assert_eq!(db.list_servers().unwrap().len(), 6);
        assert_eq!(db.list_events().unwrap().len(), 17);
    }

    #[test]
    fn legacy_db_detects_seed_rows() {
        let mut db = Db::open_in_memory().unwrap();
        crate::seed::seed(&mut db, D0).unwrap();
        // Giả lập DB Giai đoạn 2: chưa có cờ, rồi chạy phần nhận diện của migration 2
        db.conn.execute_batch("UPDATE servers SET demo = 0; UPDATE events SET demo = 0; UPDATE notes SET demo = 0;").unwrap();
        let legacy = MIGRATIONS[1]
            .split_once("-- legacy-demo:")
            .unwrap()
            .1
            .split_once('\n')
            .unwrap()
            .1;
        db.conn.execute_batch(legacy).unwrap();
        let r = db.clear_demo().unwrap();
        assert_eq!(
            r,
            DemoCleared {
                servers: 4,
                events: 15,
                kept_servers: 0
            }
        );
        assert!(db.is_empty().unwrap());
        assert!(db.list_notes().unwrap().is_empty());
    }

    #[test]
    fn prune_drops_old_states() {
        let mut db = Db::open_in_memory().unwrap();
        crate::seed::seed(&mut db, D0).unwrap();
        assert!(!db.states().unwrap().is_empty());
        assert!(db.prune_states(D0 + 30 * DAY).unwrap() > 0);
        assert!(db.states().unwrap().is_empty());
    }

    #[test]
    fn seed_produces_demo_states() {
        let mut db = Db::open_in_memory().unwrap();
        crate::seed::seed(&mut db, D0 + 10 * HOUR).unwrap();
        assert_eq!(db.list_servers().unwrap().len(), 4);
        let now = D0 + 10 * HOUR;
        let occ = db.occurrences(now - DAY / 2, now + DAY).unwrap();
        // Có ít nhất một sự kiện đang diễn ra và một sự kiện sắp nhắc
        assert!(occ.iter().any(|o| o.at_utc <= now && o.end_utc > now));
        assert!(occ
            .iter()
            .any(|o| o.at_utc > now && o.at_utc - now <= 10 * MINUTE));
    }
}
