import type { Ms, Occurrence, Recurrence } from './types';
import { WEEKDAY_SHORT } from './time';

/**
 * - ongoing: có thời lượng và đang trong khoảng [at, end)
 * - upcoming: chưa tới giờ
 * - missed: đã qua mà chưa tick
 */
export type Status = 'done' | 'ongoing' | 'upcoming' | 'missed';

export function statusOf(o: Occurrence, now: Ms): Status {
  if (o.done) return 'done';
  if (now < o.atUtc) return 'upcoming';
  if (now < o.endUtc) return 'ongoing';
  return 'missed';
}

export const occKey = (o: { eventId: number; atUtc?: Ms; occUtc?: Ms }) => `${o.eventId}:${o.atUtc ?? o.occUtc}`;

/** Đang diễn ra lên trước (sắp kết thúc trước), rồi tới việc sắp diễn ra theo giờ. */
export function activeQueue(list: Occurrence[], now: Ms): Occurrence[] {
  return list
    .filter((o) => {
      const s = statusOf(o, now);
      return s === 'ongoing' || s === 'upcoming';
    })
    .sort((a, b) => {
      const ao = now >= a.atUtc, bo = now >= b.atUtc;
      if (ao !== bo) return ao ? -1 : 1;
      return ao ? a.endUtc - b.endUtc : a.atUtc - b.atUtc;
    });
}

export interface Tally {
  total: number;
  remaining: number;
}

/** Một định nghĩa đếm dùng chung cho thanh tiêu đề, sidebar và widget: chưa tick = chưa xong. */
export function tallyByServer(list: Occurrence[]): { all: Tally; by: Map<number, Tally> } {
  const all: Tally = { total: 0, remaining: 0 };
  const by = new Map<number, Tally>();
  for (const o of list) {
    const t = by.get(o.serverId) ?? { total: 0, remaining: 0 };
    t.total++;
    all.total++;
    if (!o.done) {
      t.remaining++;
      all.remaining++;
    }
    by.set(o.serverId, t);
  }
  return { all, by };
}

/** Mô tả lịch lặp; thứ trong tuần tính theo giờ UTC của game. */
export function describeRecurrence(r: Recurrence | null): string {
  if (!r) return 'Không lặp';
  switch (r.kind) {
    case 'daily':
      return r.every === 1 ? 'Hàng ngày' : `Mỗi ${r.every} ngày`;
    case 'weekly':
      return `${[...r.days].sort((a, b) => ((a + 6) % 7) - ((b + 6) % 7)).map((d) => WEEKDAY_SHORT[d]).join(', ')} (theo giờ UTC)`;
    case 'interval':
      return r.everyMin % 60 === 0 ? `Mỗi ${r.everyMin / 60} giờ` : `Mỗi ${r.everyMin} phút`;
  }
}
