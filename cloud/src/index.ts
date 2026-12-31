// calendar-callofdragons: đồng bộ lịch Calendar Callofdragons giữa nhiều máy + nhắc việc 24/7 qua Telegram và Discord.
// Mọi token nằm trong Cloudflare Secrets (wrangler secret put) hoặc D1 dạng hash, không có trong mã nguồn.
//
// Phân quyền (0.5.0):
//   Admin  (ADMIN_SECRET): mọi endpoint, gồm GET/POST /admin/notify (bật/tắt kênh Telegram, Discord, Role ID).
//   Viewer (mã ccv_… trong viewer_tokens): chỉ GET /auth/whoami và GET /sync/pull (đã lọc). Endpoint khác → 403.
//   Token sai, đã thu hồi, hay thiếu → 401 trên mọi endpoint trừ /, /health và /widget/upcoming.
//
// Widget Home Screen (0.6.0): GET /widget/upcoming công khai, chỉ đọc, KHÔNG nhận token (widget trong app Claude không được mang mã).
//   Mặc định tắt; Quản trị bật và chọn server qua GET/POST /admin/widget (cloud\WIDGET.bat). Tắt thì vẫn 200 với enabled:false.

import {
  AuthError,
  authenticate,
  BadInput,
  createViewerToken,
  listViewerTokens,
  recordFailure,
  revokeViewerToken,
  tooManyFailures,
  touchViewer,
  viewerOverLimit,
  whoami,
  type Role,
} from './auth';
import { APP_NAME, discordPayloads, telegramText, validRoleId, type Item } from './format';
import { between, GRACE, LEAD_MIN, MINUTE, stateKey, type OccState, type Recurrence, type SchedEvent } from './schedule';
import { BadRequest, pull, push, validate } from './sync';
import { buildUpcoming, normalizeFilter, saveWidget, widgetConfig, widgetView } from './widget';

export interface Env {
  DB: D1Database;
  /** Mã Quản trị (≥ 32 ký tự). SYNC_SECRET của bản 0.4.0 không còn được nhận. */
  ADMIN_SECRET?: string;
  TELEGRAM_BOT_TOKEN?: string;
  TELEGRAM_CHAT_ID?: string;
  DISCORD_WEBHOOK_URL?: string;
  /** Chỉ để test: thay https://api.telegram.org bằng máy chủ giả. */
  TELEGRAM_API?: string;
  /** Tên Worker (wrangler.toml [vars]): mỗi Worker ghi nhịp cron riêng, để biết Worker nào đang chạy cron. */
  WORKER_NAME?: string;
  /** Số lần xác thực sai/phút/IP trước khi trả 429 (mặc định 20). */
  AUTH_FAIL_LIMIT?: string;
}

const json = (data: unknown, status = 200) =>
  new Response(JSON.stringify(data), {
    status,
    headers: { 'content-type': 'application/json; charset=utf-8', 'cache-control': 'no-store' },
  });

/** Body lớn nhất nhận vào (push tối đa 40 dòng, ghi chú ≤ 4000 ký tự): chặn request phình bất thường. */
const MAX_BODY = 512 * 1024;

async function readJson(req: Request): Promise<unknown> {
  const len = Number(req.headers.get('content-length') ?? 0);
  if (len > MAX_BODY) throw new BadRequest('body quá lớn');
  const text = await req.text();
  if (text.length > MAX_BODY) throw new BadRequest('body quá lớn');
  return text ? JSON.parse(text) : {};
}

const forbidden = () => json({ ok: false, error: 'forbidden: mã Chỉ xem không được ghi' }, 403);

/** `wrangler secret put` nhận từ stdin có thể kèm xuống dòng: cắt khoảng trắng hai đầu. */
function clean(raw: Env): Env {
  const t = (v?: string) => (v === undefined ? undefined : v.trim());
  return {
    ...raw,
    ADMIN_SECRET: t(raw.ADMIN_SECRET) || undefined,
    TELEGRAM_BOT_TOKEN: t(raw.TELEGRAM_BOT_TOKEN) || undefined,
    TELEGRAM_CHAT_ID: t(raw.TELEGRAM_CHAT_ID) || undefined,
    DISCORD_WEBHOOK_URL: t(raw.DISCORD_WEBHOOK_URL) || undefined,
  };
}

