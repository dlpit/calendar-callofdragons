import type { Ms } from './types';

// 0.6.0: Call of Dragons chạy giờ UTC+0 cho mọi server; giờ VN = giờ UTC + 7 (cố định, không theo múi giờ của máy).
// 00:00 UTC = 07:00 giờ VN là ngày mới trong game. Lịch (ngày/tuần/tháng) chia theo ngày giờ VN.

export const MINUTE = 60_000;
export const HOUR = 60 * MINUTE;
export const DAY = 24 * HOUR;
export const VN_OFFSET = 7 * HOUR;

/** Hệ giờ hiển thị / nhập: giờ VN (UTC+7) hoặc giờ UTC của game. */
export type Zone = 'vn' | 'utc';
export const ZONE_LABEL: Record<Zone, string> = { vn: 'Giờ VN (UTC+7)', utc: 'Giờ UTC' };

export const WEEKDAY_SHORT = ['CN', 'T2', 'T3', 'T4', 'T5', 'T6', 'T7'];
export const WEEKDAY_LONG = ['Chủ Nhật', 'Thứ Hai', 'Thứ Ba', 'Thứ Tư', 'Thứ Năm', 'Thứ Sáu', 'Thứ Bảy'];

export const pad = (n: number) => String(n).padStart(2, '0');

const shift = (z: Zone) => (z === 'vn' ? VN_OFFSET : 0);
/** Date đã dời theo hệ giờ: chỉ đọc bằng getUTC*. */
const wall = (ms: Ms, z: Zone = 'vn') => new Date(ms + shift(z));

/** HH:MM theo hệ giờ (mặc định giờ VN). */
export function hm(ms: Ms, z: Zone = 'vn'): string {
  const d = wall(ms, z);
  return `${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}`;
}

export const utcHm = (ms: Ms) => hm(ms, 'utc');

/** dd/mm theo hệ giờ (mặc định giờ VN). */
export function dm(ms: Ms, z: Zone = 'vn'): string {
  const d = wall(ms, z);
  return `${pad(d.getUTCDate())}/${pad(d.getUTCMonth() + 1)}`;
}

/** "18:00 UTC (30/12) = 01:00 giờ VN (31/12)": một dòng quy đổi, đủ cả giờ lẫn ngày ở hai vế. */
export function conversionLine(ms: Ms): string {
  return `${hm(ms, 'utc')} UTC (${dm(ms, 'utc')}) = ${hm(ms)} giờ VN (${dm(ms)})`;
}

/** Dưới 1 giờ hiện mm:ss (tick mỗi giây); xa hơn thì theo phút để tick mỗi phút. */
export function countdown(left: Ms): string {
  if (left <= 0) return '00:00';
  const s = Math.floor(left / 1000);
  if (s < 3600) return `${pad(Math.floor(s / 60))}:${pad(s % 60)}`;
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (h < 24) return `${h} giờ ${pad(m)}`;
  return `${Math.floor(h / 24)} ngày ${h % 24} giờ`;
}

/** Cần tick từng giây khi còn dưới 1 giờ. */
export const needsSeconds = (left: Ms) => left > 0 && left < HOUR;

/** 00:00 giờ VN của ngày chứa `ms`. */
export const startOfDay = (ms: Ms): Ms => Math.floor((ms + VN_OFFSET) / DAY) * DAY - VN_OFFSET;

/** Việt Nam không có giờ mùa hè: mỗi ngày đúng 24 giờ. */
export const addDays = (ms: Ms, n: number): Ms => ms + n * DAY;

/** 0 = Chủ Nhật … 6 = Thứ Bảy theo hệ giờ. */
export const weekdayOf = (ms: Ms, z: Zone = 'vn') => wall(ms, z).getUTCDay();
export const dateOf = (ms: Ms) => wall(ms).getUTCDate();
export const monthOf = (ms: Ms) => wall(ms).getUTCMonth();
export const yearOf = (ms: Ms) => wall(ms).getUTCFullYear();

/** Thứ Hai đầu tuần (giờ VN). */
export function startOfWeek(ms: Ms): Ms {
  const d = startOfDay(ms);
  return addDays(d, -((weekdayOf(d) + 6) % 7));
}

export function startOfMonth(ms: Ms): Ms {
  return Date.UTC(yearOf(ms), monthOf(ms), 1) - VN_OFFSET;
}

export const sameDay = (a: Ms, b: Ms) => startOfDay(a) === startOfDay(b);

export function dayTitle(ms: Ms): string {
  return `${WEEKDAY_LONG[weekdayOf(ms)]}, ${dateOf(ms)} tháng ${monthOf(ms) + 1}`;
}

// ---- Chuyển đổi cho form nhập giờ ----

function parse(date: string, time: string): [number, number, number, number, number] {
  const [y = 1970, mo = 1, d = 1] = date.split('-').map(Number);
  const [h = 0, mi = 0] = time.split(':').map(Number);
  return [y, mo - 1, d, h, mi];
}

/** "YYYY-MM-DD" + "HH:MM" gõ theo hệ giờ → UTC ms. */
export function wallToUtc(date: string, time: string, z: Zone): Ms {
  const [y, mo, d, h, mi] = parse(date, time);
  return Date.UTC(y, mo, d, h, mi) - shift(z);
}

/** Giá trị cho <input type=date/time> theo hệ giờ. */
export function toInputs(ms: Ms, z: Zone): { date: string; time: string } {
  const d = wall(ms, z);
  return {
    date: `${d.getUTCFullYear()}-${pad(d.getUTCMonth() + 1)}-${pad(d.getUTCDate())}`,
    time: `${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}`,
  };
}

/**
 * Lịch lặp theo thứ luôn lưu theo thứ của giờ UTC (giờ game). Gõ theo giờ VN mà giờ đó rơi vào 00:00–06:59
 * thì thứ ở giờ UTC lùi một ngày (vd 01:00 T3 giờ VN = 18:00 T2 UTC): đổi danh sách thứ theo đúng lệch ngày đó.
 */
export function shiftWeekdays(days: number[], at: Ms, from: Zone, to: Zone): number[] {
  const diff = weekdayOf(at, to) - weekdayOf(at, from);
  const step = ((diff % 7) + 7) % 7;
  return [...new Set(days.map((d) => (d + step) % 7))].sort((a, b) => a - b);
}
