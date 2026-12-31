// Feed công khai, chỉ đọc, cho widget Home Screen (iOS + Android) trong app Claude.
// Widget không được mang token, nên feed không xác thực: Quản trị chủ động bật (mặc định tắt) và chọn server nào được hiện.
// Feed chỉ có tên sự kiện, server, giờ: không ghi chú (trừ khi Quản trị bật widget.notes), không trạng thái tick, không mã nào.

import { BadRequest } from './sync';
import { DAY, expand, MINUTE, type Recurrence, type SchedEvent } from './schedule';
import { VN_OFFSET_MIN, wall } from './format';

/** Cửa sổ dữ liệu: đủ cho timeline của widget chạy 1–2 ngày khi mất mạng. */
export const WINDOW = 2 * DAY;
/** List của widget iOS nhận tối đa 40 mục: giữ 40 để mọi cỡ widget đều với tới. */
export const MAX_ITEMS = 40;
const NOTE_MAX = 120;

export interface WidgetConfig {
  enabled: boolean;
  notes: boolean;
  /** uuid server được hiện. */
  servers: string[];
}

export interface WidgetServer {
  code: string;
  name: string;
  color: string;
}

export interface WidgetItem extends WidgetServer {
  title: string;
  startUtc: number;
  endUtc: number;
  major: boolean;
  /** "02:26 31/12" giờ VN (UTC+7) */
  vn: string;
  /** "19:26" giờ UTC của game */
  utc: string;
  note?: string;
}

export interface WidgetFeed {
  ok: true;
  enabled: boolean;
  at: string;
  /** null = mọi server đã mở; còn lại là mã đã chuẩn hóa. */
  filter: string | null;
  servers: WidgetServer[];
  items: WidgetItem[];
}

type Meta = Map<string, string>;

export function parseConfig(m: Meta): WidgetConfig {
  let servers: string[] = [];
  try {
    const v = JSON.parse(m.get('widget.servers') ?? '[]');
    if (Array.isArray(v)) servers = v.filter((x): x is string => typeof x === 'string');
  } catch {
    servers = [];
  }
  return { enabled: m.get('widget.enabled') === '1', notes: m.get('widget.notes') === '1', servers };
}

export async function widgetConfig(db: D1Database): Promise<WidgetConfig> {
  const { results } = await db
    .prepare(`SELECT key, value FROM meta WHERE key IN ('widget.enabled', 'widget.notes', 'widget.servers')`)
    .all<{ key: string; value: string }>();
  return parseConfig(new Map(results.map((r) => [r.key, r.value])));
}

/**
 * `?s=` → mã server chuẩn hóa: cắt khoảng trắng, viết hoa, lấy chữ đầu ("vie 991" → "VIE").
 * Rỗng → null (mọi server). Ký tự lạ → "_" (không khớp server nào): khóa cache chỉ có thể là null, mã hợp lệ hoặc "_".
 */
export function normalizeFilter(raw: string | null): string | null {
  const s = (raw ?? '').trim().toUpperCase().split(/\s+/)[0] ?? '';
  if (!s || s === 'ALL' || s === '*') return null;
  return /^[A-Z0-9]{1,4}$/.test(s) ? s : '_';
}

interface Row {
  uuid: string;
  server_uuid: string;
  title: string;
  start_utc: number;
  duration_min: number;
  recurrence: string | null;
  until_utc: number | null;
  is_major: number;
  code: string;
  name: string;
  color: string;
  sort_order: number;
}

const excerpt = (s: string, n: number) => (s.length > n ? `${s.slice(0, n - 1).trimEnd()}…` : s);

