import { describe, expect, it } from 'vitest';
import { DEFAULT_OPTS, layoutDay } from './layout';
import { HOUR, MINUTE, countdown } from '../time';

const D0 = Date.UTC(2026, 11, 30);
const ev = (h: number, m = 0, durMin = 0) => {
  const atUtc = D0 + h * HOUR + m * MINUTE;
  return { atUtc, endUtc: atUtc + durMin * MINUTE };
};
const CARD = 46;

describe('layoutDay', () => {
  it('không để hai nhãn cùng bên chồng lên nhau', () => {
    const items = [ev(14, 0), ev(14, 24), ev(14, 30), ev(14, 57), ev(15, 2), ev(15, 5)];
    const l = layoutDay(items, D0, D0 + 24 * HOUR, () => CARD);
    for (const side of ['L', 'R'] as const) {
      const tops = l.placed.filter((p) => p.side === side).map((p) => p.top);
      for (let i = 1; i < tops.length; i++) expect(tops[i]! - tops[i - 1]!).toBeGreaterThanOrEqual(CARD + DEFAULT_OPTS.gap);
    }
  });

  it('nhánh luôn chéo xuống ít nhất slant', () => {
    const l = layoutDay([ev(9), ev(9, 5), ev(9, 10)], D0, D0 + 24 * HOUR, () => CARD);
    for (const p of l.placed) expect(p.top + DEFAULT_OPTS.anchor - p.y).toBeGreaterThanOrEqual(DEFAULT_OPTS.slant - 1e-9);
  });

  it('gộp chuỗi giờ trống dài nhưng giữ giờ hiện tại', () => {
    const l = layoutDay([ev(1), ev(20)], D0, D0 + 24 * HOUR, () => CARD, D0 + 10 * HOUR + 15 * MINUTE);
    // 02–09 và 11–19 gộp lại, giờ 10 (bây giờ) vẫn đứng riêng
    expect(l.gaps.map((g) => [(g.from - D0) / HOUR, (g.to - D0) / HOUR])).toEqual([[2, 10], [11, 20], [21, 24]]);
    expect(l.hours.some((h) => h.at === D0 + 10 * HOUR)).toBe(true);
  });

  it('giờ đông việc cao hơn giờ thưa', () => {
    const l = layoutDay([ev(8), ev(8, 10), ev(8, 20), ev(8, 30), ev(9)], D0, D0 + 10 * HOUR, () => CARD);
    const h8 = l.segments.find((s) => s.from === D0 + 8 * HOUR)!;
    const h9 = l.segments.find((s) => s.from === D0 + 9 * HOUR)!;
    expect(h8.h).toBeGreaterThan(h9.h);
  });

  it('sự kiện có thời lượng có điểm kết thúc trên trục', () => {
    const l = layoutDay([ev(12, 0, 90)], D0, D0 + 24 * HOUR, () => CARD);
    expect(l.placed[0]!.endY).toBeGreaterThan(l.placed[0]!.y);
  });
});

describe('countdown', () => {
  it('dưới 1 giờ hiện mm:ss, xa hơn hiện giờ phút', () => {
    expect(countdown(4 * MINUTE + 52_000)).toBe('04:52');
    expect(countdown(HOUR + 41 * MINUTE)).toBe('1 giờ 41');
    expect(countdown(26 * HOUR)).toBe('1 ngày 2 giờ');
  });
});
