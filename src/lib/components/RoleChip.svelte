<script lang="ts">
  import { data } from '$lib/data.svelte';
  import Icon from './Icon.svelte';

  let { compact = false }: { compact?: boolean } = $props();

  // Chỉ hiện khi máy không phải Quản trị còn hiệu lực; Quản trị không cần nhắc gì trên thanh tiêu đề
  const chip = $derived.by(() => {
    const s = data.sync;
    if (!s) return null;
    if (s.revoked) return { text: s.role === 'viewer' ? 'Mã đã thu hồi' : 'Mã hết hiệu lực', danger: true, tip: s.lastError ?? '' };
    if (s.role === 'viewer') return { text: 'Chỉ xem', danger: false, tip: s.label ? `Mã chia sẻ: ${s.label}` : 'Máy này chỉ xem lịch' };
    return null;
  });
</script>

{#if chip}
  <span
    data-tauri-drag-region
    title={chip.tip}
    class={[
      'pointer-events-auto flex flex-none items-center gap-1 rounded-full border font-medium whitespace-nowrap',
      compact ? 'h-5 px-1.5 text-[11px]' : 'h-6 px-2 text-[12px]',
      chip.danger ? 'border-danger text-danger' : 'border-line-strong text-ink-2',
    ]}
  >
    <Icon name="eye" size={compact ? 11 : 12} />{chip.text}
  </span>
{/if}
