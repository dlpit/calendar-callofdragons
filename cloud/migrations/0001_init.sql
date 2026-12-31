-- Bản sao trên cloud của dữ liệu Calendar Callofdragons (trước 0.4.0 tên là Mốc). Khóa là uuid do app sinh; `rev` do Worker cấp ở mỗi lần push,
-- để máy khác kéo về theo kiểu "mọi thứ có rev > con trỏ của tôi".
-- Ghi đè theo updated_at (bản mới hơn thắng); đã xóa (deleted_at) thì không hồi sinh.

CREATE TABLE servers (
  uuid            TEXT PRIMARY KEY,
  code            TEXT    NOT NULL,
  name            TEXT    NOT NULL,
  color           TEXT    NOT NULL,
  utc_offset_min  INTEGER NOT NULL DEFAULT 0,
  sort_order      INTEGER NOT NULL DEFAULT 0,
  notify_discord  INTEGER NOT NULL DEFAULT 0,
  discord_role_id TEXT,
  updated_at      INTEGER NOT NULL,
  deleted_at      INTEGER,
  rev             INTEGER NOT NULL
);

CREATE TABLE events (
  uuid            TEXT PRIMARY KEY,
  server_uuid     TEXT    NOT NULL,
  title           TEXT    NOT NULL,
  start_utc       INTEGER NOT NULL,
  duration_min    INTEGER NOT NULL DEFAULT 0,
  recurrence      TEXT,
  until_utc       INTEGER,
  remind_offsets  TEXT    NOT NULL DEFAULT '[5]',
  sound           INTEGER NOT NULL DEFAULT 1,
  is_major        INTEGER NOT NULL DEFAULT 0,
  notify_telegram INTEGER NOT NULL DEFAULT 1,
  -- NULL = theo cờ của server
  notify_discord  INTEGER,
  updated_at      INTEGER NOT NULL,
  deleted_at      INTEGER,
  rev             INTEGER NOT NULL
);

CREATE TABLE occurrence_state (
  event_uuid   TEXT    NOT NULL,
  occ_utc      INTEGER NOT NULL,
  done_at      INTEGER,
  skipped      INTEGER NOT NULL DEFAULT 0,
  snooze_until INTEGER,
  updated_at   INTEGER NOT NULL,
  rev          INTEGER NOT NULL,
  PRIMARY KEY (event_uuid, occ_utc)
);

CREATE TABLE notes (
  uuid        TEXT PRIMARY KEY,
  server_uuid TEXT,
  event_uuid  TEXT,
  body        TEXT    NOT NULL,
  updated_at  INTEGER NOT NULL,
  deleted_at  INTEGER,
  rev         INTEGER NOT NULL
);

-- Khóa = kênh|event|lần lặp|mốc nhắc. INSERT OR IGNORE thành công mới gửi: cron chạy chồng cũng không bắn trùng.
CREATE TABLE sent_notifications (
  key     TEXT PRIMARY KEY,
  sent_at INTEGER NOT NULL
);

CREATE TABLE meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
INSERT INTO meta (key, value) VALUES ('rev', '0');

CREATE INDEX idx_servers_rev ON servers (rev);
CREATE INDEX idx_events_rev ON events (rev);
CREATE INDEX idx_state_rev ON occurrence_state (rev);
CREATE INDEX idx_state_occ ON occurrence_state (occ_utc);
CREATE INDEX idx_notes_rev ON notes (rev);
CREATE INDEX idx_sent_at ON sent_notifications (sent_at);
