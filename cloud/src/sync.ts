// /sync/push và /sync/pull. Ghi đè theo updated_at, xóa thì không hồi sinh, rev do cloud cấp.

export interface ServerRow {
  uuid: string;
  code: string;
  name: string;
  color: string;
  utc_offset_min: number;
  sort_order: number;
  notify_discord: boolean;
  discord_role_id: string | null;
  updated_at: number;
  deleted_at: number | null;
}

export interface EventRow {
  uuid: string;
  server_uuid: string;
  title: string;
  start_utc: number;
  duration_min: number;
  recurrence: unknown;
  until_utc: number | null;
  remind_offsets: number[];
  sound: boolean;
  is_major: boolean;
  notify_telegram: boolean;
  notify_discord: boolean | null;
  updated_at: number;
  deleted_at: number | null;
}

export interface StateRow {
  event_uuid: string;
  occ_utc: number;
  done_at: number | null;
  skipped: boolean;
  snooze_until: number | null;
  updated_at: number;
}

export interface NoteRow {
  uuid: string;
  server_uuid: string | null;
  event_uuid: string | null;
  body: string;
  updated_at: number;
  deleted_at: number | null;
}

export interface Changes {
  servers: ServerRow[];
  events: EventRow[];
  states: StateRow[];
  notes: NoteRow[];
}

/** D1 gói Free giới hạn số câu lệnh mỗi lần gọi Worker: app chia push thành lô nhỏ hơn mức này. */
export const MAX_PUSH_ROWS = 40;
const PULL_LIMIT = 500;

export class BadRequest extends Error {}

const isUuid = (v: unknown): v is string => typeof v === 'string' && /^[0-9a-f-]{32,36}$/i.test(v);
const isInt = (v: unknown): v is number => typeof v === 'number' && Number.isSafeInteger(v);
const isOptInt = (v: unknown) => v === null || v === undefined || isInt(v);
const isStr = (v: unknown, max: number): v is string => typeof v === 'string' && v.length <= max;
const b = (v: unknown) => (v ? 1 : 0);
const optB = (v: unknown) => (v === null || v === undefined ? null : b(v));
const optInt = (v: unknown) => (v === null || v === undefined ? null : (v as number));

/** Kiểm tra từng dòng: dữ liệu bẩn bị từ chối cả lô, không ghi nửa vời. */
export function validate(body: unknown): Changes {
  const o = (body ?? {}) as Partial<Record<keyof Changes, unknown>>;
  const list = <T>(v: unknown, ok: (r: Record<string, unknown>) => boolean, name: string): T[] => {
    if (v === undefined) return [];
    if (!Array.isArray(v)) throw new BadRequest(`${name} phải là mảng`);
    v.forEach((r, i) => {
      if (typeof r !== 'object' || r === null || !ok(r as Record<string, unknown>)) throw new BadRequest(`${name}[${i}] không hợp lệ`);
    });
    return v as T[];
  };
  const c: Changes = {
    servers: list<ServerRow>(o.servers, (r) => isUuid(r.uuid) && isStr(r.code, 8) && isStr(r.name, 80) && isStr(r.color, 4)
      && isInt(r.utc_offset_min) && isInt(r.updated_at) && isOptInt(r.deleted_at)
      && (r.discord_role_id == null || isStr(r.discord_role_id, 32)), 'servers'),
    // Dòng xóa của sự kiện có thể không còn biết server cha (cha bị xóa trước): chấp nhận server_uuid rỗng
    events: list<EventRow>(o.events, (r) => isUuid(r.uuid) && (isUuid(r.server_uuid) || (r.deleted_at != null && r.server_uuid === ''))
      && isStr(r.title, 240) && isInt(r.start_utc)
      && isInt(r.duration_min) && isOptInt(r.until_utc) && Array.isArray(r.remind_offsets) && (r.remind_offsets as unknown[]).every(isInt)
      && isInt(r.updated_at) && isOptInt(r.deleted_at), 'events'),
    states: list<StateRow>(o.states, (r) => isUuid(r.event_uuid) && isInt(r.occ_utc) && isOptInt(r.done_at)
      && isOptInt(r.snooze_until) && isInt(r.updated_at), 'states'),
    notes: list<NoteRow>(o.notes, (r) => isUuid(r.uuid) && (r.server_uuid == null || isUuid(r.server_uuid))
      && (r.event_uuid == null || isUuid(r.event_uuid)) && isStr(r.body, 4000) && isInt(r.updated_at) && isOptInt(r.deleted_at), 'notes'),
  };
  const n = c.servers.length + c.events.length + c.states.length + c.notes.length;
  if (n > MAX_PUSH_ROWS) throw new BadRequest(`tối đa ${MAX_PUSH_ROWS} dòng mỗi lần push, nhận ${n}`);
  return c;
}

const REV = `(SELECT CAST(value AS INTEGER) FROM meta WHERE key = 'rev')`;
// Dòng đã xóa trên cloud không nhận cập nhật nữa; lệnh xóa thì luôn thắng, kể cả khi mang giờ cũ hơn
const LWW = (t: string) => `WHERE ${t}.deleted_at IS NULL AND (excluded.deleted_at IS NOT NULL OR excluded.updated_at > ${t}.updated_at)`;

