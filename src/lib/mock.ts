/**
 * Backend giả lập để mở giao diện bằng trình duyệt (`npm run dev`) mà không cần Rust.
 * Bám theo hành vi của calendar-core ở mức đủ để xem và chỉnh UI; dữ liệu chỉ nằm trong bộ nhớ.
 * Thêm `?banner` vào URL widget để xem mini-banner nhắc việc, `?empty` để xem lúc chưa có server.
 * Phân quyền: mặc định Quản trị; `?viewer` = máy Chỉ xem, `?revoked` = mã bị thu hồi, `?unconfigured` = máy mới.
 */
import type {
  DemoCleared, EventDraft, EventRecord, NotifyConfig, Role, ShareInfo, SyncStatus, Ms, Occurrence, ReminderPayload, Server, Settings,
} from './types';
import { DEFAULT_SETTINGS } from './types';
import { DAY, HOUR, MINUTE } from './time';

type Handler = (payload: never) => void;
const listeners = new Map<string, Set<Handler>>();

function emit(event: string, payload: unknown) {
  for (const cb of listeners.get(event) ?? []) (cb as (p: unknown) => void)(payload);
}

export async function listen<T>(event: string, cb: (p: T) => void): Promise<() => void> {
  const set = listeners.get(event) ?? new Set();
  set.add(cb as Handler);
  listeners.set(event, set);
  return () => set.delete(cb as Handler);
}

// ---------- Kho dữ liệu ----------

let servers: Server[] = [];
let events: EventRecord[] = [];
/** Ghi chú gắn với sự kiện (0.6.0 bỏ ghi chú server). */
const notes = new Map<number, string>();
let settings: Settings = { ...DEFAULT_SETTINGS };
const states = new Map<string, { done: boolean; snooze: Ms | null }>();
let seq = 1;
const id = () => seq++;
/** id của dòng thuộc dữ liệu mẫu. Sửa thì thành của người dùng. */
const demo = new Set<number>();

/** 0 = Chủ Nhật, theo giờ UTC của game (mọi server UTC+0). */
const weekday = (at: Ms) => (((Math.floor(at / DAY) + 4) % 7) + 7) % 7;

function expand(e: EventRecord, from: Ms, to: Ms): Ms[] {
  const dur = Math.max(0, e.durationMin) * MINUTE;
  const touches = (at: Ms) => at < to && (at >= from || at + dur > from);
  const r = e.recurrence;
  if (!r) return touches(e.startUtc) ? [e.startUtc] : [];
  const period = r.kind === 'daily' ? r.every * DAY : r.kind === 'interval' ? Math.max(15, r.everyMin) * MINUTE : DAY;
  const out: Ms[] = [];
  const lo = from - dur;
  for (let k = lo > e.startUtc ? Math.floor((lo - e.startUtc) / period) : 0; out.length < 5000; k++) {
    const at = e.startUtc + k * period;
    if (at >= to || (e.untilUtc !== null && at > e.untilUtc)) break;
    if (r.kind === 'weekly' && !r.days.includes(weekday(at))) continue;
    if (touches(at)) out.push(at);
  }
  return out;
}

