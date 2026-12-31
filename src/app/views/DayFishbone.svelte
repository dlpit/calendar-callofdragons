<script lang="ts">
  import { clock } from '$lib/clock.svelte';
  import { data } from '$lib/data.svelte';
  import { DEFAULT_OPTS, layoutDay } from '$lib/fishbone/layout';
  import { occKey, statusOf } from '$lib/occurrence';
  import { addDays, countdown, hm, HOUR, needsSeconds, sameDay } from '$lib/time';
  import { grow, rise } from '$lib/motion';
  import type { Occurrence } from '$lib/types';
  import type { TimeMode } from '../types';
  import ServerBadge from '$lib/components/ServerBadge.svelte';
  import TickBox from '$lib/components/TickBox.svelte';
  import Icon from '$lib/components/Icon.svelte';

  let {
    day,
    occs,
    loaded,
    timeMode,
    selectedKey,
    onselect,
  }: {
    day: number;
    occs: Occurrence[];
    loaded: boolean;
    timeMode: TimeMode;
    selectedKey: string | null;
    onselect: (key: string) => void;
  } = $props();

  const REACH = DEFAULT_OPTS.reach;
  const RULER = 52;

  const isToday = $derived(sameDay(day, clock.now));
  const dayEnd = $derived(addDays(day, 1));
  const sorted = $derived([...occs].sort((a, b) => a.atUtc - b.atUtc));

  // Hôm nay: chuỗi việc đã xong ở đầu ngày gom thành một dòng mở ra được
  let showEarly = $state(false);
  const early = $derived.by(() => {
    if (!isToday) return [];
    const out: Occurrence[] = [];
    for (const o of sorted) {
      if (o.done && o.endUtc <= clock.now) out.push(o);
      else break;
    }
    return out.length >= 2 ? out : [];
  });
  const items = $derived(showEarly ? sorted : sorted.slice(early.length));
  const from = $derived.by(() => {
    if (showEarly || !early.length) return day;
    const first = Math.min(items[0]?.atUtc ?? clock.now, clock.now);
    return Math.max(day, day + Math.floor((first - day) / HOUR) * HOUR);
  });

  const cardH = (o: Occurrence) => 46 + (o.note ? 20 : 0);
  const layout = $derived(layoutDay(items, from, dayEnd, cardH, isToday ? clock.now : null));

  let width = $state(800);
  const cx = $derived(width / 2);
  const cardW = $derived(Math.max(170, Math.min(270, cx - REACH - 8 - RULER)));

  // Thước giờ, mốc "bây giờ" và giờ trên thẻ cùng một hệ: giờ VN (UTC+7) hoặc giờ UTC của game
  const zone = $derived(timeMode);
  const timeOf = (o: Occurrence) => hm(o.atUtc, zone);

  const wantSeconds = $derived(
    isToday && items.some((o) => !o.done && needsSeconds((clock.now >= o.atUtc ? o.endUtc : o.atUtc) - clock.now)),
  );
  $effect(() => {
    if (wantSeconds) return clock.needSeconds();
  });

  // Không chạy hiệu ứng nhánh mọc cho lần tải đầu, chỉ cho sự kiện thêm sau đó
  let animate = $state(false);
  let scroller = $state<HTMLElement>();
  let scrolled = false;
  $effect(() => {
    if (!loaded || !scroller || scrolled) return;
    scrolled = true;
    const target = isToday ? layout.yOf(clock.now) : (layout.placed[0]?.y ?? 0);
    scroller.scrollTop = Math.max(0, target - scroller.clientHeight * 0.25);
    requestAnimationFrame(() => (animate = true));
  });

  function tagOf(o: Occurrence): string {
    const st = statusOf(o, clock.now);
    if (st === 'done') return 'Xong';
    if (st === 'missed') return 'Đã lỡ';
    if (st === 'ongoing') return `Đang diễn ra, còn ${countdown(o.endUtc - clock.now)}`;
    if (o.atUtc - clock.now < HOUR) return `còn ${countdown(o.atUtc - clock.now)}`;
    return o.isMajor ? 'Mốc lớn' : '';
  }
</script>

