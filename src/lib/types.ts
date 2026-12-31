// Khớp 1:1 với struct serde (camelCase) bên Rust core

export type Ms = number;
export type ColorToken = 's1' | 's2' | 's3' | 's4' | 's5' | 's6' | 's7' | 's8';
export const COLOR_TOKENS: ColorToken[] = ['s1', 's2', 's3', 's4', 's5', 's6', 's7', 's8'];

/** Mọi server chạy giờ UTC+0 (Call of Dragons); các trường cũ vẫn có trong dữ liệu nhưng không dùng nữa. */
export interface Server {
  id: number;
  code: string;
  name: string;
  color: ColorToken;
  sortOrder: number;
}

export interface ServerInput {
  id: number | null;
  code: string;
  name: string;
  color: ColorToken;
}

export type Recurrence =
  | { kind: 'daily'; every: number }
  | { kind: 'weekly'; days: number[] }
  | { kind: 'interval'; everyMin: number };

export interface EventRecord {
  id: number;
  serverId: number;
  title: string;
  startUtc: Ms;
  /** 0 = sự kiện tức thời; > 0 thì widget hiện "Đang diễn ra" trong khoảng thời lượng. */
  durationMin: number;
  recurrence: Recurrence | null;
  untilUtc: Ms | null;
  isMajor: boolean;
}

/** Form 0.6.0: Rust tự điền nhắc trước 5 phút; chuông + Telegram/Discord theo Cài đặt chung. */
export type EventDraft = Omit<EventRecord, 'id'>;

export interface EventDetail {
  event: EventRecord;
  note: string | null;
}

export interface Occurrence {
  eventId: number;
  serverId: number;
  title: string;
  atUtc: Ms;
  endUtc: Ms;
  isMajor: boolean;
  recurring: boolean;
  /** Luôn [5] từ 0.6.0 (nhắc trước 5 phút cố định). */
  remindOffsets: number[];
  done: boolean;
  snoozeUntil: Ms | null;
  note: string | null;
}

export type Theme = 'dark' | 'light';
export type WidgetLayer = 'normal' | 'top' | 'bottom';

/** Kết quả "Xóa toàn bộ dữ liệu mẫu". */
export interface DemoCleared {
  servers: number;
  events: number;
  /** Server mẫu được giữ vì đã có sự kiện hoặc ghi chú của người dùng. */
  keptServers: number;
}

export interface Settings {
  theme: Theme;
  widgetLayer: WidgetLayer;
  widgetOpacity: number;
  widgetFilter: number | null;
  soundEnabled: boolean;
  soundVolume: number;
  muteUntil: Ms | null;
}

export const DEFAULT_SETTINGS: Settings = {
  theme: 'dark',
  widgetLayer: 'normal',
  widgetOpacity: 0.94,
  widgetFilter: null,
  soundEnabled: true,
  soundVolume: 0.7,
  muteUntil: null,
};

export interface Bootstrap {
  servers: Server[];
  settings: Settings;
  autostart: boolean;
}

export interface ReminderPayload {
  eventId: number;
  serverId: number;
  title: string;
  occUtc: Ms;
  endUtc: Ms;
  fireAt: Ms;
  /** null = lần nhắc lại sau khi bấm "Nhắc lại 5 phút" */
  offsetMin: number | null;
  sound: boolean;
  headline: string;
}

export interface MainShown {
  origin: string;
  intent: string | null;
}

export type Role = 'admin' | 'viewer' | 'unconfigured';

/** Trạng thái đồng bộ cloud + phân quyền (khớp SyncStatus bên Rust). */
export interface SyncStatus {
  configured: boolean;
  url: string | null;
  running: boolean;
  lastOkAt: Ms | null;
  lastError: string | null;
  pending: number;
  role: Role;
  /** Cloud trả 401 với mã đang lưu (thu hồi / đã xoay mã). */
  revoked: boolean;
  /** Tên mã Chỉ xem. */
  label: string | null;
  /** Số server mã Chỉ xem được xem; null = mọi server. */
  allowedServers: number | null;
}

/** Một mã Chỉ xem (khớp ShareInfo bên Rust, không bao giờ có mã thật). */
export interface ShareInfo {
  id: string;
  label: string;
  /** Mã server được xem; null = mọi server. */
  servers: string[] | null;
  createdAt: Ms;
  lastSeenAt: Ms | null;
}

export interface ShareCreated {
  info: ShareInfo;
  /** Chuỗi chia sẻ Chỉ xem, chỉ hiện một lần. */
  share: string;
}

/** Kênh nhắc ngoài trên cloud (một chỗ cho mọi sự kiện), khớp NotifyConfig bên Rust. */
export interface NotifyChannel {
  /** Cloud đã nạp token/webhook. */
  connected: boolean;
  enabled: boolean;
  roleId?: string | null;
}

export interface NotifyConfig {
  telegram: NotifyChannel;
  discord: NotifyChannel;
}

export interface NotifyPatch {
  telegram?: boolean;
  discord?: boolean;
  /** "" để bỏ tag role */
  discordRoleId?: string;
}
