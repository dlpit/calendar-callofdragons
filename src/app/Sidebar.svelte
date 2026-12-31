<script lang="ts">
  import { data } from '$lib/data.svelte';
  import type { Tally } from '$lib/occurrence';
  import type { Server } from '$lib/types';
  import ServerBadge from '$lib/components/ServerBadge.svelte';
  import Icon from '$lib/components/Icon.svelte';

  let {
    filter,
    tallies,
    totalTally,
    onfilter,
    onaddserver,
    oneditserver,
  }: {
    filter: number | null;
    tallies: Map<number, Tally>;
    totalTally: Tally;
    onfilter: (id: number | null) => void;
    onaddserver: () => void;
    oneditserver: (s: Server) => void;
  } = $props();

  const zero: Tally = { total: 0, remaining: 0 };
  const row = 'group flex h-10 w-full items-center gap-2.5 rounded-panel px-2 text-left text-sm';
</script>

{#snippet count(t: Tally)}
  <!-- Cùng định dạng "còn/tổng" với thanh tiêu đề và widget -->
  <span class="num ml-auto text-[13px] text-ink-2" title="Còn {t.remaining} việc chưa xong trên {t.total} việc hôm nay">
    <b class="font-semibold {t.remaining ? 'text-ink' : ''}">{t.remaining}</b>/{t.total}
  </span>
{/snippet}

<nav aria-label="Server" class="flex w-60 flex-none flex-col gap-5 overflow-y-auto border-r border-line px-3 py-4">
  <div class="flex flex-col gap-0.5">
    <span class="px-2 pb-1.5 text-[13px] font-semibold text-ink-2">Server</span>
    <button type="button" aria-pressed={filter === null} onclick={() => onfilter(null)} class="{row} font-semibold {filter === null ? 'bg-raised' : 'hover:bg-surface'}">
      <span class="size-[22px] flex-none rounded-full border-[1.5px] border-dashed border-ink-2"></span>
      Tất cả server
      {@render count(totalTally)}
    </button>
    {#each data.servers as s (s.id)}
      <div class="relative">
        <button type="button" aria-pressed={filter === s.id} onclick={() => onfilter(filter === s.id ? null : s.id)} class="{row} pr-9 font-medium {filter === s.id ? 'bg-raised' : 'hover:bg-surface'}">
          <ServerBadge server={s} />
          <span class="truncate">{s.name}</span>
          {@render count(tallies.get(s.id) ?? zero)}
        </button>
        {#if data.canEdit}
          <button
            type="button"
            aria-label="Sửa server {s.name}"
            onclick={() => oneditserver(s)}
            class="absolute top-1/2 right-1 flex size-7 -translate-y-1/2 items-center justify-center rounded-md text-ink-2 hover:bg-raised hover:text-ink"
          >
            <Icon name="edit" size={13} />
          </button>
        {/if}
      </div>
    {/each}
    {#if data.canEdit}
      <button type="button" onclick={onaddserver} class="{row} text-ink-2 hover:text-ink">
        <span class="flex size-[22px] items-center justify-center"><Icon name="plus" size={14} /></span>Thêm server
      </button>
    {/if}
  </div>
  <!-- 0.6.0: bỏ "Ghi chú nhanh" của server, ghi chú ngắn chỉ còn gắn với từng sự kiện -->
</nav>
