<script lang="ts">
  import { dayTitle, dm, addDays, monthOf, startOfWeek, yearOf } from '$lib/time';
  import Segmented from '$lib/components/Segmented.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { data } from '$lib/data.svelte';
  import type { TimeMode, View } from './types';

  let {
    view,
    day,
    timeMode,
    onview,
    onnav,
    ontoday,
    ontimemode,
    onadd,
  }: {
    view: View;
    day: number;
    timeMode: TimeMode;
    onview: (v: View) => void;
    onnav: (step: number) => void;
    ontoday: () => void;
    ontimemode: (m: TimeMode) => void;
    onadd: () => void;
  } = $props();

  const title = $derived.by(() => {
    if (view === 'day') return dayTitle(day);
    if (view === 'week') {
      const w = startOfWeek(day);
      return `Tuần ${dm(w)} đến ${dm(addDays(w, 6))}`;
    }
    return `Tháng ${monthOf(day) + 1}, ${yearOf(day)}`;
  });

  const nav = 'flex size-9 items-center justify-center rounded-panel border border-line hover:bg-raised';
</script>

<div class="flex flex-none flex-wrap items-center gap-2.5 border-b border-line px-5 py-3">
  <button type="button" aria-label="Trước" class={nav} onclick={() => onnav(-1)}><Icon name="chevron-left" size={14} /></button>
  <button type="button" aria-label="Sau" class={nav} onclick={() => onnav(1)}><Icon name="chevron-right" size={14} /></button>
  <h1 class="mx-1.5 text-[19px] font-semibold">{title}</h1>
  <button type="button" onclick={ontoday} class="h-8 rounded-full border border-line px-3 text-[13px] font-medium hover:bg-raised">Hôm nay</button>

  <div class="ml-auto flex flex-wrap items-center gap-2.5">
    <Segmented
      label="Chế độ xem"
      value={view}
      onchange={onview}
      options={[
        { value: 'day', label: 'Ngày' },
        { value: 'week', label: 'Tuần' },
        { value: 'month', label: 'Tháng' },
      ]}
    />
    <Segmented
      label="Múi giờ hiển thị"
      tone="soft"
      value={timeMode}
      onchange={ontimemode}
      options={[
        { value: 'vn', label: 'Giờ VN (UTC+7)' },
        { value: 'utc', label: 'Giờ UTC' },
      ]}
    />
    {#if data.canEdit}
      <button type="button" onclick={onadd} class="flex h-9 items-center gap-1.5 rounded-panel bg-invert px-3.5 text-sm font-semibold text-on-invert">
        <Icon name="plus" size={13} />Thêm sự kiện
      </button>
    {/if}
  </div>
</div>
