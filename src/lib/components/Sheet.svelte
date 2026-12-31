<script lang="ts">
  import type { Snippet } from 'svelte';
  import { fade, scale } from 'svelte/transition';
  import { dur } from '$lib/motion';
  import Icon from './Icon.svelte';

  let { title, onclose, children, width = 520 }: { title: string; onclose: () => void; children: Snippet; width?: number } =
    $props();

  const id = `sheet-${Math.random().toString(36).slice(2, 8)}`;

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') onclose();
  }
</script>

<svelte:window {onkeydown} />

<div class="fixed inset-0 z-40 flex items-center justify-center p-6" transition:fade={{ duration: dur(140) }}>
  <button type="button" class="absolute inset-0 cursor-default bg-black/45" aria-label="Đóng" tabindex="-1" onclick={onclose}
  ></button>
  <div
    role="dialog"
    aria-modal="true"
    aria-labelledby={id}
    class="relative flex max-h-full flex-col overflow-hidden rounded-window border border-line bg-surface"
    style:width="{width}px"
    transition:scale={{ start: 0.97, duration: dur(200) }}
  >
    <header class="flex items-center gap-2 border-b border-line py-2 pr-2 pl-5">
      <h2 {id} class="text-[17px] font-semibold">{title}</h2>
      <button type="button" aria-label="Đóng" onclick={onclose} class="ml-auto flex size-9 items-center justify-center rounded-panel text-ink-2 hover:bg-raised hover:text-ink">
        <Icon name="close" size={14} />
      </button>
    </header>
    <div class="min-h-0 overflow-auto">
      {@render children()}
    </div>
  </div>
</div>
