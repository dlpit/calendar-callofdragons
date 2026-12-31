// Trình bày lời nhắc cho Telegram (HTML) và Discord (Embed). Hàm thuần, test được.
// 0.6.0: giờ hiện "07:00 giờ VN · 00:00 UTC" (giờ VN = UTC + 7, mọi server giờ UTC+0); Role ID chung trong Cài đặt.

import { MINUTE } from './schedule';

/** Tên hiện trong tin Telegram và Discord. */
export const APP_NAME = 'Calendar Callofdragons';

/** Mã màu server của app (giống --s1 … --s8 trong app). */
export const SERVER_COLORS: Record<string, number> = {
  s1: 0xf2b33d,
  s2: 0x2fb8a6,
  s3: 0xf0605d,
  s4: 0x5b9bff,
  s5: 0xa88bfa,
  s6: 0x8bc34a,
  s7: 0xf27bb5,
  s8: 0x5cc8e8,
};

/** Giờ VN = giờ UTC + 7 (Việt Nam không có giờ mùa hè). */
export const VN_OFFSET_MIN = 420;

export interface Item {
  serverLabel: string;
  serverColor: string;
  title: string;
  occUtc: number;
  offsetMin: number | null;
  isMajor: boolean;
  note: string | null;
}

const pad = (n: number) => String(n).padStart(2, '0');

/** "HH:MM dd/mm" ở múi lệch `offsetMin` so với UTC. */
export function wall(ms: number, offsetMin: number, withDate = true): string {
  const d = new Date(ms + offsetMin * MINUTE);
  const hm = `${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}`;
  return withDate ? `${hm} ${pad(d.getUTCDate())}/${pad(d.getUTCMonth() + 1)}` : hm;
}

export function headline(it: Pick<Item, 'title' | 'offsetMin'>): string {
  if (it.offsetMin === null) return `Nhắc lại: ${it.title}`;
  if (it.offsetMin === 0) return `${it.title} bắt đầu`;
  const m = it.offsetMin;
  const lead = m >= 60 && m % 60 === 0 ? `${m / 60} giờ` : `${m} phút`;
  return `${it.title} sau ${lead}`;
}

const escapeHtml = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
const excerpt = (s: string, n: number) => (s.length > n ? `${s.slice(0, n - 1).trimEnd()}…` : s);

/** "07:00 30/12 giờ VN · 00:00 UTC" */
export const vnUtc = (ms: number) => `${wall(ms, VN_OFFSET_MIN)} giờ VN · ${wall(ms, 0, false)} UTC`;

/** Một tin Telegram gom mọi lời nhắc của cùng một phút. */
export function telegramText(items: Item[]): string {
  return items
    .map((it) => {
      const lines = [`${it.isMajor ? '❗ ' : ''}<b>${escapeHtml(headline(it))}</b>`, `${escapeHtml(it.serverLabel)} · ${vnUtc(it.occUtc)}`];
      if (it.note) lines.push(`<i>${escapeHtml(excerpt(it.note, 200))}</i>`);
      return lines.join('\n');
    })
    .join('\n\n');
}

export interface DiscordPayload {
  content?: string;
  username: string;
  embeds: unknown[];
  allowed_mentions: { parse: string[]; roles: string[] };
}

export const validRoleId = (r: string | null | undefined): r is string => !!r && /^\d{5,25}$/.test(r);

/** Webhook Discord nhận tối đa 10 embed một lần: chia lô. Chỉ ping đúng Role ID chung trong Cài đặt (nếu có). */
export function discordPayloads(items: Item[], roleId: string | null, content?: string): DiscordPayload[] {
  const roles = validRoleId(roleId) ? [roleId] : [];
  const out: DiscordPayload[] = [];
  for (let i = 0; i < items.length; i += 10) {
    const chunk = items.slice(i, i + 10);
    const text = [content, ...roles.map((r) => `<@&${r}>`)].filter(Boolean).join(' ');
    out.push({
      username: APP_NAME,
      ...(text ? { content: text } : {}),
      // Chỉ cho phép ping đúng role đã cấu hình, chặn @everyone lọt vào từ tên sự kiện
      allowed_mentions: { parse: [], roles },
      embeds: chunk.map((it) => {
        const unix = Math.floor(it.occUtc / 1000);
        const lines = [`**${it.serverLabel}** · ${vnUtc(it.occUtc)} · <t:${unix}:R>`];
        if (it.note) lines.push(`> ${excerpt(it.note, 300).replace(/\n/g, '\n> ')}`);
        return {
          title: excerpt(`${it.isMajor ? '❗ ' : ''}${headline(it)}`, 250),
          description: lines.join('\n'),
          color: SERVER_COLORS[it.serverColor] ?? SERVER_COLORS.s4,
          timestamp: new Date(it.occUtc).toISOString(),
          footer: { text: APP_NAME },
        };
      }),
    });
  }
  return out;
}
