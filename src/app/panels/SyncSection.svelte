<script lang="ts">
  import { api, errorText } from '$lib/api';
  import { data } from '$lib/data.svelte';
  import { dm, hm, startOfDay } from '$lib/time';
  import type { NotifyConfig, NotifyPatch, ShareInfo } from '$lib/types';
  import ConnectForm from '$lib/components/ConnectForm.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import ServerBadge from '$lib/components/ServerBadge.svelte';
  import Icon from '$lib/components/Icon.svelte';

  let { section, h3, row }: { section: string; h3: string; row: string } = $props();

  const sync = $derived(data.sync);
  let msg = $state('');
  let busy = $state<string | null>(null);
  let confirmDisconnect = $state(false);

  /** Chạy một thao tác, hiện kết quả ngay dưới nút. */
  async function act(key: string, fn: () => Promise<string>) {
    busy = key;
    msg = '';
    try {
      msg = await fn();
    } catch (e) {
      msg = errorText(e);
    } finally {
      busy = null;
    }
  }

  const syncLine = $derived.by(() => {
    if (!sync) return '';
    if (sync.running) return 'Đang đồng bộ…';
    if (sync.lastError) return sync.lastError;
    const when = sync.lastOkAt ? `Đã đồng bộ lúc ${hm(sync.lastOkAt)}` : 'Chưa đồng bộ lần nào';
    return sync.pending ? `${when}, còn ${sync.pending} thay đổi chờ gửi` : when;
  });

  async function disconnect() {
    if (!confirmDisconnect) return void (confirmDisconnect = true);
    confirmDisconnect = false;
    data.sync = await api.syncDisconnect();
  }

  // ---------- Chia sẻ Chỉ xem (chỉ Quản trị) ----------
  let shares = $state<ShareInfo[] | null>(null);
  let shareError = $state('');
  let label = $state('');
  let scope = $state<'all' | 'pick'>('all');
  let picked = $state<number[]>([]);
  /** Chuỗi chia sẻ vừa tạo: chỉ giữ trong bộ nhớ của panel này, đóng Cài đặt là mất. */
  let created = $state<{ label: string; share: string } | null>(null);
  let copied = $state(false);
  let revoking = $state<string | null>(null);

  async function loadShares() {
    try {
      shares = await api.shareList();
      shareError = '';
    } catch (e) {
      shareError = errorText(e);
    }
  }
  // ---------- Kênh nhắc ngoài: một chỗ cho mọi sự kiện (cloud) ----------
  let notify = $state<NotifyConfig | null>(null);
  let notifyError = $state('');

  async function loadNotify() {
    try {
      notify = await api.notifyGet();
      notifyError = '';
    } catch (e) {
      notifyError = errorText(e);
    }
  }

  function setNotify(patch: NotifyPatch, done: string) {
    void act('notify', async () => {
      notify = await api.notifySet(patch);
      return done;
    });
  }

  $effect(() => {
    if (data.canEdit && sync?.configured) {
      void loadShares();
      void loadNotify();
    }
  });

  async function createShare() {
    await act('share', async () => {
      const r = await api.shareCreate(label, scope === 'all' ? null : picked);
      created = { label: r.info.label, share: r.share };
      copied = false;
      label = '';
      picked = [];
      scope = 'all';
      await loadShares();
      return '';
    });
  }

  async function revoke(s: ShareInfo) {
    if (revoking !== s.id) return void (revoking = s.id);
    revoking = null;
    await act(`revoke:${s.id}`, async () => {
      await api.shareRevoke(s.id);
      await loadShares();
      return `Đã thu hồi mã “${s.label}”. Máy dùng mã này sẽ dừng cập nhật ở lần đồng bộ tới.`;
    });
  }

  function seen(t: number | null) {
    if (!t) return 'Chưa dùng';
    return t >= startOfDay(Date.now()) ? `Dùng lần cuối ${hm(t)} hôm nay` : `Dùng lần cuối ${dm(t)}`;
  }

  // ---------- Nâng cao: cấu hình Quản trị ----------
  let adminAck = $state(false);

  const btn = 'h-9 rounded-panel border border-line px-3 text-sm font-medium hover:bg-raised disabled:opacity-60';
  const input = 'h-9 rounded-panel border border-line bg-ground px-3 text-sm outline-none focus:border-line-strong';
