<script lang="ts">
  import { tick as nextDom } from 'svelte';
  import { flip } from 'svelte/animate';
  import { fly } from 'svelte/transition';
  import { SvelteSet } from 'svelte/reactivity';
  import { api, on, win } from '$lib/api';
  import { clock } from '$lib/clock.svelte';
  import { data, OccQuery } from '$lib/data.svelte';
  import { activeQueue, occKey, statusOf, tallyByServer } from '$lib/occurrence';
  import { countdown, DAY, dm, hm, HOUR, MINUTE, needsSeconds, startOfDay, utcHm, WEEKDAY_SHORT, weekdayOf } from '$lib/time';
  import { dur } from '$lib/motion';
  import type { Occurrence, ReminderPayload } from '$lib/types';
  import ServerBadge from '$lib/components/ServerBadge.svelte';
  import TickBox from '$lib/components/TickBox.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import RoleChip from '$lib/components/RoleChip.svelte';
  import MiniBanner from './MiniBanner.svelte';

  const WIDTH = 340;
  const URGENT = 5 * MINUTE;

  // Khoảng truy vấn canh theo giờ: không tải lại mỗi lần đồng hồ tick
  const hourBase = $derived(Math.floor(clock.now / HOUR) * HOUR);
  const dayStart = $derived(startOfDay(clock.now));
  // Luôn phủ trọn hôm nay để bộ đếm "còn X/Y" khớp với cửa sổ chính
  const q = new OccQuery(() => [Math.min(dayStart, hourBase - 12 * HOUR), hourBase + 48 * HOUR] as const);

  const filter = $derived(data.settings.widgetFilter);
  const visible = $derived(
    q.list.filter((o) => data.serverById.has(o.serverId) && (filter === null || o.serverId === filter)),
  );

  // Việc vừa tick trong widget nán lại 700ms để kịp thấy hiệu ứng rồi mới rời danh sách
  const lingering = new SvelteSet<string>();
  const queue = $derived(
    activeQueue(
      visible.map((o) => (o.done && lingering.has(occKey(o)) ? { ...o, done: false } : o)),
      clock.now,
    ),
  );
  const hero = $derived(queue[0]);
  const rows = $derived(queue.slice(1, 5));

  const today = $derived(tallyByServer(visible.filter((o) => o.atUtc >= dayStart && o.atUtc < dayStart + DAY)).all);

  let banners = $state<ReminderPayload[]>([]);

  /** Còn bao lâu tới mốc kế tiếp: giờ bắt đầu, hoặc giờ kết thúc nếu đang diễn ra. */
  const leftOf = (o: Occurrence) => (clock.now >= o.atUtc ? o.endUtc : o.atUtc) - clock.now;

  const wantSeconds = $derived(queue.slice(0, 5).some((o) => needsSeconds(leftOf(o))));
  $effect(() => {
    if (wantSeconds) return clock.needSeconds();
  });

  $effect(() => {
    const off = on<ReminderPayload>('reminder', (p) => {
      banners = [p, ...banners.filter((b) => occKey(b) !== occKey(p))].slice(0, 3);
    });
    return () => void off.then((f) => f());
  });

  function dropBanner(p: ReminderPayload) {
    banners = banners.filter((b) => occKey(b) !== occKey(p));
    if (!banners.length) void api.bannersCleared();
  }

  // Tick ở cửa sổ khác thì banner tương ứng tự đóng
  $effect(() => {
    const done = new Set(q.list.filter((o) => o.done).map(occKey));
    const stale = banners.filter((b) => done.has(occKey(b)));
    for (const b of stale) dropBanner(b);
  });

  function tick(o: Occurrence) {
    const k = occKey(o);
    // `o` có thể là bản sao đang nán lại; luôn sửa trên bản gốc trong danh sách
    const orig = q.list.find((x) => occKey(x) === k) ?? o;
    if (lingering.has(k)) {
      lingering.delete(k);
    } else {
      lingering.add(k);
      setTimeout(() => lingering.delete(k), 700);
    }
    void data.toggleDone(orig);
  }

  // Cửa sổ ôm sát nội dung: thêm/bớt dòng hay banner thì chiều cao đổi theo
  let root = $state<HTMLElement>();
  $effect(() => {
    const el = root;
    if (!el) return;
    const ro = new ResizeObserver(() => void win.fitHeight(WIDTH, Math.ceil(el.getBoundingClientRect().height)));
    ro.observe(el);
    return () => ro.disconnect();
  });

  // Lần đầu có dữ liệu: khớp chiều cao rồi mới báo Rust hiện widget, tránh chớp khung rỗng và nhảy cỡ.
  // Không dùng requestAnimationFrame vì cửa sổ còn ẩn thì trình duyệt không chạy rAF.
  let announced = false;
  $effect(() => {
    const el = root;
    if (announced || !el || !data.ready || !q.loaded) return;
    announced = true;
    void nextDom()
      .then(() => win.fitHeight(WIDTH, Math.ceil(el.getBoundingClientRect().height)))
      .finally(() => api.widgetReady());
  });

  const noServers = $derived(data.ready && data.servers.length === 0);

  function setFilter(e: Event & { currentTarget: HTMLSelectElement }) {
    const v = e.currentTarget.value;
    void data.updateSettings({ widgetFilter: v ? Number(v) : null });
  }
