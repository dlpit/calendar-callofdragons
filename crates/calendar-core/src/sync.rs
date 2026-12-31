//! Đồng bộ với cloud: gom thay đổi chưa đẩy (cột `dirty` + bảng `tombstones`), áp thay đổi kéo về.
//! Máy Chỉ xem (0.5.0) chỉ kéo: Worker bỏ các trường thông báo cá nhân nên chúng có giá trị mặc định ở đây.
//!
//! Quy tắc giống hệt Worker: bản có `updated_at` lớn hơn thắng; đã xóa thì không hồi sinh.
//! HTTP nằm ở app (src-tauri/src/sync.rs); ở đây chỉ có SQLite nên test được bằng hai DB trong bộ nhớ.

use std::collections::HashSet;

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::model::*;
use crate::{Db, Result};

const KV_CURSOR: &str = "sync.cursor";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerRow {
    pub uuid: String,
    pub code: String,
    pub name: String,
    pub color: String,
    pub utc_offset_min: i32,
    #[serde(default)]
    pub sort_order: i32,
    #[serde(default)]
    pub notify_discord: bool,
    #[serde(default)]
    pub discord_role_id: Option<String>,
    pub updated_at: Ms,
    pub deleted_at: Option<Ms>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventRow {
    pub uuid: String,
    /// Rỗng ở dòng xóa khi server cha đã bị xóa trước.
    pub server_uuid: String,
    pub title: String,
    pub start_utc: Ms,
    pub duration_min: i32,
    pub recurrence: Option<Recurrence>,
    pub until_utc: Option<Ms>,
    pub remind_offsets: Vec<i32>,
    pub sound: bool,
    pub is_major: bool,
    #[serde(default = "yes")]
    pub notify_telegram: bool,
    #[serde(default)]
    pub notify_discord: Option<bool>,
    pub updated_at: Ms,
    pub deleted_at: Option<Ms>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateRow {
    pub event_uuid: String,
    pub occ_utc: Ms,
    pub done_at: Option<Ms>,
    pub skipped: bool,
    pub snooze_until: Option<Ms>,
    pub updated_at: Ms,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteRow {
    pub uuid: String,
    pub server_uuid: Option<String>,
    pub event_uuid: Option<String>,
    pub body: String,
    pub updated_at: Ms,
    pub deleted_at: Option<Ms>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Changes {
    #[serde(default)]
    pub servers: Vec<ServerRow>,
    #[serde(default)]
    pub events: Vec<EventRow>,
    #[serde(default)]
    pub states: Vec<StateRow>,
    #[serde(default)]
    pub notes: Vec<NoteRow>,
}

impl Changes {
    pub fn len(&self) -> usize {
        self.servers.len() + self.events.len() + self.states.len() + self.notes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Kết quả một lần áp thay đổi kéo về.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Applied {
    /// Số dòng thật sự làm đổi dữ liệu máy này (để biết có cần vẽ lại UI không).
    pub changed: usize,
    /// Dòng bỏ qua vì thiếu cha (server/sự kiện chưa có hoặc đã xóa).
    pub orphaned: usize,
}

impl Db {
    pub fn sync_cursor(&self) -> Result<i64> {
        Ok(self
            .kv_get(KV_CURSOR)?
            .and_then(|v| v.parse().ok())
            .unwrap_or(0))
    }

    pub fn set_sync_cursor(&self, rev: i64) -> Result<()> {
        self.kv_set(KV_CURSOR, &rev.to_string())
    }

    /// Bỏ con trỏ để lần sau kéo lại toàn bộ (khi đổi sang cloud khác).
    pub fn reset_sync(&self) -> Result<()> {
        self.conn
            .execute("DELETE FROM kv WHERE key = ?1", [KV_CURSOR])?;
        for t in ["servers", "events", "notes"] {
            self.conn
                .execute(&format!("UPDATE {t} SET dirty = 1 WHERE demo = 0"), [])?;
        }
        self.conn
            .execute("UPDATE occurrence_state SET dirty = 1", [])?;
        self.conn.execute("UPDATE tombstones SET dirty = 1", [])?;
        Ok(())
    }

    /// uuid của các server theo id trên máy (để tạo mã Chỉ xem cho đúng server). Id lạ thì lỗi.
    pub fn server_uuids(&self, ids: &[i64]) -> Result<Vec<String>> {
        ids.iter()
            .map(|id| {
                self.conn
                    .query_row("SELECT uuid FROM servers WHERE id = ?1", [id], |r| r.get(0))
                    .optional()?
                    .ok_or_else(|| crate::Error::Invalid(format!("Không có server #{id}")))
            })
            .collect()
    }

    /// uuid → "MÃ tên" của mọi server trên máy (hiện danh sách mã Chỉ xem).
    pub fn server_labels_by_uuid(&self) -> Result<std::collections::HashMap<String, String>> {
        let mut st = self.conn.prepare("SELECT uuid, code, name FROM servers")?;
        let rows = st.query_map([], |r| {
            let code: String = r.get(1)?;
            let name: String = r.get(2)?;
            Ok((
                r.get::<_, String>(0)?,
                if name == code {
                    code
                } else {
                    format!("{code} {name}")
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Số thay đổi đang chờ đẩy lên cloud.
    pub fn pending_count(&self) -> Result<usize> {
        let n: i64 = self.conn.query_row(
            "SELECT (SELECT COUNT(*) FROM servers WHERE dirty = 1 AND demo = 0)
                  + (SELECT COUNT(*) FROM events WHERE dirty = 1 AND demo = 0)
                  + (SELECT COUNT(*) FROM notes WHERE dirty = 1 AND demo = 0)
                  + (SELECT COUNT(*) FROM occurrence_state s JOIN events e ON e.id = s.event_id
                     WHERE s.dirty = 1 AND e.demo = 0)
                  + (SELECT COUNT(*) FROM tombstones WHERE dirty = 1)",
            [],
            |r| r.get(0),
        )?;
        Ok(n as usize)
    }

    /// Tối đa `limit` thay đổi chưa đẩy, cha trước con (server → sự kiện → ghi chú → trạng thái), xóa cuối cùng.
    pub fn pending_changes(&self, limit: usize) -> Result<Changes> {
        let mut c = Changes::default();
        let room = |c: &Changes| limit.saturating_sub(c.len()) as i64;

        let mut st = self.conn.prepare(
            "SELECT uuid, code, name, color, utc_offset_min, sort_order, notify_discord, discord_role_id, updated_at
             FROM servers WHERE dirty = 1 AND demo = 0 ORDER BY id LIMIT ?1",
        )?;
        c.servers = st
            .query_map([room(&c)], |r| {
                Ok(ServerRow {
                    uuid: r.get(0)?,
                    code: r.get(1)?,
                    name: r.get(2)?,
                    color: r.get(3)?,
                    utc_offset_min: r.get(4)?,
                    sort_order: r.get(5)?,
                    notify_discord: r.get(6)?,
                    discord_role_id: r.get(7)?,
                    updated_at: r.get(8)?,
                    deleted_at: None,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;

        let mut st = self.conn.prepare(
            "SELECT e.uuid, s.uuid, e.title, e.start_utc, e.duration_min, e.recurrence, e.until_utc, e.remind_offsets,
                    e.sound, e.is_major, e.notify_telegram, e.notify_discord, e.updated_at
             FROM events e JOIN servers s ON s.id = e.server_id
             WHERE e.dirty = 1 AND e.demo = 0 ORDER BY e.id LIMIT ?1",
        )?;
        c.events = st
            .query_map([room(&c)], |r| {
                let rec: Option<String> = r.get(5)?;
                let offsets: String = r.get(7)?;
                Ok(EventRow {
                    uuid: r.get(0)?,
                    server_uuid: r.get(1)?,
                    title: r.get(2)?,
                    start_utc: r.get(3)?,
                    duration_min: r.get(4)?,
                    recurrence: rec.and_then(|s| serde_json::from_str(&s).ok()),
                    until_utc: r.get(6)?,
                    remind_offsets: serde_json::from_str(&offsets).unwrap_or_default(),
                    sound: r.get(8)?,
                    is_major: r.get(9)?,
                    notify_telegram: r.get(10)?,
                    notify_discord: r.get(11)?,
                    updated_at: r.get(12)?,
                    deleted_at: None,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;

        let mut st = self.conn.prepare(
            "SELECT n.uuid, s.uuid, e.uuid, n.body, n.updated_at
             FROM notes n LEFT JOIN servers s ON s.id = n.server_id LEFT JOIN events e ON e.id = n.event_id
             WHERE n.dirty = 1 AND n.demo = 0 ORDER BY n.id LIMIT ?1",
        )?;
        c.notes = st
            .query_map([room(&c)], |r| {
                Ok(NoteRow {
                    uuid: r.get(0)?,
                    server_uuid: r.get(1)?,
                    event_uuid: r.get(2)?,
                    body: r.get(3)?,
                    updated_at: r.get(4)?,
                    deleted_at: None,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;

        let mut st = self.conn.prepare(
            "SELECT e.uuid, s.occ_utc, s.done_at, s.skipped, s.snooze_until, s.updated_at
             FROM occurrence_state s JOIN events e ON e.id = s.event_id
             WHERE s.dirty = 1 AND e.demo = 0 ORDER BY s.event_id, s.occ_utc LIMIT ?1",
        )?;
        c.states = st
            .query_map([room(&c)], |r| {
                Ok(StateRow {
                    event_uuid: r.get(0)?,
                    occ_utc: r.get(1)?,
                    done_at: r.get(2)?,
                    skipped: r.get(3)?,
                    snooze_until: r.get(4)?,
                    updated_at: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;

        // Dòng xóa chỉ cần uuid + deleted_at; các trường khác là giá trị giữ chỗ
        let mut st = self
            .conn
            .prepare("SELECT uuid, kind, deleted_at FROM tombstones WHERE dirty = 1 ORDER BY deleted_at LIMIT ?1")?;
        let tombs: Vec<(String, String, Ms)> = st
            .query_map([room(&c)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (uuid, kind, at) in tombs {
            match kind.as_str() {
                "server" => c.servers.push(ServerRow {
                    uuid,
                    code: String::new(),
                    name: String::new(),
                    color: "s1".into(),
                    utc_offset_min: 0,
                    sort_order: 0,
                    notify_discord: false,
                    discord_role_id: None,
                    updated_at: at,
                    deleted_at: Some(at),
                }),
                "event" => c.events.push(EventRow {
                    uuid,
                    server_uuid: String::new(),
                    title: String::new(),
                    start_utc: 0,
                    duration_min: 0,
                    recurrence: None,
                    until_utc: None,
                    remind_offsets: vec![],
                    sound: false,
                    is_major: false,
                    notify_telegram: false,
                    notify_discord: None,
                    updated_at: at,
                    deleted_at: Some(at),
                }),
                _ => c.notes.push(NoteRow {
                    uuid,
                    server_uuid: None,
                    event_uuid: None,
                    body: String::new(),
                    updated_at: at,
                    deleted_at: Some(at),
                }),
            }
        }
        Ok(c)
    }

    /// Cloud đã nhận lô này. Dòng nào bị sửa tiếp trong lúc đẩy (updated_at đã khác) thì vẫn dirty.
    pub fn mark_pushed(&mut self, c: &Changes) -> Result<()> {
        let tx = self.conn.transaction()?;
        let clear = |table: &str, uuid: &str, at: Ms, deleted: bool| -> rusqlite::Result<usize> {
            if deleted {
                tx.execute("UPDATE tombstones SET dirty = 0 WHERE uuid = ?1", [uuid])
            } else {
                tx.execute(
                    &format!("UPDATE {table} SET dirty = 0 WHERE uuid = ?1 AND updated_at = ?2"),
                    params![uuid, at],
                )
            }
        };
        for r in &c.servers {
            clear("servers", &r.uuid, r.updated_at, r.deleted_at.is_some())?;
        }
        for r in &c.events {
            clear("events", &r.uuid, r.updated_at, r.deleted_at.is_some())?;
        }
        for r in &c.notes {
            clear("notes", &r.uuid, r.updated_at, r.deleted_at.is_some())?;
        }
        for r in &c.states {
            tx.execute(
                "UPDATE occurrence_state SET dirty = 0
                 WHERE event_id = (SELECT id FROM events WHERE uuid = ?1) AND occ_utc = ?2 AND updated_at = ?3",
                params![r.event_uuid, r.occ_utc, r.updated_at],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Áp thay đổi kéo từ cloud trong một transaction. Dòng áp vào không bị đánh dirty (không đẩy ngược lại).
    pub fn apply_remote(&mut self, c: &Changes, now: Ms) -> Result<Applied> {
        let tx = self.conn.transaction()?;
        let mut out = Applied::default();
        let tombs: HashSet<String> = {
            let mut st = tx.prepare("SELECT uuid FROM tombstones")?;
            let rows = st.query_map([], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let id_of = |table: &str, uuid: &str| -> rusqlite::Result<Option<(i64, Ms)>> {
            tx.query_row(
                &format!("SELECT id, updated_at FROM {table} WHERE uuid = ?1"),
                [uuid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
        };
        // Xóa theo lệnh từ cloud: trigger ghi tombstone (kể cả con bị xóa dây chuyền), rồi tắt dirty cho chính dòng đó
        let remote_delete =
            |table: &str, kind: &str, uuid: &str, at: Ms| -> rusqlite::Result<usize> {
                let n = tx.execute(&format!("DELETE FROM {table} WHERE uuid = ?1"), [uuid])?;
                tx.execute(
                    "INSERT INTO tombstones (uuid, kind, deleted_at, dirty) VALUES (?1, ?2, ?3, 0)
                 ON CONFLICT (uuid) DO UPDATE SET dirty = 0",
                    params![uuid, kind, at],
                )?;
                Ok(n)
            };

        for r in &c.servers {
            if tombs.contains(&r.uuid) {
                continue;
            }
            if let Some(at) = r.deleted_at {
                out.changed += remote_delete("servers", "server", &r.uuid, at)?;
                continue;
            }
            let code: String = r.code.trim().to_uppercase().chars().take(4).collect();
            let code = if code.is_empty() {
                "?".to_owned()
            } else {
                code
            };
            let name: String = r.name.trim().chars().take(40).collect();
            let name = if name.is_empty() { code.clone() } else { name };
            let color = if SERVER_COLORS.contains(&r.color.as_str()) {
                r.color.as_str()
            } else {
                "s4"
            };
            let offset = r.utc_offset_min.clamp(-720, 840);
            match id_of("servers", &r.uuid)? {
                None => {
                    tx.execute(
                        "INSERT INTO servers (uuid, code, name, color, utc_offset_min, sort_order, notify_discord, discord_role_id,
                                              created_at, updated_at, dirty, demo)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, 0)",
                        params![r.uuid, code, name, color, offset, r.sort_order, r.notify_discord, r.discord_role_id, now, r.updated_at],
                    )?;
                    out.changed += 1;
                }
                Some((id, local_at)) if r.updated_at > local_at => {
                    tx.execute(
                        "UPDATE servers SET code = ?1, name = ?2, color = ?3, utc_offset_min = ?4, sort_order = ?5,
                                            notify_discord = ?6, discord_role_id = ?7, updated_at = ?8, dirty = 0, demo = 0
                         WHERE id = ?9",
                        params![code, name, color, offset, r.sort_order, r.notify_discord, r.discord_role_id, r.updated_at, id],
                    )?;
                    out.changed += 1;
                }
                Some(_) => {}
            }
        }

        for r in &c.events {
            if tombs.contains(&r.uuid) {
                continue;
            }
            if let Some(at) = r.deleted_at {
                out.changed += remote_delete("events", "event", &r.uuid, at)?;
                continue;
            }
            let Some((server_id, _)) = id_of("servers", &r.server_uuid)? else {
                out.orphaned += 1;
                continue;
            };
            let title: String = r.title.trim().chars().take(120).collect();
            let rec = r
                .recurrence
                .as_ref()
                .map(serde_json::to_string)
                .transpose()?;
            let offsets = serde_json::to_string(&normalize_offsets(&r.remind_offsets))?;
            let duration = r.duration_min.clamp(0, 7 * 24 * 60);
            match id_of("events", &r.uuid)? {
                None => {
                    tx.execute(
                        "INSERT INTO events (uuid, server_id, title, start_utc, duration_min, recurrence, until_utc, remind_offsets,
                                             sound, is_major, notify_telegram, notify_discord, created_at, updated_at, dirty, demo)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 0, 0)",
                        params![
                            r.uuid, server_id, title, r.start_utc, duration, rec, r.until_utc, offsets, r.sound, r.is_major,
                            r.notify_telegram, r.notify_discord, now, r.updated_at
                        ],
                    )?;
                    out.changed += 1;
                }
                Some((id, local_at)) if r.updated_at > local_at => {
                    tx.execute(
                        "UPDATE events SET server_id = ?1, title = ?2, start_utc = ?3, duration_min = ?4, recurrence = ?5,
                                           until_utc = ?6, remind_offsets = ?7, sound = ?8, is_major = ?9, notify_telegram = ?10,
                                           notify_discord = ?11, updated_at = ?12, dirty = 0, demo = 0
                         WHERE id = ?13",
                        params![
                            server_id, title, r.start_utc, duration, rec, r.until_utc, offsets, r.sound, r.is_major,
                            r.notify_telegram, r.notify_discord, r.updated_at, id
                        ],
                    )?;
                    out.changed += 1;
                }
                Some(_) => {}
            }
        }

        for r in &c.notes {
            if tombs.contains(&r.uuid) {
                continue;
            }
            if let Some(at) = r.deleted_at {
                out.changed += remote_delete("notes", "note", &r.uuid, at)?;
                continue;
            }
            let server_id = match &r.server_uuid {
                Some(u) => match id_of("servers", u)? {
                    Some((id, _)) => Some(id),
                    None => {
                        out.orphaned += 1;
                        continue;
                    }
                },
                None => None,
            };
            let event_id = match &r.event_uuid {
                Some(u) => match id_of("events", u)? {
                    Some((id, _)) => Some(id),
                    None => {
                        out.orphaned += 1;
                        continue;
                    }
                },
                None => None,
            };
            if server_id.is_none() && event_id.is_none() {
                out.orphaned += 1;
                continue;
            }
            match id_of("notes", &r.uuid)? {
                None => {
                    // Mỗi sự kiện một ghi chú: hai máy cùng viết khi offline thì giữ bản mới hơn
                    if let Some(eid) = event_id {
                        let other: Option<(i64, Ms)> = tx
                            .query_row(
                                "SELECT id, updated_at FROM notes WHERE event_id = ?1",
                                [eid],
                                |x| Ok((x.get(0)?, x.get(1)?)),
                            )
                            .optional()?;
                        match other {
                            Some((_, at)) if at >= r.updated_at => continue,
                            Some((oid, _)) => {
                                tx.execute("DELETE FROM notes WHERE id = ?1", [oid])?;
                            }
                            None => {}
                        }
                    }
                    tx.execute(
                        "INSERT INTO notes (uuid, server_id, event_id, body, updated_at, dirty, demo) VALUES (?1, ?2, ?3, ?4, ?5, 0, 0)",
                        params![r.uuid, server_id, event_id, r.body, r.updated_at],
                    )?;
                    out.changed += 1;
                }
                Some((id, local_at)) if r.updated_at > local_at => {
                    tx.execute(
                        "UPDATE notes SET server_id = ?1, event_id = ?2, body = ?3, updated_at = ?4, dirty = 0, demo = 0 WHERE id = ?5",
                        params![server_id, event_id, r.body, r.updated_at, id],
                    )?;
                    out.changed += 1;
                }
                Some(_) => {}
            }
        }

        for r in &c.states {
            let Some((event_id, _)) = id_of("events", &r.event_uuid)? else {
                out.orphaned += 1;
                continue;
            };
            out.changed += tx.execute(
                "INSERT INTO occurrence_state (event_id, occ_utc, done_at, skipped, snooze_until, updated_at, dirty)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)
                 ON CONFLICT (event_id, occ_utc) DO UPDATE SET done_at = excluded.done_at, skipped = excluded.skipped,
                   snooze_until = excluded.snooze_until, updated_at = excluded.updated_at, dirty = 0
                 WHERE excluded.updated_at > occurrence_state.updated_at",
                params![event_id, r.occ_utc, r.done_at, r.skipped, r.snooze_until, r.updated_at],
            )?;
        }

        tx.commit()?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DAY, HOUR};

    // 2026-12-30 00:00 UTC
    const D0: Ms = 1_798_588_800_000;

    /// Cloud giả lập đúng quy tắc của Worker: rev tăng mỗi lần push, LWW, xóa thì không hồi sinh.
    #[derive(Default)]
    struct Cloud {
        rev: i64,
        servers: Vec<(i64, ServerRow)>,
        events: Vec<(i64, EventRow)>,
        notes: Vec<(i64, NoteRow)>,
        states: Vec<(i64, StateRow)>,
    }

    impl Cloud {
        fn push(&mut self, c: &Changes) {
            self.rev += 1;
            let rev = self.rev;
            fn up<T: Clone>(
                rows: &mut Vec<(i64, T)>,
                r: &T,
                rev: i64,
                key: impl Fn(&T) -> String,
                wins: impl Fn(&T, &T) -> bool,
            ) {
                match rows.iter_mut().find(|(_, x)| key(x) == key(r)) {
                    Some(slot) if wins(&slot.1, r) => *slot = (rev, r.clone()),
                    Some(_) => {}
                    None => rows.push((rev, r.clone())),
                }
            }
            for r in &c.servers {
                up(
                    &mut self.servers,
                    r,
                    rev,
                    |x| x.uuid.clone(),
                    |old, new| {
                        old.deleted_at.is_none()
                            && (new.deleted_at.is_some() || new.updated_at > old.updated_at)
                    },
                );
            }
            for r in &c.events {
                up(
                    &mut self.events,
                    r,
                    rev,
                    |x| x.uuid.clone(),
                    |old, new| {
                        old.deleted_at.is_none()
                            && (new.deleted_at.is_some() || new.updated_at > old.updated_at)
                    },
                );
            }
            for r in &c.notes {
                up(
                    &mut self.notes,
                    r,
                    rev,
                    |x| x.uuid.clone(),
                    |old, new| {
                        old.deleted_at.is_none()
                            && (new.deleted_at.is_some() || new.updated_at > old.updated_at)
                    },
                );
            }
            for r in &c.states {
                up(
                    &mut self.states,
                    r,
                    rev,
                    |x| format!("{}|{}", x.event_uuid, x.occ_utc),
                    |old, new| new.updated_at > old.updated_at,
                );
            }
        }

        fn pull(&self, since: i64) -> (Changes, i64) {
            fn after<T: Clone>(rows: &[(i64, T)], since: i64) -> Vec<T> {
                rows.iter()
                    .filter(|(r, _)| *r > since)
                    .map(|(_, x)| x.clone())
                    .collect()
            }
            (
                Changes {
                    servers: after(&self.servers, since),
                    events: after(&self.events, since),
                    states: after(&self.states, since),
                    notes: after(&self.notes, since),
                },
                self.rev,
            )
        }
    }

    impl Cloud {
        /// Giống `pull(..., scope)` của Worker: chỉ server được phép + sự kiện của chúng, dòng xóa luôn gửi,
        /// không có trạng thái tick/hoãn của Admin.
        fn pull_viewer(&self, since: i64, allowed: &[String]) -> (Changes, i64) {
            let (mut c, rev) = self.pull(since);
            c.servers
                .retain(|s| s.deleted_at.is_some() || allowed.contains(&s.uuid));
            c.events
                .retain(|e| e.deleted_at.is_some() || allowed.contains(&e.server_uuid));
            let events: Vec<String> = c.events.iter().map(|e| e.uuid.clone()).collect();
            c.notes.retain(|n| {
                n.deleted_at.is_some() || n.event_uuid.as_ref().is_some_and(|e| events.contains(e))
            });
            c.states.clear();
            (c, rev)
        }
    }

    /// Máy Chỉ xem: không bao giờ đẩy, chỉ kéo theo phạm vi.
    fn sync_viewer(db: &mut Db, cloud: &Cloud, allowed: &[String], now: Ms) -> Applied {
        let (c, rev) = cloud.pull_viewer(db.sync_cursor().unwrap(), allowed);
        let a = db.apply_remote(&c, now).unwrap();
        db.set_sync_cursor(rev).unwrap();
        a
    }

    /// Một vòng đồng bộ của một máy: đẩy hết theo lô 40, rồi kéo về.
    fn sync(db: &mut Db, cloud: &mut Cloud, now: Ms) -> Applied {
        loop {
            let c = db.pending_changes(40).unwrap();
            if c.is_empty() {
                break;
            }
            cloud.push(&c);
            db.mark_pushed(&c).unwrap();
        }
        let (c, rev) = cloud.pull(db.sync_cursor().unwrap());
        let a = db.apply_remote(&c, now).unwrap();
        db.set_sync_cursor(rev).unwrap();
        a
    }

    fn server(db: &Db, code: &str) -> Server {
        db.save_server(
            ServerInput {
                code: code.into(),
                name: code.into(),
                color: "s2".into(),
                ..Default::default()
            },
            D0,
        )
        .unwrap()
    }

    fn draft(server_id: i64, title: &str) -> EventDraft {
        EventDraft {
            server_id,
            title: title.into(),
            start_utc: D0 + HOUR,
            duration_min: 0,
            recurrence: Some(Recurrence::Daily { every: 1 }),
            until_utc: None,
            remind_offsets: vec![15, 5],
            sound: true,
            is_major: false,
            notify_telegram: true,
            notify_discord: None,
        }
    }

    fn titles(db: &Db) -> Vec<String> {
        db.list_events()
            .unwrap()
            .into_iter()
            .map(|e| e.title)
            .collect()
    }

    #[test]
    fn viewer_sees_only_allowed_server_and_keeps_local_ticks() {
        let mut cloud = Cloud::default();
        let mut admin = Db::open_in_memory().unwrap();
        let vie = server(&admin, "VIE");
        let rff = server(&admin, "RFF");
        let ev = admin.create_events(&[draft(vie.id, "Pren")], D0).unwrap()[0];
        admin
            .create_events(&[draft(rff.id, "Raid RFF")], D0)
            .unwrap();
        admin.set_event_note(ev, "Hướng dẫn kèo", D0).unwrap();
        // Admin tick lần đầu: không được lọt sang máy người xem
        admin.set_done(ev, D0 + HOUR, true, D0).unwrap();
        sync(&mut admin, &mut cloud, D0);
        let vie_uuid: String = admin
            .conn
            .query_row("SELECT uuid FROM servers WHERE id = ?1", [vie.id], |r| {
                r.get(0)
            })
            .unwrap();
        let allowed = vec![vie_uuid];

        let mut viewer = Db::open_in_memory().unwrap();
        viewer.set_local_states(true);
        sync_viewer(&mut viewer, &cloud, &allowed, D0);
        assert_eq!(titles(&viewer), vec!["Pren"]);
        let v_ev = viewer.list_events().unwrap()[0].clone();
        assert_eq!(
            viewer
                .event_notes()
                .unwrap()
                .get(&v_ev.id)
                .map(String::as_str),
            Some("Hướng dẫn kèo")
        );
        let done: i64 = viewer
            .conn
            .query_row("SELECT COUNT(*) FROM occurrence_state", [], |r| r.get(0))
            .unwrap();
        assert_eq!(done, 0, "tick của Admin không sang máy người xem");

        // Người xem tick lần thứ hai: chỉ lưu cục bộ, không có gì chờ đẩy
        viewer
            .set_done(v_ev.id, D0 + HOUR + DAY, true, D0 + 10)
            .unwrap();
        viewer
            .set_snooze(v_ev.id, D0 + HOUR + 2 * DAY, Some(D0 + 99))
            .unwrap();
        assert_eq!(viewer.pending_count().unwrap(), 0);
        assert!(viewer.pending_changes(40).unwrap().is_empty());

        // Admin sửa sự kiện, người xem kéo về: tiêu đề đổi, tick cục bộ vẫn còn
        let mut patch = draft(vie.id, "Pren (đổi giờ báo danh)");
        patch.remind_offsets = vec![60];
        admin.update_event(ev, &patch, D0 + 20).unwrap();
        sync(&mut admin, &mut cloud, D0 + 20);
        sync_viewer(&mut viewer, &cloud, &allowed, D0 + 30);
        assert_eq!(titles(&viewer), vec!["Pren (đổi giờ báo danh)"]);
        let kept: Option<Ms> = viewer
            .conn
            .query_row(
                "SELECT done_at FROM occurrence_state WHERE occ_utc = ?1",
                [D0 + HOUR + DAY],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kept, Some(D0 + 10), "kéo về không đè tick cục bộ");

        // Admin xóa: người xem xóa theo
        admin.delete_event(ev).unwrap();
        sync(&mut admin, &mut cloud, D0 + 40);
        sync_viewer(&mut viewer, &cloud, &allowed, D0 + 50);
        assert!(titles(&viewer).is_empty());
    }

    #[test]
    fn viewer_payload_without_personal_fields_parses() {
        // Đúng hình dạng Worker trả cho mã Chỉ xem: không có notify_*, discord_role_id, states rỗng
        let json = r#"{"servers":[{"uuid":"0f8c6b4e-8f5e-4b8e-9a7e-1d2c3b4a5f60","code":"VIE","name":"991","color":"s2",
            "utc_offset_min":0,"sort_order":1,"updated_at":5,"deleted_at":null}],
            "events":[{"uuid":"1f8c6b4e-8f5e-4b8e-9a7e-1d2c3b4a5f61","server_uuid":"0f8c6b4e-8f5e-4b8e-9a7e-1d2c3b4a5f60",
            "title":"Pren","start_utc":10,"duration_min":0,"recurrence":null,"until_utc":null,"remind_offsets":[5],
            "sound":true,"is_major":true,"updated_at":5,"deleted_at":null}],"states":[],"notes":[]}"#;
        let c: Changes = serde_json::from_str(json).unwrap();
        assert!(!c.servers[0].notify_discord && c.servers[0].discord_role_id.is_none());
        let mut db = Db::open_in_memory().unwrap();
        db.set_local_states(true);
        assert_eq!(db.apply_remote(&c, D0).unwrap().changed, 2);
        assert_eq!(
            db.pending_count().unwrap(),
            0,
            "dữ liệu kéo về không chờ đẩy"
        );
    }

    #[test]
    fn wipe_calendar_leaves_nothing_to_push() {
        let mut cloud = Cloud::default();
        let mut db = Db::open_in_memory().unwrap();
        let s = server(&db, "VIE");
        let e = db.create_events(&[draft(s.id, "Pren")], D0).unwrap()[0];
        db.set_done(e, D0 + HOUR, true, D0).unwrap();
        db.save_note(
            NoteInput {
                id: None,
                server_id: Some(s.id),
                body: "ghi chú".into(),
            },
            D0,
        )
        .unwrap();
        sync(&mut db, &mut cloud, D0);
        db.wipe_calendar().unwrap();
        assert!(db.list_servers().unwrap().is_empty() && db.list_notes().unwrap().is_empty());
        assert_eq!(
            db.pending_count().unwrap(),
            0,
            "xóa sạch để kéo lại không phải lệnh xóa gửi lên cloud"
        );
        assert_eq!(db.sync_cursor().unwrap(), 0);
        // Kéo lại từ đầu thì có lại đủ dữ liệu
        sync(&mut db, &mut cloud, D0 + 1);
        assert_eq!(titles(&db), vec!["Pren"]);
    }

    #[test]
    fn old_data_gets_uuid_and_is_pushed_but_demo_stays_local() {
        let mut a = Db::open_in_memory().unwrap();
        a.seed_on_first_run(D0).unwrap();
        let s = server(&a, "VIE");
        a.create_events(&[draft(s.id, "Pren")], D0).unwrap();
        let uuids: i64 = a
            .conn
            .query_row("SELECT COUNT(*) FROM events WHERE uuid IS NULL", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(uuids, 0, "mọi dòng có uuid nhờ trigger");
        let c = a.pending_changes(100).unwrap();
        assert_eq!(
            (c.servers.len(), c.events.len()),
            (1, 1),
            "dữ liệu mẫu không được đẩy"
        );
        a.mark_pushed(&c).unwrap();
        assert_eq!(a.pending_count().unwrap(), 0);
        // Xóa dữ liệu mẫu cũng không sinh dòng xóa nào
        a.clear_demo().unwrap();
        assert_eq!(a.pending_count().unwrap(), 0);
    }

    #[test]
    fn two_machines_converge() {
        let mut cloud = Cloud::default();
        let (mut a, mut b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
        let s = server(&a, "VIE");
        let ids = a
            .create_events(&[draft(s.id, "Pren"), draft(s.id, "Agoru")], D0)
            .unwrap();
        a.set_event_note(ids[0], "Báo danh sớm", D0).unwrap();
        a.set_done(ids[1], D0 + HOUR, true, D0 + 2 * HOUR).unwrap();
        sync(&mut a, &mut cloud, D0);
        let applied = sync(&mut b, &mut cloud, D0);
        assert_eq!(applied.orphaned, 0);
        assert_eq!(titles(&b), ["Pren", "Agoru"]);
        assert_eq!(b.list_servers().unwrap()[0].code, "VIE");
        let occ = b.occurrences(D0, D0 + DAY).unwrap();
        assert!(
            occ.iter().any(|o| o.title == "Agoru" && o.done),
            "tick trên máy A hiện trên máy B"
        );
        assert_eq!(
            occ.iter()
                .find(|o| o.title == "Pren")
                .unwrap()
                .note
                .as_deref(),
            Some("Báo danh sớm")
        );
        // Dòng kéo về không bị đẩy ngược lại
        assert_eq!(b.pending_count().unwrap(), 0);

        // Sửa trên B, A kéo về thấy
        let ev = b
            .list_events()
            .unwrap()
            .into_iter()
            .find(|e| e.title == "Pren")
            .unwrap();
        b.update_event(
            ev.id,
            &EventDraft {
                title: "Pren (đã báo danh)".into(),
                ..draft(ev.server_id, "")
            },
            D0 + 10,
        )
        .unwrap();
        sync(&mut b, &mut cloud, D0);
        sync(&mut a, &mut cloud, D0);
        assert_eq!(titles(&a), ["Pren (đã báo danh)", "Agoru"]);
    }

    #[test]
    fn conflict_newer_edit_wins_on_both_machines() {
        let mut cloud = Cloud::default();
        let (mut a, mut b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
        let s = server(&a, "VIE");
        a.create_events(&[draft(s.id, "Gốc")], D0).unwrap();
        sync(&mut a, &mut cloud, D0);
        sync(&mut b, &mut cloud, D0);
        // Cả hai sửa khi mất mạng; B sửa sau
        let ea = a.list_events().unwrap()[0].clone();
        let eb = b.list_events().unwrap()[0].clone();
        a.update_event(
            ea.id,
            &EventDraft {
                title: "Sửa trên A".into(),
                ..draft(ea.server_id, "")
            },
            D0 + 100,
        )
        .unwrap();
        b.update_event(
            eb.id,
            &EventDraft {
                title: "Sửa trên B".into(),
                ..draft(eb.server_id, "")
            },
            D0 + 200,
        )
        .unwrap();
        // Có mạng lại: B đồng bộ trước, A sau, rồi B thêm một vòng
        sync(&mut b, &mut cloud, D0);
        sync(&mut a, &mut cloud, D0);
        sync(&mut b, &mut cloud, D0);
        assert_eq!(titles(&a), ["Sửa trên B"]);
        assert_eq!(titles(&b), ["Sửa trên B"]);
    }

    #[test]
    fn delete_propagates_with_cascade_and_never_resurrects() {
        let mut cloud = Cloud::default();
        let (mut a, mut b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
        let s = server(&a, "VIE");
        let keep = server(&a, "RFF");
        let ids = a
            .create_events(&[draft(s.id, "Của VIE"), draft(keep.id, "Của RFF")], D0)
            .unwrap();
        a.set_event_note(ids[0], "ghi chú", D0).unwrap();
        sync(&mut a, &mut cloud, D0);
        sync(&mut b, &mut cloud, D0);

        // A xóa server VIE (kéo theo sự kiện + ghi chú); B đang offline sửa sự kiện của VIE với giờ mới hơn
        a.delete_server(s.id).unwrap();
        let tomb_kinds: Vec<String> = {
            let mut st = a
                .conn
                .prepare("SELECT kind FROM tombstones ORDER BY kind")
                .unwrap();
            st.query_map([], |r| r.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        };
        assert_eq!(
            tomb_kinds,
            ["event", "note", "server"],
            "trigger chạy cả với xóa dây chuyền"
        );
        let eb = b
            .list_events()
            .unwrap()
            .into_iter()
            .find(|e| e.title == "Của VIE")
            .unwrap();
        b.update_event(
            eb.id,
            &EventDraft {
                title: "Sửa sau khi xóa".into(),
                ..draft(eb.server_id, "")
            },
            D0 + 999_999,
        )
        .unwrap();

        sync(&mut a, &mut cloud, D0);
        sync(&mut b, &mut cloud, D0);
        sync(&mut a, &mut cloud, D0);
        assert_eq!(
            titles(&b),
            ["Của RFF"],
            "B xóa theo, bản sửa muộn không hồi sinh"
        );
        assert_eq!(titles(&a), ["Của RFF"]);
        assert_eq!(b.list_servers().unwrap().len(), 1);
        assert!(b.event_notes().unwrap().is_empty());
    }

    #[test]
    fn edits_during_push_stay_dirty() {
        let mut a = Db::open_in_memory().unwrap();
        let s = server(&a, "VIE");
        let id = a.create_events(&[draft(s.id, "A")], D0).unwrap()[0];
        let c = a.pending_changes(40).unwrap();
        // Người dùng sửa đúng lúc lô đang bay lên cloud
        a.update_event(id, &draft(s.id, "A sửa"), D0 + 5).unwrap();
        a.mark_pushed(&c).unwrap();
        let next = a.pending_changes(40).unwrap();
        assert_eq!(next.events.len(), 1);
        assert_eq!(next.events[0].title, "A sửa");
    }

    #[test]
    fn pending_changes_respects_batch_limit_parents_first() {
        let mut a = Db::open_in_memory().unwrap();
        let s = server(&a, "VIE");
        let drafts: Vec<_> = (0..50).map(|i| draft(s.id, &format!("E{i}"))).collect();
        a.create_events(&drafts, D0).unwrap();
        let c = a.pending_changes(40).unwrap();
        assert_eq!(c.len(), 40);
        assert_eq!(c.servers.len(), 1);
        assert_eq!(c.events.len(), 39);
    }
}
