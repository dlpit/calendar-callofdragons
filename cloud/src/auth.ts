// Phân quyền: một mã Quản trị (ADMIN_SECRET, Cloudflare Secret) và nhiều mã Chỉ xem (bảng viewer_tokens, chỉ lưu SHA-256).
// Không token nào được ghi ra log hay trả lại trong GET.

export interface Viewer {
  kind: 'viewer';
  id: string;
  label: string;
  /** null = xem mọi server */
  allowed: string[] | null;
  serverNotes: boolean;
  lastSeen: number | null;
}
export type Role = { kind: 'admin' } | Viewer;

/** Mã Chỉ xem luôn có tiền tố này: token khác tiền tố không cần tra D1 (đỡ tốn lượt đọc khi bị dò mã). */
export const VIEWER_PREFIX = 'ccv_';
const LAST_SEEN_EVERY = 5 * 60_000;
const MAX_ACTIVE = 50;
const MAX_LABEL = 60;

export class AuthError extends Error {
  constructor(
    readonly status: 401 | 403 | 404 | 429,
    message: string,
  ) {
    super(message);
  }
}

const enc = new TextEncoder();
const sha256 = async (s: string) => new Uint8Array(await crypto.subtle.digest('SHA-256', enc.encode(s)));
const hex = (b: Uint8Array) => [...b].map((x) => x.toString(16).padStart(2, '0')).join('');
export const hashToken = async (token: string) => hex(await sha256(token));