export async function push(db: D1Database, c: Changes): Promise<number> {
  const st: D1PreparedStatement[] = [db.prepare(`UPDATE meta SET value = CAST(value AS INTEGER) + 1 WHERE key = 'rev'`)];
  for (const r of c.servers) {
    st.push(db.prepare(
      `INSERT INTO servers (uuid, code, name, color, utc_offset_min, sort_order, notify_discord, discord_role_id, updated_at, deleted_at, rev)
       VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ${REV})
       ON CONFLICT (uuid) DO UPDATE SET code = excluded.code, name = excluded.name, color = excluded.color,
         utc_offset_min = excluded.utc_offset_min, sort_order = excluded.sort_order, notify_discord = excluded.notify_discord,
         discord_role_id = excluded.discord_role_id, updated_at = excluded.updated_at, deleted_at = excluded.deleted_at, rev = excluded.rev
       ${LWW('servers')}`,
    ).bind(r.uuid, r.code, r.name, r.color, r.utc_offset_min, r.sort_order ?? 0, b(r.notify_discord), r.discord_role_id ?? null,
      r.updated_at, optInt(r.deleted_at)));
  }
  for (const r of c.events) {
    st.push(db.prepare(
      `INSERT INTO events (uuid, server_uuid, title, start_utc, duration_min, recurrence, until_utc, remind_offsets, sound, is_major,
                           notify_telegram, notify_discord, updated_at, deleted_at, rev)
       VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ${REV})
       ON CONFLICT (uuid) DO UPDATE SET server_uuid = excluded.server_uuid, title = excluded.title, start_utc = excluded.start_utc,
         duration_min = excluded.duration_min, recurrence = excluded.recurrence, until_utc = excluded.until_utc,
         remind_offsets = excluded.remind_offsets, sound = excluded.sound, is_major = excluded.is_major,
         notify_telegram = excluded.notify_telegram, notify_discord = excluded.notify_discord,
         updated_at = excluded.updated_at, deleted_at = excluded.deleted_at, rev = excluded.rev
       ${LWW('events')}`,
    ).bind(r.uuid, r.server_uuid, r.title, r.start_utc, r.duration_min, r.recurrence == null ? null : JSON.stringify(r.recurrence),
      optInt(r.until_utc), JSON.stringify(r.remind_offsets), b(r.sound), b(r.is_major), b(r.notify_telegram), optB(r.notify_discord),
      r.updated_at, optInt(r.deleted_at)));
  }
  for (const r of c.states) {
    st.push(db.prepare(
      `INSERT INTO occurrence_state (event_uuid, occ_utc, done_at, skipped, snooze_until, updated_at, rev)
       VALUES (?1, ?2, ?3, ?4, ?5, ?6, ${REV})
       ON CONFLICT (event_uuid, occ_utc) DO UPDATE SET done_at = excluded.done_at, skipped = excluded.skipped,
         snooze_until = excluded.snooze_until, updated_at = excluded.updated_at, rev = excluded.rev
       WHERE excluded.updated_at > occurrence_state.updated_at`,
    ).bind(r.event_uuid, r.occ_utc, optInt(r.done_at), b(r.skipped), optInt(r.snooze_until), r.updated_at));
  }
  for (const r of c.notes) {
    st.push(db.prepare(
      `INSERT INTO notes (uuid, server_uuid, event_uuid, body, updated_at, deleted_at, rev)
       VALUES (?1, ?2, ?3, ?4, ?5, ?6, ${REV})
       ON CONFLICT (uuid) DO UPDATE SET server_uuid = excluded.server_uuid, event_uuid = excluded.event_uuid, body = excluded.body,
         updated_at = excluded.updated_at, deleted_at = excluded.deleted_at, rev = excluded.rev
       ${LWW('notes')}`,
    ).bind(r.uuid, r.server_uuid ?? null, r.event_uuid ?? null, r.body, r.updated_at, optInt(r.deleted_at)));
  }
  st.push(db.prepare(`SELECT CAST(value AS INTEGER) AS rev FROM meta WHERE key = 'rev'`));
  // batch = một transaction: hoặc ghi đủ cả lô, hoặc không ghi gì
  const res = await db.batch<{ rev: number }>(st);
  return res.at(-1)?.results[0]?.rev ?? 0;
}

export interface PullResult extends Changes {
  rev: number;
  more: boolean;
}

/** Phạm vi của một mã Chỉ xem. */
export interface ViewScope {
  /** null = mọi server */
  allowed: string[] | null;
  serverNotes: boolean;
}

/**
 * Kéo thay đổi có rev > since. Có `scope` (người xem):
 * - chỉ server được phép và sự kiện của chúng; dòng đã xóa thì luôn gửi (chỉ còn uuid, nội dung đã bị xóa trắng lúc push)
 *   để máy người xem xóa theo;
 * - ghi chú gắn sự kiện của các server đó; ghi chú riêng của server chỉ khi mã cho phép;
 * - không có trạng thái tick/hoãn (đó là của riêng Admin) và bỏ hẳn các trường thông báo cá nhân.
 */
