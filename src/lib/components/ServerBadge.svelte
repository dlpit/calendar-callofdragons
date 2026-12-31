<script lang="ts">
  import type { Server } from '$lib/types';

  // Mã tuyến: màu server làm nền, chữ luôn là màu nền tối nên tương phản ≥ 5.3:1
  let { server, size = 'md' }: { server: Server | undefined; size?: 'sm' | 'md' | 'lg' } = $props();

  const dims = {
    sm: 'h-4 min-w-4 px-1 text-[11px]',
    md: 'h-[22px] min-w-[22px] px-1.5 text-[11px]',
    lg: 'h-9 min-w-9 px-2 text-sm',
  };
</script>

{#if server}
  <span
    class="num inline-flex flex-none items-center justify-center rounded-full font-semibold leading-none {dims[size]}"
    style:background-color="var(--{server.color})"
    style:color="var(--chip-ink)"
    title={server.name}>{server.code}</span
  >
{/if}