</script>

<div
  bind:this={root}
  class="flex w-[340px] flex-col overflow-hidden rounded-window border border-line text-ink"
  style:background-color="rgb(var(--ground-rgb) / {data.settings.widgetOpacity})"
>
  <header data-tauri-drag-region class="flex h-11 items-center gap-2 border-b border-line pr-1.5 pl-3.5">
    <span data-tauri-drag-region class="num text-[17px] font-semibold">{hm(clock.now)}</span>
    <span data-tauri-drag-region class="text-[13px] text-ink-2">
      {WEEKDAY_SHORT[weekdayOf(clock.now)]} {dm(clock.now)}
    </span>
    <RoleChip compact />
    <label class="relative ml-auto">
      <span class="sr-only">Lọc theo server</span>
      <select
        value={filter ?? ''}
        onchange={setFilter}
        class="h-7 max-w-36 appearance-none truncate rounded-full border border-line bg-transparent pr-6 pl-2.5 text-[13px] font-medium"
      >
        <option value="">Tất cả</option>
        {#each data.servers as s (s.id)}
          <option value={s.id}>{s.code} {s.name}</option>
        {/each}
      </select>
      <Icon name="chevron-down" size={10} class="pointer-events-none absolute top-1/2 right-2 -translate-y-1/2" />
    </label>
    <button
      type="button"
      aria-label="Mở rộng"
      onclick={() => api.openMain()}
      class="flex size-8 items-center justify-center rounded-md text-ink-2 hover:bg-raised hover:text-ink"
    >
      <Icon name="expand" />
    </button>
  </header>

  {#each banners as b (occKey(b))}
    <div transition:fly={{ y: -8, duration: dur(200) }}>
      <MiniBanner
        reminder={b}
        server={data.serverById.get(b.serverId)}
        ondone={() => {
          dropBanner(b);
          void api.setDone(b.eventId, b.occUtc, true);
        }}
        onsnooze={() => {
          dropBanner(b);
          void api.snooze(b.eventId, b.occUtc, 5);
        }}
        onclose={() => dropBanner(b)}
      />
    </div>
  {/each}

  {#if hero}
    {const s = $derived(data.serverById.get(hero.serverId))}
    {const st = $derived(statusOf(hero, clock.now))}
    {const left = $derived(leftOf(hero))}
    {const urgent = $derived(st === 'upcoming' && left <= URGENT)}
    {const k = $derived(occKey(hero))}
    <section class="flex flex-col gap-2.5 px-3.5 pt-3.5 pb-4">
      <div class="flex items-center gap-2">
        <ServerBadge server={s} />
        <span class="truncate text-[13px] text-ink-2">{s?.name}</span>
        <span class="ml-auto flex-none text-[13px] {st === 'ongoing' ? 'font-semibold text-ink' : 'text-ink-2'}">
          {st === 'ongoing' ? 'Đang diễn ra' : urgent ? 'Còn dưới 5 phút' : 'Nhắc trước 5 phút'}
        </span>
      </div>
      <div class="flex items-start gap-1">
        <h1 class={['strike flex-1 text-xl leading-tight font-semibold', { 'strike-on': lingering.has(k) }]}>{hero.title}</h1>
        <div class="-mt-1.5 -mr-2">
          <TickBox
            checked={hero.done || lingering.has(k)}
            color={s?.color}
            label="Đánh dấu xong {hero.title}"
            onclick={() => tick(hero)}
          />
        </div>
      </div>
      <!-- Dải đếm ngược: còn ≤ 5 phút thì đảo sang nền sáng, đổi một lần -->
      <div
        class="flex items-center justify-between rounded-panel px-3 py-2 transition-colors duration-[240ms]
          {urgent ? 'bg-invert text-on-invert' : st === 'ongoing' ? 'bg-raised' : 'border border-line'}"
      >
        <span class="num text-[40px] leading-none font-semibold">{countdown(left)}</span>
        <span class="num flex flex-col items-end gap-0.5 text-[13px]">
          {#if st === 'ongoing'}
            <b>còn lại, tới {hm(hero.endUtc)}</b>
            <span class="opacity-75">bắt đầu {hm(hero.atUtc)} giờ VN</span>
          {:else}
            <!-- Giờ VN = giờ UTC + 7 (mọi server chạy giờ UTC+0) -->
            <b>{hm(hero.atUtc)} giờ VN</b>
            <span class="opacity-75">{utcHm(hero.atUtc)} UTC</span>
          {/if}
        </span>
      </div>
      {#if st === 'ongoing'}
        <!-- Tiến độ chỉ nhích theo phút: thanh 3px không cần cập nhật mỗi giây, và không để transition
             chạy liên tục (transition 1 giây khởi động lại mỗi giây = vẽ 60 khung/giây không ngừng) -->
        {const minute = $derived(Math.floor(clock.now / MINUTE) * MINUTE)}
        {const progress = $derived(Math.min(1, (minute - hero.atUtc) / Math.max(1, hero.endUtc - hero.atUtc)))}
        <div class="h-[3px] overflow-hidden rounded-full bg-line" role="progressbar" aria-valuenow={Math.round(progress * 100)} aria-label="Tiến độ sự kiện">
          <div
            class="h-full origin-left transition-transform duration-[240ms] ease-out"
            style:background-color="var(--{s?.color ?? 's4'}-ink)"
            style:transform="scaleX({progress})"
          ></div>
        </div>
      {/if}
    </section>
  {:else if noServers && data.unconfigured}
    <!-- Máy mới: dẫn sang màn hình nhập chuỗi chia sẻ ở cửa sổ chính -->
    <section class="flex flex-col items-start gap-2 px-3.5 py-5">
      <p class="text-[15px] font-semibold">Chưa kết nối lịch</p>
      <p class="text-[13px] text-ink-2">Dán chuỗi chia sẻ Chỉ xem mà Quản trị gửi cho bạn để xem lịch.</p>
      <button type="button" onclick={() => api.openMain()} class="h-8 rounded-full bg-invert px-3 text-[13px] font-semibold text-on-invert">
        Nhập chuỗi chia sẻ
      </button>
    </section>
  {:else if noServers}
    <section class="flex flex-col items-start gap-2 px-3.5 py-5">
      <p class="text-[15px] font-semibold">Chưa có server nào</p>
      {#if data.canEdit}
        <p class="text-[13px] text-ink-2">Thêm server bạn đang chơi và giờ UTC của nó, sau đó thêm lịch sự kiện cho server đó.</p>
        <button type="button" onclick={() => api.openMain('new-server')} class="h-8 rounded-full bg-invert px-3 text-[13px] font-semibold text-on-invert">
          Thêm server
        </button>
      {:else}
        <p class="text-[13px] text-ink-2">Lịch tự cập nhật từ cloud mỗi 2 phút.</p>
      {/if}
    </section>
  {:else if q.loaded}
    <section class="flex flex-col items-start gap-2 px-3.5 py-5">
      <p class="text-[15px]">Không còn việc nào trong 48 giờ tới.</p>
      {#if data.canEdit}
        <button type="button" onclick={() => api.openMain('new-event')} class="h-8 rounded-full bg-invert px-3 text-[13px] font-semibold text-on-invert">
          Thêm sự kiện
        </button>
      {/if}
    </section>
  {/if}

  {#if rows.length}
    <ul class="border-t border-line">
      {#each rows as o (occKey(o))}
        {const s = $derived(data.serverById.get(o.serverId))}
        {const st = $derived(statusOf(o, clock.now))}
        {const k = $derived(occKey(o))}
        <li
          animate:flip={{ duration: dur(240) }}
          class={[
            'grid min-h-12 grid-cols-[auto_minmax(0,1fr)_auto_36px] items-center gap-2.5 border-b border-line pr-1.5 pl-3.5 transition-opacity duration-[180ms]',
            { 'opacity-60': lingering.has(k) },
          ]}
        >
          <ServerBadge server={s} />
          <span class="flex min-w-0 flex-col">
            <span class={['strike truncate text-sm font-medium', { 'strike-on': lingering.has(k) }]}>{o.title}</span>
            <span class="num text-xs text-ink-2">
              {st === 'ongoing' ? `Đang diễn ra, tới ${hm(o.endUtc)}` : hm(o.atUtc)}
            </span>
          </span>
          <span class="num text-[17px] font-semibold">
            {st === 'ongoing' ? `còn ${countdown(leftOf(o))}` : countdown(leftOf(o))}
          </span>
          <TickBox checked={o.done || lingering.has(k)} color={s?.color} label="Đánh dấu xong {o.title}" onclick={() => tick(o)} />
        </li>
      {/each}
    </ul>
  {/if}

  <footer class="flex h-11 items-center pr-3.5 pl-1.5">
    {#if data.canEdit}
      <button
        type="button"
        onclick={() => api.openMain(noServers ? 'new-server' : 'new-event')}
        class="flex h-9 items-center gap-2 rounded-md px-2 text-sm font-medium text-ink-2 hover:text-ink"
      >
        <Icon name="plus" size={14} />{noServers ? 'Thêm server' : 'Thêm sự kiện'}
      </button>
    {:else}
      <!-- Giữ chiều cao footer như cũ để widget không nhảy kích thước -->
      <span class="w-2"></span>
    {/if}
    <span class="ml-auto text-[13px] text-ink-2" title="Số việc chưa tick trên tổng số việc hôm nay">
      Hôm nay còn <b class="num font-semibold text-ink">{today.remaining}/{today.total}</b>
    </span>
  </footer>
</div>