function seed(now: Ms) {
  const mk = (code: string, name: string, color: Server['color']) => {
    const kept = servers.find((x) => demo.has(x.id) && x.code === code && x.name === name);
    if (kept) return kept.id;
    const s: Server = { id: id(), code, name, color, sortOrder: servers.length + 1 };
    servers.push(s);
    demo.add(s.id);
    return s.id;
  };
  const s1 = mk('S1', '1286 Main', 's1');
  const s2 = mk('S2', '1530 Farm', 's2');
  const s3 = mk('S3', '1702 Alt', 's3');
  const s4 = mk('S4', '2051 Mùa mới', 's4');
  const d0 = Math.floor(now / DAY) * DAY;
  const at = (h: number, m: number) => d0 - 7 * DAY + h * HOUR + m * MINUTE;
  const soon = (m: number) => (Math.floor(now / MINUTE) + 1 + m) * MINUTE;
  const daily = { kind: 'daily', every: 1 } as const;
  const rows: [number, string, Ms, number, EventRecord['recurrence'], boolean][] = [
    [s1, 'Reset ngày', at(0, 0), 0, daily, false],
    [s1, 'Rally Behemoth', at(7, 24), 0, daily, false],
    [s1, 'Giải đấu liên minh', at(13, 0), 60, { kind: 'weekly', days: [6] }, true],
    [s2, 'Nhận quà đăng nhập', at(7, 0), 0, daily, false],
    [s2, 'Gia hạn khiên', at(7, 57), 0, { kind: 'daily', every: 2 }, false],
    [s2, 'Săn Behemoth cấp 4', at(11, 30), 30, { kind: 'weekly', days: [1, 3, 5] }, false],
    [s2, 'Đổi ca farm', at(15, 0), 0, daily, false],
    [s3, 'Hỗ trợ xây dựng', at(2, 15), 0, daily, false],
    [s3, 'Tiếp viện thành chính', at(1, 30), 0, { kind: 'interval', everyMin: 240 }, false],
    [s4, 'Reset ngày', at(0, 0), 0, daily, false],
    [s4, 'Họp liên minh', at(13, 0), 45, { kind: 'weekly', days: [0, 3] }, false],
    [s4, 'Mở rương liên minh', at(9, 15), 0, daily, false],
    [s2, 'Thử thông báo', soon(5), 0, null, false],
    [s3, 'Sự kiện Tiền tuyến', soon(-26), 90, null, false],
    [s3, 'Chiến trường liên minh', soon(120), 60, null, true],
  ];
  const added: EventRecord[] = [];
  for (const [serverId, title, startUtc, durationMin, recurrence, isMajor] of rows) {
    added.push({ id: id(), serverId, title, startUtc, durationMin, recurrence, untilUtc: null, isMajor });
  }
  events.push(...added);
  const rally = added[1]!;
  notes.set(rally.id, 'Mang kỵ binh, tập trung cổng Bắc. Ping nhóm Discord trước 5 phút.');
  for (const x of added) demo.add(x.id);
  // Giả lập đã dùng một tuần: việc kết thúc quá 1 giờ được tick, trừ Rally Behemoth hôm nay
  for (const e of added) {
    for (const a of expand(e, now - 7 * DAY, now - HOUR)) {
      const end = a + e.durationMin * MINUTE;
      if (end > now - HOUR || (e.id === rally.id && a >= now - DAY)) continue;
      states.set(`${e.id}:${a}`, { done: true, snooze: null });
    }
  }
}
seed(Date.now());

/** Giống Db::clear_demo: server mẫu còn việc của người dùng thì giữ lại. */
function clearDemo(): DemoCleared {
  const before = { servers: servers.length, events: events.length };
  events = events.filter((e) => !demo.has(e.id));
  for (const k of [...notes.keys()]) if (!events.some((e) => e.id === k)) notes.delete(k);
  const used = new Set(events.map((e) => e.serverId));
  servers = servers.filter((x) => !demo.has(x.id) || used.has(x.id));
  for (const k of [...states.keys()]) if (!events.some((e) => k.startsWith(`${e.id}:`))) states.delete(k);
  return {
    servers: before.servers - servers.length,
    events: before.events - events.length,
    keptServers: servers.filter((x) => demo.has(x.id)).length,
  };
}

// Thêm `?empty` vào URL để xem trạng thái chưa có server (như sau khi xóa dữ liệu mẫu)
if (typeof location !== 'undefined' && new URLSearchParams(location.search).has('empty')) clearDemo();

function occurrences(from: Ms, to: Ms): Occurrence[] {
  const out: Occurrence[] = [];
  for (const e of events) {
    if (!servers.some((x) => x.id === e.serverId)) continue;
    for (const at of expand(e, from, to)) {
      const st = states.get(`${e.id}:${at}`);
      out.push({
        eventId: e.id, serverId: e.serverId, title: e.title, atUtc: at, endUtc: at + e.durationMin * MINUTE,
        isMajor: e.isMajor, recurring: !!e.recurrence, remindOffsets: [5], done: !!st?.done,
        snoozeUntil: st?.snooze ?? null, note: notes.get(e.id) ?? null,
      });
    }
  }
  return out.sort((a, b) => a.atUtc - b.atUtc || a.serverId - b.serverId);
}

const changed = (scope: string) => queueMicrotask(() => emit('data-changed', scope));

