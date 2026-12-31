import { describe, expect, it } from 'vitest';
import { between, DAY, expand, HOUR, MINUTE, stateKey, weekday, type OccState, type SchedEvent } from '../src/schedule';

// 2026-12-30 00:00 UTC (07:00 giờ VN), thứ Tư
const D0 = 1_798_588_800_000;
const ev = (p: Partial<SchedEvent> = {}): SchedEvent => ({
  uuid: 'e1', serverUuid: 's1', title: 't', startUtc: D0, durationMin: 0, recurrence: null, untilUtc: null, ...p,
});

describe('expand (khớp calendar-core/recurrence.rs, giờ UTC)', () => {
  it('thứ trong tuần theo giờ UTC của game', () => {
    expect(weekday(D0)).toBe(3);
    // 23:00 thứ Ba UTC (06:00 thứ Tư giờ VN) vẫn là thứ Ba của game
    expect(weekday(D0 - HOUR)).toBe(2);
  });
  it('lặp ngày, chu kỳ, tuần và until', () => {
    const daily = ev({ recurrence: { kind: 'daily', every: 1 } });
    expect(expand(daily, D0, D0 + 3 * DAY)).toEqual([D0, D0 + DAY, D0 + 2 * DAY]);
    expect(expand({ ...daily, untilUtc: D0 + DAY }, D0, D0 + 5 * DAY)).toEqual([D0, D0 + DAY]);
    const every4h = ev({ recurrence: { kind: 'interval', everyMin: 240 } });
    expect(expand(every4h, D0 + HOUR, D0 + 9 * HOUR)).toEqual([D0 + 4 * HOUR, D0 + 8 * HOUR]);
    // thứ Hai, Tư, Sáu
    const weekly = ev({ recurrence: { kind: 'weekly', days: [1, 3, 5] } });
    expect(expand(weekly, D0, D0 + 7 * DAY).map(weekday)).toEqual([3, 5, 1]);
  });
  it('sự kiện đang diễn ra vẫn được trả về', () => {
    expect(expand(ev({ durationMin: 90 }), D0 + HOUR, D0 + 2 * HOUR)).toEqual([D0]);
  });
});

describe('between (khớp calendar-core/reminders.rs): nhắc trước đúng 5 phút', () => {
  it('mỗi lần xảy ra một lần nhắc lúc giờ bắt đầu − 5 phút, cửa sổ (after, until]', () => {
    const e = ev({ startUtc: D0 + HOUR });
    expect(between([e], new Map(), D0 + HOUR - 16 * MINUTE, D0 + HOUR)).toEqual([
      { eventUuid: 'e1', occUtc: D0 + HOUR, fireAt: D0 + 55 * MINUTE, offsetMin: 5 },
    ]);
    expect(between([e], new Map(), D0 + 55 * MINUTE, D0 + HOUR)).toEqual([]);
  });
  it('lần đã tick xong hoặc bỏ qua thì im, snooze thì nhắc lại', () => {
    const e = ev({ startUtc: D0 + HOUR });
    const done = new Map<string, OccState>([[stateKey('e1', D0 + HOUR), { doneAt: D0, skipped: false, snoozeUntil: null }]]);
    expect(between([e], done, D0, D0 + 2 * HOUR)).toEqual([]);
    const snoozed = new Map<string, OccState>([[stateKey('e1', D0 + HOUR), { doneAt: null, skipped: false, snoozeUntil: D0 + HOUR + 5 * MINUTE }]]);
    const r = between([e], snoozed, D0 + HOUR + MINUTE, D0 + HOUR + 6 * MINUTE);
    expect(r).toEqual([{ eventUuid: 'e1', occUtc: D0 + HOUR, fireAt: D0 + HOUR + 5 * MINUTE, offsetMin: null }]);
  });
  it('lịch lặp hằng ngày nhắc mỗi ngày trước 5 phút', () => {
    const e = ev({ startUtc: D0, recurrence: { kind: 'daily', every: 1 } });
    const r = between([e], new Map(), D0 + 2 * DAY - 6 * MINUTE, D0 + 2 * DAY);
    expect(r).toEqual([{ eventUuid: 'e1', occUtc: D0 + 2 * DAY, fireAt: D0 + 2 * DAY - 5 * MINUTE, offsetMin: 5 }]);
  });
});
