<script lang="ts">
  import type { ColorToken } from '$lib/types';

  let {
    checked,
    color,
    label,
    onclick,
    size = 18,
  }: { checked: boolean; color: ColorToken | undefined; label: string; onclick: () => void; size?: number } = $props();
</script>

<!-- Ô tick: đổ màu server + nảy nhẹ 180ms, dấu tick vẽ 160ms. Vùng bấm 36px dù ô chỉ 18px -->
<button
  type="button"
  class="tick"
  aria-label={label}
  aria-pressed={checked}
  {onclick}
  style:--c="var(--{color ?? 's4'}-ink)"
  style:--size="{size}px"
>
  <span class={['box', { on: checked }]}>
    <svg viewBox="0 0 14 14" width={size * 0.67} height={size * 0.67} aria-hidden="true">
      <path d="M2.5 7.5l3 3 6-7" style:stroke-dashoffset={checked ? 0 : 14} />
    </svg>
  </span>
</button>

<style>
  .tick {
    flex: none;
    width: 36px;
    height: 36px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: none;
    border: 0;
    padding: 0;
    border-radius: 8px;
  }
  .box {
    width: var(--size);
    height: var(--size);
    box-sizing: border-box;
    border-radius: var(--radius-tick);
    border: 1.5px solid var(--c);
    display: flex;
    align-items: center;
    justify-content: center;
    transform: scale(0.92);
    transition:
      transform 180ms var(--ease-snap),
      background-color 120ms linear;
  }
  .box.on {
    background-color: var(--c);
    transform: scale(1);
  }
  path {
    fill: none;
    stroke: var(--tick-ink);
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-dasharray: 14;
    transition: stroke-dashoffset 160ms var(--ease-out) 60ms;
  }
</style>