export default {
  async fetch(req: Request, rawEnv: Env, ctx: ExecutionContext): Promise<Response> {
    const env = clean(rawEnv);
    const url = new URL(req.url);
    if (url.pathname === '/' || url.pathname === '/health') return json({ ok: true, service: env.WORKER_NAME ?? 'calendar-callofdragons' });
    const now = Date.now();
    const ip = req.headers.get('cf-connecting-ip') ?? 'local';
    // Feed công khai cho widget: đi trước xác thực, không đụng tới bộ đếm lỗi xác thực
    if (url.pathname === '/widget/upcoming') {
      try {
        return await widgetFeed(req, url, env, ctx, now, ip);
      } catch (e) {
        console.error('widget', e instanceof Error ? e.message : 'error');
        return json({ ok: false, error: 'internal' }, 500);
      }
    }
    if (tooManyFailures(ip, now, Number(env.AUTH_FAIL_LIMIT) || undefined)) return json({ ok: false, error: 'too many requests' }, 429);
    let role: Role | null;
    try {
      role = await authenticate(req, env.ADMIN_SECRET, env.DB);
    } catch (e) {
      console.error('auth', e instanceof Error ? e.message : 'error');
      return json({ ok: false, error: 'internal' }, 500);
    }
    if (!role) {
      recordFailure(ip, now);
      return json({ ok: false, error: 'unauthorized' }, 401);
    }
    try {
      return await route(req, url, env, role, now, ctx);
    } catch (e) {
      if (e instanceof BadRequest || e instanceof BadInput || e instanceof SyntaxError) return json({ ok: false, error: e.message }, 400);
      if (e instanceof AuthError) return json({ ok: false, error: e.message }, e.status);
      console.error(e instanceof Error ? e.message : e);
      return json({ ok: false, error: 'internal' }, 500);
    }
  },

  async scheduled(ctrl: ScheduledController, rawEnv: Env, ctx: ExecutionContext): Promise<void> {
    // Cron thường chạy trễ vài giây sau đầu phút: lấy giờ thật để không gửi sớm
    const env = clean(rawEnv);
    const now = Math.max(ctrl.scheduledTime, Date.now());
    ctx.waitUntil(
      runCron(env, now).finally(() => setMeta(env.DB, `cron.seen.${env.WORKER_NAME ?? 'unknown'}`, String(now)).run()),
    );
  },
} satisfies ExportedHandler<Env>;

