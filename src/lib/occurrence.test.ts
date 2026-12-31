import { describe, expect, it } from 'vitest';
import { activeQueue, describeRecurrence, statusOf, tallyByServer } from './occurrence';
import {
  conversionLine, DAY, dayTitle, dm, hm, HOUR, MINUTE, shiftWeekdays, startOfDay, startOfMonth, startOfWeek, toInputs, utcHm, wallToUtc,
} from './time';
import type { Occurrence } from './types';

// 2026-12-30 00:00 UTC = 07:00 giờ VN thứ Tư 30/12
const D0 = 1_798_588_800_000;

const occ = (p: Partial<Occurrence> & { atUtc: number }): Occurrence => ({
  eventId: 1,
  serverId: 1,
  title: 'x',
  endUtc: p.atUtc,
  isMajor: false,
  recurring: false,
  remindOffsets: [5],
  done: false,
  snoozeUntil: null,
  note: null,
  ...p,
});

describe('statusOf', () => {
  it('phân biệt sắp tới, đang diễn ra, đã lỡ, đã xong', () => {
    const o = occ({ atUtc: D0, endUtc: D0 + HOUR });
    expect(statusOf(o, D0 - 1)).toBe('upcoming');
    expect(statusOf(o, D0)).toBe('ongoing');
    expect(statusOf(o, D0 + HOUR - 1)).toBe('ongoing');
    expect(statusOf(o, D0 + HOUR)).toBe('missed');
    expect(statusOf({ ...o, done: true }, D0 + 10)).toBe('done');
  });

  it('sự kiện không có thời lượng qua giờ là lỡ ngay, không có pha đang diễn ra', () => {
    expect(statusOf(occ({ atUtc: D0 }), D0)).toBe('missed');
  });
});

describe('activeQueue', () => {
  it('đang diễn ra lên đầu (sắp kết thúc trước), rồi tới việc sắp tới theo giờ; bỏ việc xong và đã lỡ', () => {
    const now = D0 + 30 * MINUTE;
    const list = [
      occ({ eventId: 1, atUtc: D0 + 2 * HOUR }),
      occ({ eventId: 2, atUtc: D0, endUtc: D0 + 3 * HOUR }),
      occ({ eventId: 3, atUtc: D0 + HOUR }),
      occ({ eventId: 4, atUtc: D0 + 10 * MINUTE, endUtc: D0 + 40 * MINUTE }),
      occ({ eventId: 5, atUtc: D0 + 5 * MINUTE }),
      occ({ eventId: 6, atUtc: D0 + 3 * HOUR, done: true }),
    ];
    expect(activeQueue(list, now).map((o) => o.eventId)).toEqual([4, 2, 3, 1]);
  });
});

describe('tallyByServer', () => {
  it('đếm chưa tick trên tổng, theo từng server và gộp', () => {
    const { all, by } = tallyByServer([
      occ({ serverId: 1, atUtc: D0 }),
      occ({ serverId: 1, atUtc: D0, done: true }),
      occ({ serverId: 2, atUtc: D0 }),
    ]);
    expect(all).toEqual({ total: 3, remaining: 2 });
    expect(by.get(1)).toEqual({ total: 2, remaining: 1 });
    expect(by.get(2)).toEqual({ total: 1, remaining: 1 });
  });
});

describe('giờ UTC+0 của game và giờ VN cố định UTC+7', () => {
  it('quy đổi giờ và ngày theo cả hai vế', () => {
    expect(hm(D0)).toBe('07:00');
    expect(utcHm(D0)).toBe('00:00');
    expect(conversionLine(D0)).toBe('00:00 UTC (30/12) = 07:00 giờ VN (30/12)');
    // 18:00 UTC ngày 30/12 = 01:00 giờ VN ngày 31/12
    expect(conversionLine(D0 + 18 * HOUR)).toBe('18:00 UTC (30/12) = 01:00 giờ VN (31/12)');
  });
  it('ngày/tuần/tháng chia theo giờ VN, không phụ thuộc múi giờ của máy', () => {
    // 00:00 giờ VN 30/12 = 17:00 UTC 29/12
    expect(startOfDay(D0)).toBe(D0 - 7 * HOUR);
    expect(startOfDay(D0 + 17 * HOUR)).toBe(D0 + 17 * HOUR);
    expect(dm(D0 + 17 * HOUR)).toBe('31/12');
    expect(dayTitle(D0)).toBe('Thứ Tư, 30 tháng 12');
    expect(startOfWeek(D0)).toBe(D0 - 7 * HOUR - 2 * DAY);
    expect(startOfMonth(D0)).toBe(Date.UTC(2026, 11, 1) - 7 * HOUR);
  });
  it('ô nhập theo giờ VN hay giờ UTC ra cùng một mốc', () => {
    const at = wallToUtc('2026-12-31', '01:00', 'vn');
    expect(at).toBe(D0 + 18 * HOUR);
    expect(wallToUtc('2026-12-30', '18:00', 'utc')).toBe(at);
    expect(toInputs(at, 'utc')).toEqual({ date: '2026-12-30', time: '18:00' });
    expect(toInputs(at, 'vn')).toEqual({ date: '2026-12-31', time: '01:00' });
  });
  it('lịch theo thứ lưu theo giờ UTC: 01:00 T5 giờ VN là 18:00 T4 UTC', () => {
    const at = D0 + 18 * HOUR;
    expect(shiftWeekdays([4], at, 'vn', 'utc')).toEqual([3]);
    expect(shiftWeekdays([3], at, 'utc', 'vn')).toEqual([4]);
    // 07:00 giờ VN = 00:00 UTC cùng ngày: không đổi
    expect(shiftWeekdays([0, 3], D0, 'vn', 'utc')).toEqual([0, 3]);
  });
});

describe('mô tả lịch lặp', () => {
  it('lặp theo tuần xếp từ thứ Hai, Chủ Nhật cuối, theo giờ UTC', () => {
    expect(describeRecurrence({ kind: 'weekly', days: [0, 3] })).toBe('T4, CN (theo giờ UTC)');
    expect(describeRecurrence({ kind: 'interval', everyMin: 240 })).toBe('Mỗi 4 giờ');
    expect(describeRecurrence(null)).toBe('Không lặp');
  });
});