function base64url(bytes: Uint8Array): string {
  let s = '';
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

/** Token thuần chỉ tồn tại trong response tạo mã; D1 chỉ giữ hash. */
export function newViewerToken(): string {
  return VIEWER_PREFIX + base64url(crypto.getRandomValues(new Uint8Array(32)));
}

/**
 * Xác định vai trò từ header Authorization. So mã Quản trị bằng cách băm cả hai rồi so thời gian hằng
 * (độ dài bằng nhau nên không lộ độ dài hay số ký tự khớp). Mã Chỉ xem tra theo hash.
 */
export async function authenticate(req: Request, adminSecret: string | undefined, db: D1Database): Promise<Role | null> {
  const m = /^Bearer ([A-Za-z0-9_\-.~+/=]{32,200})$/.exec(req.headers.get('authorization') ?? '');
  if (!m) return null;
  const token = m[1]!;
  if (adminSecret && adminSecret.length >= 32) {
    const [a, b] = await Promise.all([sha256(token), sha256(adminSecret)]);
    if (crypto.subtle.timingSafeEqual(a, b)) return { kind: 'admin' };
  }
  if (!token.startsWith(VIEWER_PREFIX)) return null;
  const row = await db
    .prepare(
      `SELECT id, label, allowed_server_ids, include_server_notes, last_seen_at
       FROM viewer_tokens WHERE token_hash = ?1 AND revoked_at IS NULL`,
    )
    .bind(await hashToken(token))
    .first<{ id: string; label: string; allowed_server_ids: string | null; include_server_notes: number; last_seen_at: number | null }>();
  if (!row) return null;
  return {
    kind: 'viewer',
    id: row.id,
    label: row.label,
    allowed: row.allowed_server_ids ? (JSON.parse(row.allowed_server_ids) as string[]) : null,
    // Mã tạo trước 0.6.0 có thể còn cờ này; không dùng nữa (ghi chú server đã bỏ)
    serverNotes: false,
    lastSeen: row.last_seen_at,
  };
}

/** Ghi lần xem cuối nhưng tối đa 5 phút một lần, để mỗi lượt kéo của người xem không tốn một lượt ghi D1. */
export function touchViewer(db: D1Database, v: Viewer, now: number): Promise<unknown> | null {
  if (v.lastSeen !== null && now - v.lastSeen < LAST_SEEN_EVERY) return null;
  return db.prepare(`UPDATE viewer_tokens SET last_seen_at = ?1 WHERE id = ?2`).bind(now, v.id).run();
}

export function whoami(r: Role) {
  return r.kind === 'admin'
    ? { ok: true, role: 'admin' as const }
    : { ok: true, role: 'viewer' as const, label: r.label, allowedServerIds: r.allowed, includeServerNotes: r.serverNotes };
}

// ---------- Quản lý mã Chỉ xem (chỉ Admin) ----------

export interface TokenInfo {
  id: string;
  label: string;
  allowed_server_ids: string[] | null;
  include_server_notes: boolean;
  created_at: number;
  last_seen_at: number | null;
}

const isUuid = (v: unknown): v is string => typeof v === 'string' && /^[0-9a-f-]{32,36}$/i.test(v);

export async function createViewerToken(db: D1Database, body: unknown, now: number): Promise<TokenInfo & { token: string }> {
  const o = (body ?? {}) as Record<string, unknown>;
  const label = typeof o.label === 'string' ? o.label.trim() : '';
  if (!label || label.length > MAX_LABEL) throw new BadInput(`Tên mã cần 1 đến ${MAX_LABEL} ký tự`);
  const allowedRaw = o.allowed_server_ids;
  let allowed: string[] | null = null;
  if (allowedRaw !== null && allowedRaw !== undefined) {
    if (!Array.isArray(allowedRaw) || allowedRaw.length === 0 || allowedRaw.length > 100 || !allowedRaw.every(isUuid)) {
      throw new BadInput('allowed_server_ids phải là null hoặc mảng uuid server');
    }
    allowed = [...new Set(allowedRaw)];
    const found = await db
      .prepare(`SELECT COUNT(*) AS n FROM servers WHERE deleted_at IS NULL AND uuid IN (SELECT value FROM json_each(?1))`)
      .bind(JSON.stringify(allowed))
      .first<{ n: number }>();
    if ((found?.n ?? 0) !== allowed.length) throw new BadInput('Có server không tồn tại trên cloud (đồng bộ máy Quản trị trước)');
  }
  const active = await db.prepare(`SELECT COUNT(*) AS n FROM viewer_tokens WHERE revoked_at IS NULL`).first<{ n: number }>();
  if ((active?.n ?? 0) >= MAX_ACTIVE) throw new BadInput(`Tối đa ${MAX_ACTIVE} mã Chỉ xem đang hoạt động: thu hồi bớt mã cũ`);
  const token = newViewerToken();
  const info: TokenInfo = {
    id: crypto.randomUUID(),
    label,
    allowed_server_ids: allowed,
    // 0.6.0 bỏ ghi chú server: tùy chọn cũ bị bỏ qua, mã mới không bao giờ kèm ghi chú server
    include_server_notes: false,
    created_at: now,
    last_seen_at: null,
  };
  await db
    .prepare(
      `INSERT INTO viewer_tokens (id, label, token_hash, allowed_server_ids, include_server_notes, created_at)
       VALUES (?1, ?2, ?3, ?4, ?5, ?6)`,
    )
    .bind(info.id, info.label, await hashToken(token), allowed ? JSON.stringify(allowed) : null, info.include_server_notes ? 1 : 0, now)
    .run();
  return { ...info, token };
}

export async function listViewerTokens(db: D1Database): Promise<TokenInfo[]> {
  const { results } = await db
    .prepare(
      `SELECT id, label, allowed_server_ids, include_server_notes, created_at, last_seen_at
       FROM viewer_tokens WHERE revoked_at IS NULL ORDER BY created_at DESC`,
    )
    .all<{ id: string; label: string; allowed_server_ids: string | null; include_server_notes: number; created_at: number; last_seen_at: number | null }>();
  return results.map((r) => ({
    id: r.id,
    label: r.label,
    allowed_server_ids: r.allowed_server_ids ? (JSON.parse(r.allowed_server_ids) as string[]) : null,
    include_server_notes: r.include_server_notes === 1,
    created_at: r.created_at,
    last_seen_at: r.last_seen_at,
  }));
}

export async function revokeViewerToken(db: D1Database, id: string, now: number): Promise<boolean> {
  if (!isUuid(id)) return false;
  const res = await db.prepare(`UPDATE viewer_tokens SET revoked_at = ?1 WHERE id = ?2 AND revoked_at IS NULL`).bind(now, id).run();
  return (res.meta.changes ?? 0) > 0;
}

export class BadInput extends Error {}

// ---------- Chặn dò mã: đếm lần sai theo IP (mỗi isolate một bộ đếm, đủ để cắt spam rẻ tiền) ----------

const FAIL_WINDOW = 60_000;
export const FAIL_LIMIT = 20;
const fails = new Map<string, { n: number; since: number }>();

/** `limit` lấy từ biến AUTH_FAIL_LIMIT (test local đặt cao để chạy cả ma trận 401). */
export function tooManyFailures(ip: string, now: number, limit = FAIL_LIMIT): boolean {
  const f = fails.get(ip);
  return !!f && now - f.since < FAIL_WINDOW && f.n >= limit;
}

export function recordFailure(ip: string, now: number): void {
  const f = fails.get(ip);
  if (!f || now - f.since >= FAIL_WINDOW) fails.set(ip, { n: 1, since: now });
  else f.n += 1;
  // Giữ bảng nhỏ: dọn mục hết hạn khi bảng phình
  if (fails.size > 5000) for (const [k, v] of fails) if (now - v.since >= FAIL_WINDOW) fails.delete(k);
}

/** Người xem kéo mỗi 120 giây; quá 30 lần/phút từ một mã là bất thường. */
const VIEWER_RATE = 30;
const viewerHits = new Map<string, { n: number; since: number }>();
export function viewerOverLimit(id: string, now: number): boolean {
  const h = viewerHits.get(id);
  if (!h || now - h.since >= 60_000) {
    viewerHits.set(id, { n: 1, since: now });
    if (viewerHits.size > 1000) viewerHits.clear();
    return false;
  }
  h.n += 1;
  return h.n > VIEWER_RATE;
}