async function route(req: Request, url: URL, env: Env, role: Role, now: number, ctx: ExecutionContext): Promise<Response> {
  const key = `${req.method} ${url.pathname}`;
  const revoke = /^\/admin\/viewer-tokens\/([0-9a-f-]{36})\/revoke$/i.exec(url.pathname);

  // Người xem: chỉ hai endpoint đọc, mọi thứ khác (kể cả đường dẫn lạ) là 403
  if (role.kind === 'viewer') {
    if (viewerOverLimit(role.id, now)) return json({ ok: false, error: 'too many requests' }, 429);
    const touched = touchViewer(env.DB, role, now);
    if (touched) ctx.waitUntil(touched);
    if (key === 'GET /auth/whoami') return json(whoami(role));
    if (key === 'GET /sync/pull') {
      const since = parseSince(url);
      // 0.6.0 bỏ ghi chú server: người xem chỉ nhận ghi chú gắn với sự kiện, kể cả mã cũ từng bật ghi chú server
      return json({ ok: true, role: 'viewer', ...(await pull(env.DB, since, { allowed: role.allowed, serverNotes: false })) });
    }
    return forbidden();
  }

  if (revoke && req.method === 'POST') {
    const done = await revokeViewerToken(env.DB, revoke[1]!, now);
    return done ? json({ ok: true, revoked: true }) : json({ ok: false, error: 'không có mã này (hoặc đã thu hồi)' }, 404);
  }
  switch (key) {
    case 'GET /auth/whoami':
      return json(whoami(role));
    case 'POST /sync/push': {
      const rev = await push(env.DB, validate(await readJson(req)));
      return json({ ok: true, rev });
    }
    case 'GET /sync/pull':
      return json({ ok: true, role: 'admin', ...(await pull(env.DB, parseSince(url))) });
    case 'GET /status':
      return json({ ok: true, ...(await status(env)) });
    case 'POST /test/telegram':
      return json(await testTelegram(env));
    case 'POST /test/discord':
      return json(await testDiscord(env));
    case 'POST /admin/viewer-tokens':
      return json({ ok: true, ...(await createViewerToken(env.DB, await readJson(req), now)) });
    case 'GET /admin/viewer-tokens':
      return json({ ok: true, tokens: await listViewerTokens(env.DB) });
    case 'GET /admin/widget':
      return json({ ok: true, ...(await widgetView(env.DB)) });
    case 'POST /admin/widget': {
      const ops = await saveWidget(env.DB, await readJson(req));
      if (ops.length) await env.DB.batch(ops);
      ctx.waitUntil(purgeWidgetCache(url.origin, env.DB));
      return json({ ok: true, ...(await widgetView(env.DB)) });
    }
    case 'GET /admin/notify':
      return json({ ok: true, ...(await notifyView(env)) });
    case 'POST /admin/notify':
      await saveNotify(env.DB, await readJson(req));
      return json({ ok: true, ...(await notifyView(env)) });
    default:
      return json({ ok: false, error: 'not found' }, 404);
  }
}

function parseSince(url: URL): number {
  const since = Number(url.searchParams.get('since') ?? 0);
  if (!Number.isSafeInteger(since) || since < 0) throw new BadRequest('since không hợp lệ');
  return since;
}

// ---------- Kênh nhắc (một chỗ cho mọi sự kiện) ----------

interface NotifyConfig {
  telegram: boolean;
  discord: boolean;
  discordRoleId: string | null;
}

const meta = async (db: D1Database, key: string) =>
  (await db.prepare(`SELECT value FROM meta WHERE key = ?1`).bind(key).first<{ value: string }>())?.value ?? null;
const setMeta = (db: D1Database, key: string, value: string) =>
  db.prepare(`INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value`).bind(key, value);

/** Bật/tắt kênh do Quản trị chỉnh trong Cài đặt. Chưa chỉnh lần nào: mọi kênh đã kết nối đều bật. */
async function notifyConfig(db: D1Database): Promise<NotifyConfig> {
  const { results } = await db
    .prepare(`SELECT key, value FROM meta WHERE key IN ('notify.telegram', 'notify.discord', 'notify.discord_role')`)
    .all<{ key: string; value: string }>();
  const m = new Map(results.map((r) => [r.key, r.value]));
  return {
    telegram: m.get('notify.telegram') !== '0',
    discord: m.get('notify.discord') !== '0',
    discordRoleId: validRoleId(m.get('notify.discord_role')) ? m.get('notify.discord_role')! : null,
  };
}

async function notifyView(env: Env) {
  const c = await notifyConfig(env.DB);
  return {
    telegram: { connected: !!(env.TELEGRAM_BOT_TOKEN && env.TELEGRAM_CHAT_ID), enabled: c.telegram },
    discord: { connected: !!env.DISCORD_WEBHOOK_URL, enabled: c.discord, roleId: c.discordRoleId },
  };
}

