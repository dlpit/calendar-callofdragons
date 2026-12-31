<script lang="ts">
  import { win } from '$lib/api';
  import type { Tally } from '$lib/occurrence';
  import Icon from '$lib/components/Icon.svelte';
  import RoleChip from '$lib/components/RoleChip.svelte';
  import logo from '../assets/logo.png';

  let {
    tally,
    onsettings,
    oncollapse,
    onclose,
  }: { tally: Tally; onsettings: () => void; oncollapse: () => void; onclose: () => void } = $props();

  const btn = 'flex h-8 w-10 items-center justify-center rounded-md text-ink-2 hover:bg-raised hover:text-ink';
</script>

<!-- Thanh tiêu đề tự vẽ: kéo để di chuyển, nhấp đúp để phóng to -->
<header data-tauri-drag-region class="flex h-10 flex-none items-center gap-2.5 border-b border-line pr-1.5 pl-4">
  <!-- Logo = icon app; ảnh không nhận chuột để cú kéo rơi vào span (vùng kéo) -->
  <span data-tauri-drag-region class="flex">
    <img src={logo} width="18" height="18" alt="" draggable="false" class="pointer-events-none" />
  </span>
  <span data-tauri-drag-region class="text-sm font-semibold whitespace-nowrap">Calendar Callofdragons</span>
  <RoleChip />
  <span data-tauri-drag-region class="text-[13px] text-ink-2" title="Số việc chưa tick trên tổng số việc hôm nay">
    Hôm nay còn <b class="num font-semibold text-ink">{tally.remaining}/{tally.total}</b> việc
  </span>
  <div class="ml-auto flex items-center">
    <button type="button" aria-label="Cài đặt" class={btn} onclick={onsettings}><Icon name="settings" /></button>
    <button type="button" aria-label="Thu nhỏ" class={btn} onclick={() => win.minimize()}><Icon name="minimize" /></button>
    <button type="button" aria-label="Thu gọn về widget" class={btn} onclick={oncollapse}><Icon name="collapse" /></button>
    <button type="button" aria-label="Đóng xuống khay hệ thống" class={btn} onclick={onclose}><Icon name="close" size={14} /></button>
  </div>
</header>