export async function pull(db: D1Database, since: number, scope?: ViewScope): Promise<PullResult> {
  const lim = `ORDER BY rev LIMIT ${PULL_LIMIT}`;
  const all = (t: string) => db.prepare(`SELECT * FROM ${t} WHERE rev > ?1 ${lim}`).bind(since);
  const allowed = scope?.allowed ? JSON.stringify(scope.allowed) : null;
  // ?2 IS NULL: mã xem mọi server
  const inScope = (col: string) => `(?2 IS NULL OR ${col} IN (SELECT value FROM json_each(?2)))`;
  const statements = scope
    ? [
        db.prepare(`SELECT * FROM servers WHERE rev > ?1 AND (deleted_at IS NOT NULL OR ${inScope('uuid')}) ${lim}`).bind(since, allowed),
        db.prepare(`SELECT * FROM events WHERE rev > ?1 AND (deleted_at IS NOT NULL OR ${inScope('server_uuid')}) ${lim}`).bind(since, allowed),
        // Không truy vấn bảng trạng thái cho người xem
        db.prepare(`SELECT * FROM occurrence_state WHERE 0`),
        db.prepare(
          `SELECT * FROM notes WHERE rev > ?1 AND (
             deleted_at IS NOT NULL
             OR (event_uuid IS NOT NULL AND (?2 IS NULL OR event_uuid IN (
                   SELECT uuid FROM events WHERE server_uuid IN (SELECT value FROM json_each(?2)))))
             OR (event_uuid IS NULL AND ?3 = 1 AND ${inScope('server_uuid')})
           ) ${lim}`,
        ).bind(since, allowed, scope.serverNotes ? 1 : 0),
      ]
    : [all('servers'), all('events'), all('occurrence_state'), all('notes')];
  const [rev, s, e, st, n] = await db.batch<Record<string, unknown>>([
    db.prepare(`SELECT CAST(value AS INTEGER) AS rev FROM meta WHERE key = 'rev'`),
    ...statements,
  ]);
  const top = Number(rev?.results[0]?.rev ?? 0);
  // Bảng nào chạm giới hạn thì con trỏ lùi về ngay trước rev cuối của bảng đó, để lượt sau lấy tiếp
  let next = top;
  let more = false;
  for (const r of [s, e, st, n]) {
    const rows = r?.results ?? [];
    if (rows.length >= PULL_LIMIT) {
      more = true;
      next = Math.min(next, Number(rows.at(-1)?.rev) - 1);
    }
  }
  const rows = (r: D1Result<Record<string, unknown>> | undefined) => (r?.results ?? []).filter((x) => Number(x.rev) <= next);
  const bool = (v: unknown) => v === 1 || v === true;
  const out: PullResult = {
    rev: Math.max(next, since),
    more,
    servers: rows(s).map((r) => ({
      uuid: r.uuid as string, code: r.code as string, name: r.name as string, color: r.color as string,
      utc_offset_min: r.utc_offset_min as number, sort_order: r.sort_order as number, notify_discord: bool(r.notify_discord),
      discord_role_id: (r.discord_role_id as string | null) ?? null, updated_at: r.updated_at as number, deleted_at: (r.deleted_at as number | null) ?? null,
    })),
    events: rows(e).map((r) => ({
      uuid: r.uuid as string, server_uuid: r.server_uuid as string, title: r.title as string, start_utc: r.start_utc as number,
      duration_min: r.duration_min as number, recurrence: r.recurrence ? JSON.parse(r.recurrence as string) : null,
      until_utc: (r.until_utc as number | null) ?? null, remind_offsets: JSON.parse(r.remind_offsets as string) as number[],
      sound: bool(r.sound), is_major: bool(r.is_major), notify_telegram: bool(r.notify_telegram),
      notify_discord: r.notify_discord === null ? null : bool(r.notify_discord),
      updated_at: r.updated_at as number, deleted_at: (r.deleted_at as number | null) ?? null,
    })),
    states: rows(st).map((r) => ({
      event_uuid: r.event_uuid as string, occ_utc: r.occ_utc as number, done_at: (r.done_at as number | null) ?? null,
      skipped: bool(r.skipped), snooze_until: (r.snooze_until as number | null) ?? null, updated_at: r.updated_at as number,
    })),
    notes: rows(n).map((r) => ({
      uuid: r.uuid as string, server_uuid: (r.server_uuid as string | null) ?? null, event_uuid: (r.event_uuid as string | null) ?? null,
      body: r.body as string, updated_at: r.updated_at as number, deleted_at: (r.deleted_at as number | null) ?? null,
    })),
  };
  if (scope) {
    // Bỏ hẳn (không chỉ để trống) các trường cá nhân của Admin
    for (const r of out.servers as Partial<ServerRow>[]) {
      delete r.notify_discord;
      delete r.discord_role_id;
    }
    for (const r of out.events as Partial<EventRow>[]) {
      delete r.notify_telegram;
      delete r.notify_discord;
    }
    out.states = [];
  }
  return out;
}
