import type {
  DemoCleared, NotifyConfig, NotifyPatch, ShareCreated, ShareInfo, SyncStatus,
  Bootstrap, EventDetail, EventDraft, Ms, Occurrence, Server, ServerInput, Settings,
} from './types';

type Invoke = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
type Listen = <T>(event: string, cb: (payload: T) => void) => Promise<() => void>;

/** Chạy trong Tauri thì gọi Rust; mở bằng trình duyệt (npm run dev) thì dùng backend giả lập. */
export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

const bridge: Promise<{ invoke: Invoke; listen: Listen }> = isTauri
  ? Promise.all([import('@tauri-apps/api/core'), import('@tauri-apps/api/event')]).then(([core, ev]) => ({
      invoke: core.invoke as Invoke,
      listen: (<T>(e: string, cb: (p: T) => void) => ev.listen<T>(e, (x) => cb(x.payload))) as Listen,
    }))
  : import('./mock').then((m) => ({ invoke: m.invoke, listen: m.listen }));

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return (await bridge).invoke<T>(cmd, args);
}

export async function on<T>(event: string, cb: (payload: T) => void): Promise<() => void> {
  return (await bridge).listen<T>(event, cb);
}

/** Lỗi từ Rust trả về dạng chuỗi tiếng Việt, hiện thẳng cho người dùng. */
export const errorText = (e: unknown) => (typeof e === 'string' ? e : e instanceof Error ? e.message : 'Có lỗi xảy ra');

export const api = {
  bootstrap: () => call<Bootstrap>('bootstrap'),
  listServers: () => call<Server[]>('list_servers'),
  saveServer: (input: ServerInput) => call<Server>('save_server', { input }),
  deleteServer: (id: number) => call<void>('delete_server', { id }),

  occurrences: (from: Ms, to: Ms) => call<Occurrence[]>('list_occurrences', { from, to }),
  getEvent: (id: number) => call<EventDetail>('get_event', { id }),
  createEvents: (drafts: EventDraft[]) => call<number[]>('create_events', { drafts }),
  updateEvent: (id: number, draft: EventDraft) => call<void>('update_event', { id, draft }),
  deleteEvent: (id: number) => call<void>('delete_event', { id }),
  setEventNote: (eventId: number, body: string) => call<void>('set_event_note', { eventId, body }),
  setDone: (eventId: number, occUtc: Ms, done: boolean) => call<void>('set_done', { eventId, occUtc, done }),
  snooze: (eventId: number, occUtc: Ms, minutes: number) => call<Ms>('snooze', { eventId, occUtc, minutes }),

  saveSettings: (settings: Settings) => call<Settings>('save_settings', { settings }),
  setAutostart: (enabled: boolean) => call<boolean>('set_autostart', { enabled }),
  testSound: (volume: number) => call<void>('test_sound', { volume }),
  resetDemo: () => call<void>('reset_demo'),
  clearDemoData: () => call<DemoCleared>('clear_demo_data'),
  widgetReady: () => call<void>('widget_ready'),
  inboxDir: () => call<string | null>('inbox_dir'),
  syncStatus: () => call<SyncStatus>('sync_status'),
  syncConnect: (text: string) => call<SyncStatus>('sync_connect', { text }),
  syncDisconnect: () => call<SyncStatus>('sync_disconnect'),
  syncNow: () => call<SyncStatus>('sync_now'),
  /** Cấu hình Quản trị đầy đủ (có mã Quản trị): chỉ gọi sau khi người dùng xác nhận. */
  syncExportAdmin: () => call<string>('sync_export_admin'),
  syncTest: (channel: 'telegram' | 'discord') => call<void>('sync_test', { channel }),
  shareCreate: (label: string, serverIds: number[] | null) => call<ShareCreated>('share_create', { label, serverIds }),
  notifyGet: () => call<NotifyConfig>('notify_get'),
  notifySet: (patch: NotifyPatch) => call<NotifyConfig>('notify_set', { patch }),
  shareList: () => call<ShareInfo[]>('share_list'),
  shareRevoke: (id: string) => call<void>('share_revoke', { id }),
  openInbox: () => call<void>('open_inbox'),

  openMain: (intent: string | null = null) => call<void>('open_main', { intent }),
  hideMain: () => call<void>('hide_main'),
  takeMainIntent: () => call<string | null>('take_main_intent'),
  bannersCleared: () => call<void>('banners_cleared'),
};

/** Thao tác cửa sổ hiện tại; ngoài Tauri thì bỏ qua. */
export const win = {
  async fitHeight(width: number, height: number) {
    if (!isTauri) return;
    const [{ getCurrentWindow }, { LogicalSize }] = await Promise.all([
      import('@tauri-apps/api/window'),
      import('@tauri-apps/api/dpi'),
    ]);
    await getCurrentWindow().setSize(new LogicalSize(width, height));
  },
  async minimize() {
    if (!isTauri) return;
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await getCurrentWindow().minimize();
  },
};