export async function buildUpcoming(db: D1Database, cfg: WidgetConfig, now: number, filter: string | null): Promise<WidgetFeed> {
  const base = { ok: true as const, at: new Date(now).toISOString(), filter };
  if (!cfg.enabled || !cfg.servers.length) return { ...base, enabled: false, servers: [], items: [] };

  const open = cfg.servers.slice(0, 50);
  const { results: srv } = await db
    .prepare(`SELECT uuid, code, name, color, sort_order FROM servers WHERE deleted_at IS NULL AND uuid IN (${open.map((_, i) => `?${i + 1}`).join(',')}) ORDER BY sort_order, code`)
    .bind(...open)
    .all<{ uuid: string; code: string; name: string; color: string; sort_order: number }>();
  const servers = srv.map((s) => ({ code: s.code.toUpperCase(), name: s.name, color: s.color }));
  // Lọc trong phạm vi Quản trị đã mở: mã chưa mở (hay lạ) ra danh sách rỗng, không lộ server khác
  const shown = filter === null ? srv : srv.filter((s) => s.code.toUpperCase() === filter);
  if (!shown.length) return { ...base, enabled: true, servers, items: [] };

  const ids = shown.map((s) => s.uuid);
  const { results: rows } = await db
    .prepare(
      `SELECT e.uuid, e.server_uuid, e.title, e.start_utc, e.duration_min, e.recurrence, e.until_utc, e.is_major,
              s.code, s.name, s.color, s.sort_order
       FROM events e JOIN servers s ON s.uuid = e.server_uuid
       WHERE e.deleted_at IS NULL AND s.deleted_at IS NULL AND e.server_uuid IN (${ids.map((_, i) => `?${i + 2}`).join(',')})
         AND ((e.recurrence IS NOT NULL AND (e.until_utc IS NULL OR e.until_utc > ?1)) OR e.start_utc + e.duration_min * 60000 > ?1)`,
    )
    .bind(now, ...ids)
    .all<Row>();

  const items: (WidgetItem & { order: number; uuid: string })[] = [];
  for (const r of rows) {
    const ev: SchedEvent = {
      uuid: r.uuid,
      serverUuid: r.server_uuid,
      title: r.title,
      startUtc: r.start_utc,
      durationMin: r.duration_min,
      recurrence: r.recurrence ? (JSON.parse(r.recurrence) as Recurrence) : null,
      untilUtc: r.until_utc,
    };
    // expand trả cả lần đang diễn ra (có thời lượng, bắt đầu trước now)
    for (const at of expand(ev, now, now + WINDOW).slice(0, MAX_ITEMS)) {
      items.push({
        code: r.code.toUpperCase(),
        name: r.name,
        color: r.color,
        title: r.title,
        startUtc: at,
        endUtc: at + Math.max(0, r.duration_min) * MINUTE,
        major: !!r.is_major,
        vn: wall(at, VN_OFFSET_MIN),
        utc: wall(at, 0, false),
        order: r.sort_order,
        uuid: r.uuid,
      });
    }
  }
  items.sort((a, b) => a.startUtc - b.startUtc || a.order - b.order || a.code.localeCompare(b.code) || a.title.localeCompare(b.title));
  const top = items.slice(0, MAX_ITEMS);

  // Ghi chú sự kiện: chỉ khi Quản trị bật widget.notes (mặc định tắt), cắt ngắn
  const notes = new Map<string, string>();
  if (cfg.notes && top.length) {
    const uu = [...new Set(top.map((i) => i.uuid))];
    const { results } = await db
      .prepare(`SELECT event_uuid, body FROM notes WHERE deleted_at IS NULL AND event_uuid IN (${uu.map((_, i) => `?${i + 1}`).join(',')})`)
      .bind(...uu)
      .all<{ event_uuid: string; body: string }>();
    for (const n of results) notes.set(n.event_uuid, excerpt(n.body.replace(/\s+/g, ' ').trim(), NOTE_MAX));
  }

  return {
    ...base,
    enabled: true,
    servers,
    items: top.map(({ order: _o, uuid, ...it }) => (notes.has(uuid) ? { ...it, note: notes.get(uuid)! } : it)),
  };
}

// ---------- Quản trị: GET/POST /admin/widget ----------

export async function widgetView(db: D1Database) {
  const cfg = await widgetConfig(db);
  const { results } = await db
    .prepare(`SELECT uuid, code, name FROM servers WHERE deleted_at IS NULL ORDER BY sort_order, code`)
    .all<{ uuid: string; code: string; name: string }>();
  const open = new Set(cfg.servers);
  return {
    enabled: cfg.enabled,
    notes: cfg.notes,
    servers: results.map((s) => ({ code: s.code.toUpperCase(), name: s.name, published: open.has(s.uuid) })),
  };
}

/** body: { enabled?: bool, notes?: bool, servers?: "all" | ["VIE", "RFF 283", …] } (mã server, hoặc "mã tên"). */
export async function saveWidget(db: D1Database, body: unknown): Promise<D1PreparedStatement[]> {
  const o = (body ?? {}) as Record<string, unknown>;
  const set = (key: string, value: string) =>
    db.prepare(`INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value`).bind(key, value);
  const ops: D1PreparedStatement[] = [];
  for (const [field, key] of [['enabled', 'widget.enabled'], ['notes', 'widget.notes']] as const) {
    if (o[field] === undefined) continue;
    if (typeof o[field] !== 'boolean') throw new BadRequest(`${field} phải là true/false`);
    ops.push(set(key, o[field] ? '1' : '0'));
  }
  if (o.servers !== undefined) {
    const { results } = await db
      .prepare(`SELECT uuid, code, name FROM servers WHERE deleted_at IS NULL`)
      .all<{ uuid: string; code: string; name: string }>();
    let picked: string[];
    if (o.servers === 'all') picked = results.map((s) => s.uuid);
    else if (Array.isArray(o.servers) && o.servers.length <= 50 && o.servers.every((x) => typeof x === 'string')) {
      picked = [];
      for (const raw of o.servers as string[]) {
        const want = raw.trim().toUpperCase().replace(/\s+/g, ' ');
        if (!want) continue;
        const hit = results.filter((s) => `${s.code.toUpperCase()} ${s.name.toUpperCase()}` === want || s.code.toUpperCase() === want);
        if (!hit.length) throw new BadRequest(`không có server "${raw.trim().slice(0, 40)}"`);
        picked.push(...hit.map((s) => s.uuid));
      }
    } else throw new BadRequest('servers phải là "all" hoặc danh sách mã server');
    ops.push(set('widget.servers', JSON.stringify([...new Set(picked)])));
  }
  return ops;
}