<div bind:this={scroller} class="h-full overflow-y-auto">
  {#if early.length}
    <button
      type="button"
      onclick={() => (showEarly = !showEarly)}
      aria-expanded={showEarly}
      class="mx-5 mt-3 flex h-10 w-[calc(100%-40px)] items-center gap-2.5 rounded-panel border border-dashed border-line px-3 text-[13px] text-ink-2 hover:text-ink"
    >
      <Icon name="chevron-down" size={12} class="transition-transform {showEarly ? 'rotate-180' : ''}" />
      {showEarly ? 'Thu gọn' : 'Hiện'} {early.length} việc đã xong, từ {hm(early[0]!.atUtc, zone)} đến {hm(early.at(-1)!.atUtc, zone)}
    </button>
  {/if}

  {#if loaded && !items.length && !early.length}
    <p class="px-5 py-10 text-[15px] text-ink-2">Ngày này chưa có việc nào.{data.canEdit ? ' Bấm Thêm sự kiện để tạo mốc mới.' : ''}</p>
  {/if}

  <div class="relative mx-5" style:height="{layout.height}px" bind:clientWidth={width}>
    {#each layout.hours as h (h.at)}
      <div class="absolute h-px bg-surface" style:top="{h.y}px" style:left="{RULER}px" style:right="0"></div>
      <span class="num absolute left-0 text-xs text-ink-2" style:top="{h.y - 8}px">
        {hm(h.at, zone)}
      </span>
    {/each}

    <div class="absolute top-0 bottom-0 -ml-px w-0.5 bg-line" style:left="{cx}px"></div>

    {#each layout.gaps as g (g.from)}
      <div class="absolute flex -translate-x-1/2 items-center" style:left="{cx}px" style:top="{g.y}px" style:height="{g.h}px">
        <span class="rounded-full border border-line bg-ground px-2 text-xs text-ink-2">{Math.round((g.to - g.from) / HOUR)} giờ trống</span>
      </div>
    {/each}

    <!-- Sự kiện có thời lượng: một đoạn màu trên trục từ giờ bắt đầu tới giờ kết thúc -->
    {#each layout.placed as p (occKey(p.item))}
      {#if p.endY > p.y}
        {const s = $derived(data.serverById.get(p.item.serverId))}
        <div
          class="absolute -ml-0.5 w-1 rounded-full"
          style:left="{cx}px"
          style:top="{p.y}px"
          style:height="{p.endY - p.y}px"
          style:background-color="var(--{s?.color ?? 's4'}-ink)"
          style:opacity={statusOf(p.item, clock.now) === 'ongoing' ? 1 : 0.35}
        ></div>
      {/if}
    {/each}

    {#if isToday && clock.now >= from && clock.now < dayEnd}
      {const y = $derived(layout.yOf(clock.now))}
      <div class="absolute right-0 h-px bg-ink opacity-55" style:left="{RULER - 8}px" style:top="{y}px"></div>
      <span class="num absolute left-0 flex h-5 items-center rounded-full bg-invert px-1.5 text-xs font-semibold text-on-invert" style:top="{y - 10}px">
        {hm(clock.now, zone)}
      </span>
    {/if}

    {#each layout.placed as p (occKey(p.item))}
      {const o = $derived(p.item)}
      {const s = $derived(data.serverById.get(o.serverId))}
      {const k = $derived(occKey(o))}
      {const L = $derived(p.side === 'L')}
      {const rot = $derived(L ? -p.angle : p.angle)}
      {const sel = $derived(k === selectedKey)}
      {const node = $derived(sel ? 16 : 12)}
      {const ink = $derived(`var(--${s?.color ?? 's4'}-ink)`)}
      <span
        class="absolute -mt-[0.75px] h-[1.5px]"
        style:top="{p.y}px"
        style:left="{L ? cx - p.len : cx}px"
        style:width="{p.len}px"
        style:transform-origin={L ? 'right center' : 'left center'}
        style:transform="rotate({rot}deg)"
        style:background-color={ink}
        style:opacity={o.done ? 0.45 : 1}
        in:grow={{ rot, enabled: animate }}
      ></span>
      <!-- Nốt: tròn là việc thường, thoi là mốc lớn; tô đặc khi đã xong hoặc đang chọn -->
      <span
        class="absolute box-border border-2 transition-colors"
        style:top="{p.y}px"
        style:left="{cx}px"
        style:width="{node}px"
        style:height="{node}px"
        style:margin="-{node / 2}px 0 0 -{node / 2}px"
        style:border-radius={o.isMajor ? '2px' : '50%'}
        style:transform={o.isMajor ? 'rotate(45deg)' : 'none'}
        style:border-color={ink}
        style:background-color={o.done || sel ? ink : 'var(--ground)'}
      ></span>
      <div
        class="absolute flex gap-1 rounded-panel border transition-[background-color,border-color,opacity] duration-[180ms]
          {L ? 'flex-row-reverse' : ''} {sel ? 'border-line bg-surface' : 'border-transparent bg-ground'}"
        style:top="{p.top - 8}px"
        style:left="{L ? cx - REACH - 4 - cardW : cx + REACH + 4}px"
        style:width="{cardW}px"
        style:opacity={o.done ? 0.6 : 1}
        in:rise={{ enabled: animate }}
      >
        <TickBox checked={o.done} color={s?.color} label="Đánh dấu xong {o.title}" onclick={() => data.toggleDone(o)} />
        <button
          type="button"
          onclick={() => onselect(k)}
          aria-pressed={sel}
          class="flex min-w-0 flex-1 flex-col gap-[3px] py-2 {L ? 'items-end pl-2 text-right' : 'items-start pr-2 text-left'}"
        >
          <span class="flex items-center gap-1.5 {L ? 'flex-row-reverse' : ''}">
            <ServerBadge server={s} size="sm" />
            <span class="num text-[13px] font-semibold text-ink-2">{timeOf(o)}</span>
            {#if tagOf(o)}<span class="text-xs whitespace-nowrap text-ink-2">{tagOf(o)}</span>{/if}
          </span>
          <span class={['strike max-w-full truncate text-[15px] leading-tight font-semibold', { 'strike-on': o.done }]}>{o.title}</span>
          {#if o.note}
            <span class="max-w-full truncate text-[13px] text-ink-2">{o.note}</span>
          {/if}
        </button>
      </div>
    {/each}
  </div>
</div>
