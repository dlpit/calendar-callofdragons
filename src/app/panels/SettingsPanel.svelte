<script lang="ts">
  import { api } from '$lib/api';
  import { clock } from '$lib/clock.svelte';
  import { data } from '$lib/data.svelte';
  import { hm, HOUR } from '$lib/time';
  import type { Theme, WidgetLayer } from '$lib/types';
  import Segmented from '$lib/components/Segmented.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import SyncSection from './SyncSection.svelte';

  // Thanh trượt giữ giá trị tạm khi kéo, chỉ lưu khi thả tay
  let volume = $state(Math.round(data.settings.soundVolume * 100));
  let opacity = $state(Math.round(data.settings.widgetOpacity * 100));
  // Nút nguy hiểm cần bấm hai lần; lần đầu chỉ chuyển sang trạng thái xác nhận, 4 giây không bấm thì thôi
  let confirming = $state<'clear' | 'reset' | null>(null);
  let confirmTimer: ReturnType<typeof setTimeout> | undefined;
  let dataResult = $state('');

  function arm(kind: 'clear' | 'reset') {
    confirming = kind;
    dataResult = '';
    clearTimeout(confirmTimer);
    confirmTimer = setTimeout(() => (confirming = null), 4000);
  }

  async function clearDemo() {
    if (confirming !== 'clear') return arm('clear');
    confirming = null;
    const r = await api.clearDemoData();
    dataResult =
      r.servers + r.events === 0
        ? 'Không còn dữ liệu mẫu nào.'
        : `Đã xóa ${r.servers} server và ${r.events} sự kiện mẫu.` +
          (r.keptServers ? ` Giữ lại ${r.keptServers} server mẫu vì đã có việc hoặc ghi chú của bạn.` : '');
  }

  let inbox = $state<string | null>(null);
  $effect(() => {
    if (data.canEdit && inbox === null) void api.inboxDir().then((d) => (inbox = d));
  });

  async function resetDemo() {
    if (confirming !== 'reset') return arm('reset');
    confirming = null;
    await api.resetDemo();
    dataResult = 'Đã nạp lại dữ liệu mẫu theo giờ hiện tại.';
  }

  const muted = $derived(data.settings.muteUntil !== null && data.settings.muteUntil > clock.now);
  const s = $derived(data.settings);

  const section = 'flex flex-col gap-3 border-b border-line px-5 py-4 last:border-b-0';
  const h3 = 'text-[13px] font-semibold text-ink-2';
  const row = 'flex items-center justify-between gap-4 text-sm';
</script>

