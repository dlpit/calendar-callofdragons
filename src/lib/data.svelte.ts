import { api, on } from './api';
import { DEFAULT_SETTINGS, type Ms, type Occurrence, type Server, type Settings, type SyncStatus } from './types';

function applyTheme(theme: Settings['theme']) {
  document.documentElement.dataset.theme = theme;
}

/** Trạng thái dùng chung của một cửa sổ. Rust là nguồn sự thật; đây chỉ là bản cache. */
class AppData {
  servers = $state<Server[]>([]);
  settings = $state<Settings>({ ...DEFAULT_SETTINGS });
  autostart = $state(false);
  ready = $state(false);
  /** Trạng thái đồng bộ + vai trò; Rust gửi lại qua sự kiện `sync-status` mỗi khi đổi. */
  sync = $state<SyncStatus | null>(null);
  /** Chỉ máy Quản trị còn hiệu lực mới thấy nút thêm/sửa/xóa (Rust vẫn chặn lại lần nữa). */
  canEdit = $derived(this.sync?.role === 'admin' && !this.sync.revoked);
  /** Máy Chỉ xem (kể cả mã đã bị thu hồi): hiện chip "Chỉ xem". */
  viewer = $derived(this.sync?.role === 'viewer');
  /** Máy mới chưa nhập chuỗi chia sẻ: hiện màn hình kết nối. */
  unconfigured = $derived(this.sync !== null && this.sync.role === 'unconfigured');
  /** Tăng sau mỗi thay đổi dữ liệu để các truy vấn lịch tự tải lại. */
  version = $state(0);

  serverById = $derived(new Map(this.servers.map((s) => [s.id, s])));

  async init() {
    const b = await api.bootstrap();
    this.servers = b.servers;
    this.settings = b.settings;
    this.autostart = b.autostart;
    this.sync = await api.syncStatus();
    applyTheme(b.settings.theme);

    await on<SyncStatus>('sync-status', (s) => {
      this.sync = s;
    });
    await on<string>('data-changed', async (scope) => {
      if (scope === 'servers' || scope === 'all') this.servers = await api.listServers();
      this.version++;
    });
    await on<Settings>('settings-changed', (s) => {
      this.settings = s;
      applyTheme(s.theme);
    });
    this.ready = true;
  }

  async updateSettings(patch: Partial<Settings>) {
    const next = await api.saveSettings({ ...this.settings, ...patch });
    this.settings = next;
    applyTheme(next.theme);
  }

  /** Tick lạc quan: UI đổi ngay, Rust xác nhận rồi các cửa sổ khác tải lại. */
  async toggleDone(o: Occurrence) {
    o.done = !o.done;
    try {
      await api.setDone(o.eventId, o.atUtc, o.done);
    } catch {
      o.done = !o.done;
    }
  }
}

export const data = new AppData();

/**
 * Danh sách lần lặp của một khoảng thời gian, tự tải lại khi khoảng đổi hoặc dữ liệu đổi.
 * Phải tạo trong lúc component khởi tạo vì dùng `$effect`.
 */
export class OccQuery {
  list = $state<Occurrence[]>([]);
  loaded = $state(false);

  constructor(range: () => readonly [Ms, Ms]) {
    $effect(() => {
      const [from, to] = range();
      void data.version;
      let live = true;
      api.occurrences(from, to).then((r) => {
        if (!live) return;
        this.list = r;
        this.loaded = true;
      });
      return () => {
        live = false;
      };
    });
  }
}
