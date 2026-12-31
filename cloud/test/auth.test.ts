import { describe, expect, it } from 'vitest';
import { FAIL_LIMIT, hashToken, newViewerToken, recordFailure, tooManyFailures, VIEWER_PREFIX, viewerOverLimit } from '../src/auth';

describe('mã Chỉ xem', () => {
  it('có tiền tố và đủ dài, mỗi lần một mã khác', () => {
    const a = newViewerToken();
    const b = newViewerToken();
    expect(a.startsWith(VIEWER_PREFIX)).toBe(true);
    expect(a.length).toBeGreaterThanOrEqual(46);
    expect(a).not.toBe(b);
    expect(a).toMatch(/^[A-Za-z0-9_-]+$/);
  });
  it('chỉ lưu SHA-256 hex', async () => {
    expect(await hashToken('abc')).toBe('ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad');
  });
});

describe('chặn dò mã', () => {
  it('khóa IP sau FAIL_LIMIT lần sai trong 1 phút, hết phút thì mở', () => {
    const ip = '203.0.113.9';
    for (let i = 0; i < FAIL_LIMIT - 1; i++) recordFailure(ip, 1000);
    expect(tooManyFailures(ip, 1000)).toBe(false);
    recordFailure(ip, 1000);
    expect(tooManyFailures(ip, 1000)).toBe(true);
    expect(tooManyFailures('198.51.100.1', 1000)).toBe(false);
    expect(tooManyFailures(ip, 1000 + 61_000)).toBe(false);
  });
  it('người xem kéo quá 30 lần/phút thì bị chặn', () => {
    let blocked = false;
    for (let i = 0; i < 31; i++) blocked = viewerOverLimit('v1', 5000);
    expect(blocked).toBe(true);
    expect(viewerOverLimit('v1', 5000 + 61_000)).toBe(false);
  });
});