</script>

<section class={section}>
  <h3 class={h3}>Đồng bộ & Phân quyền</h3>

  {#if !sync}
    <p class="text-sm text-ink-2">Đang tải…</p>
  {:else if sync.role === 'unconfigured'}
    <p class="text-sm leading-relaxed text-ink-2">
      Máy chưa kết nối cloud. Dán chuỗi chia sẻ Chỉ xem mà Quản trị gửi cho bạn; lịch tự cập nhật mỗi 2 phút.
    </p>
    <ConnectForm onconnected={(s) => (msg = s.role === 'admin' ? 'Đã kết nối với quyền Quản trị.' : 'Đã kết nối ở chế độ Chỉ xem.')} />
  {:else}
    <div class={row}>
      <span class="flex min-w-0 flex-col gap-0.5">
        <span class="flex items-center gap-2 font-semibold">
          <span class={['size-2 flex-none rounded-full', sync.revoked || sync.lastError ? 'bg-danger' : 'bg-[var(--s2)]']}></span>
          {sync.role === 'admin' ? 'Quản trị (Toàn quyền)' : sync.label ? `Chỉ xem, mã “${sync.label}”` : 'Chỉ xem'}
        </span>
        <span class={['text-[13px]', sync.revoked || sync.lastError ? 'text-danger' : 'text-ink-2']}>{syncLine}</span>
      </span>
      {#if !sync.revoked}
        <button
          type="button"
          disabled={!!busy || sync.running}
          onclick={() => act('now', async () => ((data.sync = await api.syncNow()), 'Đã đồng bộ xong.'))}
          class="{btn} flex-none"
        >
          {busy === 'now' ? 'Đang đồng bộ…' : 'Đồng bộ ngay'}
        </button>
      {/if}
    </div>
    <p class="text-[13px] break-all text-ink-2">{sync.url}</p>

    {#if sync.revoked}
      <!-- Mã bị thu hồi / đã xoay: lịch trên máy vẫn xem được, nhập mã mới để chạy lại -->
      <ConnectForm onconnected={() => (msg = 'Đã kết nối lại.')} />
    {:else if sync.role === 'viewer'}
      <p class="text-[13px] leading-relaxed text-ink-2">
        Lịch do Quản trị cập nhật{sync.allowedServers !== null ? `, mã này xem ${sync.allowedServers} server` : ''}. Máy này tự kéo về mỗi
        2 phút. Tick “Đã xong” và nhắc lại chỉ lưu trên máy này.
      </p>
    {:else}
      <!-- Kênh nhắc ngoài: mọi sự kiện nhắc trước 5 phút qua các kênh đang bật (một chỗ cho mọi sự kiện) -->
      <div class="mt-1 flex flex-col gap-3 rounded-panel border border-line p-3.5">
        <span class="text-sm font-semibold">Kênh nhắc ngoài</span>
        <p class="-mt-2 text-[13px] leading-relaxed text-ink-2">
          Cloud nhắc mọi sự kiện trước 5 phút kể cả khi tắt PC: tên sự kiện, server, giờ VN + giờ UTC và ghi chú. Discord không tag ai.
        </p>
        {#if notify}
          {#each [['telegram', 'Telegram'], ['discord', 'Discord']] as const as [key, name] (key)}
            {const ch = $derived(notify[key])}
            <label class={row}>
              <span>
                {name}
                {#if !ch.connected}<span class="text-[13px] text-ink-2"> chưa kết nối</span>{/if}
              </span>
              <input
                type="checkbox"
                checked={ch.enabled && ch.connected}
                disabled={!ch.connected || busy === 'notify'}
                onchange={(e) => setNotify({ [key]: e.currentTarget.checked }, `${e.currentTarget.checked ? 'Đã bật' : 'Đã tắt'} nhắc qua ${name}.`)}
                class="size-4 accent-[var(--s4)]"
              />
            </label>
          {/each}
          <div class="flex flex-wrap gap-2">
            <button type="button" disabled={!!busy || !notify.telegram.connected} onclick={() => act('tg', async () => (await api.syncTest('telegram'), 'Đã gửi tin thử về Telegram.'))} class={btn}>
              Gửi thử Telegram
            </button>
            <button type="button" disabled={!!busy || !notify.discord.connected} onclick={() => act('dc', async () => (await api.syncTest('discord'), 'Đã gửi tin thử vào kênh Discord.'))} class={btn}>
              Gửi thử Discord
            </button>
          </div>
        {:else if notifyError}
          <p class="text-[13px] text-danger">{notifyError}</p>
        {:else}
          <p class="text-[13px] text-ink-2">Đang tải…</p>
        {/if}
      </div>
    {/if}

    {#if msg}<p class="text-[13px] text-ink-2" role="status">{msg}</p>{/if}

    {#if data.canEdit}
      <div class="mt-1 flex flex-col gap-3 rounded-panel border border-line p-3.5">
        <span class="text-sm font-semibold">Chia sẻ chỉ xem</span>
        <p class="-mt-2 text-[13px] leading-relaxed text-ink-2">
          Tạo mã cho anh em trong liên minh: họ xem được lịch và ghi chú của sự kiện, không sửa hay xóa được, không thấy cài đặt
          Telegram/Discord.
        </p>

        {#if created}
          <div class="flex flex-col gap-2 rounded-panel bg-raised p-3">
            <span class="text-[13px]">
              Đã tạo mã <b>“{created.label}”</b>. Chuỗi chia sẻ chỉ hiện lần này, copy rồi gửi cho người cần xem.
            </span>
            <div class="flex flex-wrap gap-2">
              <button
                type="button"
                onclick={async () => {
                  if (!created) return;
                  await navigator.clipboard.writeText(created.share);
                  copied = true;
                }}
                class="flex h-9 items-center gap-1.5 rounded-panel bg-invert px-3.5 text-sm font-semibold text-on-invert"
              >
                <Icon name="copy" size={13} />{copied ? 'Đã copy' : 'Copy chuỗi chia sẻ (Chỉ xem)'}
              </button>
              <button type="button" onclick={() => (created = null)} class={btn}>Xong</button>
            </div>
            <span class="text-xs text-ink-2">Bên kia mở app, dán chuỗi vào ô “Chuỗi chia sẻ Chỉ xem” rồi bấm Kết nối.</span>
          </div>
        {:else}
          <form
            class="flex flex-col gap-2.5"
            onsubmit={(e) => {
              e.preventDefault();
              void createShare();
            }}
          >
            <input bind:value={label} maxlength="60" placeholder="Tên mã, vd Anh em RFF" aria-label="Tên mã chia sẻ" class={input} />
            <div class={row}>
              Phạm vi
              <Segmented
                label="Phạm vi mã chia sẻ"
                tone="soft"
                value={scope}
                onchange={(v: 'all' | 'pick') => (scope = v)}
                options={[
                  { value: 'all', label: 'Mọi server' },
                  { value: 'pick', label: 'Chọn server' },
                ]}
              />
            </div>
            {#if scope === 'pick'}
              <div class="flex flex-wrap gap-1.5">
                {#each data.servers as s (s.id)}
                  {const on = $derived(picked.includes(s.id))}
                  <button
                    type="button"
                    aria-pressed={on}
                    onclick={() => (picked = on ? picked.filter((x) => x !== s.id) : [...picked, s.id])}
                    class="flex h-8 items-center gap-1.5 rounded-full border pr-3 pl-1 text-[13px] font-medium {on ? 'border-line-strong bg-raised' : 'border-line text-ink-2'}"
                  >
                    <ServerBadge server={s} size="sm" />{s.name}
                  </button>
                {/each}
              </div>
            {/if}
            <div class="flex justify-end">
              <button
                type="submit"
                disabled={!label.trim() || (scope === 'pick' && !picked.length) || !!busy}
                class="h-9 rounded-panel bg-invert px-3.5 text-sm font-semibold text-on-invert disabled:opacity-50"
              >
                {busy === 'share' ? 'Đang tạo…' : 'Tạo mã Chỉ xem'}
              </button>
            </div>
          </form>
        {/if}

        {#if shareError}
          <p class="text-[13px] text-danger">{shareError}</p>
        {:else if shares?.length}
          <ul class="flex flex-col divide-y divide-line border-t border-line">
            {#each shares as s (s.id)}
              <li class="flex items-center gap-3 py-2.5">
                <span class="flex min-w-0 flex-1 flex-col gap-0.5">
                  <span class="truncate text-sm font-medium">{s.label}</span>
                  <span class="truncate text-xs text-ink-2">
                    {s.servers ? s.servers.join(', ') : 'Mọi server'}. {seen(s.lastSeenAt)}
                  </span>
                </span>
                <button
                  type="button"
                  disabled={busy === `revoke:${s.id}`}
                  onclick={() => revoke(s)}
                  class={['h-8 flex-none rounded-panel border px-3 text-[13px] font-medium', revoking === s.id ? 'border-danger text-danger' : 'border-line hover:bg-raised']}
                >
                  {revoking === s.id ? 'Bấm lần nữa' : 'Thu hồi'}
                </button>
              </li>
            {/each}
          </ul>
        {:else if shares}
          <p class="text-[13px] text-ink-2">Chưa có mã Chỉ xem nào.</p>
        {/if}
      </div>

      <!-- Cấu hình Quản trị: giấu trong mục Nâng cao, phải xác nhận mới copy được -->
      <details class="group rounded-panel border border-line px-3.5 py-2.5">
        <summary class="cursor-pointer text-[13px] font-medium text-ink-2 select-none">Nâng cao: cài thêm máy Quản trị</summary>
        <div class="mt-2.5 flex flex-col gap-2.5">
          <p class="text-[13px] leading-relaxed text-danger">
            Cấu hình Quản trị có toàn quyền thêm, sửa, xóa lịch và gửi Telegram/Discord. Chỉ dán vào máy của chính bạn, không gửi
            cho ai, không mở khi đang stream. Muốn chia sẻ cho người khác, dùng mã Chỉ xem ở trên.
          </p>
          <label class="flex items-center gap-2 text-[13px]">
            <input type="checkbox" bind:checked={adminAck} class="size-4 accent-[var(--s4)]" />
            Tôi hiểu, đây là máy của tôi
          </label>
          <div>
            <button
              type="button"
              disabled={!adminAck || !!busy}
              onclick={() =>
                act('admin', async () => {
                  await navigator.clipboard.writeText(await api.syncExportAdmin());
                  adminAck = false;
                  return 'Đã copy cấu hình Quản trị. Dán xong trên máy kia thì copy một thứ khác để xóa khỏi clipboard.';
                })}
              class={btn}
            >
              Copy cấu hình Quản trị
            </button>
          </div>
        </div>
      </details>
    {/if}

    <div>
      <button
        type="button"
        onclick={disconnect}
        class={['h-9 rounded-panel border px-3 text-sm font-medium', confirmDisconnect ? 'border-danger text-danger' : 'border-line text-ink-2 hover:bg-raised']}
      >
        {confirmDisconnect ? (sync.role === 'viewer' ? 'Bấm lần nữa: ngắt và xóa lịch trên máy' : 'Bấm lần nữa để ngắt') : 'Ngắt kết nối'}
      </button>
    </div>
  {/if}
</section>
