import { describe, expect, it } from 'vitest';
import { normalizeFilter, parseConfig } from '../src/widget';

describe('widget: chuẩn hóa ?s= trước khi làm khóa cache', () => {
  it('trim + viết hoa + lấy chữ đầu', () => {
    expect(normalizeFilter(' vie ')).toBe('VIE');
    expect(normalizeFilter('vie 991')).toBe('VIE');
    expect(normalizeFilter('Rff')).toBe('RFF');
  });
  it('rỗng / all → mọi server; ký tự lạ hay quá dài → "_" (không khớp server nào)', () => {
    expect(normalizeFilter(null)).toBeNull();
    expect(normalizeFilter('   ')).toBeNull();
    expect(normalizeFilter('all')).toBeNull();
    expect(normalizeFilter('<script>')).toBe('_');
    expect(normalizeFilter('A'.repeat(300))).toBe('_');
    expect(normalizeFilter('VIEW1')).toBe('_');
  });
});

describe('widget: cấu hình trong meta', () => {
  it('mặc định tắt, ghi chú tắt, chưa mở server nào', () => {
    expect(parseConfig(new Map())).toEqual({ enabled: false, notes: false, servers: [] });
  });
  it('đọc cấu hình đã lưu, bỏ giá trị hỏng', () => {
    expect(parseConfig(new Map([['widget.enabled', '1'], ['widget.servers', '["a","b",3]']]))).toEqual({ enabled: true, notes: false, servers: ['a', 'b'] });
    expect(parseConfig(new Map([['widget.servers', 'hỏng']])).servers).toEqual([]);
  });
});
