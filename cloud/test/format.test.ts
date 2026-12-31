import { describe, expect, it } from 'vitest';
import { discordPayloads, headline, telegramText, vnUtc, wall, type Item } from '../src/format';

const D0 = 1_798_588_800_000; // 2026-12-30 00:00 UTC = 07:00 giờ VN
const item = (p: Partial<Item> = {}): Item => ({
  serverLabel: 'VIE 991', serverColor: 's1', title: 'Hạn báo danh <Pren>', occUtc: D0, offsetMin: 5, isMajor: false, note: null, ...p,
});

describe('định dạng tin nhắn', () => {
  it('giờ VN (UTC+7) và giờ UTC', () => {
    expect(wall(D0, 420)).toBe('07:00 30/12');
    expect(wall(D0, 0, false)).toBe('00:00');
    expect(vnUtc(D0)).toBe('07:00 30/12 giờ VN · 00:00 UTC');
    // 18:00 UTC ngày 30/12 = 01:00 giờ VN ngày 31/12
    expect(vnUtc(D0 + 18 * 3_600_000)).toBe('01:00 31/12 giờ VN · 18:00 UTC');
  });
  it('tiêu đề: nhắc trước 5 phút, nhắc lại', () => {
    expect(headline({ title: 'X', offsetMin: 5 })).toBe('X sau 5 phút');
    expect(headline({ title: 'X', offsetMin: null })).toBe('Nhắc lại: X');
  });
  it('Telegram: escape HTML, gom nhiều lời nhắc cùng phút vào một tin, không còn "giờ server"', () => {
    const t = telegramText([item({ note: 'Tập trung <cổng> Bắc' }), item({ title: 'Reset', isMajor: true })]);
    expect(t).toContain('<b>Hạn báo danh &lt;Pren&gt; sau 5 phút</b>');
    expect(t).toContain('VIE 991 · 07:00 30/12 giờ VN · 00:00 UTC');
    expect(t).toContain('<i>Tập trung &lt;cổng&gt; Bắc</i>');
    expect(t.split('\n\n')).toHaveLength(2);
    expect(t).toContain('❗ <b>Reset sau 5 phút</b>');
    expect(t).not.toContain('giờ server');
  });
  it('Discord: embed màu server, giờ VN + UTC, đếm ngược <t:R>, chỉ ping Role ID chung, tối đa 10 embed/lần', () => {
    const [p] = discordPayloads([item(), item({ serverColor: 's3' })], '123456789012345678');
    expect(p!.content).toBe('<@&123456789012345678>');
    expect(p!.allowed_mentions).toEqual({ parse: [], roles: ['123456789012345678'] });
    const e = p!.embeds as { color: number; description: string; footer: { text: string } }[];
    expect(e[0]!.color).toBe(0xf2b33d);
    expect(e[1]!.color).toBe(0xf0605d);
    expect(e[0]!.description).toContain('07:00 30/12 giờ VN · 00:00 UTC');
    expect(e[0]!.description).toContain(`<t:${D0 / 1000}:R>`);
    expect(p!.username).toBe('Calendar Callofdragons');
    expect(e[0]!.footer.text).toBe('Calendar Callofdragons');
    // Role ID không hợp lệ (vd @everyone) thì không ping ai
    expect(discordPayloads([item()], '@everyone')[0]!.allowed_mentions.roles).toEqual([]);
    expect(discordPayloads([item()], null)[0]!.content).toBeUndefined();
    expect(discordPayloads(Array.from({ length: 23 }, () => item()), null)).toHaveLength(3);
  });
});