// Đồng bộ + phân quyền giả
const q = typeof location !== 'undefined' ? new URLSearchParams(location.search) : new URLSearchParams();
const mockRole: Role = q.has('unconfigured') ? 'unconfigured' : q.has('viewer') || q.has('revoked') ? 'viewer' : 'admin';
let sync: SyncStatus = {
  configured: mockRole !== 'unconfigured',
  url: mockRole === 'unconfigured' ? null : 'https://calendar-callofdragons.example.workers.dev',
  running: false,
  lastOkAt: Date.now() - 42_000,
  lastError: q.has('revoked') ? 'Mã chia sẻ đã bị thu hồi. Nhập chuỗi chia sẻ mới trong Cài đặt.' : null,
  pending: 0,
  role: mockRole,
  revoked: q.has('revoked'),
  label: mockRole === 'viewer' ? 'Anh em RFF' : null,
  allowedServers: mockRole === 'viewer' ? 2 : null,
};
let shares: ShareInfo[] = [
  { id: 'a1b2c3d4-0000-4000-8000-000000000001', label: 'Anh em RFF', servers: ['RFF 283'], createdAt: Date.now() - 3 * DAY, lastSeenAt: Date.now() - 6 * MINUTE },
];
let notify: NotifyConfig = { telegram: { connected: true, enabled: true }, discord: { connected: true, enabled: true, roleId: null } };
// Máy mới: không có dữ liệu mẫu (khớp 0.5.0)
if (mockRole === 'unconfigured') clearDemo();
const emitSync = () => queueMicrotask(() => emit('sync-status', { ...sync }));

/** Chặn ghi giống `access::require_admin` bên Rust. */
function requireAdmin() {
  if (sync.role === 'admin' && !sync.revoked) return;
  if (sync.role === 'viewer') throw sync.revoked ? 'Mã chia sẻ đã bị thu hồi. Nhập chuỗi chia sẻ mới trong Cài đặt.' : 'Máy này ở chế độ Chỉ xem: không thêm, sửa hay xóa được lịch.';
  throw 'Chưa kết nối: nhập chuỗi chia sẻ (hoặc mã Quản trị) trong Cài đặt > Đồng bộ & Phân quyền.';
}
const guarded = new Set([
  'save_server', 'delete_server', 'create_events', 'update_event', 'delete_event', 'set_event_note', 'notify_get', 'notify_set',
  'reset_demo', 'clear_demo_data', 'open_inbox', 'sync_test', 'sync_export_admin', 'share_create', 'share_list', 'share_revoke',
]);

