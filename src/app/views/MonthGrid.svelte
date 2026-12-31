<script lang="ts">
  import { clock } from '$lib/clock.svelte';
  import { data } from '$lib/data.svelte';
  import { addDays, dateOf, monthOf, sameDay, WEEKDAY_LONG } from '$lib/time';
  import type { Occurrence } from '$lib/types';

  let {
    month,
    gridStart,
    occs,
    onopenday,
  }: { month: number; gridStart: number; occs: Occurrence[]; onopenday: (day: number) => void } = $props();

  const cells = $derived.by(() => {
    const m = monthOf(month);
    return Array.from({ length: 42 }, (_, i) => {
      const d = addDays(gridStart, i);
      const end = addDays(d, 1);
      const list = occs.filter((o) => o.atUtc >= d && o.atUtc < end);
      const majors = list.filter((o) => o.isMajor);
      // Chấm: mỗi server có việc thường trong ngày một chấm, theo thứ tự server
      const colors = data.servers.filter((s) => list.some((o) => !o.isMajor && o.serverId === s.id)).map((s) => s.color);
      return { d, inMonth: monthOf(d) === m, majors, colors, count: list.length };
    });
  });

  // Thứ Hai đầu tuần
  const heads = [1, 2, 3, 4, 5, 6, 0].map((i) => WEEKDAY_LONG[i]);
</script>

<div class="h-full overflow-auto px-5 py-4">
  <div class="grid grid-cols-[repeat(7,minmax(0,1fr))] gap-px overflow-hidden rounded-panel border border-line bg-line">
    {#each heads as h (h)}
      <span class="bg-ground px-2.5 py-2 text-[13px] text-ink-2">{h}</span>
    {/each}
    {#each cells as c (c.d)}
      {const today = $derived(sameDay(c.d, clock.now))}
      <button
        type="button"
        onclick={() => onopenday(c.d)}
        aria-label="Mở ngày {dateOf(c.d)}, {c.count} việc"
        class="flex min-h-24 flex-col gap-1.5 px-2.5 py-2 text-left hover:bg-surface {today ? 'bg-surface' : c.inMonth ? 'bg-ground' : 'bg-ground-dim'}"
      >
        <span class="flex items-center justify-between">
          <span
            class="num -ml-1 flex h-6 min-w-6 items-center justify-center rounded-full px-1 text-[15px] font-semibold
              {today ? 'bg-invert text-on-invert' : c.inMonth ? '' : 'text-ink-2'}"
          >
            {dateOf(c.d)}
          </span>
          <span class="flex gap-[3px]">
            {#each c.colors as color (color)}
              <span class="size-1.5 rounded-full" style:background-color="var(--{color}-ink)"></span>
            {/each}
          </span>
        </span>
        {#each c.majors.slice(0, 2) as o (o.eventId + ':' + o.atUtc)}
          {const s = $derived(data.serverById.get(o.serverId))}
          <span
            class="truncate rounded px-1.5 py-0.5 text-xs leading-tight font-semibold"
            style:background-color="var(--{s?.color ?? 's4'})"
            style:color="var(--chip-ink)">{o.title}</span
          >
        {/each}
        {#if c.majors.length > 2}
          <span class="text-xs text-ink-2">+{c.majors.length - 2} mốc lớn</span>
        {/if}
      </button>
    {/each}
  </div>
</div>
