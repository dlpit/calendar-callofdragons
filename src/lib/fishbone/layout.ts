import type { Ms } from '../types';
import { HOUR } from '../time';

export interface FishboneOpts {
  /** Chiều cao tối thiểu của một giờ. */
  minHourPx: number;
  /** Mỗi cặp việc (trái + phải) trong một giờ cần thêm chừng này px. */
  perPairPx: number;
  pad: number;
  /** Nhánh vươn ngang bao xa từ trục. */
  reach: number;
  /** Nhánh luôn chéo xuống ít nhất chừng này px: tạo dáng xương cá. */
  slant: number;
  gap: number;
  /** Từ bấy nhiêu giờ trống liên tiếp thì gộp thành một dải. */
  collapseHours: number;
  collapsedPx: number;
  /** Khoảng từ mép trên nhãn tới điểm nhánh chạm vào. */
  anchor: number;
}

export const DEFAULT_OPTS: FishboneOpts = {
  minHourPx: 56,
  perPairPx: 64,
  pad: 24,
  reach: 56,
  slant: 12,
  gap: 8,
  collapseHours: 3,
  collapsedPx: 32,
  anchor: 10,
};

export interface Segment {
  from: Ms;
  to: Ms;
  y: number;
  h: number;
  collapsed: boolean;
}

export interface Placed<T> {
  item: T;
  /** Điểm trên trục, đúng giờ của sự kiện. */
  y: number;
  /** Mép trên của nhãn (có thể bị đẩy xuống để không chồng). */
  top: number;
  side: 'L' | 'R';
  len: number;
  /** Góc nghiêng của nhánh, độ, chiều kim đồng hồ. */
  angle: number;
  /** Điểm kết thúc trên trục cho sự kiện có thời lượng. */
  endY: number;
}

export interface DayLayout<T> {
  segments: Segment[];
  hours: { at: Ms; y: number }[];
  gaps: Segment[];
  placed: Placed<T>[];
  height: number;
  yOf: (t: Ms) => number;
}

/**
 * Bố cục timeline xương cá cho khoảng [from, to) đã canh theo giờ.
 * - Trục giãn theo mật độ: giờ nhiều việc cao hơn, giờ trống liên tiếp gộp lại.
 * - Xếp 2 làn greedy: chọn bên bị đẩy ít hơn, hòa thì xen kẽ trái phải.
 * - `keep`: mốc không được gộp (vd giờ hiện tại để đường "bây giờ" có chỗ đứng).
 */
export function layoutDay<T extends { atUtc: Ms; endUtc: Ms }>(
  items: readonly T[],
  from: Ms,
  to: Ms,
  cardHeight: (t: T) => number,
  keep: Ms | null = null,
  o: FishboneOpts = DEFAULT_OPTS,
): DayLayout<T> {
  const clamp = (t: Ms) => Math.min(Math.max(t, from), to);
  const starts: Ms[] = [];
  for (let t = from; t < to; t += HOUR) starts.push(t);
  const n = starts.length;

  const counts = new Array<number>(n).fill(0);
  for (const it of items) {
    const i = Math.min(n - 1, Math.floor((clamp(it.atUtc) - from) / HOUR));
    if (i >= 0) counts[i]!++;
  }
  const keepIdx = keep !== null && keep >= from && keep < to ? Math.floor((keep - from) / HOUR) : -1;
  const isEmpty = (i: number) => counts[i] === 0 && i !== keepIdx;

  const segments: Segment[] = [];
  let y = o.pad;
  for (let i = 0; i < n; ) {
    if (isEmpty(i)) {
      let j = i;
      while (j < n && isEmpty(j)) j++;
      if (j - i >= o.collapseHours) {
        segments.push({ from: starts[i]!, to: Math.min(starts[j - 1]! + HOUR, to), y, h: o.collapsedPx, collapsed: true });
        y += o.collapsedPx;
        i = j;
        continue;
      }
    }
    const c = counts[i]!;
    const h = c === 0 ? o.minHourPx : Math.max(o.minHourPx, Math.ceil(c / 2) * o.perPairPx + 16);
    segments.push({ from: starts[i]!, to: Math.min(starts[i]! + HOUR, to), y, h, collapsed: false });
    y += h;
    i++;
  }
  const axisEnd = y;

  const yOf = (t: Ms) => {
    const c = clamp(t);
    const seg = segments.find((s) => c >= s.from && c < s.to) ?? segments.at(-1);
    if (!seg) return o.pad;
    return seg.y + ((c - seg.from) / (seg.to - seg.from)) * seg.h;
  };

  const lanes = { L: -Infinity, R: -Infinity };
  let last: 'L' | 'R' = 'R';
  const placed = [...items]
    .sort((a, b) => a.atUtc - b.atUtc)
    .map((item): Placed<T> => {
      const py = yOf(item.atUtc);
      const want = py + o.slant - o.anchor;
      const tl = Math.max(want, lanes.L + o.gap);
      const tr = Math.max(want, lanes.R + o.gap);
      const side: 'L' | 'R' = tl < tr ? 'L' : tr < tl ? 'R' : last === 'L' ? 'R' : 'L';
      last = side;
      const top = side === 'L' ? tl : tr;
      lanes[side] = top + cardHeight(item);
      const dy = top + o.anchor - py;
      return {
        item,
        y: py,
        top,
        side,
        len: Math.hypot(o.reach, dy),
        angle: (Math.atan2(dy, o.reach) * 180) / Math.PI,
        endY: item.endUtc > item.atUtc ? yOf(item.endUtc) : py,
      };
    });

  return {
    segments,
    hours: segments.filter((s) => !s.collapsed).map((s) => ({ at: s.from, y: s.y })),
    gaps: segments.filter((s) => s.collapsed),
    placed,
    height: Math.max(axisEnd, lanes.L, lanes.R) + o.pad,
    yOf,
  };
}