async function saveNotify(db: D1Database, body: unknown) {
  const o = (body ?? {}) as Record<string, unknown>;
  const ops: D1PreparedStatement[] = [];
  for (const [field, key] of [['telegram', 'notify.telegram'], ['discord', 'notify.discord']] as const) {
    if (o[field] === undefined) continue;
    if (typeof o[field] !== 'boolean') throw new BadRequest(`${field} phải là true/false`);
    ops.push(setMeta(db, key, o[field] ? '1' : '0'));
  }
  if (o.discordRoleId !== undefined) {
    const r = o.discordRoleId === null ? '' : typeof o.discordRoleId === 'string' ? o.discordRoleId.trim() : null;
    if (r === null || (r !== '' && !validRoleId(r))) throw new BadRequest('Role ID là dãy số 5 đến 25 chữ số (để trống nếu không tag ai)');
    ops.push(setMeta(db, 'notify.discord_role', r));
  }
  if (!ops.length) throw new BadRequest('không có gì để lưu');
  await db.batch(ops);
}

// ---------- Cron mỗi phút ----------

interface EventJoin {
  uuid: string;
  server_uuid: string;
  title: string;
  start_utc: number;
  duration_min: number;
  recurrence: string | null;
  until_utc: number | null;
  is_major: number;
  s_code: string;
  s_name: string;
  s_color: string;
}