<div class="flex flex-col">
  <section class={section}>
    <h3 class={h3}>Nhắc trên PC (trước 5 phút)</h3>
    <label class={row}>
      Phát chuông của app
      <input type="checkbox" checked={s.soundEnabled} onchange={(e) => data.updateSettings({ soundEnabled: e.currentTarget.checked })} class="size-4 accent-[var(--s4)]" />
    </label>
    <div class="flex items-center gap-3 text-sm">
      <label for="vol" class="w-20 flex-none">Âm lượng</label>
      <input
        id="vol"
        type="range"
        min="0"
        max="100"
        step="5"
        bind:value={volume}
        onchange={() => data.updateSettings({ soundVolume: volume / 100 })}
        class="flex-1 accent-[var(--s4)]"
      />
      <span class="num w-10 text-right">{volume}%</span>
      <button
        type="button"
        onclick={() => api.testSound(volume / 100)}
        class="flex h-8 items-center gap-1.5 rounded-full border border-line px-3 text-[13px] font-medium hover:bg-raised"
      >
        <Icon name="play" size={12} />Nghe thử
      </button>
    </div>
    <label class={row}>
      Tạm tắt nhắc 1 giờ
      <input
        type="checkbox"
        checked={muted}
        onchange={(e) => data.updateSettings({ muteUntil: e.currentTarget.checked ? Date.now() + HOUR : null })}
        class="size-4 accent-[var(--s4)]"
      />
    </label>
    {#if muted && s.muteUntil}<p class="-mt-1 text-[13px] text-ink-2">Nhắc lại bình thường từ {hm(s.muteUntil)}</p>{/if}
    <p class="text-[13px] leading-relaxed text-ink-2">
      Windows có thể tự bật Không làm phiền khi bạn chơi game và chặn toast. Chuông của app vẫn kêu. Muốn toast vẫn hiện, thêm Calendar Callofdragons vào danh sách ưu tiên ở Settings, System, Notifications.
    </p>
  </section>

  <section class={section}>
    <h3 class={h3}>Widget</h3>
    <div class={row}>
      Lớp hiển thị
      <Segmented
        label="Lớp hiển thị của widget"
        tone="soft"
        value={s.widgetLayer}
        onchange={(v: WidgetLayer) => data.updateSettings({ widgetLayer: v })}
        options={[
          { value: 'normal', label: 'Bình thường' },
          { value: 'top', label: 'Luôn ở trên' },
          { value: 'bottom', label: 'Luôn ở dưới' },
        ]}
      />
    </div>
    <div class="flex items-center gap-3 text-sm">
      <label for="op" class="w-20 flex-none">Độ đậm nền</label>
      <input
        id="op"
        type="range"
        min="60"
        max="100"
        step="2"
        bind:value={opacity}
        onchange={() => data.updateSettings({ widgetOpacity: opacity / 100 })}
        class="flex-1 accent-[var(--s4)]"
      />
      <span class="num w-10 text-right">{opacity}%</span>
    </div>
    <p class="text-[13px] text-ink-2">Chỉ nền mờ đi, chữ luôn nét. Khi có lời nhắc, widget tạm nổi lên trên rồi trở về lớp đã chọn.</p>
  </section>

  <section class={section}>
    <h3 class={h3}>Chung</h3>
    <div class={row}>
      Giao diện
      <Segmented
        label="Giao diện"
        tone="soft"
        value={s.theme}
        onchange={(v: Theme) => data.updateSettings({ theme: v })}
        options={[
          { value: 'dark', label: 'Tối' },
          { value: 'light', label: 'Sáng' },
        ]}
      />
    </div>
    <label class={row}>
      Khởi động cùng Windows, chỉ hiện widget
      <input
        type="checkbox"
        checked={data.autostart}
        onchange={async (e) => (data.autostart = await api.setAutostart(e.currentTarget.checked))}
        class="size-4 accent-[var(--s4)]"
      />
    </label>
  </section>

  <SyncSection {section} {h3} {row} />

  <!-- Máy Chỉ xem: không có hộp thư nhập lịch, không có thao tác dữ liệu (Rust cũng chặn) -->
  {#if data.canEdit}
  <section class={section}>
    <h3 class={h3}>Nhập lịch từ Claude</h3>
    <div class={row}>
      <span class="min-w-0 text-ink-2">
        Thả file lịch (.json) vào <span class="font-medium break-all text-ink">{inbox ?? '…'}</span>, app tự thêm sự kiện
        trong vài giây.
      </span>
      <button type="button" onclick={() => api.openInbox()} class="h-9 flex-none rounded-panel border border-line px-3 text-sm font-medium hover:bg-raised">
        Mở thư mục
      </button>
    </div>
  </section>

  <section class={section}>
    <h3 class={h3}>Dữ liệu</h3>
    <div class={row}>
      <span class="text-ink-2">Xóa server, sự kiện và ghi chú mẫu. Những gì bạn tự thêm hoặc đã sửa được giữ lại.</span>
      <button
        type="button"
        onclick={clearDemo}
        class={[
          'h-9 flex-none rounded-panel border px-3 text-sm font-medium',
          confirming === 'clear' ? 'border-danger text-danger' : 'border-line hover:bg-raised',
        ]}
      >
        {confirming === 'clear' ? 'Bấm lần nữa để xóa' : 'Xóa toàn bộ dữ liệu mẫu'}
      </button>
    </div>
    <div class={row}>
      <span class="text-ink-2">Nạp lại bộ 4 server mẫu với lịch tính theo giờ hiện tại.</span>
      <button
        type="button"
        onclick={resetDemo}
        class={[
          'h-9 flex-none rounded-panel border px-3 text-sm font-medium',
          confirming === 'reset' ? 'border-danger text-danger' : 'border-line hover:bg-raised',
        ]}
      >
        {confirming === 'reset' ? 'Bấm lần nữa để nạp' : 'Nạp lại dữ liệu mẫu'}
      </button>
    </div>
    {#if dataResult}
      <p class="text-[13px] text-ink-2" role="status">{dataResult}</p>
    {/if}
  </section>
  {/if}
</div>
