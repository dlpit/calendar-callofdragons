<script lang="ts">
  import { clock } from '$lib/clock.svelte';
  import { data } from '$lib/data.svelte';
  import { occKey, statusOf, tallyByServer } from '$lib/occurrence';
  import { addDays, dm, hm, sameDay, WEEKDAY_SHORT, weekdayOf } from '$lib/time';
  import type { Occurrence } from '$lib/types';
  import type { TimeMode } from '../types';
  import ServerBadge from '$lib/components/ServerBadge.svelte';

  let {
    from,
    occs,
    filter,
    timeMode,
    onselect,
    onopenday,
  }: {
    from: number;
    occs: Occurrence[];
    filter: number | null;
    timeMode: TimeMode;
    onselect: (key: string) => void;
    onopenday: (day: number) => void;
  } = $props();

  const days = $derived(Array.from({ length: 7 }, (_, i) => addDays(from, i)));
  const dayIndex = (at: number) => days.findIndex((d, i) => at >= d && at < (days[i + 1] ?? addDays(d, 1)));
  const servers = $derived(data.servers.filter((s) => filter === null || s.id === filter));

  // Việc có mặt đủ 7 ngày được gom lên cột đầu: ô ngày chỉ còn việc riêng, dễ cân đối giữa các server
  const dailyIds = $derived.by(() => {
    const seen = new Map<number, Set<number>>();
    for (const o of occs) {
      const set = seen.get(o.eventId) ?? new Set();
      set.add(dayIndex(o.atUtc));
      seen.set(o.eventId, set);
    }
    return new Set([...seen].filter(([, s]) => s.size >= 7).map(([id]) => id));
  });

  const cells = $derived.by(() => {
    const m = new Map<string, Occurrence[]>();
    for (const o of occs) {
      if (dailyIds.has(o.eventId)) continue;
      const k = `${o.serverId}:${dayIndex(o.atUtc)}`;
      m.set(k, [...(m.get(k) ?? []), o]);
    }
    return m;
  });

  // Giờ VN (UTC+7) hoặc giờ UTC của game, cột ngày luôn theo ngày giờ VN
  const timeOf = (o: Occurrence) => hm(o.atUtc, timeMode);

  function dailySummary(serverId: number): string {
    const seen = new Map<number, string>();
    for (const o of occs) {
      if (o.serverId === serverId && dailyIds.has(o.eventId) && !seen.has(o.eventId)) {
        seen.set(o.eventId, `${o.title} ${timeOf(o)}`);
      }
    }
    return [...seen.values()].join(', ');
  }

  const dayTally = (i: number) => tallyByServer(occs.filter((o) => dayIndex(o.atUtc) === i)).all;
</script>

<div class="h-full overflow-auto px-5 py-4">
  <div class="grid min-w-[900px] grid-cols-[176px_repeat(7,minmax(0,1fr))] border-t border-l border-line">
    <div class="border-r border-b border-line px-3 py-2.5 text-[13px] text-ink-2">Server và việc hằng ngày</div>
    {#each days as d, i (d)}
      {const t = $derived(dayTally(i))}
      {const today = $derived(sameDay(d, clock.now))}
      <button
        type="button"
        onclick={() => onopenday(d)}
        class="flex flex-col gap-0.5 border-r border-b border-line px-3 py-2 text-left hover:bg-surface {today ? 'bg-surface' : ''}"
      >
        <span class="text-sm {today ? 'font-bold' : 'font-medium'}">{WEEKDAY_SHORT[weekdayOf(d)]} {dm(d)}</span>
        <span class="num text-[13px] text-ink-2" title="Còn {t.remaining} việc chưa xong trên {t.total}">còn {t.remaining}/{t.total}</span>
      </button>
    {/each}

    {#each servers as s (s.id)}
      <div class="flex flex-col gap-1.5 border-r border-b border-line px-3 py-2.5">
        <span class="flex items-center gap-2 text-sm font-semibold"><ServerBadge server={s} />{s.name}</span>
        <span class="text-xs leading-snug text-ink-2">{dailySummary(s.id) || 'Không có việc hằng ngày'}</span>
      </div>
      {#each days as d, i (d)}
        <div class="flex min-h-[72px] flex-col gap-1 border-r border-b border-line p-2 {sameDay(d, clock.now) ? 'bg-surface' : ''}">
          {#each cells.get(`${s.id}:${i}`) ?? [] as o (occKey(o))}
            {const st = $derived(statusOf(o, clock.now))}
            <button
              type="button"
              onclick={() => onselect(occKey(o))}
              class="flex flex-col gap-px rounded-md bg-raised px-2 py-1.5 text-left text-[13px] leading-tight hover:outline hover:outline-line-strong {st === 'done' ? 'opacity-60' : ''}"
            >
              <span class="num flex flex-wrap items-center gap-x-1.5 font-semibold text-ink-2">
                <span class="size-1.5 flex-none rounded-full" style:background-color="var(--{s.color}-ink)"></span>
                {timeOf(o)}
                {#if st === 'ongoing'}<span class="font-sans font-normal whitespace-nowrap">đang diễn ra</span>{/if}
              </span>
              <span class={['strike', { 'strike-on': o.done }]}>{o.title}</span>
            </button>
          {/each}
        </div>
      {/each}
    {/each}
  </div>
</div>