export async function runCron(env: Env, now: number): Promise<{ sent: number; failed: number }> {
  const db = env.DB;
  const last = Number((await meta(db, 'cron.last')) ?? now - MINUTE);
  // Worker ngừng lâu (sự cố) thì không bắn dồn: chỉ nhìn lại tối đa GRACE, như app PC
  const after = Math.min(Math.max(last, now - GRACE), now);
  // 0.6.0: bật/tắt kênh và Role ID chỉnh một chỗ trong Cài đặt, không còn cờ riêng từng sự kiện/server
  const cfg = await notifyConfig(db);
  const tg = !!(env.TELEGRAM_BOT_TOKEN && env.TELEGRAM_CHAT_ID) && cfg.telegram;
  const dc = !!env.DISCORD_WEBHOOK_URL && cfg.discord;
  if (!tg && !dc) {
    await setMeta(db, 'cron.last', String(now)).run();
    return { sent: 0, failed: 0 };
  }

  const { results: rows } = await db.prepare(
    `SELECT e.uuid, e.server_uuid, e.title, e.start_utc, e.duration_min, e.recurrence, e.until_utc, e.is_major,
            s.code AS s_code, s.name AS s_name, s.color AS s_color
     FROM events e JOIN servers s ON s.uuid = e.server_uuid
     WHERE e.deleted_at IS NULL AND s.deleted_at IS NULL
       AND ((e.recurrence IS NOT NULL AND (e.until_utc IS NULL OR e.until_utc > ?1)) OR e.start_utc > ?1)
     ORDER BY s.sort_order, s.code, e.title`,
  ).bind(after).all<EventJoin>();
  if (!rows.length) {
    await setMeta(db, 'cron.last', String(now)).run();
    return { sent: 0, failed: 0 };
  }

  const events: SchedEvent[] = rows.map((r) => ({
    uuid: r.uuid,
    serverUuid: r.server_uuid,
    title: r.title,
    startUtc: r.start_utc,
    durationMin: r.duration_min,
    recurrence: r.recurrence ? (JSON.parse(r.recurrence) as Recurrence) : null,
    untilUtc: r.until_utc,
  }));
  const lead = LEAD_MIN * MINUTE;
  const { results: stRows } = await db.prepare(
    `SELECT event_uuid, occ_utc, done_at, skipped, snooze_until FROM occurrence_state
     WHERE (occ_utc > ?1 AND occ_utc <= ?2) OR (snooze_until > ?1 AND snooze_until <= ?3)`,
  ).bind(after, now + lead + 1, now).all<{ event_uuid: string; occ_utc: number; done_at: number | null; skipped: number; snooze_until: number | null }>();
  const states = new Map<string, OccState>(
    stRows.map((s) => [stateKey(s.event_uuid, s.occ_utc), { doneAt: s.done_at, skipped: !!s.skipped, snoozeUntil: s.snooze_until }]),
  );
  // Tin gom theo thứ tự server rồi tên (đúng thứ tự câu SELECT)
  const order = new Map(rows.map((r, i) => [r.uuid, i]));
  const due = between(events, states, after, now).sort(
    (a, b) => a.fireAt - b.fireAt || (order.get(a.eventUuid) ?? 0) - (order.get(b.eventUuid) ?? 0),
  );
  if (!due.length) {
    await setMeta(db, 'cron.last', String(now)).run();
    return { sent: 0, failed: 0 };
  }

  const byUuid = new Map(rows.map((r) => [r.uuid, r]));
  const uuids = [...new Set(due.map((d) => d.eventUuid))];
  const notes = new Map<string, string>();
  for (let i = 0; i < uuids.length; i += 90) {
    const chunk = uuids.slice(i, i + 90);
    const { results } = await db.prepare(
      `SELECT event_uuid, body FROM notes WHERE deleted_at IS NULL AND event_uuid IN (${chunk.map((_, j) => `?${j + 1}`).join(',')})`,
    ).bind(...chunk).all<{ event_uuid: string; body: string }>();
    for (const n of results) notes.set(n.event_uuid, n.body);
  }

  // Giành quyền gửi: chỉ dòng INSERT được mới gửi, nên hai lần cron chồng nhau không bắn trùng
  const claim = async (keys: string[]): Promise<Set<string>> => {
    const won = new Set<string>();
    for (let i = 0; i < keys.length; i += 40) {
      const chunk = keys.slice(i, i + 40);
      const { results } = await db.prepare(
        `INSERT OR IGNORE INTO sent_notifications (key, sent_at) VALUES ${chunk.map((_, j) => `(?${j + 1}, ${Date.now()})`).join(',')} RETURNING key`,
      ).bind(...chunk).all<{ key: string }>();
      for (const r of results) won.add(r.key);
    }
    return won;
  };
  const release = (keys: string[]) =>
    keys.length ? db.prepare(`DELETE FROM sent_notifications WHERE key IN (${keys.map((_, i) => `?${i + 1}`).join(',')})`).bind(...keys).run() : null;

  const item = (d: (typeof due)[number]): Item => {
    const r = byUuid.get(d.eventUuid)!;
    return {
      serverLabel: `${r.s_code} ${r.s_name}`,
      serverColor: r.s_color,
      title: r.title,
      occUtc: d.occUtc,
      offsetMin: d.offsetMin,
      isMajor: !!r.is_major,
      note: notes.get(d.eventUuid) ?? null,
    };
  };
  const keyOf = (ch: string, d: (typeof due)[number]) => `${ch}|${d.eventUuid}|${d.occUtc}|${d.offsetMin ?? `s${d.fireAt}`}`;

  let sent = 0;
  let failed = 0;
  let retryFrom = now;

  if (tg) {
    const won = await claim(due.map((d) => keyOf('tg', d)));
    const mine = due.filter((d) => won.has(keyOf('tg', d)));
    if (mine.length) {
      // Mọi lời nhắc cùng một lượt cron (cùng phút) gom vào một tin
      const ok = await sendTelegram(env, telegramText(mine.map(item)));
      if (ok) sent += mine.length;
      else {
        failed += mine.length;
        await release(mine.map((d) => keyOf('tg', d)));
        retryFrom = Math.min(retryFrom, ...mine.map((d) => d.fireAt - 1));
      }
    }
  }
  if (dc) {
    const won = await claim(due.map((d) => keyOf('dc', d)));
    const mine = due.filter((d) => won.has(keyOf('dc', d)));
    // Không tag role nào: tin vào kênh là đủ (không cần ping)
    for (const [i, payload] of discordPayloads(mine.map(item), null).entries()) {
      const part = mine.slice(i * 10, i * 10 + 10);
      if (await sendDiscord(env, payload)) sent += part.length;
      else {
        failed += part.length;
        await release(part.map((d) => keyOf('dc', d)));
        retryFrom = Math.min(retryFrom, ...part.map((d) => d.fireAt - 1));
      }
    }
  }

  // Gửi lỗi thì lần sau nhìn lại từ trước mốc lỗi (vẫn bị chặn bởi GRACE), mốc đã gửi được không bị gửi lại nhờ khóa
  const ops = [setMeta(db, 'cron.last', String(retryFrom))];
  if (new Date(now).getUTCMinutes() === 0) {
    ops.push(db.prepare(`DELETE FROM sent_notifications WHERE sent_at < ?1`).bind(Date.now() - 8 * 24 * 60 * MINUTE));
  }
  await db.batch(ops);
  return { sent, failed };
}

