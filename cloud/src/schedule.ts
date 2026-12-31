// Bản TypeScript của calendar-core/recurrence.rs + reminders.rs. Giữ đúng hành vi để PC và cloud nhắc cùng mốc.
// 0.6.0: mọi server giờ UTC+0 (Call of Dragons), mọi sự kiện nhắc đúng một lần trước 5 phút
// (mốc nhắc lưu từ bản cũ được chuẩn hóa khi chạy); tick xong / "Nhắc lại 5 phút" giữ như cũ.

export const MINUTE = 60_000;
export const HOUR = 60 * MINUTE;
export const DAY = 24 * HOUR;
export const GRACE = 2 * MINUTE;
/** Nhắc trước bao nhiêu phút, cố định cho mọi sự kiện và mọi kênh. */
export const LEAD_MIN = 5;
const MAX_PER_EVENT = 5_000;
const MIN_INTERVAL_MIN = 15;

export type Recurrence =
  | { kind: 'daily'; every: number }
  | { kind: 'weekly'; days: number[] }
  | { kind: 'interval'; everyMin: number };

export interface SchedEvent {
  uuid: string;
  serverUuid: string;
  title: string;
  startUtc: number;
  durationMin: number;
  recurrence: Recurrence | null;
  untilUtc: number | null;
}

export interface OccState {
  doneAt: number | null;
  skipped: boolean;
  snoozeUntil: number | null;
}

export interface Reminder {
  eventUuid: string;
  occUtc: number;
  fireAt: number;
  /** null = nhắc lại do snooze */
  offsetMin: number | null;
}

export const stateKey = (eventUuid: string, occUtc: number) => `${eventUuid}|${occUtc}`;

/** 0 = Chủ Nhật … 6 = Thứ Bảy, theo giờ UTC (giờ của game). */
export function weekday(at: number): number {
  return (((Math.floor(at / DAY) + 4) % 7) + 7) % 7;
}

/** Giờ bắt đầu của mọi lần lặp có [at, at + duration) chạm [from, to). */
export function expand(ev: SchedEvent, from: number, to: number): number[] {
  const dur = Math.max(0, ev.durationMin) * MINUTE;
  const touches = (at: number) => at < to && (at >= from || at + dur > from);
  const afterUntil = (at: number) => ev.untilUtc !== null && at > ev.untilUtc;
  const lo = from - dur;
  const out: number[] = [];
  const walk = (period: number, keep: (at: number) => boolean) => {
    for (let k = lo > ev.startUtc ? Math.floor((lo - ev.startUtc) / period) : 0; ; k++) {
      const at = ev.startUtc + k * period;
      if (at >= to || afterUntil(at) || out.length >= MAX_PER_EVENT) break;
      if (keep(at) && touches(at)) out.push(at);
    }
  };
  const r = ev.recurrence;
  if (!r) {
    if (touches(ev.startUtc) && !afterUntil(ev.startUtc)) out.push(ev.startUtc);
  } else if (r.kind === 'daily') {
    walk(Math.max(1, r.every) * DAY, () => true);
  } else if (r.kind === 'interval') {
    walk(Math.max(MIN_INTERVAL_MIN, r.everyMin) * MINUTE, () => true);
  } else if (r.days.length) {
    walk(DAY, (at) => r.days.includes(weekday(at)));
  }
  return out;
}

/** Lời nhắc (trước 5 phút) có giờ bắn trong (after, until], bỏ lần đã tick xong hoặc bỏ qua; cộng lời nhắc snooze. */
export function between(events: SchedEvent[], states: Map<string, OccState>, after: number, until: number): Reminder[] {
  const closed = (uuid: string, occ: number) => {
    const s = states.get(stateKey(uuid, occ));
    return !!s && (s.doneAt !== null || s.skipped);
  };
  const out: Reminder[] = [];
  const lead = LEAD_MIN * MINUTE;
  for (const ev of events) {
    for (const occ of expand(ev, after + 1, until + lead + 1)) {
      if (occ <= after || closed(ev.uuid, occ)) continue;
      const fireAt = occ - lead;
      if (fireAt > after && fireAt <= until) out.push({ eventUuid: ev.uuid, occUtc: occ, fireAt, offsetMin: LEAD_MIN });
    }
  }
  const known = new Set(events.map((e) => e.uuid));
  for (const [key, st] of states) {
    const at = st.snoozeUntil;
    if (at === null || at <= after || at > until) continue;
    const sep = key.lastIndexOf('|');
    const uuid = key.slice(0, sep);
    const occ = Number(key.slice(sep + 1));
    if (!known.has(uuid) || closed(uuid, occ)) continue;
    out.push({ eventUuid: uuid, occUtc: occ, fireAt: at, offsetMin: null });
  }
  return out.sort((a, b) => a.fireAt - b.fireAt || a.eventUuid.localeCompare(b.eventUuid));
}
