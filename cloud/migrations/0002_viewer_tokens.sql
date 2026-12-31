-- 0.5.0: mã Chỉ xem. Chỉ lưu SHA-256 của token (token thuần chỉ hiện một lần lúc tạo).
-- allowed_server_ids: mảng JSON uuid server được xem, NULL = mọi server.
-- include_server_notes: 0 = không kèm ghi chú riêng của server (ghi chú gắn sự kiện vẫn kèm).
CREATE TABLE viewer_tokens (
  id                   TEXT PRIMARY KEY,
  label                TEXT    NOT NULL,
  token_hash           TEXT    NOT NULL UNIQUE,
  allowed_server_ids   TEXT,
  include_server_notes INTEGER NOT NULL DEFAULT 0,
  revoked_at           INTEGER,
  created_at           INTEGER NOT NULL,
  last_seen_at         INTEGER
);