// ---------- Gửi ----------

async function sendTelegram(env: Env, text: string): Promise<boolean> {
  const base = env.TELEGRAM_API ?? 'https://api.telegram.org';
  // Tin Telegram tối đa 4096 ký tự: chia theo từng khối lời nhắc
  const chunks: string[] = [];
  for (const block of text.split('\n\n')) {
    const lastChunk = chunks.at(-1);
    if (lastChunk !== undefined && lastChunk.length + block.length + 2 <= 4000) chunks[chunks.length - 1] = `${lastChunk}\n\n${block}`;
    else chunks.push(block.slice(0, 4000));
  }
  for (const chunk of chunks) {
    const res = await fetch(`${base}/bot${env.TELEGRAM_BOT_TOKEN}/sendMessage`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ chat_id: env.TELEGRAM_CHAT_ID, text: chunk, parse_mode: 'HTML', disable_web_page_preview: true }),
    });
    if (!res.ok) {
      console.error('telegram', res.status, await res.text());
      return false;
    }
  }
  return true;
}

async function sendDiscord(env: Env, payload: unknown): Promise<boolean> {
  const res = await fetch(`${env.DISCORD_WEBHOOK_URL}?wait=true`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(payload),
  });
  if (!res.ok) console.error('discord', res.status, await res.text());
  return res.ok;
}

/** Lời nhắc mẫu cho tin gửi thử: 15 phút nữa (làm tròn phút), theo đúng định dạng thật. */
const sample = (title: string, note: string): Item => ({
  serverLabel: 'VIE 991',
  serverColor: 's2',
  title,
  occUtc: Math.ceil((Date.now() + 15 * MINUTE) / MINUTE) * MINUTE,
  offsetMin: LEAD_MIN,
  isMajor: false,
  note,
});

async function testTelegram(env: Env) {
  if (!env.TELEGRAM_BOT_TOKEN || !env.TELEGRAM_CHAT_ID) return { ok: false, error: 'Chưa nạp TELEGRAM_BOT_TOKEN / TELEGRAM_CHAT_ID' };
  const text = `<b>${APP_NAME} 0.6.0 đã kết nối Telegram</b>\nMọi sự kiện nhắc trước 5 phút, kể cả khi tắt PC; các lời nhắc cùng phút gom vào một tin. Ví dụ:\n\n${telegramText([
    sample('Thử thông báo', 'Tin thử từ cloud'),
  ])}`;
  return { ok: await sendTelegram(env, text) };
}

async function testDiscord(env: Env) {
  if (!env.DISCORD_WEBHOOK_URL) return { ok: false, error: 'Chưa nạp DISCORD_WEBHOOK_URL' };
  // Tin thử không ping role để khỏi làm phiền cả group
  const [payload] = discordPayloads(
    [sample(`Thử thông báo từ ${APP_NAME} 0.6.0`, 'Webhook đã thông. Mọi sự kiện nhắc vào kênh này trước 5 phút (bật/tắt trong Cài đặt của app).')],
    null,
  );
  return { ok: await sendDiscord(env, payload) };
}

// ---------- Widget Home Screen: feed công khai ----------

/** Mỗi IP tối đa 60 lần/phút (trong một isolate). 429 không làm iPhone từ chối widget, 4xx khác thì có. */
const WIDGET_LIMIT = 60;
const widgetHits = new Map<string, { n: number; t: number }>();
function widgetOverLimit(ip: string, now: number): boolean {
  const h = widgetHits.get(ip);
  if (!h || now - h.t >= MINUTE) {
    if (widgetHits.size > 5_000) widgetHits.clear();
    widgetHits.set(ip, { n: 1, t: now });
    return false;
  }
  return ++h.n > WIDGET_LIMIT;
}