const handlers: Record<string, (a: Record<string, any>) => unknown> = {
  bootstrap: () => ({ servers, settings, autostart: false }),
  list_servers: () => servers,
  save_server: ({ input }) => {
    const existing = servers.find((s) => s.id === input.id);
    // Mọi server giờ UTC+0: chỉ còn tên, mã, màu
    const s: Server = { name: input.name, color: input.color, code: String(input.code).toUpperCase(), id: existing?.id ?? id(), sortOrder: existing?.sortOrder ?? servers.length + 1 };
    demo.delete(s.id);
    servers = existing ? servers.map((x) => (x.id === s.id ? s : x)) : [...servers, s];
    changed('servers');
    return s;
  },
  delete_server: ({ id: sid }) => {
    servers = servers.filter((s) => s.id !== sid);
    events = events.filter((e) => e.serverId !== sid);
    changed('all');
  },
  list_occurrences: ({ from, to }) => occurrences(from, to),
  get_event: ({ id: eid }) => ({ event: events.find((e) => e.id === eid), note: notes.get(eid) ?? null }),
  create_events: ({ drafts }) => {
    if (!drafts.length) throw 'Chọn ít nhất một server';
    const ids = (drafts as EventDraft[]).map((d) => {
      const e = { ...d, id: id() };
      events.push(e);
      return e.id;
    });
    changed('events');
    return ids;
  },
  update_event: ({ id: eid, draft }) => {
    events = events.map((e) => (e.id === eid ? { ...draft, id: eid } : e));
    demo.delete(eid);
    changed('events');
  },
  delete_event: ({ id: eid }) => {
    events = events.filter((e) => e.id !== eid);
    changed('events');
  },
  set_done: ({ eventId, occUtc, done }) => {
    states.set(`${eventId}:${occUtc}`, { done, snooze: null });
    changed('states');
  },
  snooze: ({ eventId, occUtc, minutes }) => {
    const until = Date.now() + minutes * MINUTE;
    const k = `${eventId}:${occUtc}`;
    states.set(k, { done: states.get(k)?.done ?? false, snooze: until });
    changed('states');
    return until;
  },
  set_event_note: ({ eventId, body }) => {
    if (String(body).trim()) notes.set(eventId, String(body).trim());
    else notes.delete(eventId);
    changed('events');
  },

  save_settings: ({ settings: s }) => {
    settings = { ...s };
    queueMicrotask(() => emit('settings-changed', settings));
    return settings;
  },
  set_autostart: ({ enabled }) => enabled,
  test_sound: () => undefined,
  reset_demo: () => {
    clearDemo();
    seed(Date.now());
    changed('all');
  },
  clear_demo_data: () => {
    const r = clearDemo();
    if (settings.widgetFilter !== null && !servers.some((x) => x.id === settings.widgetFilter)) {
      settings = { ...settings, widgetFilter: null };
      queueMicrotask(() => emit('settings-changed', settings));
    }
    changed('all');
    return r;
  },
  widget_ready: () => undefined,
  sync_status: () => ({ ...sync }),
  sync_connect: ({ text }) => {
    if (!/"(calendar|moc)_config"/.test(String(text))) throw 'Dán nguyên chuỗi chia sẻ (bắt đầu bằng {"calendar_config"…)';
    const viewer = /"role"\s*:\s*"viewer"/.test(String(text));
    if (viewer) {
      clearDemo();
      changed('all');
    }
    sync = {
      ...sync, configured: true, url: 'https://calendar-callofdragons.example.workers.dev', lastOkAt: Date.now(), lastError: null,
      role: viewer ? 'viewer' : 'admin', revoked: false, label: viewer ? 'Chia sẻ thử nghiệm' : null, allowedServers: null,
    };
    emitSync();
    return { ...sync };
  },
  sync_disconnect: () => {
    sync = { ...sync, configured: false, url: null, lastOkAt: null, lastError: null, role: 'unconfigured', revoked: false, label: null, allowedServers: null };
    emitSync();
    return { ...sync };
  },
  sync_now: () => ({ ...(sync = { ...sync, lastOkAt: Date.now(), pending: 0 }) }),
  sync_export_admin: () => '{"calendar_config":1,"role":"admin","sync":{"url":"https://calendar-callofdragons.example.workers.dev","secret":"cca_demo_khong_phai_ma_that_000000000000"}}',
  sync_test: () => undefined,
  share_create: ({ label, serverIds }) => {
    if (!String(label).trim()) throw 'Đặt tên cho mã (vd "Anh em RFF")';
    if (Array.isArray(serverIds) && !serverIds.length) throw 'Chọn ít nhất một server';
    const info: ShareInfo = {
      id: crypto.randomUUID(), label: String(label).trim(),
      servers: Array.isArray(serverIds) ? servers.filter((s) => serverIds.includes(s.id)).map((s) => `${s.code} ${s.name}`) : null,
      createdAt: Date.now(), lastSeenAt: null,
    };
    shares = [info, ...shares];
    const share = JSON.stringify({ calendar_config: 1, role: 'viewer', sync: { url: sync.url, secret: 'ccv_demo_' + info.id.replaceAll('-', '') } });
    return { info, share };
  },
  notify_get: () => notify,
  notify_set: ({ patch }) => {
    if (patch.discordRoleId !== undefined && patch.discordRoleId !== '' && !/^\d{5,25}$/.test(patch.discordRoleId)) throw 'Role ID là dãy số 5 đến 25 chữ số';
    notify = {
      telegram: { ...notify.telegram, enabled: patch.telegram ?? notify.telegram.enabled },
      discord: { ...notify.discord, enabled: patch.discord ?? notify.discord.enabled, roleId: patch.discordRoleId === undefined ? notify.discord.roleId : patch.discordRoleId || null },
    };
    return notify;
  },
  share_list: () => shares,
  share_revoke: ({ id: sid }) => {
    shares = shares.filter((s) => s.id !== sid);
  },
  inbox_dir: () => 'C:\\Users\\Player\\CalendarCallofdragons\\inbox',
  open_inbox: () => undefined,
  open_main: () => undefined,
  hide_main: () => undefined,
  take_main_intent: () => null,
  banners_cleared: () => undefined,
};

export async function invoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  const h = handlers[cmd];
  if (!h) throw `Mock chưa hỗ trợ lệnh ${cmd}`;
  if (guarded.has(cmd)) requireAdmin();
  // Đi qua JSON giống IPC thật: tách khỏi proxy $state của Svelte và tránh chia sẻ tham chiếu
  const plain = JSON.parse(JSON.stringify(args)) as Record<string, any>;
  const out = h(plain);
  return (out === undefined ? undefined : JSON.parse(JSON.stringify(out))) as T;
}

// Xem trước mini-banner
if (typeof location !== 'undefined' && new URLSearchParams(location.search).has('banner')) {
  setTimeout(() => {
    const e = events[1]!;
    const occ = occurrences(Date.now() - DAY, Date.now() + DAY).find((o) => o.eventId === e.id && !o.done);
    const payload: ReminderPayload = {
      eventId: e.id, serverId: e.serverId, title: e.title, occUtc: occ?.atUtc ?? Date.now(), endUtc: occ?.endUtc ?? Date.now(),
      fireAt: Date.now(), offsetMin: 5, sound: true, headline: `${e.title} sau 5 phút`,
    };
    emit('reminder', payload);
  }, 300);
}