const widgetCacheKey = (origin: string, filter: string | null) => new Request(`${origin}/widget/upcoming?s=${filter ?? 'ALL'}`);

async function widgetFeed(req: Request, url: URL, env: Env, ctx: ExecutionContext, now: number, ip: string): Promise<Response> {
  if (req.method !== 'GET' && req.method !== 'HEAD') return json({ ok: false, error: 'method not allowed' }, 405);
  if (widgetOverLimit(ip, now)) return json({ ok: false, error: 'too many requests' }, 429);
  // ?s= chuẩn hóa (trim + viết hoa) TRƯỚC khi làm khóa cache: số khóa bị chặn ở ALL, mã hợp lệ và "_"
  const filter = normalizeFilter(url.searchParams.get('s'));
  const cache = (caches as unknown as { default: Cache }).default;
  const key = widgetCacheKey(url.origin, filter);
  const hit = await cache.match(key);
  if (hit) return hit;
  const feed = await buildUpcoming(env.DB, await widgetConfig(env.DB), now, filter);
  const res = new Response(JSON.stringify(feed), {
    headers: {
      'content-type': 'application/json; charset=utf-8',
      // D1 bị đọc tối đa ~1 lần/phút cho mỗi khóa; widget tự lọc theo giờ của nó nên trễ 60 giây không sao
      'cache-control': 'public, max-age=60',
      'access-control-allow-origin': '*',
    },
  });
  ctx.waitUntil(cache.put(key, res.clone()));
  return res;
}

/** Đổi cấu hình widget: bỏ cache ở colo hiện tại (colo khác tự hết hạn sau 60 giây). */
async function purgeWidgetCache(origin: string, db: D1Database): Promise<void> {
  const cache = (caches as unknown as { default: Cache }).default;
  const { results } = await db.prepare(`SELECT DISTINCT UPPER(code) AS code FROM servers`).all<{ code: string }>();
  const keys = [null, '_', ...results.map((r) => normalizeFilter(r.code))];
  await Promise.all([...new Set(keys)].map((f) => cache.delete(widgetCacheKey(origin, f))));
}

async function status(env: Env) {
  const [counts, last, rev, seen] = await env.DB.batch<Record<string, number | string>>([
    env.DB.prepare(
      `SELECT (SELECT COUNT(*) FROM servers WHERE deleted_at IS NULL) AS servers,
              (SELECT COUNT(*) FROM events WHERE deleted_at IS NULL) AS events,
              (SELECT COUNT(*) FROM sent_notifications) AS sent`,
    ),
    env.DB.prepare(`SELECT value FROM meta WHERE key = 'cron.last'`),
    env.DB.prepare(`SELECT value FROM meta WHERE key = 'rev'`),
    env.DB.prepare(`SELECT value FROM meta WHERE key = ?1`).bind(`cron.seen.${env.WORKER_NAME ?? 'unknown'}`),
  ]);
  const cfg = await notifyConfig(env.DB);
  const w = await widgetConfig(env.DB);
  return {
    ...(counts?.results[0] ?? {}),
    cron_last: Number(last?.results[0]?.value ?? 0) || null,
    worker: env.WORKER_NAME ?? null,
    /** Lần cuối cron của chính Worker này chạy (D1 dùng chung, cron_last là của bất kỳ Worker nào). */
    cron_self: Number(seen?.results[0]?.value ?? 0) || null,
    rev: Number(rev?.results[0]?.value ?? 0),
    telegram: !!(env.TELEGRAM_BOT_TOKEN && env.TELEGRAM_CHAT_ID),
    discord: !!env.DISCORD_WEBHOOK_URL,
    notify: { telegram: cfg.telegram, discord: cfg.discord, discord_role: !!cfg.discordRoleId },
    widget: { enabled: w.enabled, servers: w.servers.length, notes: w.notes },
  };
}
